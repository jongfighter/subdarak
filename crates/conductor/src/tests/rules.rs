//! 옆의 자막과 번역할 말에 따라 하는 일

use super::rig::order;
use super::*;
use contract::{Answer, Change};

#[tokio::test(start_paused = true)]
async fn a_source_subtitle_is_not_listened_over_when_ordered_twice() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    let theirs = vec![line(1, 7)];
    let source = (v(1), "ja".to_owned());
    rig.media
        .written
        .lock()
        .unwrap()
        .insert(source.clone(), theirs.clone());
    rig.hello().await;
    rig.order(false, true).await;
    rig.note(|n| matches!(n, Note::Translate(_))).await;
    assert!(rig.answer(order(false, true)).await.is_err());
    rig.release();
    rig.finish(1).await;
    assert!(!rig.log.all().iter().any(|n| matches!(n, Note::Open(_))));
    assert_eq!(rig.media.written.lock().unwrap()[&source], theirs);
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn a_film_still_to_be_translated_is_left_out_of_another_language() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.order(false, true).await;
    // 설정은 화면에 처음 보이는 값일 뿐이다.
    rig.ask(Ask::Set(Change::Language("en".into()))).await;
    let mut folder = order(true, true);
    if let Ask::Order { to, .. } = &mut folder {
        *to = Some("en".into());
    }
    let why = "1편은 아직 한국어로 번역하는 중이라 뺐습니다";
    assert_eq!(rig.answer(folder).await, Ok(Answer::Note(why.into())));
    rig.finish(1).await;
    rig.finish(2).await;
    let written = rig.media.written.lock().unwrap().clone();
    for (id, to, other) in [(1, "ko", "en"), (2, "en", "ko")] {
        assert!(written.contains_key(&(v(id), to.to_owned())));
        assert!(!written.contains_key(&(v(id), other.to_owned())));
    }
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn two_films_get_the_subtitle_each_was_ordered_into() {
    let both = vec![Kind::Listen, Kind::Translate];
    let mut queue = queued(vec![work(1, both.clone()), work(2, both)]);
    // 빈 글은 설정의 말(한국어)이 된다.
    queue.works[0].to.clear();
    queue.works[1].to = "en".into();
    let mut rig = Rig::new(queue, vec![]);
    rig.hello().await;
    rig.finish(1).await;
    rig.finish(2).await;
    let written = rig.media.written.lock().unwrap().clone();
    for (id, to, other) in [(1, "ko", "en"), (2, "en", "ko")] {
        assert_eq!(written[&(v(id), to.to_owned())].len(), 3);
        assert!(!written.contains_key(&(v(id), other.to_owned())));
    }
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn a_source_subtitle_without_text_is_that_films_problem() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.media
        .written
        .lock()
        .unwrap()
        .insert((v(1), "ja".into()), Vec::new());
    rig.hello().await;
    rig.order(false, true).await;
    assert_eq!(rig.problem().await, "원어 자막을 읽을 수 없습니다");
    assert!(!rig.queue().paused);
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn ordering_what_is_already_done_says_so() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    for video in [v(1), v(2)] {
        rig.media
            .written
            .lock()
            .unwrap()
            .insert((video, "ja".into()), vec![line(1, 0)]);
    }
    rig.hello().await;
    assert_eq!(
        rig.answer(order(true, false)).await,
        Err("새로 할 영상이 없습니다".into())
    );
    assert!(rig.queue().works.is_empty());
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn a_film_with_holes_stays_with_its_subtitles_until_taken_off() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    *rig.media.holes.lock().unwrap() = vec![(300.0, 120.0)];
    rig.hello().await;
    rig.order(false, false).await;
    for second in 0..3 {
        rig.listen(1, f64::from(second)).await;
        rig.release();
    }
    let why = "자막은 만들었습니다. 소리가 없거나 깨져 2분은 비어 있습니다 (5분)";
    assert_eq!(rig.problem().await, why);
    assert!(
        rig.media
            .written
            .lock()
            .unwrap()
            .contains_key(&(v(1), "ja".into()))
    );

    // 지운 자막은 재주문하면 다시 쓴다.
    rig.media.written.lock().unwrap().clear();
    while rig.notes.try_recv().is_ok() {}
    rig.order(false, false).await;
    rig.note(|note| matches!(note, Note::Written(..))).await;
    assert_eq!(rig.problem().await, why);
    assert!(
        rig.media
            .written
            .lock()
            .unwrap()
            .contains_key(&(v(1), "ja".into()))
    );

    rig.restart().await;
    let mut overview = rig.overview().await;
    assert_eq!(overview.batches[0].left, 0);
    assert_eq!(overview.batches[0].can, [contract::Button::Cancel]);
    let film = overview.works.remove(0);
    assert_eq!(film.state, contract::State::Problem(why.into()));
    assert_eq!(film.can, [contract::Button::Skip]);
    assert_eq!(film.done, [Kind::Listen]);
    rig.ask(Ask::Retry(v(1))).await;
    assert!(rig.answer(order(false, false)).await.is_err());
    assert_eq!(rig.queue().works[0].problem.as_deref(), Some(why));

    rig.ask(Ask::Skip(v(1))).await;
    assert!(rig.queue().works.is_empty());
    assert!(rig.store.work(&v(1)).is_empty());
    // 처음 들을 때 한 번만 열었다
    let opened = rig.log.all();
    let opened = opened.iter().filter(|n| matches!(n, Note::Open(_)));
    assert_eq!(opened.count(), 1);
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn made_films_are_listed_newest_first_until_ordered_again() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.order(true, false).await;
    for (id, expected) in [(1, vec![v(1)]), (2, vec![v(2), v(1)])] {
        for second in 0..3 {
            rig.listen(id, f64::from(second)).await;
            rig.release();
        }
        assert_eq!(rig.made().await, expected);
    }
    rig.restart().await;
    assert_eq!(rig.overview().await.made, [v(2), v(1)]);
    rig.media.written.lock().unwrap().clear();
    rig.order(false, false).await;
    assert_eq!(rig.queue().made, [v(2)]);
    rig.ask(Ask::RemoveFolder { id: 1 }).await;
    assert!(rig.queue().made.is_empty());
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn lines_left_untranslated_stay_as_a_notice_with_the_holes() {
    let source: Vec<_> = (0..3).map(|index| line(1, index)).collect();
    let saved = vec![
        head(1),
        Record::Listen {
            listen: 3.0,
            lines: source,
        },
        Record::Listened {
            listened: true,
            holes: Some(ports::Holes {
                length: 600.0,
                at: vec![(300.0, 120.0)],
            }),
        },
        Record::Translate {
            translate: 0,
            lines: vec!["옮김".into(), String::new(), "옮김".into()],
            to: "ko".into(),
        },
    ];
    let film = work(1, vec![Kind::Listen, Kind::Translate]);
    let mut rig = Rig::new(queued(vec![film]), vec![(v(1), saved)]);
    rig.hello().await;
    assert_eq!(
        rig.problem().await,
        "자막은 만들었습니다. 소리가 없거나 깨져 2분은 비어 있습니다 (5분)\n\
         번역하지 못한 대사가 1줄 있습니다 (0분)"
    );
    let queue = rig.queue();
    assert!(queue.works[0].finished);
    assert!(queue.made.is_empty());
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn the_next_film_is_read_while_this_one_is_translated_and_let_go_when_paused() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.order(true, true).await;
    for second in 0..3 {
        rig.listen(1, f64::from(second)).await;
        rig.release();
    }
    rig.note(|n| matches!(n, Note::Translate(_))).await;
    let opened = |rig: &Rig| {
        let all = rig.log.all();
        all.iter().filter(|n| **n == Note::Open(v(2))).count()
    };
    assert_eq!(opened(&rig), 1);
    rig.ask(Ask::Pause(Scope::Video(v(2)))).await;
    rig.release();
    rig.finish(1).await;
    rig.note(|n| *n == Note::Unload).await;
    rig.ask(Ask::Resume(Scope::Video(v(2)))).await;
    rig.finish(2).await;
    assert_eq!(opened(&rig), 2);
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn an_automatic_language_is_found_once_and_kept() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    let automatic = || Ask::Order {
        targets: vec![Target::Video(v(1))],
        todo: vec![Kind::Listen, Kind::Translate],
        redo: false,
        from: contract::AUTO.into(),
        to: None,
    };
    rig.ask(automatic()).await;
    rig.listen(1, 0.0).await;
    rig.release();
    rig.saved(1, 1.0).await;
    let work = &rig.queue().works[0];
    assert_eq!((work.from.as_str(), work.auto), ("ja", true));
    // 한 번 더 시켜도, 껐다 켜도 들은 곳부터 한다.
    let _ = rig.answer(automatic()).await;
    rig.restart().await;
    rig.listen(1, 1.0).await;
    // 취소했다가 다시 시켜도 들은 곳부터 한다.
    rig.ask(Ask::Cancel(Scope::Video(v(1)))).await;
    rig.note(|n| *n == Note::Aborted).await;
    rig.ask(automatic()).await;
    rig.listen(1, 1.0).await;
    rig.release();
    rig.finish(1).await;
    let written: Vec<_> = rig
        .log
        .all()
        .into_iter()
        .filter_map(|note| match note {
            Note::Written(_, language, lines) => Some((language, lines.len())),
            _ => None,
        })
        .collect();
    assert_eq!(written, [("ja".into(), 3), ("ko".into(), 3)]);
}

#[tokio::test(start_paused = true)]
async fn a_film_whose_language_was_not_told_is_ordered_again_with_one() {
    let mut film = work(1, vec![Kind::Listen, Kind::Translate]);
    film.from = contract::AUTO.into();
    film.problem = Some(crate::worker::UNHEARD.into());
    let mut rig = Rig::new(queued(vec![film.clone()]), vec![]);
    rig.hello().await;
    let shown = rig.overview().await.works.remove(0);
    assert!(shown.can.contains(&contract::Button::Spoken));
    rig.ask(Ask::Order {
        targets: vec![Target::Video(v(1))],
        todo: film.todo,
        redo: false,
        from: "en".into(),
        to: Some(film.to),
    })
    .await;
    rig.listen(1, 0.0).await;
    let film = &rig.queue().works[0];
    assert_eq!((film.from.as_str(), &film.problem), ("en", &None));
    rig.stop().await;
}

#[tokio::test(start_paused = true)]
async fn a_game_takes_the_card_and_the_film_goes_on_where_it_was() {
    let mut rig = Rig::new(Queue::default(), vec![]);
    rig.hello().await;
    rig.order(false, false).await;
    rig.listen(1, 0.0).await;
    rig.release();
    rig.listen(1, 1.0).await;
    rig.game(true);
    rig.note(|n| *n == Note::Aborted).await;
    rig.note(|n| *n == Note::Unload).await;
    assert!(!rig.queue().paused);
    // "이어서"를 누르면 게임 중에도 한다
    rig.ask(Ask::Resume(Scope::All)).await;
    rig.listen(1, 1.0).await;
    rig.game(false);
    rig.game(true);
    rig.note(|n| *n == Note::Unload).await;
    // 게임이 끝나면 저절로
    rig.game(false);
    rig.listen(1, 1.0).await;
    rig.release();
    rig.finish(1).await;
    rig.stop().await;
}
