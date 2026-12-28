use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

use client::lan::Greeting;
use conductor::Event;
use contract::{Ask, Device, Request, Tell};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::local::Listener;

pub enum Origin {
    Local(watch::Receiver<Option<Tell>>),
    Network(Device),
}

pub async fn serve(
    mut listener: Listener,
    events: UnboundedSender<Event>,
    status: watch::Receiver<Option<Tell>>,
) -> io::Result<()> {
    let mut screens = JoinSet::new();
    loop {
        tokio::select! {
            _ = events.closed() => break,
            _ = screens.join_next(), if !screens.is_empty() => {}
            stream = listener.accept() => {
                screens.spawn(screen(stream?, Origin::Local(status.clone()), events.clone()));
            }
        }
    }
    // 종료 지시의 답까지 보낸다.
    screens.join_all().await;
    Ok(())
}

// 스위치를 꺼서 연결을 한꺼번에 닫을 때도 지휘자에게 알린다.
struct Connection(u64, UnboundedSender<Event>);

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.1.send(Event::Closed(self.0));
    }
}

async fn notice(origin: &mut Origin) -> Tell {
    if let Origin::Local(status) = origin {
        while status.changed().await.is_ok() {
            if let Some(tell) = status.borrow_and_update().clone() {
                return tell;
            }
        }
    }
    std::future::pending().await
}

pub async fn screen(
    stream: impl AsyncRead + AsyncWrite,
    mut origin: Origin,
    events: UnboundedSender<Event>,
) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (send, mut tells) = mpsc::unbounded_channel();
    if events.send(Event::Open(id, send)).is_err() {
        return;
    }
    let _connection = Connection(id, events.clone());
    let (reader, mut writer) = tokio::io::split(stream);
    // 허용하기 전의 다른 PC 는 조금만 읽는다. 끝없는 한 줄이 메모리를 채우지 않게 한다.
    let limit = match origin {
        Origin::Local(_) => u64::MAX,
        Origin::Network(_) => 4096,
    };
    let mut lines = BufReader::new(reader.take(limit)).lines();
    let mut greeted = false;
    let mut ready = false;
    loop {
        let tell = tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                let request = if !greeted {
                    let Ok(Greeting {target, mut request}) = serde_json::from_str(&line) else { break };
                    let Ask::Hello { device, .. } = &mut request.ask else { continue };
                    match &origin {
                        Origin::Local(_) => *device = "local".into(),
                        Origin::Network(host) => {
                            if device == "local" || device.is_empty() || target.is_some_and(|t| t != host.id) {
                                break;
                            }
                        }
                    }
                    greeted = true;
                    request
                } else {
                    if !ready && matches!(origin, Origin::Network(_)) { continue; }
                    let Ok(request) = serde_json::from_str::<Request>(&line) else { break };
                    if matches!(request.ask, Ask::Hello {..}) { continue; }
                    request
                };
                if events.send(Event::Ask(id, request)).is_err() { break; }
                continue;
            }
            tell = tells.recv() => {
                let Some(mut tell) = tell else { break };
                if let Tell::Overview(all) = &mut tell {
                    ready = true;
                    lines.get_mut().get_mut().set_limit(u64::MAX);
                    match &mut origin {
                        Origin::Network(host) => all.host = Some(Box::new(host.clone())),
                        Origin::Local(status) => status.mark_changed(),
                    }
                }
                tell
            }
            tell = notice(&mut origin), if ready => tell,
        };
        let Ok(mut data) = serde_json::to_vec(&tell) else {
            break;
        };
        data.push(b'\n');
        if writer.write_all(&data).await.is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests;
