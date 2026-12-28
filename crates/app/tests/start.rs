use std::path::Path;
use std::time::Duration;

use client::Client;
use contract::Ask;

#[tokio::test]
async fn two_screens_starting_a_core_at_once_both_connect() {
    let home = Path::new("../../target").join(format!("start-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_subdarak-cli"));
    let both = async {
        tokio::join!(
            Client::connect(&home, program),
            Client::connect(&home, program)
        )
    };
    let (a, b) = tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .unwrap();
    let quit = a.as_ref().ok().or(b.as_ref().ok());
    if let Some(client) = quit {
        client.ask(Ask::Quit).await.unwrap();
    }
    assert_eq!((a.err(), b.err()), (None, None));
    let _ = std::fs::remove_dir_all(home);
}

#[tokio::test]
async fn quit_waits_for_the_core_connection_to_close() {
    let home = Path::new("../../target").join(format!("quit-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_subdarak-cli"));
    let mut client = Client::connect(&home, program).await.unwrap();
    let status = tokio::process::Command::new(program)
        .arg("quit")
        .env("APP_HOME", &home)
        .status();
    assert!(
        tokio::time::timeout(Duration::from_secs(10), status)
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    tokio::time::timeout(Duration::from_secs(2), async {
        while client.view().connected {
            client.changed().await;
        }
    })
    .await
    .unwrap();
    assert!(
        tokio::process::Command::new(program)
            .arg("quit")
            .env("APP_HOME", &home)
            .status()
            .await
            .unwrap()
            .success()
    );
    let _ = std::fs::remove_dir_all(home);
}
