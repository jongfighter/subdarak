//! 시킨 대상에서 영상과 옆의 자막을 찾는다. 폴더 하나는 한 번만 훑는다.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs::{self, ReadDir};
use std::path::PathBuf;

use contract::{Settings, Target, Video};
use ports::{Fail, Found};

use crate::files::{check_mounted, folder_root, is_hidden, join_inside, nat_cmp, nfc, video_stem};
use crate::subtitles::{Subs, plain};

pub(crate) fn survey(
    settings: &Settings,
    targets: &[Target],
    from: &str,
    to: &str,
) -> Result<Vec<Found>, String> {
    let mut out = Vec::new();
    // 고른 영상들이 든 폴더의 자막
    let mut listed: HashMap<PathBuf, Subs> = HashMap::new();
    for target in targets {
        match target {
            Target::Folder(id, inside) => {
                let root = folder_root(settings, *id).map_err(why)?;
                let start = join_inside(&root, inside);
                let entries = fs::read_dir(&start)
                    .map_err(|_| format!("디스크가 연결되지 않았습니다: {}", start.display()))?;
                let prefix = inside.trim_matches('/');
                walk(*id, entries, prefix, (from, to), &mut out);
            }
            Target::Video(video) => {
                let root = folder_root(settings, video.0).map_err(why)?;
                let path = join_inside(&root, &video.1);
                let (Some(parent), Some(stem)) = (path.parent(), path.file_stem()) else {
                    continue;
                };
                let subs = match listed.entry(parent.to_path_buf()) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => {
                        check_mounted(&root).map_err(why)?;
                        entry.insert(Subs::read(parent))
                    }
                };
                let (source, translated) = subs.done(&nfc(&stem.to_string_lossy()), from, to);
                out.push(Found {
                    video: video.clone(),
                    source,
                    translated,
                });
            }
        }
    }
    if out.is_empty() {
        return Err("영상이 없습니다".into());
    }
    Ok(out)
}

fn why(fail: Fail) -> String {
    match fail {
        Fail::ThisVideo(reason) | Fail::ThisPc(reason) | Fail::Engine(reason) => reason,
        Fail::Away => String::new(),
    }
}

fn walk(
    folder: u32,
    entries: ReadDir,
    prefix: &str,
    (from, to): (&str, &str),
    out: &mut Vec<Found>,
) {
    let mut subs = Subs::default();
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if is_hidden(&name, &path) {
            continue;
        }
        // 심볼릭 링크 순환을 피하려고 실제 폴더만 내려간다.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            items.push((name, path, true));
        } else if plain(&entry) {
            if video_stem(&name).is_none() {
                subs.add(&name, path);
            } else {
                items.push((name, path, false));
            }
        }
    }
    items.sort_by(|a, b| nat_cmp(&a.0, &b.0));

    for (name, path, is_dir) in items {
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if is_dir {
            if let Ok(entries) = fs::read_dir(&path) {
                walk(folder, entries, &rel, (from, to), out);
            }
        } else if let Some(stem) = video_stem(&name) {
            let (source, translated) = subs.done(&nfc(stem), from, to);
            out.push(Found {
                video: Video(folder, rel),
                source,
                translated,
            });
        }
    }
}
