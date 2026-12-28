//! 시킨 일과 끝난 구간을 파일로 저장한다.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use contract::{Settings, Video};
use ports::{Queue, Record, Store};
use serde::Serialize;
use serde::de::DeserializeOwned;

const SETTINGS: &str = "settings.json";
const QUEUE: &str = "queue.json";
/// 남은 일에 없는 work 파일을 두는 기간
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// 앱 폴더 하나
pub struct Files {
    home: PathBuf,
}

impl Files {
    /// 폴더를 만들고, `tmp/` 를 비우고, 버려진 work 파일을 지운다.
    pub fn open(home: &Path) -> Result<Files, String> {
        let files = Files {
            home: home.to_path_buf(),
        };
        let tmp = home.join("tmp");
        if tmp.exists() {
            fs::remove_dir_all(&tmp).map_err(|e| fail("비우지 못했습니다", &tmp, e))?;
        }
        for dir in [files.home.join("work"), files.home.join("models"), tmp] {
            fs::create_dir_all(&dir).map_err(|e| fail("폴더를 만들지 못했습니다", &dir, e))?;
        }
        files.sweep()?;
        Ok(files)
    }

    fn sweep(&self) -> Result<(), String> {
        let queue: Queue = self.read(QUEUE)?;
        let queued: HashSet<PathBuf> = queue
            .works
            .iter()
            .map(|work| self.work_path(&work.video))
            .collect();
        let dir = self.home.join("work");
        let entries = fs::read_dir(&dir).map_err(|e| fail("읽지 못했습니다", &dir, e))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let old = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEEP));
            if old && path.extension().is_some_and(|e| e == "jsonl") && !queued.contains(&path) {
                fs::remove_file(&path).map_err(|e| fail("지우지 못했습니다", &path, e))?;
            }
        }
        Ok(())
    }

    /// 없는 파일은 기본값
    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> Result<T, String> {
        let path = self.home.join(name);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
            Err(e) => return Err(fail("읽지 못했습니다", &path, e)),
        };
        serde_json::from_slice(&bytes).map_err(|e| fail("읽지 못했습니다", &path, e))
    }

    /// 옆에 새로 쓰고 이름을 바꾼다.
    fn replace<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let path = self.home.join(name);
        let beside = self.home.join(format!("{name}.new"));
        serde_json::to_vec_pretty(value)
            .map_err(io::Error::from)
            .and_then(|bytes| fs::write(&beside, bytes))
            .and_then(|()| fs::rename(&beside, &path))
            .map_err(|e| fail("저장하지 못했습니다", &path, e))
    }

    fn work_path(&self, video: &Video) -> PathBuf {
        self.home
            .join("work")
            .join(format!("{:016x}.jsonl", id(video)))
    }
}

impl Store for Files {
    fn load(&self) -> Result<(Settings, Queue), String> {
        Ok((self.read(SETTINGS)?, self.read(QUEUE)?))
    }

    fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        self.replace(SETTINGS, settings)
    }

    fn save_queue(&self, queue: &Queue) -> Result<(), String> {
        self.replace(QUEUE, queue)
    }

    /// 깨진 줄부터는 파일에서도 잘라 낸다. 다음 줄이 새 줄에서 시작한다.
    fn work(&self, video: &Video) -> Vec<Record> {
        let path = self.work_path(video);
        // 쓰다 끊기면 글자 중간에서 잘릴 수 있어 바이트로 읽는다.
        let Ok(bytes) = fs::read(&path) else {
            return Vec::new();
        };
        let mut records = Vec::new();
        let mut good = 0;
        for line in bytes.split_inclusive(|&b| b == b'\n') {
            if !line.ends_with(b"\n") {
                break;
            }
            let Ok(record) = serde_json::from_slice(line) else {
                break;
            };
            records.push(record);
            good += line.len();
        }
        if good < bytes.len() {
            // 못 자르면 이어서 쓰기도 안 되고, 까닭은 그때 `append` 가 알린다.
            let _ = OpenOptions::new()
                .write(true)
                .open(&path)
                .and_then(|file| file.set_len(good as u64));
        }
        records
    }

    fn append(&self, video: &Video, record: &Record) -> Result<(), String> {
        let path = self.work_path(video);
        serde_json::to_vec(record)
            .map_err(io::Error::from)
            .and_then(|mut line| {
                line.push(b'\n');
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)?
                    .write_all(&line)
            })
            .map_err(|e| fail("저장하지 못했습니다", &path, e))
    }

    fn finish(&self, video: &Video) -> Result<(), String> {
        let path = self.work_path(video);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                Err(fail("지우지 못했습니다", &path, e))
            }
            _ => Ok(()),
        }
    }
}

/// 폴더 번호와 안쪽 위치의 FNV-1a. 빌드가 바뀌어도 같은 값이어야 한다.
fn id(video: &Video) -> u64 {
    let Video(folder, inside) = video;
    folder
        .to_le_bytes()
        .iter()
        .chain(inside.as_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

fn fail(what: &str, path: &Path, why: impl std::fmt::Display) -> String {
    format!("{what}: {} ({why})", path.display())
}

#[cfg(test)]
mod tests;
