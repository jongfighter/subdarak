//! llama-server 를 띄우고, 준비될 때까지 기다리고, 말을 걸고, 끈다.

use std::fs::File;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use contract::Kind;
use ports::Fail;
use serde_json::Value;
use tokio::process::{Child, Command};

use crate::find::Found;
use crate::leftover;
use crate::manual::Manual;

/// 이만큼 답이 없으면 엔진이 막힌 것으로 본다.
const SILENCE: Duration = Duration::from_secs(300);

/// 엔진이 켜지지 않을 때 먼저 하는 말. 다음 줄은 자세한 까닭.
const NOT_STARTED: &str = "자막을 만드는 프로그램이 켜지지 않습니다. subdarak을 다시 설치해 보세요";

/// 이 모델의 파일, 문맥, 대화 양식을 엔진이 받지 못할 때 남기는 말
const REFUSED: [&str; 3] = [
    "error loading model",
    "failed to create context",
    "chat template parsing error",
];

/// 일마다 따로 두는 pid 파일. 기록은 같은 이름의 `.log` 다.
pub fn pid_file(home: &Path, kind: Kind) -> PathBuf {
    home.join(match kind {
        Kind::Listen => "engine-listen.pid",
        Kind::Translate => "engine-translate.pid",
    })
}

/// 띄워 둔 엔진들의 pid
pub fn pids(home: &Path) -> Vec<u32> {
    [Kind::Listen, Kind::Translate]
        .into_iter()
        .filter_map(|kind| leftover::pid(&pid_file(home, kind)))
        .collect()
}

pub struct Engine {
    /// 뜰 때 말한, 쓰는 카드의 빈 메모리 (MiB)
    pub free: Option<f64>,
    /// 끝나면 `None`. 값이 사라질 때도 함께 끈다(kill_on_drop).
    server: Mutex<Option<Child>>,
    client: reqwest::Client,
    url: String,
    log: PathBuf,
    pid_file: PathBuf,
}

impl Engine {
    /// 띄우고 준비될 때까지 기다린다. 엔진의 말과 pid 는 [`pid_file`] 의 자리에 남는다.
    pub async fn start(found: &Found, manual: &Manual, home: &Path) -> Result<Self, Fail> {
        let fail =
            |e: std::io::Error| Fail::ThisPc(format!("{NOT_STARTED}\n엔진을 띄우지 못함: {e}"));
        let pid_file = pid_file(home, manual.kind());
        let log = pid_file.with_extension("log");
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(fail)?
            .port();
        let out = File::create(&log).map_err(fail)?;
        let mut cmd = Command::new(&found.program);
        // 모델 파일은 이 폴더 기준의 짧은 이름으로 준다.
        cmd.current_dir(&found.models).arg("-m").arg(&found.model);
        match &found.sound {
            Some(sound) => cmd.arg("--mmproj").arg(sound),
            None => cmd.arg("--no-mmproj"),
        };
        if manual.kv_unified {
            cmd.arg("--kv-unified");
        }
        if let Some(kind) = &manual.kv_type {
            cmd.args(["-ctk", kind, "-ctv", kind]);
        }
        if let Some(template) = &manual.chat_template {
            cmd.args(["--chat-template", template]);
        }
        cmd.args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["-np", &manual.parallel.to_string()])
            .args(["-c", &manual.context.to_string()])
            .args(["-ngl", "99", "--offline"])
            // 지난 물음을 RAM 에 쌓지 않는다.
            .args(["--cache-ram", "0"])
            // 이만큼 적어야 쓰는 카드의 빈 메모리가 나온다.
            .args(["-lv", "4"])
            // 브라우저에 열린 다른 웹 페이지가 엔진을 부려 쓰지 못하게 한다.
            .env("LLAMA_ARG_CORS_ORIGINS", "localhost")
            .stdin(Stdio::null())
            .stdout(out.try_clone().map_err(fail)?)
            .stderr(out)
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut server = cmd.spawn().map_err(fail)?;
        if let Some(pid) = server.id() {
            let program = found
                .program
                .canonicalize()
                .unwrap_or(found.program.clone());
            leftover::write(&pid_file, pid, &program).map_err(fail)?;
        }

        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}");
        let health = format!("{url}/health");
        loop {
            if let Some(status) = server.try_wait().map_err(fail)? {
                let text = std::fs::read(&log).map_err(fail)?;
                let text = String::from_utf8_lossy(&text);
                if let Some(line) = full_card(&text) {
                    return Err(Fail::ThisPc(format!(
                        "그래픽카드 메모리가 모자랍니다. 더 작은 AI를 고르거나 게임이나 다른 AI 프로그램을 끄고 이어서를 누르세요\n{line} (기록: {})",
                        log.display()
                    )));
                }
                let broken = ["gguf_init", "model is corrupted or incomplete"];
                // `vk::` 는 그래픽카드 드라이버의 탈이라 AI 를 바꿔도 낫지 않는다.
                let refused = !text.contains("vk::") && REFUSED.iter().any(|w| text.contains(w));
                let first = if broken.iter().any(|words| text.contains(words)) {
                    "AI 파일이 깨졌습니다. 모델 폴더에서 지우고 다시 받으세요"
                } else if refused {
                    "이 AI는 여기서 돌지 않습니다. 다른 AI를 고르세요"
                } else {
                    NOT_STARTED
                };
                return Err(Fail::ThisPc(format!(
                    "{first}\n엔진이 뜨지 못함 ({status}): {} (기록: {})",
                    reason(&text),
                    log.display()
                )));
            }
            let ready = client
                .get(&health)
                .timeout(Duration::from_secs(2))
                .send()
                .await;
            if ready.is_ok_and(|r| r.status().is_success()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let said = std::fs::read(&log).map_err(fail)?;
        Ok(Self {
            free: free_mib(&String::from_utf8_lossy(&said)),
            server: Mutex::new(Some(server)),
            client,
            url,
            log,
            pid_file,
        })
    }

    /// 한 번 묻고 답의 글을 받는다. 엔진이 죽었거나 막혔거나 5xx 면 [`Fail::Engine`],
    /// 그 물음 하나에 대한 오류 답(4xx)이면 [`Fail::ThisVideo`].
    pub async fn chat(&self, body: &Value) -> Result<String, Fail> {
        match self.message(body).await?["content"].as_str() {
            Some(text) => Ok(text.to_owned()),
            None => Err(Fail::ThisVideo("답에 글이 없음".to_owned())),
        }
    }

    /// [`Engine::chat`] 과 같고, 답의 칸을 모두 받는다.
    pub async fn message(&self, body: &Value) -> Result<Value, Fail> {
        let url = format!("{}/v1/chat/completions", self.url);
        let sent = self
            .client
            .post(url)
            .json(body)
            .timeout(SILENCE)
            .send()
            .await;
        let reply = match sent {
            Ok(reply) => reply,
            Err(e) if e.is_timeout() => return Err(self.down("5분 동안 답이 없음".to_owned())),
            Err(e) => return Err(self.down(format!("엔진이 답하지 않음: {e}"))),
        };
        let status = reply.status();
        let answer: Result<Value, _> = reply.json().await;
        if !status.is_success() {
            let message = answer
                .as_ref()
                .ok()
                .and_then(|a| a["error"]["message"].as_str());
            let reason = message.map_or(status.to_string(), str::to_owned);
            let reason = format!("엔진의 오류 답: {reason}");
            // 5xx 는 엔진의 탈이라 다시 띄운다. 4xx 는 그 물음의 탈이다.
            return Err(if status.is_server_error() {
                self.down(reason)
            } else {
                Fail::ThisVideo(reason)
            });
        }
        let mut answer = answer.map_err(|e| self.down(format!("답을 읽지 못함: {e}")))?;
        Ok(answer["choices"][0]["message"].take())
    }

    /// 끄고, 프로세스가 정말 끝난 뒤에 돌아온다.
    pub async fn stop(&self) {
        let child = self.server.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(mut child) = child {
            let _ = child.kill().await;
        }
        let _ = std::fs::remove_file(&self.pid_file);
    }

    fn down(&self, why: String) -> Fail {
        let mut server = self.server.lock().unwrap_or_else(|e| e.into_inner());
        let ended = match server.as_mut().map(Child::try_wait) {
            Some(Ok(Some(status))) => format!(", 엔진이 끝남 ({status})"),
            _ => String::new(),
        };
        Fail::Engine(format!("{why}{ended} (기록: {})", self.log.display()))
    }
}

/// 어느 일 때문에 실패했는지 앞에 붙인다.
pub fn context(fail: Fail, what: &str) -> Fail {
    match fail {
        Fail::ThisVideo(m) => Fail::ThisVideo(format!("{what}: {m}")),
        Fail::ThisPc(m) => Fail::ThisPc(format!("{what}: {m}")),
        Fail::Engine(m) => Fail::Engine(format!("{what}: {m}")),
        Fail::Away => Fail::Away,
    }
}

/// `using device … - N MiB free` 의 N. 카드가 여럿이면 가장 큰 것.
fn free_mib(log: &str) -> Option<f64> {
    log.lines()
        .filter_map(|line| {
            let (_, free) = line.split_once("using device ")?.1.rsplit_once(" - ")?;
            free.strip_suffix(" MiB free")?.parse().ok()
        })
        .reduce(f64::max)
}

/// 그래픽카드 메모리를 얻지 못했다는 줄
fn full_card(log: &str) -> Option<&str> {
    log.lines()
        .find(|l| l.contains("unable to allocate") || l.contains("failed to allocate"))
        .map(str::trim)
}

/// 기록에서 까닭이 적힌 줄. 마지막 줄은 대개 "끝낸다"는 말뿐이다.
fn reason(log: &str) -> &str {
    log.lines()
        .find(|l| l.contains("gguf_init") || l.contains("error loading model"))
        .or_else(|| log.lines().rfind(|l| !l.trim().is_empty()))
        .unwrap_or("남긴 말 없음")
        .trim()
}
