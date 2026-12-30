//! 이 PC 의 상자에, 그래픽카드를 빌려주는 PC 들을 더한 것. 자막을 쓰는 것은 언제나 이 PC 다.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use boxes::Shelf;
use client::{Client, View, lan};
use contract::{
    Answer, Ask, Helper, HelperState, Kind, ModelState, Models, Pc, Pcm, Settings, State,
};
use ports::{Boxes, Fail, Line, Piece};

pub struct Cards {
    home: PathBuf,
    here: Shelf,
    far: Mutex<Vec<(Pc, Client)>>,
}

impl Cards {
    pub fn new(home: &Path, here: Shelf) -> Self {
        Self {
            home: home.to_owned(),
            here,
            far: Mutex::default(),
        }
    }

    fn far(&self) -> MutexGuard<'_, Vec<(Pc, Client)>> {
        self.far.lock().unwrap_or_else(|e| e.into_inner())
    }

    async fn ask(&self, pc: &str, ask: Ask) -> Result<Answer, Fail> {
        let client = self.far().iter().find(|(far, _)| far.id == pc).cloned();
        let Some((_, client)) = client else {
            return Err(Fail::Away);
        };
        client.ask(ask).await.map_err(|_| Fail::Away)
    }

    async fn texts(&self, pc: &str, ask: Ask) -> Result<Vec<String>, Fail> {
        match self.ask(pc, ask).await? {
            Answer::Texts(texts) => Ok(texts),
            _ => Err(Fail::Away),
        }
    }
}

/// 조각마다 시작한 때와 소리. `at` 은 시작 초를 보낼 단위로 바꾼다.
fn sound(pieces: &[Piece], at: impl Fn(f64) -> u32) -> Vec<(u32, Pcm)> {
    pieces
        .iter()
        .map(|piece| (at(piece.start), Pcm(piece.sound.clone())))
        .collect()
}

/// 그 PC 가 보낸 모습으로 지금 맡길 수 있는지 안다.
fn state(view: &View) -> HelperState {
    if let Some(number) = view.waiting {
        return HelperState::Waiting(number);
    }
    if !view.connected {
        return HelperState::Disconnected;
    }
    let all = &view.overview;
    let own = |work: &contract::WorkView| matches!(work.state, State::Waiting | State::Working);
    let models = &all.progress.models;
    if all.stop.is_some() || all.progress.resting || all.works.iter().any(own) {
        HelperState::Busy
    } else if models.unfit.is_some()
        || (models.all.iter()).any(|model| model.using && model.state != ModelState::Ready)
    {
        HelperState::NoModel
    } else {
        HelperState::Ready
    }
}

impl Boxes for Cards {
    type Cutter = <Shelf as Boxes>::Cutter;

    fn set(&self, settings: &Settings) {
        self.here.set(settings);
        let mut far = self.far();
        far.retain(|(pc, _)| settings.helpers.contains(pc));
        for pc in &settings.helpers {
            if far.iter().any(|(known, _)| known == pc) {
                continue;
            }
            let at = lan::Pc {
                id: pc.id.clone(),
                name: pc.name.clone(),
                address: pc.address.clone(),
            };
            // 실패하는 것은 이 PC 의 기기 번호를 못 읽을 때뿐이다.
            if let Ok(client) = Client::helper(&self.home, at) {
                far.push((pc.clone(), client));
            }
        }
    }

    fn helpers(&self) -> Vec<Helper> {
        self.far()
            .iter()
            .map(|(pc, client)| {
                let view = client.view();
                Helper {
                    id: pc.id.clone(),
                    name: pc.name.clone(),
                    state: state(&view),
                    now: None,
                    why: view.warning.clone().filter(|_| !view.connected),
                    listen_languages: view.overview.listen_languages.clone(),
                }
            })
            .collect()
    }

    fn models(&self) -> Models {
        self.here.models()
    }

    fn move_models(&self, old: &Settings) -> Result<(), (String, String)> {
        self.here.move_models(old)
    }

    async fn download(
        &self,
        names: &[String],
        stop: impl Future<Output = bool> + Send,
    ) -> Result<(), (String, String)> {
        self.here.download(names, stop).await
    }

    fn drop_model(&self, name: &str) -> Result<(), String> {
        self.here.drop_model(name)
    }

    async fn add_model(&self, text: &str) -> Result<String, String> {
        self.here.add_model(text).await
    }

    fn languages(&self, kind: Kind) -> Vec<String> {
        self.here.languages(kind)
    }

    fn targets(&self) -> Vec<String> {
        self.here.targets()
    }

    fn at_once(&self, kind: Kind) -> usize {
        self.here.at_once(kind)
    }

    fn up(&self, kind: Kind) -> bool {
        self.here.up(kind)
    }

    fn both(&self) -> bool {
        self.here.both()
    }

    async fn load(&self, kind: Kind) -> Result<(), Fail> {
        self.here.load(kind).await
    }

    async fn unload(&self) {
        self.here.unload().await
    }

    async fn spoken(&self, pc: &str, pieces: &[Piece]) -> Result<Option<String>, Fail> {
        if pc.is_empty() {
            return self.here.spoken(pc, pieces).await;
        }
        // 앞에 다른 말 광고가 붙었는지는 조각의 시각으로 안다.
        let ask = Ask::Spoken(sound(pieces, |second| second as u32));
        match self.ask(pc, ask).await? {
            Answer::Spoken(found) => Ok(found),
            _ => Err(Fail::Away),
        }
    }

    async fn listen(&self, pc: &str, pieces: &[Piece], from: &str) -> Result<Vec<Line>, Fail> {
        if pc.is_empty() {
            return self.here.listen(pc, pieces, from).await;
        }
        let ask = Ask::Hear {
            from: from.into(),
            sound: sound(pieces, |second| (second * 1000.0).round() as u32),
        };
        let texts = self.texts(pc, ask).await?;
        Ok(pieces
            .iter()
            .zip(texts)
            .map(|(piece, text)| Line {
                start: piece.start,
                end: piece.end,
                text,
            })
            .collect())
    }

    async fn translate(
        &self,
        pc: &str,
        lines: &[String],
        from: &str,
        to: &str,
        own: Option<&str>,
    ) -> Result<Vec<String>, Fail> {
        if pc.is_empty() {
            return self.here.translate(pc, lines, from, to, own).await;
        }
        let ask = Ask::Render {
            from: from.into(),
            to: to.into(),
            lines: lines.to_vec(),
            instructions: own.map(Into::into),
        };
        self.texts(pc, ask).await
    }

    fn cutter(&self, second: f64) -> Self::Cutter {
        self.here.cutter(second)
    }
}
