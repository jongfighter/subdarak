//! 이름이나 주소를 적어 번역 모델을 더하고, 더한 것을 지운다. 더한 것은 앱 폴더의 설명서다.

use std::fs;
use std::time::Duration;

use serde::Deserialize;

use crate::download;
use crate::find::model_file;
use crate::manual::{Manual, ModelFile, Work, built_in};
use crate::pick::{self, NO_MODEL, SHARE, Wanted};
use crate::shelf::Shelf;

/// 더한 설명서의 본
const BASE: &str = "translate-9b-q4";
/// 더한 설명서의 이름은 이것과 번호다. 긴 이름은 Windows 의 경로 길이를 넘긴다.
const OWN: &str = "own-";
/// 카드를 아직 모르면 최저 사양(MiB)으로 고른다.
const LEAST_CARD: u64 = 8 * 1024;
/// 파일 크기에 더해 카드에서 쓰는 메모리 (GiB)
const BESIDE: f64 = 1.5;
/// 본보다 동시에 적게 물어 캐시를 반으로 줄인다. 한 물음의 길이는 같다.
const PARALLEL: i64 = 3;
const CONTEXT: i64 = 12288;
const OFFLINE: &str = "인터넷에 연결하지 못했습니다";

/// 모델 저장소가 알려 주는 것
#[derive(Deserialize)]
struct Listing {
    id: String,
    /// `false` 이거나 허락받는 방식의 이름
    #[serde(default)]
    gated: serde_json::Value,
    #[serde(default)]
    siblings: Vec<Sibling>,
    #[serde(default, rename = "cardData")]
    card: serde_json::Value,
}

#[derive(Deserialize)]
struct Sibling {
    rfilename: String,
    #[serde(default)]
    size: u64,
}

/// 본에서 바꾸는 것
struct New {
    model: toml::Value,
    size: u64,
    title: String,
    about: String,
    maker: String,
    licence: String,
    page: String,
}

pub(crate) fn own(name: &str) -> bool {
    name.strip_prefix(OWN)
        .is_some_and(|number| number.parse::<u32>().is_ok())
}

/// 더한 것의 이름. 같은 모델의 번역 설명서가 있으면 그것.
pub(crate) async fn add(shelf: &Shelf, text: &str) -> Result<String, String> {
    let wanted = pick::read(text)?;
    let card = shelf.gpu().map_or(LEAST_CARD, |gpu| gpu.mib);
    match wanted {
        Wanted::Local(file) => local(shelf, file, card),
        Wanted::Repo { name, quant, file } => {
            let listing = listing(&name).await?;
            remote(shelf, listing, quant.as_deref(), file.as_deref(), card)
        }
    }
}

/// 받아 둔 것을 지운다. 직접 더한 것은 설명서까지.
pub(crate) fn drop_model(shelf: &Shelf, name: &str) -> Result<(), String> {
    download::drop_model(shelf, name)?;
    let manual = Manual::own(&shelf.home, name);
    if own(name) && manual.is_file() {
        fs::remove_file(manual).map_err(|e| format!("모델을 지우지 못했습니다. {e}"))?;
    }
    Ok(())
}

async fn listing(name: &str) -> Result<Listing, String> {
    let offline = |_| OFFLINE.to_owned();
    let reply = reqwest::Client::new()
        .get(format!(
            "https://huggingface.co/api/models/{name}?blobs=true"
        ))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(offline)?;
    let status = reply.status();
    match status.as_u16() {
        // 없는 저장소를 401 로도 답한다.
        401 | 404 => Err(NO_MODEL.to_owned()),
        _ if status.is_success() => reply.json().await.map_err(offline),
        _ => Err(format!(
            "모델 저장소가 답하지 않습니다 ({status}). 잠시 뒤에 다시 하세요"
        )),
    }
}

fn local(shelf: &Shelf, file: String, card: u64) -> Result<String, String> {
    let dir = download::folder(&shelf.home, &shelf.settings());
    let missing = || "모델 폴더에 그 파일이 없습니다".to_owned();
    let found = model_file(&dir, &file).map_err(|_| missing())?;
    let size = fs::metadata(dir.join(found)).map_err(|_| missing())?.len();
    if !pick::fits(size, card) {
        return Err(pick::too_big("그 파일은", size));
    }
    if let Some(name) = existing(shelf, |model| **model == *file) {
        return Ok(name);
    }
    write(
        shelf,
        New {
            title: title(&file),
            model: file.into(),
            size,
            about: "직접 더한 번역 AI: 모델 폴더의 파일".to_owned(),
            maker: String::new(),
            licence: String::new(),
            page: String::new(),
        },
    )
}

fn remote(
    shelf: &Shelf,
    listing: Listing,
    quant: Option<&str>,
    file: Option<&str>,
    card: u64,
) -> Result<String, String> {
    if listing.gated.as_bool() != Some(false) && !listing.gated.is_null() {
        return Err("허락을 받아야 받을 수 있는 모델입니다".to_owned());
    }
    let repo = listing.id;
    let files: Vec<(String, u64)> = listing
        .siblings
        .into_iter()
        .map(|sibling| (sibling.rfilename, sibling.size))
        .collect();
    let (file, size) = pick::choose(&files, quant, file, card)?;
    let same = |model: &ModelFile| {
        matches!(model, ModelFile::Remote { repo: known, file: kept, .. }
            if known.eq_ignore_ascii_case(&repo) && *kept == file)
    };
    if let Some(name) = existing(shelf, same) {
        return Ok(name);
    }
    let (owner, short) = repo.split_once('/').unwrap_or((&repo, &repo));
    let base = pick::base(&file);
    // 모델 폴더에서는 다른 만든이의 같은 이름과 겹치지 않게 둔다.
    // `\` 와 `:` 가 남으면 Windows 에서 모델 폴더 밖을 가리킬 수 있다.
    let mut save = format!("{owner}--{}", base.replace(['\\', ':'], ""));
    if existing(shelf, |model| **model == *save).is_some() {
        let path = file.replace(['/', '\\', ':'], "--");
        save = format!("{owner}--{short}--{path}");
    }
    let mut model = toml::Table::new();
    model.insert("repo".into(), repo.as_str().into());
    model.insert("file".into(), file.as_str().into());
    model.insert("size".into(), (size as i64).into());
    model.insert("save".into(), save.into());
    let licence = ["license_name", "license"]
        .iter()
        .find_map(|key| listing.card[key].as_str());
    write(
        shelf,
        New {
            model: model.into(),
            size,
            title: title(base),
            about: format!("직접 더한 번역 AI: {repo}"),
            maker: owner.to_owned(),
            licence: licence.unwrap_or_default().to_owned(),
            page: format!("https://huggingface.co/{repo}"),
        },
    )
}

fn title(file: &str) -> String {
    let end = file.len() - ".gguf".len();
    file.get(..end).unwrap_or(file).to_owned()
}

/// 이 모델 파일을 쓰는 번역 설명서
fn existing(shelf: &Shelf, same: impl Fn(&ModelFile) -> bool) -> Option<String> {
    Manual::all(&shelf.home)
        .into_iter()
        .find(|(_, manual)| matches!(manual.work, Work::Translate(_)) && same(&manual.model))
        .map(|(name, _)| name)
}

fn write(shelf: &Shelf, new: New) -> Result<String, String> {
    let failed = |e: String| format!("설명서를 쓰지 못했습니다. {e}");
    let mut manual: toml::Table = toml::from_str(built_in(BASE).unwrap_or_default())
        .map_err(|e: toml::de::Error| failed(e.to_string()))?;
    let gib = new.size as f64 / f64::from(1 << 30);
    let round = |gb: f64| (gb * 100.0).round() / 100.0;
    for (key, value) in [
        ("model", new.model),
        ("title", new.title.into()),
        ("about", new.about.into()),
        ("maker", new.maker.into()),
        ("licence", new.licence.into()),
        ("page", new.page.into()),
        ("parallel", PARALLEL.into()),
        ("context", CONTEXT.into()),
        ("card_gb", round(gib / SHARE).into()),
        ("memory_gb", round(gib + BESIDE).into()),
    ] {
        manual.insert(key.into(), value);
    }
    let text = toml::to_string(&manual).map_err(|e| failed(e.to_string()))?;
    let name = (1..)
        .map(|number| format!("{OWN}{number}"))
        .find(|name| !Manual::exists(&shelf.home, name))
        .unwrap_or_default();
    let file = Manual::own(&shelf.home, &name);
    fs::create_dir_all(shelf.home.join("boxes")).map_err(|e| failed(e.to_string()))?;
    fs::write(file, text).map_err(|e| failed(e.to_string()))?;
    Ok(name)
}
