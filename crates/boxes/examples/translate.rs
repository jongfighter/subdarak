//! 손으로 돌리는 자리: 받아쓴 json 을 번역해 json 으로 남긴다.
//!
//! `translate <입력.json> <원본언어> <대상언어> <결과.json> --engine <llama-server> --models <폴더>`
//! 앱 폴더는 환경 변수 `APP_HOME`, 없으면 결과 옆의 `<결과>.app`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use boxes::Shelf;
use contract::{Kind, Settings};
use ports::Boxes;
use serde::{Deserialize, Serialize};

const USAGE: &str = "쓰는 법: translate <입력.json> <원본언어> <대상언어> <결과.json> --engine <llama-server> --models <폴더>";

#[derive(Deserialize, Serialize)]
struct Entry {
    s: f64,
    e: f64,
    raw: String,
}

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
        input,
        from,
        to,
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
    let text =
        std::fs::read_to_string(input).map_err(|e| format!("입력을 읽지 못함 ({input}): {e}"))?;
    let mut entries: Vec<Entry> =
        serde_json::from_str(&text).map_err(|e| format!("json 을 읽지 못함 ({input}): {e}"))?;
    let source: Vec<String> = entries.iter().map(|entry| entry.raw.clone()).collect();
    let home = std::env::var_os("APP_HOME")
        .map_or_else(|| PathBuf::from(out).with_extension("app"), PathBuf::from);
    let shelf = Shelf::new(&home)?;
    shelf.set(&Settings {
        engine: Some(program.clone()),
        models: Some(models.clone()),
        ..Settings::default()
    });

    let clock = Instant::now();
    shelf
        .load(Kind::Translate)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let loading = clock.elapsed().as_secs_f64();

    let clock = Instant::now();
    let lines = shelf
        .translate("", &source, from, to, None)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let translating = clock.elapsed().as_secs_f64();
    shelf.unload().await;

    let empty = lines.iter().filter(|line| line.trim().is_empty()).count();
    for (entry, line) in entries.iter_mut().zip(lines) {
        entry.raw = line;
    }
    let out_text =
        serde_json::to_string(&entries).map_err(|e| format!("결과를 만들지 못함 ({out}): {e}"))?;
    std::fs::write(out, out_text).map_err(|e| format!("결과를 쓰지 못함 ({out}): {e}"))?;
    println!(
        "줄 {}개 (빈 줄 {empty}개), 엔진 띄우기 {loading:.1}초, 옮기기 {translating:.1}초",
        entries.len()
    );
    Ok(())
}
