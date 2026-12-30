//! 그래픽카드 빌리고 빌려주기

use super::*;
use contract::{Answer, Helper, HelperState, Pcm};

#[tokio::test(start_paused = true)]
async fn two_pcs_share_two_films_and_nothing_is_lost_when_one_goes_away() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.boxes.helpers.lock().unwrap().push(Helper {
        id: "b".into(),
        name: "다른 방".into(),
        state: HelperState::Ready,
        now: None,
        why: None,
        listen_languages: vec!["auto".into(), "ja".into()],
    });
    // 말을 알아보느라 소리를 끝까지 읽어 둔 채 넘어가도 된다
    rig.ask(Ask::Order {
        targets: vec![Target::Folder(1, String::new())],
        todo: vec![Kind::Listen],
        redo: false,
        from: contract::AUTO.into(),
        to: None,
    })
    .await;
    let listening = |n: &Note| matches!(n, Note::Listen(..) | Note::Far(..));
    let both = [rig.note(listening).await, rig.note(listening).await];
    assert!(both.contains(&Note::Listen(v(1), 0.0)));
    assert!(both.contains(&Note::Far(v(2), 0.0)));
    rig.boxes.far.add_permits(1);
    rig.note(|n| *n == Note::Far(v(2), 1.0)).await;

    rig.boxes.helpers.lock().unwrap()[0].state = HelperState::Disconnected;
    let away = Fail::Away;
    rig.boxes.failures.lock().unwrap().push_back(away);
    rig.boxes.far.add_permits(1);
    rig.release();
    rig.finish(1).await;
    // 도와주던 편은 저장한 곳부터, 읽어 둔 소리로 마저 한다
    rig.listen(2, 1.0).await;
    rig.release();
    rig.finish(2).await;
    assert!(rig.queue().works.is_empty());
    let written = rig.media.written.lock().unwrap();
    let lines: Vec<_> = (0..3).map(|index| line(2, index)).collect();
    assert_eq!(written.get(&(v(2), "ja".into())), Some(&lines));
    let log = rig.log.all();
    let opened = log.iter().filter(|n| **n == Note::Open(v(2)));
    assert_eq!(opened.count(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_pc_lends_its_card_only_while_it_has_nothing_of_its_own() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    let hear = |film| Ask::Hear {
        from: "ja".into(),
        sound: vec![(0, Pcm(vec![film]))],
    };
    let heard = |film| Ok(Answer::Texts(vec![format!("{film}:0")]));
    let first = rig.send(hear(5));
    rig.listen(5, 0.0).await;
    rig.release();
    assert_eq!(rig.reply(first).await, heard(5));
    // 말을 알아볼 때는 조각의 시각도 건너온다
    let late = Ask::Spoken(vec![(130, Pcm(vec![5]))]);
    let english = Answer::Spoken(Some("en".into()));
    assert_eq!(rig.answer(late).await, Ok(english));
    // 곧 또 물을 수 있어 2분은 상자를 둔다
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(!rig.log.all().contains(&Note::Unload));
    tokio::time::sleep(Duration::from_secs(61)).await;
    rig.note(|n| *n == Note::Unload).await;

    let second = rig.send(hear(6));
    rig.listen(6, 0.0).await;
    rig.order(false, false).await;
    assert_eq!(rig.answer(hear(7)).await, Err("바쁨".into()));
    // 돌던 것은 끝내고 그다음이 제 일이다
    rig.release();
    assert_eq!(rig.reply(second).await, heard(6));
    rig.listen(1, 0.0).await;
    rig.release();
    rig.finish(1).await;
    rig.note(|n| *n == Note::Unload).await;
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn a_one_language_pc_takes_the_films_it_can_and_they_leave_the_list() {
    let auto = |id| Work {
        from: contract::AUTO.into(),
        auto: true,
        ..work(id, vec![Kind::Listen])
    };
    let films = vec![auto(1), auto(2), work(3, vec![Kind::Listen])];
    let mut rig = Rig::new(queued(films), vec![]);
    rig.boxes.helpers.lock().unwrap().push(Helper {
        id: "b".into(),
        name: "다른 방".into(),
        state: HelperState::Ready,
        now: None,
        why: None,
        listen_languages: vec!["ja".into()],
    });
    rig.hello().await;
    rig.boxes.far.add_permits(3);
    // 이 PC 가 첫 편을 하는 동안에도 다 한 편은 목록에서 빠진다
    rig.note(|n| *n == Note::Finished(v(3))).await;
    let left: Vec<_> = rig.queue().works.into_iter().map(|w| w.video).collect();
    assert_eq!(left, [v(1), v(2)]);
    let far = |n: &Note| matches!(n, Note::Far(video, _) if *video != v(3));
    assert!(!rig.log.all().iter().any(far));
}

#[tokio::test(start_paused = true)]
async fn a_faster_pc_with_nothing_left_takes_over_the_film_of_a_slower_one() {
    let films = vec![work(1, vec![Kind::Listen]), work(2, vec![Kind::Listen])];
    let mut rig = Rig::new(queued(films), vec![]);
    rig.boxes.helpers.lock().unwrap().push(Helper {
        id: "b".into(),
        name: "다른 방".into(),
        state: HelperState::Ready,
        now: None,
        why: None,
        listen_languages: vec!["ja".into()],
    });
    rig.hello().await;
    rig.boxes.far.add_permits(1);
    rig.note(|n| *n == Note::Far(v(2), 1.0)).await;
    rig.boxes.gate.add_permits(1);
    rig.note(|n| *n == Note::Listen(v(1), 1.0)).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    rig.boxes.gate.add_permits(1);
    rig.note(|n| *n == Note::Listen(v(1), 2.0)).await;
    tokio::time::sleep(Duration::from_secs(9)).await;
    rig.boxes.far.add_permits(1);
    rig.note(|n| *n == Note::Far(v(2), 2.0)).await;
    rig.boxes.gate.add_permits(1);
    rig.finish(1).await;
    // 도와주던 PC 가 한 곳까지는 두고, 그 뒤를 이 PC 가 한다
    rig.listen(2, 2.0).await;
    rig.boxes.gate.add_permits(1);
    rig.finish(2).await;
    let written = rig.media.written.lock().unwrap();
    let lines: Vec<_> = (0..3).map(|index| line(2, index)).collect();
    assert_eq!(written.get(&(v(2), "ja".into())), Some(&lines));
}

#[tokio::test(start_paused = true)]
async fn a_film_another_pc_went_on_with_is_not_heard_twice() {
    let films = vec![work(1, vec![Kind::Listen]), work(2, vec![Kind::Translate])];
    let mut rig = Rig::new(queued(films), vec![]);
    let source = (v(2), "ja".to_owned());
    rig.media
        .written
        .lock()
        .unwrap()
        .insert(source, vec![line(2, 0)]);
    rig.hello().await;
    rig.listen(1, 0.0).await;
    rig.ask(Ask::First(Scope::Video(v(2)))).await;
    rig.release();
    rig.note(|n| matches!(n, Note::Translate(_))).await;
    // 이 PC 가 2편을 옮기는 동안 돕는 PC 가 1편을 한 조각 듣고 사라진다
    rig.boxes.helpers.lock().unwrap().push(Helper {
        id: "b".into(),
        name: "다른 방".into(),
        state: HelperState::Ready,
        now: None,
        why: None,
        listen_languages: vec!["ja".into()],
    });
    rig.boxes.far.add_permits(1);
    rig.note(|n| *n == Note::Far(v(1), 2.0)).await;
    rig.boxes.failures.lock().unwrap().push_back(Fail::Away);
    rig.boxes.far.add_permits(1);
    rig.boxes.helpers.lock().unwrap()[0].state = HelperState::Disconnected;
    tokio::time::sleep(Duration::from_secs(1)).await;
    rig.release();
    rig.listen(1, 2.0).await;
}

#[tokio::test(start_paused = true)]
async fn a_helper_that_fails_does_not_take_the_film_again() {
    let films = vec![work(1, vec![Kind::Listen]), work(2, vec![Kind::Listen])];
    let mut rig = Rig::new(queued(films), vec![]);
    rig.boxes.helpers.lock().unwrap().push(Helper {
        id: "b".into(),
        name: "다른 방".into(),
        state: HelperState::Ready,
        now: None,
        why: None,
        listen_languages: vec!["ja".into()],
    });
    rig.hello().await;
    rig.boxes.far.add_permits(1);
    rig.note(|n| *n == Note::Far(v(2), 1.0)).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    rig.boxes.far.add_permits(2);
    rig.note(|n| *n == Note::Finished(v(2))).await;
    for _ in 0..2 {
        tokio::time::sleep(Duration::from_secs(9)).await;
        rig.release();
    }
    let again = |n: &Note| matches!(n, Note::Far(video, _) if *video == v(1));
    rig.note(again).await;
    rig.boxes.failures.lock().unwrap().push_back(Fail::Away);
    rig.boxes.far.add_permits(1);
    rig.note(|n| matches!(n, Note::Listen(..))).await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(rig.log.all().into_iter().filter(again).count(), 1);
}
