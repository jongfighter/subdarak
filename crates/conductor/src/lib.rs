//! 지시, 일꾼 보고, 시간을 한 고리에서 처리한다.

mod disks;
mod guest;
mod holes;
mod lane;
mod models;
mod needs;
mod order;
mod pace;
mod queue;
mod requests;
mod screens;
mod sound;
mod worker;

use std::{collections::HashMap, sync::Arc, time::Duration};

use contract::{Answer, Overview, Request, Settings, Stop, Tell, Video};
use ports::{Boxes, Found, Media, Queue, Record, Store};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use guest::{Guest, Lent};
use lane::Lane;
use needs::{Facts, video_for};
use order::Order;
use screens::{Pending, Screen};
use sound::{Audio, Reading};
use worker::Report;

/// 화면에서 오는 것. 번호는 연결마다 하나.
#[derive(Debug)]
pub enum Event {
    /// 답과 알림은 같은 길로 나간다.
    Open(u64, UnboundedSender<Tell>),
    Ask(u64, Request),
    Closed(u64),
    /// 다른 프로그램(게임)이 그래픽카드를 쓰기 시작했거나 그쳤다
    Game(bool),
}

struct State {
    settings: Settings,
    queue: Queue,
    stop: Option<Stop>,
    /// 게임이 돌고 있다
    game: bool,
    /// 게임에 카드를 비키고 있다. 저장하는 일시정지와는 따로다.
    resting: bool,
    facts: HashMap<Video, Facts>,
    ids: HashMap<Video, chooser::Work>,
    next_id: u64,
    /// 0번이 이 PC 의 줄
    lanes: Vec<Lane>,
    /// 다음에 맡는 줄을 위해 미리 읽는 소리
    ahead: Option<Audio>,
    reading: Reading,
    generation: u64,
    guest: Option<Guest>,
    lent: Option<Lent>,
    screens: HashMap<u64, Screen>,
    pending: HashMap<String, Pending>,
    shown: Overview,
    models: contract::Models,
    download: Option<models::Download>,
    look: models::Look,
    disks: disks::Disks,
    force_unload: bool,
    retired: Vec<Video>,
    records: Vec<(Video, Record)>,
}

enum Message {
    Worker(u64, Report),
    Response(u64, u64, Result<Answer, String>),
    /// 시킨 것의 영상을 다 찾았다
    Ordered(
        u64,
        u64,
        Order,
        Result<Vec<Found>, String>,
        contract::Models,
    ),
    /// 모델 파일을 본 결과와 그때의 번호
    Models(u64, contract::Models),
    /// 적은 이름의 모델을 더한 결과
    Added(u64, u64, Result<String, String>),
    /// 시킨 영상의 디스크가 빠져 있나
    Disks(bool),
}

impl State {
    fn new(settings: Settings, queue: Queue) -> Self {
        let stop = queue.paused.then_some(Stop::User);
        Self {
            settings,
            queue,
            stop,
            game: false,
            resting: false,
            facts: HashMap::new(),
            ids: HashMap::new(),
            next_id: 0,
            lanes: vec![Lane::default()],
            ahead: None,
            reading: Reading::default(),
            generation: 0,
            guest: None,
            lent: None,
            screens: HashMap::new(),
            pending: HashMap::new(),
            shown: Overview::default(),
            models: contract::Models::default(),
            download: None,
            look: models::Look::default(),
            disks: disks::Disks::default(),
            force_unload: false,
            retired: Vec::new(),
            records: Vec::new(),
        }
    }

    fn work_id(&mut self, video: &Video) -> chooser::Work {
        *self.ids.entry(video.clone()).or_insert_with(|| {
            self.next_id += 1;
            chooser::Work(self.next_id)
        })
    }

    fn flush<S: Store>(&mut self, store: &S) {
        while let Some((video, record)) = self.records.first() {
            if let Err(reason) = store.append(video, record) {
                self.pc(reason);
                return;
            }
            if let Some(facts) = self.facts.get_mut(video)
                && let Some(work) = self.queue.works.iter().find(|work| &work.video == video)
            {
                facts.record(record, &work.to);
            }
            self.records.remove(0);
        }
    }
}

/// `Quit` 또는 통로가 닫히면 진행 중인 일을 끊고 상자를 내린다.
pub async fn run<S: Store, M: Media, B: Boxes>(
    store: S,
    media: M,
    boxes: B,
    choose: chooser::Choose,
    mut events: UnboundedReceiver<Event>,
) -> Result<(), String> {
    let (settings, mut queue) = store.load()?;
    if queue.works.iter().any(|work| work.to.is_empty()) {
        for work in queue.works.iter_mut().filter(|work| work.to.is_empty()) {
            work.to.clone_from(&settings.language);
        }
        // 저장이 안 되면 다음에 저장할 때 적힌다.
        let _ = store.save_queue(&queue);
    }
    let (store, media, boxes) = (Arc::new(store), Arc::new(media), Arc::new(boxes));
    media.set(&settings);
    boxes.set(&settings);
    let mut state = State::new(settings, queue);
    // 처음에는 그래픽카드를 묻느라 몇 초 걸릴 수 있다. 화면 연결은 그동안에도 받는다.
    state.models = {
        let boxes = boxes.clone();
        tokio::task::spawn_blocking(move || boxes.models())
            .await
            .map_err(|e| e.to_string())?
    };
    state.begin(Vec::new(), store.as_ref(), boxes.clone())?;
    state.shown = state.overview(boxes.as_ref());
    let (reports, mut messages) = mpsc::unbounded_channel();
    let mut timer = tokio::time::interval(Duration::from_millis(250));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        state.sync_lanes(&boxes.helpers());
        // 목록에서 뺐거나 다시 시킨 영상의 소리는 버린다
        for n in 0..state.lanes.len() {
            let held = state.lanes[n].audio.as_ref();
            if held.is_some_and(|held| video_for(&state, held.work).is_none()) {
                state.lanes[n].audio = None;
            }
        }
        let ahead = state.ahead.as_ref();
        if ahead.is_some_and(|ahead| video_for(&state, ahead.work).is_none()) {
            state.ahead = None;
        }
        for n in 0..state.lanes.len() {
            state.give(n, store.as_ref(), &media, &boxes, choose, &reports);
        }
        state.look(&boxes, &reports);
        state.look_disks(&media, &reports);
        state.publish(boxes.as_ref(), false);
        tokio::select! {
            event = events.recv() => match event {
                Some(Event::Open(id, tx)) => { state.screens.insert(id, Screen { tx, device: None }); }
                Some(Event::Closed(id)) => {
                    state.screens.remove(&id);
                    state.lent.take_if(|lent| lent.screen == id);
                    for pending in state.pending.values_mut() { pending.screens.retain(|screen| *screen != id); }
                    state.guest = state.guest.take().filter(|guest| guest.screen != id || guest.ask.is_none());
                }
                Some(Event::Ask(screen, request)) => {
                    if state.request(screen, request, store.as_ref(), media.clone(), boxes.clone(), reports.clone()).await { break; }
                }
                Some(Event::Game(on)) => {
                    state.game = on;
                    state.rest(on && state.settings.yield_card);
                }
                None => break,
            },
            message = messages.recv() => match message {
                Some(Message::Worker(id, report)) => {
                    state.reported(id, report, store.as_ref(), media.as_ref()).await;
                }
                Some(Message::Response(screen, id, result)) => state.response(screen, id, result),
                Some(Message::Ordered(screen, id, order, found, models)) => {
                    let answer = state.ordered(order, found, models, store.as_ref(), boxes.clone());
                    state.response(screen, id, answer);
                }
                Some(Message::Models(round, models)) => state.looked(round, models),
                Some(Message::Added(screen, id, added)) => {
                    let answer = state.added(added, store.as_ref(), media.as_ref(), boxes.clone());
                    state.response(screen, id, answer);
                }
                Some(Message::Disks(gone)) => state.looked_disks(gone, store.as_ref()),
                None => break,
            },
            _ = timer.tick() => {
                if state.download_ended() {
                    let _ = state.end_download(store.as_ref()).await;
                    let _ = state.begin(Vec::new(), store.as_ref(), boxes.clone());
                }
                state.publish(boxes.as_ref(), true);
            }
        }
        state.cut_lanes().await;
    }
    for lane in &mut state.lanes {
        lane.cut().await;
    }
    state.leave_download().await;
    drop(state.ahead.take());
    boxes.unload().await;
    Ok(())
}

#[cfg(test)]
mod tests;
