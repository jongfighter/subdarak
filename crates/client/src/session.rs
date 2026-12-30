use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use contract::{Answer, Ask, Overview, Request, Tell};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};

use crate::apply::apply;
use crate::lan::{self, Greeting, Pc};
use crate::local::{self, Stream};
use crate::{OFFLINE, Reply, State, View};

/// 아는 소식인데 속을 읽지 못한다.
pub(super) const MISMATCH: &str =
    "두 PC의 subdarak 판이 달라 연결할 수 없습니다. 둘 다 업데이트하세요";
/// 모르는 소식이나 답이 왔다.
const NEWER: &str =
    "연결한 PC의 subdarak이 더 새 판이라 보이지 않는 것이 있습니다. 이 PC에서 업데이트하세요";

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

async fn next<T: AsyncRead + Unpin>(socket: &mut Socket<T>) -> Result<String, String> {
    let line = socket.next_line().await.map_err(|_| OFFLINE)?;
    line.ok_or_else(|| OFFLINE.into())
}

async fn read<T: AsyncRead + Unpin>(socket: &mut Socket<T>) -> Result<Tell, String> {
    serde_json::from_str(&next(socket).await?).map_err(|_| MISMATCH.into())
}

/// 맨 앞 이름이 [`Tell`] 에 없는가. 속을 비워 읽어 보면 이름 목록을 따로 적지 않아도 된다.
fn unknown(tell: &Value) -> bool {
    let first = || tell.as_object()?.keys().next().map(String::as_str);
    tell.as_str().or_else(first).is_some_and(|name| {
        serde_json::from_value::<Tell>(json!({ (name): null }))
            .is_err_and(|e| e.to_string().starts_with("unknown variant"))
    })
}

/// 읽지 못한 줄. 답이면 그 부탁의 오류로 돌려주고, 모르는 소식이면 지나친다. 그 밖에는 끊는다.
fn unreadable(line: &str, pending: &mut HashMap<u64, Reply>, tx: &Updates) -> Result<(), String> {
    let tell: Value = serde_json::from_str(line).map_err(|_| MISMATCH)?;
    if let Some(id) = tell["reply"]["id"].as_u64() {
        if let Some(reply) = pending.remove(&id) {
            let _ = reply.send(Err(NEWER.into()));
        }
    } else if unknown(&tell) {
        tx.send_modify(|state| Arc::make_mut(&mut state.view).warning = Some(NEWER.into()));
    } else {
        return Err(MISMATCH.into());
    }
    Ok(())
}

async fn overview<T: AsyncRead + Unpin>(socket: &mut Socket<T>) -> Result<Overview, String> {
    loop {
        let line = next(socket).await?;
        match serde_json::from_str(&line) {
            Ok(Tell::Overview(all)) => return Ok(all),
            Ok(_) => return Err("subdarak이 전체 모습을 보내지 않았습니다".into()),
            Err(_) if serde_json::from_str(&line).is_ok_and(|tell| unknown(&tell)) => {}
            Err(_) => return Err(MISMATCH.into()),
        }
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

/// 끊긴 까닭이 판이 달라서이면 화면에 남긴다.
fn disconnected(tx: &Updates, why: Option<String>) {
    let why = why.filter(|why| why == MISMATCH);
    tx.send_if_modified(|state| {
        state.requests = None;
        let view = Arc::make_mut(&mut state.view);
        view.knock = None;
        let changed = view.waiting.is_some() || view.connected || view.warning != why;
        view.waiting = None;
        view.connected = false;
        view.warning = why;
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
            told = next(&mut socket) => {
                let told = told?;
                match serde_json::from_str(&told) {
                    Ok(Tell::Reply { id, result }) => {
                        if let Some(reply) = pending.remove(&id) {
                            let _ = reply.send(result);
                        }
                    }
                    Ok(change) => {
                        tx.send_modify(|state| apply(Arc::make_mut(&mut state.view), change));
                    }
                    Err(_) => unreadable(&told, &mut pending, tx)?,
                }
            }
        }
    }
}

pub(super) async fn run(home: PathBuf, greeting: Ask, first: Session<Stream>, tx: Updates) {
    let reconnect = async {
        let mut session = first;
        loop {
            // 연결마다 요청 통로를 새로 만들어 끊기기 전 지시가 다시 나가지 않는다.
            disconnected(&tx, exchange(session, &tx).await.err());
            session = loop {
                sleep(local::RETRY).await;
                if let Ok(stream) = local::open(&home).await {
                    match hello(stream, &greeting, &tx).await {
                        Ok(next) => break next,
                        Err(why) => disconnected(&tx, Some(why)),
                    }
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
                let why = match overview(&mut socket).await {
                    Ok(all) => match &all.host {
                        Some(host) => {
                            pc.id.clone_from(&host.id);
                            pc.name.clone_from(&host.name);
                            let warning = list
                                .as_ref()
                                .and_then(|home| lan::remember(home, &pc).err());
                            let session = connected(socket, all, warning, &tx);
                            exchange(session, &tx).await.err()
                        }
                        None => None,
                    },
                    Err(why) => Some(why),
                };
                disconnected(&tx, why);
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

    #[tokio::test]
    async fn unknown_news_is_passed_over_and_unreadable_known_news_cuts() {
        let (near, far) = tokio::io::duplex(1 << 16);
        let tx = watch::channel(State {
            view: Arc::default(),
            requests: None,
        })
        .0;
        let session = connected(BufReader::new(near).lines(), Overview::default(), None, &tx);
        let (reply, answer) = tokio::sync::oneshot::channel();
        let requests = tx.borrow().requests.clone().unwrap();
        requests.send((Ask::Disks, reply)).unwrap();
        let core = async {
            let mut socket = BufReader::new(far).lines();
            socket.next_line().await.unwrap().unwrap();
            for told in [
                json!({"dance": {"fast": true}}),
                json!({"reply": {"id": 1, "result": {"Ok": "dance"}}}),
                json!({"stop": "user"}),
                json!({"works": {"changed": [{}], "gone": [], "order": null}}),
            ] {
                send(&mut socket, &told).await.unwrap();
            }
            socket
        };
        let both = async { tokio::join!(exchange(session, &tx), core) };
        let (ended, _socket) = timeout(Duration::from_secs(5), both).await.unwrap();
        assert_eq!(answer.await.unwrap(), Err(NEWER.into()));
        let view = tx.borrow().view.clone();
        assert_eq!(view.overview.stop, Some(contract::Stop::User));
        assert_eq!(view.warning.as_deref(), Some(NEWER));
        disconnected(&tx, ended.err());
        assert_eq!(tx.borrow().view.warning.as_deref(), Some(MISMATCH));
    }
}
