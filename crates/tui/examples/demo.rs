//! 본체 없이 화면만 본다: `cargo run -p tui --example demo`. 끝나면 시킨 것을 찍는다.

use std::sync::{Arc, Mutex};

use client::View;
use client::contract::{
    Answer, Ask, BatchView, Button, Disk, Folder, Kind, Row, State, Stop, Video, WorkView,
};
use tokio::sync::watch;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    let mut view = sample();
    // `-- stop` 이면 PC 문제로 멈춘 모습
    if std::env::args().any(|a| a == "stop") {
        let why = "그래픽카드 메모리가 모자랍니다. 다른 프로그램을 닫아 주세요";
        view.overview.stop = Some(Stop::Pc(why.to_owned()));
    }
    let (_keep, views) = watch::channel(Arc::new(view));
    let asked = Mutex::new(Vec::new());
    tui::screen(views, |ask| {
        asked.lock().expect("demo").push(format!("{ask:?}"));
        std::future::ready(Ok(answer(&ask)))
    })
    .await?;
    println!("{}", asked.into_inner().expect("demo").join("\n"));
    Ok(())
}

fn sample() -> View {
    use Button::{Cancel, First, Pause, Resume, Retry, Skip};
    use Kind::{Listen, Translate};
    let work = |name: &str, done: &[Kind], state: State, can: &[Button]| WorkView {
        video: Video(1, name.to_owned()),
        batch: 1,
        todo: vec![Listen, Translate],
        done: done.to_vec(),
        from: "ja".to_owned(),
        auto: false,
        to: "ko".to_owned(),
        state,
        can: can.to_vec(),
    };
    let run = [Pause, Cancel];
    let wait = [Pause, Cancel, First];
    let long = "とても長い日本語のサンプル動画の名前を表示して確かめるためのファイル 第01話.mkv";
    let korean = "아주 긴 한국어 이름을 가진 시험용 영상 파일이라 가운데가 줄어듭니다 03화.mkv";
    let broken = State::Problem("소리가 없는 영상입니다".to_owned());
    let mut view = View {
        connected: true,
        knock: Some(("d1".to_owned(), "거실 노트북".to_owned(), 4821)),
        ..View::default()
    };
    let overview = &mut view.overview;
    overview.works = vec![
        work(long, &[], State::Working, &run),
        work("サンプル 第02話.mkv", &[], State::Waiting, &wait),
        work(korean, &[Listen], State::Paused, &[Resume, Cancel, First]),
        work("시험 영상 04.mp4", &[], broken, &[Retry, Skip, Cancel]),
        work("sample film 05.mp4", &[], State::Waiting, &wait),
    ];
    overview.batches = vec![BatchView {
        id: 1,
        name: "시험 드라마".to_owned(),
        left: 5,
        total: 8,
        can: vec![Pause, Cancel, First],
    }];
    overview.progress.now = Some((overview.works[0].video.clone(), Listen, 0.42));
    overview.progress.left_seconds = Some(250);
    overview.settings.folders = vec![Folder {
        id: 1,
        path: "/Volumes/sample/videos".to_owned(),
    }];
    overview.listen_languages = ["ja", "en", "zh", "ko", "de"].map(str::to_owned).to_vec();
    overview.translate_languages = ["ko", "en"].map(str::to_owned).to_vec();
    view
}

fn answer(ask: &Ask) -> Answer {
    match ask {
        Ask::Disks => Answer::Disks(vec![Disk {
            name: "시험 디스크".to_owned(),
            path: "/Volumes/sample".to_owned(),
        }]),
        Ask::Browse { skip, .. } => Answer::List {
            rows: (*skip..*skip + 200)
                .map(|i| Row {
                    name: if i < 2 {
                        format!("시즌 {}", i + 1)
                    } else {
                        format!("サンプル 시험 영상 {i:03}.mkv")
                    },
                    dir: i < 2,
                    size: 1_500_000_000,
                    source: i % 3 == 0,
                    translated: i % 4 == 0,
                    subtitle: i % 5 == 0,
                    can_open: i != 1,
                })
                .collect(),
            more: *skip < 400,
        },
        _ => Answer::Done,
    }
}
