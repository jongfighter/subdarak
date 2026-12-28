//! 줄: 그래픽카드 하나가 맡은 일. 0번이 이 PC 이고 나머지는 도와주는 PC 다.
//! 목록과 읽어 두는 소리는 모든 줄이 함께 쓴다.

use std::{collections::HashMap, sync::Arc, time::Duration};

use chooser::{Action, Candidate, Need, Now};
use contract::{Helper, HelperState, Kind, Video};
use ports::{Boxes, Fail, Media, Store, Work};
use tokio::{sync::mpsc::UnboundedSender, task::JoinHandle, time::Instant};

use crate::{
    Message, State,
    needs::{kind, video_for},
    sound::Audio,
    worker::{self, Input, Report},
};

/// 도와주던 PC 를 못 쓰게 되면 이만큼 쉬었다가 다시 맡긴다.
const AWAY: Duration = Duration::from_secs(10);
/// 일시정지한 일이 이만큼 안에 안 끝나면 끊는다.
const PATIENCE: Duration = Duration::from_secs(10);

pub(crate) struct Active {
    generation: u64,
    pub action: Action,
    pub video: Option<Video>,
    kind: Option<Kind>,
    started: Instant,
    /// 다른 PC 의 일이다
    guest: bool,
}

#[derive(Default)]
pub(crate) struct Lane {
    /// 빈 글이 이 PC
    pub pc: String,
    /// 맡은 영상
    pub video: Option<Video>,
    pub audio: Option<Audio>,
    pub active: Option<Active>,
    job: Option<JoinHandle<()>>,
    /// 하던 일을 바로 끊는다
    pub abort: bool,
    deadline: Option<Instant>,
    /// 도와주는 PC 가 맡길 수 있는 상태다
    ready: bool,
    /// 도와주는 PC 의 전사 AI 가 아는 말
    pub hears: Vec<String>,
    rest: Option<Instant>,
    /// 일마다 해낸 양과 걸린 시간
    pub pace: HashMap<Kind, (f64, f64)>,
}

impl Lane {
    /// 하던 일을 끊고 끝난 뒤에 돌아온다.
    pub async fn cut(&mut self) {
        if let Some(running) = self.job.take() {
            running.abort();
            let _ = running.await;
        }
        self.active = None;
        self.audio = None;
        self.abort = false;
        self.deadline = None;
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.abort();
        }
    }
}

impl State {
    /// 도와주는 PC 마다 줄 하나가 있게 한다.
    pub fn sync_lanes(&mut self, helpers: &[Helper]) {
        self.lanes
            .retain(|lane| lane.pc.is_empty() || helpers.iter().any(|h| h.id == lane.pc));
        for helper in helpers {
            let ready = helper.state == HelperState::Ready;
            let known = self.lanes.iter().position(|lane| lane.pc == helper.id);
            let n = known.unwrap_or_else(|| {
                let mut lane = Lane::default();
                lane.pc.clone_from(&helper.id);
                self.lanes.push(lane);
                self.lanes.len() - 1
            });
            self.lanes[n].ready = ready;
            self.lanes[n].hears.clone_from(&helper.listen_languages);
        }
    }

    /// `but` 번이 아닌 줄들이 맡은 영상
    fn held(&self, but: Option<usize>) -> Vec<Video> {
        let lanes = self.lanes.iter().enumerate();
        lanes
            .filter(|(n, _)| Some(*n) != but)
            .flat_map(|(_, lane)| {
                let active = lane.active.as_ref().and_then(|a| a.video.clone());
                lane.video.clone().into_iter().chain(active)
            })
            .collect()
    }

    /// 전사할 것이 남았는데 `hears` 에 없는 말의 영상
    pub fn unheard<'a>(&'a self, hears: &'a [String]) -> impl Iterator<Item = &'a Work> {
        (self.queue.works.iter())
            .filter(|work| self.needs(work, Kind::Listen) && !hears.contains(&work.from))
    }

    pub fn working(&self, video: &Video) -> bool {
        self.lanes.iter().any(|lane| {
            lane.active
                .as_ref()
                .is_some_and(|active| active.video.as_ref() == Some(video))
        })
    }

    /// 그 줄이 지금 하는 영상, 하는 일, 얼마나 했나
    pub fn doing(&self, lane: &Lane) -> Option<(Video, Kind, f32)> {
        let active = lane.active.as_ref()?;
        let (video, kind) = (active.video.clone()?, active.kind?);
        let facts = self.facts.get(&video);
        let fraction = facts.map_or(0.0, |facts| facts.fraction(kind));
        Some((video, kind, fraction as f32))
    }

    /// 그 영상을 하는 줄을 끊는다.
    pub fn abort_work(&mut self, video: &Video) {
        for lane in &mut self.lanes {
            if lane
                .active
                .as_ref()
                .is_some_and(|active| active.video.as_ref() == Some(video))
            {
                lane.abort = true;
            }
        }
    }

    /// 앞세운 것은 한 줄만 바로 맡는다. 다른 줄은 하던 것을 마저 한다.
    pub fn take_first(&mut self) {
        let held = self.held(None);
        if let Some(front) = self.queue.works.first()
            && !held.contains(&front.video)
            && let Some(lane) = self.lanes.iter_mut().find(|lane| lane.video.is_some())
        {
            lane.video = None;
        }
    }

    /// 아직 들을 것이 남은 소리는 다음에 맡는 줄이 이어 쓴다.
    fn park(&mut self, audio: Option<Audio>) {
        if let Some(audio) = audio
            && let Some(video) = video_for(self, audio.work)
            && !self.facts.get(&video).is_some_and(|facts| facts.listened)
        {
            self.ahead = Some(audio);
        }
    }

    fn open<M: Media, B: Boxes>(
        &self,
        id: chooser::Work,
        media: &Arc<M>,
        boxes: &B,
    ) -> Option<Audio> {
        let video = video_for(self, id)?;
        let work = self.queue.works.iter().find(|work| work.video == video)?;
        let second = self.facts.get(&video).map_or(0.0, |facts| facts.second);
        Some(Audio::open(
            id,
            video,
            // 이어서 할 때도 말을 알아볼 때와 같은 소리 길을 읽는다
            if work.auto {
                contract::AUTO.into()
            } else {
                work.from.clone()
            },
            media.clone(),
            boxes.cutter(second),
            self.reading.clone(),
        ))
    }

    /// 놀고 있는 줄에 다음 일을 준다.
    pub fn give<S: Store, M: Media, B: Boxes>(
        &mut self,
        n: usize,
        store: &S,
        media: &Arc<M>,
        boxes: &Arc<B>,
        choose: chooser::Choose,
        reports: &UnboundedSender<Message>,
    ) {
        if self.lanes[n].job.is_some() {
            return;
        }
        let far = n > 0;
        if far {
            let lane = &self.lanes[n];
            if !lane.ready || lane.rest.is_some_and(|until| Instant::now() < until) {
                self.lanes[n].video = None;
                let audio = self.lanes[n].audio.take();
                self.park(audio);
                return;
            }
        }
        if self.stop.is_none() {
            self.flush(store);
        }
        let candidates = if !far && self.resting {
            Vec::new()
        } else {
            let mut others = self.held(Some(n));
            // 도와주는 PC 는, 이 PC 는 다른 줄이 일하는 동안에는 맡은 영상을 끝까지 한다.
            let own = (self.lanes[n].video.clone()).filter(|_| far || !others.is_empty());
            if far {
                let unheard = self.unheard(&self.lanes[n].hears);
                others.extend(unheard.map(|work| work.video.clone()));
            }
            self.candidates(store, media.as_ref(), own.as_ref(), &others, false)
        };
        let first = candidates.first().map(|candidate| candidate.work);
        // 다른 영상의 소리를 두면, 그사이 다른 줄이 이어 들은 곳을 다시 듣게 된다.
        let audio = self.lanes[n].audio.take();
        self.lanes[n].audio = audio.filter(|audio| Some(audio.work) == first);
        let able = self.stop.is_none() && (far || !self.resting);
        if candidates.is_empty() && able && self.take_over(n, boxes.at_once(Kind::Translate)) {
            return;
        }
        let guest = if far {
            None
        } else {
            self.guest_turn(!candidates.is_empty())
        };
        // 도와주는 PC 의 상자는 그 PC 가 올린다.
        let now = Now {
            listen: far || boxes.up(Kind::Listen),
            translate: far || boxes.up(Kind::Translate),
            both: far || boxes.both(),
            audio: self.lanes[n].audio.as_ref().map(|audio| audio.work),
        };
        let action = if !far && self.force_unload {
            Some(Action::Unload)
        } else if let Some(which) = guest {
            // 작업 번호는 1부터라 0이 손님의 것이다.
            let work = chooser::Work(0);
            let need = Need::Run(which);
            let audio = Some(work);
            choose(&[Candidate { work, need }], Now { audio, ..now })
        } else if candidates.is_empty() && (far || self.lending().is_some()) {
            // 손님이 곧 또 물을 수 있어 상자를 둔다.
            None
        } else {
            choose(&candidates, now)
        };
        self.lanes[n].video = first.and_then(|id| video_for(self, id));
        if let Some(action) = action {
            self.generation += 1;
            let generation = self.generation;
            let (boxes_job, reports) = (boxes.clone(), reports.clone());
            let mut active = Active {
                generation,
                action,
                video: None,
                kind: None,
                started: Instant::now(),
                guest: guest.is_some(),
            };
            let ask = match action {
                Action::Do(..) if guest.is_some() => self.guest_ask(),
                _ => None,
            };
            let job = if let Some(ask) = ask {
                tokio::spawn(async move {
                    let report = worker::serve(ask, boxes_job).await;
                    let _ = reports.send(Message::Worker(generation, report));
                })
            } else {
                match action {
                    // 미리 연 것이 이 편이 아니거나 읽다가 안 됐으면 지금 새로 연다.
                    // 지금 들을 편이 디스크를 먼저 쓴다.
                    Action::Open(id) => {
                        self.lanes[n].audio = self
                            .ahead
                            .take()
                            .filter(|ahead| ahead.work == id && !ahead.failed())
                            .or_else(|| self.open(id, media, boxes.as_ref()));
                    }
                    // 하는 동안 다음에 들을 편을 미리 읽는다
                    Action::Do(..) if guest.is_none() => {
                        let held = self.lanes[n].audio.as_ref().map(|audio| audio.work);
                        let taken = self.held(None);
                        let next = self
                            .candidates(store, media.as_ref(), None, &taken, true)
                            .first()
                            .filter(|next| next.need == Need::Run(chooser::Kind::Listen))
                            .map(|next| next.work)
                            .filter(|next| Some(*next) != held);
                        if self.ahead.as_ref().map(|ahead| ahead.work) != next {
                            self.ahead =
                                next.and_then(|next| self.open(next, media, boxes.as_ref()));
                        }
                    }
                    _ => {}
                }
                let id = match action {
                    Action::Open(id) | Action::Do(id, _) => Some(id),
                    Action::Load(_) => first,
                    Action::Unload => None,
                };
                active.video = id.and_then(|id| video_for(self, id));
                let work = (active.video.as_ref())
                    .and_then(|video| self.queue.works.iter().find(|work| &work.video == video))
                    .cloned();
                active.kind = match action {
                    Action::Open(_) => Some(Kind::Listen),
                    Action::Load(which)
                    | Action::Do(_, Need::Run(which) | Need::Publish(which)) => Some(kind(which)),
                    _ => None,
                };
                let facts = active.video.as_ref().and_then(|v| self.facts.get(v));
                let mut input = Input::new(action, work, facts, boxes.at_once(Kind::Translate));
                input.pc.clone_from(&self.lanes[n].pc);
                input.instructions.clone_from(&self.settings.instructions);
                let audio = self.lanes[n].audio.take();
                let media = media.clone();
                tokio::spawn(async move {
                    let report = worker::execute(input, audio, media, boxes_job).await;
                    let _ = reports.send(Message::Worker(generation, report));
                })
            };
            self.lanes[n].active = Some(active);
            self.lanes[n].job = Some(job);
        }
        if candidates.is_empty() && !far && self.held(None).is_empty() {
            self.ahead = None;
        }
    }

    /// 일꾼의 보고를 그 일을 시킨 줄에 반영한다.
    pub async fn reported<S: Store, M: Media>(
        &mut self,
        generation: u64,
        mut report: Report,
        store: &S,
        media: &M,
    ) {
        let ours = |lane: &Lane| {
            lane.active
                .as_ref()
                .is_some_and(|active| active.generation == generation)
        };
        let Some(n) = self.lanes.iter().position(ours) else {
            return;
        };
        let active = self.lanes[n].active.take().expect("진행 중인 일");
        if let Some(done) = self.lanes[n].job.take() {
            let _ = done.await;
        }
        self.lanes[n].deadline = None;
        if active.guest {
            self.guest_done(active.action, report.answer, report.result.map(drop));
            return;
        }
        if let (Some(video), Some(from)) = (&active.video, report.spoken.take()) {
            self.heard(video, from, store, media);
        }
        match &mut report.result {
            Ok(records) => {
                if active.action == Action::Unload {
                    self.force_unload = false;
                }
                if let Some(video) = &active.video
                    && let Some(facts) = self.facts.get_mut(video)
                {
                    if let Some(length) = report.audio.as_ref().and_then(|audio| audio.length) {
                        facts.length = Some(length);
                    }
                    let before = active.kind.map(|kind| facts.fraction(kind));
                    if matches!(active.action, Action::Do(_, Need::Run(_))) {
                        facts.failures = 0;
                    }
                    self.records
                        .extend(records.drain(..).map(|record| (video.clone(), record)));
                    self.flush(store);
                    if let (Some(kind), Some(before), Some(facts)) =
                        (active.kind, before, self.facts.get_mut(video))
                    {
                        let delta = facts.fraction(kind) - before;
                        if delta > 0.0 {
                            let seconds = active.started.elapsed().as_secs_f64();
                            let measured = facts.measured.entry(kind).or_default();
                            // 첫 물음에는 도와주는 PC 가 상자를 올리는 시간이 섞인다.
                            let first = measured.1 == 0.0;
                            measured.0 += seconds;
                            measured.1 += delta;
                            let amount = delta * facts.size(kind);
                            if !first {
                                self.lanes[n].did(kind, amount, seconds);
                            }
                        }
                    }
                    let work = self.queue.works.iter().find(|work| &work.video == video);
                    if let (Some(work), Some(facts)) = (work, self.facts.get(video))
                        && facts.next(work).is_none()
                    {
                        self.lanes[n].video = None;
                        self.conclude(video);
                        let _ = self.save_queue(store);
                    }
                }
            }
            Err(Fail::Engine(reason)) => {
                self.force_unload = true;
                if let Some(video) = &active.video {
                    let facts = self.facts.get_mut(video).expect("읽은 작업");
                    facts.failures += 1;
                    if facts.failures >= 3 {
                        self.fail(Some(video), Fail::ThisVideo(reason.clone()));
                        let _ = self.save_queue(store);
                        report.audio = None;
                    }
                }
            }
            // 영상에는 아무것도 적지 않는다. 비어 있는 줄이 저장한 곳부터 이어서 한다.
            Err(Fail::Away) => {
                self.lanes[n].video = None;
                self.lanes[n].rest = Some(Instant::now() + AWAY);
                // 다시 해낼 때까지는 다른 줄이 하던 것을 넘겨받지 않는다.
                self.lanes[n].pace.clear();
                let audio = report.audio.take();
                self.park(audio);
            }
            Err(fail) => {
                // 지워진 모델이면 받기 단추가 보여야 한다.
                if matches!((&active.action, &fail), (Action::Load(_), Fail::ThisPc(_))) {
                    self.look_again();
                }
                self.fail(active.video.as_ref(), fail.clone());
                let _ = self.save_queue(store);
                report.audio = None;
            }
        }
        if self.stop.is_some() {
            report.audio = None;
        }
        self.lanes[n].audio = report.audio;
    }

    /// 일시정지한 일은 조금 기다렸다가, 취소한 일은 바로 끊는다.
    pub async fn cut_lanes(&mut self) {
        for n in 0..self.lanes.len() {
            let paused = self.lanes[n]
                .active
                .as_ref()
                .and_then(|active| active.video.as_ref())
                .is_some_and(|video| {
                    let works = &self.queue.works;
                    self.stop.is_some() || works.iter().any(|w| &w.video == video && w.paused)
                });
            let lane = &mut self.lanes[n];
            if paused {
                lane.deadline
                    .get_or_insert_with(|| Instant::now() + PATIENCE);
            } else {
                lane.deadline = None;
            }
            if lane.abort || lane.deadline.is_some_and(|at| Instant::now() >= at) {
                let guest = lane.active.as_ref().is_some_and(|active| active.guest);
                lane.cut().await;
                if guest {
                    self.turn_away();
                }
            }
        }
    }
}
