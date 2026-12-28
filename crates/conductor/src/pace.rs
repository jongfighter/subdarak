//! 줄의 빠르기: 할 일이 없어진 빠른 PC 가, 느린 PC 가 하던 영상을 넘겨받는다.

use contract::Kind;
use ports::Work;

use crate::{State, lane::Lane};

/// 이만큼은 빨라야 넘겨받는다. 비슷한 PC 끼리는 하던 PC 가 끝낸다.
const FASTER: f64 = 1.5;

impl Lane {
    /// `amount` 는 들은 소리의 초나 옮긴 줄 수
    pub fn did(&mut self, kind: Kind, amount: f64, seconds: f64) {
        let pace = self.pace.entry(kind).or_default();
        pace.0 += amount;
        pace.1 += seconds;
    }

    fn speed(&self, kind: Kind) -> Option<f64> {
        let (amount, seconds) = self.pace.get(&kind)?;
        (*seconds > 0.0).then(|| amount / seconds)
    }
}

impl State {
    /// 할 일이 없는 `n` 번 줄에, 느린 줄이 하던 영상을 넘긴다. 저장한 곳부터 이어서 한다.
    /// `at_once` 는 한 번에 옮기는 줄 수.
    pub fn take_over(&mut self, n: usize, at_once: usize) -> bool {
        // 모델을 기다리느라 못 하는 것은 할 일이 없는 것이 아니다.
        let waiting =
            |work: &Work| !work.paused && work.problem.is_none() && self.waiting_model(work);
        if self.look.unknown || self.queue.works.iter().any(waiting) {
            return false;
        }
        let slow = self.lanes.iter().enumerate().find_map(|(other, lane)| {
            let (video, kind, _) = self.doing(lane).filter(|_| other != n && !lane.abort)?;
            let work = self.queue.works.iter().find(|work| work.video == video)?;
            let can = !work.paused
                && (n == 0 || self.unheard(&self.lanes[n].hears).all(|w| w.video != video));
            let faster = self.lanes[n].speed(kind)? > lane.speed(kind)? * FASTER;
            // 지금 묻고 있는 것이 마지막이면 그 답을 기다리는 편이 빠르다.
            let left = self.facts.get(&video)?.translated.iter();
            let worth =
                kind == Kind::Listen || left.filter(|line| line.is_none()).count() > at_once;
            (can && faster && worth).then_some((other, video))
        });
        let Some((other, video)) = slow else {
            return false;
        };
        self.lanes[other].abort = true;
        self.lanes[other].video = None;
        self.lanes[n].video = Some(video);
        true
    }
}
