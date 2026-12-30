//! 디스크, 폴더 둘러보기, 영상 목록, ffmpeg 자리 찾기.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use contract::{Disk, Place, Row, Settings, Video};
use ports::Fail;
use unicode_normalization::UnicodeNormalization;

use crate::{lang, subtitles};

const PAGE_SIZE: usize = 200;
const VIDEO_EXTS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "wmv", "ts", "m2ts", "webm", "flv", "mpg", "mpeg", "rmvb",
    "rm", "asf", "vob", "mts", "tp", "3gp", "ogm", "divx",
];

pub(crate) fn nfc(s: &str) -> String {
    s.nfc().collect()
}

/// 숫자는 값으로(2 < 10), 글자는 소문자로, 비교는 NFC 한 모양으로 한다.
pub(crate) fn nat_cmp(a: &str, b: &str) -> Ordering {
    let na = nfc(a);
    let nb = nfc(b);
    let mut ia = na.as_str();
    let mut ib = nb.as_str();

    while !ia.is_empty() && !ib.is_empty() {
        let a_digit = ia.as_bytes()[0].is_ascii_digit();
        let b_digit = ib.as_bytes()[0].is_ascii_digit();
        if a_digit && b_digit {
            let (da, ra) = take_digits(ia);
            let (db, rb) = take_digits(ib);
            let sa = da.trim_start_matches('0');
            let sb = db.trim_start_matches('0');
            let ord = sa.len().cmp(&sb.len()).then_with(|| sa.cmp(sb));
            if ord != Ordering::Equal {
                return ord;
            }
            ia = ra;
            ib = rb;
        } else {
            let ca = ia.chars().next().expect("비어 있지 않음");
            let cb = ib.chars().next().expect("비어 있지 않음");
            let ord = ca.to_lowercase().cmp(cb.to_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
            ia = &ia[ca.len_utf8()..];
            ib = &ib[cb.len_utf8()..];
        }
    }

    ia.is_empty()
        .cmp(&ib.is_empty())
        .reverse()
        .then_with(|| na.cmp(&nb))
        .then_with(|| a.cmp(b))
}

fn take_digits(s: &str) -> (&str, &str) {
    let n = s
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(s.len());
    s.split_at(n)
}

pub(crate) fn video_stem(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    VIDEO_EXTS
        .iter()
        .any(|e| e.eq_ignore_ascii_case(ext))
        .then_some(stem)
}

pub(crate) fn strip_srt(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    ext.eq_ignore_ascii_case("srt").then_some(stem)
}

/// 원어로는 읽지 않는 자막. "자막 있음"으로 치고, 한국어 자막인지만 본다.
pub(crate) fn other_subtitle(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    ["smi", "ass", "ssa"]
        .iter()
        .any(|e| e.eq_ignore_ascii_case(ext))
        .then_some(stem)
}

fn is_lang_tag(tag: &str) -> bool {
    let (primary, sub) = match tag.split_once(['-', '_']) {
        Some((p, s)) => (p, Some(s)),
        None => (tag, None),
    };
    let ok_primary =
        (2..=3).contains(&primary.len()) && primary.bytes().all(|b| b.is_ascii_alphabetic());
    let ok_sub = match sub {
        None => true,
        Some(s) => (2..=4).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()),
    };
    (ok_primary && ok_sub) || lang::known(tag)
}

pub(crate) fn is_hidden(name: &str, path: &Path) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(meta) = fs::symlink_metadata(path) {
            return meta.file_attributes() & 0x6 != 0; // HIDDEN | SYSTEM
        }
    }
    let _ = path;
    false
}

/// 설정 -> 실행 파일 옆 -> PATH.
pub(crate) fn resolve_ffmpeg(configured: Option<&str>) -> OsString {
    const BIN: &str = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Some(s) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        return OsString::from(s);
    }
    if let Some(beside) = std::env::current_exe().ok().and_then(|p| {
        let dir = p.parent()?;
        [
            dir.join("engine").join(BIN),
            dir.join("../Resources/engine").join(BIN),
            dir.join(format!("../lib/{}/engine", contract::PRODUCT_NAME))
                .join(BIN),
            dir.join(BIN),
        ]
        .into_iter()
        .find(|path| path.is_file())
    }) {
        return beside.into_os_string();
    }
    OsString::from(BIN)
}

pub(crate) fn folder_root(settings: &Settings, id: u32) -> Result<PathBuf, Fail> {
    settings
        .folders
        .iter()
        .find(|f| f.id == id)
        .map(|f| PathBuf::from(&f.path))
        .ok_or_else(|| Fail::ThisPc(format!("등록되지 않은 폴더입니다: {id}")))
}

/// 등록한 폴더가 없거나 비어 있으면 디스크가 빠진 것으로 본다.
pub(crate) fn check_mounted(root: &Path) -> Result<(), Fail> {
    if let Ok(mut rd) = fs::read_dir(root)
        && rd.next().is_some()
    {
        return Ok(());
    }
    Err(Fail::ThisPc(format!(
        "디스크가 연결되지 않았습니다: {}",
        root.display()
    )))
}

pub(crate) fn join_inside(root: &Path, inside: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for seg in inside.split('/').filter(|s| !s.is_empty()) {
        path.push(seg);
    }
    path
}

pub(crate) fn video_path(settings: &Settings, video: &Video) -> Result<(PathBuf, PathBuf), Fail> {
    let root = folder_root(settings, video.0)?;
    check_mounted(&root)?;
    let full = join_inside(&root, &video.1);
    Ok((root, full))
}

pub(crate) fn disks() -> Vec<Disk> {
    // 처음 쓰는 사람의 영상은 대개 여기 있다. 탐색기가 보이는 이름으로 맨 앞에 둔다.
    let mut out: Vec<Disk> = [
        ("다운로드", dirs::download_dir()),
        ("동영상", dirs::video_dir()),
        ("바탕 화면", dirs::desktop_dir()),
        ("홈", dirs::home_dir()),
    ]
    .into_iter()
    .filter_map(|(name, path)| {
        let path = path.filter(|path| path.is_dir())?;
        Some(Disk {
            name: name.into(),
            path: path.to_string_lossy().into_owned(),
        })
    })
    .collect();
    out.extend(drives());
    out
}

#[cfg(target_os = "macos")]
fn drives() -> Vec<Disk> {
    let mut vols = Vec::new();
    if let Ok(rd) = fs::read_dir("/Volumes") {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if name.starts_with('.') || !path.is_dir() {
                continue;
            }
            if fs::read_link(&path).is_ok_and(|t| t == Path::new("/")) {
                continue;
            }
            vols.push(Disk {
                name,
                path: path.to_string_lossy().into_owned(),
            });
        }
    }
    vols.sort_by(|a, b| nat_cmp(&a.name, &b.name));
    vols
}

#[cfg(target_os = "linux")]
fn drives() -> Vec<Disk> {
    let mut mounts = linux_mounts();
    mounts.sort_by(|a, b| nat_cmp(&a.path, &b.path));
    mounts.dedup_by(|a, b| a.path == b.path);
    let mut out = vec![Disk {
        name: "/".into(),
        path: "/".into(),
    }];
    out.extend(mounts);
    out
}

#[cfg(windows)]
fn drives() -> Vec<Disk> {
    let mut out = Vec::new();
    for c in b'A'..=b'Z' {
        let letter = c as char;
        let path = format!("{letter}:\\");
        if Path::new(&path).exists() {
            out.push(Disk {
                name: format!("{letter}:"),
                path,
            });
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn linux_mounts() -> Vec<Disk> {
    let Ok(text) = fs::read_to_string("/proc/mounts") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(raw) = line.split_whitespace().nth(1) else {
            continue;
        };
        let path = unescape_mount(raw);
        if path.starts_with("/media/")
            || path.starts_with("/run/media/")
            || path.starts_with("/mnt/")
        {
            let name = Path::new(&path)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone());
            out.push(Disk { name, path });
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn unescape_mount(s: &str) -> String {
    s.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

pub(crate) fn browse(
    settings: &Settings,
    place: &Place,
    skip: usize,
    to: &str,
) -> Result<(Vec<Row>, bool), String> {
    let dir = match place {
        Place::Path(p) => PathBuf::from(p),
        Place::Folder(id, inside) => {
            let root = settings
                .folders
                .iter()
                .find(|f| f.id == *id)
                .map(|f| PathBuf::from(&f.path))
                .ok_or_else(|| format!("등록되지 않은 폴더입니다: {id}"))?;
            if !root.exists() {
                return Err(format!("디스크가 연결되지 않았습니다: {}", root.display()));
            }
            join_inside(&root, inside)
        }
    };

    let rd = fs::read_dir(&dir).map_err(|e| format!("폴더를 열 수 없습니다: {e}"))?;
    let mut folders = Vec::new();
    let mut videos = Vec::new();
    // NFC 줄기 이름 -> (source, translated, subtitle)
    let mut subs: HashMap<String, (bool, bool, bool)> = HashMap::new();
    // srt 의 줄기 이름 -> 파일. 말 표시 없는 번역은 글을 읽어 가린다.
    let mut plain: HashMap<String, PathBuf> = HashMap::new();
    // smi, ass, ssa 의 줄기 이름 -> 파일들
    let mut others: HashMap<String, Vec<PathBuf>> = HashMap::new();

    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if is_hidden(&name, &path) {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            // 깨진 링크나 권한 없는 폴더도 이름으로만 판단해 보인다.
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                folders.push(Row {
                    name,
                    dir: true,
                    size: 0,
                    source: false,
                    translated: false,
                    subtitle: false,
                    can_open: false,
                });
            }
            continue;
        };
        if meta.is_dir() {
            folders.push(Row {
                name,
                dir: true,
                size: 0,
                source: false,
                translated: false,
                subtitle: false,
                can_open: fs::read_dir(&path).is_ok(),
            });
        } else if meta.is_file() {
            if let Some(base) = strip_srt(&name) {
                let base_nfc = nfc(base);
                subs.entry(base_nfc.clone()).or_default().2 = true;
                plain.insert(base_nfc.clone(), path.clone());
                if let Some((stem, tag)) = base_nfc.rsplit_once('.')
                    && is_lang_tag(tag)
                {
                    let flags = subs.entry(stem.to_owned()).or_default();
                    if lang::same(tag, to) {
                        flags.1 = true;
                    } else {
                        flags.0 = true;
                    }
                }
            } else if video_stem(&name).is_some() {
                videos.push((name, meta.len()));
            } else if let Some(stem) = other_subtitle(&name) {
                let stem = nfc(stem);
                subs.entry(stem.clone()).or_default().2 = true;
                others.entry(stem).or_default().push(path);
            }
        }
    }

    folders.sort_by(|a, b| nat_cmp(&a.name, &b.name));
    videos.sort_by(|a, b| nat_cmp(&a.0, &b.0));

    let mut rows = folders;
    for (name, size) in videos {
        let (source, translated, subtitle) = video_stem(&name)
            .and_then(|s| subs.get(&nfc(s)))
            .copied()
            .unwrap_or((false, false, false));
        rows.push(Row {
            name,
            dir: false,
            size,
            source,
            translated,
            subtitle,
            can_open: true,
        });
    }

    let total = rows.len();
    if skip >= total {
        return Ok((Vec::new(), false));
    }
    let end = skip.saturating_add(PAGE_SIZE).min(total);
    let more = end < total;
    let mut page: Vec<Row> = rows.drain(skip..end).collect();
    // 보이는 쪽의 것만 읽는다.
    for row in page.iter_mut().filter(|row| !row.dir && !row.translated) {
        let Some(stem) = video_stem(&row.name).map(nfc) else {
            continue;
        };
        row.translated = plain
            .get(&stem)
            .is_some_and(|path| subtitles::is_in(path, to))
            || subtitles::korean_among(others.get(&stem), to);
    }
    Ok((page, more))
}

pub(crate) fn size(settings: &Settings, video: &Video) -> Result<u64, Fail> {
    let (_, path) = video_path(settings, video)?;
    fs::metadata(&path)
        .map(|m| m.len())
        .map_err(|e| Fail::ThisVideo(format!("영상을 읽을 수 없습니다: {e}")))
}
