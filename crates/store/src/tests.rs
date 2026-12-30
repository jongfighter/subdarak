use std::fs;
use std::io::Write;

use contract::{Device, Folder, Kind, Pc, Settings, Video};
use ports::{Batch, Holes, Line, Queue, Record, Store, Work};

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

/// 0.1.0 이 남긴 파일 그대로. 새 판에서도 같은 값으로 읽혀야 한다.
const OLD_SETTINGS: &str = r#"{
  "folders": [{"id": 2, "path": "/영상"}],
  "language": "en",
  "spoken": "ja",
  "listen": "듣기 모델",
  "translate": "번역 모델",
  "remote": true,
  "devices": [{"id": "00000000000000aa", "name": "거실"}],
  "engine": "/opt/engine",
  "ffmpeg": null,
  "models": "/모델",
  "fetching": ["번역 모델"],
  "instructions": "높임말로",
  "yield_card": false,
  "helpers": [{"id": "00000000000000bb", "name": "서재", "address": "192.168.0.2:45831"}]
}"#;

const OLD_QUEUE: &str = r#"{
  "paused": true,
  "batches": [{"id": 7, "name": "드라마", "total": 20}],
  "works": [
    {"video": [2, "드라마/03.mkv"], "batch": 7, "do": ["listen", "translate"],
     "from": "ja", "auto": true, "to": "en", "redo": true, "paused": true},
    {"video": [2, "드라마/04.mkv"], "batch": 7, "do": ["listen"], "from": "ja",
     "to": "en", "redo": false, "paused": false, "problem": "소리가 없습니다"},
    {"video": [2, "드라마/05.mkv"], "batch": 7, "do": ["translate"], "from": "ja",
     "redo": false, "paused": false, "problem": "빈 줄이 있습니다", "finished": true}
  ],
  "made": [[2, "끝난 것.mkv"]]
}"#;

/// `work/` 아래 `드라마/03.mkv` 의 파일. 이름도 판이 바뀌어도 같아야 한다.
const OLD_WORK_NAME: &str = "work/e8ae6c6e19d1fedf.jsonl";
const OLD_WORK: &str = r#"{"video":[2,"드라마/03.mkv"],"size":5049112233,"from":"ja","auto":true}
{"listen":18.2,"lines":[[12.1,14.3,"ドア閉めた？"]]}
{"listened":true,"holes":{"length":60.0,"at":[[20.0,1.5]]}}
{"translate":0,"lines":["문 잠갔어?",""],"to":"ko"}
{"published":"listen","to":"ko"}
"#;

#[test]
fn files_left_by_the_first_release_still_load() {
    let home = empty_home("old");
    let files = Files::open(&home).unwrap();
    fs::write(home.join("settings.json"), OLD_SETTINGS).unwrap();
    fs::write(home.join("queue.json"), OLD_QUEUE).unwrap();
    fs::write(home.join(OLD_WORK_NAME), OLD_WORK).unwrap();

    let settings = Settings {
        folders: vec![Folder {
            id: 2,
            path: "/영상".to_owned(),
        }],
        language: "en".to_owned(),
        spoken: "ja".to_owned(),
        listen: "듣기 모델".to_owned(),
        translate: "번역 모델".to_owned(),
        remote: true,
        devices: vec![Device {
            id: "00000000000000aa".to_owned(),
            name: "거실".to_owned(),
        }],
        engine: Some("/opt/engine".to_owned()),
        ffmpeg: None,
        models: Some("/모델".to_owned()),
        fetching: vec!["번역 모델".to_owned()],
        instructions: Some("높임말로".to_owned()),
        yield_card: false,
        helpers: vec![Pc {
            id: "00000000000000bb".to_owned(),
            name: "서재".to_owned(),
            address: "192.168.0.2:45831".to_owned(),
        }],
    };
    let video = |name: &str| Video(2, name.to_owned());
    let work = Work {
        video: video("드라마/03.mkv"),
        batch: 7,
        todo: vec![Kind::Listen, Kind::Translate],
        from: "ja".to_owned(),
        auto: true,
        to: "en".to_owned(),
        redo: true,
        paused: true,
        problem: None,
        finished: false,
    };
    let problem = Work {
        video: video("드라마/04.mkv"),
        todo: vec![Kind::Listen],
        auto: false,
        redo: false,
        paused: false,
        problem: Some("소리가 없습니다".to_owned()),
        ..work.clone()
    };
    // 번역할 말이 없던 일은 빈 글로 읽는다.
    let finished = Work {
        video: video("드라마/05.mkv"),
        todo: vec![Kind::Translate],
        to: String::new(),
        problem: Some("빈 줄이 있습니다".to_owned()),
        finished: true,
        ..problem.clone()
    };
    let queue = Queue {
        paused: true,
        batches: vec![Batch {
            id: 7,
            name: "드라마".to_owned(),
            total: 20,
        }],
        works: vec![work, problem, finished],
        made: vec![video("끝난 것.mkv")],
    };
    assert_eq!(files.load().unwrap(), (settings, queue));

    let records = [
        Record::Head {
            video: video("드라마/03.mkv"),
            size: 5_049_112_233,
            from: "ja".to_owned(),
            auto: true,
        },
        Record::Listen {
            listen: 18.2,
            lines: vec![Line::from((12.1, 14.3, "ドア閉めた？".to_owned()))],
        },
        Record::Listened {
            listened: true,
            holes: Some(Holes {
                length: 60.0,
                at: vec![(20.0, 1.5)],
            }),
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
    assert_eq!(files.work(&video("드라마/03.mkv")), records);
    fs::remove_dir_all(home).unwrap();
}
