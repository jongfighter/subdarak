//! 부팅 작업과 방화벽을 함께 등록한다.
use contract::PRODUCT_NAME;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub fn command() -> Result<(), String> {
    let mut args = std::env::args().skip(2);
    let on = match args.next().as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => return Err("startup on|off가 필요합니다".into()),
    };
    let home = args.next().ok_or("앱 폴더가 필요합니다")?;
    let user = args.next().ok_or("사용자 이름이 필요합니다")?;
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    install(Path::new(&home), &program, &user, on)
}

fn install(home: &Path, program: &Path, user: &str, on: bool) -> Result<(), String> {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let xml = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    };
    let arguments = xml(&format!("core --home \"{}\"", home.display()));
    let task = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers><BootTrigger><Enabled>true</Enabled></BootTrigger></Triggers>
<Principals><Principal id="User"><UserId>{user}</UserId><LogonType>S4U</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority><StartWhenAvailable>true</StartWhenAvailable></Settings>
<Actions Context="User"><Exec><Command>{program}</Command><Arguments>{arguments}</Arguments><WorkingDirectory>{home}</WorkingDirectory></Exec></Actions>
</Task>"#,
        user = xml(user),
        program = xml(&program.to_string_lossy()),
        home = xml(&home.to_string_lossy())
    );
    let exe = quote(&format!("program={}", program.display()));
    let name = quote(PRODUCT_NAME);
    let action = if on {
        format!(
            "Register-ScheduledTask -TaskName {name} -Xml {} -Force | Out-Null; & netsh.exe advfirewall firewall add rule {} dir=in action=allow {exe} profile=any remoteip=localsubnet | Out-Null; if ($LASTEXITCODE -ne 0) {{ throw '방화벽 등록 실패' }}",
            quote(&task),
            quote(&format!("name={PRODUCT_NAME}"))
        )
    } else {
        format!(
            "if (Get-ScheduledTask -TaskName {name} -ErrorAction SilentlyContinue) {{ Unregister-ScheduledTask -TaskName {name} -Confirm:$false }}"
        )
    };
    let script = format!(
        "$ErrorActionPreference='Stop'; & netsh.exe advfirewall firewall delete rule name=all {exe} | Out-Null; {action}"
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("자동 시작 설정 실패: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let reason = String::from_utf8_lossy(&output.stderr);
        Err(format!(
            "자동 시작 설정 실패: {}",
            reason
                .lines()
                .find(|s| !s.trim().is_empty())
                .unwrap_or("등록 실패")
        ))
    }
}
