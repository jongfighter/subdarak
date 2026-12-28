use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use contract::{Answer, Ask, Overview, Request, Tell};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};

use crate::apply::apply;
use crate::lan::{self, Greeting, Pc};
use crate::local::{self, Stream};
use crate::{OFFLINE, Reply, State, View};

type Socket<T> = Lines<BufReader<T>>;
type Updates = watch::Sender<State>;

pub(super) struct Session<T> {
    socket: Socket<T>,
    requests: mpsc::UnboundedReceiver<(Ask, Reply)>,
}

fn line(value: &impl serde::Serialize) -> Result<Vec<u8>, String> {
    let mut data = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    data.push(b'\n');
    Ok(data)
}

async fn send<T: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<T>,
    value: &impl serde::Serialize,
) -> Result<(), String> {
    socket
        .get_mut()
        .get_mut()
        .write_all(&line(value)?)
        .await
        .map_err(|_| OFFLINE.into())
}

async fn read<T: AsyncRead + Unpin>(socket: &mut Socket<T>) -> Result<Tell, String> {
    let line = socket
        .next_line()
        .await
        .map_err(|_| OFFLINE)?
        .ok_or(OFFLINE)?;
    serde_json::from_str(&line).map_err(|e| format!("subdarak 응답 오류: {e}"))
}

async fn overview<T: AsyncRead + Unpin>(socket: &mut Socket<T>) -> Result<Overview, String> {
    match read(socket).await? {
        Tell::Overview(all) => Ok(all),
        _ => Err("subdarak이 전체 모습을 보내지 않았습니다".into()),
    }
}

pub(super) async fn hello(
    stream: Stream,
    ask: &Ask,
    tx: &Updates,
) -> Result<Session<Stream>, String> {
    let mut socket = BufReader::new(stream).lines();
    send(
        &mut socket,
        &Request {
            id: 0,
            ask: ask.clone(),
        },
    )
    .await?;
    match read(&mut socket).await? {
        Tell::Reply {
            id: 0,
            result: Ok(Answer::Done),
        } => {}
        Tell::Reply { result: Err(e), .. } => return Err(e),
        _ => return Err("subdarak이 인사에 답하지 않았습니다".into()),
    }
    let all = overview(&mut socket).await?;
    Ok(connected(socket, all, None, tx))
}

fn connected<T>(
    socket: Socket<T>,
    overview: Overview,
    warning: Option<String>,
    tx: &Updates,
) -> Session<T> {
    let (sender, requests) = mpsc::unbounded_channel();
    tx.send_replace(State {
        view: Arc::new(View {
            connected: true,
            overview,
            warning,
            ..View::default()
        }),
        requests: Some(sender),
    });
    Session { socket, requests }
}

fn disconnected(tx: &Updates) {
    tx.send_if_modified(|state| {
        state.requests = None;
        let view = Arc::make_mut(&mut state.view);
        view.knock = None;
        let changed = view.waiting.is_some() || view.connected;
        view.waiting = None;
        view.connected = false;
        changed
    });
}

async fn exchange<T: AsyncRead + AsyncWrite + Unpin>(
    session: Session<T>,
    tx: &Updates,
) -> Result<(), String> {
    let Session {
        socket,
        mut requests,
    } = session;
    // 보내는 동안에도 읽는다. 본체는 쓰는 동안 읽지 않아, 서로 큰 것을 보내면 둘 다 멈춘다.
    let (reader, mut writer) = tokio::io::split(socket.into_inner());
    let mut socket = BufReader::new(reader).lines();
    let mut unsent = VecDeque::new();
    let mut pending = HashMap::<u64, Reply>::new();
    let mut id = 0;
    loop {
        tokio::select! {
            Some((ask, reply)) = requests.recv() => {
                id += 1;
                unsent.extend(line(&Request {id, ask})?);
                pending.insert(id, reply);
            }
            sent = writer.write(unsent.as_slices().0), if !unsent.is_empty() => {
                let sent = sent.map_err(|_| OFFLINE)?;
                if sent == 0 {
                    return Err(OFFLINE.into());
                }
                unsent.drain(..sent);
            }
            tell = read(&mut socket) => match tell? {
                Tell::Reply { id, result } => {
                    if let Some(reply) = pending.remove(&id) {
                        let _ = reply.send(result);
                    }
                }
                change => tx.send_modify(|state| apply(Arc::make_mut(&mut state.view), change)),
            }
        }
    }
}

pub(super) async fn run(home: PathBuf, greeting: Ask, first: Session<Stream>, tx: Updates) {
    let reconnect = async {
        let mut session = first;
        loop {
            // 연결마다 요청 통로를 새로 만들어 끊기기 전 지시가 다시 나가지 않는다.
            let _ = exchange(session, &tx).await;
            disconnected(&tx);
            session = loop {
                sleep(local::RETRY).await;
                if let Ok(stream) = local::open(&home).await
                    && let Ok(next) = hello(stream, &greeting, &tx).await
                {
                    break next;
                }
            };
        }
    };
    tokio::select! {
        _ = tx.closed() => {}
        _ = reconnect => {}
    }
}

async fn dial(pc: &Pc, ask: &Ask) -> Result<(Socket<TcpStream>, Answer), String> {
    let stream = TcpStream::connect(&pc.address).await.map_err(|_| OFFLINE)?;
    lan::keepalive(&stream).map_err(|e| e.to_string())?;
    let mut socket = BufReader::new(stream).lines();
    send(
        &mut socket,
        &Greeting {
            target: (!pc.id.is_empty()).then(|| pc.id.clone()),
            request: Request {
                id: 0,
                ask: ask.clone(),
            },
        },
    )
    .await?;
    match read(&mut socket).await? {
        Tell::Reply {
            id: 0,
            result: Ok(answer),
        } => Ok((socket, answer)),
        _ => Err(OFFLINE.into()),
    }
}

async fn reach(pc: &mut Pc, hello: &Ask) -> Option<(Socket<TcpStream>, Answer)> {
    let limit = Duration::from_secs(2);
    if let Ok(Ok(pair)) = timeout(limit, dial(pc, hello)).await {
        return Some(pair);
    }
    if pc.id.is_empty() {
        return None;
    }
    let found = lan::discover(std::slice::from_ref(pc)).await.ok()?;
    let next = pc.moved(found)?;
    let pair = timeout(limit, dial(&next, hello)).await.ok()?.ok()?;
    *pc = next;
    Some(pair)
}

/// `list` 는 붙은 PC 를 적어 둘 앱 폴더. 없으면 적지 않는다.
pub(super) async fn remote(list: Option<PathBuf>, mut pc: Pc, hello: Ask, tx: Updates) {
    let reconnect = async {
        loop {
            if let Some((mut socket, answer)) = reach(&mut pc, &hello).await {
                if let Answer::Number(number) = answer {
                    tx.send_modify(|state| {
                        Arc::make_mut(&mut state.view).waiting = Some(number);
                    });
                }
                if let Ok(all) = overview(&mut socket).await
                    && let Some(host) = &all.host
                {
                    pc.id.clone_from(&host.id);
                    pc.name.clone_from(&host.name);
                    let warning = list
                        .as_ref()
                        .and_then(|home| lan::remember(home, &pc).err());
                    let session = connected(socket, all, warning, &tx);
                    let _ = exchange(session, &tx).await;
                }
                disconnected(&tx);
            }
            sleep(Duration::from_secs(2)).await;
        }
    };
    tokio::select! {
        _ = tx.closed() => {}
        _ = reconnect => {}
    }
}

#[cfg(test)]
mod tests {
    use contract::Pcm;

    use super::*;

    #[tokio::test]
    async fn a_large_request_and_a_large_notice_pass_each_other() {
        let (near, far) = tokio::io::duplex(64);
        let tx = watch::channel(State {
            view: Arc::default(),
            requests: None,
        })
        .0;
        let session = connected(BufReader::new(near).lines(), Overview::default(), None, &tx);
        let (reply, answer) = tokio::sync::oneshot::channel();
        let ask = Ask::Hear {
            from: "ja".into(),
            sound: vec![(0, Pcm(vec![0; 1000]))],
        };
        let requests = tx.borrow().requests.clone().unwrap();
        requests.send((ask, reply)).unwrap();
        // 본체처럼 큰 알림을 다 보낸 뒤에야 읽는다.
        let core = async {
            let mut socket = BufReader::new(far).lines();
            let notice = Tell::Stop(Some(contract::Stop::Pc("가".repeat(1000))));
            send(&mut socket, &notice).await.unwrap();
            socket.next_line().await.unwrap().unwrap();
            let done = Tell::Reply {
                id: 1,
                result: Ok(Answer::Done),
            };
            send(&mut socket, &done).await.unwrap();
            assert_eq!(answer.await.unwrap(), Ok(Answer::Done));
        };
        tokio::select! {
            _ = exchange(session, &tx) => panic!("연결이 끊김"),
            done = timeout(Duration::from_secs(5), core) => done.expect("서로 기다림"),
        }
    }
}
