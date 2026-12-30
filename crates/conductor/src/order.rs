//! 시키기: 영상과 옆의 자막을 다른 스레드에서 찾고, 그 결과로 일 목록을 고친다.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use contract::{AUTO, Answer, Kind, Models, Target, Video};
use ports::{Batch, Boxes, Found, Media, Record, Store, Work};

use crate::State;

#[derive(Clone)]
pub(crate) struct Order {
    pub targets: Vec<Target>,
    pub todo: Vec<Kind>,
    pub redo: bool,
    pub from: String,
    pub to: String,
    /// 번역을 시켰다. 영상의 말과 같아 `todo` 에서 빠져도 남는다.
    pub translate: bool,
}

impl State {
    /// 훑기 전에 답할 수 있는 까닭. 할 일이 아닌 것은 `order` 에서 뺀다.
    pub fn check_order<B: Boxes>(&self, order: &mut Order, boxes: &B) -> Result<(), String> {
        if let Some(why) = &self.models.unfit {
            return Err(why.clone());
        }
        if order.todo.is_empty() {
            return Err("할 일을 골라 주세요".into());
        }
        order.translate = order.todo.contains(&Kind::Translate);
        if order.from == order.to {
            order.todo.retain(|kind| *kind != Kind::Translate);
            if order.todo.is_empty() {
                return Err("영상의 말과 번역할 말이 같습니다".into());
            }
        }
        for kind in &order.todo {
            let known = boxes.languages(*kind).contains(&order.from);
            match kind {
                Kind::Listen if !known => {
                    return Err("고른 전사 AI는 그 말을 알아듣지 못합니다".into());
                }
                Kind::Translate if !known => {
                    return Err("지금 고른 번역 AI는 이 영상의 말을 모릅니다. 지시를 따르는 번역으로 바꾸고 다시 시도하세요".into());
                }
                Kind::Translate if !boxes.targets().contains(&order.to) => {
                    return Err("이 말은 번역할 수 없습니다".into());
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// 영상을 다 찾았다: 목록에 넣고, 없는 모델을 받기 시작한다.
    /// `models` 는 찾는 김에 본 것이라 바로 앞에서 바꾼 모델도 들어 있다.
    pub fn ordered<B: Boxes>(
        &mut self,
        order: Order,
        found: Result<Vec<Found>, String>,
        models: Models,
        store: &impl Store,
        boxes: Arc<B>,
    ) -> Result<Answer, String> {
        self.take(models);
        let note = self.order(order, found?, store)?;
        let fetching = self.fetch_lacking(store, boxes)?;
        Ok(match (note, fetching) {
            (Some(note), _) => Answer::Note(note),
            (None, Some(bytes)) => Answer::Fetching(bytes),
            (None, None) => Answer::Done,
        })
    }

    fn order(
        &mut self,
        order: Order,
        found: Vec<Found>,
        store: &impl Store,
    ) -> Result<Option<String>, String> {
        let Order {
            targets,
            todo,
            redo,
            from,
            to,
            translate,
        } = order;
        let batch = self
            .queue
            .batches
            .iter()
            .map(|batch| batch.id)
            .max()
            .unwrap_or(0)
            + 1;
        let queued: HashMap<Video, usize> = self
            .queue
            .works
            .iter()
            .enumerate()
            .map(|(index, work)| (work.video.clone(), index))
            .collect();
        let mut seen = HashSet::new();
        let mut added = 0;
        let mut changed = false;
        // 이미 걸려 있고 모델을 기다리는 것을 다시 시키면 받기가 다시 시작된다.
        let mut waiting = false;
        let mut emptied = Vec::new();
        // 빼놓은 영상들이 번역하고 있는 말
        let mut skipped = Vec::new();
        for Found {
            video,
            source,
            translated,
        } in found
        {
            if !seen.insert(video.clone()) {
                continue;
            }
            // 받아 적기만 시켰으면 말을 모르는 자막은 원어로 치지 않는다.
            let source = source && (translate || from != AUTO);
            let existing = queued.get(&video).copied();
            let done = if todo.contains(&Kind::Translate) {
                translated
            } else {
                source
            };
            // 다 만들고 알림만 남은 영상도 된 것으로 친다.
            let finished = existing.is_some_and(|index| self.queue.works[index].finished);
            if (existing.is_none() || finished) && !redo && done {
                continue;
            }
            // 걸려 있는 번역이 끝나야 다른 말로 시킬 수 있다.
            if translate
                && let Some(work) = existing.map(|index| &self.queue.works[index])
                && !work.finished
                && work.todo.contains(&Kind::Translate)
                && work.to != to
            {
                skipped.push(work.to.clone());
                continue;
            }
            if redo {
                store
                    .finish(&video)
                    .inspect_err(|reason| self.pc(reason.clone()))?;
                self.forget(&video);
            }
            // 옆에 원어 자막이 있으면 듣지 않는다. "다시"로 시킨 듣기만 듣는다.
            let redoing = existing.is_some_and(|index| {
                let work = &self.queue.works[index];
                work.redo && work.todo.contains(&Kind::Listen)
            });
            // "자동"으로 다시 시켜도 들어 안 말로 듣던 일은 마저 듣는다. 옆의 자막은 그 말의 것이 아니다.
            let listening = from == AUTO
                && existing.is_some_and(|index| {
                    let work = &self.queue.works[index];
                    work.from != AUTO && work.todo.contains(&Kind::Listen)
                });
            let skip = source && !redo && !redoing && !listening;
            let mut todo = todo.clone();
            if skip {
                todo.retain(|kind| *kind != Kind::Listen);
            }
            let Some(index) = existing else {
                // 취소한 것을 "자동"으로 다시 시키면 알아냈던 말로 하던 곳부터 한다.
                let mut known = from.clone();
                if from == AUTO && !redo {
                    let kept = store.work(&video);
                    let heard = kept
                        .iter()
                        .any(|r| matches!(r, Record::Listened { listened: true, .. }));
                    if let Some(Record::Head {
                        from, auto: true, ..
                    }) = kept.first()
                        && (todo.contains(&Kind::Listen) || heard)
                    {
                        known = from.clone();
                    }
                }
                self.queue.made.retain(|made| made != &video);
                self.queue.works.push(Work {
                    video,
                    batch,
                    todo,
                    auto: from == AUTO,
                    from: known,
                    to: to.clone(),
                    redo,
                    paused: false,
                    problem: None,
                    finished: false,
                });
                added += 1;
                continue;
            };
            let facts = self.facts.get(&video);
            let listened = facts.is_some_and(|facts| facts.listened);
            // 우리가 쓴 자막이면 이미 들은 것이니 걸린 일은 그대로 둔다.
            let ours = facts.is_some_and(|facts| facts.published.contains(&Kind::Listen));
            let unlisten = skip && !ours;
            let work = &mut self.queue.works[index];
            let before = work.clone();
            let stops_listening = unlisten && work.todo.contains(&Kind::Listen) && !listened;
            if unlisten {
                work.todo.retain(|kind| *kind != Kind::Listen);
            }
            for kind in &todo {
                if !work.todo.contains(kind) {
                    work.todo.push(*kind);
                }
            }
            // 이미 아는 말은 "자동"으로 다시 시켜도 그대로다.
            if redo || from != AUTO {
                work.from = from.clone();
                work.auto = from == AUTO;
            }
            // "전사만"으로 다시 시키면 걸려 있는 번역할 말은 그대로다.
            if translate {
                work.to = to.clone();
            }
            work.redo |= redo;
            work.paused = false;
            work.problem = None;
            work.finished = false;
            changed |= redo || *work != before;
            // 옆의 자막을 옮기던 "자동" 일에 듣기를 더하면 읽어 둔 것을 버리고 듣는다.
            let relisten = work.from == AUTO
                && !before.todo.contains(&Kind::Listen)
                && work.todo.contains(&Kind::Listen);
            let restart = work.from != before.from || stops_listening || relisten;
            let retargeted = work.to != before.to;
            if relisten {
                store
                    .finish(&video)
                    .inspect_err(|reason| self.pc(reason.clone()))?;
            }
            let work = &self.queue.works[index];
            waiting |= [Kind::Listen, Kind::Translate]
                .into_iter()
                .any(|kind| self.needs(work, kind) && self.lacks(kind));
            if work.todo.is_empty() {
                emptied.push(video.clone());
            }
            if restart {
                self.forget(&video);
            } else if let Some(facts) = self.facts.get_mut(&video) {
                facts.failures = 0;
                // 번역할 말이 바뀌면 옮겨 둔 것은 버린다. 들은 줄은 둔다.
                if retargeted {
                    facts.translated.fill(None);
                    facts.published.retain(|kind| *kind == Kind::Listen);
                }
            }
        }
        for video in emptied {
            self.remove(&video, true);
        }
        if added > 0 {
            self.queue.batches.push(Batch {
                id: batch,
                name: self.batch_name(&targets),
                total: added,
            });
        } else if !changed && !waiting && skipped.is_empty() {
            return Err("새로 할 영상이 없습니다".into());
        }
        self.save_queue(store)?;
        Ok(skipped.first().map(|other| {
            let name = if other == "en" { "영어" } else { "한국어" };
            format!(
                "{}편은 아직 {name}로 번역하는 중이라 뺐습니다",
                skipped.len()
            )
        }))
    }

    /// 들어 보고 안 말을 적는다. 그다음은 그 말로 시킨 것과 같다.
    pub fn heard<S: Store, M: Media>(&mut self, video: &Video, from: String, store: &S, media: &M) {
        let Some(work) = self.queue.works.iter_mut().find(|w| &w.video == video) else {
            return;
        };
        if !work.redo && media.is_done(video, Kind::Listen, &from) {
            work.todo.retain(|kind| *kind != Kind::Listen);
        }
        work.from = from;
        self.facts.remove(video);
        let _ = self.save_queue(store);
    }

    /// 읽어 둔 것을 잊고, 하던 것이면 끊는다.
    fn forget(&mut self, video: &Video) {
        self.facts.remove(video);
        // 새 번호를 받는다. 옛 번호의 소리는 버려진다.
        self.ids.remove(video);
        self.abort_work(video);
    }

    /// 시킨 폴더의 이름. 영상을 골랐으면 그 영상이 든 폴더의 이름.
    fn batch_name(&self, targets: &[Target]) -> String {
        let (id, inside) = match targets.first() {
            Some(Target::Folder(id, inside)) => (*id, inside.as_str()),
            Some(Target::Video(Video(id, path))) => {
                (*id, path.rsplit_once('/').map_or("", |(folder, _)| folder))
            }
            None => return String::new(),
        };
        let folder = self.settings.folders.iter().find(|f| f.id == id);
        let path = if inside.is_empty() {
            folder.map_or("", |f| f.path.as_str())
        } else {
            inside
        };
        let last = path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next();
        last.unwrap_or(path).to_owned()
    }
}
