//! 영상 하나의 소리를 영상 시각 그대로 내준다. 깨진 곳 뒤에서 새로 띄우고,
//! 못 읽은 곳은 같은 길이의 무음으로 채운다. 표본 수가 곧 영상의 시각이다.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::File;
use std::path::{Path, PathBuf};

use ports::Fail;

use crate::loose::received;
pub use crate::run::SAMPLE_RATE;
use crate::run::{Run, Source, no_sound};

const RATE: u64 = SAMPLE_RATE as u64;
/// 멈추기 바로 앞의 두세 조각은 잡음일 수 있어 버린다.
const HOLD: usize = SAMPLE_RATE as usize * 64 / 1000;
/// 잠깐 잘못 디코드된 잡음을 복구된 소리로 받지 않는다.
const ENOUGH: usize = SAMPLE_RATE as usize / 2;
const STEP: u64 = RATE * 32 / 1000;
const MAX_STEP: u64 = 30 * RATE;
/// 소리가 영상보다 이만큼 넘게 일찍 끝나면 뒤를 잃은 것으로 친다.
const SHORT: u64 = 60 * RATE;
/// 이만큼 고치고도 또 깨진 곳이 나오면 곳곳이 깨진 영상이다. 오류에 멈추지 않고 읽는다.
const MANY: u32 = 8;
/// 멈추지 않고 읽을 때는 깨진 조각 하나가 디코더의 설정을 바꿔, 뒤의 멀쩡한 소리가 모두 0이 될 수
/// 있다. 건너뛴 곳이 아닌데도 0이 이만큼 이어지면 그 처음부터 고친다.
const MUTE: u64 = 10 * RATE;

fn samples(seconds: f64) -> u64 {
    (seconds * RATE as f64).round() as u64
}

fn seconds(samples: u64) -> f64 {
    samples as f64 / RATE as f64
}

fn file_available(path: &Path) -> Result<(), Fail> {
    File::open(path)
        .map(|_| ())
        .map_err(|e| Fail::ThisVideo(format!("영상 파일을 열지 못합니다: {e}")))
}

enum Ending {
    /// 오류를 말하고도 끝까지 읽었으면 참
    Clean(bool),
    Damaged(Fail),
    /// 디스크가 그곳을 읽지 못했다.
    Unread(Fail),
    Truncated(Fail),
}

async fn ended(path: &Path, run: &mut Run) -> Result<Ending, Fail> {
    let (status, tail) = run.end().await;
    // 끝부분에서 디스크가 빠져도 성공하지 않는다.
    file_available(path)?;
    let status =
        status.map_err(|e| Fail::ThisVideo(format!("ffmpeg 상태를 알 수 없습니다: {e}")))?;
    if tail.no_stream {
        return Err(no_sound());
    }
    // 깨진 소리는 `-xerror` 로 0이 아닌 값으로 끝난다. 그 밖의 오류 줄은 해롭지 않다.
    if status.success() && !tail.truncated && !tail.io_error {
        return Ok(Ending::Clean(tail.errors));
    }
    let why = Fail::ThisVideo(tail.fail_text(status));
    if !tail.errors {
        return Err(why);
    }
    Ok(if tail.io_error {
        Ending::Unread(why)
    } else if tail.truncated {
        Ending::Truncated(why)
    } else {
        Ending::Damaged(why)
    })
}

struct Recovered {
    run: Run,
    kept: Vec<i16>,
    last: bool,
}

enum Probe {
    Good(Box<Recovered>),
    /// 디스크 탓이면 그 까닭
    Bad(Option<Fail>),
    End,
}

/// 영상 하나의 소리 흐름.
pub struct Sound {
    path: PathBuf,
    source: Source,
    run: Run,
    /// 지금 ffmpeg 가 시작한 표본
    base: u64,
    duration: Option<f64>,
    /// 내준 표본 수
    total: u64,
    held: VecDeque<i16>,
    silence: u64,
    /// 못 읽은 곳의 (시작, 끝) 표본
    holes: Vec<(u64, u64)>,
    heard: bool,
    why: Option<Fail>,
    repairs: u32,
    last_run: bool,
    done: Option<Result<(), Fail>>,
}

impl Sound {
    /// ffmpeg 를 띄운다. 소리 길이 여럿이면 해설을 빼고 `from` 말의 것부터 고른다.
    pub async fn open(ffmpeg: &OsStr, video: &OsStr, from: &str) -> Result<Sound, Fail> {
        let source = Source::find(ffmpeg, video, from).await?;
        let (run, duration) = Run::start(&source, 0.0, true).await?;
        let duration = source.feed.as_ref().map(|feed| feed.length).or(duration);
        Ok(Sound {
            path: video.into(),
            source,
            run,
            base: 0,
            duration,
            total: 0,
            held: VecDeque::new(),
            silence: 0,
            holes: Vec::new(),
            heard: false,
            why: None,
            repairs: 0,
            last_run: false,
            done: None,
        })
    }

    fn finish(&mut self, r: Result<(), Fail>) -> Result<Option<Vec<i16>>, Fail> {
        self.done = Some(r.clone());
        r.map(|()| None)
    }

    fn hole(&mut self, from: u64, to: u64) {
        if to <= from {
            return;
        }
        match self.holes.last_mut() {
            Some(hole) if hole.1 >= from => hole.1 = to,
            _ => self.holes.push((from, to)),
        }
    }

    /// 파일 끝의 손실은 기록만 남긴다. 긴 무음을 내줄 필요는 없다.
    fn end_hole(&mut self, end: u64) -> Result<(), Fail> {
        let end = if self.duration.is_some() {
            end
        } else {
            let at = seconds(self.total);
            let end = received(&self.path, true).map_or(at, |share| at / share);
            self.duration = Some(end);
            samples(end)
        };
        self.hole(self.total, end);
        if !self.heard {
            return Err(self.why.take().unwrap_or_else(no_sound));
        }
        self.last_run = true;
        Ok(())
    }

    /// 후보를 조금 읽어 본다. 채택한 프로세스와 표본은 그대로 이어 쓴다.
    async fn probe(&self, at: u64) -> Result<Probe, Fail> {
        let mut run = Run::start(&self.source, seconds(at), true).await?.0;
        let kept = run.read(ENOUGH).await?;
        if kept.len() < ENOUGH {
            return Ok(match ended(&self.path, &mut run).await? {
                Ending::Clean(_) if kept.is_empty() => Probe::End,
                Ending::Clean(_) => Probe::Good(Box::new(Recovered {
                    run,
                    kept,
                    last: true,
                })),
                Ending::Truncated(_) => Probe::End,
                Ending::Damaged(_) => Probe::Bad(None),
                Ending::Unread(why) => Probe::Bad(Some(why)),
            });
        }
        Ok(Probe::Good(Box::new(Recovered {
            run,
            kept,
            last: false,
        })))
    }

    /// 처음 읽히는 곳을 넓게 찾은 뒤, 그 앞의 건강한 소리를 되찾는다.
    async fn repair(&mut self, at: u64, end: u64) -> Result<(), Fail> {
        let mut bad = at;
        let mut step = STEP;
        let mut next = (at + step).min(end);
        let mut good = None;
        let mut disk = None;
        loop {
            if next >= end {
                break;
            }
            match self.probe(next).await? {
                Probe::Good(found) => {
                    good = Some(found);
                    break;
                }
                Probe::End => return self.end_hole(end),
                Probe::Bad(why) => disk = why,
            }
            bad = next;
            step = (step * 2).min(MAX_STEP);
            next = (next + step).min(end);
        }
        while next - bad > STEP {
            let middle = bad + (next - bad) / 2;
            match self.probe(middle).await? {
                Probe::Good(earlier) => {
                    next = middle;
                    good = Some(earlier);
                }
                Probe::Bad(_) => bad = middle,
                Probe::End if good.is_none() => return self.end_hole(end),
                Probe::End => bad = middle,
            }
        }
        let Some(good) = good else {
            // 끝까지 한 곳도 못 읽으면 영상이 아니라 디스크가 빠진 것이다.
            return disk.map_or_else(|| self.end_hole(end), Err);
        };
        self.resume(next, *good).await
    }

    async fn resume(&mut self, next: u64, good: Recovered) -> Result<(), Fail> {
        self.hole(self.total, next);
        self.silence = next - self.total;
        self.base = next;
        self.repairs += 1;
        if self.repairs > MANY && !good.last {
            self.run = Run::start(&self.source, seconds(next), false).await?.0;
        } else {
            self.run = good.run;
            self.held.extend(good.kept);
            self.last_run = good.last;
        }
        Ok(())
    }

    /// ffmpeg 가 말없이 건너뛴 곳들 가운데 `at` 앞의 것을 적는다.
    fn note_gaps(&mut self, at: u64) {
        for gap in self.run.marks().gaps.as_chunks::<2>().0 {
            let [from, to] = gap.map(|second| self.base + samples(second));
            // 소리가 영상보다 늦게 시작하는 것은 깨진 것이 아니다.
            if from > 0 && from < at {
                self.hole(from, to.min(at));
            }
        }
    }

    /// 어디까지 믿고 내줄 수 있는지와, 거기서부터 새로 띄워야 하는지.
    fn trusted(&self) -> (u64, bool) {
        let at = self.total + self.held.len() as u64;
        if self.last_run {
            return (at, false);
        }
        let marks = self.run.marks();
        let changed = marks.changed.map(|to| self.base + samples(to));
        if let Some(from) = changed.filter(|&from| from < at) {
            return (from, true);
        }
        if self.run.strict {
            return (at, false);
        }
        let gap = self.base + marks.gaps.last().map_or(0, |&to| samples(to));
        let zeros = self.held.iter().rev().take_while(|&&s| s == 0).count() as u64;
        let zeros = zeros.min(at.saturating_sub(gap));
        (at - zeros, zeros > MUTE)
    }

    /// 여기서부터 새로 띄워 읽는다. 다시 읽어도 0이면 정말 조용한 곳이다.
    async fn renew(&mut self) -> Result<(), Fail> {
        let at = self.total;
        self.note_gaps(at);
        self.held.clear();
        self.run = Run::start(&self.source, seconds(at), true).await?.0;
        self.base = at;
        Ok(())
    }

    /// 지금 ffmpeg 의 출력이 끝났다. 깨진 곳 뒤에서 새로 띄운다.
    async fn stopped(&mut self) -> Result<(), Fail> {
        let ending = ended(&self.path, &mut self.run).await?;
        self.note_gaps(u64::MAX);
        let (why, mut truncated) = match ending {
            Ending::Clean(errors) => {
                if !self.heard && self.held.is_empty() {
                    return Err(self.why.take().unwrap_or_else(no_sound));
                }
                let at = self.total + self.held.len() as u64;
                if self.source.fragments {
                    let next = at.max(self.duration.map_or(at, samples)) + STEP;
                    match self.probe(next).await? {
                        Probe::Good(good) if !good.last => {
                            self.duration = None;
                            self.held.clear();
                            return self.resume(next, *good).await;
                        }
                        Probe::Bad(Some(why)) => return Err(why),
                        _ => {}
                    }
                }
                let estimate = self.duration.is_none() || self.source.own_clock.is_some();
                let share = (estimate
                    || self.duration.is_some_and(|end| samples(end) > at + SHORT))
                .then(|| received(&self.path, estimate))
                .flatten();
                if self.duration.is_none() || self.source.own_clock.is_some() && share.is_some() {
                    self.duration = Some(share.map_or(seconds(at), |share| seconds(at) / share));
                } else if self.source.own_clock.is_some() {
                    // 이 길이는 마지막 조각의 시각이다. 이어 붙인 파일이면 틀리다.
                    if self.duration.is_some_and(|end| seconds(at) > end + 1.0) {
                        self.duration = Some(seconds(at));
                    }
                    self.last_run = true;
                    return Ok(());
                }
                // 멀쩡한 영상도 소리가 먼저 끝나거나, 자막 때문에 길이가 더 길게 적힌다.
                if let Some(end) = self.duration.map(samples)
                    && end > at + SHORT
                    && (errors || self.source.feed.is_some() || share.is_some())
                {
                    if self.repairs > MANY {
                        // 깨진 조각 하나가 설정을 바꿔 그 뒤를 못 읽었을 수 있다. 새로 띄운다.
                        self.held.clear();
                        return self.repair(at, end).await;
                    }
                    self.hole(at, end);
                }
                self.last_run = true;
                return Ok(());
            }
            Ending::Damaged(why) | Ending::Unread(why) => (why, false),
            Ending::Truncated(why) => (why, true),
        };
        if self.source.fragments {
            self.duration = None;
            truncated = false;
        }
        self.why.get_or_insert(why);
        let at = self.total + self.held.len() as u64;
        // 길이를 모르면 10분 앞까지, 조각별 색인이 있으면 그 색인의 끝까지 찾아본다.
        let ahead = if self.source.fragments { 86_400 } else { 600 };
        let end = self.duration.map_or(at + ahead * RATE, samples);
        self.held.clear();
        // 컨테이너가 말한 길이는 반올림되어 있어 읽은 소리보다 짧을 수 있다.
        if truncated || at >= end || self.source.feed.is_some() {
            self.end_hole(end)
        } else {
            self.repair(at, end).await
        }
    }
}

impl ports::Sound for Sound {
    fn length(&self) -> Option<f64> {
        self.duration.or_else(|| {
            self.last_run
                .then(|| seconds(self.total + self.held.len() as u64))
        })
    }

    fn holes(&self) -> Vec<(f64, f64)> {
        self.holes
            .iter()
            .map(|&(start, end)| (seconds(start), seconds(end - start)))
            .collect()
    }

    async fn next(&mut self, max: usize) -> Result<Option<Vec<i16>>, Fail> {
        if let Some(done) = &self.done {
            return done.clone().map(|()| None);
        }
        let max = max.max(1);
        loop {
            if self.silence > 0 {
                let n = self.silence.min(max as u64);
                self.silence -= n;
                self.total += n;
                return Ok(Some(vec![0; n as usize]));
            }
            let (until, renew) = self.trusted();
            if renew && until <= self.total {
                if let Err(e) = self.renew().await {
                    return self.finish(Err(e));
                }
                continue;
            }
            let keep = if self.last_run { 0 } else { HOLD };
            let n = self.held.len().saturating_sub(keep);
            let n = n.min((until - self.total) as usize).min(max);
            if n > 0 {
                self.heard = true;
                self.total += n as u64;
                return Ok(Some(self.held.drain(..n).collect()));
            }
            if self.last_run {
                return self.finish(Ok(()));
            }
            let read = match self.run.read(max).await {
                Ok(read) if read.is_empty() => self.stopped().await,
                Ok(read) => {
                    self.held.extend(read);
                    Ok(())
                }
                Err(e) => Err(e),
            };
            if let Err(e) = read {
                return self.finish(Err(e));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ports::Sound as _;

    /// 20초, 짝수 초마다 0.25초 삑인 영상을 읽어 못 읽은 곳과, `beeps` 초의 삑이 늦은 표본 수를 준다.
    async fn hear(name: &str, beeps: &[usize]) -> Option<(Vec<(f64, f64)>, Vec<usize>)> {
        let video = format!("{}/testdata/{name}", env!("CARGO_MANIFEST_DIR"));
        let mut sound = match Sound::open(OsStr::new("ffmpeg"), video.as_ref(), "ja").await {
            Ok(sound) => sound,
            Err(Fail::ThisPc(why)) => {
                eprintln!("건너뜀: {why}");
                return None;
            }
            Err(why) => panic!("{why:?}"),
        };
        let mut all = Vec::new();
        while let Some(more) = sound.next(16_000).await.unwrap() {
            all.extend(more);
        }
        let holes = sound.holes();
        for &(start, long) in &holes {
            let gap = samples(start) as usize..samples(start + long) as usize;
            assert!(all[gap].iter().all(|&s| s == 0));
        }
        let late = beeps.iter().map(|second| {
            let at = second * SAMPLE_RATE as usize;
            let from = at.saturating_sub(4_000);
            let beep = from + all[from..].iter().position(|s| s.abs() > 3_000).unwrap();
            beep.abs_diff(at)
        });
        Some((holes, late.collect()))
    }

    /// 10.1초의 조각 하나가 "채널이 29개"라고 말한다.
    #[tokio::test]
    async fn 깨진_곳은_무음이고_뒤의_시각은_그대로다() {
        let beeps = [0, 2, 4, 6, 8, 12, 14, 16, 18];
        if let Some((holes, late)) = hear("damaged.m4a", &beeps).await {
            assert!(matches!(holes[..], [(10.0..10.15, 0.0..0.25)]), "{holes:?}");
            assert!(late.iter().all(|&n| n <= 16), "{late:?}");
        }
    }

    /// 8.9초부터 2.6초쯤이 0이다. ffmpeg 는 오류 없이 건너뛴다.
    #[tokio::test]
    async fn ffmpeg_가_말없이_건너뛴_곳도_적는다() {
        let beeps = [0, 2, 4, 6, 8, 12, 14, 16, 18];
        if let Some((holes, late)) = hear("skipped.mkv", &beeps).await {
            assert!(matches!(holes[..], [(8.8..9.0, 2.5..2.7)]), "{holes:?}");
            assert!(late.iter().all(|&n| n <= 16), "{late:?}");
        }
    }

    /// 10초에서 모노가 스테레오로 바뀐다. 깨진 것이 아니다. 두 토막의 앞에 인코더가 붙인 0.07초씩 늦다.
    #[tokio::test(flavor = "multi_thread")]
    async fn 채널_수가_바뀌어도_시각은_그대로다() {
        if let Some((holes, late)) = hear("channels.mka", &[2, 8, 12, 18]).await {
            assert!(holes.is_empty(), "{holes:?}");
            assert!(late.iter().all(|&n| n <= 2_400), "{late:?}");
        }
    }

    /// 끝의 색인을 잘라 냈다. 32000 Hz 이고, 인코더가 앞에 붙인 0.03초만큼 늦다.
    #[tokio::test]
    async fn 색인이_없는_mp4_에서도_소리를_건진다() {
        let beeps = [0, 2, 4, 6, 8, 10, 12, 14, 16, 18];
        if let Some((holes, late)) = hear("unindexed.mp4", &beeps).await {
            assert!(holes.is_empty(), "{holes:?}");
            assert!(late.iter().all(|&n| n <= 520), "{late:?}");
        }
    }
}
