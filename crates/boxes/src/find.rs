//! 엔진 프로그램과 모델 파일의 자리를 찾는다. 없으면 어디를 봤는지 적어 알린다.

use std::path::{Path, PathBuf};

use contract::Settings;
use ports::Fail;

use crate::manual::{Manual, Work};

/// 띄우는 데 필요한 것
pub struct Found {
    /// 절대 경로
    pub program: PathBuf,
    /// 엔진의 작업 폴더
    pub models: PathBuf,
    /// 모델 폴더 안의 위치 (바로 있으면 파일 이름뿐)
    pub model: PathBuf,
    /// 소리를 읽는 쪽 (듣기만)
    pub sound: Option<PathBuf>,
}

pub fn find(settings: &Settings, home: &Path, manual: &Manual) -> Result<Found, Fail> {
    let program = program(settings).map_err(Fail::ThisPc)?;
    let models = settings
        .models
        .as_ref()
        .map_or_else(|| home.join("models"), PathBuf::from);
    let model = model_file(&models, &manual.model).map_err(Fail::ThisPc)?;
    let sound = match &manual.work {
        Work::Listen(listen) => {
            Some(model_file(&models, &listen.sound_model).map_err(Fail::ThisPc)?)
        }
        Work::Translate(_) => None,
    };
    Ok(Found {
        program,
        models,
        model,
        sound,
    })
}

pub(crate) fn program(settings: &Settings) -> Result<PathBuf, String> {
    let name = format!("llama-server{}", std::env::consts::EXE_SUFFIX);
    let absolute = |path: &Path| std::path::absolute(path).map_err(|e| e.to_string());
    if let Some(set) = &settings.engine {
        let path = Path::new(set);
        let path = if path.is_dir() {
            path.join(&name)
        } else {
            path.to_owned()
        };
        return if path.is_file() {
            absolute(&path)
        } else {
            Err(format!(
                "엔진이 없음: {} (설정에 적힌 자리)",
                path.display()
            ))
        };
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(|dir| bundled(dir, &name)));
    if let Some(path) = &beside {
        return absolute(path);
    }
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(&name))
        .find(|p| p.is_file());
    if let Some(path) = on_path {
        return absolute(&path);
    }
    Err(format!(
        "엔진 {name} 을 찾지 못함: 설정, 실행 파일 옆과 engine 폴더, PATH에 없음"
    ))
}

/// 모델 폴더나 그 바로 아래 폴더에서 파일을 찾는다. 돌려주는 것은 모델 폴더 안의 위치.
pub(crate) fn model_file(models: &Path, name: &str) -> Result<PathBuf, String> {
    if models.join(name).is_file() {
        return Ok(PathBuf::from(name));
    }
    let mut inside: Vec<PathBuf> = std::fs::read_dir(models)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    inside.sort();
    for dir in inside {
        if dir.join(name).is_file() {
            let folder = dir.file_name().unwrap_or_default();
            return Ok(Path::new(folder).join(name));
        }
    }
    Err(format!(
        "모델 파일이 없음: {name} (찾은 곳: {} 와 그 안의 폴더)",
        models.display()
    ))
}

fn bundled(dir: &Path, name: &str) -> Option<PathBuf> {
    [
        dir.join("engine").join(name),
        dir.join("../Resources/engine").join(name),
        dir.join(format!("../lib/{}/engine", contract::PRODUCT_NAME))
            .join(name),
        dir.join(name),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_in_three_install_layouts() {
        let root = Path::new("../../target").join(format!("engine-layouts-{}", std::process::id()));
        for layout in ["engine", "../Resources/engine", "../lib/subdarak/engine"] {
            let dir = root.join(layout.replace('/', "_")).join("bin");
            let engine = dir.join(layout).join("llama-server");
            std::fs::create_dir_all(engine.parent().unwrap()).unwrap();
            std::fs::write(&engine, []).unwrap();
            assert_eq!(bundled(&dir, "llama-server"), Some(engine));
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
