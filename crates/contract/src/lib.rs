//! 화면과 본체가 주고받는 것의 모양. 동작은 없다.
//! 한 줄에 JSON 하나: 화면은 [`Request`], 본체는 [`Tell`] 을 보낸다.

mod models;
mod pcm;

pub use models::{Detail, Model, ModelState, Models};
pub use pcm::Pcm;
use serde::{Deserialize, Serialize};

/// 제품 이름. 실행 중에 쓰는 이름은 모두 여기에서 만든다.
pub const PRODUCT_NAME: &str = "subdarak";

/// 이 판의 번호
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 영상에서 쓰는 말을 들어 보고 정한다.
pub const AUTO: &str = "auto";

/// 폴더 번호와 그 안의 위치. 나눔표는 어느 PC 에서나 `/`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Video(pub u32, pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Listen,
    Translate,
}

/// 멈추고, 잇고, 취소하고, 앞세우는 대상
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Video(Video),
    /// 한 번에 시킨 묶음
    Batch(u64),
    /// 전체. 일시정지와 이어서만 된다.
    All,
}

/// 시키는 대상
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// 폴더 번호와 안쪽 위치(맨 위는 빈 글). 그 아래 영상 모두.
    Folder(u32, String),
    Video(Video),
}

/// 둘러볼 곳
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// 등록한 폴더의 안쪽
    Folder(u32, String),
    /// 아직 등록하지 않은 경로
    Path(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    /// 화면이 정한 번호. 답이 같은 번호로 온다.
    pub id: u64,
    pub ask: Ask,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// 처음 한 번. 아는 기기면 답 다음에 [`Tell::Overview`] 가 온다.
    Hello {
        device: String,
        name: String,
    },
    Allow {
        device: String,
    },
    Forget {
        device: String,
    },
    Disks,
    /// `skip` 번째부터 200개
    Browse {
        place: Place,
        skip: usize,
        /// 번역됨으로 볼 말. 없으면 설정의 말.
        #[serde(default)]
        to: Option<String>,
    },
    AddFolder {
        path: String,
    },
    RemoveFolder {
        id: u32,
    },
    /// 위치를 바꿔도 번호는 그대로다.
    MoveFolder {
        id: u32,
        path: String,
    },
    Order {
        targets: Vec<Target>,
        todo: Vec<Kind>,
        /// 이미 된 것도 다시
        redo: bool,
        /// 영상에서 쓰는 말 (ISO 부호)
        from: String,
        /// 번역할 말. 없으면 설정의 말.
        #[serde(default)]
        to: Option<String>,
    },
    Pause(Scope),
    Resume(Scope),
    Cancel(Scope),
    First(Scope),
    Retry(Video),
    Skip(Video),
    Set(Change),
    /// 이 이름의 모델들을 받는다
    Download(Vec<String>),
    StopDownload,
    /// 받아 둔 모델 지우기
    DropModel(String),
    /// 적은 이름이나 주소의 번역 모델을 더해 고르고 받는다
    AddModel(String),
    /// 도와주는 PC 에게: 조각들에서 가장 많이 쓰는 말. 조각마다 시작한 초와 소리.
    Spoken(Vec<(u32, Pcm)>),
    /// 도와주는 PC 에게: 조각마다 받아 적은 글 하나. 시각은 시킨 쪽이 안다.
    Hear {
        from: String,
        /// 조각마다 영상 처음부터 잰 시작(밀리초)과 소리. 이어진 조각을 아는 데 쓴다.
        sound: Vec<(u32, Pcm)>,
    },
    /// 도와주는 PC 에게: 줄마다 옮긴 글 하나
    Render {
        from: String,
        to: String,
        lines: Vec<String>,
        /// 시킨 쪽에서 직접 쓴 번역 지시
        instructions: Option<String>,
    },
    /// 본체 끄기
    Quit,
}

/// 설정 하나 바꾸기
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Language(String),
    Spoken(String),
    Listen(String),
    Translate(String),
    Remote(bool),
    Engine(Option<String>),
    Ffmpeg(Option<String>),
    Models(Option<String>),
    /// 직접 쓴 번역 지시. 없으면 모델의 기본 글.
    Instructions(Option<String>),
    /// 게임을 하는 동안 쉬기
    YieldCard(bool),
    /// 일을 나눌 PC
    Helpers(Vec<Pc>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Done,
    /// 했는데 알릴 말이 있다
    Note(String),
    /// 시킨 것을 줄에 넣었고, 없는 AI 를 이만큼(바이트) 받고 시작한다
    Fetching(u64),
    /// 처음 보는 기기: 두 화면에 뜨는 숫자
    Number(u16),
    /// 새로 등록한 폴더의 번호
    Folder(u32),
    Disks(Vec<Disk>),
    List {
        rows: Vec<Row>,
        /// 뒤에 더 있다
        more: bool,
    },
    /// [`Ask::Spoken`] 의 답
    Spoken(Option<String>),
    /// [`Ask::Hear`] 와 [`Ask::Render`] 의 답
    Texts(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    pub name: String,
    pub path: String,
}

/// 둘러본 한 줄: 하위 폴더나 영상
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    /// 옆에 번역할 말이 아닌 말의 자막이 있다
    pub source: bool,
    /// 옆에 번역할 말의 자막이 있다
    pub translated: bool,
    /// 언어 표시가 없는 자막이 있다
    pub subtitle: bool,
    /// 못 여는 폴더는 흐리게 보인다
    pub can_open: bool,
}

/// 본체가 화면에 보내는 것
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    Reply {
        id: u64,
        result: Result<Answer, String>,
    },
    /// 전체 모습. 받으면 통째로 덮는다.
    Overview(Overview),
    Works {
        /// 더해지거나 바뀐 것
        changed: Vec<WorkView>,
        gone: Vec<Video>,
        /// 차례가 바뀌었을 때만: 새 차례 전부
        order: Option<Vec<Video>>,
    },
    /// 묶음 전부
    Batches(Vec<BatchView>),
    Progress(Progress),
    /// 전체가 멈췄거나(이유와 함께) 풀렸다
    Stop(Option<Stop>),
    Settings(Settings),
    /// 자막을 다 만든 영상 전부. [`Tell::Works`] 보다 먼저 온다.
    Made(Vec<Video>),
    /// 본체가 연 포트와 자동 시작 오류
    Remote {
        port: Option<u16>,
        reason: Option<String>,
    },
    KnockEnded,
    /// 처음 보는 기기가 연결을 바란다
    Knock {
        device: String,
        name: String,
        number: u16,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Overview {
    /// 본체의 판. 0.1.0 은 보내지 않는다.
    #[serde(default)]
    pub version: String,
    /// 네트워크로 연결한 본체
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<Box<Device>>,
    pub settings: Settings,
    pub stop: Option<Stop>,
    pub batches: Vec<BatchView>,
    /// 할 차례대로
    pub works: Vec<WorkView>,
    /// 자막을 다 만든 영상. 새것부터.
    #[serde(default)]
    pub made: Vec<Video>,
    pub progress: Progress,
    /// 들을 수 있는 말과 번역할 말로 고를 수 있는 것 (ISO 부호)
    pub listen_languages: Vec<String>,
    pub translate_languages: Vec<String>,
    /// 본체가 다른 프로그램에 그래픽카드를 비킬 줄 안다 (Windows)
    #[serde(default)]
    pub games: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    /// 사람이 전체 일시정지를 눌렀다
    User,
    /// 이 PC 에 문제가 있다. 고치고 "이어서"를 누른다.
    Pc(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchView {
    pub id: u64,
    pub name: String,
    pub left: usize,
    pub total: usize,
    pub can: Vec<Button>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkView {
    pub video: Video,
    pub batch: u64,
    pub todo: Vec<Kind>,
    /// `todo` 가운데 이미 된 것
    pub done: Vec<Kind>,
    pub from: String,
    /// `from` 은 들어 보고 안 말이다.
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub to: String,
    pub state: State,
    /// 지금 누를 수 있는 것. 화면은 스스로 정하지 않는다.
    pub can: Vec<Button>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    WaitingModel,
    Working,
    Paused,
    Problem(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Pause,
    Resume,
    Cancel,
    First,
    Retry,
    Skip,
    /// 영상에서 쓰는 말을 골라 다시 시키기. 말을 알아내지 못한 영상에 있다.
    Spoken,
    /// 더 새 판이 보낸 모르는 단추. 보이지 않는다.
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// 지금 하는 영상, 하는 일, 얼마나 했나(0~1)
    pub now: Option<(Video, Kind, f32)>,
    /// 올라와 있는 상자
    pub loaded: Option<Kind>,
    /// 다른 프로그램이 그래픽카드를 쓰는 동안 쉬는 중. 화면은 할 일이 있을 때만 적는다.
    #[serde(default)]
    pub resting: bool,
    /// 재어 본 뒤부터 있다
    pub left_seconds: Option<u32>,
    /// 자막 진행과 같은 통로로 보낸다.
    #[serde(default)]
    pub models: Box<Models>,
    /// 일을 나눌 PC 마다
    #[serde(default)]
    pub helpers: Vec<Helper>,
    /// 이 PC 가 다른 PC 의 영상을 돕는 중이면 그 PC 의 이름
    #[serde(default)]
    pub helping: Option<String>,
    /// 도운 PC 가 곧 또 물을 수 있어 AI 를 올려 두고 깨어 있는 중
    #[serde(default)]
    pub kept: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Helper {
    pub id: String,
    pub name: String,
    pub state: HelperState,
    /// 그 PC 에 맡긴 영상, 하는 일, 얼마나 했나(0~1)
    pub now: Option<(Video, Kind, f32)>,
    /// 연결하지 못하는 까닭. 있으면 화면에 그대로 적는다.
    #[serde(default)]
    pub why: Option<String>,
    /// 그 PC 의 전사 AI 가 아는 말
    #[serde(default)]
    pub listen_languages: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperState {
    Disconnected,
    /// 그 PC 에서 이 숫자를 보고 허용해야 한다
    Waiting(u16),
    /// 그 PC 가 일시정지했거나 제 일을 한다
    Busy,
    /// 그 PC 에 쓸 AI 가 없다
    NoModel,
    /// 남은 영상에 그 PC 의 전사 AI 가 모르는 말이 있어 맡기지 못한다
    Unheard,
    Ready,
    /// 더 새 판이 보낸 모르는 상태
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: u32,
    pub path: String,
}

/// 그래픽카드를 빌려주는 PC
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pc {
    pub id: String,
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// 저장하는 설정. 파일에 없는 칸은 기본값이 된다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folders: Vec<Folder>,
    /// 화면에 처음 보이는 번역할 말
    pub language: String,
    /// 화면에 처음 보이는 영상에서 쓰는 말: [`AUTO`] 나 ISO 부호
    pub spoken: String,
    /// 쓰는 모델의 설명서 이름. 비었거나 설명서가 없는 이름이면 권하는 것을 쓴다.
    pub listen: String,
    pub translate: String,
    /// 다른 PC 에서 제어
    pub remote: bool,
    pub devices: Vec<Device>,
    /// 없으면 실행 파일 옆, 그다음 PATH
    pub engine: Option<String>,
    pub ffmpeg: Option<String>,
    /// 없으면 앱 폴더의 `models`
    pub models: Option<String>,
    /// 받는 모델의 이름. 비어 있지 않으면 받는 중이고, 다시 켜면 이어 받는다.
    pub fetching: Vec<String>,
    /// 직접 쓴 번역 지시. 없으면 모델의 기본 글.
    pub instructions: Option<String>,
    /// 다른 프로그램(게임)이 그래픽카드를 쓰는 동안 쉰다
    pub yield_card: bool,
    /// 일을 나눌 PC
    pub helpers: Vec<Pc>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            language: "ko".to_owned(),
            spoken: AUTO.to_owned(),
            listen: String::new(),
            translate: String::new(),
            remote: false,
            devices: Vec::new(),
            engine: None,
            ffmpeg: None,
            models: None,
            fetching: Vec::new(),
            instructions: None,
            yield_card: true,
            helpers: Vec::new(),
        }
    }
}
