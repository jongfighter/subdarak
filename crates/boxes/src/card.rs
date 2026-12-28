//! 이 PC 의 그래픽카드. 엔진에게 물어 안다.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use contract::Kind;

use crate::manual::Manual;

/// 맥은 그래픽과 함께 쓰는 메모리에서 이만큼(MiB)은 다른 것이 쓴다.
const MAC_OTHERS: u64 = 4096;

/// 내장 그래픽을 뺀 가장 큰 카드. 없으면 이름이 비고 0 이다.
#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    name: String,
    /// 모델에 쓸 수 있는 크기
    pub(crate) mib: u64,
}

/// 마지막으로 물은 것
#[derive(Default)]
pub struct Asked {
    program: Option<PathBuf>,
    pub at: Option<Instant>,
    /// 아직 묻지 않았거나 엔진이 돌지 않으면 없다. 그동안은 막지 않는다.
    pub gpu: Option<Gpu>,
}

impl Asked {
    pub fn is_for(&self, program: &Option<PathBuf>) -> bool {
        self.program == *program
    }

    pub fn now(program: Option<PathBuf>) -> Self {
        Self {
            gpu: program.as_deref().and_then(ask),
            at: Some(Instant::now()),
            program,
        }
    }
}

fn ask(program: &Path) -> Option<Gpu> {
    let mut command = Command::new(program);
    // `-lv 5` 가 앞이어야 내장 표시(`uma`)가 나온다.
    command
        .args(["-lv", "5", "--list-devices"])
        .stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    let said = command.output().ok()?;
    said.status.success().then(|| {
        let others = if cfg!(target_os = "macos") {
            MAC_OTHERS
        } else {
            0
        };
        read(
            &String::from_utf8_lossy(&said.stdout),
            &String::from_utf8_lossy(&said.stderr),
            others,
        )
    })
}

/// 목록은 `out` 의 `이름: 카드 (N MiB, …)` 줄, 내장인지는 `log` 의 `uma` 다.
fn read(out: &str, log: &str, others: u64) -> Gpu {
    let inside: Vec<&str> = log
        .lines()
        .filter_map(|line| line.split_once("ggml_vulkan: ")?.1.split_once(" = "))
        .filter(|(_, rest)| rest.contains("uma: 1"))
        .map(|(number, _)| number)
        .collect();
    out.lines()
        .filter_map(|line| {
            let (id, rest) = line.trim().split_once(": ")?;
            let (name, memory) = rest.rsplit_once(" (")?;
            let mib: u64 = memory.split_once(" MiB")?.0.parse().ok()?;
            let shared = id
                .strip_prefix("Vulkan")
                .is_some_and(|number| inside.contains(&number));
            (!shared && mib > 0).then(|| Gpu {
                name: name.to_owned(),
                mib: mib.saturating_sub(others),
            })
        })
        .max_by_key(|gpu| gpu.mib)
        .unwrap_or(Gpu {
            name: String::new(),
            mib: 0,
        })
}

/// `gb` 짜리 카드부터라는 모델이 이 카드에 맞나
pub fn enough(gpu: &Gpu, gb: f64) -> bool {
    gpu.mib as f64 >= gb * 1024.0 * 0.92
}

/// 전사와 번역을 하나씩이라도 돌릴 수 없으면 그 까닭
pub fn unfit(gpu: &Gpu, manuals: &[(String, Manual)]) -> Option<String> {
    let least = |kind| {
        manuals
            .iter()
            .filter(|(_, manual)| manual.kind() == kind)
            .map(|(_, manual)| manual.card_gb.unwrap_or(0.0))
            .fold(f64::INFINITY, f64::min)
    };
    let need = least(Kind::Listen).max(least(Kind::Translate));
    if enough(gpu, need) {
        None
    } else if cfg!(target_os = "macos") {
        Some(format!("메모리 {}GB 이상의 맥이 필요합니다.", need + 8.0))
    } else if gpu.name.is_empty() {
        Some(format!(
            "메모리 {need}GB 이상의 외장 그래픽카드를 찾지 못했습니다. 카드가 있다면 그래픽카드 드라이버를 설치하세요. 설치하면 저절로 바뀝니다."
        ))
    } else {
        Some(format!(
            "메모리 {need}GB 이상의 외장 그래픽카드가 필요합니다. 이 카드: {} ({}GB)",
            gpu.name,
            (gpu.mib as f64 / 1024.0).round()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_card_outside_the_processor_is_read() {
        let gpu = |name: &str, mib| Gpu {
            name: name.to_owned(),
            mib,
        };
        // windows: 내장이 목록에서는 더 크다
        let out = "Available devices:\n  Vulkan0: AMD Radeon(TM) Graphics (16066 MiB, 15263 MiB free)\n  Vulkan1: NVIDIA GeForce RTX 5080 (15977 MiB, 15209 MiB free)\n";
        let log = "0.00.1 D ggml_vulkan: Found 2 Vulkan devices:\nggml_vulkan: 0 = AMD Radeon(TM) Graphics (AMD proprietary driver) | uma: 1 | fp16: 1\nggml_vulkan: 1 = NVIDIA GeForce RTX 5080 (NVIDIA) | uma: 0 | fp16: 1\n";
        assert_eq!(read(out, log, 0), gpu("NVIDIA GeForce RTX 5080", 15977));
        // ubuntu
        let out = "  Vulkan0: NVIDIA GeForce RTX 3060 Ti (8438 MiB, 1137 MiB free)\n";
        let log = "ggml_vulkan: 0 = NVIDIA GeForce RTX 3060 Ti (NVIDIA) | uma: 0 | fp16: 1\n";
        let found = read(out, log, 0);
        assert_eq!(found, gpu("NVIDIA GeForce RTX 3060 Ti", 8438));
        assert!(enough(&found, 8.0) && !enough(&found, 12.0));
        // 맥
        let out = "  MTL0: Apple M4 (12124 MiB, 12123 MiB free)\n  BLAS: Accelerate (0 MiB, 0 MiB free)\n";
        assert_eq!(read(out, "", MAC_OTHERS), gpu("Apple M4", 8028));
        assert_eq!(read("Available devices:\n", "", 0), gpu("", 0));
    }
}
