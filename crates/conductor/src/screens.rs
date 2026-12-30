use std::collections::{HashMap, HashSet};

use contract::{
    Answer, BatchView, Button, Device, HelperState, Overview, Progress, Settings,
    State as WorkState, Tell, Video, WorkView,
};
use ports::{Boxes, Media, Store};
use tokio::sync::mpsc::UnboundedSender;

use crate::{State, queue::buttons};

pub(crate) struct Screen {
    pub tx: UnboundedSender<Tell>,
    pub device: Option<String>,
}

pub(crate) struct Pending {
    pub name: String,
    pub number: u16,
    pub screens: Vec<u64>,
}

impl State {
    pub fn send(&self, screen: u64, tell: Tell) {
        if let Some(screen) = self.screens.get(&screen) {
            let _ = screen.tx.send(tell);
        }
    }

    pub fn reply(&self, screen: u64, id: u64, result: Result<Answer, String>) {
        self.send(screen, Tell::Reply { id, result });
    }

    pub fn broadcast(&self, tell: Tell) {
        for screen in self
            .screens
            .values()
            .filter(|screen| screen.device.is_some())
        {
            let _ = screen.tx.send(tell.clone());
        }
    }

    pub fn hello<B: Boxes>(
        &mut self,
        screen: u64,
        id: u64,
        device: String,
        name: String,
        boxes: &B,
    ) {
        if device.is_empty()
            || device == "local"
            || self.settings.devices.iter().any(|known| known.id == device)
        {
            if let Some(connection) = self.screens.get_mut(&screen) {
                connection.device = Some(device);
            }
            self.reply(screen, id, Ok(Answer::Done));
            self.send(screen, Tell::Overview(self.overview(boxes)));
            if let Some(knock) = self.knock() {
                self.send(screen, knock);
            }
        } else {
            let pending = self
                .pending
                .entry(device.clone())
                .or_insert_with(|| Pending {
                    name: name.clone(),
                    number: fastrand::u16(1000..=9999),
                    screens: Vec::new(),
                });
            if !pending.screens.contains(&screen) {
                pending.screens.push(screen);
            }
            let number = pending.number;
            self.reply(screen, id, Ok(Answer::Number(number)));
            self.broadcast(Tell::Knock {
                device,
                name,
                number,
            });
        }
    }

    // 화면을 뒤늦게 열어도 기다리는 기기가 보인다.
    fn knock(&self) -> Option<Tell> {
        self.pending
            .iter()
            .next()
            .map(|(device, pending)| Tell::Knock {
                device: device.clone(),
                name: pending.name.clone(),
                number: pending.number,
            })
    }

    pub fn allow<S: Store, M: Media, B: Boxes>(
        &mut self,
        device: String,
        store: &S,
        media: &M,
        boxes: &B,
    ) -> Result<(), String> {
        let pending = self.pending.get(&device).ok_or("연결 요청이 없습니다")?;
        let mut settings = self.settings.clone();
        settings.devices.push(Device {
            id: device.clone(),
            name: pending.name.clone(),
        });
        self.persist_settings(settings, store, media, boxes)?;
        if let Some(pending) = self.pending.get_mut(&device) {
            for id in std::mem::take(&mut pending.screens) {
                if let Some(screen) = self.screens.get_mut(&id) {
                    screen.device = Some(device.clone());
                }
                self.send(id, Tell::Overview(self.overview(boxes)));
            }
        }
        Ok(())
    }

    pub fn overview<B: Boxes>(&self, boxes: &B) -> Overview {
        // 차례대로 하므로 모델을 기다리는 일 뒤의 것도 함께 기다린다.
        let mut blocked = false;
        let works: Vec<_> = self
            .queue
            .works
            .iter()
            .map(|work| {
                let state = if let Some(reason) = &work.problem {
                    WorkState::Problem(reason.clone())
                } else if work.paused {
                    WorkState::Paused
                } else if self.working(&work.video) {
                    WorkState::Working
                } else if blocked || self.waiting_model(work) {
                    blocked = true;
                    WorkState::WaitingModel
                } else {
                    WorkState::Waiting
                };
                WorkView {
                    video: work.video.clone(),
                    batch: work.batch,
                    todo: work.todo.clone(),
                    from: work.from.clone(),
                    auto: work.auto && work.from != contract::AUTO,
                    to: work.to.clone(),
                    // 다 만든 영상은 다시 켠 뒤에 읽어 둔 것이 없어도 다 된 것이다.
                    done: if work.finished {
                        work.todo.clone()
                    } else {
                        self.facts
                            .get(&work.video)
                            .map_or_else(Vec::new, |facts| facts.published.clone())
                    },
                    can: if work.finished {
                        vec![Button::Skip]
                    } else {
                        buttons(&state)
                    },
                    state,
                }
            })
            .collect();
        let batches = self
            .queue
            .batches
            .iter()
            .map(|batch| {
                let members: Vec<_> = self
                    .queue
                    .works
                    .iter()
                    .filter(|work| work.batch == batch.id)
                    .collect();
                let left = members.iter().filter(|work| !work.finished).count();
                let paused = members
                    .iter()
                    .filter(|work| !work.finished && work.paused)
                    .count();
                BatchView {
                    id: batch.id,
                    name: batch.name.clone(),
                    total: batch.total,
                    left,
                    can: [
                        (paused < left, Button::Pause),
                        (paused > 0, Button::Resume),
                        (!members.is_empty(), Button::Cancel),
                        (left > 0, Button::First),
                    ]
                    .into_iter()
                    .filter_map(|(can, button)| can.then_some(button))
                    .collect(),
                }
            })
            .collect();
        Overview {
            version: contract::VERSION.to_owned(),
            host: None,
            settings: self.settings.clone(),
            stop: self.stop.clone(),
            batches,
            works,
            made: self.queue.made.clone(),
            progress: self.progress(boxes),
            listen_languages: boxes.languages(contract::Kind::Listen),
            translate_languages: boxes.targets(),
            games: cfg!(windows),
        }
    }

    fn progress<B: Boxes>(&self, boxes: &B) -> Progress {
        let mut helpers = boxes.helpers();
        for helper in &mut helpers {
            let lane = self.lanes.iter().find(|lane| lane.pc == helper.id);
            helper.now = lane.and_then(|lane| self.doing(lane));
            let unheard = || {
                let mut works = self.unheard(&helper.listen_languages);
                works.any(|work| !work.paused && work.problem.is_none())
            };
            if helper.state == HelperState::Ready && helper.now.is_none() && unheard() {
                helper.state = HelperState::Unheard;
            }
        }
        let mut progress = Progress {
            helpers,
            helping: self.helping(),
            kept: self.lending().is_some(),
            loaded: [contract::Kind::Listen, contract::Kind::Translate]
                .into_iter()
                .find(|kind| boxes.up(*kind)),
            resting: self.resting,
            models: Box::new(self.models.clone()),
            ..Progress::default()
        };
        if let Some((video, kind, fraction)) = self.doing(&self.lanes[0]) {
            progress.left_seconds = self
                .facts
                .get(&video)
                .and_then(|facts| facts.measured.get(&kind))
                .and_then(|(seconds, delta)| {
                    let left = 1.0 - f64::from(fraction);
                    (*delta > 0.0).then(|| (left * seconds / delta).ceil() as u32)
                });
            progress.now = Some((video, kind, fraction));
        }
        progress
    }

    pub fn publish<B: Boxes>(&mut self, boxes: &B, progress: bool) {
        let before = self.pending.len();
        self.pending
            .retain(|_, request| !request.screens.is_empty());
        if self.pending.len() != before {
            self.broadcast(self.knock().unwrap_or(Tell::KnockEnded));
        }
        let mut next = self.overview(boxes);
        if !progress {
            next.progress = Progress {
                models: next.progress.models,
                resting: next.progress.resting,
                ..self.shown.progress.clone()
            };
        }
        let old = &self.shown;
        if next.settings != old.settings {
            self.broadcast(Tell::Settings(next.settings.clone()));
        }
        if next.stop != old.stop {
            self.broadcast(Tell::Stop(next.stop.clone()));
        }
        if next.batches != old.batches {
            self.broadcast(Tell::Batches(next.batches.clone()));
        }
        // 남은 일이 줄기 전에 무엇을 만들었는지 알 수 있게 `Works` 보다 먼저 보낸다.
        if next.made != old.made {
            self.broadcast(Tell::Made(next.made.clone()));
        }
        let before: HashMap<_, _> = old.works.iter().map(|work| (&work.video, work)).collect();
        let changed: Vec<_> = next
            .works
            .iter()
            .filter(|work| before.get(&work.video).copied() != Some(*work))
            .cloned()
            .collect();
        let present: HashSet<_> = next.works.iter().map(|work| &work.video).collect();
        let gone: Vec<_> = old
            .works
            .iter()
            .filter(|work| !present.contains(&work.video))
            .map(|work| work.video.clone())
            .collect();
        let order: Vec<Video> = next.works.iter().map(|work| work.video.clone()).collect();
        let old_order: Vec<_> = old.works.iter().map(|work| work.video.clone()).collect();
        let order = (order != old_order).then_some(order);
        if !changed.is_empty() || !gone.is_empty() || order.is_some() {
            self.broadcast(Tell::Works {
                changed,
                gone,
                order,
            });
        }
        if next.progress != old.progress {
            self.broadcast(Tell::Progress(next.progress.clone()));
        }
        self.shown = next;
    }
}

pub(crate) fn settings_forget(settings: &mut Settings, device: &str) {
    settings.devices.retain(|known| known.id != device);
}
