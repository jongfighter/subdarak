//! 모델의 모양

use serde::{Deserialize, Serialize};

use crate::Kind;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Models {
    pub folder: String,
    pub free: Option<u64>,
    pub left_seconds: Option<u32>,
    /// 받다가 걸려 다시 해 보는 동안의 알림. 화면에 그대로 적는다.
    pub trouble: Option<String>,
    /// 이 PC 에서 자막을 만들 수 없으면 그 까닭. 화면에 그대로 적는다.
    pub unfit: Option<String>,
    /// 쓰는 번역 모델의 기본 번역 지시. 지시를 쓰지 않는 모델이면 없다.
    pub style: Option<String>,
    /// 설명서마다 하나
    pub all: Vec<Model>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    /// 설명서의 파일 이름. 설정과 [`Ask::Download`] 에 이것을 쓴다.
    pub name: String,
    pub kind: Kind,
    /// 화면에 보이는 이름
    pub title: String,
    /// 한 줄 설명
    pub about: String,
    pub detail: Detail,
    /// 아는 말 (ISO 부호와 [`AUTO`])
    pub languages: Vec<String>,
    pub size: u64,
    pub received: u64,
    pub state: ModelState,
    /// 지금 쓰는 것. 종류마다 하나다.
    pub using: bool,
    /// 이 PC 에 권하는 것. 종류마다 하나다.
    pub recommended: bool,
    /// 이 PC 의 그래픽카드에 맞는다
    pub fits: bool,
    /// 이름을 적어 직접 더한 것. 지우면 카드도 없어진다.
    #[serde(default)]
    pub own: bool,
}

/// "자세히"에 보이는 것. 모르는 칸은 비어 있다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detail {
    pub maker: String,
    pub licence: String,
    /// 받는 곳의 주소
    pub page: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelState {
    Ready,
    Missing,
    Downloading,
    Failed(String),
}
