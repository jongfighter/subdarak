//! 작업 관리자가 보는 것과 같은 그래픽카드 성능 카운터를 2초마다 읽는다.

use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use conductor::Event;
use tokio::sync::mpsc::UnboundedSender;
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};

use super::{Watch, card, usage};

/// 본체가 끝날 때까지 따로 도는 스레드에서 본다.
pub fn start(home: &Path, events: UnboundedSender<Event>) {
    let home = home.to_owned();
    std::thread::spawn(move || watch(home, events));
}

fn watch(home: PathBuf, events: UnboundedSender<Event>) {
    let Some(counters) = Counters::open() else {
        return;
    };
    let mut watch = Watch::default();
    let mut on = None;
    while !events.is_closed() {
        std::thread::sleep(Duration::from_secs(2));
        let ours = boxes::engine::pids(&home);
        // 엔진도 없고 비킨 것도 아니면 잴 것이 없다.
        if ours.is_empty() && watch.game.is_none() {
            watch.busy.clear();
            continue;
        }
        if unsafe { PdhCollectQueryData(counters.query) } != 0 {
            continue;
        }
        // 엔진을 내린 뒤에는 마지막에 쓰던 카드를 본다.
        on = card(&read(counters.memory), &ours).or(on);
        let Some(on) = &on else {
            continue;
        };
        let usage = usage(&read(counters.engines), &ours, on);
        if let Some(game) = watch.look(Instant::now(), &usage) {
            let _ = events.send(Event::Game(game));
        }
    }
}

struct Counters {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
}

impl Counters {
    /// 영어 이름으로 더해야 한국어 Windows 에서도 찾는다.
    fn open() -> Option<Self> {
        let mut query = null_mut();
        if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: &str| {
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut counter = null_mut();
            let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
            (status == 0).then_some(counter)
        };
        Some(Self {
            query,
            engines: add(r"\GPU Engine(*)\Utilization Percentage")?,
            memory: add(r"\GPU Process Memory(*)\Dedicated Usage")?,
        })
    }
}

/// 마지막에 모은 값: 이름과 값. 아직 못 잰 것은 0.
fn read(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let (mut size, mut count) = (0, 0);
    let asked = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, null_mut())
    };
    if asked != PDH_MORE_DATA {
        return Vec::new();
    }
    // 항목들 뒤에 이름의 글자가 온다. u64 로 잡아 정렬을 맞춘다.
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    let got = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, items)
    };
    if got != 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(items, count as usize) }
        .iter()
        .map(|item| {
            let name = unsafe {
                let length = (0..).take_while(|&i| *item.szName.add(i) != 0).count();
                String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, length))
            };
            // 0 과 1 은 쓸 수 있는 값이다.
            let value = match item.FmtValue.CStatus {
                0 | 1 => unsafe { item.FmtValue.Anonymous.doubleValue },
                _ => 0.0,
            };
            (name, value)
        })
        .collect()
}
