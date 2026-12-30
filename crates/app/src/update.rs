//! 새 판을 묻고, 받아, 깐다. 창도 옆의 이 실행 파일에게 시킨다.

use std::env;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use boxes::release;
use contract::VERSION;

const NOT_INSTALLED: &str = "설치한 subdarak만 업데이트할 수 있습니다";

/// `check` 면 더 새 판의 번호만 쓴다. 없으면 아무것도 쓰지 않는다.
#[tokio::main]
pub async fn command(check: bool) -> Result<(), String> {
    // Linux 는 실행 파일이 바뀐 뒤에 물으면 "(deleted)" 를 붙여 답한다. 바꾸기 전에 묻는다.
    let program = env::current_exe().map_err(|e| format!("실행 위치를 찾지 못했습니다: {e}"))?;
    if check {
        if installed(&program)
            && let Some(new) = release::newer().await?
        {
            say(&new.version);
        }
        return Ok(());
    }
    if !installed(&program) {
        return Err(NOT_INSTALLED.into());
    }
    say("새 판이 있는지 확인합니다");
    let Some(new) = release::newer().await? else {
        say(&format!("더 새 판이 없습니다 (지금 판 {VERSION})"));
        return Ok(());
    };
    let home = client::home();
    // 관리자 권한으로 까는 apt-get 은 다른 폴더에서 돌 수 있다.
    let folder = std::path::absolute(home.join("update"))
        .map_err(|e| format!("새 판을 저장하지 못했습니다. {e}"))?;
    say(&format!("새 판을 받습니다: {}", new.version));
    let file = release::fetch(&new, &folder).await?;
    say("설치합니다");
    install(&file, &program)?;
    // Windows 는 설치 파일이 본체를 끄고 창을 다시 연다.
    #[cfg(unix)]
    {
        client::restart(&home, &program).await?;
        say(&format!("업데이트했습니다: {}", new.version));
    }
    #[cfg(windows)]
    say("설치 파일을 띄웠습니다. 다 깔리면 subdarak이 열립니다");
    Ok(())
}

/// 시킨 창이 그사이 닫혀 들을 곳이 없어도 하던 일을 마친다.
fn say(text: &str) {
    let _ = writeln!(std::io::stdout(), "{text}");
}

/// 설치한 자리에서 도는가. 빌드한 폴더의 것은 바꾸지 않는다.
fn installed(program: &Path) -> bool {
    if cfg!(windows) {
        program.with_file_name("uninstall.exe").is_file()
    } else if cfg!(target_os = "macos") {
        bundle(program).is_some()
    } else {
        program.parent() == Some(Path::new("/usr/bin"))
    }
}

/// 실행 파일이 든 앱 묶음 (macOS)
fn bundle(program: &Path) -> Option<&Path> {
    let binaries = program.parent()?;
    let app = binaries.parent()?.parent()?;
    let inside = binaries.ends_with("Contents/MacOS") && app.extension()? == "app";
    inside.then_some(app)
}

#[cfg(target_os = "linux")]
fn install(file: &Path, _program: &Path) -> Result<(), String> {
    use std::io::IsTerminal;
    use std::process::Stdio;

    // 터미널이 없으면(창에서 시키면) 화면에 허용을 묻는 pkexec 를 쓴다.
    let front = if unsafe { libc::geteuid() } == 0 {
        "apt-get"
    } else if std::io::stdin().is_terminal() {
        "sudo"
    } else {
        "pkexec"
    };
    let mut command = Command::new(front);
    if front != "apt-get" {
        command.arg("apt-get");
    }
    let output = command
        .args(["install", "-y"])
        .arg(file)
        .stdin(Stdio::inherit())
        .output()
        .map_err(|e| format!("{front}을 실행하지 못했습니다. {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    if front == "pkexec" && matches!(output.status.code(), Some(126 | 127)) {
        return Err("관리자 허용을 받지 못해 업데이트하지 않았습니다".into());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let reason = said
        .lines()
        .find(|line| line.starts_with("E: "))
        .or_else(|| said.lines().rfind(|line| !line.trim().is_empty()))
        .unwrap_or("apt-get이 실패했습니다");
    Err(format!("업데이트하지 못했습니다. {reason}"))
}

#[cfg(target_os = "macos")]
fn install(file: &Path, program: &Path) -> Result<(), String> {
    let app = bundle(program).ok_or(NOT_INSTALLED)?;
    let disk = file.with_file_name("disk");
    std::fs::create_dir(&disk).map_err(blocked)?;
    run(Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .args([&disk, file]))?;
    let replaced = replace(&disk.join(format!("{}.app", contract::PRODUCT_NAME)), app);
    // 다른 프로그램이 그 안을 읽고 있어도 뗀다. 남으면 다음 업데이트가 받을 폴더를 비우지 못한다.
    let _ = run(Command::new("hdiutil")
        .args(["detach", "-force"])
        .arg(&disk));
    replaced
}

/// 지금 앱 옆에 베낀 뒤에 자리를 바꾼다. 새 것을 놓지 못하면 옛 것을 되돌린다.
#[cfg(target_os = "macos")]
fn replace(from: &Path, app: &Path) -> Result<(), String> {
    use std::fs;

    let new = app.with_file_name(format!(".{}-new.app", contract::PRODUCT_NAME));
    let old = app.with_file_name(format!(".{}-old.app", contract::PRODUCT_NAME));
    // 하다가 꺼진 업데이트가 남긴 것
    let _ = fs::remove_dir_all(&new);
    let _ = fs::remove_dir_all(&old);
    let swap = || {
        fs::rename(app, &old)?;
        fs::rename(&new, app).inspect_err(|_| {
            let _ = fs::rename(&old, app);
        })
    };
    let done = fs::create_dir(&new)
        .map_err(blocked)
        .and_then(|()| run(Command::new("ditto").args([from, &new])))
        .and_then(|()| swap().map_err(blocked));
    let _ = fs::remove_dir_all(if done.is_ok() { &old } else { &new });
    done
}

#[cfg(target_os = "macos")]
fn blocked(e: std::io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::EPERM) => "macOS가 막았습니다. 시스템 설정 > 개인정보 보호 \
             및 보안 > 앱 관리에서 subdarak을 허용한 뒤 다시 하세요"
            .into(),
        _ => format!("업데이트하지 못했습니다. {e}"),
    }
}

/// 실패하면 마지막으로 한 말을 보인다. 성공할 때의 경고는 보이지 않는다.
#[cfg(target_os = "macos")]
fn run(command: &mut Command) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|e| format!("업데이트하지 못했습니다. {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let reason = said.lines().rfind(|line| !line.trim().is_empty());
    Err(format!(
        "업데이트하지 못했습니다. {}",
        reason.unwrap_or_default()
    ))
}

/// 설치 파일을 떼어 놓고 띄운다. 나머지는 설치 파일이 한다.
#[cfg(windows)]
fn install(file: &Path, _program: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, DETACHED_PROCESS};

    let start = |flags| {
        Command::new(file)
            .creation_flags(flags)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    };
    // ssh 로 시키면 연결이 닫힐 때 설치 프로그램까지 죽으므로 묶음(job)에서 뺀다.
    start(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB)
        .or_else(|_| start(DETACHED_PROCESS))
        .map(drop)
        .map_err(|e| format!("설치 파일을 실행하지 못했습니다. {e}"))
}
