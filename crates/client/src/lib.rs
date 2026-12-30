//! 본체와의 연결. 끊기면 다시 붙고, 전체 모습에 바뀐 것을 반영해 둔다. TUI 와 GUI 가 함께 쓴다.

mod address;
mod apply;
pub mod lan;
mod local;
mod session;
#[cfg(windows)]
mod startup;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, fs, io};

pub use contract;
use contract::{Answer, Ask, Device, Overview, PRODUCT_NAME, State as WorkState};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{sleep, timeout};

/// 화면에 그릴 것
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct View {
    pub connected: bool,
    pub waiting: Option<u16>,
    pub port: Option<u16>,
    pub warning: Option<String>,
    pub overview: Overview,
    /// 연결을 바라는 기기: 번호, 이름, 숫자
    pub knock: Option<(String, String, u16)>,
}

/// 게임에 카드를 비키느라 할 일을 두고 쉬는 중
pub fn resting(overview: &Overview) -> bool {
    let left = |work: &contract::WorkView| {
        matches!(
            work.state,
            WorkState::Waiting | WorkState::WaitingModel | WorkState::Working
        )
    };
    overview.progress.resting && overview.works.iter().any(left)
}

/// 여러 곳에서 복사해 써도 연결은 하나다.
#[derive(Clone)]
pub struct Client {
    state: watch::Receiver<State>,
    remote: bool,
    #[cfg(windows)]
    startup: Option<(PathBuf, PathBuf)>,
}

struct State {
    view: Arc<View>,
    requests: Option<mpsc::UnboundedSender<(Ask, Reply)>>,
}

type Reply = oneshot::Sender<Result<Answer, String>>;
const OFFLINE: &str = "subdarak과 연결이 끊겼습니다";
/// 끈 본체가 다 닫히기를 기다리는 가장 긴 시간
const CLOSING: Duration = Duration::from_secs(30);

impl Client {
    /// `home` 의 본체에 붙는다. 본체가 없으면 `program core` 를 떼어 놓고 띄운 뒤 붙는다.
    /// 붙은 본체의 판이 다르면 한 번만 끄고 `program` 으로 다시 켠다.
    pub async fn connect(home: &Path, program: &Path) -> Result<Self, String> {
        let hello = local_greeting(home)?;
        let stream = local::first(home, program).await.map_err(failed)?;
        match Self::attach(home, program, stream, hello).await {
            Ok(client) if client.view().overview.version == contract::VERSION => return Ok(client),
            Err(e) if e != session::MISMATCH => return Err(e),
            // 새 판을 깔기 전부터 돌던 본체다. 다시 켠 뒤에도 다르면 그대로 쓴다.
            _ => {}
        }
        quit(home).await?;
        Self::start_again(home, program).await
    }

    /// `quit` 바로 뒤의 옛 본체는 연결을 받고는 끊는다. 인사가 될 때까지 켜기와 인사를 되풀이한다.
    async fn start_again(home: &Path, program: &Path) -> Result<Self, String> {
        let hello = local_greeting(home)?;
        let since = Instant::now();
        loop {
            // 새 본체가 켜지지 않으면 여기서 그 까닭이 나온다.
            let stream = local::first(home, program).await.map_err(failed)?;
            let greeted = Self::attach(home, program, stream, hello.clone());
            // 닫히지 못하는 옛 본체는 받기만 하고 답하지 않는다.
            let greeted = timeout(CLOSING, greeted).await;
            match greeted.unwrap_or_else(|_| Err(OFFLINE.into())) {
                Err(e) if e == OFFLINE && since.elapsed() < CLOSING => sleep(local::RETRY).await,
                done => return done,
            }
        }
    }

    /// 이미 켜져 있는 이 PC에만 연결한다.
    pub async fn running(home: &Path, program: &Path) -> Result<Option<Self>, String> {
        let Some(stream) = local::running(home).await.map_err(failed)? else {
            return Ok(None);
        };
        Self::attach(home, program, stream, local_greeting(home)?)
            .await
            .map(Some)
    }

    async fn attach(
        home: &Path,
        _program: &Path,
        stream: local::Stream,
        hello: Ask,
    ) -> Result<Self, String> {
        let (tx, mut state) = watch::channel(State {
            view: Arc::default(),
            requests: None,
        });
        let first = session::hello(stream, &hello, &tx).await?;
        state.mark_unchanged();
        tokio::spawn(session::run(home.to_owned(), hello, first, tx));
        Ok(Self {
            state,
            remote: false,
            #[cfg(windows)]
            startup: Some((home.to_owned(), _program.to_owned())),
        })
    }

    /// 다른 PC에 붙는다. 본체를 직접 켜지 않는다.
    pub fn remote(home: &Path, pc: lan::Pc) -> Result<Self, String> {
        Self::far(home, pc, true)
    }

    /// 본체가 일을 도와줄 PC 에 붙는다. 화면의 PC 목록에는 적지 않는다.
    pub fn helper(home: &Path, pc: lan::Pc) -> Result<Self, String> {
        Self::far(home, pc, false)
    }

    fn far(home: &Path, mut pc: lan::Pc, keep: bool) -> Result<Self, String> {
        let hello = greeting(home)?;
        if pc.id.is_empty()
            && let Some(saved) = lan::known(home)?
                .into_iter()
                .find(|p| p.address == pc.address)
        {
            pc = saved;
        }
        let mut view = View::default();
        view.overview.host = Some(Box::new(Device {
            id: pc.id.clone(),
            name: pc.name.clone(),
        }));
        let (tx, state) = watch::channel(State {
            view: Arc::new(view),
            requests: None,
        });
        let list = keep.then(|| home.to_owned());
        tokio::spawn(session::remote(list, pc, hello, tx));
        Ok(Self {
            state,
            remote: true,
            #[cfg(windows)]
            startup: None,
        })
    }

    pub async fn ask(&self, ask: Ask) -> Result<Answer, String> {
        let startup = match &ask {
            Ask::Set(contract::Change::Remote(on)) => Some(*on),
            _ => None,
        };
        if startup.is_some() && self.remote {
            return Err("부팅·자동 시작 설정은 해당 PC의 창이나 TUI에서 바꾸세요".into());
        }
        // 방화벽을 먼저 등록해야 Windows가 따로 묻지 않는다.
        #[cfg(windows)]
        let refused = match (startup, self.startup.clone()) {
            (Some(on), Some((home, program))) => {
                tokio::task::spawn_blocking(move || startup::set(&home, &program, on))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                    .err()
            }
            _ => None,
        };
        let (tx, rx) = oneshot::channel();
        self.state
            .borrow()
            .requests
            .as_ref()
            .ok_or(OFFLINE)?
            .send((ask, tx))
            .map_err(|_| OFFLINE)?;
        let answer = rx.await.map_err(|_| OFFLINE)?;
        #[cfg(windows)]
        if let (Ok(_), Some(reason)) = (&answer, refused) {
            return Err(format!("스위치는 바꿨지만 {reason}"));
        }
        answer
    }

    /// 모습이 바뀔 때까지 기다린다.
    pub async fn changed(&mut self) {
        let _ = self.state.changed().await;
    }

    pub fn view(&self) -> Arc<View> {
        self.state.borrow().view.clone()
    }
}

fn failed(why: io::Error) -> String {
    format!("subdarak 연결 실패: {why}")
}

fn greeting(home: &Path) -> Result<Ask, String> {
    let Device { name, .. } = identity(home)?;
    // `device` 번호는 누구에게나 알려 주므로, 허용받은 PC 를 알아보는 번호는 따로 둔다.
    let device = number(home, "key").map_err(|e| format!("기기 번호 파일 오류: {e}"))?;
    Ok(Ask::Hello { device, name })
}

/// 이 PC의 본체에는 `key` 를 보내지 않는다.
fn local_greeting(home: &Path) -> Result<Ask, String> {
    let Device { name, .. } = identity(home)?;
    let device = "local".into();
    Ok(Ask::Hello { device, name })
}

pub fn identity(home: &Path) -> Result<Device, String> {
    fs::create_dir_all(home).map_err(|e| format!("앱 폴더를 만들 수 없습니다: {e}"))?;
    let id = number(home, "device").map_err(|e| format!("기기 번호 파일 오류: {e}"))?;
    let name = env::var("COMPUTERNAME")
        .or_else(|_| env::var("HOSTNAME"))
        .ok()
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        })
        .unwrap_or_else(|| PRODUCT_NAME.into());
    Ok(Device { id, name })
}

/// 앱 폴더의 `file` 에 적어 둔 번호. 없으면 새로 만든다.
fn number(home: &Path, file: &str) -> io::Result<String> {
    let path = home.join(file);
    match fs::read_to_string(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let id = format!("{:016x}", getrandom::u64()?);
            fs::write(path, &id)?;
            Ok(id)
        }
        result => result,
    }
}

/// 앱 폴더: 환경 변수 `APP_HOME`, 없으면 운영체제가 정한 사용자 앱 폴더.
pub fn home() -> PathBuf {
    if let Some(path) = env::var_os("APP_HOME") {
        return path.into();
    }
    #[cfg(target_os = "macos")]
    let base = env::home_dir()
        .unwrap_or_default()
        .join("Library/Application Support");
    #[cfg(target_os = "linux")]
    let base = env::var_os("XDG_DATA_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| env::home_dir().unwrap_or_default().join(".local/share"));
    #[cfg(windows)]
    let base = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default());
    base.join(PRODUCT_NAME)
}

/// 본체와 TUI의 실행 파일 이름.
pub fn program_name() -> String {
    format!("{PRODUCT_NAME}-cli{}", env::consts::EXE_SUFFIX)
}

/// 본체가 없으면 조용히 끝나고, 있으면 연결이 닫힐 때까지 기다린다.
pub async fn quit(home: &Path) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let Some(mut stream) = local::running(home).await.map_err(|e| e.to_string())? else {
        return Ok(());
    };
    for (id, ask) in [
        (
            0,
            Ask::Hello {
                device: "local".into(),
                name: "종료".into(),
            },
        ),
        (1, Ask::Quit),
    ] {
        let mut line =
            serde_json::to_vec(&contract::Request { id, ask }).map_err(|e| e.to_string())?;
        line.push(b'\n');
        stream.write_all(&line).await.map_err(|e| e.to_string())?;
    }
    let mut bytes = [0; 4096];
    while stream.read(&mut bytes).await.map_err(|e| e.to_string())? != 0 {}
    Ok(())
}

/// 돌던 본체를 끄고 `program` 으로 다시 켠다. 돌던 것이 없으면 아무것도 하지 않는다.
pub async fn restart(home: &Path, program: &Path) -> Result<(), String> {
    if local::running(home).await.map_err(failed)?.is_none() {
        return Ok(());
    }
    quit(home).await?;
    Client::start_again(home, program).await.map(drop)
}

#[cfg(test)]
#[test]
fn the_greeting_number_is_not_the_announced_one() {
    let home = Path::new("../../target").join(format!("key-{}", std::process::id()));
    let greeted = || match greeting(&home).unwrap() {
        Ask::Hello { device, .. } => device,
        _ => unreachable!(),
    };
    let first = greeted();
    assert_ne!(first, identity(&home).unwrap().id);
    assert_eq!(first, greeted());
    fs::remove_dir_all(home).unwrap();
}
