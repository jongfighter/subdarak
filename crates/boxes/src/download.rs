//! 설명서 순서대로 하나씩 받는다. 이어받기는 엔진이 맡는다.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use contract::{Detail, Kind, Model, ModelState, Models, Settings};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::add;
use crate::card;
use crate::find::{model_file, program};
use crate::leftover;
use crate::manual::{Manual, ModelFile, Work};
use crate::shelf::Shelf;

const CACHE: &str = ".subdarak-download";
const KINDS: [Kind; 2] = [Kind::Listen, Kind::Translate];
const FULL: &str = "디스크에 자리가 없습니다";

/// 받다가 걸려 다시 해 보는 까닭과, 그때까지 받은 크기
pub(crate) struct Trouble {
    reason: String,
    kept: PathBuf,
    repo: String,
    received: u64,
}

impl Trouble {
    pub(crate) fn still(&self) -> Option<String> {
        (partial(&self.kept, &self.repo) <= self.received)
            .then(|| format!("{}. 다시 해 보는 중입니다", self.reason))
    }
}

pub(crate) fn folder(home: &Path, settings: &Settings) -> PathBuf {
    settings
        .models
        .as_ref()
        .map_or_else(|| home.join("models"), PathBuf::from)
}

pub fn models(shelf: &Shelf) -> Models {
    let settings = shelf.settings();
    let dir = folder(&shelf.home, &settings);
    shelf.look_at_card(&settings);
    let gpu = shelf.gpu();
    let manuals = Manual::all(&shelf.home);
    let unfit = gpu.as_ref().and_then(|gpu| card::unfit(gpu, &manuals));
    let using = KINDS.map(|kind| shelf.chosen(kind, &settings));
    let recommended = KINDS.map(|kind| shelf.recommended(kind));
    let mut all: Vec<Model> = manuals
        .into_iter()
        .map(|(name, manual)| {
            let mut model = row(&dir, &name, &manual);
            let gb = manual.card_gb.unwrap_or(0.0);
            model.fits = gpu.as_ref().is_none_or(|gpu| card::enough(gpu, gb));
            let mut chosen = KINDS.into_iter().zip(&using);
            model.using = chosen.any(|(kind, used)| kind == model.kind && *used == name);
            model.recommended = recommended.contains(&name);
            model
        })
        .collect();
    let mut style = None;
    for (kind, name) in KINDS.into_iter().zip(&using) {
        match shelf.manual(kind, &settings) {
            Ok(Manual {
                work: Work::Translate(translate),
                ..
            }) => {
                let follows = translate.prompt.contains("{style}");
                style = follows.then_some(translate.style);
            }
            Ok(_) => {}
            // 쓰는 설명서를 못 읽으면 까닭을 보인다.
            Err(reason) => all.push(Model {
                using: true,
                state: ModelState::Failed(reason),
                ..blank(name, kind)
            }),
        }
    }
    Models {
        folder: dir.display().to_string(),
        free: free(&dir),
        left_seconds: None,
        trouble: shelf.trouble(),
        unfit,
        style,
        all,
    }
}

fn free(dir: &Path) -> Option<u64> {
    let there = dir.ancestors().find(|p| p.is_dir())?;
    fs2::available_space(there).ok()
}

/// 받을 것이 남은 자리보다 크면 시작하지 않는다.
fn room(shelf: &Shelf, dir: &Path, names: &[String]) -> Result<(), (String, String)> {
    let left: Vec<(&String, u64)> = names
        .iter()
        .filter_map(|name| {
            let row = row(dir, name, &Manual::find(&shelf.home, name).ok()?);
            Some((name, row.size.saturating_sub(row.received)))
        })
        .filter(|(_, left)| *left > 0)
        .collect();
    let need: u64 = left.iter().map(|(_, left)| left).sum();
    let gb = |bytes: u64| format!("{:.1}GB", bytes as f64 / 1e9);
    match (free(dir), left.first()) {
        (Some(free), Some((name, _))) if free < need => Err((
            (*name).clone(),
            format!(
                "자리가 모자랍니다. {}가 필요한데 {} 남았습니다",
                gb(need),
                gb(free)
            ),
        )),
        _ => Ok(()),
    }
}

fn blank(name: &str, kind: Kind) -> Model {
    Model {
        name: name.to_owned(),
        kind,
        title: name.to_owned(),
        about: String::new(),
        detail: Detail::default(),
        languages: Vec::new(),
        size: 0,
        received: 0,
        state: ModelState::Ready,
        using: false,
        recommended: false,
        fits: true,
        own: add::own(name),
    }
}

fn row(dir: &Path, name: &str, manual: &Manual) -> Model {
    let mut row = Model {
        title: manual.title.clone().unwrap_or_else(|| name.to_owned()),
        about: manual.about.clone(),
        detail: Detail {
            maker: manual.maker.clone(),
            licence: manual.licence.clone(),
            page: manual.page.clone(),
            files: manual.files().map(|file| file.to_string()).collect(),
        },
        languages: manual.languages.keys().cloned().collect(),
        ..blank(name, manual.kind())
    };
    for file in manual.files() {
        let size = size_of(dir, file);
        row.size += size;
        if whole(dir, file) {
            row.received += size;
        } else if row.state == ModelState::Ready {
            row.state = ModelState::Missing;
            if let ModelFile::Remote { repo, .. } = file {
                row.received += partial(&dir.join(cache(name)), repo).min(size);
            }
        }
    }
    row
}

/// 설명서에 크기가 없으면 놓인 파일의 크기
fn size_of(dir: &Path, file: &ModelFile) -> u64 {
    match file {
        ModelFile::Remote { size, .. } => *size,
        ModelFile::Local(_) => on_disk(dir, file).unwrap_or(0),
    }
}

fn on_disk(dir: &Path, file: &ModelFile) -> Option<u64> {
    let found = model_file(dir, file).ok()?;
    fs::metadata(dir.join(found)).ok().map(|m| m.len())
}

/// 적힌 크기보다 작은 파일은 누가 아직 복사하는 중이다.
fn whole(dir: &Path, file: &ModelFile) -> bool {
    on_disk(dir, file)
        .is_some_and(|length| !matches!(file, ModelFile::Remote { size, .. } if length < *size))
}

/// 설명서의 파일이 모두 온전히 있다
pub(crate) fn has(dir: &Path, manual: &Manual) -> bool {
    manual.files().all(|file| whole(dir, file))
}

/// 모델 하나를 받는 곳 (모델 폴더 안의 위치)
fn cache(name: &str) -> String {
    format!("{CACHE}/{name}")
}

/// `cache` 에 받다 만 크기
fn partial(cache: &Path, repo: &str) -> u64 {
    let blobs = cache
        .join(format!("models--{}", repo.replace('/', "--")))
        .join("blobs");
    fs::read_dir(blobs)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "downloadInProgress"))
        .filter_map(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .sum()
}

fn clean(dir: &Path) -> Result<(), String> {
    let cache = dir.join(CACHE);
    if cache.exists() {
        fs::remove_dir_all(cache).map_err(|e| format!("받던 파일을 지우지 못했습니다. {e}"))?;
    }
    Ok(())
}

/// 받지 않는 모델의 받다 만 것이 디스크를 채우면 받을 것을 못 받는다.
fn drop_unwanted(dir: &Path, names: &[String]) {
    let kept = fs::read_dir(dir.join(CACHE)).into_iter().flatten();
    for entry in kept.flatten() {
        if !names.iter().any(|name| entry.file_name() == name.as_str()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// 받아 둔 모델의 파일을 지운다. 쓰는 모델의 파일은 남긴다.
pub fn drop_model(shelf: &Shelf, name: &str) -> Result<(), String> {
    let settings = shelf.settings();
    let dir = folder(&shelf.home, &settings);
    if KINDS
        .map(|kind| shelf.chosen(kind, &settings))
        .iter()
        .any(|n| n == name)
    {
        return Err("쓰는 모델은 지울 수 없습니다".into());
    }
    let manual = Manual::find(&shelf.home, name)?;
    let used: Vec<String> = KINDS
        .into_iter()
        .filter_map(|kind| shelf.manual(kind, &settings).ok())
        .flat_map(|manual| manual.files().map(|f| f.to_string()).collect::<Vec<_>>())
        .collect();
    let failed = |e: std::io::Error| format!("모델을 지우지 못했습니다. {e}");
    for file in manual.files() {
        if matches!(file, ModelFile::Remote { .. })
            && !used.iter().any(|used| used.as_str() == &**file)
            && let Ok(found) = model_file(&dir, file)
        {
            fs::remove_file(dir.join(found)).map_err(failed)?;
        }
    }
    let partly = dir.join(cache(name));
    if partly.exists() {
        fs::remove_dir_all(partly).map_err(failed)?;
    }
    Ok(())
}

/// 모델 폴더를 바꾼 뒤에 옛 폴더의 받다 만 것을 지우고, 설명서에 적힌 파일을 새 폴더로 옮긴다.
pub fn move_models(shelf: &Shelf, old: &Settings) -> Result<(), (String, String)> {
    let old = folder(&shelf.home, old);
    let new = folder(&shelf.home, &shelf.settings());
    if old.canonicalize().ok() == new.canonicalize().ok() {
        return Ok(());
    }
    let _ = clean(&old);
    for (name, manual) in Manual::all(&shelf.home) {
        for file in manual.files() {
            if model_file(&new, file).is_ok() {
                continue;
            }
            let Ok(found) = model_file(&old, file) else {
                continue;
            };
            move_file(&old.join(found), &new, file).map_err(|e| {
                let reason = format!("모델 파일을 옮기지 못했습니다. {e}");
                (name.clone(), reason)
            })?;
        }
    }
    Ok(())
}

/// 다른 디스크면 베낀 뒤에 지운다. 다 베끼기 전에는 모델의 이름을 붙이지 않는다.
fn move_file(from: &Path, dir: &Path, name: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let to = dir.join(name);
    if fs::rename(from, &to).is_ok() {
        return Ok(());
    }
    let cache = dir.join(CACHE);
    fs::create_dir_all(&cache)?;
    let part = cache.join("moving");
    let copied = fs::copy(from, &part).and_then(|_| fs::rename(&part, &to));
    let _ = fs::remove_dir_all(cache);
    copied?;
    fs::remove_file(from)
}

/// 그물이 끊기는 것처럼 나을 수 있는 까닭이면 그만두라고 할 때까지 다시 받는다.
pub async fn download(
    shelf: &Shelf,
    names: &[String],
    stop: impl Future<Output = bool>,
) -> Result<(), (String, String)> {
    let result = fetch(shelf, names, stop).await;
    shelf.set_trouble(None);
    result
}

async fn fetch(
    shelf: &Shelf,
    names: &[String],
    stop: impl Future<Output = bool>,
) -> Result<(), (String, String)> {
    let settings = shelf.settings();
    let dir = folder(&shelf.home, &settings);
    let pid = shelf.home.join("download.pid");
    drop_unwanted(&dir, names);
    room(shelf, &dir, names)?;
    tokio::pin!(stop);
    // 받을 곳이 없는 파일은 다른 것을 다 받은 뒤에 알린다.
    let mut nowhere = None;
    for name in names {
        let failed = |reason: String| (name.clone(), reason);
        let manual = Manual::find(&shelf.home, name).map_err(failed)?;
        let into = cache(name);
        for file in manual.files() {
            if whole(&dir, file) {
                continue;
            }
            let save: &str = file;
            let ModelFile::Remote {
                repo, file, size, ..
            } = file
            else {
                nowhere.get_or_insert(failed(format!("설명서에 {save}을 받을 곳이 없습니다")));
                continue;
            };
            let llama = program(&settings)
                .map_err(failed)?
                .with_file_name(format!("llama{}", std::env::consts::EXE_SUFFIX));
            fs::create_dir_all(&dir)
                .map_err(|e| failed(format!("모델 폴더를 만들지 못했습니다. {e}")))?;
            let kept = dir.join(&into);
            loop {
                let before = partial(&kept, repo);
                let names = (file.as_str(), save);
                let result = receive(&llama, &pid, &dir, &into, repo, names, stop.as_mut()).await;
                match result {
                    Ok(End::Done) => {
                        shelf.set_trouble(None);
                        break;
                    }
                    Ok(End::Stop(false)) => return Ok(()),
                    Ok(End::Stop(true)) => return clean(&dir).map_err(failed),
                    Ok(End::Failed(log)) => {
                        let now = partial(&kept, repo);
                        if now > before {
                            continue;
                        }
                        let (reason, lasting) = explain(&log, &dir, size.saturating_sub(now));
                        if lasting {
                            return Err(failed(reason));
                        }
                        shelf.set_trouble(Some(Trouble {
                            reason,
                            kept: kept.clone(),
                            repo: repo.clone(),
                            received: now,
                        }));
                        tokio::select! {
                            discard = stop.as_mut() => return if discard {
                                clean(&dir).map_err(failed)
                            } else {
                                Ok(())
                            },
                            () = tokio::time::sleep(shelf.retry) => {}
                        }
                    }
                    Err(reason) => return Err(failed(reason)),
                }
            }
        }
    }
    clean(&dir).map_err(|e| (names.last().cloned().unwrap_or_default(), e))?;
    nowhere.map_or(Ok(()), Err)
}

enum End {
    Done,
    Stop(bool),
    Failed(String),
}

async fn receive(
    llama: &Path,
    pid: &Path,
    dir: &Path,
    cache: &str,
    repo: &str,
    // 저장소 안의 이름과 모델 폴더에 둘 이름
    (file, save): (&str, &str),
    stop: impl Future<Output = bool>,
) -> Result<End, String> {
    let mut command = Command::new(llama);
    command
        .current_dir(dir)
        .env("LLAMA_CACHE", cache)
        .args(["download", "-hf", repo, "-hff", file, "--no-mmproj"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let fail = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::StorageFull => FULL.to_owned(),
        _ => format!("모델을 받지 못했습니다. {e}"),
    };
    let mut child = command
        .spawn()
        .map_err(|e| format!("{}을 실행하지 못했습니다. {e}", llama.display()))?;
    if let Some(id) = child.id() {
        leftover::write(
            pid,
            id,
            &llama.canonicalize().unwrap_or_else(|_| llama.to_owned()),
        )
        .map_err(fail)?;
    }
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let (mut path, mut log) = (Vec::new(), Vec::new());
    let result = tokio::select! {
        discard = stop => child.kill().await.map(|_| End::Stop(discard)),
        output = async {
            tokio::try_join!(child.wait(), out.read_to_end(&mut path), err.read_to_end(&mut log))
        } => output.map(|(status, _, _)| {
            if status.success() {
                End::Done
            } else {
                End::Failed(String::from_utf8_lossy(&log).into_owned())
            }
        }),
    };
    let _ = fs::remove_file(pid);
    let end = result.map_err(fail)?;
    if matches!(end, End::Done) {
        let path = String::from_utf8_lossy(&path);
        let source = dir.join(path.trim()).canonicalize().map_err(fail)?;
        fs::rename(source, dir.join(save)).map_err(fail)?;
    }
    Ok(end)
}

/// 엔진의 말에서 까닭 한 줄과, 기다려도 낫지 않는지를 고른다. `left` 는 더 받을 크기.
fn explain(log: &str, dir: &Path, left: u64) -> (String, bool) {
    let says = |words: &[&str]| words.iter().any(|word| log.contains(word));
    let line = log
        .lines()
        .find_map(|line| line.split_once(" E "))
        .map(|(_, text)| text.split_once(": ").map_or(text, |(_, message)| message))
        .or_else(|| log.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or("모델을 받지 못했습니다")
        .trim();
    let line = line.strip_prefix("error: ").unwrap_or(line);
    if says(&["writing to file", "failed to write", "failed to create"]) {
        let full = fs2::available_space(dir).is_ok_and(|free| free < left);
        (if full { FULL } else { line }.into(), true)
    } else if says(&["HTTPLIB failed", "(status: -1)", "status code: -1"]) {
        // 그물이 없으면 받아 둔 목록으로 해 보다가 파일이 없다고도 한다. 이것을 먼저 본다.
        ("인터넷에 연결하지 못했습니다".into(), false)
    } else if says(&["GET failed (401)"]) {
        // 엔진의 말은 암호가 틀렸다고 한다.
        ("모델 저장소를 열 수 없습니다".into(), true)
    } else if says(&[
        "GET failed (403)",
        "GET failed (404)",
        "not found in repository",
    ]) {
        (line.into(), true)
    } else {
        (line.into(), false)
    }
}
