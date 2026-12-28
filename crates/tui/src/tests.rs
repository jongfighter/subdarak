use client::View;
use client::contract::{
    Answer, Ask, BatchView, Button, Change, Detail, Folder, Kind, Model, ModelState, Scope,
    State as Work, Target, Video, WorkView,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::draw::draw;
use crate::state::{Cmd, State};

const JA: &str = "とても長い日本語のサンプル動画の名前でテストするためのファイル 第12話.mkv";
const KO: &str = "아주아주 긴 한국어 이름을 가진 시험용 영상 파일 이름입니다 그리고 더 긴 12화.mkv";

fn view() -> View {
    let work = |name: &str, state| WorkView {
        video: Video(1, name.to_owned()),
        batch: 7,
        todo: vec![Kind::Listen, Kind::Translate],
        done: Vec::new(),
        from: "ja".to_owned(),
        auto: false,
        to: "ko".to_owned(),
        state,
        can: vec![Button::Pause, Button::Cancel],
    };
    let mut view = View {
        connected: true,
        ..View::default()
    };
    view.overview.works = vec![
        work(JA, Work::Working),
        work(KO, Work::Problem("소리가 없는 영상입니다".to_owned())),
    ];
    view.overview.batches = vec![BatchView {
        id: 7,
        name: "시험 묶음".to_owned(),
        left: 2,
        total: 3,
        can: vec![Button::Pause],
    }];
    view.overview.progress.now = Some((view.overview.works[0].video.clone(), Kind::Listen, 0.42));
    view.overview.progress.left_seconds = Some(250);
    view.overview.settings.folders = vec![Folder {
        id: 1,
        path: "/videos".to_owned(),
    }];
    view.overview.listen_languages = ["auto", "de", "en", "ja"].map(str::to_owned).to_vec();
    view.overview.translate_languages = ["ko", "en"].map(str::to_owned).to_vec();
    view
}

fn press(state: &mut State, view: &View, key: KeyCode) -> Vec<Cmd> {
    state.key(key, KeyModifiers::NONE, view)
}

/// 80x24 화면의 글
fn screen(state: &mut State, view: &View) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, state, view)).unwrap();
    let buffer = terminal.backend().buffer();
    // 넓은 글자 뒤의 빈 칸은 건너뛰고 읽는다.
    (0..24)
        .map(|y| {
            let (mut line, mut x) = (String::new(), 0);
            while x < 80 {
                let symbol = buffer[(x, y)].symbol();
                line.push_str(symbol);
                x += (unicode_width::UnicodeWidthStr::width(symbol) as u16).max(1);
            }
            line
        })
        .collect()
}

#[test]
fn pauses_one_film_or_its_batch() {
    let view = view();
    let mut state = State::default();
    state.update(&view);
    press(&mut state, &view, KeyCode::Down);
    let video = view.overview.works[1].video.clone();
    // 한글 자판의 p 자리
    assert_eq!(
        press(&mut state, &view, KeyCode::Char('ㅔ')),
        [Cmd::Ask(Ask::Pause(Scope::Video(video)))]
    );
    press(&mut state, &view, KeyCode::Tab);
    assert_eq!(
        press(&mut state, &view, KeyCode::Char('p')),
        [Cmd::Ask(Ask::Pause(Scope::Batch(7)))]
    );
    // `can` 에 없는 것은 시키지 않는다.
    assert!(press(&mut state, &view, KeyCode::Char('c')).is_empty());
}

#[test]
fn orders_a_folder() {
    let view = view();
    let mut state = State::default();
    state.update(&view);
    press(&mut state, &view, KeyCode::Char('a'));
    let browse = press(&mut state, &view, KeyCode::Enter);
    let [Cmd::Ask(asked)] = &browse[..] else {
        panic!("둘러보기를 시켜야 한다: {browse:?}");
    };
    let list = Answer::List {
        rows: Vec::new(),
        more: false,
    };
    state.reply(asked, Ok(list), &view);
    press(&mut state, &view, KeyCode::Char('a'));
    // 영상의 말: 자동 다음은 일본어
    press(&mut state, &view, KeyCode::Down);
    press(&mut state, &view, KeyCode::Right);
    // 번역할 말: 설정의 한국어 다음은 영어
    press(&mut state, &view, KeyCode::Down);
    press(&mut state, &view, KeyCode::Right);
    let order = Ask::Order {
        targets: vec![Target::Folder(1, String::new())],
        todo: vec![Kind::Listen, Kind::Translate],
        redo: false,
        from: "ja".to_owned(),
        to: Some("en".to_owned()),
    };
    assert_eq!(press(&mut state, &view, KeyCode::Enter), [Cmd::Ask(order)]);
}

#[test]
fn draws_long_names_at_80_by_24() {
    let view = view();
    let mut state = State::default();
    state.update(&view);
    let lines = screen(&mut state, &view);
    let row = |part: &str| {
        let found = lines.iter().find(|l| l.contains(part));
        found.unwrap_or_else(|| panic!("{part} 가 없다:\n{}", lines.join("\n")))
    };
    let japanese = row("전사42%");
    assert!(japanese.contains("とても") && japanese.contains('…'));
    assert!(japanese.contains("12話.mkv") && japanese.contains("시험 묶음 1/3"));
    let korean = row("12화.mkv");
    assert!(korean.contains("문제") && korean.contains("아주아주"));
    row("└ 소리가 없는 영상입니다");
    row("42%   남은 시간 약 4분");
    row("Ctrl+Q 완전히 끄기");
}

#[test]
fn names_the_ai_it_has_to_fetch_and_passes_over_the_big_one() {
    let model = |name: &str, kind, title: &str, size, fits| Model {
        name: name.to_owned(),
        kind,
        title: title.to_owned(),
        about: String::new(),
        detail: Detail::default(),
        languages: Vec::new(),
        size,
        received: 0,
        state: ModelState::Missing,
        using: false,
        recommended: false,
        fits,
        own: false,
    };
    let mut view = view();
    let mut listen = model("many", Kind::Listen, "여러 언어 전사", 2_500_000_000, true);
    (listen.using, listen.state) = (true, ModelState::Ready);
    let title = "지시를 따르는 번역 (큰 것)";
    let big = model("q8", Kind::Translate, title, 9_800_000_000, false);
    let mut usual = model("8b", Kind::Translate, "정확한 번역", 5_300_000_000, true);
    (usual.using, usual.recommended) = (true, true);
    let small = model("2b", Kind::Translate, "빠른 번역", 3_100_000_000, true);
    view.overview.progress.models.all = vec![listen, big, usual, small];
    let mut state = State::default();
    state.update(&view);

    let order = Ask::Order {
        targets: Vec::new(),
        todo: vec![Kind::Listen, Kind::Translate],
        redo: false,
        from: "auto".to_owned(),
        to: None,
    };
    state.reply(&order, Ok(Answer::Fetching(5_300_000_000)), &view);
    assert_eq!(
        state.message.as_deref(),
        Some("줄에 넣었습니다. AI 5.3GB를 받고 시작합니다")
    );

    press(&mut state, &view, KeyCode::Char('o'));
    for _ in 0..4 {
        press(&mut state, &view, KeyCode::Down);
    }
    let lines = screen(&mut state, &view).join("\n");
    assert!(lines.contains("정확한 번역 (권장) · 받기 5.3GB"), "{lines}");
    let small = Ask::Set(Change::Translate("2b".to_owned()));
    assert_eq!(press(&mut state, &view, KeyCode::Left), [Cmd::Ask(small)]);
}
