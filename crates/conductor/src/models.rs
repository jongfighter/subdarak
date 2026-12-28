//! 모델 받기는 영상 일꾼과 따로 돈다.

use std::{sync::Arc, time::Duration};

use contract::{Kind, Model, ModelState, Models, Settings};
use ports::{Boxes, Store, Work};
use tokio::{
    sync::{mpsc::UnboundedSender, oneshot},
    task::JoinHandle,
    time::Instant,
};

use crate::{Message, State, needs::kind};

pub(crate) struct Download {
    stop: oneshot::Sender<bool>,
    task: JoinHandle<(Result<(), (String, String)>, Models)>,
    /// 이번에 받으러 보낸 것. 없으면 모델 폴더를 옮기는 중이다.
    names: Vec<String>,
    started: Option<Instant>,
    before: u64,
}

/// 모델 파일을 보는 일. 고리 밖에서 한 번에 하나만 한다.
#[derive(Default)]
pub(crate) struct Look {
    /// 보는 사이에 이 번호가 바뀌면 본 것을 버린다
    round: u64,
    running: bool,
    /// 마지막으로 보기 시작한 때. 없으면 바로 본다.
    at: Option<Instant>,
    /// 설정이 바뀌었다. 새로 볼 때까지 일을 시작하지 않는다.
    pub unknown: bool,
}

fn among<'a>(models: &'a Models, names: &'a [String]) -> impl Iterator<Item = &'a Model> {
    models
        .all
        .iter()
        .filter(|model| names.contains(&model.name))
}

fn received(models: &Models, names: &[String]) -> u64 {
    among(models, names).map(|model| model.received).sum()
}

impl State {
    pub fn waiting_model(&self, work: &Work) -> bool {
        let needed = match self.facts.get(&work.video) {
            Some(facts) => match facts.next(work) {
                Some(chooser::Need::Run(which)) => kind(which),
                Some(chooser::Need::ReadSource) => Kind::Translate,
                _ => return false,
            },
            None if work.todo.contains(&Kind::Listen) => Kind::Listen,
            None => Kind::Translate,
        };
        self.lacks(needed)
    }

    /// 쓰는 `kind` 의 AI 가 없다
    pub fn lacks(&self, kind: Kind) -> bool {
        self.models
            .all
            .iter()
            .any(|model| model.using && model.kind == kind && model.state != ModelState::Ready)
    }

    /// 그 일에 `kind` 의 AI 가 아직 필요하다
    pub fn needs(&self, work: &Work, kind: Kind) -> bool {
        work.todo.contains(&kind)
            && match kind {
                Kind::Listen => !self.facts.get(&work.video).is_some_and(|f| f.listened),
                Kind::Translate => work.from != work.to,
            }
    }

    /// `names` 를 받을 것에 더한다. 받는 중이면 그것이 끝난 뒤에 이어 받는다.
    pub fn begin<B: Boxes>(
        &mut self,
        names: Vec<String>,
        store: &impl Store,
        boxes: Arc<B>,
    ) -> Result<(), String> {
        let mut settings = self.settings.clone();
        for name in names {
            if !settings.fetching.contains(&name) {
                settings.fetching.push(name);
            }
        }
        if settings.fetching != self.settings.fetching {
            store
                .save_settings(&settings)
                .inspect_err(|e| self.pc(e.clone()))?;
            self.settings = settings;
        }
        let names = self.settings.fetching.clone();
        if self.download.is_some() || names.is_empty() {
            return Ok(());
        }
        self.forget_failures();
        let (stop, signal) = oneshot::channel();
        self.download = Some(Download {
            stop,
            started: None,
            before: received(&self.models, &names),
            names: names.clone(),
            task: tokio::spawn(async move {
                let result = boxes
                    .download(&names, async { signal.await.unwrap_or(false) })
                    .await;
                let after = tokio::task::spawn_blocking(move || boxes.models()).await;
                (result, after.unwrap_or_default())
            }),
        });
        self.progress_models();
        Ok(())
    }

    /// 모델 파일을 새 폴더로 옮긴다. 받는 것처럼 치므로 옮기는 동안에는 받지 않는다.
    pub fn move_models<B: Boxes>(&mut self, old: Settings, boxes: Arc<B>) {
        // 올라와 있는 모델의 파일은 옮길 수 없다. 하던 조각은 버리고 엔진을 내린 뒤에 옮긴다.
        self.lanes[0].abort = true;
        let (stop, _) = oneshot::channel();
        self.download = Some(Download {
            stop,
            started: None,
            before: 0,
            names: Vec::new(),
            task: tokio::spawn(async move {
                boxes.unload().await;
                let moved =
                    tokio::task::spawn_blocking(move || (boxes.move_models(&old), boxes.models()));
                moved.await.unwrap_or((Ok(()), Models::default()))
            }),
        });
    }

    pub fn moving(&self) -> bool {
        self.download
            .as_ref()
            .is_some_and(|download| download.names.is_empty())
    }

    /// 목록의 일이 쓸 모델 가운데 없는 것을 받는다. 받을 것이 있으면 그 크기를 돌려준다.
    pub fn fetch_lacking<B: Boxes>(
        &mut self,
        store: &impl Store,
        boxes: Arc<B>,
    ) -> Result<Option<u64>, String> {
        let needed = |kind| {
            let mut works = self.queue.works.iter();
            works.any(|work| !work.paused && work.problem.is_none() && self.needs(work, kind))
        };
        let lacking: Vec<&Model> = self
            .models
            .all
            .iter()
            .filter(|model| {
                model.using
                    && model.state != ModelState::Ready
                    && model.size > model.received
                    && needed(model.kind)
            })
            .collect();
        if lacking.is_empty() {
            return Ok(None);
        }
        let bytes: u64 = lacking.iter().map(|m| m.size - m.received).sum();
        let names = lacking.iter().map(|model| model.name.clone()).collect();
        self.begin(names, store, boxes)?;
        Ok(Some(bytes))
    }

    pub fn forget_failures(&mut self) {
        for model in &mut self.models.all {
            if matches!(model.state, ModelState::Failed(_)) {
                model.state = ModelState::Missing;
            }
        }
    }

    fn progress_models(&mut self) {
        let Some(download) = &mut self.download else {
            return;
        };
        let names = &self.settings.fetching;
        // 받을 곳이 없는 파일만 빠진 것은 크기도 모자라지 않아 건너뛴다.
        let Some(next) = names.iter().find_map(|name| {
            self.models.all.iter().position(|model| {
                &model.name == name
                    && model.state != ModelState::Ready
                    && model.size > model.received
            })
        }) else {
            return;
        };
        self.models.all[next].state = ModelState::Downloading;
        let bytes = received(&self.models, names);
        let added = bytes.saturating_sub(download.before);
        if added == 0 {
            return;
        }
        // 연결을 기다린 시간은 받기 속도에서 뺀다.
        let Some(started) = download.started else {
            download.started = Some(Instant::now());
            download.before = bytes;
            return;
        };
        let total: u64 = among(&self.models, names).map(|model| model.size).sum();
        let seconds = started.elapsed().as_secs_f64();
        self.models.left_seconds =
            Some((seconds * total.saturating_sub(bytes) as f64 / added as f64).ceil() as u32);
    }

    /// 보던 것은 버리고 곧 다시 본다.
    pub fn look_again(&mut self) {
        self.look.round += 1;
        self.look.at = None;
    }

    /// 받는 동안은 0.5초, 그 밖에는 5초마다 본다. 직접 넣거나 지운 파일도 이때 알아본다.
    pub fn look<B: Boxes>(&mut self, boxes: &Arc<B>, reports: &UnboundedSender<Message>) {
        let every = Duration::from_millis(if self.download.is_some() { 500 } else { 5000 });
        // 옮기다 만 폴더는 보지 않는다.
        if self.moving() || self.look.running || self.look.at.is_some_and(|at| at.elapsed() < every)
        {
            return;
        }
        self.look.running = true;
        self.look.at = Some(Instant::now());
        let (round, boxes, reports) = (self.look.round, boxes.clone(), reports.clone());
        tokio::task::spawn_blocking(move || {
            let _ = reports.send(Message::Models(round, boxes.models()));
        });
    }

    pub fn looked(&mut self, round: u64, next: Models) {
        self.look.running = false;
        if round != self.look.round {
            self.look.at = None;
            return;
        }
        self.take(next);
    }

    /// 방금 본 모델들
    pub fn take(&mut self, mut next: Models) {
        self.look.unknown = false;
        // 실패한 까닭은 다시 받을 때까지 둔다.
        for model in &mut next.all {
            if model.state == ModelState::Missing
                && let Some(old) = self.models.all.iter().find(|old| old.name == model.name)
                && matches!(old.state, ModelState::Failed(_))
            {
                model.state = old.state.clone();
            }
        }
        self.models = next;
        self.progress_models();
    }

    pub fn download_ended(&self) -> bool {
        self.download
            .as_ref()
            .is_some_and(|download| download.task.is_finished())
    }

    pub async fn end_download(&mut self, store: &impl Store) -> Result<(), String> {
        // 옮기기는 그만두지 않는다. 받을 것만 비운다.
        if self.moving() && !self.download_ended() {
            return store.save_settings(&self.settings);
        }
        let Some(download) = self.download.take() else {
            return Ok(());
        };
        let _ = download.stop.send(true);
        let done = download.task.await;
        // 받는 동안 더 시킨 것만 남긴다. 실패하면 남기지 않는다.
        if matches!(done, Ok((Ok(()), _))) {
            self.settings
                .fetching
                .retain(|name| !download.names.contains(name));
        } else {
            self.settings.fetching.clear();
        }
        // 저장이 안 돼도(디스크 가득) 받기는 끝났다. 전체를 멈추지 않는다.
        let saved = store.save_settings(&self.settings);
        let (result, models) = done.map_err(|e| e.to_string())?;
        self.models = models;
        self.look.round += 1;
        if let Err((name, reason)) = result
            && let Some(model) = self.models.all.iter_mut().find(|m| m.name == name)
        {
            model.state = ModelState::Failed(reason);
        }
        saved
    }

    pub async fn leave_download(&mut self) {
        if let Some(download) = self.download.take() {
            let _ = download.stop.send(false);
            let _ = download.task.await;
        }
    }
}
