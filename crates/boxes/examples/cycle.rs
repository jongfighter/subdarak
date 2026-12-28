//! 임시 확인용: 듣기 → 옮기기 → 듣기 세 번, 매번 카드 메모리를 적는다.
use boxes::Shelf;
use contract::{Kind, Settings};
use ports::{Boxes, Cutter};
use std::path::Path;

fn mem() -> String {
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=memory.used", "--format=csv,noheader"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (home, engine, models, wav, seconds) =
        (&a[0], &a[1], &a[2], &a[3], a[4].parse::<usize>().unwrap());
    let sound: Vec<i16> = hound::WavReader::open(wav)
        .unwrap()
        .samples()
        .collect::<Result<_, _>>()
        .unwrap();
    let sound = &sound[..(seconds * 16000).min(sound.len())];
    let shelf = Shelf::new(Path::new(home)).unwrap();
    shelf.set(&Settings {
        engine: Some(engine.clone()),
        models: Some(models.clone()),
        ..Settings::default()
    });
    let mut cutter = shelf.cutter(0.0);
    let mut pieces = Vec::new();
    for c in sound.chunks(8000) {
        pieces.extend(cutter.push(c));
    }
    pieces.extend(cutter.end());
    println!("start {}, pieces {}", mem(), pieces.len());
    for round in 1..=3 {
        shelf.load(Kind::Listen).await.unwrap();
        println!("round {round} listen loaded {}", mem());
        let lines = shelf.listen("", &pieces, "ja").await.unwrap();
        println!("round {round} lines {}", lines.len());
        shelf.unload().await;
        println!("round {round} listen unloaded {}", mem());
        let text: Vec<String> = lines.into_iter().map(|l| l.text).collect();
        shelf.load(Kind::Translate).await.unwrap();
        println!("round {round} translate loaded {}", mem());
        let out = shelf.translate("", &text, "ja", "ko", None).await.unwrap();
        println!(
            "round {round} translated {} (empty {})",
            out.len(),
            out.iter().filter(|s| s.is_empty()).count()
        );
        shelf.unload().await;
        println!("round {round} translate unloaded {}", mem());
    }
}
