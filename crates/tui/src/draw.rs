//! 그리기: 위의 지금 상태, 일 목록, 맨 아래의 누를 수 있는 키.

use client::View;
use client::contract::{
    AUTO, Kind, ModelState, PRODUCT_NAME, Place, State as Work, Stop, WorkView,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

use crate::draw_pick;
use crate::helpers;
use crate::pick::At;
use crate::state::{Screen, State, all_action, model_action, wanted};
use crate::text::{file_name, fit, lang_name, left, middle, model_size, wrap};

pub const PICKED: Style = Style::new().add_modifier(Modifier::REVERSED);

pub fn draw(frame: &mut Frame, state: &mut State, view: &View) {
    let area = frame.area();
    if let Some(number) = view.waiting {
        let pc = pc_name(view);
        let lines = vec![
            Line::from(format!(" {pc}  연결 허용 대기")).bold(),
            Line::from(format!(" {number}")).yellow().bold(),
            Line::from(format!(" 같은 숫자는 {pc} 의 subdarak 화면에 보입니다.")),
            Line::from(" 숫자가 같으면 거기서 허용을 누르세요."),
            Line::from(" q 화면 닫기"),
        ];
        frame.render_widget(Paragraph::new(lines), area);
        return;
    }
    let hints = hint_lines(&hints(state, view), area.width as usize);
    let knock = state.knock(view).map(|(_, name, number)| {
        let name = middle(name, 24);
        format!(" 연결 요청  {name}  숫자 {number:04}  - 숫자가 같으면 y 로 허용")
    });
    let stuck = matches!(view.overview.stop, Some(Stop::Pc(_))) && view.connected;
    let unfit = view.overview.progress.models.unfit.is_some() && view.connected;
    let note = state.message.is_some() || view.warning.is_some();
    let mut models = model_lines(view, area.width as usize);
    models.extend(helpers::lines(view, area.width as usize));
    let [title, status, panel, body, ask, message, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(if stuck || unfit { 6 } else { 2 }),
        Constraint::Length(models.len() as u16),
        Constraint::Min(2),
        Constraint::Length(u16::from(knock.is_some())),
        Constraint::Length(u16::from(note)),
        Constraint::Length(hints.len() as u16),
    ])
    .areas(area);

    draw_title(frame, title, view);
    draw_status(frame, status, view);
    frame.render_widget(Paragraph::new(models), panel);
    match state.screen {
        Screen::Main => draw_works(frame, body, state, view),
        Screen::Pick => draw_pick::pick(frame, body, state, view),
        Screen::Settings => draw_pick::settings(frame, body, state, view),
    }
    if let Some(knock) = knock {
        let line = Line::from(knock).black().on_yellow().bold();
        frame.render_widget(line, ask);
    }
    if let Some(text) = state.message.as_ref().or(view.warning.as_ref()) {
        let text = middle(first_line(text), area.width.saturating_sub(1) as usize);
        frame.render_widget(Line::from(format!(" {text}")).yellow().bold(), message);
    }
    frame.render_widget(Paragraph::new(hints), keys);
}

/// 보고 있는 본체의 이름
fn pc_name(view: &View) -> &str {
    let host = view.overview.host.as_ref();
    host.map_or("이 PC", |pc| pc.name.as_str())
}

fn draw_title(frame: &mut Frame, area: Rect, view: &View) {
    let pc = pc_name(view);
    let port = view.port.map_or(String::new(), |port| format!("  :{port}"));
    let name = Line::from(format!(" {PRODUCT_NAME}  {pc}{port}")).bold();
    frame.render_widget(name, area);
    let right = if view.connected {
        Line::from(format!("남은 일 {}편 ", view.overview.works.len()))
    } else {
        Line::from(" disconnected ").white().on_red().bold()
    };
    frame.render_widget(right.right_aligned(), area);
}

/// 실패 글은 첫 줄이 쉬운 말이고 다음 줄부터 엔진의 말이다.
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

/// 받는 칸: 받는 중이거나, 받지 못했거나, 받아야 시작하는 영상이 있을 때만.
fn model_lines(view: &View, width: usize) -> Vec<Line<'static>> {
    let Some((label, _)) = model_action(view).filter(|_| view.connected) else {
        return vec![];
    };
    let rows = wanted(view);
    let downloading = !view.overview.settings.fetching.is_empty();
    let failed: Vec<_> = rows
        .iter()
        .filter_map(|row| match &row.state {
            ModelState::Failed(reason) => Some(first_line(reason)),
            _ => None,
        })
        .collect();
    let works = &view.overview.works;
    let waiting = works.iter().any(|w| w.state == Work::WaitingModel);
    if !downloading && !waiting && failed.is_empty() {
        return vec![];
    }
    let total = rows.iter().map(|r| r.size).sum::<u64>();
    let done = rows.iter().map(|r| r.received).sum::<u64>();
    let amount = if downloading || done > 0 {
        format!("{} / {}", model_size(done), model_size(total))
    } else {
        model_size(total)
    };
    let seconds = view.overview.progress.models.left_seconds;
    let time = seconds.map_or(String::new(), |s| format!(" · 약 {} 남음", left(s)));
    let doing = if downloading {
        "AI를 받는 중"
    } else {
        "AI가 필요합니다"
    };
    let mut lines = vec![Line::from(vec![
        format!(" {doing} · {amount}{time}   ").into(),
        format!("m {label}").cyan().bold(),
    ])];
    if downloading && total > 0 {
        let width = width.saturating_sub(8).min(40);
        let part = done as f64 / total as f64;
        let full = (width as f64 * part) as usize;
        lines.push(Line::from(vec![
            Span::raw(" "),
            "█".repeat(full).cyan(),
            "░".repeat(width - full).dim(),
            Span::raw(format!(" {:>3}%", (part * 100.0) as u8)),
        ]));
    }
    // 받다가 걸려 다시 해 보는 동안의 까닭
    let trouble = view.overview.progress.models.trouble.as_deref();
    for reason in failed.into_iter().chain(trouble.filter(|_| downloading)) {
        let reason = middle(reason, width.saturating_sub(1));
        lines.push(Line::from(format!(" {reason}")).red());
    }
    lines
}

fn draw_status(frame: &mut Frame, area: Rect, view: &View) {
    let width = area.width as usize;
    let overview = &view.overview;
    let two = |first: Line<'static>, second: String| vec![first, Line::from(second)];
    let lines = if !view.connected {
        two(
            Line::from(" disconnected").red().bold(),
            " subdarak과 끊겼습니다. 다시 붙으면 저절로 이어집니다.".to_owned(),
        )
    } else if let Some(why) = &overview.progress.models.unfit {
        let title = " 자막을 만들 수 없는 PC입니다 ".to_owned();
        let next = " 다른 PC에서 만들고 여기서 다룰 수는 있습니다 ";
        red_box(frame, area, title, next, why);
        return;
    } else if let Some(Stop::Pc(why)) = &overview.stop {
        let title = format!(" 멈춤: {} 를 고쳐야 합니다 ", pc_name(view));
        let next = " 고친 뒤 Space 를 누르면 이어서 합니다 ";
        red_box(frame, area, title, next, why);
        return;
    } else if overview.stop == Some(Stop::User) {
        two(
            Line::from(" 전체 일시정지").yellow().bold(),
            " Space 를 누르면 이어서 합니다.".to_owned(),
        )
    } else if client::resting(overview) {
        two(
            Line::from(" 다른 프로그램이 그래픽카드를 쓰는 동안 쉽니다")
                .yellow()
                .bold(),
            " 끝나면 저절로 이어서 합니다. Space 를 누르면 지금 합니다.".to_owned(),
        )
    } else if let Some((video, kind, part)) = &overview.progress.now {
        let what = match kind {
            Kind::Listen => " 전사 중  ",
            Kind::Translate => " 번역 중  ",
        };
        let work = overview.works.iter().find(|w| &w.video == video);
        // 들어 보고 안 말
        let heard = work
            .filter(|w| w.auto && w.from != AUTO)
            .map_or(String::new(), |w| format!("{}(자동)  ", lang_name(&w.from)));
        let used = what.width() + heard.width() + 1;
        let name = middle(file_name(&video.1), width.saturating_sub(used));
        let part = part.clamp(0.0, 1.0);
        let bar = width.saturating_sub(34).min(40);
        let full = (bar as f32 * part) as usize;
        let time = overview.progress.left_seconds;
        let time = time.map_or(String::new(), |s| format!("   남은 시간 약 {}", left(s)));
        vec![
            Line::from(vec![what.green().bold(), heard.into(), name.bold()]),
            Line::from(vec![
                Span::raw(" "),
                "█".repeat(full).green(),
                "░".repeat(bar - full).dim(),
                Span::raw(format!(" {:>3}%{time}", (part * 100.0) as u8)),
            ]),
        ]
    } else if let Some(name) = &overview.progress.helping {
        let title = format!(" {name}의 영상을 돕는 중");
        two(Line::from(title).bold(), String::new())
    } else if overview.works.is_empty() {
        two(
            Line::from(" 할 일이 없습니다").bold(),
            " a 를 눌러 영상을 고르세요.".to_owned(),
        )
    } else if overview.works.iter().any(|w| w.state == Work::WaitingModel) {
        two(Line::from(" AI를 받으면 시작합니다").bold(), String::new())
    } else if let Some(left) = nothing_to_run(&overview.works) {
        two(Line::from(left).bold(), String::new())
    } else {
        two(Line::from(" 기다리는 중").bold(), String::new())
    };
    frame.render_widget(Paragraph::new(lines), area);
}

/// 고쳐야 할 것: 까닭과 그다음 할 일
fn red_box(frame: &mut Frame, area: Rect, title: String, next: &str, why: &str) {
    let block = Block::bordered()
        .border_type(BorderType::Thick)
        .border_style(Style::new().fg(Color::Red))
        .title(title.bold())
        .title_bottom(next.bold());
    let why = Paragraph::new(why)
        .red()
        .bold()
        .wrap(Wrap { trim: true })
        .block(block);
    frame.render_widget(why, area);
}

/// 남은 영상이 모두 문제이거나 일시정지면 그 수
fn nothing_to_run(works: &[WorkView]) -> Option<String> {
    let (mut problems, mut paused) = (0, 0);
    for work in works {
        match work.state {
            Work::Problem(_) => problems += 1,
            Work::Paused => paused += 1,
            Work::Waiting | Work::WaitingModel | Work::Working => return None,
        }
    }
    Some(format!(
        " 할 수 있는 일이 없습니다: 문제 {problems}, 일시정지 {paused}"
    ))
}

/// 한 줄: 묶음 표시, 상태, 된 것, 이름, 묶음. 문제면 아래에 이유.
fn work_item(work: &WorkView, view: &View, together: bool, width: usize) -> ListItem<'static> {
    let now = helpers::doing(&view.overview.progress, &work.video);
    let now = now.filter(|_| view.overview.stop.is_none());
    let (state, color) = match (&work.state, now) {
        (Work::Problem(_), _) => ("문제", Color::Red),
        (Work::Paused, _) => ("일시정지", Color::Yellow),
        (_, Some((_, Kind::Listen, _))) => ("전사 중", Color::Green),
        (_, Some((_, Kind::Translate, _))) => ("번역 중", Color::Green),
        (Work::Working, None) => ("하는 중", Color::Green),
        (Work::WaitingModel, _) => ("AI 대기", Color::Cyan),
        (Work::Waiting, None) => ("기다림", Color::Reset),
    };
    let done: Vec<String> = work
        .todo
        .iter()
        .map(|kind| {
            let name = match kind {
                Kind::Listen => "전사",
                Kind::Translate => "번역",
            };
            let mark = match now {
                _ if work.done.contains(kind) => "✓".to_owned(),
                Some((_, k, part)) if k == kind => format!("{}%", (part * 100.0) as u8),
                _ => "-".to_owned(),
            };
            format!("{name}{mark}")
        })
        .collect();
    let batch = view.overview.batches.iter().find(|b| b.id == work.batch);
    let batch = batch.map_or(String::new(), |b| {
        let count = format!(" {}/{}", b.total.saturating_sub(b.left), b.total);
        middle(&b.name, 14usize.saturating_sub(count.len())) + &count
    });
    let name_width = width.saturating_sub(1 + 9 + 15 + 14 + 1);
    let mut lines = vec![Line::from(vec![
        Span::raw(if together { "┃" } else { " " }).cyan(),
        Span::styled(fit(state, 9), Style::new().fg(color)),
        Span::raw(fit(&done.join(" "), 15)),
        Span::raw(fit(file_name(&work.video.1), name_width)),
        Span::raw(" "),
        Span::raw(fit(&batch, 14)).dim(),
    ])];
    if let Work::Problem(why) = &work.state {
        for (i, line) in wrap(why, width.saturating_sub(12).max(8))
            .into_iter()
            .enumerate()
        {
            let first = i == 0;
            lines.push(
                Line::from(format!(
                    "{}{line}",
                    if first { "       └ " } else { "         " }
                ))
                .red(),
            );
        }
    }
    ListItem::new(lines)
}

fn draw_works(frame: &mut Frame, area: Rect, state: &mut State, view: &View) {
    let block = Block::bordered().title(" 할 차례대로 ");
    let width = (block.inner(area).width as usize).saturating_sub(2);
    let works = &view.overview.works;
    let batch = state.batch.then(|| state.work(view).map(|w| w.batch));
    let items: Vec<ListItem> = works
        .iter()
        .map(|w| work_item(w, view, batch.flatten() == Some(w.batch), width))
        .collect();
    let mut list = ListState::default()
        .with_offset(state.top)
        .with_selected((!works.is_empty()).then_some(state.selected));
    let widget = List::new(items)
        .block(block)
        .highlight_symbol("> ")
        .highlight_style(PICKED);
    frame.render_stateful_widget(widget, area, &mut list);
    state.top = list.offset();
}

/// 지금 되는 키와 하는 일. 빈 묶음은 줄을 바꾸는 자리.
fn hints(state: &State, view: &View) -> Vec<Vec<(String, String)>> {
    let key = |k: &str, what: &str| (k.to_owned(), what.to_owned());
    if !view.connected {
        return vec![vec![key("q", "화면 닫기")]];
    }
    let mut first = Vec::new();
    let mut second = Vec::new();
    match state.screen {
        Screen::Main => {
            if let Some(work) = state.work(view) {
                let target = if state.batch {
                    let batch = view.overview.batches.iter().find(|b| b.id == work.batch);
                    let name = batch.map_or("", |b| &b.name);
                    format!("[묶음 {}]", middle(name, 12))
                } else {
                    "[이 영상]".to_owned()
                };
                first.push((target, String::new()));
                for (k, what, _) in state.actions(view) {
                    first.push(key(&k.to_string(), what));
                }
                first.push(key("Tab", if state.batch { "한 편" } else { "묶음" }));
            }
            second.push(key("Space", all_action(view).0));
            second.push(key("a", "영상 고르기"));
            second.push(key("o", "설정"));
            second.push(key("q", "화면 닫기"));
            second.push(key("Ctrl+Q", "완전히 끄기"));
        }
        Screen::Pick if state.pick.order.is_some() => {
            first.push(key("↑↓", "칸"));
            first.push(key("←→", "바꾸기"));
            first.push(key("Enter", "시키기"));
            first.push(key("Esc", "그만"));
            second.push(key("q", "화면 닫기"));
        }
        Screen::Pick => {
            let pick = &state.pick;
            let marked = format!("고른 {}개 시키기", pick.marks.len());
            match &pick.at {
                At::Folders => {
                    first.push(key("Enter", "열기"));
                    if state.pick.selected < view.overview.settings.folders.len() {
                        first.push(key("a", "이 폴더 전체 시키기"));
                    }
                    first.push(key("n", "폴더 더하기"));
                }
                At::Disks => first.push(key("Enter", "들어가기")),
                At::In(Place::Path(_)) => {
                    first.push(key("Enter", "들어가기"));
                    first.push(key("a", "이 폴더 더하기"));
                }
                At::In(Place::Folder(..)) => {
                    let row = pick.rows.get(pick.selected);
                    if row.is_some_and(|r| r.dir && r.can_open) {
                        first.push(key("Enter", "들어가기"));
                    } else if row.is_some_and(|r| !r.dir) {
                        first.push(key("Enter", "시키기"));
                    }
                    first.push(key("Space", "고르기"));
                    let all = if pick.marks.is_empty() {
                        "이 폴더 전체"
                    } else {
                        &marked
                    };
                    first.push(key("a", all));
                }
            }
            second.push(key("←", "위로"));
            second.push(key("Esc", "목록으로"));
            second.push(key("q", "화면 닫기"));
        }
        Screen::Settings => {
            let folders = view.overview.settings.folders.len();
            if state.setting < folders {
                first.push(key("d", "이 폴더 빼기"));
            } else {
                first.push(key("←→", "바꾸기"));
            }
            let on_model = state.setting == folders + 2 || state.setting == folders + 3;
            if let Some((label, _)) = model_action(view).filter(|_| on_model) {
                first.push(key("m", label));
            }
            second.push(key("Esc", "목록으로"));
            second.push(key("q", "화면 닫기"));
        }
    }
    vec![first, second]
}

fn hint_lines(groups: &[Vec<(String, String)>], width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for group in groups.iter().filter(|g| !g.is_empty()) {
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut used = 0;
        for (key, what) in group {
            let gap = usize::from(!what.is_empty());
            let len = key.width() + gap + what.width() + 2;
            if used + len > width && used > 0 {
                lines.push(Line::from(std::mem::take(&mut spans)));
                used = 0;
            }
            used += len;
            spans.push(Span::raw(" "));
            spans.push(key.clone().cyan().bold());
            spans.push(Span::raw(format!("{}{what} ", " ".repeat(gap))));
        }
        lines.push(Line::from(spans));
    }
    lines
}
