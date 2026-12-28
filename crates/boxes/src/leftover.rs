//! 지난 실행이 남긴 엔진 정리. 엔진을 띄운 직후 pid 와 프로그램 경로를 파일에 적어 둔다.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// 파일 두 줄: pid, 프로그램 경로
pub fn write(file: &Path, pid: u32, program: &Path) -> std::io::Result<()> {
    std::fs::write(file, format!("{pid}\n{}", program.display()))
}

/// 파일에 적힌 pid
pub fn pid(file: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(file).ok()?;
    text.lines().next()?.trim().parse().ok()
}

/// 적힌 pid 가 아직 그 프로그램으로 돌고 있으면 끄고, 끝날 때까지 기다린다.
pub fn stop_old(file: &Path) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(());
    };
    let (pid, program) = text.split_once('\n').unwrap_or((&text, ""));
    if let Ok(pid) = pid.trim().parse::<u32>()
        && runs(pid, Path::new(program.trim()))
    {
        sys::kill(pid);
        let clock = Instant::now();
        while runs(pid, Path::new(program.trim())) {
            if clock.elapsed() > Duration::from_secs(10) {
                return Err(format!("지난 엔진을 끄지 못함 (pid {pid})"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    std::fs::remove_file(file).map_err(|e| format!("엔진 pid 파일을 지우지 못함: {e}"))
}

fn runs(pid: u32, program: &Path) -> bool {
    sys::exe_of(pid).is_some_and(|exe| {
        exe == program
            || matches!((exe.canonicalize(), program.canonicalize()), (Ok(a), Ok(b)) if a == b)
    })
}

#[cfg(target_os = "linux")]
mod sys {
    use super::*;

    pub fn exe_of(pid: u32) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{pid}/exe")).ok()
    }

    pub fn kill(pid: u32) {
        super::unix_kill(pid);
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    unsafe extern "C" {
        fn proc_pidpath(pid: i32, buffer: *mut u8, size: u32) -> i32;
    }

    pub fn exe_of(pid: u32) -> Option<PathBuf> {
        let mut buffer = [0u8; 4096];
        // 버퍼 크기만큼만 쓰는 libc 호출
        let length = unsafe { proc_pidpath(pid as i32, buffer.as_mut_ptr(), buffer.len() as u32) };
        let length = usize::try_from(length).ok().filter(|&n| n > 0)?;
        Some(PathBuf::from(std::ffi::OsString::from_vec(
            buffer[..length].to_vec(),
        )))
    }

    pub fn kill(pid: u32) {
        super::unix_kill(pid);
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;

    const QUERY_LIMITED: u32 = 0x1000;
    const TERMINATE: u32 = 0x0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn QueryFullProcessImageNameW(
            process: *mut c_void,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    pub fn exe_of(pid: u32) -> Option<PathBuf> {
        // 핸들은 쓰고 바로 닫고, 버퍼 크기는 함께 넘긴다
        unsafe {
            let process = OpenProcess(QUERY_LIMITED, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size);
            CloseHandle(process);
            (ok != 0)
                .then(|| PathBuf::from(std::ffi::OsString::from_wide(&buffer[..size as usize])))
        }
    }

    pub fn kill(pid: u32) {
        unsafe {
            let process = OpenProcess(TERMINATE, 0, pid);
            if !process.is_null() {
                TerminateProcess(process, 1);
                CloseHandle(process);
            }
        }
    }
}

#[cfg(unix)]
fn unix_kill(pid: u32) {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    // 9 = SIGKILL
    unsafe { kill(pid as i32, 9) };
}
