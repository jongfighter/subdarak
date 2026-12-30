use std::fs;
use std::io::Write;

use contract::{Folder, Kind, Settings, Video};
use ports::{Batch, Line, Queue, Record, Store, Work};

use super::Files;

fn empty_home(name: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("store-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    home
}

#[test]
fn everything_survives_a_write_and_a_read() {
    let home = empty_home("round");
    let files = Files::open(&home).unwrap();
    assert_eq!(files.load().unwrap(), Default::default());

    let video = Video(2, "드라마/03.mkv".to_owned());
    let settings = Settings {
        folders: vec![Folder {
            id: 2,
            path: "/영상".to_owned(),
        }],
        remote: true,
        ..Settings::default()
    };
    let queue = Queue {
        paused: true,
        batches: vec![Batch {
            id: 7,
            name: "드라마".to_owned(),
            total: 20,
        }],
        works: vec![Work {
            video: video.clone(),
            batch: 7,
            todo: vec![Kind::Listen, Kind::Translate],
            from: "ja".to_owned(),
            auto: false,
            to: "en".to_owned(),
            redo: true,
            paused: true,
            problem: Some("소리가 없습니다".to_owned()),
            finished: false,
        }],
        made: vec![Video(3, "끝난 것.mkv".to_owned())],
    };
    files.save_settings(&settings).unwrap();
    files.save_queue(&queue).unwrap();
    assert_eq!(files.load().unwrap(), (settings, queue));

    let records = [
        Record::Head {
            video: video.clone(),
            size: 5_049_112_233,
            from: "ja".to_owned(),
            auto: false,
        },
        Record::Listen {
            listen: 18.2,
            lines: vec![Line::from((12.1, 14.3, "ドア閉めた？".to_owned()))],
        },
        Record::Listen {
            listen: 41.0,
            lines: vec![],
        },
        Record::Listened {
            listened: true,
            holes: None,
        },
        Record::Translate {
            translate: 0,
            lines: vec!["문 잠갔어?".to_owned(), String::new()],
            to: "ko".to_owned(),
        },
        Record::Published {
            published: Kind::Listen,
            to: "ko".to_owned(),
        },
    ];
    for record in &records {
        files.append(&video, record).unwrap();
    }
    assert_eq!(files.work(&video), records);

    files.finish(&video).unwrap();
    assert_eq!(files.work(&video), []);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_broken_last_line_is_dropped_before_the_next_append() {
    let home = empty_home("broken");
    let files = Files::open(&home).unwrap();
    let video = Video(1, "a.mkv".to_owned());
    let first = Record::Listened {
        listened: true,
        holes: None,
    };
    let next = Record::Published {
        published: Kind::Listen,
        to: "ko".to_owned(),
    };
    files.append(&video, &first).unwrap();
    // 일본어 글자 중간에서 끊긴 줄
    fs::OpenOptions::new()
        .append(true)
        .open(files.work_path(&video))
        .unwrap()
        .write_all(b"{\"listen\":41.0,\"lines\":[[19.0,21.6,\"\xe9\x8d")
        .unwrap();

    assert_eq!(files.work(&video), std::slice::from_ref(&first));
    files.append(&video, &next).unwrap();
    assert_eq!(files.work(&video), [first, next]);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_queue_without_the_target_language_still_loads() {
    let home = empty_home("old");
    let files = Files::open(&home).unwrap();
    let text = r#"{"works":[{"video":[1,"a.mp4"],"batch":1,"do":["translate"],"from":"ja"}]}"#;
    fs::write(home.join("queue.json"), text).unwrap();
    assert_eq!(files.load().unwrap().1.works[0].to, "");
    fs::remove_dir_all(&home).unwrap();
}
