//! 자막 찾기, 읽음 여부, 원어 자막 읽기, 임시 파일 거쳐 쓰기.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use contract::{AUTO, Kind, Settings, Video};
use ports::{Fail, Line};

use crate::files::{check_mounted, nfc, other_subtitle, strip_srt, video_path};
use crate::{lang, srt};

/// 폴더 하나의 자막. 한 번 훑어 두면 그 안의 영상을 모두 볼 수 있다.
/// 이름은 NFC 로 맞추고, 경로는 디스크가 준 그대로 돌려준다.
#[derive(Default)]
pub(crate) struct Subs {
    /// 영상 이름 -> 언어 표시 없는 srt
    plain: HashMap<String, PathBuf>,
    /// 영상 이름 -> (언어 표시, srt)
    marked: HashMap<String, Vec<(String, PathBuf)>>,
    /// smi, ass, ssa 가 있는 영상 이름
    other: HashSet<String>,
}

/// 파이프 같은 것은 읽다가 멈추므로 보통 파일만 본다. 링크만 따라가 확인한다.
pub(crate) fn plain(entry: &fs::DirEntry) -> bool {
    entry.file_type().is_ok_and(|t| {
        t.is_file() || t.is_symlink() && fs::metadata(entry.path()).is_ok_and(|m| m.is_file())
    })
}

impl Subs {
    pub(crate) fn read(dir: &Path) -> Subs {
        let mut subs = Subs::default();
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if plain(&entry) {
                subs.add(&entry.file_name().to_string_lossy(), entry.path());
            }
        }
        subs
    }

    /// 자막이 아닌 이름은 지나친다.
    pub(crate) fn add(&mut self, name: &str, path: PathBuf) {
        if let Some(base) = strip_srt(name) {
            let base = nfc(base);
            if let Some((stem, tag)) = base.rsplit_once('.') {
                let tags = self.marked.entry(stem.to_owned()).or_default();
                tags.push((tag.to_owned(), path.clone()));
            }
            self.plain.insert(base, path);
        } else if let Some(stem) = other_subtitle(name) {
            self.other.insert(nfc(stem));
        }
    }

    /// `language` 표시가 있는 srt. 적은 것이 똑같은 것을 먼저 고른다.
    fn marked(&self, stem: &str, language: &str) -> Option<&PathBuf> {
        let tags = self.marked.get(stem)?;
        tags.iter()
            .find(|(tag, _)| tag.eq_ignore_ascii_case(language))
            .or_else(|| tags.iter().find(|(tag, _)| lang::same(tag, language)))
            .map(|(_, path)| path)
    }

    /// `to` 가 아닌 말의 srt. 영어 자막은 번역본일 때가 많아 맨 뒤에, 말을 모르는 것은 그 앞에 본다.
    fn foreign(&self, stem: &str, to: &str) -> Option<&PathBuf> {
        let tags = self.marked.get(stem)?;
        tags.iter()
            .filter(|(tag, _)| lang::listed(tag) && !lang::same(tag, to))
            .min_by_key(|(tag, _)| (lang::same(tag, "en"), lang::same(tag, "und"), tag))
            .map(|(_, path)| path)
    }

    /// 원어로 읽을, 말 표시가 있는 srt. 말을 몰라 `und` 를 붙인 것은 어느 말을 골라도 읽는다.
    fn source(&self, stem: &str, from: &str, to: &str) -> Option<&PathBuf> {
        if from == AUTO {
            self.foreign(stem, to)
        } else {
            self.marked(stem, from).or_else(|| self.marked(stem, "und"))
        }
    }

    /// (`from` 원어 자막이 있나, `to` 로 옮긴 자막이 있나)
    pub(crate) fn done(&self, stem: &str, from: &str, to: &str) -> (bool, bool) {
        let mut source = self.source(stem, from, to).is_some();
        // smi, ass, ssa 는 한국어 자막으로 친다.
        let korean_other = to.eq_ignore_ascii_case("ko") && self.other.contains(stem);
        let mut translated = self.marked(stem, to).is_some() || korean_other;
        if !(source && translated)
            && let Some(path) = self.plain.get(stem)
            && let Ok(bytes) = fs::read(path)
        {
            let lines = srt::parse(&bytes);
            if !lines.is_empty() {
                let language = srt::language(&lines);
                source |= is_source(language, from, to);
                translated |= language.is_some_and(|l| l.eq_ignore_ascii_case(to));
            }
        }
        (source, translated)
    }
}

/// 말 표시 없는 자막이 원어 자막인가. 한국어와 영어 자막은 번역해 쓴 것일 수 있어,
/// 영상의 말이 그 말이거나 말을 모르면서 그 말로 옮기는 것이 아닐 때만 원어다.
fn is_source(language: Option<&str>, from: &str, to: &str) -> bool {
    match language {
        Some(found @ ("ko" | "en")) => {
            from.eq_ignore_ascii_case(found) || (from == AUTO && !to.eq_ignore_ascii_case(found))
        }
        _ => true,
    }
}

/// 말 표시 없는 srt 가 `language` 로 적혔나
pub(crate) fn is_in(path: &Path, language: &str) -> bool {
    fs::read(path).is_ok_and(|bytes| {
        srt::language(&srt::parse(&bytes)).is_some_and(|found| found.eq_ignore_ascii_case(language))
    })
}

pub(crate) fn is_done(settings: &Settings, video: &Video, kind: Kind, language: &str) -> bool {
    let Ok((_, vpath)) = video_path(settings, video) else {
        return false;
    };
    let (Some(parent), Some(stem)) = (vpath.parent(), vpath.file_stem()) else {
        return false;
    };
    let (subs, stem) = (Subs::read(parent), nfc(&stem.to_string_lossy()));
    match kind {
        Kind::Listen => subs.done(&stem, language, "").0,
        Kind::Translate => subs.done(&stem, "", language).1,
    }
}

pub(crate) fn read_source(
    settings: &Settings,
    video: &Video,
    from: &str,
    to: &str,
) -> Result<Option<Vec<Line>>, Fail> {
    let (_, vpath) = video_path(settings, video)?;
    let (Some(parent), Some(stem)) = (vpath.parent(), vpath.file_stem()) else {
        return Ok(None);
    };
    let (subs, stem) = (Subs::read(parent), nfc(&stem.to_string_lossy()));
    let read = |p: &Path| {
        fs::read(p)
            .map(|bytes| srt::parse(&bytes))
            .map_err(|e| Fail::ThisVideo(format!("자막을 읽을 수 없습니다: {e}")))
    };
    if let Some(p) = subs.source(&stem, from, to) {
        return read(p).map(Some);
    }
    if let Some(p) = subs.plain.get(&stem) {
        let lines = read(p)?;
        if !lines.is_empty() && is_source(srt::language(&lines), from, to) {
            return Ok(Some(lines));
        }
    }
    Ok(None)
}

/// 원어 자막은 `영상.<언어>.srt`, 번역은 말 표시 없는 `영상.srt` 로 쓴다.
pub(crate) fn write(
    settings: &Settings,
    video: &Video,
    kind: Kind,
    language: &str,
    lines: &[Line],
) -> Result<(), Fail> {
    let (root, vpath) = video_path(settings, video)?;
    let (Some(parent), Some(stem)) = (vpath.parent(), vpath.file_stem()) else {
        return Err(Fail::ThisVideo("자막 경로를 만들 수 없습니다".into()));
    };
    let stem_nfc = nfc(&stem.to_string_lossy());
    let subs = Subs::read(parent);
    let named = |tail: String| {
        let mut file_name = OsString::from(stem);
        file_name.push(tail);
        parent.join(file_name)
    };
    let marked = subs.marked(&stem_nfc, language).cloned();
    let target = match kind {
        Kind::Listen => marked
            .clone()
            .unwrap_or_else(|| named(format!(".{language}.srt"))),
        Kind::Translate => subs
            .plain
            .get(&stem_nfc)
            .cloned()
            .unwrap_or_else(|| named(".srt".into())),
    };

    let mut out: Vec<Line> = lines
        .iter()
        .filter(|l| !l.text.trim().is_empty())
        .cloned()
        .collect();
    srt::readable(&mut out);
    let content = srt::render(&out);

    // 영상 이름이 길어도 되게 짧은 이름을 쓴다.
    let tmp = parent.join(format!(".{}.tmp", std::process::id()));

    // 이 이름이 링크면 따라가서 남의 파일을 덮어쓴다. 지우고 새로 만든다.
    let _ = fs::remove_file(&tmp);
    let write_res = File::create_new(&tmp).and_then(|mut f| {
        f.write_all(content.as_bytes())?;
        f.flush()
    });
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(classify_write_err(&root, e));
    }

    // 비킬 것. (있던 파일, 새 이름)
    let mut aside = Vec::new();
    if kind == Kind::Translate {
        // 말 표시를 붙여 쓴 같은 말의 번역
        aside.extend(marked.map(|old| (old.clone(), previous(&old))));
    }
    if target.exists() {
        // 다른 말의 자막은 그 말의 이름을 붙여 남긴다. 다음 번역의 바탕이 된다.
        // 말을 모르면 `und` 다. `.이전` 은 하나뿐이라 다음 번역이 덮는다.
        let other = (kind == Kind::Translate)
            .then(|| fs::read(&target).ok())
            .flatten()
            .map(|bytes| srt::language(&srt::parse(&bytes)).unwrap_or("und"))
            .filter(|found| {
                !found.eq_ignore_ascii_case(language) && subs.marked(&stem_nfc, found).is_none()
            });
        let kept = other.map_or_else(|| previous(&target), |found| named(format!(".{found}.srt")));
        aside.push((target.clone(), kept));
    }
    for (old, kept) in aside {
        #[cfg(windows)]
        if kept.exists() {
            let _ = fs::remove_file(&kept);
        }
        if let Err(e) = fs::rename(&old, &kept) {
            let _ = fs::remove_file(&tmp);
            return Err(classify_write_err(&root, e));
        }
    }

    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(classify_write_err(&root, e));
    }

    Ok(())
}

fn previous(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".이전");
    PathBuf::from(name)
}

fn classify_write_err(root: &Path, e: std::io::Error) -> Fail {
    let is_full = e.kind() == ErrorKind::StorageFull || is_disk_full_code(e.raw_os_error());
    if is_full {
        return Fail::ThisPc(format!("디스크 공간이 부족합니다: {e}"));
    }
    if e.kind() == ErrorKind::ReadOnlyFilesystem {
        return Fail::ThisPc(format!("디스크에 쓸 수 없습니다: {e}"));
    }
    if check_mounted(root).is_err() {
        return Fail::ThisPc(format!("디스크가 연결되지 않았습니다: {}", root.display()));
    }
    Fail::ThisVideo(format!("자막을 쓰지 못했습니다: {e}"))
}

fn is_disk_full_code(code: Option<i32>) -> bool {
    let Some(c) = code else {
        return false;
    };
    #[cfg(unix)]
    {
        // ENOSPC = 28, EDQUOT = 122(Linux) / 69(macOS)
        matches!(c, 28 | 122 | 69)
    }
    #[cfg(windows)]
    {
        // ERROR_DISK_FULL = 112, ERROR_HANDLE_DISK_FULL = 39
        matches!(c, 112 | 39)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_language_any_other_subtitle_is_the_source() {
        let subs = |names: &[&str]| {
            let mut subs = Subs::default();
            for name in names {
                subs.add(name, PathBuf::from(name));
            }
            subs
        };
        let found = |names: &[&str], to: &str| {
            let all = subs(names);
            all.foreign("a", to).map(|path| path.display().to_string())
        };
        assert_eq!(found(&["a.ko.srt"], "ko"), None);
        assert_eq!(found(&["a.sdh.srt"], "ko"), None);
        assert_eq!(found(&["a.ko.srt"], "en"), Some("a.ko.srt".into()));
        assert_eq!(
            found(&["a.en.srt", "a.jpn.srt", "a.ko-KR.srt"], "ko"),
            Some("a.jpn.srt".into())
        );
        assert_eq!(
            found(&["a.und.srt", "a.zh.srt"], "ko"),
            Some("a.zh.srt".into())
        );
        assert_eq!(subs(&["a.en.srt"]).done("a", AUTO, "ko"), (true, false));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_temporary_name_is_not_followed() {
        let dir = std::env::temp_dir().join(format!("link-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let other = dir.join("other");
        fs::write(&other, "keep").unwrap();
        let tmp = dir.join(format!(".{}.tmp", std::process::id()));
        std::os::unix::fs::symlink(&other, tmp).unwrap();
        let settings = Settings {
            folders: vec![contract::Folder {
                id: 1,
                path: dir.display().to_string(),
            }],
            ..Settings::default()
        };
        write(
            &settings,
            &Video(1, "a.mp4".into()),
            Kind::Translate,
            "ko",
            &[],
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep");
        fs::remove_dir_all(dir).unwrap();
    }
}
