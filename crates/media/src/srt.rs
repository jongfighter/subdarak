//! SRT 자막 읽고 쓰기, 읽기 편한 길이로 늘리기, 말 판별.

use std::borrow::Cow;
use std::fmt::Write;

use ports::Line;

const MIN_DUR: f64 = 0.7;
const CPS: f64 = 12.0;
const MAX_DUR: f64 = 7.0;
const GAP: f64 = 0.05;

/// 바이트에서 SRT 자막을 읽는다. 깨진 시각 줄이 있는 블록은 건너뛴다.
pub fn parse(bytes: &[u8]) -> Vec<Line> {
    let decoded = decode(bytes);
    let text = decoded.strip_prefix('\u{feff}').unwrap_or(&decoded);
    let normalized = text
        .replace("\r\r\n", "\n")
        .replace("\r\n", "\n")
        .replace('\r', "\n");

    let mut cues = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    for line in normalized.split('\n').chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if let Some(cue) = parse_block(&block) {
                cues.push(cue);
            }
            block.clear();
        } else {
            block.push(line);
        }
    }
    cues
}

/// 표준 SRT 문자열로 만든다. 1번부터 매기고 빈 글은 뺀다.
pub fn render(cues: &[Line]) -> String {
    let mut out = String::new();
    let mut index = 1usize;
    for cue in cues {
        if cue.text.trim().is_empty() {
            continue;
        }
        if index > 1 {
            out.push_str("\n\n");
        }
        writeln!(out, "{index}").expect("String write cannot fail");
        write!(
            out,
            "{} --> {}\n{}",
            format_ts(cue.start),
            format_ts(cue.end),
            cue.text
        )
        .expect("String write cannot fail");
        index += 1;
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// 끝 시각만 늘린다. 최소 0.7초, 초당 12자, 이 규칙으로 최대 7초, 다음 줄 시작 0.05초 전까지.
pub fn readable(cues: &mut [Line]) {
    for i in 0..cues.len() {
        let chars = cues[i].text.chars().filter(|c| !c.is_whitespace()).count();
        let dur = (chars as f64 / CPS).clamp(MIN_DUR, MAX_DUR);
        let mut target = cues[i].start + dur;
        if let Some(next) = cues.get(i + 1) {
            target = target.min(next.start - GAP);
        }
        if target > cues[i].end {
            cues[i].end = target;
        }
    }
}

/// 가나, 한자, 로마자, 한글 가운데 한글 음절이 절반보다 많은지 본다.
pub fn is_korean(cues: &[Line]) -> bool {
    let mut hangul = 0usize;
    let mut letters = 0usize;
    for cue in cues {
        for c in cue.text.chars() {
            if is_hangul(c) {
                hangul += 1;
                letters += 1;
            } else if is_kana(c) || is_kanji(c) || is_latin(c) {
                letters += 1;
            }
        }
    }
    hangul * 2 > letters
}

/// 자막의 말. 글로 알 수 있는 한국어, 일본어, 영어만.
pub fn language(cues: &[Line]) -> Option<&'static str> {
    if is_korean(cues) {
        return Some("ko");
    }
    let lines_with = |found: fn(&str) -> bool| cues.iter().filter(|c| found(&c.text)).count();
    if lines_with(|text| text.chars().any(is_kana)) * 2 > cues.len() {
        return Some("ja");
    }
    // 영어 자막은 흔한 낱말이 든 줄이 많다.
    (lines_with(has_english_word) * 5 >= cues.len() * 2 && !cues.is_empty()).then_some("en")
}

fn has_english_word(text: &str) -> bool {
    const WORDS: &[&str] = &[
        "the", "you", "i", "i'm", "it", "it's", "is", "are", "and", "that", "this", "what", "my",
        "your", "have", "with", "not", "don't", "how", "why", "here", "there", "just", "yes",
    ];
    text.replace('\u{2019}', "'")
        .split(|c: char| !c.is_ascii_alphabetic() && c != '\'')
        .any(|word| WORDS.iter().any(|w| word.eq_ignore_ascii_case(w)))
}

fn decode(bytes: &[u8]) -> Cow<'_, str> {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[bom_len..]).0;
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(s);
    }
    // encoding_rs 에서 EUC_KR 이 CP949 다.
    let (cp, cp_err) = encoding_rs::EUC_KR.decode_without_bom_handling(bytes);
    let (sjis, sjis_err) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes);
    match (cp_err, sjis_err) {
        (false, true) => cp,
        (true, false) => sjis,
        _ if has_common_cp949_hangul(bytes) => cp,
        _ => sjis,
    }
}

// Shift_JIS 가나·한자(0x81..=0x9F)는 CP949 확장 한글과 겹치므로 상용 한글 영역으로 가린다.
fn has_common_cp949_hangul(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            i += 1;
        } else if i + 1 < bytes.len() {
            if (0xB0..=0xC8).contains(&b) && (0xA1..=0xFE).contains(&bytes[i + 1]) {
                return true;
            }
            i += 2;
        } else {
            break;
        }
    }
    false
}

fn parse_block(lines: &[&str]) -> Option<Line> {
    if lines.is_empty() {
        return None;
    }
    let ((start, end), text_lines) = if let Some(t) = parse_timing(lines[0]) {
        (t, &lines[1..])
    } else if lines.len() >= 2 {
        (parse_timing(lines[1])?, &lines[2..])
    } else {
        return None;
    };
    let text = text_lines
        .iter()
        .map(|l| strip_tags(l).trim().to_string())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Some(Line { start, end, text })
}

fn parse_timing(line: &str) -> Option<(f64, f64)> {
    let (left, right) = line.split_once("-->")?;
    let start = parse_ts(left.trim())?;
    let end = parse_ts(right.split_whitespace().next()?)?;
    (end >= start).then_some((start, end))
}

/// `시:분:초` 나 `분:초`. 초 뒤의 `,밀리초` 는 없어도 된다.
fn parse_ts(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec_part) = match parts[..] {
        [h, m, sec] => (parse_digits(h)?, m, sec),
        [m, sec] => (0, m, sec),
        _ => return None,
    };
    let m = parse_digits(m)?;
    let (sec_str, frac_str) = sec_part.split_once([',', '.']).unwrap_or((sec_part, "0"));
    let sec = parse_digits(sec_str)?;
    if m >= 60 || sec >= 60 || !(1..=3).contains(&frac_str.len()) {
        return None;
    }
    let frac = parse_digits(frac_str)?;
    let ms = match frac_str.len() {
        1 => frac * 100,
        2 => frac * 10,
        _ => frac,
    };
    Some((h * 3600 + m * 60 + sec) as f64 + ms as f64 / 1000.0)
}

fn parse_digits(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn format_ts(secs: f64) -> String {
    let total_ms = (secs.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

fn strip_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if c == '<' || c == '{' {
            let close = if c == '<' { '>' } else { '}' };
            let after = &rest[1..];
            let starts_tag = after
                .chars()
                .next()
                .is_some_and(|n| n.is_ascii_alphabetic() || n == '/' || (c == '{' && n == '\\'));
            if starts_tag && let Some(end) = after.find(close) {
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7A3}')
}

fn is_kana(c: char) -> bool {
    matches!(
        c,
        '\u{3040}'..='\u{309F}'
            | '\u{30A0}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{FF66}'..='\u{FF9F}'
    )
}

fn is_kanji(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2FA1F}'
    )
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c, '\u{00C0}'..='\u{024F}' if c != '\u{00D7}' && c != '\u{00F7}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 지저분한_파일을_읽는다() {
        let messy = "\u{feff}00:00:01.500 --> 00:00:03,000\r\n\
            <i>{\\an8}안녕</i>\r\n두 줄째\r\n\r\n\
            99\r\n\
            00:00:04.000 --> broken\r\n\
            버려질 줄\r\n\r\n\
            7\r\n\
            00:00:05,200 --> 00:00:06.100\r\n\
            a < b {123}\r\n\r\n\
            00:07 --> 01:08.250\r\r\n\
            짧은 시각\r\r\n";
        let cues = parse(messy.as_bytes());
        assert_eq!(cues.len(), 3);
        assert_eq!((cues[2].start, cues[2].end), (7.0, 68.25));
        assert_eq!(cues[2].text, "짧은 시각");
        assert_eq!(
            cues[0],
            Line {
                start: 1.5,
                end: 3.0,
                text: "안녕\n두 줄째".into(),
            }
        );
        assert_eq!(cues[1].text, "a < b {123}");
        assert!(is_korean(&cues));

        let mut utf16 = vec![0xFF, 0xFE];
        for u in "1\n00:00:00,000 --> 00:00:01,000\n반가워\n".encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(parse(&utf16)[0].text, "반가워");

        let (cp949, _, _) =
            encoding_rs::EUC_KR.encode("1\n00:00:00,000 --> 00:00:01,000\n안녕하세요\n");
        let ko = parse(&cp949);
        assert_eq!(ko[0].text, "안녕하세요");
        assert!(is_korean(&ko));

        let (sjis, _, _) =
            encoding_rs::SHIFT_JIS.encode("1\n00:00:00,000 --> 00:00:01,000\nこんにちは\n");
        let ja = parse(&sjis);
        assert_eq!(ja[0].text, "こんにちは");
        assert!(!is_korean(&ja));
    }

    #[test]
    fn 읽기_편하게_끝만_늘린다() {
        let mut cues = vec![
            // 최소 0.7초
            Line {
                start: 0.0,
                end: 0.2,
                text: "응".into(),
            },
            // 초당 12자 (24자 -> 2.0초)
            Line {
                start: 1.0,
                end: 1.5,
                text: "가".repeat(24),
            },
            // 다음 줄 0.05초 전까지만
            Line {
                start: 4.0,
                end: 4.2,
                text: "나".repeat(36),
            },
            // 최대 7초
            Line {
                start: 5.0,
                end: 5.5,
                text: "다".repeat(200),
            },
            // 이미 더 긴 줄은 그대로
            Line {
                start: 20.0,
                end: 30.0,
                text: "짧아".into(),
            },
        ];
        readable(&mut cues);
        let starts: Vec<f64> = cues.iter().map(|c| c.start).collect();
        let ends: Vec<f64> = cues.iter().map(|c| c.end).collect();
        assert_eq!(starts, vec![0.0, 1.0, 4.0, 5.0, 20.0]);
        assert!((ends[0] - 0.7).abs() < 1e-9);
        assert!((ends[1] - 3.0).abs() < 1e-9);
        assert!((ends[2] - 4.95).abs() < 1e-9);
        assert!((ends[3] - 12.0).abs() < 1e-9);
        assert!((ends[4] - 30.0).abs() < 1e-9);
    }

    #[test]
    fn 쓰고_다시_읽으면_같다() {
        let input = vec![
            Line {
                start: 0.5,
                end: 2.0,
                text: "첫 줄\n둘째 줄".into(),
            },
            Line {
                start: 3.0,
                end: 4.0,
                text: "   ".into(),
            },
            Line {
                start: 59.999,
                end: 61.25,
                text: "마지막".into(),
            },
        ];
        let rendered = render(&input);
        assert!(!rendered.contains('\r'));
        assert!(rendered.starts_with("1\n00:00:00,500 --> 00:00:02,000\n"));
        assert!(rendered.contains("\n\n2\n00:00:59,999 --> 00:01:01,250\n마지막\n"));

        let parsed = parse(rendered.as_bytes());
        assert_eq!(parsed, vec![input[0].clone(), input[2].clone()]);
    }
}
