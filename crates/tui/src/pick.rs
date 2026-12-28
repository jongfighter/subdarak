//! 영상 고르기: 폴더 둘러보기, 폴더 더하기, 시키기. 상태와 키만 있다.

use client::View;
use client::contract::{AUTO, Ask, Disk, Kind, Place, Row, Target, Video};
use ratatui::crossterm::event::KeyCode;

use crate::state::{Cmd, moved};
use crate::text::{file_name, lang_name};

#[derive(Debug, Default, Clone, PartialEq)]
pub enum At {
    /// 등록한 폴더들
    #[default]
    Folders,
    /// 폴더를 더하려고 보는 디스크 목록
    Disks,
    /// `Place::Path` 면 폴더를 더하는 중
    In(Place),
}

pub const WHAT: [&str; 3] = ["전사", "번역", "전사 + 번역"];
/// 목록 끝에서 이만큼 가까워지면 다음 200개를 받는다.
const AHEAD: usize = 20;

/// 영상에서 쓰는 말로 고를 수 있는 것: 자주 쓰는 말이 앞이다.
pub fn spoken_choices(known: &[String]) -> Vec<String> {
    let first = ["auto", "ja", "en", "ko", "zh"];
    let mut languages: Vec<String> = first
        .iter()
        .filter_map(|code| known.iter().find(|l| l == code).cloned())
        .collect();
    let rest = known.iter().filter(|l| !first.contains(&l.as_str()));
    languages.extend(rest.cloned());
    languages
}

/// 시키기 창
#[derive(Debug, Clone)]
pub struct Order {
    pub targets: Vec<Target>,
    pub what: String,
    pub field: usize,
    pub todo: usize,
    pub from: usize,
    pub languages: Vec<String>,
    pub to: usize,
    /// 번역할 말로 고를 수 있는 것
    pub into: Vec<String>,
    pub redo: bool,
}

impl Order {
    fn new(targets: Vec<Target>, view: &View) -> Self {
        let what = match &targets[..] {
            [Target::Folder(id, dir)] if dir.is_empty() => {
                let folders = &view.overview.settings.folders;
                let path = folders.iter().find(|f| f.id == *id);
                format!("폴더 전체  {}", path.map_or("", |f| file_name(&f.path)))
            }
            [Target::Folder(_, dir)] => format!("폴더 전체  {}", file_name(dir)),
            [Target::Video(Video(_, path))] => file_name(path).to_owned(),
            many => format!("고른 {}개", many.len()),
        };
        let languages = spoken_choices(&view.overview.listen_languages);
        let spoken = &view.overview.settings.spoken;
        let from = languages.iter().position(|l| l == spoken).unwrap_or(0);
        let into = view.overview.translate_languages.clone();
        let language = &view.overview.settings.language;
        let to = into.iter().position(|l| l == language).unwrap_or(0);
        Self {
            targets,
            what,
            field: 0,
            todo: 2,
            from,
            languages,
            to,
            into,
            redo: false,
        }
    }

    /// 창의 네 줄: 이름과 고른 값
    pub fn fields(&self) -> [(&'static str, String); 4] {
        [
            ("할 일", WHAT[self.todo].to_owned()),
            (
                "영상의 말",
                self.languages.get(self.from).map_or_else(String::new, |l| {
                    let auto = self.languages.iter().any(|l| l == AUTO);
                    lang_name(l) + if auto { "" } else { " (자동 없음)" }
                }),
            ),
            (
                "번역할 말",
                self.into
                    .get(self.to)
                    .map_or_else(String::new, |l| lang_name(l)),
            ),
            (
                "이미 된 것도",
                if self.redo { "다시" } else { "건너뜀" }.to_owned(),
            ),
        ]
    }

    fn ask(&self) -> Ask {
        let todo = match self.todo {
            0 => vec![Kind::Listen],
            1 => vec![Kind::Translate],
            _ => vec![Kind::Listen, Kind::Translate],
        };
        let to = if todo.contains(&Kind::Translate) {
            self.into.get(self.to).cloned()
        } else {
            None
        };
        Ask::Order {
            targets: self.targets.clone(),
            todo,
            redo: self.redo,
            from: self.languages.get(self.from).cloned().unwrap_or_default(),
            to,
        }
    }

    fn change(&mut self, forward: bool) {
        let turn = |at: usize, len: usize| (at + if forward { 1 } else { len - 1 }) % len;
        match self.field {
            0 => self.todo = turn(self.todo, WHAT.len()),
            1 if !self.languages.is_empty() => self.from = turn(self.from, self.languages.len()),
            1 => {}
            2 if !self.into.is_empty() => self.to = turn(self.to, self.into.len()),
            2 => {}
            _ => self.redo = !self.redo,
        }
    }
}

#[derive(Debug, Default)]
pub struct Pick {
    pub at: At,
    /// 지나온 곳과 그때의 커서
    back: Vec<(At, usize)>,
    pub rows: Vec<Row>,
    pub disks: Vec<Disk>,
    pub more: bool,
    pub loading: bool,
    pub selected: usize,
    pub top: usize,
    pub marks: Vec<Target>,
    pub order: Option<Order>,
}

/// 안쪽 위치 잇기
fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else if dir.ends_with(['/', '\\']) {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

impl Pick {
    /// 고르기 표시를 할 수 있는 줄이면 그 대상
    pub fn target(&self, row: &Row) -> Option<Target> {
        let At::In(Place::Folder(id, dir)) = &self.at else {
            return None;
        };
        let path = join(dir, &row.name);
        match (row.dir, row.can_open) {
            (true, false) => None,
            (true, true) => Some(Target::Folder(*id, path)),
            (false, _) => Some(Target::Video(Video(*id, path))),
        }
    }

    fn len(&self, view: &View) -> usize {
        match self.at {
            // 끝 줄은 "폴더 더하기"
            At::Folders => view.overview.settings.folders.len() + 1,
            At::Disks => self.disks.len(),
            At::In(_) => self.rows.len(),
        }
    }

    fn load(&mut self) -> Vec<Cmd> {
        let ask = match &self.at {
            At::Folders => None,
            At::Disks => Some(Ask::Disks),
            At::In(place) => Some(Ask::Browse {
                place: place.clone(),
                skip: self.rows.len(),
                to: None,
            }),
        };
        self.loading = ask.is_some();
        ask.map(Cmd::Ask).into_iter().collect()
    }

    pub fn reload(&mut self) -> Vec<Cmd> {
        self.rows.clear();
        self.load()
    }

    fn more_if_near(&mut self) -> Vec<Cmd> {
        if self.more && !self.loading && self.selected + AHEAD >= self.rows.len() {
            return self.load();
        }
        Vec::new()
    }

    fn go(&mut self, at: At, selected: usize) -> Vec<Cmd> {
        self.at = at;
        self.selected = selected;
        self.top = 0;
        self.more = false;
        self.disks.clear();
        self.reload()
    }

    fn enter(&mut self, at: At) -> Vec<Cmd> {
        self.back.push((self.at.clone(), self.selected));
        self.go(at, 0)
    }

    pub fn listed(&mut self, place: &Place, skip: usize, rows: Vec<Row>, more: bool) -> Vec<Cmd> {
        // 그새 다른 곳으로 갔으면 버린다.
        if !matches!(&self.at, At::In(here) if here == place) || skip != self.rows.len() {
            return Vec::new();
        }
        self.rows.extend(rows);
        self.more = more;
        self.loading = false;
        self.more_if_near()
    }

    pub fn got_disks(&mut self, disks: Vec<Disk>) {
        if self.at == At::Disks {
            self.disks = disks;
            self.loading = false;
        }
    }

    pub fn failed(&mut self) {
        self.loading = false;
        self.more = false;
    }

    /// 방금 더한 폴더의 안으로
    pub fn added(&mut self, id: u32) -> Vec<Cmd> {
        self.back = vec![(At::Folders, 0)];
        self.go(At::In(Place::Folder(id, String::new())), 0)
    }

    /// 시킬 것과, 고르기를 닫는지
    pub fn key(&mut self, key: KeyCode, view: &View) -> (Vec<Cmd>, bool) {
        if let Some(order) = &mut self.order {
            match key {
                KeyCode::Up => order.field = order.field.saturating_sub(1),
                KeyCode::Down => order.field = (order.field + 1).min(3),
                KeyCode::Left => order.change(false),
                KeyCode::Right => order.change(true),
                KeyCode::Enter => return (vec![Cmd::Ask(order.ask())], false),
                KeyCode::Esc | KeyCode::Backspace => self.order = None,
                _ => {}
            }
            return (Vec::new(), false);
        }
        if let Some(at) = moved(key, self.selected, self.len(view)) {
            self.selected = at;
            return (self.more_if_near(), false);
        }
        let commands = match key {
            KeyCode::Esc => return (Vec::new(), true),
            KeyCode::Left | KeyCode::Backspace => match self.back.pop() {
                Some((at, selected)) => self.go(at, selected),
                None => return (Vec::new(), true),
            },
            KeyCode::Enter => self.open(view, true),
            KeyCode::Right => self.open(view, false),
            KeyCode::Char(' ') => {
                self.mark(view);
                self.more_if_near()
            }
            KeyCode::Char('n') if self.at == At::Folders => self.enter(At::Disks),
            KeyCode::Char('a') => self.all(view),
            _ => Vec::new(),
        };
        (commands, false)
    }

    fn open(&mut self, view: &View, may_order: bool) -> Vec<Cmd> {
        match &self.at {
            At::Folders => match view.overview.settings.folders.get(self.selected) {
                Some(folder) => {
                    let place = Place::Folder(folder.id, String::new());
                    self.enter(At::In(place))
                }
                None => self.enter(At::Disks),
            },
            At::Disks => match self.disks.get(self.selected) {
                Some(disk) => {
                    let place = Place::Path(disk.path.clone());
                    self.enter(At::In(place))
                }
                None => Vec::new(),
            },
            At::In(place) => {
                let Some(row) = self.rows.get(self.selected) else {
                    return Vec::new();
                };
                if row.dir && row.can_open {
                    let inner = match place {
                        Place::Folder(id, dir) => Place::Folder(*id, join(dir, &row.name)),
                        Place::Path(path) => Place::Path(join(path, &row.name)),
                    };
                    return self.enter(At::In(inner));
                }
                if may_order && !row.dir {
                    let one = self.target(row);
                    let targets = if self.marks.is_empty() {
                        one.into_iter().collect()
                    } else {
                        self.marks.clone()
                    };
                    if !targets.is_empty() {
                        self.order = Some(Order::new(targets, view));
                    }
                }
                Vec::new()
            }
        }
    }

    fn mark(&mut self, view: &View) {
        let Some(target) = self.rows.get(self.selected).and_then(|r| self.target(r)) else {
            return;
        };
        match self.marks.iter().position(|t| *t == target) {
            Some(i) => {
                self.marks.remove(i);
            }
            None => self.marks.push(target),
        }
        self.selected = (self.selected + 1).min(self.len(view).saturating_sub(1));
    }

    /// `a`: 고른 것, 고른 것이 없으면 이 폴더 전체. 폴더를 더하는 중이면 이 폴더 더하기.
    fn all(&mut self, view: &View) -> Vec<Cmd> {
        let targets = match &self.at {
            At::Folders => {
                let folder = view.overview.settings.folders.get(self.selected);
                folder
                    .map(|f| Target::Folder(f.id, String::new()))
                    .into_iter()
                    .collect()
            }
            At::Disks => Vec::new(),
            At::In(Place::Path(path)) => {
                return vec![Cmd::Ask(Ask::AddFolder { path: path.clone() })];
            }
            At::In(Place::Folder(id, dir)) if self.marks.is_empty() => {
                vec![Target::Folder(*id, dir.clone())]
            }
            At::In(Place::Folder(..)) => self.marks.clone(),
        };
        if !targets.is_empty() {
            self.order = Some(Order::new(targets, view));
        }
        Vec::new()
    }
}
