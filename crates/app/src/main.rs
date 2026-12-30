//! 실행 파일. 모듈을 잇는다.

mod awake;
mod cards;
mod door;
#[cfg(any(windows, test))]
mod game;
mod local;
#[cfg(windows)]
mod pipe_windows;
mod remote;
mod startup;
mod update;

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use conductor::Event;
use contract::{Ask, Request};
use tokio::sync::mpsc::{self, UnboundedReceiver};

fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        Some("core") => {
            let home = if std::env::args().nth(2).as_deref() == Some("--home") {
                std::env::args_os()
                    .nth(3)
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(client::home)
            } else {
                client::home()
            };
            core(&home)
        }
        Some("quit") => quit(&client::home()),
        Some("startup") => startup::command(),
        Some("update") => update::command(std::env::args().nth(2).as_deref() == Some("--check")),
        Some("version" | "--version") => {
            println!("{}", contract::VERSION);
            Ok(())
        }
        _ => screen(&client::home()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[tokio::main]
async fn screen(home: &Path) -> Result<(), String> {
    if let Some(address) = std::env::args().nth(1) {
        return tui::run(client::Client::remote(home, client::lan::Pc::at(&address))?).await;
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    tui::run(client::Client::connect(home, &program).await?).await
}

#[tokio::main]
async fn core(home: &Path) -> Result<(), String> {
    // Linux 는 실행 파일이 바뀐 뒤에 물으면 "(deleted)" 를 붙여 답한다. 켜질 때 한 번만 묻는다.
    let program =
        std::env::current_exe().map_err(|e| format!("실행 위치를 찾지 못했습니다: {e}"))?;
    fs::create_dir_all(home).map_err(|e| format!("앱 폴더를 만들 수 없습니다: {e}"))?;
    let listener = local::Listener::bind(home)
        .await
        .map_err(|e| format!("통로 열기 실패: {e}"))?;
    let mut log =
        File::create(home.join("core.log")).map_err(|e| format!("기록 열기 실패: {e}"))?;
    let _ = writeln!(log, "본체 시작");
    let result = run(home, &program, listener).await;
    let _ = match &result {
        Ok(()) => writeln!(log, "본체 종료"),
        Err(e) => writeln!(log, "본체 종료: {e}"),
    };
    result
}

async fn run(home: &Path, program: &Path, listener: local::Listener) -> Result<(), String> {
    let (events, incoming) = mpsc::unbounded_channel();
    let (screen, tells) = mpsc::unbounded_channel();
    // 0번은 잠들지 않게 하는 본체 안의 화면이다.
    let _ = events.send(Event::Open(0, screen));
    let ask = |id, ask| {
        let _ = events.send(Event::Ask(0, Request { id, ask }));
    };
    ask(
        0,
        Ask::Hello {
            device: "local".into(),
            name: "본체".into(),
        },
    );

    #[cfg(windows)]
    game::start(home, events.clone());

    let signals = async {
        tokio::select! {
            _ = events.closed() => Ok(()),
            result = shutdown() => {
                ask(1, Ask::Quit);
                result.map_err(|e| format!("종료 신호 오류: {e}"))
            }
        }
    };
    let (switch, changes) = mpsc::unbounded_channel();
    let (status, notices) = tokio::sync::watch::channel(None);
    let serve = async {
        if let Err(e) = door::serve(listener, events.clone(), notices).await {
            ask(1, Ask::Quit);
            return Err(format!("화면 연결 실패: {e}"));
        }
        Ok(())
    };
    // Windows는 같은 스레드에서 절전 방지를 켜고 끈다.
    let (result, door, signal, (), ()) = tokio::join!(
        run_conductor(home, incoming),
        serve,
        signals,
        awake::watch(tells, switch),
        remote::watch(home, program, events.clone(), changes, status)
    );
    result.and(door).and(signal)
}

/// 모듈을 잇는 곳
async fn run_conductor(home: &Path, events: UnboundedReceiver<Event>) -> Result<(), String> {
    let store = store::Files::open(home)?;
    let boxes = cards::Cards::new(home, boxes::Shelf::new(home)?);
    conductor::run(store, media::Disk::new(), boxes, chooser::choose, events).await
}

#[cfg(unix)]
async fn shutdown() -> io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut term = signal(SignalKind::terminate())?;
    tokio::select! {
        _ = term.recv() => Ok(()),
        result = tokio::signal::ctrl_c() => result,
    }
}

#[cfg(windows)]
async fn shutdown() -> io::Result<()> {
    tokio::signal::ctrl_c().await
}

#[tokio::main]
async fn quit(home: &Path) -> Result<(), String> {
    client::quit(home).await
}
