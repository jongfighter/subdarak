//! 자막 줄을 읽기 편하게 다듬기: 합치고, 나누고, 끝을 늘리고, 두 줄로 바꾼다.

use ports::Line;

const MIN_DUR: f64 = 1.0;
const CPS: f64 = 12.0;
const MAX_DUR: f64 = 7.0;
const GAP: f64 = 0.05;
/// 화면 한 줄의 너비. 넓은 글자가 1, 나머지가 0.5.
const WIDE: f64 = 20.0;

/// 번역한 자막. 합치기, 나누기, 끝 늘리기, 줄 바꾸기 차례다.
pub(crate) fn translated(lines: &mut Vec<Line>) {
    join(lines);
    *lines = lines.drain(..).flat_map(split).collect();
    readable(lines);
    for line in lines {
        wrap(&mut line.text);
    }
}

/// 끝 시각만 늘린다. 최소 1초, 초당 12자, 이 규칙으로 최대 7초, 다음 줄 시작 0.05초 전까지.
pub(crate) fn readable(lines: &mut [Line]) {
    for i in 0..lines.len() {
        let chars = lines[i].text.chars().filter(|c| !c.is_whitespace()).count();
        let dur = (chars as f64 / CPS).clamp(MIN_DUR, MAX_DUR);
        let mut target = lines[i].start + dur;
        if let Some(next) = lines.get(i + 1) {
            target = target.min(next.start - GAP);
        }
        if target > lines[i].end {
            lines[i].end = target;
        }
    }
}

/// 1초가 안 되는 줄이 끼면, 끝나지 않은 문장은 바로 이어지는 줄과 합친다.
fn join(lines: &mut Vec<Line>) {
    let ms = |seconds: f64| (seconds * 1000.0).round() as i64;
    let short = |line: &Line| ms(line.end) - ms(line.start) < ms(MIN_DUR);
    lines.dedup_by(|next, line| {
        let together = (short(line) || short(next))
            // 겹친 줄은 두 사람의 말이다.
            && (0..=300).contains(&(ms(next.start) - ms(line.end)))
            && !ends_sentence(&line.text)
            && !line.text.contains('\n')
            && !next.text.contains('\n')
            // 줄표로 시작하면 다른 사람의 말이다.
            && !next.text.starts_with('-')
            && width(&line.text) + 0.5 + width(&next.text) <= 2.0 * WIDE
            && ms(next.end) - ms(line.start) <= ms(MAX_DUR);
        if together {
            line.text = format!("{} {}", line.text, next.text);
            line.end = next.end;
        }
        together
    });
}

/// 두 줄에 안 들어가는 글은 빈칸에서 나누고 시간은 너비에 비례해 준다.
fn split(line: Line) -> Vec<Line> {
    let count = (width(&line.text) / (2.0 * WIDE)).ceil() as usize;
    if count < 2 || line.text.contains('\n') {
        return vec![line];
    }
    let mut parts = Vec::new();
    let mut rest = line.text.as_str();
    for left in (2..=count).rev() {
        let aim = width(rest) / left as f64;
        let Some((head, tail)) = break_at(rest, aim, f64::INFINITY) else {
            break;
        };
        parts.push(head);
        rest = tail;
    }
    parts.push(rest);
    let total: f64 = parts.iter().map(|part| width(part)).sum();
    let seconds = |part: &str| (line.end - line.start) * width(part) / total;
    // 1초가 안 되는 조각이 생기면 나누지 않는다.
    if parts.iter().any(|part| seconds(part) < MIN_DUR) {
        return vec![line];
    }
    let mut at = line.start;
    parts
        .iter()
        .map(|part| {
            let start = at;
            at += seconds(part);
            Line {
                start,
                end: at,
                text: (*part).to_owned(),
            }
        })
        .collect()
}

/// 한 줄을 넘는 글은 가운데에 가까운 빈칸에서 한 번 바꾼다. 이미 두 줄인 글은 둔다.
fn wrap(text: &mut String) {
    let all = width(text);
    if all > WIDE
        && !text.contains('\n')
        && let Some((head, tail)) = break_at(text, all / 2.0, WIDE)
    {
        *text = format!("{head}\n{tail}");
    }
}

/// 빈칸 하나에서 둘로 가른다. 두 쪽이 `most` 안에 드는 자리 가운데 앞 너비가 `aim` 에 가까운 곳.
/// 문장 끝 뒤는 너비 6, 쉼표 뒤는 3만큼 더 가깝게 친다.
fn break_at(text: &str, aim: f64, most: f64) -> Option<(&str, &str)> {
    text.match_indices(' ')
        .map(|(at, _)| (text[..at].trim_end(), text[at..].trim_start()))
        .filter(|(head, tail)| !head.is_empty() && !tail.is_empty())
        .map(|(head, tail)| {
            let nearer = if head.ends_with([',', '，', '、']) {
                3.0
            } else if ends_sentence(head) && !abbreviated(head) {
                6.0
            } else {
                0.0
            };
            let over = width(head) > most || width(tail) > most;
            (over, (width(head) - aim).abs() - nearer, head, tail)
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, head, tail)| (head, tail))
}

/// 닫는 따옴표와 괄호를 뗀 끝이 문장 끝 부호인가
fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(|c| "\"'”’」』）)]】》〉".contains(c))
        .ends_with(|c| ".!?…。！？~".contains(c))
}

/// `Mr.` `No.` 처럼 로마자 세 글자 이하 뒤의 마침표
fn abbreviated(text: &str) -> bool {
    text.strip_suffix('.').is_some_and(|word| {
        let letters = word.chars().rev().take_while(char::is_ascii_alphabetic);
        (1..=3).contains(&letters.count())
    })
}

fn width(text: &str) -> f64 {
    text.chars()
        .map(|c| if is_wide(c) { 1.0 } else { 0.5 })
        .sum()
}

/// 한글, 한자, 가나, 전각 부호처럼 두 칸을 차지하는 글자
fn is_wide(c: char) -> bool {
    matches!(
        c,
        '\u{1100}'..='\u{115F}'
            | '\u{2E80}'..='\u{A4CF}'
            | '\u{AC00}'..='\u{D7A3}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF00}'..='\u{FF60}'
            | '\u{FFE0}'..='\u{FFE6}'
            | '\u{20000}'..='\u{3FFFD}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, end: f64, text: &str) -> Line {
        Line {
            start,
            end,
            text: text.into(),
        }
    }

    #[test]
    fn 읽기_편하게_끝만_늘린다() {
        let mut cues = vec![
            // 최소 1초
            line(0.0, 0.2, "응"),
            // 초당 12자 (24자 -> 2.0초)
            line(1.5, 2.0, &"가".repeat(24)),
            // 다음 줄 0.05초 전까지만
            line(4.0, 4.2, &"나".repeat(36)),
            // 최대 7초
            line(5.0, 5.5, &"다".repeat(200)),
            // 이미 더 긴 줄은 그대로
            line(20.0, 30.0, "짧아"),
        ];
        readable(&mut cues);
        let starts: Vec<f64> = cues.iter().map(|c| c.start).collect();
        assert_eq!(starts, [0.0, 1.5, 4.0, 5.0, 20.0]);
        for (cue, end) in cues.iter().zip([1.0, 3.5, 4.95, 12.0, 30.0]) {
            assert!((cue.end - end).abs() < 1e-9, "{} != {end}", cue.end);
        }
    }

    #[test]
    fn 짧게_끊긴_말은_합친다() {
        let mut lines = vec![
            line(0.0, 0.5, "나는"),
            line(0.6, 1.0, "어제"),
            line(1.3, 1.9, "학교에 갔어."),
            // 끝난 문장, 겹친 줄, 0.3초 넘게 떨어진 줄, 이미 두 줄인 글은 그대로
            line(2.0, 2.5, "그래서"),
            line(2.4, 2.9, "뭐"),
            line(3.3, 3.7, "- 응\n- 아니"),
            line(3.8, 6.0, "됐어"),
        ];
        translated(&mut lines);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        let kept = ["그래서", "뭐", "- 응\n- 아니", "됐어"];
        assert_eq!(texts[0], "나는 어제 학교에 갔어.");
        assert_eq!(texts[1..], kept);
        assert_eq!((lines[0].start, lines[0].end), (0.0, 1.9));
    }

    #[test]
    fn 긴_글은_나누고_두_줄로_바꾼다() {
        let long = "오늘 아침에는 비가 정말 많이 내려서 길이 온통 물바다였는데, \
                    점심때가 지나니까 거짓말처럼 하늘이 맑게 개어 버렸어.";
        let mut lines = vec![
            line(0.0, 8.0, long),
            // `Mr.` 뒤는 문장 끝이 아니라서 가운데에 가까운 빈칸에서 바꾼다.
            line(9.0, 12.0, "어제는 퇴근길에 Mr. 김하고 둘이서 저녁 늦게까지"),
        ];
        translated(&mut lines);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "오늘 아침에는 비가 정말 많이\n내려서 길이 온통 물바다였는데,",
                "점심때가 지나니까 거짓말처럼\n하늘이 맑게 개어 버렸어.",
                "어제는 퇴근길에 Mr. 김하고\n둘이서 저녁 늦게까지",
            ]
        );
        assert_eq!(lines[0].end, lines[1].start);
        assert!((lines[1].end - 8.0).abs() < 1e-9);
    }
}
