use chooser::Action;
use contract::{Ask, Button, Change, Scope, Settings, State as WorkState, Video};
use ports::{Boxes, Fail, Media, Store, Work};

use crate::{State, worker::UNHEARD};

impl State {
    pub fn control<S: Store>(&mut self, ask: &Ask, store: &S) -> Result<(), String> {
        match ask {
            Ask::Pause(Scope::All) => {
                self.queue.paused = true;
                self.stop = Some(contract::Stop::User);
            }
            Ask::Resume(Scope::All) => {
                self.queue.paused = false;
                self.stop = None;
                // 게임이 1분 넘게 조용해졌다가 다시 바빠지면 그때 또 비킨다.
                self.resting = false;
            }
            Ask::Pause(scope) | Ask::Resume(scope) => {
                let paused = matches!(ask, Ask::Pause(_));
                for work in &mut self.queue.works {
                    if includes(scope, work) {
                        work.paused = paused;
                    }
                }
            }
            Ask::Cancel(Scope::All) | Ask::First(Scope::All) => {
                return Err("전체에는 쓸 수 없는 버튼입니다".into());
            }
            Ask::Cancel(scope) => {
                let videos: Vec<_> = self
                    .queue
                    .works
                    .iter()
                    .filter(|work| includes(scope, work))
                    .map(|work| work.video.clone())
                    .collect();
                for video in videos {
                    self.remove(&video, true);
                }
            }
            Ask::First(scope) => {
                let (mut first, rest): (Vec<_>, Vec<_>) = self
                    .queue
                    .works
                    .drain(..)
                    .partition(|work| includes(scope, work));
                first.extend(rest);
                self.queue.works = first;
                self.take_first();
            }
            Ask::Retry(video) => {
                if let Some(work) = self
                    .queue
                    .works
                    .iter_mut()
                    .find(|work| &work.video == video && !work.finished)
                {
                    work.problem = None;
                    work.paused = false;
                    if let Some(facts) = self.facts.get_mut(video) {
                        facts.failures = 0;
                    }
                }
            }
            Ask::Skip(video) => {
                // 자막까지 만든 영상을 치우는 것은 취소가 아니라 끝이다.
                let finished = self
                    .queue
                    .works
                    .iter()
                    .any(|work| &work.video == video && work.finished);
                self.remove(video, !finished);
                if finished {
                    self.retired.push(video.clone());
                }
            }
            _ => return Err("알 수 없는 버튼입니다".into()),
        }
        self.save_queue(store)
    }

    pub fn rest(&mut self, on: bool) {
        self.resting = on;
        // 게임이 쓰는 것은 이 PC 의 카드뿐이다.
        let lane = &mut self.lanes[0];
        if on
            && lane
                .active
                .as_ref()
                .is_some_and(|active| active.action != Action::Unload)
        {
            lane.abort = true;
        }
    }

    pub fn remove(&mut self, video: &Video, canceled: bool) {
        if let Some(index) = self
            .queue
            .works
            .iter()
            .position(|work| &work.video == video)
        {
            let work = self.queue.works.remove(index);
            if canceled {
                if let Some(batch) = self
                    .queue
                    .batches
                    .iter_mut()
                    .find(|batch| batch.id == work.batch)
                {
                    batch.total = batch.total.saturating_sub(1);
                }
                self.abort_work(video);
            }
            self.facts.remove(video);
            self.ids.remove(video);
        }
    }

    pub fn save_queue<S: Store>(&mut self, store: &S) -> Result<(), String> {
        // 남은 영상이 없는 묶음은 사라진다.
        let works = &self.queue.works;
        self.queue
            .batches
            .retain(|batch| works.iter().any(|work| work.batch == batch.id));
        if let Err(reason) = store.save_queue(&self.queue) {
            self.pc(reason.clone());
            return Err(reason);
        }
        while let Some(video) = self.retired.first() {
            if let Err(reason) = store.finish(video) {
                self.pc(reason.clone());
                return Err(reason);
            }
            self.retired.remove(0);
        }
        Ok(())
    }

    pub fn pc(&mut self, reason: String) {
        self.queue.paused = true;
        self.stop = Some(contract::Stop::Pc(reason));
    }

    pub fn fail(&mut self, video: Option<&Video>, fail: Fail) {
        match fail {
            Fail::ThisPc(reason) => self.pc(reason),
            Fail::ThisVideo(reason) | Fail::Engine(reason) => {
                if let Some(work) = self
                    .queue
                    .works
                    .iter_mut()
                    .find(|work| Some(&work.video) == video)
                {
                    work.problem = Some(reason);
                }
            }
            // 영상에는 아무것도 적지 않는다.
            Fail::Away => {}
        }
    }

    pub fn persist_settings<S: Store, M: Media, B: Boxes>(
        &mut self,
        settings: Settings,
        store: &S,
        media: &M,
        boxes: &B,
    ) -> Result<(), String> {
        store
            .save_settings(&settings)
            .inspect_err(|reason| self.pc(reason.clone()))?;
        self.settings = settings;
        media.set(&self.settings);
        boxes.set(&self.settings);
        Ok(())
    }
}

pub(crate) fn changed(settings: &mut Settings, change: Change) {
    match change {
        Change::Language(value) => settings.language = value,
        Change::Spoken(value) => settings.spoken = value,
        Change::Listen(value) => settings.listen = value,
        Change::Translate(value) => settings.translate = value,
        Change::Remote(value) => settings.remote = value,
        Change::Engine(value) => settings.engine = value,
        Change::Ffmpeg(value) => settings.ffmpeg = value,
        Change::Models(value) => settings.models = value,
        Change::Instructions(value) => settings.instructions = value,
        Change::YieldCard(value) => settings.yield_card = value,
        Change::Helpers(value) => settings.helpers = value,
    }
}

fn includes(scope: &Scope, work: &Work) -> bool {
    match scope {
        Scope::Video(video) => &work.video == video,
        Scope::Batch(id) => work.batch == *id,
        Scope::All => true,
    }
}

pub(crate) fn buttons(state: &WorkState) -> Vec<Button> {
    match state {
        WorkState::Problem(why) if why == UNHEARD => {
            vec![Button::Spoken, Button::Retry, Button::Skip]
        }
        WorkState::Problem(_) => vec![Button::Retry, Button::Skip],
        WorkState::Paused => vec![Button::Resume, Button::Cancel, Button::First],
        _ => vec![Button::Pause, Button::Cancel, Button::First],
    }
}
