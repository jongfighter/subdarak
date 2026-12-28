//! `sound <ffmpeg> <영상> [말]`: 길이, 표본 수, 소리 길이, 걸린 시간 또는 결과를 찍는다.

use std::time::Instant;

use media::sound::{SAMPLE_RATE, Sound};
use ports::Sound as _;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut args = std::env::args_os().skip(1);
    let (Some(ffmpeg), Some(video)) = (args.next(), args.next()) else {
        eprintln!("사용법: sound <ffmpeg> <영상> [말]");
        std::process::exit(2);
    };
    let from = args.next().unwrap_or_default();
    let start = Instant::now();
    let mut sound = match Sound::open(&ffmpeg, &video, &from.to_string_lossy()).await {
        Ok(s) => s,
        Err(e) => {
            println!("실패: {e:?}");
            std::process::exit(1);
        }
    };
    println!("영상 길이: {:?}", sound.length());
    let mut total = 0usize;
    loop {
        match sound.next(160_000).await {
            Ok(Some(s)) => total += s.len(),
            Ok(None) => {
                let secs = total as f64 / SAMPLE_RATE as f64;
                println!(
                    "표본 {total}개, 소리 {secs:.3}초, 걸린 시간 {:.2}초",
                    start.elapsed().as_secs_f64()
                );
                println!("못 읽은 곳 (시작, 길이): {:?}", sound.holes());
                return;
            }
            Err(why) => {
                println!("실패 (표본 {total}개 뒤): {why:?}");
                std::process::exit(1);
            }
        }
    }
}
