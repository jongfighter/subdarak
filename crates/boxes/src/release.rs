//! 새 판이 나왔는지 GitHub 에 묻고, 이 시스템의 설치 파일을 받는다.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs, io};

use contract::{PRODUCT_NAME, VERSION};
use serde::Deserialize;

/// `APP_RELEASES` 로 바꾼다(갈라 나온 저장소와 시험).
const LATEST: &str = "https://api.github.com/repos/jongfighter/subdarak/releases/latest";
/// 이 시스템의 설치 파일 이름의 끝
#[cfg(windows)]
const ENDING: &str = "_x64-setup.exe";
#[cfg(target_os = "linux")]
const ENDING: &str = "_amd64.deb";
#[cfg(target_os = "macos")]
const ENDING: &str = "_aarch64.dmg";
const OFFLINE: &str = "인터넷에 연결하지 못했습니다";

/// 더 새 판과 이 시스템의 설치 파일
pub struct Release {
    pub version: String,
    name: String,
    url: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// 더 새 판이 있으면 그것
pub async fn newer() -> Result<Option<Release>, String> {
    let url = env::var("APP_RELEASES").unwrap_or_else(|_| LATEST.to_owned());
    let latest = get(&url).await?.json().await;
    let latest = latest.map_err(|_| "새 판을 알아보지 못했습니다")?;
    Ok(pick(latest, VERSION))
}

/// `folder` 를 비우고 설치 파일을 받는다.
pub async fn fetch(release: &Release, folder: &Path) -> Result<PathBuf, String> {
    let failed = |e: io::Error| format!("새 판을 저장하지 못했습니다. {e}");
    if folder.exists() {
        fs::remove_dir_all(folder).map_err(failed)?;
    }
    fs::create_dir_all(folder).map_err(failed)?;
    let path = folder.join(&release.name);
    let mut reply = get(&release.url).await?;
    let mut file = fs::File::create(&path).map_err(failed)?;
    let cut = |_| "새 판을 받다가 끊겼습니다";
    while let Some(part) = reply.chunk().await.map_err(cut)? {
        file.write_all(&part).map_err(failed)?;
    }
    Ok(path)
}

/// 다 받는 데에는 시간을 정하지 않는다. 오던 것이 멈추면 그만둔다.
async fn get(url: &str) -> Result<reqwest::Response, String> {
    let offline = |_| OFFLINE.to_owned();
    let client = reqwest::Client::builder()
        .user_agent(PRODUCT_NAME)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(offline)?;
    let reply = client.get(url).send().await.map_err(offline)?;
    let status = reply.status();
    if status.is_success() {
        Ok(reply)
    } else {
        Err(format!(
            "새 판이 올라오는 곳에서 받지 못했습니다 ({status})"
        ))
    }
}

/// 점으로 나눈 수 셋
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.');
    let mut next = || parts.next()?.parse().ok();
    let numbers = [next()?, next()?, next()?];
    parts.next().is_none().then_some(numbers)
}

/// 번호를 읽을 수 없거나 이 시스템의 파일이 없으면 새 판이 없는 것으로 친다.
fn pick(latest: Latest, current: &str) -> Option<Release> {
    let tag = latest.tag_name;
    let version = tag.strip_prefix('v').unwrap_or(&tag);
    if numbers(version)? <= numbers(current)? {
        return None;
    }
    let mut assets = latest.assets.into_iter();
    let asset = assets.find(|asset| asset.name.ends_with(ENDING))?;
    Some(Release {
        version: version.to_owned(),
        name: asset.name,
        url: asset.browser_download_url,
    })
}

#[cfg(test)]
#[test]
fn only_a_newer_release_with_this_systems_file_is_taken() {
    let taken = |tag: &str, endings: &[&str]| {
        let assets: Vec<_> = endings
            .iter()
            .map(|end| serde_json::json!({"name": format!("a{end}"), "browser_download_url": "u"}))
            .collect();
        let latest = serde_json::json!({"tag_name": tag, "assets": assets});
        pick(serde_json::from_value(latest).unwrap(), "0.9.1").map(|r| (r.version, r.name))
    };
    let all = ["_x64-setup.exe", "_amd64.deb", "_aarch64.dmg"];
    // 글자가 아니라 수로 견준다.
    let ours = ("0.10.0".to_owned(), format!("a{ENDING}"));
    assert_eq!(taken("v0.10.0", &all), Some(ours));
    for tag in ["v0.9.1", "v0.9.0", "nightly", "v1.0"] {
        assert_eq!(taken(tag, &all), None, "{tag}");
    }
    assert_eq!(taken("v1.0.0", &["_src.tar.gz"]), None);
}
