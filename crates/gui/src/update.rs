//! 새 판을 묻고 까는 것은 옆의 명령이 한다. 창은 그것을 부르기만 한다.
use std::process::{Output, Stdio};

use tauri::AppHandle;
use tokio::process::Command;

use crate::program;

async fn run(words: &[&str]) -> Result<Output, String> {
    let mut command = Command::new(program()?);
    // 터미널에서 연 창이 `sudo` 를 고르지 않게 입력을 비운다.
    command.args(words).stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
        .output()
        .await
        .map_err(|e| format!("subdarak 을 실행하지 못했습니다: {e}"))
}

/// 명령이 쓴 번호. 안 되었으면 없다.
async fn number(words: &[&str]) -> Option<String> {
    let output = run(words).await.ok()?;
    let number = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !number.is_empty()).then_some(number)
}

/// 이 창이 켜진 뒤에 다른 판을 덮어 깔았다.
#[cfg(target_os = "linux")]
pub async fn replaced() -> bool {
    number(&["version"])
        .await
        .is_some_and(|disk| disk != client::contract::VERSION)
}

/// 더 새 판의 번호. 묻다가 안 되면 없는 것으로 친다.
#[tauri::command]
pub async fn newer() -> Option<String> {
    number(&["update", "--check"]).await
}

#[tauri::command]
pub async fn update(app: AppHandle) -> Result<(), String> {
    let output = run(&["update"]).await?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let reason = said.lines().map(str::trim).rfind(|line| !line.is_empty());
        return Err(match reason {
            Some(reason) => reason.to_owned(),
            None => format!("업데이트하지 못했습니다 ({})", output.status),
        });
    }
    // Windows 는 설치 파일이 창을 닫고 다시 연다.
    if cfg!(not(windows)) {
        app.restart();
    }
    Ok(())
}
