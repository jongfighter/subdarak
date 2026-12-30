use super::*;
use ports::Found;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::{Semaphore, mpsc};

#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    Download,
    Open(Video),
    Load(Kind),
    Unload,
    Listen(Video, f64),
    Translate(Vec<String>),
    /// 도와주는 PC 에 맡긴 듣기
    Far(Video, f64),
    Aborted,
    Saved(Video, Record),
    Written(Video, String, Vec<Line>),
    Finished(Video),
}

#[derive(Clone)]
pub struct Log {
    pub notes: Arc<Mutex<Vec<Note>>>,
    pub send: mpsc::UnboundedSender<Note>,
}

impl Log {
    fn add(&self, note: Note) {
        self.notes.lock().unwrap().push(note.clone());
        let _ = self.send.send(note);
    }

    pub fn all(&self) -> Vec<Note> {
        self.notes.lock().unwrap().clone()
    }
}

#[derive(Clone)]
pub struct Memory {
    pub state: Arc<Mutex<(Settings, Queue)>>,
    pub records: Arc<Mutex<HashMap<Video, Vec<Record>>>>,
    pub log: Log,
}

impl Store for Memory {
    fn load(&self) -> Result<(Settings, Queue), String> {
        Ok(self.state.lock().unwrap().clone())
    }
    fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        self.state.lock().unwrap().0 = settings.clone();
        Ok(())
    }
    fn save_queue(&self, queue: &Queue) -> Result<(), String> {
        self.state.lock().unwrap().1 = queue.clone();
        Ok(())
    }
    fn work(&self, video: &Video) -> Vec<Record> {
        self.records
            .lock()
            .unwrap()
            .get(video)
            .cloned()
            .unwrap_or_default()
    }
    fn append(&self, video: &Video, record: &Record) -> Result<(), String> {
        self.records
            .lock()
            .unwrap()
            .entry(video.clone())
            .or_default()
            .push(record.clone());
        self.log.add(Note::Saved(video.clone(), record.clone()));
        Ok(())
    }
    fn finish(&self, video: &Video) -> Result<(), String> {
        self.records.lock().unwrap().remove(video);
        self.log.add(Note::Finished(video.clone()));
        Ok(())
    }
}

#[derive(Clone)]
pub struct Films {
    pub log: Log,
    pub written: Arc<Mutex<Subtitles>>,
    /// 소리에서 못 읽은 곳. 있으면 영상은 10분짜리다.
    pub holes: Arc<Mutex<Vec<(f64, f64)>>>,
    pub gone: Arc<Mutex<bool>>,
}

type Subtitles = HashMap<(Video, String), Vec<Line>>;

pub struct Audio {
    holes: Vec<(f64, f64)>,
    video: i16,
    next: usize,
}

impl Sound for Audio {
    fn length(&self) -> Option<f64> {
        Some(if self.holes.is_empty() { 3.0 } else { 600.0 })
    }
    fn holes(&self) -> Vec<(f64, f64)> {
        self.holes.clone()
    }
    async fn next(&mut self, max: usize) -> Result<Option<Vec<i16>>, Fail> {
        assert!(max > 0);
        if self.next >= 3 {
            return Ok(None);
        }
        self.next += 1;
        Ok(Some(vec![self.video]))
    }
}

impl Media for Films {
    type Sound = Audio;
    fn set(&self, _: &Settings) {}
    fn disks(&self) -> Vec<contract::Disk> {
        vec![]
    }
    fn browse(
        &self,
        _: &contract::Place,
        _: usize,
        _: &str,
    ) -> Result<(Vec<contract::Row>, bool), String> {
        Ok((vec![], false))
    }
    fn survey(&self, targets: &[Target], from: &str, to: &str) -> Result<Vec<Found>, String> {
        let videos = targets.iter().flat_map(|target| match target {
            Target::Folder(..) => vec![v(1), v(2)],
            Target::Video(video) => vec![video.clone()],
        });
        Ok(videos
            .map(|video| Found {
                source: self.is_done(&video, Kind::Listen, from),
                translated: self.is_done(&video, Kind::Translate, to),
                video,
            })
            .collect())
    }
    fn size(&self, _: &Video) -> Result<u64, Fail> {
        if *self.gone.lock().unwrap() {
            return Err(Fail::ThisPc("디스크가 빠짐".into()));
        }
        Ok(100)
    }
    fn is_done(&self, video: &Video, _: Kind, language: &str) -> bool {
        self.written
            .lock()
            .unwrap()
            .contains_key(&(video.clone(), language.to_owned()))
    }
    async fn open(&self, video: &Video, _: &str) -> Result<Audio, Fail> {
        self.log.add(Note::Open(video.clone()));
        Ok(Audio {
            holes: self.holes.lock().unwrap().clone(),
            video: video.1.parse().unwrap(),
            next: 0,
        })
    }
    fn read_source(&self, video: &Video, from: &str, _: &str) -> Result<Option<Vec<Line>>, Fail> {
        Ok(self
            .written
            .lock()
            .unwrap()
            .get(&(video.clone(), from.to_owned()))
            .cloned())
    }
    fn write(&self, video: &Video, _: Kind, language: &str, lines: &[Line]) -> Result<(), Fail> {
        self.written
            .lock()
            .unwrap()
            .insert((video.clone(), language.to_owned()), lines.to_vec());
        self.log.add(Note::Written(
            video.clone(),
            language.to_owned(),
            lines.to_vec(),
        ));
        Ok(())
    }
}

pub struct Cut {
    at: f64,
    second: f64,
}

impl Cutter for Cut {
    fn push(&mut self, sound: &[i16]) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for &sample in sound {
            if self.at >= self.second {
                pieces.push(Piece {
                    start: self.at,
                    end: self.at + 1.0,
                    sound: vec![sample],
                });
            }
            self.at += 1.0;
        }
        pieces
    }
    fn end(&mut self) -> Vec<Piece> {
        vec![]
    }
}

#[derive(Clone)]
pub struct Engines {
    pub log: Log,
    pub gate: Arc<Semaphore>,
    pub failures: Arc<Mutex<VecDeque<Fail>>>,
    pub missing: Arc<Mutex<bool>>,
    pub loaded: Arc<Mutex<Vec<Kind>>>,
    pub helpers: Arc<Mutex<Vec<contract::Helper>>>,
    pub far: Arc<Semaphore>,
}

struct Running {
    log: Log,
    done: bool,
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.done {
            self.log.add(Note::Aborted);
        }
    }
}

impl Engines {
    async fn wait(&self, gate: &Semaphore, note: Note) -> Result<(), Fail> {
        let mut running = Running {
            log: self.log.clone(),
            done: false,
        };
        self.log.add(note);
        gate.acquire().await.unwrap().forget();
        running.done = true;
        match self.failures.lock().unwrap().pop_front() {
            Some(fail) => Err(fail),
            None => Ok(()),
        }
    }
}

impl Boxes for Engines {
    type Cutter = Cut;
    fn set(&self, _: &Settings) {}
    fn helpers(&self) -> Vec<contract::Helper> {
        self.helpers.lock().unwrap().clone()
    }
    fn models(&self) -> contract::Models {
        let mut models = contract::Models::default();
        if *self.missing.lock().unwrap() {
            models.all.push(contract::Model {
                name: "듣기".into(),
                kind: Kind::Listen,
                title: "듣기".into(),
                about: String::new(),
                detail: contract::Detail::default(),
                languages: Vec::new(),
                size: 10,
                received: 0,
                state: contract::ModelState::Missing,
                using: true,
                recommended: true,
                fits: true,
                own: false,
            });
        }
        models
    }
    fn move_models(&self, _: &Settings) -> Result<(), (String, String)> {
        Ok(())
    }
    fn drop_model(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    async fn add_model(&self, _: &str) -> Result<String, String> {
        Ok("own-1".into())
    }
    async fn download(
        &self,
        _: &[String],
        stop: impl Future<Output = bool> + Send,
    ) -> Result<(), (String, String)> {
        self.log.add(Note::Download);
        tokio::select! {
            _ = stop => {}
            permit = self.gate.acquire() => {
                permit.unwrap().forget();
                *self.missing.lock().unwrap() = false;
            }
        }
        Ok(())
    }
    fn languages(&self, _: Kind) -> Vec<String> {
        vec!["auto".into(), "ja".into(), "ko".into(), "en".into()]
    }
    fn targets(&self) -> Vec<String> {
        vec!["ko".into(), "en".into()]
    }
    fn at_once(&self, kind: Kind) -> usize {
        if kind == Kind::Listen { 1 } else { 2 }
    }
    fn up(&self, kind: Kind) -> bool {
        self.loaded.lock().unwrap().contains(&kind)
    }
    fn both(&self) -> bool {
        false
    }
    async fn load(&self, kind: Kind) -> Result<(), Fail> {
        self.loaded.lock().unwrap().push(kind);
        self.log.add(Note::Load(kind));
        Ok(())
    }
    async fn unload(&self) {
        self.loaded.lock().unwrap().clear();
        self.log.add(Note::Unload);
    }
    async fn spoken(&self, _: &str, pieces: &[Piece]) -> Result<Option<String>, Fail> {
        let late = pieces[0].start >= 120.0;
        Ok(Some(if late { "en" } else { "ja" }.into()))
    }
    async fn listen(&self, pc: &str, pieces: &[Piece], _: &str) -> Result<Vec<Line>, Fail> {
        assert_eq!(pieces.len(), 1);
        let piece = &pieces[0];
        let id = piece.sound[0] as u32;
        if pc.is_empty() {
            let note = Note::Listen(v(id), piece.start);
            self.wait(&self.gate, note).await?;
        } else {
            self.wait(&self.far, Note::Far(v(id), piece.start)).await?;
        }
        Ok(vec![line(id, piece.start as usize)])
    }
    async fn translate(
        &self,
        _: &str,
        lines: &[String],
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> Result<Vec<String>, Fail> {
        self.wait(&self.gate, Note::Translate(lines.to_vec()))
            .await?;
        Ok(lines.iter().map(|text| format!("옮김 {text}")).collect())
    }
    fn cutter(&self, second: f64) -> Cut {
        Cut { at: 0.0, second }
    }
}

pub fn v(id: u32) -> Video {
    Video(1, id.to_string())
}

pub fn line(id: u32, index: usize) -> Line {
    Line {
        start: index as f64,
        end: index as f64 + 1.0,
        text: format!("{id}:{index}"),
    }
}

pub fn work(id: u32, todo: Vec<Kind>) -> Work {
    Work {
        video: v(id),
        batch: 1,
        todo,
        from: "ja".into(),
        auto: false,
        to: "ko".into(),
        redo: false,
        paused: false,
        problem: None,
        finished: false,
    }
}

pub fn head(id: u32) -> Record {
    Record::Head {
        video: v(id),
        size: 100,
        from: "ja".into(),
        auto: false,
    }
}

pub fn queued(works: Vec<Work>) -> Queue {
    Queue {
        paused: false,
        batches: vec![Batch {
            id: 1,
            name: "시험".into(),
            total: works.len(),
        }],
        works,
        made: Vec::new(),
    }
}
