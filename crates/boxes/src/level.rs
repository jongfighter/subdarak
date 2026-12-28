//! 일본어 한 줄의 끝말에서 높임을 가린다.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    Polite,
    Casual,
}

/// 토막 어디에 있어도 존댓말이다.
const POLITE: [&str; 16] = [
    "です",
    "ます",
    "ました",
    "ません",
    "でした",
    "ましょ",
    "ください",
    "下さい",
    "ございま",
    "でしょう",
    "いらっしゃ",
    "ごめんなさい",
    "おやすみなさい",
    "おかえりなさい",
    "お帰りなさい",
    "どうぞ",
];

/// 토막이 이것만 되풀이해도 존댓말이다.
const YES: [&str; 3] = ["はい", "ええ", "いいえ"];

/// 이웃으로 보는 앞뒤 줄 수
const NEAR: usize = 6;

/// 토막이 이렇게 끝나면 반말이다.
const CASUAL: [&str; 30] = [
    "だ",
    "よ",
    "ね",
    "ねえ",
    "の",
    "さ",
    "ぞ",
    "ぜ",
    "わ",
    "な",
    "なあ",
    "じゃん",
    "い",
    "る",
    "た",
    "う",
    "く",
    "す",
    "む",
    "ぬ",
    "つ",
    "ぶ",
    "ぐ",
    "か",
    "っけ",
    "もん",
    "うん",
    "ごめん",
    "ろ",
    "て",
];

/// 문장 부호에서 끊고 둘레의 쉼표와 낫표를 뗀 토막
fn parts(line: &str) -> impl DoubleEndedIterator<Item = &str> {
    line.split(['。', '！', '？', '!', '?', '…'])
        .map(|part| part.trim_matches([' ', '　', '、', ',', '「', '」']))
        .filter(|part| !part.is_empty())
}

/// 높임을 알 수 있는 마지막 토막이 정한다. 그런 토막이 없으면 `None`.
pub(crate) fn level(line: &str) -> Option<Level> {
    // 쉼표로 끝난 줄의 마지막 토막은 말이 끝나지 않았다.
    let open = line.trim_end().ends_with(['、', ',']);
    let body = line.trim_end_matches([' ', '、', ',']);
    let mut found = None;
    for part in parts(line) {
        // 이 말들에 든 `ます`, `います`, `ました` 는 높임이 아니다.
        let plain = ["ますます", "いますぐ", "覚ま", "だま", "励ま"]
            .iter()
            .fold(part.to_owned(), |text, word| text.replace(word, ""));
        if POLITE.iter().any(|word| plain.contains(word)) || only_yes(part) {
            found = Some(Level::Polite);
        } else if !(open && body.ends_with(part)) && CASUAL.iter().any(|end| part.ends_with(end)) {
            found = Some(Level::Casual);
        }
    }
    found
}

/// 앞뒤 줄까지 보아 반말이 틀림없는가. `て`, `い` 로 끝나는 말은 존댓말 자리에도 나와서 뺀다.
pub(crate) fn surely_casual(lines: &[String], at: usize) -> bool {
    let line = &lines[at];
    let loose = parts(line)
        .next_back()
        .is_some_and(|part| part.ends_with(['て', 'い']));
    if loose || level(line) != Some(Level::Casual) {
        return false;
    }
    let before = &lines[at.saturating_sub(NEAR)..at];
    let after = &lines[at + 1..lines.len().min(at + 1 + NEAR)];
    let near: Vec<Level> = before
        .iter()
        .chain(after)
        .filter_map(|line| level(line))
        .collect();
    let polite = near.iter().filter(|&&found| found == Level::Polite).count();
    near.is_empty() || polite * 2 < near.len()
}

/// 한국어 번역이 존댓말로 끝나는가
pub(crate) fn ends_polite(text: &str) -> bool {
    let body = text.trim_end_matches(['.', '?', '!', '…', '~', ',', '"', '\'', ' ']);
    // "합니까" 는 존댓말이고 "그러니까" 는 아니다. 앞 글자의 받침이 ㅂ(17번째)인지 본다.
    let asks = body
        .strip_suffix("니까")
        .and_then(|rest| rest.chars().last())
        .is_some_and(|c| ('가'..='힣').contains(&c) && (c as u32 - '가' as u32) % 28 == 17);
    asks || ["요", "니다", "시오", "죠"]
        .iter()
        .any(|end| body.ends_with(end))
        || body.rsplit([' ', ',', '.']).next() == Some("네")
}

fn only_yes(part: &str) -> bool {
    let text = part.replace('、', "");
    let mut rest = text.as_str();
    while let Some(next) = YES.iter().find_map(|word| rest.strip_prefix(word)) {
        rest = next;
    }
    rest.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casual_is_sure_only_by_its_ending_and_its_neighbours() {
        let talk = ["もう帰るよ。", "早く来て。", "そうだね。"].map(str::to_owned);
        assert!(surely_casual(&talk, 0) && !surely_casual(&talk, 1));
        let office = ["おはようございます。", "そうだね。", "失礼します。"].map(str::to_owned);
        assert!(!surely_casual(&office, 1));
    }

    #[test]
    fn the_last_part_that_shows_a_level_decides() {
        let (polite, casual) = (Some(Level::Polite), Some(Level::Casual));
        assert_eq!(level("今日は暑いですね。"), polite);
        assert_eq!(level("もう帰るよ。"), casual);
        assert_eq!(level("東京駅"), None);
        assert_eq!(level("すみません。でも先に行くね。"), casual);
        assert_eq!(level("駅まで歩いて、"), None);
        assert_eq!(level("「ごめんなさい」"), polite);
        assert_eq!(level("ますます暑くなるね。"), casual);
        assert!(ends_polite("지금 가요?") && ends_polite("알겠어, 네."));
        assert!(ends_polite("어디 갑니까?") && !ends_polite("비 오니까."));
        assert!(!ends_polite("날씨 좋네."));
    }
}
