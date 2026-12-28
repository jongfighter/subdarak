//! 상자 설명서. 모델에 딸린 것은 모두 여기서 온다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use contract::Kind;
use serde::Deserialize;

/// 이름만 적은 기존 설명서는 이미 놓인 파일을 쓴다.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ModelFile {
    Local(String),
    Remote {
        repo: String,
        /// 저장소 안의 위치. 받을 때만 쓴다.
        file: String,
        size: u64,
        /// 모델 폴더에 두는 이름. 없으면 `file`.
        #[serde(default)]
        save: Option<String>,
    },
}

impl std::ops::Deref for ModelFile {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Local(file) => file,
            Self::Remote { file, save, .. } => save.as_deref().unwrap_or(file),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Manual {
    pub model: ModelFile,
    /// 화면에 보이는 이름. 없으면 파일 이름.
    pub title: Option<String>,
    /// 한 줄 설명
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub maker: String,
    #[serde(default)]
    pub licence: String,
    /// 받는 곳의 주소
    #[serde(default)]
    pub page: String,
    /// 이 그래픽카드 메모리(GB)부터 맞는다
    pub card_gb: Option<f64>,
    /// 올렸을 때 카드에서 쓰는 메모리(GB). 적혀 있어야 다른 상자와 함께 올린다.
    pub memory_gb: Option<f64>,
    /// 권하는 것
    #[serde(default)]
    pub recommended: bool,
    /// 동시에 묻는 수
    pub parallel: usize,
    pub context: u32,
    /// 동시에 보낸 물음의 공통 앞부분을 함께 쓴다.
    #[serde(default)]
    pub kv_unified: bool,
    /// 키와 값에 함께 쓸 캐시 형식. 없으면 엔진의 기본값을 쓴다.
    pub kv_type: Option<String>,
    /// 모델 파일에 든 것 대신 쓰는 대화 양식
    pub chat_template: Option<String>,
    pub max_tokens: u32,
    /// ISO 부호에서 모델이 아는 이름으로
    pub languages: BTreeMap<String, String>,
    /// 하는 일에 따라 다른 값
    #[serde(flatten)]
    pub work: Work,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Work {
    Listen(Listen),
    Translate(Translate),
}

#[derive(Debug, Deserialize)]
pub struct Listen {
    /// 소리를 읽는 쪽 파일 이름
    pub sound_model: ModelFile,
    /// 소리 앞에 먼저 하는 말. `{language}` 에 모델이 아는 언어 이름이 들어간다.
    #[serde(default)]
    pub system: Option<String>,
    /// 답의 첫머리. `{language}` 는 위와 같다. 비면 첫머리를 정해 주지 않는다.
    #[serde(default)]
    pub answer_start: String,
    /// 이 표시 뒤가 글. 비면 답 전체가 글이다.
    #[serde(default)]
    pub text_marker: String,
    /// 있으면 이어지는 조각을 붙여 한 번 더 듣는다.
    #[serde(default)]
    pub join: Option<Join>,
}

/// 붙여 듣는 한도. 모두 초.
#[derive(Debug, Deserialize)]
pub struct Join {
    /// 조각 사이가 이만큼까지면 잇는다.
    pub gap: f64,
    /// 붙인 것의 가장 긴 길이
    pub most: f64,
}

#[derive(Debug, Deserialize)]
pub struct Translate {
    /// 번역할 말로 내놓는 ISO 부호
    pub targets: Vec<String>,
    /// 한 번에 보내는 줄 수
    pub batch: usize,
    pub temperature: f64,
    pub seed: i64,
    pub top_k: u32,
    pub top_p: f64,
    /// 이 글이 나오면 답을 끝낸다.
    #[serde(default)]
    pub stop: Vec<String>,
    #[serde(default)]
    pub chat_template_kwargs: BTreeMap<String, serde_json::Value>,
    /// 말투. `prompt` 의 `{style}` 자리에 들어간다. 그 자리가 없는 모델은 번역 지시를 쓰지 않는다.
    #[serde(default)]
    pub style: String,
    /// `{style}`, `{source_language}`, `{target_language}`, `{context_block}`, `{source_text}` 를 채운다.
    pub prompt: String,
    /// 일본어를 한국어로 옮길 때만 쓴다.
    #[serde(default)]
    pub levels: Option<Levels>,
}

/// 원문과 높임이 어긋난 줄을 다시 물을 때의 지시문. `{source_text}` 를 채운다.
#[derive(Debug, Deserialize)]
pub struct Levels {
    pub casual: String,
    pub polite: String,
}

/// 프로그램에 들어 있는 설명서. 같은 이름의 파일이 앱 폴더의 `boxes/` 에 있으면 그것이 대신한다.
const BUILT_IN: [(&str, &str); 6] = [
    (
        "listen-cohere",
        include_str!("../../../boxes/listen-cohere.toml"),
    ),
    (
        "listen-many",
        include_str!("../../../boxes/listen-many.toml"),
    ),
    (
        "translate-9b-q4",
        include_str!("../../../boxes/translate-9b-q4.toml"),
    ),
    (
        "translate-9b-q8",
        include_str!("../../../boxes/translate-9b-q8.toml"),
    ),
    (
        "translate-plamo-2b",
        include_str!("../../../boxes/translate-plamo-2b.toml"),
    ),
    (
        "translate-plamo-8b",
        include_str!("../../../boxes/translate-plamo-8b.toml"),
    ),
];

/// 들어 있는 설명서의 글
pub(crate) fn built_in(name: &str) -> Option<&'static str> {
    let found = BUILT_IN.iter().find(|(built_in, _)| *built_in == name);
    found.map(|(_, text)| *text)
}

impl Manual {
    pub(crate) fn kind(&self) -> Kind {
        match self.work {
            Work::Listen(_) => Kind::Listen,
            Work::Translate(_) => Kind::Translate,
        }
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = &ModelFile> {
        let sound = match &self.work {
            Work::Listen(listen) => Some(&listen.sound_model),
            Work::Translate(_) => None,
        };
        std::iter::once(&self.model).chain(sound)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("설명서를 읽지 못함 ({}): {e}", path.display()))?;
        Self::parse(&text, &path.display().to_string())
    }

    pub(crate) fn own(home: &Path, name: &str) -> PathBuf {
        home.join("boxes").join(format!("{name}.toml"))
    }

    /// 그 이름의 설명서가 있나
    pub(crate) fn exists(home: &Path, name: &str) -> bool {
        Self::own(home, name).is_file() || built_in(name).is_some()
    }

    /// `home` 은 앱 폴더. 이름이 같은 파일이 있으면 그것, 없으면 들어 있는 것.
    pub fn find(home: &Path, name: &str) -> Result<Self, String> {
        let file = Self::own(home, name);
        if file.is_file() {
            return Self::read(&file);
        }
        match built_in(name) {
            Some(text) => Self::parse(text, name),
            None => Err(format!(
                "설명서를 찾지 못함: {name} (찾은 곳: {} 와 들어 있는 목록)",
                file.display()
            )),
        }
    }

    /// 고를 수 있는 것 모두와 그 파일 이름. 못 읽는 것은 뺀다.
    pub(crate) fn all(home: &Path) -> Vec<(String, Self)> {
        let mut names: BTreeSet<String> = BUILT_IN.iter().map(|(name, _)| (*name).into()).collect();
        let files = std::fs::read_dir(home.join("boxes")).into_iter().flatten();
        names.extend(files.flatten().filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            name.strip_suffix(".toml").map(str::to_owned)
        }));
        names
            .into_iter()
            .filter_map(|name| Self::find(home, &name).ok().map(|manual| (name, manual)))
            .collect()
    }

    pub(crate) fn parse(text: &str, origin: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| format!("설명서를 읽지 못함 ({origin}): {}", e.message()))
    }
}
