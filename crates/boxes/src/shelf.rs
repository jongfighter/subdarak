//! 상자 선반: 설정이 고른 설명서로 일마다 엔진을 올리고 내리고 말을 건다.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use contract::{Kind, Settings};
use ports::{Boxes, Fail, Line, Piece};

use crate::add;
use crate::card::{self, Asked, Gpu};
use crate::cutter::PieceCutter;
use crate::download::{self, Trouble};
use crate::engine::{self, Engine};
use crate::find::{find, program};
use crate::leftover;
use crate::listen::{spoken, transcribe};
use crate::manual::{Listen, Manual, Work};
use crate::translate::translate;

/// 두 상자를 함께 올릴 때 화면과 다른 프로그램의 몫으로 남기는 메모리 (MiB)
const SPARE: f64 = 2048.0;

struct Loaded {
    kind: Kind,
    manual: Arc<Manual>,
    engine: Arc<Engine>,
}

pub struct Shelf {
    /// 앱 폴더
    pub(crate) home: PathBuf,
    settings: Mutex<Settings>,
    loaded: Mutex<Vec<Loaded>>,
    /// 혼자 올라온 엔진이 말한 빈 메모리 (MiB)
    free: Mutex<Option<f64>>,
    card: Mutex<Asked>,
    trouble: Mutex<Option<Trouble>>,
    /// 자막을 만들 수 없다고 나온 동안 카드를 다시 묻는 사이
    pub recheck: Duration,
    /// 새로 받은 것이 없을 때 다시 받기까지 쉬는 시간
    pub retry: Duration,
}

impl Shelf {
    /// 지난 실행이 남긴 엔진이 아직 살아 있으면 끈다.
    pub fn new(home: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(home)
            .map_err(|e| format!("앱 폴더를 만들지 못함 ({}): {e}", home.display()))?;
        for kind in [Kind::Listen, Kind::Translate] {
            leftover::stop_old(&engine::pid_file(home, kind))?;
        }
        leftover::stop_old(&home.join("download.pid"))?;
        Ok(Self {
            home: home.to_owned(),
            settings: Mutex::new(Settings::default()),
            loaded: Mutex::default(),
            free: Mutex::default(),
            card: Mutex::default(),
            trouble: Mutex::default(),
            recheck: Duration::from_secs(60),
            retry: Duration::from_secs(10),
        })
    }

    pub(crate) fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// 쓰는 설명서의 이름. 비었거나 설명서가 없는 이름이면 권하는 것인데,
    /// 권한다고 적힌 것 가운데 카드에 맞고 이미 받아 둔 것이 있으면 그것.
    pub(crate) fn chosen(&self, kind: Kind, settings: &Settings) -> String {
        let name = match kind {
            Kind::Listen => &settings.listen,
            Kind::Translate => &settings.translate,
        };
        if Manual::exists(&self.home, name) {
            name.clone()
        } else {
            self.best(kind, Some(&download::folder(&self.home, settings)))
        }
    }

    /// 권한다고 적힌 것 가운데 카드에 맞는 가장 큰 것. 맞는 것이 없거나 모르면 가장 작은 것.
    pub(crate) fn recommended(&self, kind: Kind) -> String {
        self.best(kind, None)
    }

    /// `dir` 을 주면 거기에 받아 둔 것을 먼저 고른다.
    fn best(&self, kind: Kind, dir: Option<&Path>) -> String {
        let gpu = self.gpu();
        Manual::all(&self.home)
            .into_iter()
            .filter(|(_, manual)| manual.kind() == kind)
            .min_by_key(|(_, manual)| {
                let gb = manual.card_gb.unwrap_or(0.0);
                let fits = gpu.as_ref().is_some_and(|gpu| card::enough(gpu, gb));
                let size = (gb * 1024.0) as i64;
                let kept =
                    manual.recommended && fits && dir.is_some_and(|dir| download::has(dir, manual));
                (
                    !kept,
                    !manual.recommended,
                    !fits,
                    if fits { -size } else { size },
                )
            })
            .map(|(name, _)| name)
            .unwrap_or_default()
    }

    /// 받다가 걸린 까닭. 그 뒤로 더 받아졌으면 없다.
    pub(crate) fn trouble(&self) -> Option<String> {
        lock(&self.trouble).as_ref().and_then(Trouble::still)
    }

    pub(crate) fn set_trouble(&self, trouble: Option<Trouble>) {
        *lock(&self.trouble) = trouble;
    }

    /// 마지막으로 물어 안 카드
    pub(crate) fn gpu(&self) -> Option<Gpu> {
        lock(&self.card).gpu.clone()
    }

    /// 엔진의 자리가 바뀌었거나, 자막을 만들 수 없다고 나온 지 오래면 카드를 다시 묻는다.
    /// 엔진을 돌려 보는 일이라 고리 밖에서만 부른다.
    pub(crate) fn look_at_card(&self, settings: &Settings) {
        let program = program(settings).ok();
        let unfit = self
            .gpu()
            .is_some_and(|gpu| card::unfit(&gpu, &Manual::all(&self.home)).is_some());
        {
            let asked = lock(&self.card);
            let old = asked.at.is_none_or(|at| at.elapsed() >= self.recheck);
            if asked.is_for(&program) && !(unfit && old) {
                return;
            }
        }
        // 묻는 동안에도 다른 곳은 앞의 답을 쓴다.
        let asked = Asked::now(program);
        *lock(&self.card) = asked;
    }

    /// 고른 설명서. 하는 일이 다르면 오류.
    pub(crate) fn manual(&self, kind: Kind, settings: &Settings) -> Result<Manual, String> {
        let name = self.chosen(kind, settings);
        let manual = Manual::find(&self.home, &name)?;
        if manual.kind() == kind {
            Ok(manual)
        } else {
            Err(format!("설명서 {name} 은 {kind:?} 용이 아님"))
        }
    }

    fn ready(&self, kind: Kind) -> Result<(Arc<Manual>, Arc<Engine>), Fail> {
        lock(&self.loaded)
            .iter()
            .find(|l| l.kind == kind)
            .map(|l| (l.manual.clone(), l.engine.clone()))
            .ok_or_else(|| Fail::ThisPc(format!("{kind:?} 상자가 올라와 있지 않음")))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Boxes for Shelf {
    type Cutter = PieceCutter;

    fn set(&self, settings: &Settings) {
        let mut old = lock(&self.settings);
        // AI 나 엔진이 바뀌면 함께 올릴 수 있는지 다시 알아본다.
        if (&old.listen, &old.translate, &old.engine)
            != (&settings.listen, &settings.translate, &settings.engine)
        {
            *lock(&self.free) = None;
        }
        *old = settings.clone();
    }

    /// 선반은 이 PC 의 것만 안다. 다른 PC 를 잇는 것은 바깥이다.
    fn helpers(&self) -> Vec<contract::Helper> {
        Vec::new()
    }

    fn models(&self) -> contract::Models {
        download::models(self)
    }

    fn move_models(&self, old: &Settings) -> Result<(), (String, String)> {
        download::move_models(self, old)
    }

    async fn download(
        &self,
        names: &[String],
        stop: impl Future<Output = bool> + Send,
    ) -> Result<(), (String, String)> {
        download::download(self, names, stop).await
    }

    fn drop_model(&self, name: &str) -> Result<(), String> {
        add::drop_model(self, name)
    }

    async fn add_model(&self, text: &str) -> Result<String, String> {
        add::add(self, text).await
    }

    fn languages(&self, kind: Kind) -> Vec<String> {
        match self.manual(kind, &self.settings()) {
            Ok(manual) => manual.languages.into_keys().collect(),
            Err(_) => Vec::new(),
        }
    }

    fn targets(&self) -> Vec<String> {
        match self.manual(Kind::Translate, &self.settings()) {
            Ok(Manual {
                work: Work::Translate(t),
                ..
            }) => t.targets,
            _ => Vec::new(),
        }
    }

    fn at_once(&self, kind: Kind) -> usize {
        let at_once = match self.manual(kind, &self.settings()) {
            Ok(Manual {
                work: Work::Translate(t),
                parallel,
                ..
            }) => t.batch * parallel,
            // 붙여 들을 묶음이 한 번 묻는 끝에서 잘리는 일이 드물게 여러 배를 모은다.
            Ok(Manual {
                work: Work::Listen(Listen { join: Some(_), .. }),
                parallel,
                ..
            }) => parallel * 6,
            Ok(manual) => manual.parallel,
            Err(_) => 1,
        };
        at_once.max(1)
    }

    fn up(&self, kind: Kind) -> bool {
        lock(&self.loaded).iter().any(|l| l.kind == kind)
    }

    fn both(&self) -> bool {
        let Some(free) = *lock(&self.free) else {
            return false;
        };
        let settings = self.settings();
        let memory = |kind| self.manual(kind, &settings).ok()?.memory_gb;
        let (Some(listen), Some(translate)) = (memory(Kind::Listen), memory(Kind::Translate))
        else {
            return false;
        };
        let need = (listen + translate) * 1024.0;
        // 함께 쓰는 메모리의 맥은 엔진이 말한 것이 넉넉해도 카드 몫을 넘지 않는다.
        need + SPARE <= free && self.gpu().is_none_or(|gpu| need <= gpu.mib as f64)
    }

    async fn load(&self, kind: Kind) -> Result<(), Fail> {
        let settings = self.settings();
        let manual = self.manual(kind, &settings).map_err(Fail::ThisPc)?;
        let found = find(&settings, &self.home, &manual)?;
        let beside = !lock(&self.loaded).is_empty();
        let engine = match Engine::start(&found, &manual, &self.home).await {
            // 옆에는 자리가 없었다. 혼자 올린다.
            Err(_) if beside => {
                self.unload().await;
                Engine::start(&found, &manual, &self.home).await?
            }
            started => started?,
        };
        let mut loaded = lock(&self.loaded);
        if loaded.is_empty() {
            *lock(&self.free) = engine.free;
        }
        loaded.push(Loaded {
            kind,
            manual: Arc::new(manual),
            engine: Arc::new(engine),
        });
        Ok(())
    }

    async fn unload(&self) {
        let loaded = std::mem::take(&mut *lock(&self.loaded));
        for loaded in loaded {
            loaded.engine.stop().await;
        }
    }

    async fn spoken(&self, _: &str, pieces: &[Piece]) -> Result<Option<String>, Fail> {
        let (manual, engine) = self.ready(Kind::Listen)?;
        spoken(&engine, &manual, pieces).await
    }

    async fn listen(&self, _: &str, pieces: &[Piece], from: &str) -> Result<Vec<Line>, Fail> {
        let (manual, engine) = self.ready(Kind::Listen)?;
        transcribe(&engine, &manual, pieces, from).await
    }

    async fn translate(
        &self,
        _: &str,
        lines: &[String],
        from: &str,
        to: &str,
        own: Option<&str>,
    ) -> Result<Vec<String>, Fail> {
        let (manual, engine) = self.ready(Kind::Translate)?;
        let done = translate(&engine, &manual, lines, from, to, own).await?;
        Ok(done.lines)
    }

    fn cutter(&self, second: f64) -> PieceCutter {
        PieceCutter::new(second)
    }
}
