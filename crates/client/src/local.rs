use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::time::sleep;

use crate::address::address;

#[cfg(unix)]
pub type Stream = tokio::net::UnixStream;
#[cfg(windows)]
pub type Stream = tokio::net::windows::named_pipe::NamedPipeClient;

pub const RETRY: Duration = Duration::from_millis(300);

#[cfg(unix)]
pub async fn open(home: &Path) -> io::Result<Stream> {
    Stream::connect(address(home)).await
}

#[cfg(windows)]
pub async fn open(home: &Path) -> io::Result<Stream> {
    use tokio::net::windows::named_pipe::ClientOptions;
    use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;

    loop {
        match ClientOptions::new().open(address(home)) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => sleep(RETRY).await,
            result => return result,
        }
    }
}

fn start(home: &Path, program: &Path) -> io::Result<Child> {
    let mut cmd = Command::new(program);
    cmd.arg("core")
        .env("APP_HOME", std::path::absolute(home)?)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "macos")]
    {
        // 아이콘으로 연 창의 PATH에는 Homebrew와 사용자 폴더가 없다.
        let mut path = std::env::var_os("PATH").unwrap_or_default();
        path.push(":/opt/homebrew/bin:/usr/local/bin");
        if let Some(user) = std::env::home_dir() {
            path.push(":");
            path.push(user.join(".local/bin"));
        }
        cmd.env("PATH", path);
    }
    #[cfg(unix)]
    // 자식에서 실행 직전에 새 세션을 연다.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    cmd.spawn()
}

pub(crate) async fn running(home: &Path) -> io::Result<Option<Stream>> {
    use io::ErrorKind::{ConnectionRefused, NotFound};

    match open(home).await {
        Err(e) if matches!(e.kind(), NotFound | ConnectionRefused) => Ok(None),
        result => result.map(Some),
    }
}

pub async fn first(home: &Path, program: &Path) -> io::Result<Stream> {
    if let Some(stream) = running(home).await? {
        return Ok(stream);
    }
    let mut core = start(home, program)?;
    loop {
        tokio::select! {
            _ = sleep(Duration::from_millis(50)) => {
                if let Some(stream) = running(home).await? {
                    return Ok(stream);
                }
            }
            status = core.wait() => {
                // 동시에 켠 다른 본체가 앞서면 우리 것은 끝난다. 그 본체에 붙는다.
                let status = status?;
                return running(home).await?.ok_or_else(|| {
                    io::Error::other(format!("subdarak이 꺼졌습니다 ({status})"))
                });
            }
        }
    }
}
