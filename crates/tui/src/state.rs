//! 상태와 키. 상태 + 키 + 모습 -> 새 상태 + 시킬 것. 그리기도 기다리기도 모른다.

use std::time::{Duration, Instant};

use client::View;
use client::contract::{Answer, Ask, Button, Change, Scope, WorkView};
use client::contract::{Kind, Model, ModelState, Stop, Video};
use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::pick::{Pick, spoken_choices};
use crate::text::{latin, model_size};

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Ask(Ask),
    /// 화면 나가기
    Leave,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Screen {
    #[default]
    Main,
    Pick,
    Settings,
}

#[derive(Debug, Default)]
pub struct State {
    pub screen: Screen,
    /// 일 목록의 커서. 차례가 바뀌어도 `on` 영상을 따라간다.
    pub selected: usize,
    pub on: Option<Video>,
    /// 켜면 고른 영상이 아니라 그 묶음 전체에 시킨다.
    pub batch: bool,
    pub pick: Pick,
    /// 설정 화면의 커서: 폴더들, 번역할 말, 영상의 말, 전사 모델, 번역 모델, 다른 PC
    pub setting: usize,
    /// 다음 키를 누르기 전까지 보이는 한 줄
    pub message: Option<String>,
    /// 방금 허용한 기기
    allowed: Option<(String, u16)>,
    connected: bool,
    /// 목록이 어디부터 보이는지. 그리기가 고친다.
    pub top: usize,
    pub setting_top: usize,
    /// 모델 키를 마지막으로 받은 때
    model_key: Option<Instant>,
}

/// 커서를 옮기는 키면 새 자리
pub(crate) fn moved(key: KeyCode, at: usize, len: usize) -> Option<usize> {
    let last = len.saturating_sub(1);
    Some(match key {
        KeyCode::Up => at.saturating_sub(1),
        KeyCode::Down => (at + 1).min(last),
        KeyCode::PageUp => at.saturating_sub(10),
        KeyCode::PageDown => (at + 10).min(last),
        KeyCode::Home => 0,
        KeyCode::End => last,
        _ => return None,
    })
}

/// 왼쪽이면 앞의 것, 아니면 다음 것. 바뀌는 것이 없으면 없다.
fn turned(all: &[String], now: &str, key: KeyCode) -> Option<String> {
    let step = if key == KeyCode::Left {
        all.len().checked_sub(1)?
    } else {
        1
    };
    let at = all.iter().position(|item| item == now);
    let next = all.get(at.map_or(0, |i| (i + step) % all.len()))?;
    (next != now).then(|| next.clone())
}

/// 전체에 대고 지금 누를 수 있는 것
pub fn all_action(view: &View) -> (&'static str, Ask) {
    match view.overview.stop {
        None if client::resting(&view.overview) => ("전체 이어서", Ask::Resume(Scope::All)),
        None => ("전체 일시정지", Ask::Pause(Scope::All)),
        Some(Stop::User | Stop::Pc(_)) => ("전체 이어서", Ask::Resume(Scope::All)),
    }
}

/// 받는 중이면 받는 것, 아니면 쓰는 것
pub fn wanted(view: &View) -> Vec<&Model> {
    let fetching = &view.overview.settings.fetching;
    let all = &view.overview.progress.models.all;
    all.iter()
        .filter(|model| {
            if fetching.is_empty() {
                model.using
            } else {
                fetching.contains(&model.name)
            }
        })
        .collect()
}

pub fn model_action(view: &View) -> Option<(&'static str, Ask)> {
    if !view.overview.settings.fetching.is_empty() {
        return Some(("그만두기", Ask::StopDownload));
    }
    if view.overview.progress.models.unfit.is_some() {
        return None;
    }
    let missing: Vec<_> = wanted(view)
        .into_iter()
        .filter(|model| model.state != ModelState::Ready)
        .collect();
    let failed = missing
        .iter()
        .any(|model| matches!(model.state, ModelState::Failed(_)));
    let names: Vec<_> = missing.iter().map(|model| model.name.clone()).collect();
    (!names.is_empty()).then(|| {
        let label = if failed { "다시 받기" } else { "받기" };
        (label, Ask::Download(names))
    })
}

impl State {
    /// 지금 커서가 있는 일
    pub fn work<'a>(&self, view: &'a View) -> Option<&'a WorkView> {
        view.overview.works.get(self.selected)
    }

    /// 처음 보는 기기가 기다리면: 번호, 이름, 숫자
    pub fn knock<'a>(&self, view: &'a View) -> Option<&'a (String, String, u16)> {
        let knock = view.knock.as_ref();
        knock.filter(|(device, _, number)| {
            self.allowed
                .as_ref()
                .is_none_or(|(d, n)| d != device || n != number)
        })
    }

    /// 고른 영상(또는 묶음)에 지금 누를 수 있는 것: 키, 이름, 시킬 것
    pub fn actions(&self, view: &View) -> Vec<(char, &'static str, Ask)> {
        let Some(work) = self.work(view) else {
            return Vec::new();
        };
        let (scope, can) = if self.batch {
            let batches = &view.overview.batches;
            let batch = batches.iter().find(|b| b.id == work.batch);
            (
                Scope::Batch(work.batch),
                batch.map_or(&[][..], |b| &b.can[..]),
            )
        } else {
            (Scope::Video(work.video.clone()), &work.can[..])
        };
        let mut actions = vec![
            (Button::Pause, 'p', "일시정지", Ask::Pause(scope.clone())),
            (Button::Resume, 'r', "이어서", Ask::Resume(scope.clone())),
            (Button::Cancel, 'c', "취소", Ask::Cancel(scope.clone())),
            (Button::First, 'f', "먼저", Ask::First(scope)),
        ];
        // 다시 시도와 목록에서 빼기는 한 편에만 있다.
        if !self.batch {
            let video = work.video.clone();
            actions.push((Button::Retry, 't', "다시 시도", Ask::Retry(video.clone())));
            actions.push((Button::Skip, 's', "목록에서 빼기", Ask::Skip(video)));
        }
        actions
            .into_iter()
            .filter(|(button, ..)| can.contains(button))
            .map(|(_, key, name, ask)| (key, name, ask))
            .collect()
    }

    fn follow(&mut self, view: &View) {
        let works = &view.overview.works;
        let found = works
            .iter()
            .position(|w| Some(&w.video) == self.on.as_ref());
        self.selected = found.unwrap_or(self.selected.min(works.len().saturating_sub(1)));
        self.on = works.get(self.selected).map(|w| w.video.clone());
    }

    /// 모습이 바뀌었을 때
    pub fn update(&mut self, view: &View) -> Vec<Cmd> {
        self.follow(view);
        if view.knock.is_none() {
            self.allowed = None;
        }
        // 다시 붙으면 보던 곳만 다시 둘러본다.
        let back = view.connected && !self.connected;
        self.connected = view.connected;
        if back && self.screen == Screen::Pick {
            return self.pick.reload();
        }
        Vec::new()
    }

    pub fn key(&mut self, key: KeyCode, held: KeyModifiers, view: &View) -> Vec<Cmd> {
        let key = match key {
            KeyCode::Char(c) => KeyCode::Char(latin(c)),
            other => other,
        };
        self.follow(view);
        self.message = None;
        if !view.connected {
            return if key == KeyCode::Char('q')
                || (key == KeyCode::Char('c') && held.contains(KeyModifiers::CONTROL))
            {
                vec![Cmd::Leave]
            } else {
                vec![]
            };
        }
        if held.contains(KeyModifiers::CONTROL) {
            return match key {
                KeyCode::Char('c') => vec![Cmd::Leave],
                KeyCode::Char('q') if self.screen == Screen::Main => vec![Cmd::Ask(Ask::Quit)],
                _ => Vec::new(),
            };
        }
        match key {
            KeyCode::Char('q') => return vec![Cmd::Leave],
            KeyCode::Char('m') => {
                // 눌러 두면 같은 키가 이어 온다. 터미널은 흔히 반복을 따로 알리지 않는다.
                let last = self.model_key.replace(Instant::now());
                if last.is_some_and(|last| last.elapsed() < Duration::from_secs(1)) {
                    return Vec::new();
                }
                return model_action(view)
                    .map(|(_, ask)| Cmd::Ask(ask))
                    .into_iter()
                    .collect();
            }
            KeyCode::Char('y') => {
                if let Some((device, _, number)) = self.knock(view) {
                    let device = device.clone();
                    self.allowed = Some((device.clone(), *number));
                    return vec![Cmd::Ask(Ask::Allow { device })];
                }
            }
            _ => {}
        }
        match self.screen {
            Screen::Main => self.main_key(key, view),
            Screen::Pick => {
                let (commands, leave) = self.pick.key(key, view);
                // 자막을 만들 수 없는 PC 에서는 시키기 창이 열리지 않는다.
                if view.overview.progress.models.unfit.is_some() && self.pick.order.take().is_some()
                {
                    self.message = Some("자막을 만들 수 없는 PC입니다".to_owned());
                }
                if leave {
                    self.screen = Screen::Main;
                }
                commands
            }
            Screen::Settings => self.setting_key(key, view),
        }
    }

    fn main_key(&mut self, key: KeyCode, view: &View) -> Vec<Cmd> {
        if let Some(at) = moved(key, self.selected, view.overview.works.len()) {
            self.selected = at;
            self.on = view.overview.works.get(at).map(|w| w.video.clone());
            return Vec::new();
        }
        match key {
            KeyCode::Tab => self.batch = !self.batch,
            KeyCode::Char(' ') => return vec![Cmd::Ask(all_action(view).1)],
            KeyCode::Char('a') => {
                self.screen = Screen::Pick;
                self.pick = Pick::default();
            }
            KeyCode::Char('o') => {
                self.screen = Screen::Settings;
                self.setting = 0;
            }
            KeyCode::Char(c) => {
                let action = self.actions(view).into_iter().find(|a| a.0 == c);
                return action.map(|a| Cmd::Ask(a.2)).into_iter().collect();
            }
            _ => {}
        }
        Vec::new()
    }

    fn setting_key(&mut self, key: KeyCode, view: &View) -> Vec<Cmd> {
        let settings = &view.overview.settings;
        let folders = settings.folders.len();
        self.setting = self.setting.min(folders + 4);
        if let Some(at) = moved(key, self.setting, folders + 5) {
            self.setting = at;
            return Vec::new();
        }
        let change = |change| vec![Cmd::Ask(Ask::Set(change))];
        let turn = matches!(key, KeyCode::Left | KeyCode::Right | KeyCode::Enter);
        match key {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('o') => self.screen = Screen::Main,
            KeyCode::Char('d') | KeyCode::Delete if self.setting < folders => {
                let id = settings.folders[self.setting].id;
                return vec![Cmd::Ask(Ask::RemoveFolder { id })];
            }
            _ if turn && self.setting == folders => {
                let all = &view.overview.translate_languages;
                if let Some(next) = turned(all, &settings.language, key) {
                    return change(Change::Language(next));
                }
            }
            _ if turn && self.setting == folders + 1 => {
                let all = spoken_choices(&view.overview.listen_languages);
                // 한 가지 말만 아는 AI 면 고를 것이 없다.
                if all.len() > 1
                    && let Some(next) = turned(&all, &settings.spoken, key)
                {
                    return change(Change::Spoken(next));
                }
            }
            _ if turn && self.setting > folders + 1 && self.setting < folders + 4 => {
                let (kind, make): (_, fn(String) -> Change) = if self.setting == folders + 2 {
                    (Kind::Listen, Change::Listen)
                } else {
                    (Kind::Translate, Change::Translate)
                };
                let models = &view.overview.progress.models.all;
                // 그래픽카드에 큰 것은 건너뛴다.
                let choices = models
                    .iter()
                    .filter(|model| model.kind == kind && (model.fits || model.using));
                let now = choices.clone().find(|model| model.using);
                let all: Vec<_> = choices.map(|model| model.name.clone()).collect();
                if let Some(next) = turned(&all, now.map_or("", |model| &model.name), key) {
                    return change(make(next));
                }
            }
            _ if turn && self.setting == folders + 4 => {
                return change(Change::Remote(!settings.remote));
            }
            _ => {}
        }
        Vec::new()
    }

    /// 시킨 것의 답
    pub fn reply(&mut self, ask: &Ask, result: Result<Answer, String>, view: &View) -> Vec<Cmd> {
        let answer = match result {
            Ok(answer) => answer,
            Err(why) => {
                if matches!(ask, Ask::Browse { .. } | Ask::Disks) {
                    self.pick.failed();
                }
                if matches!(ask, Ask::Allow { .. }) {
                    self.allowed = None;
                }
                self.message = Some(why);
                return Vec::new();
            }
        };
        match (ask, answer) {
            (Ask::Browse { place, skip, .. }, Answer::List { rows, more }) => {
                return self.pick.listed(place, *skip, rows, more);
            }
            (Ask::Disks, Answer::Disks(disks)) => self.pick.got_disks(disks),
            (Ask::AddFolder { .. }, Answer::Folder(id)) => {
                self.message = Some("폴더를 더했습니다".to_owned());
                if self.screen == Screen::Pick {
                    return self.pick.added(id);
                }
            }
            (Ask::Order { .. }, answer) => {
                self.message = Some(match answer {
                    Answer::Note(note) => note,
                    Answer::Fetching(bytes) => {
                        let size = model_size(bytes);
                        format!("줄에 넣었습니다. AI {size}를 받고 시작합니다")
                    }
                    _ => "줄에 넣었습니다".to_owned(),
                });
                if self.screen == Screen::Pick {
                    self.screen = Screen::Main;
                }
            }
            (Ask::Allow { .. }, _) => self.message = Some("허용했습니다".to_owned()),
            (Ask::RemoveFolder { .. }, _) => {
                let folders = view.overview.settings.folders.len();
                self.setting = self.setting.min(folders);
            }
            (Ask::Quit, _) => return vec![Cmd::Leave],
            _ => {}
        }
        Vec::new()
    }
}
