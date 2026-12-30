//! 자막에서 빠진 곳을 알리는 말: 못 읽은 소리와 못 옮긴 줄.

use ports::{Holes, Line};

/// 이만큼(초)까지 잃은 것은 말하지 않는다.
const QUIET: f64 = 60.0;
/// 앞 곳이 끝나고 이만큼(초) 안에 시작하면 한 곳으로 친다.
const NEAR: f64 = 60.0;
/// 늘어놓는 곳의 수
const SHOWN: usize = 5;

fn minute(seconds: f64) -> u32 {
    (seconds / 60.0) as u32
}

pub(crate) fn sentence(holes: &Holes) -> Option<String> {
    let lost: f64 = holes.at.iter().map(|(_, long)| long).sum();
    if lost <= QUIET {
        return None;
    }
    if lost > holes.length / 2.0 {
        return Some(format!(
            "영상이 많이 깨져 있습니다. {}분 가운데 {}분만 읽었습니다",
            minute(holes.length),
            minute(holes.length - lost)
        ));
    }
    Some(format!(
        "자막은 만들었습니다. 소리가 없거나 깨져 {}분은 비어 있습니다 ({})",
        minute(lost),
        places(&holes.at)
    ))
}

/// 말이 있는 줄인데 옮긴 글이 빈 것. `None` 은 옮기기를 시키지 않은 줄이다.
pub(crate) fn untranslated(lines: &[Line], translated: &[Option<String>]) -> Option<String> {
    let missed: Vec<_> = lines
        .iter()
        .zip(translated)
        .filter(|(line, said)| {
            line.text.chars().any(char::is_alphanumeric)
                && said.as_ref().is_some_and(|said| said.trim().is_empty())
        })
        .map(|(line, _)| (line.start, line.end - line.start))
        .collect();
    (!missed.is_empty()).then(|| {
        format!(
            "번역하지 못한 대사가 {}줄 있습니다 ({})",
            missed.len(),
            places(&missed)
        )
    })
}

/// (시작, 길이) 곳들을 분으로 늘어놓는다. 가까운 것은 하나로 치고 다섯 곳까지만.
fn places(at: &[(f64, f64)]) -> String {
    let mut places = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for &(start, long) in at {
        if start - end >= NEAR {
            places.push(format!("{}분", minute(start)));
        }
        end = start + long;
    }
    let more = places.len().saturating_sub(SHOWN);
    places.truncate(SHOWN);
    let mut list = places.join(", ");
    if more > 0 {
        list += &format!(" 외 {more}곳");
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_places_are_joined_and_only_five_are_named() {
        let said = |length, at: &[(f64, f64)]| {
            sentence(&Holes {
                length,
                at: at.to_vec(),
            })
        };
        assert_eq!(said(8919.0, &[(1500.0, 60.0)]), None);
        // 25분의 두 곳은 하나다
        let at = [
            (1529.0, 20.0),
            (1570.0, 91.0),
            (6540.0, 60.0),
            (8160.0, 90.0),
        ];
        assert_eq!(
            said(8919.0, &at).unwrap(),
            "자막은 만들었습니다. 소리가 없거나 깨져 4분은 비어 있습니다 (25분, 109분, 136분)"
        );
        let many: Vec<_> = (1..=7).map(|n| (f64::from(n) * 600.0, 20.0)).collect();
        assert_eq!(
            said(8919.0, &many).unwrap(),
            "자막은 만들었습니다. 소리가 없거나 깨져 2분은 비어 있습니다 (10분, 20분, 30분, 40분, 50분 외 2곳)"
        );
        assert_eq!(
            said(8919.0, &[(1800.0, 7119.0)]).unwrap(),
            "영상이 많이 깨져 있습니다. 148분 가운데 30분만 읽었습니다"
        );
    }

    #[test]
    fn blank_translations_of_spoken_lines_are_counted_with_their_minutes() {
        let line = |start, text: &str| Line {
            start,
            end: start + 2.0,
            text: text.into(),
        };
        let lines = [
            line(720.0, "하나"),
            line(730.0, "2"),
            line(1000.0, "…♪"),
            line(1500.0, "아직"),
            line(2100.0, "셋"),
        ];
        let blank = Some(String::new());
        // 글자나 숫자가 없는 줄과 옮기지 않은 줄은 세지 않는다.
        let said = [blank.clone(), blank.clone(), blank.clone(), None, blank];
        assert_eq!(
            untranslated(&lines, &said).unwrap(),
            "번역하지 못한 대사가 3줄 있습니다 (12분, 35분)"
        );
        assert_eq!(untranslated(&lines, &vec![Some("옮김".into()); 5]), None);
    }
}
