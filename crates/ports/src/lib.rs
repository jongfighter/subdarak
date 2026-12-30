//! 지휘자가 바깥에 바라는 것 셋: 저장, 영상과 자막, 상자.

use std::future::Future;

use contract::{Disk, Kind, Place, Row, Settings, Target, Video};
use serde::{Deserialize, Serialize};

/// 안 되는 까닭. 누구의 문제인지에 따라 지휘자가 하는 일이 다르다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// 그 영상만 문제: 문제 칸으로 보내고 다음 편을 한다
    ThisVideo(String),
    /// 이 PC 의 문제: 전체를 멈춘다. 엔진이 처음부터 안 뜨는 것도 여기.
    ThisPc(String),
    /// 돌던 엔진이 죽거나 5분 동안 답이 없음: 다시 띄운다. 세 번 세는 것은 지휘자.
    Engine(String),
    /// 도와주는 PC 를 지금 못 쓴다. 영상의 탓이 아니니 다른 줄이 이어서 한다.
    Away,
}

/// 시각 붙은 글 한 줄 (초). 파일에는 `[12.1, 14.3, "글"]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "(f64, f64, String)", into = "(f64, f64, String)")]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

impl From<(f64, f64, String)> for Line {
    fn from((start, end, text): (f64, f64, String)) -> Self {
        Self { start, end, text }
    }
}

impl From<Line> for (f64, f64, String) {
    fn from(line: Line) -> Self {
        (line.start, line.end, line.text)
    }
}

/// 말이 쉬는 곳에서 자른 소리. 시각은 영상의 처음부터 잰 초, 소리는 16 kHz 모노.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub start: f64,
    pub end: f64,
    pub sound: Vec<i16>,
}

/// 소리에서 못 읽은 곳. `length` 는 영상 전체, `at` 은 (시작, 길이). 모두 초.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Holes {
    pub length: f64,
    pub at: Vec<(f64, f64)>,
}

/// 남은 일. 위에서부터 한다.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Queue {
    pub paused: bool,
    pub batches: Vec<Batch>,
    pub works: Vec<Work>,
    /// 자막을 다 만든 영상. 새것부터.
    pub made: Vec<Video>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    pub id: u64,
    pub name: String,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub video: Video,
    pub batch: u64,
    #[serde(rename = "do")]
    pub todo: Vec<Kind>,
    pub from: String,
    /// 말을 고르지 않고 시켰다. 알아낸 뒤에는 `from` 에 그 말이 있다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// 번역할 말. 빈 글로 읽힌 것은 지휘자가 설정의 말로 채운다.
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub redo: bool,
    #[serde(default)]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// 자막은 다 만들었고, `problem` 은 알리려고 남긴 말이다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub finished: bool,
}

/// 하던 영상 하나의 결과. 파일에 한 줄씩 덧붙인다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Record {
    /// 첫 줄. 크기나 말이 지금과 다르면 버리고 새로 한다.
    Head {
        video: Video,
        size: u64,
        from: String,
        /// `from` 은 들어 보고 안 말이다.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        auto: bool,
    },
    /// 몇 초까지 들었나
    Listen { listen: f64, lines: Vec<Line> },
    /// 끝까지 들었다
    Listened {
        listened: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        holes: Option<Holes>,
    },
    /// 몇 번째 줄부터(0부터) 옮긴 것인가
    Translate {
        translate: usize,
        lines: Vec<String>,
        /// 옮긴 말. 그 일의 번역할 말과 다르면 버린다.
        to: String,
    },
    /// 자막을 썼다. 다시 켰을 때 또 써서 옛 자막을 덮지 않게 한다.
    Published { published: Kind, to: String },
}

/// 저장이 안 되면(디스크 가득) 까닭을 돌려준다. 지휘자는 PC 의 문제로 본다.
pub trait Store: Send + Sync + 'static {
    fn load(&self) -> Result<(Settings, Queue), String>;
    fn save_settings(&self, settings: &Settings) -> Result<(), String>;
    fn save_queue(&self, queue: &Queue) -> Result<(), String>;
    /// 없으면 빈 것
    fn work(&self, video: &Video) -> Vec<Record>;
    fn append(&self, video: &Video, record: &Record) -> Result<(), String>;
    /// work 파일 지우기
    fn finish(&self, video: &Video) -> Result<(), String>;
}

/// 시킨 것에서 찾은 영상 하나와 옆의 자막
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub video: Video,
    /// 원어 자막이 있다
    pub source: bool,
    /// 옮긴 자막이 있다
    pub translated: bool,
}

/// 영상과 자막. 경로를 아는 것은 이것뿐이다.
pub trait Media: Send + Sync + 'static {
    type Sound: Sound;

    /// 켤 때와 설정이 바뀔 때마다 지휘자가 부른다(폴더 위치, ffmpeg 자리).
    fn set(&self, settings: &Settings);
    fn disks(&self) -> Vec<Disk>;
    /// `skip` 번째부터 200개와, 뒤에 더 있는지. `to` 는 번역됨으로 볼 말.
    fn browse(&self, place: &Place, skip: usize, to: &str) -> Result<(Vec<Row>, bool), String>;
    /// 시킨 대상의 영상 모두(폴더 안은 이름 차례)와 각각의 `from` 원어 자막, `to` 자막.
    /// 폴더는 한 번씩만 훑는다. 영상이 없거나 폴더를 못 열면 까닭.
    fn survey(&self, targets: &[Target], from: &str, to: &str) -> Result<Vec<Found>, String>;
    fn size(&self, video: &Video) -> Result<u64, Fail>;
    /// 듣기는 `language` 원어 자막이, 옮기기는 `language` 로 옮긴 자막이 옆에 있나
    fn is_done(&self, video: &Video, kind: Kind, language: &str) -> bool;
    /// 소리를 처음부터 뽑기 시작한다. 소리가 없으면 [`Fail::ThisVideo`].
    /// 소리가 여러 길이면 `from` 말의 것, 없으면 첫 길.
    fn open(
        &self,
        video: &Video,
        from: &str,
    ) -> impl Future<Output = Result<Self::Sound, Fail>> + Send;
    /// 옆의 원어 자막. 없으면 `None`. 말을 모르면 `to` 가 아닌 말의 것.
    fn read_source(&self, video: &Video, from: &str, to: &str) -> Result<Option<Vec<Line>>, Fail>;
    /// 전사는 `영상.<언어>.srt`, 번역은 `영상.srt` 로 쓴다. 빈 글은 쓰지 않는다.
    /// 그 자리에 있던 것은 다른 말이면 그 말의 이름으로, 아니면 `.이전` 으로 남긴다.
    fn write(&self, video: &Video, kind: Kind, language: &str, lines: &[Line]) -> Result<(), Fail>;
}

pub trait Sound: Send + 'static {
    /// 영상 전체의 길이(초). 알 수 없으면 `None`.
    fn length(&self) -> Option<f64>;
    /// 못 읽어 무음으로 채운 곳 (시작, 길이) 초. 다 내준 뒤에 온전하다.
    fn holes(&self) -> Vec<(f64, f64)>;
    /// 다음 표본, 많아야 `max` 개. 다 내줬으면 `None`.
    fn next(&mut self, max: usize) -> impl Future<Output = Result<Option<Vec<i16>>, Fail>> + Send;
}

/// 모델 상자. 전사와 번역이 하나씩이고, 카드에 자리가 있으면 둘이 함께 올라와 있다.
/// 듣고 옮기는 `pc` 는 일을 맡는 PC 의 번호이고, 빈 글이 이 PC 다. 올리고 내리는 것은 이 PC 만이다.
pub trait Boxes: Send + Sync + 'static {
    type Cutter: Cutter;

    /// 켤 때와 설정이 바뀔 때마다 지휘자가 부른다(고른 상자, 엔진과 모델의 자리, 번역 지시).
    fn set(&self, settings: &Settings);
    /// 일을 나눌 PC 마다 지금 어떤가. 맡긴 일은 지휘자가 채운다.
    fn helpers(&self) -> Vec<contract::Helper>;
    fn models(&self) -> contract::Models;
    /// 모델 폴더가 `old` 에서 바뀌었다. 옛 폴더의 모델을 새 폴더로 옮기고 받다 만 것은 지운다.
    /// 안 되면 (모델 이름, 까닭).
    fn move_models(&self, old: &Settings) -> Result<(), (String, String)>;
    /// `names` 의 모델을 차례로 받는다. 안 되면 (모델 이름, 까닭).
    /// 그만두면(true) 받던 파일을 지우고, 본체 종료면(false) 남긴다.
    fn download(
        &self,
        names: &[String],
        stop: impl Future<Output = bool> + Send,
    ) -> impl Future<Output = Result<(), (String, String)>> + Send;
    /// 받아 둔 모델의 파일을 지운다. 쓰는 모델은 지우지 않는다.
    fn drop_model(&self, name: &str) -> Result<(), String>;
    /// 적은 이름이나 주소의 번역 모델을 고를 수 있게 더한다. 답은 모델 이름이고, 안 되면 까닭.
    fn add_model(&self, text: &str) -> impl Future<Output = Result<String, String>> + Send;
    /// 모델이 아는 말
    fn languages(&self, kind: Kind) -> Vec<String>;
    /// 번역할 말로 내놓는 것
    fn targets(&self) -> Vec<String>;
    /// 한 번에 맡길 양: 듣기는 조각 수, 옮기기는 줄 수
    fn at_once(&self, kind: Kind) -> usize;
    /// 그 일의 상자가 올라와 있다
    fn up(&self, kind: Kind) -> bool;
    /// 전사와 번역의 상자를 함께 올려 둘 수 있다
    fn both(&self) -> bool;
    /// 준비가 끝나면 돌아온다. 옆에 올리다 안 되면 다른 것을 내리고 혼자 올린다.
    fn load(&self, kind: Kind) -> impl Future<Output = Result<(), Fail>> + Send;
    /// 모두 내린다. 엔진 프로세스가 끝난 뒤에 돌아온다.
    fn unload(&self) -> impl Future<Output = ()> + Send;
    /// 조각들에서 가장 많이 쓰는 말. 알 수 없으면 `None`.
    fn spoken(
        &self,
        pc: &str,
        pieces: &[Piece],
    ) -> impl Future<Output = Result<Option<String>, Fail>> + Send;
    /// 조각 하나가 줄 하나. 차례와 수가 같다.
    fn listen(
        &self,
        pc: &str,
        pieces: &[Piece],
        from: &str,
    ) -> impl Future<Output = Result<Vec<Line>, Fail>> + Send;
    /// 줄 수와 차례가 같다. 답이 없는 줄은 빈 글. `own` 은 시킨 PC 에서 직접 쓴 번역 지시.
    fn translate(
        &self,
        pc: &str,
        lines: &[String],
        from: &str,
        to: &str,
        own: Option<&str>,
    ) -> impl Future<Output = Result<Vec<String>, Fail>> + Send;
    /// 처음부터 뽑은 소리를 자르는 도구. `second` 초까지는 이미 들었으니 그 앞의 조각은 버린다.
    /// 말 찾는 모델은 몇 분 앞까지 기억하므로, 이어 들을 때도 처음부터 훑어야 같은 자리에서 잘린다.
    fn cutter(&self, second: f64) -> Self::Cutter;
}

pub trait Cutter: Send + 'static {
    /// 소리를 더 넣고, 다 된 조각을 받는다.
    fn push(&mut self, sound: &[i16]) -> Vec<Piece>;
    /// 소리가 끝났다. 남은 조각을 받는다.
    fn end(&mut self) -> Vec<Piece>;
}
