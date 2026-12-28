#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use boxes::Shelf;
use contract::Settings;
use ports::Boxes;

#[tokio::test]
async fn download_without_network_goes_on_by_itself() {
    let home = std::env::temp_dir().join(format!("offline-test-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let llama = home.join("llama");
    fs::write(home.join("llama-server"), "").unwrap();
    // 처음 두 번은 그물이 없고, 그다음부터 받아진다.
    fs::write(
        &llama,
        r#"#!/bin/sh
echo >> calls
if [ $(wc -l < calls) -le 2 ]; then
  echo '0.01 E get_repo_commit: error: HTTPLIB failed: Could not establish connection' >&2
  echo "0.02 E common_download_get_hf_plan: file 'x' not found in repository" >&2
  exit 1
fi
touch got
echo got
"#,
    )
    .unwrap();
    fs::set_permissions(&llama, fs::Permissions::from_mode(0o755)).unwrap();
    let mut shelf = Shelf::new(&home).unwrap();
    shelf.retry = Duration::from_millis(100);
    shelf.set(&Settings {
        engine: Some(home.display().to_string()),
        ..Settings::default()
    });
    // 크기만 줄인다. 시험하는 PC 의 남은 자리에 기대지 않는다.
    let own = home.join("boxes");
    fs::create_dir_all(&own).unwrap();
    let many = include_str!("../../../boxes/listen-many.toml")
        .replace("2165035232", "200")
        .replace("355709376", "30");
    let q4 = include_str!("../../../boxes/translate-9b-q4.toml").replace("5780090304", "500");
    fs::write(own.join("listen-many.toml"), many).unwrap();
    fs::write(own.join("translate-9b-q4.toml"), q4).unwrap();
    let names = ["listen-many", "translate-9b-q4"].map(str::to_owned);
    let done = shelf.download(&names, std::future::pending());
    // 다시 해 보는 동안 까닭이 보인다.
    let seen = async {
        while shelf.models().trouble.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        shelf.models().trouble
    };
    let (done, seen) = tokio::join!(done, seen);
    done.unwrap();
    assert_eq!(
        seen.as_deref(),
        Some("인터넷에 연결하지 못했습니다. 다시 해 보는 중입니다")
    );
    assert_eq!(shelf.models().trouble, None);
    // 두 번의 실패와 파일 셋
    let calls = fs::read_to_string(home.join("models/calls")).unwrap();
    assert_eq!(calls.lines().count(), 5);
    fs::remove_dir_all(home).unwrap();
}
