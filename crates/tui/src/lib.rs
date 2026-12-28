//! 터미널 화면. 여기는 돌리는 곳: 키와 본체의 모습을 받아 상태에 넘기고, 시킬 것을 보낸다.

mod draw;
mod draw_pick;
mod helpers;
mod pick;
mod state;
#[cfg(test)]
mod tests;
mod text;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use client::contract::{Answer, Ask};
use client::{Client, View};
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use state::{Cmd, State};
use tokio::sync::{mpsc, watch};

/// 화면을 띄운다. q 로 나가면 돌아온다. 본체는 계속 일한다.
pub async fn run(client: Client) -> Result<(), String> {
    let (sender, views) = watch::channel(client.view());
    let mut watcher = client.clone();
    let follow = async move {
        loop {
            watcher.changed().await;
            sender.send_replace(watcher.view());
        }
    };
    let ask = move |ask| {
        let client = client.clone();
        async move { client.ask(ask).await }
    };
    tokio::select! {
        result = screen(views, ask) => result,
        () = follow => Ok(()),
    }
}

/// [`run`] 의 속. 본체 없이 둘러볼 때(`examples/demo.rs`)도 쓴다.
/// 끝나거나, 오류가 나거나, panic 이어도 터미널은 되돌린다.
#[doc(hidden)]
pub async fn screen<F>(
    views: watch::Receiver<Arc<View>>,
    ask: impl Fn(Ask) -> F,
) -> Result<(), String>
where
    F: Future<Output = Result<Answer, String>>,
{
    // try_init 은 panic 때 되돌리는 것도 건다.
    let result = match ratatui::try_init() {
        Ok(mut terminal) => show(&mut terminal, views, ask).await,
        Err(e) => Err(e),
    };
    ratatui::restore();
    result.map_err(|e| format!("화면 오류: {e}"))
}

async fn show<F>(
    terminal: &mut DefaultTerminal,
    mut views: watch::Receiver<Arc<View>>,
    ask: impl Fn(Ask) -> F,
) -> io::Result<()>
where
    F: Future<Output = Result<Answer, String>>,
{
    let (sender, mut events) = mpsc::unbounded_channel();
    std::thread::spawn(move || read_events(sender));
    let mut state = State::default();
    let mut pending = FuturesUnordered::new();
    let mut view = views.borrow_and_update().clone();
    let mut commands = state.update(&view);
    loop {
        for command in commands.drain(..) {
            match command {
                Cmd::Leave => return Ok(()),
                Cmd::Ask(asked) => {
                    let answer = ask(asked.clone());
                    pending.push(async move { (asked, answer.await) });
                }
            }
        }
        terminal.draw(|frame| draw::draw(frame, &mut state, &view))?;
        // 차례가 있다: 눌러 둔 것을 먼저 보내고 다음 키를 받는다.
        commands = tokio::select! {
            biased;
            Some((asked, result)) = pending.next(), if !pending.is_empty() => {
                state.reply(&asked, result, &view)
            }
            event = events.recv() => match event {
                Some(Ok(Event::Key(key))) if key.kind != KeyEventKind::Release => {
                    state.key(key.code, key.modifiers, &view)
                }
                Some(Err(e)) => return Err(e),
                Some(Ok(_)) => Vec::new(),
                None => return Ok(()),
            },
            Ok(()) = views.changed() => {
                view = views.borrow_and_update().clone();
                state.update(&view)
            }
        };
    }
}

fn read_events(sender: mpsc::UnboundedSender<io::Result<Event>>) {
    while !sender.is_closed() {
        let event = match event::poll(Duration::from_millis(100)) {
            Ok(false) => continue,
            Ok(true) => event::read(),
            Err(e) => Err(e),
        };
        let failed = event.is_err();
        if sender.send(event).is_err() || failed {
            return;
        }
    }
}
