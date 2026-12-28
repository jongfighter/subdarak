//! 모델이 같은 글자 몇 개를 답이 찰 때까지 되풀이한 것을 찾아 줄이고, 다시 물을 때 쓸 값을 더한다.

use std::ops::Range;

use serde_json::{Value, json};

/// 되풀이되는 덩이의 가장 긴 글자 수
const LONGEST: usize = 40;
/// 이만큼 이어지면 폭주다. 진짜 말의 되풀이는 이보다 적다.
pub(crate) const RUNAWAY: usize = 20;
/// 받아 적은 글은 이만큼만 이어져도 줄인다.
pub(crate) const HEARD: usize = 6;
/// 줄일 때 남기는 수
const KEEP: usize = 4;

pub(crate) fn ran_away(text: &str) -> bool {
    surplus(text, RUNAWAY).is_some()
}

/// `times` 번 이상 이어진 되풀이를 [`KEEP`] 번으로 줄인다. 폭주가 아닌 숫자는 금액 같은 것이라 둔다.
pub(crate) fn shorten(text: &str, times: usize) -> String {
    let mut text = text.to_owned();
    while let Some(range) = surplus(&text, times) {
        text.replace_range(range, "");
    }
    text
}

/// 같은 물음에 되풀이를 막는 DRY 값을 더한다.
pub(crate) fn add_dry(body: &mut Value) {
    body["dry_multiplier"] = json!(0.8);
    body["dry_base"] = json!(1.75);
    body["dry_allowed_length"] = json!(6);
}

/// 처음 만나는 긴 되풀이에서 덜어 낼 자리. 공백과 문장 부호는 글자로 세지 않는다.
fn surplus(text: &str, limit: usize) -> Option<Range<usize>> {
    let letters: Vec<(usize, char)> = text
        .char_indices()
        .filter(|(_, c)| c.is_alphanumeric())
        .collect();
    for unit in 1..=LONGEST {
        let mut i = unit;
        while i < letters.len() {
            let start = i - unit;
            while i < letters.len() && letters[i].1 == letters[i - unit].1 {
                i += 1;
            }
            let times = (i - start) / unit;
            let digits = || {
                let mut unit = letters[start..start + unit].iter();
                unit.all(|(_, c)| matches!(c, '0'..='9' | '０'..='９'))
            };
            if times >= limit && (times >= RUNAWAY || !digits()) {
                let end = |n: usize| {
                    let (at, c) = letters[start + n * unit - 1];
                    at + c.len_utf8()
                };
                return Some(end(KEEP)..end(times));
            }
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_repeat_is_cut_to_four_sooner_in_what_was_heard() {
        let real = format!("앞말 {}뒷말", "네, ".repeat(13));
        assert!(!ran_away(&real));
        assert_eq!(shorten(&real, RUNAWAY), real);
        assert_eq!(shorten(&real, HEARD), "앞말 네, 네, 네, 네, 뒷말");
        assert_eq!(
            shorten("1000000원 １００００００", HEARD),
            "1000000원 １００００００"
        );
        let long = format!("앞말 {}뒷말", "네, ".repeat(97));
        assert!(ran_away(&long));
        assert_eq!(shorten(&long, RUNAWAY), "앞말 네, 네, 네, 네, 뒷말");
        let units = format!("Then {}done. {}", "そうだ、".repeat(30), "ha".repeat(50));
        assert_eq!(
            shorten(&units, RUNAWAY),
            "Then そうだ、そうだ、そうだ、そうだ、done. hahahaha"
        );
    }
}
