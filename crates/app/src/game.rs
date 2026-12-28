//! 다른 프로그램(게임)이 그래픽카드를 쓰는 동안 지휘자가 비키도록 알린다. Windows 만.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// 한 프로그램이 카드를 이만큼(%) 넘게
const BUSY: f64 = 30.0;
/// 이만큼 쓰면 비킨다.
const BUSY_FOR: Duration = Duration::from_secs(10);
/// 그 프로그램이 이만큼(%) 아래로
const QUIET: f64 = 10.0;
/// 이만큼 있거나 없어지면 돌아온다.
const QUIET_FOR: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Watch {
    /// 넘게 쓰고 있는 프로그램마다 그러기 시작한 때
    busy: HashMap<u32, Instant>,
    /// 비키게 한 프로그램과 조용해진 때
    game: Option<(u32, Option<Instant>)>,
}

impl Watch {
    /// `usage` 는 pid 마다 카드를 쓰는 비율. 비킬 때와 돌아올 때 한 번씩만 답한다.
    fn look(&mut self, now: Instant, usage: &HashMap<u32, f64>) -> Option<bool> {
        if let Some((pid, quiet)) = &mut self.game {
            let used = usage.get(pid);
            if used.is_some_and(|used| *used >= QUIET) {
                *quiet = None;
                return None;
            }
            if used.is_some() && now - *quiet.get_or_insert(now) < QUIET_FOR {
                return None;
            }
            self.game = None;
            return Some(false);
        }
        self.busy
            .retain(|pid, _| usage.get(pid).is_some_and(|used| *used > BUSY));
        for (pid, _) in usage.iter().filter(|(_, used)| **used > BUSY) {
            self.busy.entry(*pid).or_insert(now);
        }
        let (&pid, _) = self
            .busy
            .iter()
            .find(|(_, since)| now - **since >= BUSY_FOR)?;
        self.busy.clear();
        self.game = Some((pid, None));
        Some(true)
    }
}

/// 성능 카운터의 이름 `pid_1_luid_0x0_0x2_phys_0…` 에서 pid 와 카드
fn owner(name: &str) -> Option<(u32, &str)> {
    let (pid, rest) = name.strip_prefix("pid_")?.split_once("_luid_")?;
    Some((pid.parse().ok()?, rest.split_once("_phys_")?.0))
}

/// 우리 엔진이 메모리를 가장 많이 둔 카드
fn card(memory: &[(String, f64)], ours: &[u32]) -> Option<String> {
    memory
        .iter()
        .filter_map(|(name, bytes)| {
            let (pid, card) = owner(name)?;
            ours.contains(&pid).then_some((card, *bytes))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(card, _)| card.to_owned())
}

/// 우리 엔진이 아닌 프로그램마다 그 카드를 쓰는 비율. 영상을 푸는 회로는 치지 않는다.
fn usage(engines: &[(String, f64)], ours: &[u32], card: &str) -> HashMap<u32, f64> {
    let mut usage = HashMap::new();
    for (name, percent) in engines {
        if let Some((pid, on)) = owner(name)
            && on == card
            && !ours.contains(&pid)
            && !name.contains("_engtype_Video")
        {
            let most: &mut f64 = usage.entry(pid).or_default();
            *most = most.max(*percent);
        }
    }
    usage
}

#[cfg(windows)]
pub use counters::start;

#[cfg(windows)]
mod counters;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_aside_for_one_busy_program_and_returns_when_it_is_quiet() {
        let name = |pid, card, kind: &str| {
            format!("pid_{pid}_luid_0x00000000_{card}_phys_0_eng_0_engtype_{kind}")
        };
        let memory = |pid, card| format!("pid_{pid}_luid_0x00000000_{card}_phys_0");
        let ours = [1];
        let on = card(&[(memory(1, "0xB"), 5.0), (memory(1, "0xA"), 1.0)], &ours).unwrap();
        let seen = |game: f64| {
            let engines = [
                (name(1, "0xB", "Compute_0"), 99.0),
                (name(2, "0xB", "3D"), game),
                // 영상 재생기, 다른 카드, 여럿이 조금씩
                (name(3, "0xB", "VideoDecode"), 90.0),
                (name(4, "0xA", "3D"), 90.0),
                (name(5, "0xB", "3D"), 25.0),
                (name(6, "0xB", "3D"), 25.0),
            ];
            usage(&engines, &ours, &on)
        };
        let mut watch = Watch::default();
        let start = Instant::now();
        let mut at = |second, game| watch.look(start + Duration::from_secs(second), &seen(game));
        assert_eq!(at(0, 80.0), None);
        assert_eq!(at(8, 80.0), None);
        assert_eq!(at(10, 80.0), Some(true));
        assert_eq!(at(20, 5.0), None);
        assert_eq!(at(70, 15.0), None);
        assert_eq!(at(72, 5.0), None);
        assert_eq!(at(130, 5.0), None);
        assert_eq!(at(132, 5.0), Some(false));
        assert_eq!(at(140, 80.0), None);
        assert_eq!(at(150, 80.0), Some(true));
        // 끝난 프로그램은 기다리지 않는다
        assert_eq!(
            watch.look(start + Duration::from_secs(152), &HashMap::new()),
            Some(false)
        );
    }
}
