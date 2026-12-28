//! 손으로 돌리는 자리: 소리 파일 하나를 받아써 json 으로 남긴다.
//!
//! `listen <소리.wav> <언어> <결과.json> --engine <llama-server> --models <폴더>`
//! 앱 폴더는 환경 변수 `APP_HOME`, 없으면 결과 옆의 `<결과>.app`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use boxes::Shelf;
use contract::{Kind, Settings};
use ports::{Boxes, Cutter};

const USAGE: &str =
    "쓰는 법: listen <소리.wav> <언어> <결과.json> --engine <llama-server> --models <폴더>";

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [
        wav,
        language,
        out,
        engine_flag,
        program,
        models_flag,
        models,
    ] = &args[..]
    else {
        return Err(USAGE.to_owned());
    };
    if engine_flag != "--engine" || models_flag != "--models" {
        return Err(USAGE.to_owned());
    }
    let sound = read_wav(wav).map_err(|e| format!("소리를 읽지 못함 ({wav}): {e}"))?;
    let home = std::env::var_os("APP_HOME")
        .map_or_else(|| PathBuf::from(out).with_extension("app"), PathBuf::from);
    let shelf = Shelf::new(&home)?;
    shelf.set(&Settings {
        engine: Some(program.clone()),
        models: Some(models.clone()),
        ..Settings::default()
    });

    let clock = Instant::now();
    let mut cutter = shelf.cutter(0.0);
    let mut pieces = Vec::new();
    // 0.5초씩 흘려 넣는다
    for chunk in sound.chunks(8000) {
        pieces.extend(cutter.push(chunk));
    }
    pieces.extend(cutter.end());
    let finding = clock.elapsed().as_secs_f64();

    let clock = Instant::now();
    shelf
        .load(Kind::Listen)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let loading = clock.elapsed().as_secs_f64();

    let clock = Instant::now();
    let lines = shelf
        .listen("", &pieces, language)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let transcribing = clock.elapsed().as_secs_f64();
    shelf.unload().await;

    let result: Vec<_> = lines
        .iter()
        .map(|l| serde_json::json!({"s": l.start, "e": l.end, "raw": l.text}))
        .collect();
    std::fs::write(out, serde_json::Value::from(result).to_string())
        .map_err(|e| format!("결과를 쓰지 못함 ({out}): {e}"))?;
    println!(
        "조각 {}개, 말 찾기 {finding:.1}초, 엔진 띄우기 {loading:.1}초, 받아쓰기 {transcribing:.1}초",
        pieces.len()
    );
    Ok(())
}

fn read_wav(path: &str) -> Result<Vec<i16>, hound::Error> {
    let mut reader = hound::WavReader::open(Path::new(path))?;
    let spec = reader.spec();
    if (spec.sample_rate, spec.channels, spec.bits_per_sample) != (16_000, 1, 16) {
        return Err(hound::Error::Unsupported);
    }
    reader.samples().collect()
}
