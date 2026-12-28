use std::collections::HashSet;

use contract::{State, Tell, WorkView};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

fn active(work: &WorkView) -> bool {
    matches!(work.state, State::Waiting | State::Working)
}

pub async fn watch(mut tells: UnboundedReceiver<Tell>, switch: UnboundedSender<bool>) {
    let mut remote = false;
    let mut active_videos = HashSet::new();
    let mut stopped = false;
    let mut downloading = false;
    // 다른 PC 의 영상을 돕는 중
    let mut lending = false;
    let mut awake = None;
    while let Some(tell) = tells.recv().await {
        let setting = match &tell {
            Tell::Overview(all) => Some(all.settings.remote),
            Tell::Settings(settings) => Some(settings.remote),
            _ => None,
        };
        if let Some(on) = setting
            && remote != on
        {
            remote = on;
            let _ = switch.send(on);
        }
        match tell {
            Tell::Overview(all) => {
                downloading = !all.settings.fetching.is_empty();
                lending = all.progress.kept;
                stopped = all.stop.is_some();
                active_videos = all
                    .works
                    .into_iter()
                    .filter(active)
                    .map(|work| work.video)
                    .collect();
            }
            Tell::Works { changed, gone, .. } => {
                for video in gone {
                    active_videos.remove(&video);
                }
                for work in changed {
                    if active(&work) {
                        active_videos.insert(work.video);
                    } else {
                        active_videos.remove(&work.video);
                    }
                }
            }
            Tell::Settings(settings) => downloading = !settings.fetching.is_empty(),
            Tell::Stop(stop) => stopped = stop.is_some(),
            Tell::Progress(progress) => lending = progress.kept,
            _ => continue,
        }
        if !downloading && !lending && (stopped || active_videos.is_empty()) {
            awake = None;
        } else {
            awake.get_or_insert_with(Awake::new);
        }
    }
}

#[cfg(unix)]
use std::process::{Child, Command, Stdio};

#[cfg(unix)]
struct Awake(Option<Child>);

#[cfg(unix)]
impl Awake {
    #[cfg(target_os = "macos")]
    fn new() -> Self {
        Self(
            Command::new("caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .stderr(Stdio::null())
                .spawn()
                .ok(),
        )
    }

    #[cfg(target_os = "linux")]
    fn new() -> Self {
        use std::os::unix::process::CommandExt;

        Self(
            Command::new("systemd-inhibit")
                .args(["--what=idle:sleep", "tail"])
                .arg(format!("--pid={}", std::process::id()))
                .args(["-f", "/dev/null"])
                .process_group(0)
                .stderr(Stdio::null())
                .spawn()
                .ok(),
        )
    }
}

#[cfg(unix)]
impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            #[cfg(target_os = "macos")]
            let _ = child.kill();
            #[cfg(target_os = "linux")]
            // 직접 만든 그룹의 tail도 함께 끝낸다.
            unsafe {
                libc::killpg(child.id() as i32, libc::SIGTERM);
            }
            let _ = child.wait();
        }
    }
}

#[cfg(windows)]
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

#[cfg(windows)]
struct Awake;

#[cfg(windows)]
impl Awake {
    fn new() -> Self {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Self
    }
}

#[cfg(windows)]
impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}
