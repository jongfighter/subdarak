//! 설정이 켜진 동안만 TCP 연결과 UDP 응답을 맡는다.
use std::io;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

use client::lan;
use conductor::Event;
use contract::{Device, Tell};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use crate::door;
#[cfg(unix)]
use crate::startup;

/// 연결 받기가 실패한 뒤 쉬는 틈
const PAUSE: Duration = Duration::from_millis(10);
/// 다른 PC 의 연결이 이만큼 쌓이면 모두 닫는다.
const MANY: usize = 64;

async fn bind() -> io::Result<TcpListener> {
    let any = Ipv4Addr::UNSPECIFIED;
    match TcpListener::bind((any, lan::PORT)).await {
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => TcpListener::bind((any, 0)).await,
        result => result,
    }
}

async fn serve(listener: TcpListener, host: Device, events: mpsc::UnboundedSender<Event>) {
    let mut screens = JoinSet::new();
    loop {
        tokio::select! {
            _ = events.closed() => break,
            _ = screens.join_next(), if !screens.is_empty() => {}
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else {
                    sleep(PAUSE).await;
                    continue;
                };
                // 쌓인 연결이 열 수 있는 파일을 다 쓰면 이 PC 의 창도 못 붙는다. 쓰던 PC 는 곧 다시 붙는다.
                if screens.len() >= MANY {
                    screens.shutdown().await;
                }
                // 벌써 끊긴 연결이면 실패한다. 그런 것은 곧 읽기에서 끝난다.
                let _ = lan::keepalive(&stream);
                screens.spawn(door::screen(stream, door::Origin::Network(host.clone()), events.clone()));
            }
        }
    }
    // 답을 보낼 틈만 준다. 멈춰 버린 화면은 기다리지 않는다.
    let _ = timeout(Duration::from_secs(1), screens.join_all()).await;
}

async fn open(
    home: &Path,
    events: mpsc::UnboundedSender<Event>,
    tasks: &mut JoinSet<()>,
    status: watch::Sender<Option<Tell>>,
) -> Result<u16, String> {
    let host = client::identity(home)?;
    let listener = bind()
        .await
        .map_err(|e| format!("원격 연결 열기 실패: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    status.send_replace(Some(Tell::Remote {
        port: Some(port),
        reason: None,
    }));
    let report = status;
    let device = host.clone();
    let done = events.clone();
    tasks.spawn(async move {
        tokio::select! {
            _ = done.closed() => {}
            result = lan::answer(device, port) => if let Err(e) = result {
                report.send_replace(Some(Tell::Remote {
                    port: Some(port), reason: Some(format!("PC 찾기 실패: {e}")),
                }));
            }
        }
    });
    tasks.spawn(serve(listener, host, events));
    Ok(port)
}

pub async fn watch(
    home: &Path,
    program: &Path,
    events: mpsc::UnboundedSender<Event>,
    mut switch: mpsc::UnboundedReceiver<bool>,
    status: watch::Sender<Option<Tell>>,
) {
    #[cfg(windows)]
    let _ = program;
    #[cfg(unix)]
    let (register, registration) = {
        // 자동 시작 설정은 순서대로 처리하되 스위치는 기다리지 않는다.
        let (register, mut changes) = mpsc::unbounded_channel::<Option<u16>>();
        let report = status.clone();
        let folder = home.to_owned();
        let program = program.to_owned();
        let registration = tokio::spawn(async move {
            while let Some(port) = changes.recv().await {
                let (path, program) = (folder.clone(), program.clone());
                let result = tokio::task::spawn_blocking(move || {
                    startup::set(&path, &program, port.is_some())
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
                if let Err(reason) = result {
                    report.send_replace(Some(Tell::Remote {
                        port,
                        reason: Some(reason),
                    }));
                }
            }
        });
        (register, registration)
    };
    let mut tasks = JoinSet::new();
    while let Some(on) = switch.recv().await {
        let port = if on {
            match open(home, events.clone(), &mut tasks, status.clone()).await {
                Ok(port) => Some(port),
                Err(reason) => {
                    status.send_replace(Some(Tell::Remote {
                        port: None,
                        reason: Some(reason),
                    }));
                    continue;
                }
            }
        } else {
            tasks.shutdown().await;
            status.send_replace(Some(Tell::Remote {
                port: None,
                reason: None,
            }));
            None
        };
        #[cfg(unix)]
        let _ = register.send(port);
        #[cfg(windows)]
        let _ = port;
    }
    #[cfg(unix)]
    {
        drop(register);
        let _ = registration.await;
    }
    tasks.join_all().await;
}
