//! 소리에서 말하는 곳을 찾아 쉼에서 자른다. 규칙은 silero VAD 의
//! `get_speech_timestamps` 를 아래 값들로 옮긴 것이다.

use std::collections::VecDeque;
use std::ops::Range;

use crate::silero::{Silero, WINDOW};

/// 1 ms 의 샘플 수 (16 kHz)
const MS: usize = 16;
/// 이 확률부터 말
const THRESHOLD: f64 = 0.5;
/// 이 확률 밑이면 조용함
const NEG_THRESHOLD: f64 = 0.35;
const PAUSE: usize = 150 * MS;
const PAD: usize = 100 * MS;
const MIN_SPEECH: usize = 200 * MS;
/// 최대 12초에서 창 하나와 앞뒤 여유를 뺀 길이
const MAX_SPEECH: usize = 12_000 * MS - WINDOW - 2 * PAD;
/// 너무 긴 말을 나눌 때 쓸 수 있는 가장 짧은 쉼
const SPLIT_PAUSE: usize = 98 * MS;

/// 소리가 들어오는 대로 말 조각을 자른다. 끝난 조각은 바로 내준다.
/// 소리는 호출한 쪽이 갖고 있다. 여기에는 창 하나가 차기까지만 둔다.
pub struct Cutter {
    net: Silero,
    rules: Rules,
    /// 아직 덜 찬 창
    window: [f32; WINDOW],
    filled: usize,
    /// 지금까지 받은 샘플 수
    length: usize,
}

impl Default for Cutter {
    fn default() -> Self {
        Self::new()
    }
}

impl Cutter {
    pub fn new() -> Self {
        Self {
            net: Silero::new(),
            rules: Rules::default(),
            window: [0.0; WINDOW],
            filled: 0,
            length: 0,
        }
    }

    /// 소리를 더 받는다. 이제 바뀔 수 없게 된 조각들을 낸다.
    /// 위치는 맨 처음 받은 샘플부터 센다.
    pub fn push(&mut self, sound: &[i16]) -> Vec<Range<usize>> {
        let mut done = Vec::new();
        let mut rest = sound;
        self.length += sound.len();
        while !rest.is_empty() {
            let (now, later) = rest.split_at(rest.len().min(WINDOW - self.filled));
            for (w, &s) in self.window[self.filled..].iter_mut().zip(now) {
                *w = f32::from(s) / 32768.0;
            }
            self.filled += now.len();
            rest = later;
            if self.filled == WINDOW {
                done.extend(self.step());
            }
        }
        done
    }

    /// 소리가 끝났다. 남은 조각을 모두 낸다. 덜 찬 창은 0 으로 채운다.
    pub fn finish(&mut self) -> Vec<Range<usize>> {
        let mut done = Vec::new();
        if self.filled > 0 {
            self.window[self.filled..].fill(0.0);
            done.extend(self.step());
        }
        done.extend(self.rules.finish(self.length));
        done
    }

    /// 이 위치 앞의 샘플은 이제 필요 없다.
    pub fn needed_from(&self) -> usize {
        self.rules.needed_from()
    }

    fn step(&mut self) -> Vec<Range<usize>> {
        self.filled = 0;
        self.rules.feed(self.net.step(&self.window))
    }
}

/// 16 kHz 모노 소리에서 말 조각들의 샘플 범위를 낸다.
pub fn cut(sound: &[i16]) -> Vec<Range<usize>> {
    let mut cutter = Cutter::new();
    let mut speeches = cutter.push(sound);
    speeches.extend(cutter.finish());
    speeches
}

/// 앞뒤 여유로 얼마나 늘릴지. 사이가 좁으면 반씩 나눈다.
fn padding(silence: usize) -> usize {
    if silence < 2 * PAD { silence / 2 } else { PAD }
}

/// 창마다 확률을 하나씩 받아 조각을 만든다.
#[derive(Default)]
struct Rules {
    /// 말하는 중이면 그 조각의 시작
    start: Option<usize>,
    /// 조용해지기 시작한 곳. 0 이면 없음
    temp_end: usize,
    /// 지금 조각 안의 쉼들 (시작, 길이)
    pauses: Vec<(usize, usize)>,
    /// 끝났지만 아직 여유를 못 정해 내주지 못한 조각 (여유 넣기 전)
    queue: VecDeque<Range<usize>>,
    /// 마지막으로 내준 조각의 원래 끝
    last_end: Option<usize>,
    /// 받은 창의 수
    windows: usize,
}

impl Rules {
    fn feed(&mut self, probability: f32) -> Vec<Range<usize>> {
        self.step(f64::from(probability), WINDOW * self.windows);
        self.windows += 1;
        self.settle()
    }

    fn step(&mut self, probability: f64, now: usize) {
        if probability >= THRESHOLD && self.temp_end != 0 {
            let silence = now - self.temp_end;
            if silence > SPLIT_PAUSE {
                self.pauses.push((self.temp_end, silence));
            }
            self.temp_end = 0;
        }

        if probability >= THRESHOLD && self.start.is_none() {
            self.start = Some(now);
            return;
        }

        if let Some(from) = self.start
            && now - from > MAX_SPEECH
        {
            // 가장 긴 쉼에서 나눈다. 길이가 같으면 앞의 것.
            if let Some(&(end, silence)) = self.pauses.iter().rev().max_by_key(|p| p.1) {
                self.queue.push_back(from..end);
                let next = end + silence;
                self.start = (next < end + now).then_some(next);
            } else {
                self.queue.push_back(from..now);
                self.start = None;
            }
            self.temp_end = 0;
            self.pauses.clear();
        }

        if probability < NEG_THRESHOLD
            && let Some(from) = self.start
        {
            if self.temp_end == 0 {
                self.temp_end = now;
            }
            if now - self.temp_end < PAUSE {
                return;
            }
            if self.temp_end - from > MIN_SPEECH {
                self.queue.push_back(from..self.temp_end);
            }
            self.start = None;
            self.temp_end = 0;
            self.pauses.clear();
        }
    }

    /// 다음 창들이 무엇을 가져와도 바뀌지 않는 조각들을 낸다.
    fn settle(&mut self) -> Vec<Range<usize>> {
        let mut done = Vec::new();
        let next_window = WINDOW * self.windows;
        while let Some(front) = self.queue.front() {
            let end = front.end;
            let next = if let Some(next) = self.queue.get(1) {
                Some(next.start)
            } else {
                match self.start {
                    // 다음 조각이 한참 뒤라서, 없어져도 여유는 그대로
                    Some(s) if s >= end + 2 * PAD => None,
                    // 다음 조각이 확실히 남는다
                    Some(s) if self.stays(s, next_window) => Some(s),
                    None if next_window >= end + 2 * PAD => None,
                    _ => break,
                }
            };
            done.push(self.take(next, usize::MAX));
        }
        done
    }

    /// 말하는 중인 조각이 너무 짧아 버려지는 일이 없다고 확정되는가
    fn stays(&self, start: usize, next_window: usize) -> bool {
        next_window - start > MIN_SPEECH
            && (self.temp_end == 0 || self.temp_end - start > MIN_SPEECH)
    }

    /// 앞 조각에 여유를 넣어 내준다. `next` 는 다음 조각의 원래 시작.
    fn take(&mut self, next: Option<usize>, length: usize) -> Range<usize> {
        let raw = self.queue.pop_front().expect("queue is not empty");
        let start = match self.last_end {
            None => raw.start.saturating_sub(PAD),
            Some(prev) => raw.start - padding(raw.start - prev),
        };
        let end = match next {
            Some(next) => raw.end + padding(next - raw.end),
            None => length.min(raw.end + PAD),
        };
        self.last_end = Some(raw.end);
        start..end
    }

    /// 소리가 끝났다. `length` 는 소리의 샘플 수.
    fn finish(&mut self, length: usize) -> Vec<Range<usize>> {
        if let Some(from) = self.start.take()
            && length - from > MIN_SPEECH
        {
            self.queue.push_back(from..length);
        }
        let mut done = Vec::new();
        while !self.queue.is_empty() {
            let next = self.queue.get(1).map(|r| r.start);
            done.push(self.take(next, length));
        }
        done
    }

    /// 앞으로 나올 조각은 이 위치 앞의 소리를 쓰지 않는다.
    fn needed_from(&self) -> usize {
        let first = match self.queue.front() {
            Some(front) => front.start,
            None => self.start.unwrap_or(WINDOW * self.windows),
        };
        first.saturating_sub(PAD)
    }
}

/// 창마다의 확률에서 조각을 만든다. `length` 는 소리의 샘플 수.
#[cfg(test)]
fn rules(probabilities: &[f32], length: usize) -> Vec<Range<usize>> {
    let mut rules = Rules::default();
    let mut speeches: Vec<_> = probabilities.iter().flat_map(|&p| rules.feed(p)).collect();
    speeches.extend(rules.finish(length));
    speeches
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 규칙 시험용으로 지어낸 창별 확률
    fn rule_test_probabilities() -> Vec<f32> {
        // (확률, 창 수)
        let runs = [
            (0.1, 10),
            (0.9, 4),
            (0.1, 10),
            (0.9, 30),
            (0.1, 6),
            (0.9, 40),
            (0.4, 3),
            (0.9, 200),
            (0.1, 4),
            (0.9, 100),
            (0.2, 4),
            (0.9, 150),
            (0.1, 30),
            (0.9, 420),
            (0.1, 8),
            (0.9, 20),
        ];
        runs.iter().flat_map(|&(p, n)| vec![p; n]).collect()
    }

    const EXPECTED: [Range<usize>; 6] = [
        10688..29184,
        29184..156160,
        156160..288832,
        300992..491264,
        491264..519232,
        520128..531868,
    ];

    #[test]
    fn cuts_at_pauses_and_at_the_maximum_length() {
        let probabilities = rule_test_probabilities();
        let cuts = rules(&probabilities, probabilities.len() * WINDOW - 100);
        assert_eq!(cuts, EXPECTED);
    }

    #[test]
    fn same_cuts_when_fed_window_by_window() {
        let mut rules = Rules::default();
        let mut cuts = Vec::new();
        for p in rule_test_probabilities() {
            cuts.extend(rules.feed(p));
        }
        // 끝나기 전에 앞쪽 조각들은 이미 나와 있다
        assert!(cuts.len() >= 4);
        let length = rule_test_probabilities().len() * WINDOW - 100;
        cuts.extend(rules.finish(length));
        assert_eq!(cuts, EXPECTED);
    }
}
