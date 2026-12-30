#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use boxes::Shelf;
use contract::Settings;
use ports::Boxes;

#[tokio::test]
async fn failure_keeps_partial_and_stop_removes_it() {
    let home = std::env::temp_dir().join(format!("model-test-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let llama = home.join("llama");
    fs::write(home.join("llama-server"), "").unwrap();
    fs::write(
        &llama,
        r#"#!/bin/sh
set -e
dir="$LLAMA_CACHE/models--$(echo "$3" | sed 's|/|--|g')/blobs"
mkdir -p "$dir"
part="$dir/test.downloadInProgress"
if [ ! -f "$part" ]; then
  printf 123 > "$part"
  exit 1
fi
if [ -f retry ]; then
  touch started
  exec sleep 30
fi
echo '0.01 E receive: GET failed (404)' >&2
exit 1
"#,
    )
    .unwrap();
    fs::set_permissions(&llama, fs::Permissions::from_mode(0o755)).unwrap();
    let mut shelf = Shelf::new(&home).unwrap();
    shelf.retry = Duration::from_millis(10);
    let settings = Settings {
        engine: Some(home.display().to_string()),
        ..Settings::default()
    };
    shelf.set(&settings);
    // 크기만 줄인다. 시험하는 PC 의 남은 자리에 기대지 않는다.
    let own = home.join("boxes");
    fs::create_dir_all(&own).unwrap();
    let q8 = include_str!("../../../boxes/translate-9b-q8.toml").replace("9786060224", "900");
    let q4 = include_str!("../../../boxes/translate-9b-q4.toml").replace("5780090304", "500");
    fs::write(own.join("translate-9b-q8.toml"), &q8).unwrap();
    fs::write(own.join("translate-9b-q4.toml"), q4).unwrap();
    fs::write(
        own.join("huge.toml"),
        q8.replace("900", "900000000000000000"),
    )
    .unwrap();
    let huge = ["huge".to_owned()];
    let (_, reason) = shelf
        .download(&huge, std::future::pending())
        .await
        .unwrap_err();
    assert!(reason.starts_with("자리가 모자랍니다"), "{reason}");
    assert!(!home.join("models").exists());
    // 같은 저장소의 두 모델은 받던 것을 따로 센다.
    let names = ["translate-9b-q8".to_owned()];
    let (_, reason) = shelf
        .download(&names, std::future::pending())
        .await
        .unwrap_err();
    assert_eq!(reason, "GET failed (404)");
    let received = |shelf: &Shelf, name: &str| {
        let all = shelf.models().all;
        all.iter()
            .find(|model| model.name == name)
            .unwrap()
            .received
    };
    assert_eq!(received(&shelf, "translate-9b-q8"), 3);
    assert_eq!(received(&shelf, "translate-9b-q4"), 0);
    let models = home.join("models");
    fs::write(models.join("retry"), "").unwrap();
    let started = || async {
        while !models.join("started").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        fs::remove_file(models.join("started")).unwrap();
    };
    // 본체를 끄면 남기고, 다시 켠 뒤에 그만두면 지운다.
    let quit = async {
        started().await;
        false
    };
    shelf.download(&names, quit).await.unwrap();
    let shelf = Shelf::new(&home).unwrap();
    shelf.set(&settings);
    assert_eq!(received(&shelf, "translate-9b-q8"), 3);
    // 같은 저장소의 다른 모델을 받으면 앞의 받던 것은 지운다.
    let other = ["translate-9b-q4".to_owned()];
    let quit = async {
        started().await;
        false
    };
    shelf.download(&other, quit).await.unwrap();
    assert_eq!(received(&shelf, "translate-9b-q4"), 3);
    assert_eq!(received(&shelf, "translate-9b-q8"), 0);
    let stop = async {
        started().await;
        true
    };
    shelf.download(&names, stop).await.unwrap();
    assert!(!models.join(".subdarak-download").exists());
    assert!(!home.join("download.pid").exists());
    fs::remove_dir_all(home).unwrap();
}
