//! 다음 부팅이나 로그인부터 본체 하나만 켠다. 지금 도는 본체는 그대로 둔다.
#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
use {
    contract::PRODUCT_NAME,
    std::{env, fs, io},
};

#[cfg(unix)]
pub fn set(home: &Path, program: &Path, on: bool) -> Result<(), String> {
    install(home, program, on).map_err(|e| format!("자동 시작 설정 실패: {e}"))
}

#[cfg(target_os = "linux")]
fn run(program: &str, args: &[&str]) -> io::Result<String> {
    let output = std::process::Command::new(program).args(args).output()?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "{program} {}",
            reason.lines().last().unwrap_or("실패")
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().into())
}

#[cfg(target_os = "linux")]
fn install(home: &Path, program: &Path, on: bool) -> io::Result<()> {
    let config = env::var_os("XDG_CONFIG_HOME").map_or_else(
        || env::home_dir().unwrap_or_default().join(".config"),
        Into::into,
    );
    let dir = config.join("systemd/user");
    let unit = format!("{PRODUCT_NAME}.service");
    let path = dir.join(&unit);
    let systemctl = |action: &str| run("systemctl", &["--user", action, &unit]);
    if !on {
        if path.exists() {
            systemctl("disable")?;
            fs::remove_file(path)?;
        }
        return Ok(());
    }
    let quote = |path: &Path| {
        path.to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
    };
    let program = quote(program).replace('$', "$$");
    let home = quote(&home.canonicalize()?);
    // 부팅 때에도 llama-server 와 ffmpeg 를 찾는다.
    let search = quote(Path::new(&env::var_os("PATH").unwrap_or_default()));
    let service = format!(
        "[Service]
ExecStart=\"{program}\" core
Environment=\"APP_HOME={home}\"
Environment=\"PATH={search}\"

[Install]
WantedBy=default.target
"
    );
    fs::create_dir_all(dir)?;
    fs::write(path, service)?;
    systemctl("enable")?;
    // 원래 켜져 있던 linger는 건드리지 않는다.
    let uid = unsafe { libc::getuid() }.to_string();
    if run("loginctl", &["show-user", &uid, "-p", "Linger", "--value"])? != "yes" {
        run("loginctl", &["enable-linger"])?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn install(home: &Path, program: &Path, on: bool) -> io::Result<()> {
    let dir = env::home_dir()
        .ok_or_else(|| io::Error::other("홈 폴더가 없습니다"))?
        .join("Library/LaunchAgents");
    let label = format!("local.{PRODUCT_NAME}.core");
    let path = dir.join(format!("{label}.plist"));
    if !on {
        if path.exists() {
            fs::remove_file(path)?;
        }
        return Ok(());
    }
    let xml = |path: &Path| {
        path.to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let program = xml(program);
    let home = xml(&home.canonicalize()?);
    // 로그인 때에도 llama-server 와 ffmpeg 를 찾는다.
    let search = xml(Path::new(&env::var_os("PATH").unwrap_or_default()));
    fs::create_dir_all(dir)?;
    fs::write(
        path,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key><array><string>{program}</string><string>core</string></array>
<key>EnvironmentVariables</key><dict>
<key>APP_HOME</key><string>{home}</string>
<key>PATH</key><string>{search}</string>
</dict>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
        ),
    )
}

#[cfg(windows)]
#[path = "startup_windows.rs"]
mod windows;
#[cfg(windows)]
pub use windows::command;

#[cfg(not(windows))]
pub fn command() -> Result<(), String> {
    Err("이 명령은 Windows에서만 씁니다".into())
}
