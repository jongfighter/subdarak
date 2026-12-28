//! 사람이 누른 화면에서만 관리자 허용을 요청한다.
use std::path::Path;

pub fn set(home: &Path, program: &Path, on: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let args = format!(
        "startup {} \"{}\" \"",
        if on { "on" } else { "off" },
        home.display()
    );
    let script = format!(
        r#"$ErrorActionPreference='Stop'
try {{
    $user=[Security.Principal.WindowsIdentity]::GetCurrent().Name
    $arguments={} + $user + '"'
    $p=Start-Process -FilePath {} -ArgumentList $arguments -Verb RunAs -WindowStyle Hidden -Wait -PassThru
    exit $p.ExitCode
}} catch {{
    exit 1223
}}"#,
        quote(&args),
        quote(&program.to_string_lossy())
    );
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    match status.code() {
        Some(0) => Ok(()),
        Some(1223) => Err("관리자 실행이 허용되지 않았습니다".into()),
        _ => Err(if on {
            "자동 시작 등록 실패".into()
        } else {
            "자동 시작 해제 실패".into()
        }),
    }
}
