//! 그리기: 영상 고르기, 시키기 창, 설정.

use client::View;
use client::contract::{Kind, Model, ModelState, Place, Row};
use ratatui::Frame;
use ratatui::layout::{Constraint, Margin, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph};

use crate::draw::PICKED;
use crate::pick::{At, Order, Pick, spoken_choices};
use crate::state::State;
use crate::text::{file_name, fit, lang_name, middle, model_size, size};

fn list(
    frame: &mut Frame,
    area: Rect,
    block: Block,
    items: Vec<ListItem>,
    selected: usize,
    top: &mut usize,
    // 커서 아래로 늘 보이는 줄 수
    below: usize,
) {
    let mut state = ListState::default()
        .with_offset(*top)
        .with_selected(Some(selected));
    let widget = List::new(items)
        .block(block)
        .scroll_padding(below)
        .highlight_symbol("> ")
        .highlight_style(PICKED);
    frame.render_stateful_widget(widget, area, &mut state);
    *top = state.offset();
}

fn title(pick: &Pick, view: &View, width: usize) -> String {
    let place = match &pick.at {
        At::Folders => "영상 고르기: 등록한 폴더".to_owned(),
        At::Disks => "폴더 더하기: 디스크".to_owned(),
        At::In(Place::Path(path)) => format!("폴더 더하기: {path}"),
        At::In(Place::Folder(id, dir)) => {
            let folders = &view.overview.settings.folders;
            let root = folders.iter().find(|f| f.id == *id);
            let root = root.map_or("", |f| file_name(&f.path));
            if dir.is_empty() {
                format!("영상 고르기: {root}")
            } else {
                format!("영상 고르기: {root}/{dir}")
            }
        }
    };
    format!(" {} ", middle(&place, width))
}

fn row_item(pick: &Pick, row: &Row, language: &str, width: usize) -> ListItem<'static> {
    let mark = match pick.target(row) {
        Some(t) if pick.marks.contains(&t) => "[x] ",
        Some(_) => "[ ] ",
        None => "    ",
    };
    let line = if row.dir {
        let name = middle(&row.name, width.saturating_sub(5));
        Line::from(vec![Span::raw(mark), format!("{name}/").blue().bold()])
    } else {
        let mut subs = Vec::new();
        if row.source {
            subs.push("다른 말".to_owned());
        }
        if row.translated {
            subs.push(lang_name(language));
        }
        if row.subtitle {
            subs.push("자막".to_owned());
        }
        let name_width = width.saturating_sub(4 + 10 + 19);
        Line::from(vec![
            Span::raw(mark),
            Span::raw(fit(&row.name, name_width)),
            Span::raw(format!("{:>9} ", size(row.size))).dim(),
            Span::raw(fit(&subs.join(" "), 19)).green(),
        ])
    };
    ListItem::new(if row.can_open { line } else { line.dim() })
}

pub fn pick(frame: &mut Frame, area: Rect, state: &mut State, view: &View) {
    let pick = &mut state.pick;
    let width = (area.width as usize).saturating_sub(4);
    let folders = &view.overview.settings.folders;
    let language = &view.overview.settings.language;
    let mut items: Vec<ListItem> = match pick.at {
        At::Folders => folders
            .iter()
            .map(|f| ListItem::new(middle(&f.path, width)))
            .chain([ListItem::new("+ 폴더 더하기".cyan())])
            .collect(),
        At::Disks => pick
            .disks
            .iter()
            .map(|d| ListItem::new(middle(&format!("{}  ({})", d.name, d.path), width)))
            .collect(),
        At::In(_) => pick
            .rows
            .iter()
            .map(|row| row_item(pick, row, language, width))
            .collect(),
    };
    if pick.loading {
        items.push(ListItem::new("읽는 중…".dim()));
    } else if items.is_empty() {
        items.push(ListItem::new("비어 있습니다".dim()));
    }
    let mut block = Block::bordered().title(title(pick, view, width.saturating_sub(16)));
    if !pick.marks.is_empty() {
        let count = format!(" 고른 것 {}개 ", pick.marks.len());
        block = block.title(Line::from(count.cyan().bold()).right_aligned());
    }
    let selected = pick.selected;
    list(frame, area, block, items, selected, &mut pick.top, 0);
    if let Some(order) = &pick.order {
        order_box(frame, area, order);
    }
}

fn order_box(frame: &mut Frame, area: Rect, order: &Order) {
    let area = area.centered(Constraint::Max(60), Constraint::Max(8));
    let width = (area.width as usize).saturating_sub(4);
    let mut lines = vec![
        Line::from(format!(" {}", middle(&order.what, width))).bold(),
        Line::default(),
    ];
    for (i, (name, value)) in order.fields().into_iter().enumerate() {
        let line = Line::from(format!(" {}  < {} >", fit(name, 12), value));
        lines.push(if i == order.field {
            line.style(PICKED)
        } else {
            line
        });
    }
    // 양옆 한 칸까지 지운다. 걸쳐 있는 넓은 글자가 창의 테두리를 가린다.
    frame.render_widget(Clear, area.outer(Margin::new(1, 0)));
    let block = Block::bordered().title(" 시키기 ".bold());
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// 창의 고르기와 같은 글. 자막을 만들 수 없는 PC 에서는 이름만.
fn model(model: &Model, unfit: bool) -> String {
    let title = &model.title;
    if unfit {
        return title.clone();
    }
    let title = if model.recommended {
        format!("{title} (권장)")
    } else {
        title.clone()
    };
    if !model.fits {
        return format!("{title} · 이 그래픽카드에는 큽니다");
    }
    match model.state {
        ModelState::Ready => title,
        ModelState::Downloading => {
            let part = model.received * 100 / model.size.max(1);
            format!("{title} · 받는 중 {part}%")
        }
        ModelState::Missing | ModelState::Failed(_) => {
            format!("{title} · 받기 {}", model_size(model.size))
        }
    }
}

pub fn settings(frame: &mut Frame, area: Rect, state: &mut State, view: &View) {
    let settings = &view.overview.settings;
    let width = (area.width as usize).saturating_sub(4);
    let folders = settings.folders.len();
    let mut items = vec![ListItem::new("등록한 폴더".bold())];
    for folder in &settings.folders {
        items.push(ListItem::new(format!("  {}", middle(&folder.path, width))));
    }
    if folders == 0 {
        items.push(ListItem::new("  없음 (영상 고르기에서 더합니다)".dim()));
    }
    items.push(ListItem::new(""));
    let row = |name: &str, value: String| ListItem::new(format!("{}  < {value} >", fit(name, 22)));
    items.push(row("처음 보이는 번역할 말", lang_name(&settings.language)));
    // 지금 AI 가 모르는 말이면 시키기 창처럼 맨 앞의 것이 보인다.
    let spoken = spoken_choices(&view.overview.listen_languages);
    let now = spoken.iter().find(|l| **l == settings.spoken);
    let now = now.or(spoken.first());
    items.push(row(
        "영상에서 쓰는 말",
        now.map_or_else(String::new, |l| lang_name(l)),
    ));
    let models = &view.overview.progress.models;
    let unfit = models.unfit.is_some();
    let kinds = [
        ("전사 AI (말을 글로)", Kind::Listen),
        ("번역 AI", Kind::Translate),
    ];
    for (label, kind) in kinds {
        let found = models.all.iter().find(|m| m.kind == kind && m.using);
        items.push(row(
            label,
            found.map_or_else(String::new, |m| model(m, unfit)),
        ));
    }
    items.push(ListItem::new(""));
    items.push(ListItem::new("고급 설정".bold()));
    let remote = if settings.remote { "켬" } else { "끔" };
    items.push(row("다른 PC 에서 제어", remote.to_owned()));
    let own = settings.instructions.as_deref();
    let own = own.is_some_and(|text| !text.trim().is_empty());
    let written = match models.style {
        None => "쓰지 않음",
        Some(_) if own => "직접 쓴 것",
        Some(_) => "기본",
    };
    items.push(ListItem::new(format!(
        "{}    {written}",
        fit("번역 지시", 22)
    )));
    // 항목 번호를 줄 번호로: 제목과 빈 줄을 건너뛴다.
    let at = state.setting.min(folders + 4);
    let at = if at < folders {
        at + 1
    } else {
        let advanced = if at == folders + 4 { 2 } else { 0 };
        at + 2 + usize::from(folders == 0) + advanced
    };
    let block = Block::bordered().title(" 설정 ");
    list(frame, area, block, items, at, &mut state.setting_top, 1);
}
