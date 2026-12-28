use super::{Event, run};
use contract::{Ask, Kind, Request, Scope, Settings, Target, Tell, Video};
use ports::{Batch, Boxes, Cutter, Fail, Line, Media, Piece, Queue, Record, Sound, Store, Work};
use std::time::Duration;

mod fakes;
use fakes::*;
mod rig;
use rig::Rig;
mod rules;
mod share;

#[tokio::test(start_paused = true)]
async fn paused_folder_can_continue_one_film_and_pause_waits_ten_seconds() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.order(true, false).await;
    rig.listen(1, 0.0).await;
    let batch = rig.queue().works[0].batch;
    rig.ask(Ask::Pause(Scope::Batch(batch))).await;
    rig.release();
    rig.saved(1, 1.0).await;
    rig.note(|n| *n == Note::Unload).await;
    assert!(rig.queue().works.iter().all(|work| work.paused));
    assert!(!rig.log.all().contains(&Note::Aborted));

    rig.ask(Ask::Resume(Scope::Video(v(2)))).await;
    rig.listen(2, 0.0).await;
    assert!(
        rig.queue()
            .works
            .iter()
            .find(|work| work.video == v(1))
            .unwrap()
            .paused
    );
    rig.ask(Ask::Pause(Scope::Batch(batch))).await;
    tokio::time::advance(Duration::from_secs(9)).await;
    tokio::task::yield_now().await;
    assert!(!rig.log.all().contains(&Note::Aborted));
    tokio::time::advance(Duration::from_secs(1)).await;
    rig.note(|n| *n == Note::Aborted).await;
    rig.note(|n| *n == Note::Unload).await;
    assert!(
        !rig.store
            .work(&v(2))
            .iter()
            .any(|r| matches!(r, Record::Listen { .. }))
    );

    rig.ask(Ask::Resume(Scope::Video(v(2)))).await;
    rig.finish(2).await;
    assert_eq!(
        rig.queue()
            .works
            .iter()
            .map(|w| w.video.clone())
            .collect::<Vec<_>>(),
        vec![v(1)]
    );
    let source = rig
        .media
        .written
        .lock()
        .unwrap()
        .get(&(v(2), "ja".into()))
        .cloned()
        .unwrap();
    assert_eq!(
        source,
        (0..3).map(|index| line(2, index)).collect::<Vec<_>>()
    );
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn first_takes_over_after_the_running_segment() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.order(true, false).await;
    rig.listen(1, 0.0).await;
    rig.ask(Ask::First(Scope::Video(v(2)))).await;
    assert!(!rig.log.all().contains(&Note::Aborted));
    rig.release();
    rig.saved(1, 1.0).await;
    rig.listen(2, 0.0).await;
    rig.release();
    rig.finish(2).await;
    let saved = rig.store.work(&v(1));
    assert_eq!(
        saved
            .iter()
            .filter(|r| matches!(r, Record::Listen { .. }))
            .count(),
        1
    );
    assert!(!rig.log.all().contains(&Note::Aborted));
    // 한 편이 끝난 뒤 대기하던 첫 편은 다시 돌아간다.
    rig.listen(1, 1.0).await;
    rig.ask(Ask::Cancel(Scope::Video(v(1)))).await;
    rig.note(|n| *n == Note::Aborted).await;
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn cancelled_film_ordered_again_continues_saved_segments() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.order(false, false).await;
    rig.listen(1, 0.0).await;
    rig.release();
    rig.saved(1, 1.0).await;
    rig.listen(1, 1.0).await;
    rig.ask(Ask::Cancel(Scope::Video(v(1)))).await;
    rig.note(|n| *n == Note::Aborted).await;
    assert!(rig.queue().works.is_empty());
    assert!(
        rig.store
            .work(&v(1))
            .iter()
            .any(|r| matches!(r, Record::Listen { listen, .. } if *listen == 1.0))
    );
    assert!(rig.media.written.lock().unwrap().is_empty());
    rig.order(false, false).await;
    rig.note(|n| *n == Note::Open(v(1))).await;
    rig.listen(1, 1.0).await;
    rig.release();
    rig.finish(1).await;
    assert_eq!(
        rig.media.written.lock().unwrap().get(&(v(1), "ja".into())),
        Some(&(0..3).map(|index| line(1, index)).collect::<Vec<_>>())
    );
    assert!(rig.store.work(&v(1)).is_empty());
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn restart_listening_continues_at_the_first_missing_segment() {
    let saved = vec![
        head(1),
        Record::Listen {
            listen: 1.0,
            lines: vec![line(1, 0)],
        },
    ];
    let mut rig = Rig::new(
        queued(vec![work(1, vec![Kind::Listen])]),
        vec![(v(1), saved)],
    );
    rig.hello().await;
    rig.note(|n| *n == Note::Open(v(1))).await;
    rig.listen(1, 1.0).await;
    rig.release();
    rig.finish(1).await;
    let writes = rig
        .log
        .all()
        .into_iter()
        .filter_map(|note| match note {
            Note::Written(_, language, lines) => Some((language, lines)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        writes,
        vec![("ja".into(), (0..3).map(|index| line(1, index)).collect())]
    );
    assert!(!rig.log.all().contains(&Note::Listen(v(1), 0.0)));
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn restart_translating_starts_at_the_first_missing_lines() {
    let source: Vec<_> = (0..3).map(|index| line(1, index)).collect();
    let saved = vec![
        head(1),
        Record::Listen {
            listen: 3.0,
            lines: source.clone(),
        },
        Record::Listened {
            listened: true,
            holes: None,
        },
        Record::Published {
            published: Kind::Listen,
            to: "ko".into(),
        },
        Record::Translate {
            translate: 0,
            lines: vec!["옮김 1:0".into(), "옮김 1:1".into()],
            to: "ko".into(),
        },
    ];
    let mut rig = Rig::new(
        queued(vec![work(1, vec![Kind::Listen, Kind::Translate])]),
        vec![(v(1), saved)],
    );
    rig.media
        .written
        .lock()
        .unwrap()
        .insert((v(1), "ja".into()), source.clone());
    rig.hello().await;
    let first = rig.note(|n| matches!(n, Note::Translate(_))).await;
    assert_eq!(first, Note::Translate(vec!["1:2".into()]));
    rig.release();
    rig.finish(1).await;
    assert!(
        !rig.log
            .all()
            .iter()
            .any(|n| matches!(n, Note::Listen(..) | Note::Open(..)))
    );
    let written = rig
        .media
        .written
        .lock()
        .unwrap()
        .get(&(v(1), "ko".into()))
        .cloned()
        .unwrap();
    let expected = source
        .into_iter()
        .map(|mut line| {
            line.text = format!("옮김 {}", line.text);
            line
        })
        .collect::<Vec<_>>();
    assert_eq!(written, expected);
    assert_eq!(
        rig.log
            .all()
            .iter()
            .filter(|n| matches!(n, Note::Written(..)))
            .count(),
        1
    );
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn three_engine_deaths_retry_the_same_segment_then_move_on() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.boxes
        .failures
        .lock()
        .unwrap()
        .extend((0..3).map(|_| Fail::Engine("엔진 종료".into())));
    rig.hello().await;
    rig.order(true, false).await;
    for _ in 0..3 {
        rig.listen(1, 0.0).await;
        rig.release();
        rig.note(|n| *n == Note::Unload).await;
    }
    rig.listen(2, 0.0).await;
    let first = rig
        .queue()
        .works
        .into_iter()
        .find(|work| work.video == v(1))
        .unwrap();
    assert!(first.problem.is_some());
    assert!(
        !rig.store
            .work(&v(1))
            .iter()
            .any(|r| matches!(r, Record::Listen { .. }))
    );
    let history = rig.log.all();
    assert_eq!(
        history
            .iter()
            .filter(|n| **n == Note::Listen(v(1), 0.0))
            .count(),
        3
    );
    assert_eq!(
        history
            .iter()
            .filter(|n| **n == Note::Load(Kind::Listen))
            .count(),
        4
    );
    rig.release();
    rig.finish(2).await;
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn pc_problem_stops_every_film_until_resume() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.boxes
        .failures
        .lock()
        .unwrap()
        .push_back(Fail::ThisPc("디스크가 빠짐".into()));
    rig.hello().await;
    rig.order(true, false).await;
    rig.listen(1, 0.0).await;
    rig.release();
    assert_eq!(
        rig.stopped().await,
        contract::Stop::Pc("디스크가 빠짐".into())
    );
    rig.note(|n| *n == Note::Unload).await;
    assert!(rig.queue().paused);
    assert_eq!(rig.queue().works.len(), 2);
    assert_eq!(
        rig.log
            .all()
            .iter()
            .filter(|n| matches!(n, Note::Listen(..)))
            .count(),
        1
    );
    assert!(rig.media.written.lock().unwrap().is_empty());
    rig.ask(Ask::Resume(Scope::All)).await;
    rig.listen(1, 0.0).await;
    rig.release();
    rig.finish(1).await;
    rig.ask(Ask::Cancel(Scope::Video(v(2)))).await;
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn goes_on_by_itself_when_the_disk_is_back() {
    let mut rig = Rig::new(queued(vec![work(1, vec![Kind::Listen])]), vec![]);
    *rig.media.gone.lock().unwrap() = true;
    rig.hello().await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(rig.boxes.log.all().is_empty());
    assert!(!rig.queue().paused);
    *rig.media.gone.lock().unwrap() = false;
    rig.listen(1, 0.0).await;
    rig.release();
    rig.finish(1).await;
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn both_subtitles_are_written_once_even_after_publish_then_restart() {
    let queue = queued(vec![work(1, vec![Kind::Listen, Kind::Translate])]);
    let mut rig = Rig::new(queue.clone(), vec![]);
    rig.hello().await;
    rig.finish(1).await;
    rig.note(|n| *n == Note::Unload).await;
    let history = rig.log.all();
    let records = history
        .iter()
        .filter_map(|note| match note {
            Note::Saved(video, record) if *video == v(1) => Some(record.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    for published in [Kind::Listen, Kind::Translate] {
        assert!(records.contains(&Record::Published {
            published,
            to: "ko".into()
        }));
    }
    for language in ["ja", "ko"] {
        assert_eq!(history.iter().filter(|note| matches!(note,
            Note::Written(video, lang, lines) if *video == v(1) && lang == language && lines.len() == 3)).count(), 1);
    }
    // 게시 사실은 저장됐지만 대기열과 work를 지우기 전에 꺼진 상태.
    rig.store.state.lock().unwrap().1 = queue;
    rig.store.records.lock().unwrap().insert(v(1), records);
    rig.restart().await;
    rig.note(|n| *n == Note::Finished(v(1))).await;
    assert!(rig.queue().works.is_empty());
    assert!(rig.store.work(&v(1)).is_empty());
    assert_eq!(
        rig.log
            .all()
            .iter()
            .filter(|n| matches!(n, Note::Written(..)))
            .count(),
        2
    );
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn an_order_fetches_the_missing_model_and_starts_when_ready() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    *rig.boxes.missing.lock().unwrap() = true;
    rig.hello().await;
    let answer = rig.answer(rig::order(true, false)).await;
    assert_eq!(answer, Ok(contract::Answer::Fetching(10)));
    rig.note(|n| *n == Note::Download).await;
    // 그만둔 뒤에 같은 것을 다시 시키면 다시 받는다.
    rig.ask(Ask::StopDownload).await;
    let answer = rig.answer(rig::order(true, false)).await;
    assert_eq!(answer, Ok(contract::Answer::Fetching(10)));
    rig.note(|n| *n == Note::Download).await;
    assert!(!rig.queue().paused);
    assert!(!rig.log.all().iter().any(|n| matches!(n, Note::Open(_))));
    rig.release();
    rig.listen(1, 0.0).await;
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn restart_continues_downloading_without_a_screen_request() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    *rig.boxes.missing.lock().unwrap() = true;
    rig.hello().await;
    rig.ask(Ask::Download(vec!["듣기".into()])).await;
    rig.note(|n| *n == Note::Download).await;
    rig.restart().await;
    rig.note(|n| *n == Note::Download).await;
    rig.ask(Ask::StopDownload).await;
    assert!(rig.store.load().unwrap().0.fetching.is_empty());
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn films_behind_one_waiting_for_a_model_wait_too() {
    let works = vec![work(1, vec![Kind::Listen]), work(2, vec![Kind::Translate])];
    let mut rig = Rig::new(queued(works), vec![]);
    *rig.boxes.missing.lock().unwrap() = true;
    rig.hello().await;
    let states: Vec<_> = rig
        .overview()
        .await
        .works
        .into_iter()
        .map(|w| w.state)
        .collect();
    assert_eq!(states, vec![contract::State::WaitingModel; 2]);
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn an_added_model_is_chosen_and_downloaded() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.ask(Ask::AddModel("maker/name".into())).await;
    rig.note(|n| *n == Note::Download).await;
    let settings = rig.store.load().unwrap().0;
    assert_eq!(settings.translate, "own-1");
    assert_eq!(settings.fetching, ["own-1"]);
    rig.stop().await;
}
