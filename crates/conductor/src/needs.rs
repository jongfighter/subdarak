use std::collections::HashMap;

use chooser::{Candidate, Need};
use contract::{Kind, Video};
use ports::{Fail, Holes, Line, Media, Record, Store, Work};

use crate::{State, holes};

/// 만든 영상은 이만큼만 기억한다.
const MADE: usize = 20;

#[derive(Default)]
pub(crate) struct Facts {
    pub lines: Vec<Line>,
    pub translated: Vec<Option<String>>,
    pub listened: bool,
    pub holes: Option<Holes>,
    pub second: f64,
    pub published: Vec<Kind>,
    pub length: Option<f64>,
    pub measured: HashMap<Kind, (f64, f64)>,
    pub failures: u8,
}

impl Facts {
    /// `target` 은 그 일의 번역할 말. 다른 말로 옮긴 기록은 지나친다.
    pub fn record(&mut self, record: &Record, target: &str) {
        match record {
            Record::Listen { listen, lines } => {
                self.second = *listen;
                self.lines.extend(lines.clone());
                self.translated.resize(self.lines.len(), None);
            }
            Record::Listened { listened, holes } => {
                self.listened = *listened;
                self.holes = holes.clone();
            }
            Record::Translate {
                translate,
                lines,
                to,
            } if to == target => {
                self.translated.resize(self.lines.len(), None);
                for (offset, line) in lines.iter().enumerate() {
                    if let Some(slot) = self.translated.get_mut(translate + offset) {
                        *slot = Some(line.clone());
                    }
                }
            }
            Record::Published { published, to } => {
                let ours = *published == Kind::Listen || to == target;
                if ours && !self.published.contains(published) {
                    self.published.push(*published);
                }
            }
            Record::Translate { .. } | Record::Head { .. } => {}
        }
    }

    pub fn next(&self, work: &Work) -> Option<Need> {
        if work.todo.contains(&Kind::Listen) {
            if !self.listened {
                return Some(Need::Run(chooser::Kind::Listen));
            }
            if !self.published.contains(&Kind::Listen) {
                return Some(Need::Publish(chooser::Kind::Listen));
            }
        }
        // 번역할 말이 영상의 말이면 옮기지 않는다.
        if work.todo.contains(&Kind::Translate) && work.from != work.to {
            if !self.listened {
                return Some(Need::ReadSource);
            }
            if self.translated.iter().any(Option::is_none) {
                return Some(Need::Run(chooser::Kind::Translate));
            }
            if !self.published.contains(&Kind::Translate) {
                return Some(Need::Publish(chooser::Kind::Translate));
            }
        }
        None
    }

    /// 듣기는 소리의 초, 옮기기는 줄 수
    pub fn size(&self, kind: Kind) -> f64 {
        match kind {
            Kind::Listen => self.length.unwrap_or(0.0),
            Kind::Translate => self.lines.len() as f64,
        }
    }

    pub fn fraction(&self, kind: Kind) -> f64 {
        match kind {
            Kind::Listen => self.length.map_or(0.0, |length| {
                if length > 0.0 {
                    self.second / length
                } else {
                    0.0
                }
            }),
            Kind::Translate => {
                if self.lines.is_empty() {
                    return 0.0;
                }
                self.translated.iter().filter(|line| line.is_some()).count() as f64
                    / self.lines.len() as f64
            }
        }
        .clamp(0.0, 1.0)
    }
}

impl State {
    /// 다 한 영상을 목록에서 치우고 만든 것에 올린다.
    /// 못 읽은 곳이나 못 옮긴 줄이 있으면 알리는 말과 함께 남긴다.
    pub fn conclude(&mut self, video: &Video) {
        let facts = self.facts.get(video);
        let why = facts.and_then(|facts| {
            let sound = facts.holes.as_ref().and_then(holes::sentence);
            // 번역 자막을 쓴 때만 센다.
            let text = (facts.published.contains(&Kind::Translate))
                .then(|| holes::untranslated(&facts.lines, &facts.translated))
                .flatten();
            let why: Vec<_> = [sound, text].into_iter().flatten().collect();
            (!why.is_empty()).then(|| why.join("\n"))
        });
        // 들어 보니 자막이 이미 있던 영상은 만든 것이 없다.
        let made = facts.is_some_and(|facts| !facts.published.is_empty());
        if let Some(why) = why {
            if let Some(left) = self.queue.works.iter_mut().find(|w| &w.video == video) {
                left.problem = Some(why);
                left.finished = true;
            }
            self.facts.remove(video);
        } else {
            if made {
                self.queue.made.retain(|old| old != video);
                self.queue.made.insert(0, video.clone());
                self.queue.made.truncate(MADE);
            }
            self.remove(video, false);
            self.retired.push(video.clone());
        }
    }

    /// `skip` 을 빼고, `own` 이 있으면 그것부터 보아 맨 앞의 할 수 있는 일 하나.
    /// `peek` 은 다음에 할 것을 미리 보는 것이다.
    pub fn candidates<S: Store, M: Media>(
        &mut self,
        store: &S,
        media: &M,
        own: Option<&Video>,
        skip: &[Video],
        peek: bool,
    ) -> Vec<Candidate> {
        if self.stop.is_some() || self.look.unknown {
            return Vec::new();
        }
        let mut works = self.queue.works.clone();
        works.sort_by_key(|work| Some(&work.video) != own);
        let mut candidates = Vec::new();
        let mut changed = false;
        // 첫 후보까지만 읽는다. 뒤의 work 파일은 차례가 올 때 연다.
        for work in works {
            if work.paused || work.problem.is_some() || skip.contains(&work.video) {
                continue;
            }
            if !self.facts.contains_key(&work.video) {
                match restore(store, media, &work) {
                    Ok(facts) => {
                        self.facts.insert(work.video.clone(), facts);
                    }
                    // 미리 볼 때의 문제는 제 차례에 알린다.
                    Err(_) if peek => break,
                    Err(fail) => {
                        self.fail(Some(&work.video), fail);
                        changed = true;
                        if self.stop.is_some() {
                            break;
                        }
                        continue;
                    }
                }
            }
            let facts = &self.facts[&work.video];
            if let Some(need) = facts.next(&work) {
                if self.waiting_model(&work) {
                    break;
                }
                let id = self.work_id(&work.video);
                candidates.push(Candidate { work: id, need });
                break;
            }
            self.conclude(&work.video);
            changed = true;
        }
        if changed {
            let _ = self.save_queue(store);
        }
        candidates
    }
}

fn restore<S: Store, M: Media>(store: &S, media: &M, work: &Work) -> Result<Facts, Fail> {
    let size = media.size(&work.video)?;
    let records = store.work(&work.video);
    let matches = matches!(records.first(), Some(Record::Head { video, size: old_size, from, .. })
        if video == &work.video && *old_size == size && from == &work.from);
    let mut facts = Facts::default();
    if matches {
        for record in records.iter().skip(1) {
            // 지워진 자막은 다시 쓴다.
            if let Record::Published { published, .. } = record {
                let written = match published {
                    Kind::Listen => work.from.as_str(),
                    Kind::Translate => work.to.as_str(),
                };
                if !media.is_done(&work.video, *published, written) {
                    continue;
                }
            }
            facts.record(record, &work.to);
        }
    }
    // 듣지 않는 일의 원어는 옆의 자막에서 온다. 듣다 만 것은 버린다.
    if !matches || (!facts.listened && !work.todo.contains(&Kind::Listen)) {
        if !records.is_empty() {
            store.finish(&work.video).map_err(Fail::ThisPc)?;
        }
        store
            .append(
                &work.video,
                &Record::Head {
                    video: work.video.clone(),
                    size,
                    from: work.from.clone(),
                    auto: work.auto,
                },
            )
            .map_err(Fail::ThisPc)?;
        facts = Facts::default();
    }
    Ok(facts)
}

pub(crate) fn kind(kind: chooser::Kind) -> Kind {
    match kind {
        chooser::Kind::Listen => Kind::Listen,
        chooser::Kind::Translate => Kind::Translate,
    }
}

pub(crate) fn video_for(state: &State, id: chooser::Work) -> Option<Video> {
    state
        .ids
        .iter()
        .find_map(|(video, value)| (*value == id).then(|| video.clone()))
}
