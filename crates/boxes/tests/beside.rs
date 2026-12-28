#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use boxes::Shelf;
use contract::{Kind, Settings};
use ports::Boxes;

#[tokio::test]
async fn two_boxes_stay_up_and_a_full_card_goes_back_to_one() {
    let home = std::env::temp_dir().join(format!("beside-test-{}", std::process::id()));
    let models = home.join("models");
    fs::create_dir_all(&models).unwrap();
    // `full` 이 있으면 한 번 자리가 없다고 한다. 켜지면 `health` 에 답한다.
    let engine = home.join("llama-server");
    fs::write(
        &engine,
        r#"#!/bin/sh
if [ -e full ]; then rm full; echo 'failed to allocate buffer'; exit 1; fi
while [ "$1" != --port ]; do shift; done
echo 'load: using device CUDA0 (Card) (0000:01:00.0) - 16000 MiB free'
exec python3 -m http.server --bind 127.0.0.1 "$2"
"#,
    )
    .unwrap();
    fs::set_permissions(&engine, fs::Permissions::from_mode(0o755)).unwrap();
    for name in [
        "health",
        "Qwen3-ASR-1.7B-Q8_0.gguf",
        "mmproj-Qwen3-ASR-1.7B-Q8_0.gguf",
        "plamo-3-translate-8b-Q4_K_M.gguf",
    ] {
        fs::write(models.join(name), "").unwrap();
    }
    let shelf = Shelf::new(&home).unwrap();
    shelf.set(&Settings {
        engine: Some(home.display().to_string()),
        ..Settings::default()
    });
    let up = || (shelf.up(Kind::Listen), shelf.up(Kind::Translate));

    shelf.load(Kind::Listen).await.unwrap();
    assert!(shelf.both());
    shelf.load(Kind::Translate).await.unwrap();
    assert_eq!(up(), (true, true));
    shelf.unload().await;
    assert_eq!(up(), (false, false));

    shelf.load(Kind::Listen).await.unwrap();
    fs::write(models.join("full"), "").unwrap();
    shelf.load(Kind::Translate).await.unwrap();
    assert_eq!(up(), (false, true));
    // 다음에는 다시 함께 올려 본다.
    assert!(shelf.both());
    shelf.unload().await;
    fs::remove_dir_all(home).unwrap();
}
