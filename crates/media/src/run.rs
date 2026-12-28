//! ffmpeg 한 번 띄우기: 정한 곳부터 16 kHz 모노 s16 을 뽑고, 어떻게 끝났는지 알려 준다.
//! 읽지 않으면 ffmpeg 가 알아서 기다린다.

use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex};

use ports::Fail;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;

use crate::avi;
use crate::lang;
use crate::loose::{self, Loose};

/// 표본 속도 (Hz).
pub const SAMPLE_RATE: u32 = 16_000;

/// 컨테이너가 깨지면 ffmpeg 는 오류 없이 다음 멀쩡한 곳으로 건너뛰고, `aresample` 이 그 사이를
/// 무음으로 채운다. 앞 조각의 끝(0번)에서 0.5초 넘게 떨어진 조각을 만나면 두 시각을 말하게 한다.
/// 시계가 1초 넘게 되돌아가거나 한 시간 넘게 뛰면 이어 붙인 파일이다. 어긋난 만큼(1번) 당겨 잇는다.
const CLOCK: &str = "asetpts='\
    st(1,if(between(T+ld(1),ld(0)-1,ld(0)+3600),ld(1),ld(0)-T));\
    if(gt(T+ld(1)-ld(0),0.5),print(ld(0))+print(T+ld(1)));\
    st(0,T+ld(1)+NB_SAMPLES/SR);\
    PTS+ld(1)/TB'";

/// ffmpeg 가 말한 줄 중 필요한 것만 남긴다. (`-loglevel level+info` 라 줄마다 등급이 붙는다)
#[derive(Debug, Default)]
pub(crate) struct Tail {
    /// 마지막 오류 줄 (등급 앞 꼬리표는 뗀다).
    last: String,
    pub no_stream: bool,
    /// 오류 줄이 하나라도 있었나. 끝이 0으로 나와도 파일이 잘렸을 수 있다.
    pub errors: bool,
    /// 자료 손상이 아닌 파일 읽기 실패. ffmpeg 는 이러고도 0으로 끝날 수 있다.
    pub io_error: bool,
    pub no_decoder: bool,
    pub truncated: bool,
    /// 컨테이너가 말한 영상 길이(초).
    pub duration: Option<f64>,
    marks: Arc<Mutex<Marks>>,
    changed: bool,
}

/// 돌면서 [`CLOCK`] 가 찍은 시각(초).
#[derive(Debug, Default, Clone)]
pub(crate) struct Marks {
    /// 말없이 건너뛴 곳의 시작과 끝, 번갈아.
    pub gaps: Vec<f64>,
    /// 채널 수가 바뀐 곳. ffmpeg 가 필터를 새로 만들어 이 뒤의 시각은 모두 틀리다.
    pub changed: Option<f64>,
}

impl Tail {
    fn feed(&mut self, line: &str) {
        let line = line.trim();
        if line.contains("matches no streams") {
            self.no_stream = true;
        }
        if let Some(i) = line.find("[error] ").or_else(|| line.find("[fatal] ")) {
            let msg = line[i + 8..].trim();
            self.errors = true;
            self.io_error |= [
                "Input/output error",
                "No such file or directory",
                "Permission denied",
                "Device not configured",
                "No space left on device",
                "Stale file handle",
            ]
            .iter()
            .any(|message| msg.contains(message));
            let lower = msg.to_ascii_lowercase();
            self.no_decoder |= lower.contains("decoder")
                && (lower.contains("not found") || lower.contains("no decoder found"));
            self.truncated |= msg.contains("File ended prematurely")
                || msg.contains("partial file")
                || msg == "End of file";
            // 안내 문구는 이유가 아니다.
            if !msg.is_empty() && !msg.starts_with("To ignore this") {
                self.last = msg.to_string();
            }
        } else if self.duration.is_none()
            && let Some(rest) = line.strip_prefix("[info]")
            && let Some(rest) = rest.trim_start().strip_prefix("Duration:")
        {
            self.duration = parse_clock(rest.split(',').next().unwrap_or("").trim());
        } else if let Some((_, second)) = line.split_once("[info] ")
            && let Ok(second) = second.parse()
        {
            let mut marks = self.marks.lock().unwrap();
            if !self.changed {
                marks.gaps.push(second);
            } else if second > 0.0 && marks.changed.is_none() {
                marks.changed = Some(second);
            }
        } else if line.contains("Reconfiguring filter graph") {
            self.changed = true;
        }
    }

    pub fn fail_text(&self, s: ExitStatus) -> String {
        let code = s.code().map_or("신호".to_string(), |c| c.to_string());
        let mut said = format!("소리를 뽑다가 ffmpeg 가 멈췄습니다 (종료 {code})");
        if !self.last.is_empty() {
            said = format!("{said}: {}", self.last);
        }
        // 파일이나 디스크를 못 읽은 것은 ffmpeg 의 말이 까닭이다.
        if self.io_error {
            said
        } else {
            format!("영상 파일을 읽을 수 없습니다. 파일이 깨졌을 수 있습니다\n{said}")
        }
    }
}

/// `HH:MM:SS.xx` 를 초로. `N/A` 면 없다.
fn parse_clock(s: &str) -> Option<f64> {
    let mut it = s.split(':');
    let h: f64 = it.next()?.parse().ok()?;
    let m: f64 = it.next()?.parse().ok()?;
    let sec: f64 = it.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// ffmpeg 가 알려 주는 머리말에서 `from` 말의 첫 소리 길 번호를 찾는다.
/// 줄 모양: `Stream #0:2[0x101](jpn): Audio: ...`
fn track_of(header: &str, from: &str) -> Option<u32> {
    header.lines().find_map(|line| {
        let stream = line.trim_start().strip_prefix("Stream #0:")?;
        let (id, _) = stream.split_once(": Audio:")?;
        let (number, tag) = id.split_once('(')?;
        lang::same(tag.strip_suffix(')')?, from).then(|| number.split('[').next()?.parse().ok())?
    })
}

fn ffmpeg_command(ffmpeg: &OsStr) -> Command {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-nostdin", "-hide_banner"])
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

fn not_run(ffmpeg: &OsStr, e: io::Error) -> Fail {
    if e.kind() == ErrorKind::NotFound {
        Fail::ThisPc(format!(
            "ffmpeg 를 찾을 수 없습니다: {}",
            ffmpeg.to_string_lossy()
        ))
    } else {
        Fail::ThisPc(format!("ffmpeg 를 실행하지 못했습니다: {e}"))
    }
}

pub(crate) fn no_sound() -> Fail {
    Fail::ThisVideo("소리가 없는 영상입니다".into())
}

/// 출력 없이 띄우면 머리말만 알려 주고 끝난다.
async fn header_of(ffmpeg: &OsStr, demuxer: &[String], input: &OsStr) -> Result<String, Fail> {
    let said = ffmpeg_command(ffmpeg)
        .args(demuxer)
        .arg("-i")
        .arg(input)
        .output()
        .await
        .map_err(|e| not_run(ffmpeg, e))?;
    Ok(String::from_utf8_lossy(&said.stderr).into_owned())
}

/// 뽑을 것. 몇 번을 다시 띄워도 같다.
pub(crate) struct Source {
    ffmpeg: OsString,
    input: OsString,
    track: String,
    /// TS 와 VOB 는 조각마다 제 시각과 머리가 있어 깨진 곳 뒤에서 스스로 다시 맞는다.
    /// 멈추지 않고 한 번에 읽는다. 값은 파일이 시작하는 시각.
    pub own_clock: Option<f64>,
    /// 조각별 시각 색인이 끝에 붙은 mp4
    pub fragments: bool,
    /// 그 컨테이너에만 주는 옵션
    demuxer: Vec<String>,
    /// 색인이 없는 mp4 면 `input` 대신 이것을 먹인다.
    pub feed: Option<Feed>,
}

pub(crate) struct Feed {
    loose: Arc<Loose>,
    config: u16,
    many: usize,
    /// 어림한 영상 길이(초)
    pub length: f64,
}

impl Source {
    /// 소리 길이 여럿이면 `from` 말의 것, 없으면 첫 길.
    pub async fn find(ffmpeg: &OsStr, video: &OsStr, from: &str) -> Result<Source, Fail> {
        // `file:` 을 붙이면 `-` 로 시작하거나 `pipe:` 같은 이름도 그냥 파일이다.
        let mut input = OsString::from("file:");
        input.push(video);

        let mut demuxer = Vec::new();
        let mut header = header_of(ffmpeg, &demuxer, &input).await?;
        // 첫머리만 깨졌으면 끝에 온전한 색인이 있다. 거기서부터 열게 한다.
        if !header.contains(": Audio:")
            && let Ok(Some(index)) = loose::index_at_end(video.as_ref())
        {
            demuxer = ["-f", "mov", "-skip_initial_bytes", &index.to_string()]
                .map(String::from)
                .to_vec();
            header = header_of(ffmpeg, &demuxer, &input).await?;
        }
        // 열지 못했거나, 색인이 반쯤 깨져 소리 길이 안 보인다.
        if !header.contains(": Audio:")
            && let Some(source) = Self::loose(ffmpeg, video).await
        {
            return Ok(source);
        }
        let track =
            track_of(&header, from).map_or_else(|| "0:a:0".to_owned(), |n| format!("0:{n}"));
        let is = |format| header.contains(&format!("Input #0, {format},"));
        if is("mpegts") {
            // 64 KiB 안에 멀쩡한 곳이 없으면 그때마다 쉬어, 0으로 찬 1 MB 에 1초가 걸린다.
            demuxer = ["-resync_size", "2147483647"].map(String::from).to_vec();
        } else if is("avi") && avi::index_is_whole(video.as_ref()) {
            // 조각에 시각이 없어 차례로 세면 깨진 곳 뒤가 모두 당겨진다. 색인대로 읽게 한다.
            demuxer = ["-fflags", "+sortdts"].map(String::from).to_vec();
        }
        let own_clock = (is("mpegts") || is("mpeg")).then(|| {
            header
                .lines()
                .find_map(|line| {
                    let (_, rest) = line.split_once(", start:")?;
                    rest.split(',').next()?.trim().parse().ok()
                })
                .unwrap_or(0.0)
        });
        Ok(Source {
            ffmpeg: ffmpeg.to_owned(),
            input,
            track,
            own_clock,
            fragments: is("mov,mp4,m4a,3gp,3g2,mj2")
                && loose::fragmented(video.as_ref()).unwrap_or(false),
            demuxer,
            feed: None,
        })
    }

    /// 색인 없이 읽는 길. mp4 가 아니면 없다. 앞을 풀어 보고 맞는 설정을 고른다.
    async fn loose(ffmpeg: &OsStr, video: &OsStr) -> Option<Source> {
        let path = PathBuf::from(video);
        let scan = tokio::task::spawn_blocking(move || Loose::scan(&path));
        let loose = Arc::new(scan.await.ok()?.ok()??);
        let source = |config, many, length| Source {
            ffmpeg: ffmpeg.to_owned(),
            input: "pipe:0".into(),
            track: "0:a:0".into(),
            own_clock: None,
            fragments: false,
            demuxer: ["-f", "flv"].map(String::from).to_vec(),
            feed: Some(Feed {
                loose: loose.clone(),
                config,
                many,
                length,
            }),
        };
        for config in loose.configs() {
            let Ok((mut run, _)) =
                Run::start(&source(config, Loose::SAMPLE, 0.0), 0.0, false).await
            else {
                continue;
            };
            let mut samples = 0;
            while let Ok(read) = run.read(SAMPLE_RATE as usize).await
                && !read.is_empty()
            {
                samples += read.len();
            }
            let seconds = samples as f64 / f64::from(SAMPLE_RATE);
            if let Some((config, length)) = loose.tune(config, seconds) {
                return Some(source(config, usize::MAX, length));
            }
        }
        None
    }
}

/// 떠 있는 ffmpeg 하나.
pub(crate) struct Run {
    child: Child,
    out: ChildStdout,
    err: JoinHandle<Tail>,
    marks: Arc<Mutex<Marks>>,
    pub strict: bool,
}

impl Run {
    /// `second` 초부터 뽑기 시작한다. `strict` 면 첫 오류에서 멈춘다.
    /// 머리말에 있던 영상 길이를 함께 준다.
    pub async fn start(
        source: &Source,
        second: f64,
        strict: bool,
    ) -> Result<(Run, Option<f64>), Fail> {
        let mut cmd = ffmpeg_command(&source.ffmpeg);
        cmd.args(["-nostats", "-loglevel", "level+info"])
            .args(&source.demuxer);
        if strict && source.own_clock.is_none() && source.feed.is_none() {
            // 오류를 지나치면 잡음이 나오고 시각도 밀릴 수 있다.
            cmd.arg("-xerror");
        }
        if second > 0.0 {
            if source.fragments {
                cmd.args(["-use_mfra_for", "dts"]);
            }
            // TS 와 VOB 에서 10초 넘게 빈 곳을 ffmpeg 가 당기지 않게 한다.
            cmd.args(["-dts_delta_threshold", "3600", "-seek2any", "1", "-ss"])
                .arg(format!("{second:.6}"));
        } else if let Some(start) = source.own_clock {
            // 늦게 시작하는 소리도 영상 처음부터 센다.
            cmd.arg("-copyts")
                .arg("-itsoffset")
                .arg(format!("{:.6}", -start));
        }
        cmd.arg("-i")
            .arg(&source.input)
            // 소리 길 하나만. 소리가 영상보다 늦게 시작하면 앞을 무음으로 채워 영상 시각을 지킨다.
            .args(["-map", &source.track, "-vn", "-ac", "1", "-ar"])
            .arg(SAMPLE_RATE.to_string())
            .arg("-af")
            // 먹이는 소리에는 시각이 없다. 표본을 세어 매긴다.
            .arg(format!(
                "{}{CLOCK},aresample=async=1:first_pts=0",
                source.feed.as_ref().map_or("", |_| "asetpts=N/SR/TB,")
            ))
            .args(["-f", "s16le", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if source.feed.is_some() {
            cmd.stdin(Stdio::piped());
        }

        let mut child = cmd.spawn().map_err(|e| not_run(&source.ffmpeg, e))?;
        if let (Some(feed), Some(mut pipe)) = (&source.feed, child.stdin.take()) {
            let (loose, config, many) = (feed.loose.clone(), feed.config, feed.many);
            let handle = Handle::current();
            // 읽는 쪽이 그만두면 쓰기가 실패해 끝난다.
            tokio::task::spawn_blocking(move || {
                loose.feed(config, many, |tag| handle.block_on(pipe.write_all(tag)))
            });
        }
        let out = child
            .stdout
            .take()
            .ok_or_else(|| Fail::ThisPc("ffmpeg 출력을 열지 못했습니다".into()))?;
        let err = child
            .stderr
            .take()
            .ok_or_else(|| Fail::ThisPc("ffmpeg 오류 출력을 열지 못했습니다".into()))?;

        // `Output #0` 까지 먼저 읽어 영상 전체 길이를 바로 알 수 있게 한다.
        let mut rd = BufReader::new(err);
        let mut tail = Tail::default();
        let mut raw = Vec::new();
        let mut saw_output = false;
        while let Ok(n) = rd.read_until(b'\n', &mut raw).await {
            if n == 0 {
                break;
            }
            let line = String::from_utf8_lossy(&raw);
            tail.feed(&line);
            let done_head = line.contains("Output #0");
            raw.clear();
            if done_head {
                saw_output = true;
                break;
            }
        }

        let duration = tail.duration;
        if tail.no_decoder {
            return Err(Fail::ThisVideo(
                "이 소리 형식을 읽을 디코더가 없습니다".into(),
            ));
        }
        if !saw_output {
            if tail.no_stream {
                return Err(no_sound());
            }
            // 처음부터 못 여는 파일이다.
            if second == 0.0
                && duration.is_none()
                && let Ok(status) = child.wait().await
                && !status.success()
            {
                return Err(Fail::ThisVideo(tail.fail_text(status)));
            }
        }

        let marks = tail.marks.clone();
        // 오류 출력을 계속 비워야 ffmpeg 가 막히지 않는다. 마지막 줄만 들고 있다.
        let err = tokio::spawn(async move {
            while let Ok(n) = rd.read_until(b'\n', &mut raw).await {
                if n == 0 {
                    break;
                }
                tail.feed(&String::from_utf8_lossy(&raw));
                raw.clear();
            }
            tail
        });

        let run = Run {
            child,
            out,
            err,
            marks,
            strict,
        };
        Ok((run, duration))
    }

    /// 다음 표본, 많아야 `max` 개. 빈 것이면 끝이다.
    pub async fn read(&mut self, max: usize) -> Result<Vec<i16>, Fail> {
        let mut bytes = vec![0u8; max * 2];
        let mut filled = 0;
        while filled < bytes.len() {
            match self.out.read(&mut bytes[filled..]).await {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) => {
                    return Err(Fail::ThisVideo(format!("소리를 읽지 못했습니다: {e}")));
                }
            }
        }
        // 짝이 안 맞는 마지막 바이트는 반쪽 표본이라 버린다.
        Ok(bytes[..filled]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect())
    }

    pub fn marks(&self) -> Marks {
        self.marks.lock().unwrap().clone()
    }

    /// 출력이 끝난 뒤에 한 번 부른다.
    pub async fn end(&mut self) -> (io::Result<ExitStatus>, Tail) {
        let status = self.child.wait().await;
        (status, (&mut self.err).await.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 오류_줄에서_이유와_소리없음을_가린다() {
        let mut t = Tail::default();
        t.feed("[error] Stream map '0:a:0' matches no streams.");
        t.feed("[error] To ignore this, add a trailing '?' to the map.\n");
        t.feed("[info] size=  874KiB time=00:00:27.95");
        assert!(t.no_stream);
        assert_eq!(t.last, "Stream map '0:a:0' matches no streams.");
    }

    #[test]
    fn 읽기_실패와_자료_손상을_구별한다() {
        let mut t = Tail::default();
        t.feed("[info]   Duration: 00:10:00.02, start: 0.000000, bitrate: 54 kb/s");
        t.feed("[matroska,webm @ 0x1] [error] File ended prematurely");
        assert!(t.errors);
        assert!(!t.io_error);
        t.feed("[in#0 @ 0x1] [error] Error during demuxing: Input/output error");
        assert!(t.io_error);
        assert_eq!(t.duration, Some(600.02));
    }
}
