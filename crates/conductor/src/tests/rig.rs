use super::*;
use std::sync::{Arc, Mutex};
use tokio::sync::{Semaphore, mpsc};

pub struct Rig {
    pub store: Memory,
    pub media: Films,
    pub boxes: Engines,
    pub log: Log,
    pub notes: mpsc::UnboundedReceiver<Note>,
    events: mpsc::UnboundedSender<Event>,
    tells: mpsc::UnboundedReceiver<Tell>,
    task: tokio::task::JoinHandle<Result<(), String>>,
    serial: u64,
}

impl Rig {
    pub fn new(queue: Queue, records: Vec<(Video, Vec<Record>)>) -> Self {
        let (send, notes) = mpsc::unbounded_channel();
        let log = Log {
            notes: Arc::default(),
            send,
        };
        let store = Memory {
            state: Arc::new(Mutex::new((Settings::default(), queue))),
            records: Arc::new(Mutex::new(records.into_iter().collect())),
            log: log.clone(),
        };
        let media = Films {
            log: log.clone(),
            written: Arc::default(),
            holes: Arc::default(),
            gone: Arc::default(),
        };
        let boxes = Engines {
            log: log.clone(),
            gate: Arc::new(Semaphore::new(0)),
            failures: Arc::default(),
            missing: Arc::default(),
            loaded: Arc::default(),
            helpers: Arc::default(),
            far: Arc::new(Semaphore::new(0)),
        };
        let (events, receiver) = mpsc::unbounded_channel();
        let (sender, tells) = mpsc::unbounded_channel();
        events.send(Event::Open(1, sender)).unwrap();
        let task = tokio::spawn(run(
            store.clone(),
            media.clone(),
            boxes.clone(),
            chooser::choose,
            receiver,
        ));
        Self {
            store,
            media,
            boxes,
            log,
            notes,
            events,
            tells,
            task,
            serial: 0,
        }
    }

    pub async fn ask(&mut self, ask: Ask) {
        assert_eq!(self.answer(ask).await, Ok(contract::Answer::Done));
    }

    pub async fn answer(&mut self, ask: Ask) -> Result<contract::Answer, String> {
        let id = self.send(ask);
        self.reply(id).await
    }

    /// 답을 기다리지 않고 시킨다. 번호를 돌려준다.
    pub fn send(&mut self, ask: Ask) -> u64 {
        self.serial += 1;
        let id = self.serial;
        self.events
            .send(Event::Ask(1, Request { id, ask }))
            .unwrap();
        id
    }

    pub async fn reply(&mut self, id: u64) -> Result<contract::Answer, String> {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                match self.tells.recv().await.expect("답 길이 닫힘") {
                    Tell::Reply { id: got, result } if got == id => return result,
                    _ => {}
                }
            }
        })
        .await
        .expect("지시 답이 오지 않음")
    }

    pub async fn hello(&mut self) {
        self.ask(Ask::Hello {
            device: "local".into(),
            name: "시험".into(),
        })
        .await;
    }

    /// 다음에 오는 전체 모습
    pub async fn overview(&mut self) -> contract::Overview {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if let Tell::Overview(all) = self.tells.recv().await.expect("알림 길이 닫힘")
                {
                    return all;
                }
            }
        })
        .await
        .expect("모습이 오지 않음")
    }

    pub async fn order(&mut self, folder: bool, both: bool) {
        self.ask(order(folder, both)).await;
    }

    /// 영상이 목록에서 빠졌다는 알림이 올 때까지 받은 만든 목록
    pub async fn made(&mut self) -> Vec<Video> {
        tokio::time::timeout(Duration::from_secs(30), async {
            let mut made = Vec::new();
            loop {
                match self.tells.recv().await.expect("알림 길이 닫힘") {
                    Tell::Made(all) => made = all,
                    Tell::Works { gone, .. } if !gone.is_empty() => return made,
                    _ => {}
                }
            }
        })
        .await
        .expect("빠짐 알림이 오지 않음")
    }

    pub async fn problem(&mut self) -> String {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let Tell::Works { changed, .. } = self.tells.recv().await.expect("알림 길이 닫힘")
                else {
                    continue;
                };
                for work in changed {
                    if let contract::State::Problem(why) = work.state {
                        return why;
                    }
                }
            }
        })
        .await
        .expect("문제 알림이 오지 않음")
    }

    pub async fn note(&mut self, predicate: impl Fn(&Note) -> bool) -> Note {
        tokio::time::timeout(Duration::from_secs(30), async {
            while let Some(note) = self.notes.recv().await {
                if predicate(&note) {
                    return note;
                }
            }
            panic!("알림 길이 닫힘");
        })
        .await
        .expect("진행 알림이 오지 않음")
    }

    pub async fn listen(&mut self, id: u32, start: f64) {
        let note = self.note(|n| matches!(n, Note::Listen(..))).await;
        assert_eq!(note, Note::Listen(v(id), start));
    }

    pub fn game(&self, on: bool) {
        self.events.send(Event::Game(on)).unwrap();
    }

    pub fn release(&self) {
        self.boxes.gate.add_permits(1);
    }

    pub async fn saved(&mut self, id: u32, end: f64) {
        self.note(|n| matches!(n, Note::Saved(video, Record::Listen { listen, .. }) if *video == v(id) && *listen == end)).await;
    }

    pub async fn finish(&mut self, id: u32) {
        for _ in 0..32 {
            let note = self
                .note(|n| {
                    matches!(
                        n,
                        Note::Listen(..) | Note::Translate(..) | Note::Finished(..)
                    )
                })
                .await;
            match note {
                Note::Finished(video) => {
                    assert_eq!(video, v(id));
                    return;
                }
                Note::Listen(video, _) => {
                    assert_eq!(video, v(id));
                    self.release();
                }
                Note::Translate(lines) => {
                    assert!(lines.iter().all(|text| text.starts_with(&format!("{id}:"))));
                    self.release();
                }
                _ => unreachable!(),
            }
        }
        panic!("영상이 끝나지 않음");
    }

    pub fn queue(&self) -> Queue {
        self.store.state.lock().unwrap().1.clone()
    }

    pub async fn stopped(&mut self) -> contract::Stop {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if let Tell::Stop(Some(stop)) = self.tells.recv().await.expect("알림 길이 닫힘")
                {
                    return stop;
                }
            }
        })
        .await
        .expect("멈춤 알림이 오지 않음")
    }

    pub async fn restart(&mut self) {
        self.task.abort();
        let _ = (&mut self.task).await;
        while self.notes.try_recv().is_ok() {}
        // 끊기 전에 돌던 일은 옛 문에 남겨 둔다.
        self.boxes.gate = Arc::new(Semaphore::new(0));
        self.boxes.loaded = Arc::default();
        let (events, receiver) = mpsc::unbounded_channel();
        let (sender, tells) = mpsc::unbounded_channel();
        events.send(Event::Open(1, sender)).unwrap();
        self.events = events;
        self.tells = tells;
        self.task = tokio::spawn(run(
            self.store.clone(),
            self.media.clone(),
            self.boxes.clone(),
            chooser::choose,
            receiver,
        ));
        self.hello().await;
    }

    pub async fn stop(&mut self) {
        self.ask(Ask::Quit).await;
        tokio::time::timeout(Duration::from_secs(30), &mut self.task)
            .await
            .expect("지휘자가 끝나지 않음")
            .unwrap()
            .unwrap();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// 첫 영상이나 첫 폴더를 시킨다.
pub fn order(folder: bool, both: bool) -> Ask {
    Ask::Order {
        targets: if folder {
            vec![Target::Folder(1, String::new())]
        } else {
            vec![Target::Video(v(1))]
        },
        todo: if both {
            vec![Kind::Listen, Kind::Translate]
        } else {
            vec![Kind::Listen]
        },
        redo: false,
        from: "ja".into(),
        to: None,
    }
}
