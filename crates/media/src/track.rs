//! ffmpeg 머리말을 보고 받아쓸 소리 길을 고른다.

use crate::lang;

struct Track<'a> {
    number: u32,
    language: Option<&'a str>,
    default: bool,
    commentary: bool,
}

/// `-map` 에 줄 소리 길. 여럿이면 해설이 아닌 것, `from` 말의 것, 기본인 것, 앞의 것 차례로 고른다.
pub(crate) fn track_of(header: &str, from: &str) -> String {
    let tracks = tracks(header);
    let best = tracks.iter().min_by_key(|track| {
        let other = !track.language.is_some_and(|tag| lang::same(tag, from));
        (track.commentary, other, !track.default)
    });
    match best {
        Some(track) if tracks.len() > 1 => format!("0:{}", track.number),
        _ => "0:a:0".to_owned(),
    }
}

/// 줄 모양은 `Stream #0:2[0x101](jpn): Audio: ... (default)` 이고 이름은 뒤의 `title :` 줄에 있다.
fn tracks(header: &str) -> Vec<Track<'_>> {
    let mut tracks: Vec<Track> = Vec::new();
    // 지금 읽는 줄이 소리 길의 것인가
    let mut sound = false;
    for line in header.lines().map(str::trim_start) {
        if let Some(stream) = line.strip_prefix("Stream #") {
            let track = stream.strip_prefix("0:").and_then(audio);
            sound = track.is_some();
            tracks.extend(track);
        } else if sound
            && let Some((key, title)) = line.split_once(':')
            && key.trim_end() == "title"
            && let Some(track) = tracks.last_mut()
        {
            let title = title.to_lowercase();
            track.commentary |= ["commentary", "descripti", "해설", "コメンタリー"]
                .iter()
                .any(|word| title.contains(word));
        }
    }
    tracks
}

fn audio(stream: &str) -> Option<Track<'_>> {
    let (id, rest) = stream.split_once(": Audio:")?;
    let number = id.split(['[', '(']).next()?.parse().ok()?;
    let language = id
        .split_once('(')
        .and_then(|(_, tag)| tag.strip_suffix(')'));
    Some(Track {
        number,
        language,
        default: rest.contains("(default)"),
        commentary: rest.contains("(comment)") || rest.contains("(visual impaired)"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 해설이_아닌_본편을_고른다() {
        // 해설이 맨 앞, 기본은 둘째
        let many = "\
  Stream #0:0(eng): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s
    Metadata:
      title           : Director's Commentary
  Stream #0:1(jpn): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s (default)
  Stream #0:2(eng): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s (visual impaired)
  Stream #0:3(kor): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s
    Metadata:
      title           : 화면해설
  Stream #0:4(eng): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s
  Stream #0:5(eng): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s (comment)
  Stream #0:6(jpn): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s (default) (original)
    Metadata:
      title           : コメンタリー
";
        let found = ["auto", "ja", "en", "ko"].map(|from| track_of(many, from));
        assert_eq!(found, ["0:1", "0:1", "0:4", "0:1"]);
        // 말 표시가 없는 길
        let untagged = "\
  Stream #0:0: Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s (default)
  Stream #0:1(eng): Audio: pcm_s16le, 16000 Hz, mono, s16, 256 kb/s
    Metadata:
      title           : Commentary
";
        assert_eq!(track_of(untagged, "en"), "0:0");
        // 길이 하나면 해설이라도 그것이다.
        let one = "  Stream #0:1[0x2](jpn): Audio: aac, 48000 Hz (comment)\n";
        assert_eq!(track_of(one, "ja"), "0:a:0");
    }
}
