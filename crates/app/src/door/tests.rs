use std::fs;
use std::path::Path;
use std::time::Duration;

use client::Client;
use client::lan::{self, Pc};
use contract::{Answer, Ask, Overview, Scope, Stop, Tell};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

use super::*;

async fn stand_in(listener: Listener, stop: Option<Stop>) {
    let (events, mut incoming) = mpsc::unbounded_channel();
    let conductor = async move {
        let Some(Event::Open(screen, tx)) = incoming.recv().await else {
            panic!("화면이 열리지 않았습니다");
        };
        while let Some(Event::Ask(id, req)) = incoming.recv().await {
            assert_eq!(screen, id);
            let reply = |answer| {
                tx.send(Tell::Reply {
                    id: req.id,
                    result: Ok(answer),
                })
                .unwrap()
            };
            match req.ask {
                Ask::Hello { .. } => {
                    reply(Answer::Done);
                    tx.send(Tell::Overview(Overview {
                        version: contract::VERSION.into(),
                        stop: stop.clone(),
                        ..Overview::default()
                    }))
                    .unwrap();
                }
                Ask::Disks => reply(Answer::Disks(vec![])),
                Ask::Pause(_) => break, // 답하기 전에 본체가 꺼진다.
                _ => panic!("예상하지 않은 지시"),
            }
        }
    };
    let (result, ()) = tokio::join!(serve(listener, events, watch::channel(None).1), conductor);
    result.unwrap();
}

#[tokio::test]
async fn round_trip_and_reconnect() {
    let home = Path::new("../../target").join(format!("door-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    timeout(Duration::from_secs(30), async {
        let first = Listener::bind(&home).await.unwrap();
        let server = tokio::spawn(stand_in(first, None));
        let mut client = Client::connect(&home, &home.join(client::program_name()))
            .await
            .unwrap();
        assert_eq!(client.ask(Ask::Disks).await.unwrap(), Answer::Disks(vec![]));
        assert!(client.ask(Ask::Pause(Scope::All)).await.is_err());
        server.await.unwrap();
        assert!(!client.view().connected);

        let second = Listener::bind(&home).await.unwrap();
        let server = tokio::spawn(stand_in(second, Some(Stop::User)));
        while !client.view().connected {
            client.changed().await;
        }
        assert_eq!(client.view().overview.stop, Some(Stop::User));
        drop(client);
        server.await.unwrap();
    })
    .await
    .unwrap();
    fs::remove_dir_all(home).unwrap();
}

async fn pair_server(home: &Path) -> (Client, String) {
    fs::create_dir_all(home).unwrap();
    let local = Listener::bind(home).await.unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = tcp.local_addr().unwrap().to_string();
    let host = client::identity(home).unwrap();
    let (events, incoming) = mpsc::unbounded_channel();
    let folder = home.to_owned();
    tokio::spawn(async move { crate::run_conductor(&folder, incoming).await.unwrap() });
    tokio::spawn(serve(local, events.clone(), watch::channel(None).1));
    tokio::spawn(async move {
        while let Ok((socket, _)) = tcp.accept().await {
            tokio::spawn(screen(
                socket,
                Origin::Network(host.clone()),
                events.clone(),
            ));
        }
    });
    (Client::connect(home, home).await.unwrap(), address)
}

#[tokio::test]
async fn pair_once_over_tcp_until_forgotten() {
    let home = Path::new("../../target").join(format!("pair-{}", std::process::id()));
    timeout(Duration::from_secs(30), async {
        let (mut a, address) = pair_server(&home).await;
        let b = home.join("b");
        let mut first = Client::remote(&b, Pc::at(&address)).unwrap();
        first.changed().await;
        let number = first.view().waiting.unwrap();
        assert!((1000..=9999).contains(&number));
        a.changed().await;
        let (device, _, shown) = a.view().knock.clone().unwrap();
        assert_eq!(number, shown);
        a.ask(Ask::Allow {
            device: device.clone(),
        })
        .await
        .unwrap();
        first.changed().await;
        assert!(first.view().connected);
        drop(first);
        let saved = lan::known(&b).unwrap().remove(0);
        assert_eq!(saved.address, address);
        let mut again = Client::remote(&b, saved).unwrap();
        again.changed().await;
        assert_eq!(again.view().waiting, None);
        assert!(again.view().connected);
        // 잊은 기기는 끊기고, 다시 붙으면 숫자를 새로 받는다.
        a.ask(Ask::Forget { device }).await.unwrap();
        while again.view().waiting.is_none() {
            again.changed().await;
        }
        assert!(!again.view().connected);
        a.ask(Ask::Quit).await.unwrap();
    })
    .await
    .unwrap();
    fs::remove_dir_all(home).unwrap();
}

#[tokio::test]
async fn only_number_before_allow() {
    let home = Path::new("../../target").join(format!("wait-{}", std::process::id()));
    timeout(Duration::from_secs(30), async {
        let (a, address) = pair_server(&home).await;
        let stream = TcpStream::connect(address).await.unwrap();
        let mut lines = BufReader::new(stream).lines();
        let hello = r#"{"id":1,"ask":{"hello":{"device":"b","name":"B"}}}"#;
        let disks = r#"{"id":2,"ask":"disks"}"#;
        let repeat = r#"{"id":3,"ask":{"hello":{"device":"local","name":"B"}}}"#;
        lines
            .get_mut()
            .get_mut()
            .write_all(format!("{hello}\n").as_bytes())
            .await
            .unwrap();
        let first = lines.next_line().await.unwrap().unwrap();
        assert!(matches!(
            serde_json::from_str(&first),
            Ok(Tell::Reply {
                result: Ok(Answer::Number(_)),
                ..
            })
        ));
        lines
            .get_mut()
            .get_mut()
            .write_all(format!("{disks}\n{repeat}\n").as_bytes())
            .await
            .unwrap();
        a.ask(Ask::Pause(Scope::All)).await.unwrap();
        assert!(
            timeout(Duration::from_millis(150), lines.next_line())
                .await
                .is_err()
        );
        a.ask(Ask::Quit).await.unwrap();
    })
    .await
    .unwrap();
    fs::remove_dir_all(home).unwrap();
}

#[tokio::test]
async fn an_unknown_ask_is_answered_and_the_connection_stays() {
    let (near, far) = tokio::io::duplex(1 << 16);
    let (events, mut incoming) = mpsc::unbounded_channel();
    let local = Origin::Local(watch::channel(None).1);
    let talk = async {
        let mut lines = BufReader::new(far).lines();
        let asks = concat!(
            r#"{"id":1,"ask":{"hello":{"device":"b","name":"B"}}}"#,
            "\n",
            r#"{"id":2,"ask":{"dance":{}}}"#,
            "\n",
            r#"{"id":3,"ask":"disks"}"#,
            "\n",
        );
        let to = lines.get_mut().get_mut();
        to.write_all(asks.as_bytes()).await.unwrap();
        // 지휘자가 쥔 통로를 놓으면 연결이 닫힌다.
        let Some(Event::Open(_, _tells)) = incoming.recv().await else {
            panic!("화면이 열리지 않았습니다");
        };
        let line = lines.next_line().await.unwrap().unwrap();
        let answer = serde_json::from_str::<Tell>(&line).unwrap();
        assert!(matches!(
            answer,
            Tell::Reply {
                id: 2,
                result: Err(_)
            }
        ));
        for expected in [1, 3] {
            let Some(Event::Ask(_, request)) = incoming.recv().await else {
                panic!("부탁이 오지 않았습니다");
            };
            assert_eq!(request.id, expected);
        }
    };
    let both = async { tokio::join!(screen(near, local, events), talk) };
    timeout(Duration::from_secs(5), both).await.unwrap();
}

#[tokio::test]
async fn a_stranger_cannot_send_an_endless_line() {
    let (near, mut far) = tokio::io::duplex(1 << 16);
    let (events, _incoming) = mpsc::unbounded_channel();
    let host = Device {
        id: "a".into(),
        name: "A".into(),
    };
    far.write_all(&[b'x'; 8192]).await.unwrap();
    let cut = screen(near, Origin::Network(host), events);
    timeout(Duration::from_secs(5), cut).await.unwrap();
}
