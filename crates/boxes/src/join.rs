//! 이어지는 조각을 붙여 한 번 더 듣고, 그 글을 조각마다 나눈다.
//! 짧게 자른 조각은 앞뒤를 몰라 잘못 듣는다.

use std::ops::Range;

use futures_util::{StreamExt, TryStreamExt, stream};
use ports::{Fail, Line, Piece};

use crate::engine::Engine;
use crate::listen::ask_sound;
use crate::manual::{Join, Listen, Manual};

const RATE: f64 = 16_000.0;

/// 둘 이상 이어진 묶음마다 다시 듣고 그 줄들의 글을 바꾼다. 나누지 못하면 처음 글을 둔다.
pub(crate) async fn again(
    engine: &Engine,
    manual: &Manual,
    listen: &Listen,
    join: &Join,
    language: &str,
    pieces: &[Piece],
    lines: &mut [Line],
) -> Result<(), Fail> {
    let groups = groups(pieces, join);
    // 번호만 클로저 인자로 넘긴다(빌린 값을 넘기면 Send 검사가 막힌다).
    let asks = (0..groups.len()).map(|n| {
        let group = &pieces[groups[n].clone()];
        ask_group(engine, manual, listen, language, n, group)
    });
    let heard: Vec<(usize, String)> = stream::iter(asks)
        .buffer_unordered(manual.parallel)
        .try_collect()
        .await?;
    for (n, text) in heard {
        let lines = &mut lines[groups[n].clone()];
        let parts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        if let Some(texts) = divide(&parts, &text) {
            for (line, text) in lines.iter_mut().zip(texts) {
                line.text = text;
            }
        }
    }
    Ok(())
}

async fn ask_group(
    engine: &Engine,
    manual: &Manual,
    listen: &Listen,
    language: &str,
    n: usize,
    pieces: &[Piece],
) -> Result<(usize, String), Fail> {
    let sound = sound(pieces);
    let text = ask_sound(engine, manual, listen, language, &sound, pieces[0].start).await?;
    Ok((n, text))
}

/// 앞 조각과의 사이가 `gap` 안이고 묶음이 `most` 를 넘지 않으면 잇는다. 둘 이상 묶인 것만 낸다.
fn groups(pieces: &[Piece], join: &Join) -> Vec<Range<usize>> {
    let mut groups = Vec::new();
    let mut first = 0;
    for n in 1..=pieces.len() {
        let together = n < pieces.len()
            && pieces[n].start - pieces[n - 1].end <= join.gap
            && pieces[n].end - pieces[first].start <= join.most;
        if !together {
            if n - first > 1 {
                groups.push(first..n);
            }
            first = n;
        }
    }
    groups
}

/// 조각 소리를 제 시각에 놓고 사이는 빈 소리로 채운다. 앞뒤 여유가 겹친 곳은 한 번만 넣는다.
fn sound(pieces: &[Piece]) -> Vec<i16> {
    let mut out = Vec::new();
    for piece in pieces {
        let at = ((piece.start - pieces[0].start) * RATE).round() as usize;
        if at > out.len() {
            out.resize(at, 0);
        }
        let twice = (out.len() - at).min(piece.sound.len());
        out.extend_from_slice(&piece.sound[twice..]);
    }
    out
}

/// 뒤 조각의 첫머리에 두는 여는 부호
const OPENING: &str = "\"「『（(“‘¿¡$¥￥€£₩【《〈[";

/// 이어 들은 글 `joined` 를 조각마다의 처음 글 `parts` 에 맞춰 나눈다.
/// 두 글이 너무 다르면 없다. 글자를 받지 못한 조각은 처음 글 그대로다.
fn divide(parts: &[&str], joined: &str) -> Option<Vec<String>> {
    // 견주는 것은 글자뿐이다. `owners` 는 처음 글의 글자가 몇 번째 조각의 것인지.
    let (owners, first): (Vec<usize>, Vec<char>) = parts
        .iter()
        .enumerate()
        .flat_map(|(n, part)| part.chars().map(move |c| (n, c)))
        .filter(|(_, c)| c.is_alphanumeric())
        .unzip();
    let text: Vec<char> = joined.chars().collect();
    let (places, second): (Vec<usize>, Vec<char>) = text
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, c)| c.is_alphanumeric())
        .unzip();
    if first.is_empty() || second.is_empty() {
        return None;
    }
    let pairs = common(&first, &second);
    // 함께 가진 글자가 두 글을 더한 것의 4분의 1 (비슷하기 0.5) 에 못 미친다.
    if 4 * pairs.len() < first.len() + second.len() {
        return None;
    }
    // 이어 들은 글의 글자마다 아는 주인
    let mut who = vec![None; second.len()];
    for (a, b) in pairs {
        who[b] = Some(owners[a]);
    }
    let breaks = |c: char| "。！？!?…、,".contains(c) || c.is_whitespace();
    let letters = |part| owners.iter().filter(|owner| **owner == part).count();
    let mut edges = vec![0];
    for n in 0..parts.len().saturating_sub(1) {
        // 여기까지의 조각이 가진 마지막 글자와 뒤 조각이 가진 첫 글자 사이에서 자른다.
        let left = who.iter().rposition(|who| who.is_some_and(|who| who <= n));
        let right = who.iter().position(|who| who.is_some_and(|who| who > n));
        let low = left.map_or(0, |at| places[at] + 1);
        let high = right.map_or(text.len(), |at| places[at]);
        // 앞뒤 주인 사이에 끼어 제 글자를 하나도 못 찾은 조각들. 사이의 글은 이 조각들의 것이다.
        let before = left.and_then(|at| who[at]).map_or(0, |who| who + 1);
        let after = right.and_then(|at| who[at]).unwrap_or(parts.len());
        let lost = |range: Range<usize>| range.filter(|&part| letters(part) > 0).count();
        let (all, here) = (lost(before..after), lost(before..n + 1));
        let share = if all > 0 {
            here as f64 / all as f64
        } else {
            0.5
        };
        let aim = low as f64 + (high - low) as f64 * share;
        // 문장 부호 뒤가 있으면 겨눈 곳에 가까운 데, 없으면 처음 글의 글자 수 비율
        let nearest = (low..high)
            .filter(|&at| breaks(text[at]) && !in_number(&text, at))
            .filter(|&at| at + 1 == high || !breaks(text[at + 1]))
            .map(|at| at + 1)
            .min_by(|&a, &b| (a as f64 - aim).abs().total_cmp(&(b as f64 - aim).abs()));
        let mut cut = match nearest {
            _ if all > 0 && here == 0 => low,
            _ if all > 0 && here == all => high,
            Some(at) => at,
            None if all > 0 => aim.round() as usize,
            None => {
                let (here, next) = (letters(n), letters(n + 1));
                let share = here as f64 / (here + next).max(1) as f64;
                low + ((high - low) as f64 * share).round_ties_even() as usize
            }
        };
        // 숫자 안에서 잘렸으면 숫자 끝으로 옮긴다. 뒤 조각에 남는 글자가 없으면 그대로 둔다.
        if cut > 0 && cut < text.len() && in_number(&text, cut - 1) && in_number(&text, cut) {
            let end = (cut..text.len())
                .find(|&at| !in_number(&text, at))
                .unwrap_or(text.len());
            let next = (n + 1..parts.len()).find(|&part| letters(part) > 0);
            let mut after = places.iter().zip(&who).filter(|(at, _)| **at >= end);
            if after.any(|(_, who)| who.is_some() && *who == next) {
                cut = end;
            }
        }
        edges.push(beside_marks(&text, cut).max(edges[n]));
    }
    edges.push(text.len());
    let divided = parts.iter().zip(edges.windows(2)).map(|(part, edge)| {
        let own: String = text[edge[0]..edge[1]].iter().collect();
        if own.contains(char::is_alphanumeric) {
            own.trim().to_owned()
        } else {
            (*part).to_owned()
        }
    });
    Some(divided.collect())
}

/// 숫자이거나 숫자 사이의 `,` `.` `:`
fn in_number(text: &[char], at: usize) -> bool {
    let digit = |at: usize| text.get(at).is_some_and(|c| c.is_numeric());
    digit(at) || ",.:".contains(text[at]) && at > 0 && digit(at - 1) && digit(at + 1)
}

/// 자를 자리가 부호 묶음에 닿으면 앞뒤 조각의 몫이 갈리는 곳으로 옮긴다.
/// 글자에 붙는 표시(태국말 성조)도 부호처럼 앞 조각의 것이다.
fn beside_marks(text: &[char], cut: usize) -> usize {
    let mark = |c: &&char| !c.is_alphanumeric() && !c.is_whitespace();
    // 빈칸 앞에서 잘렸으면 그 뒤의 부호(프랑스말의 ` ?`)를 본다.
    let next = cut + text[cut..].iter().take_while(|c| c.is_whitespace()).count();
    let start = next - text[..next].iter().rev().take_while(mark).count();
    let end = next + text[next..].iter().take_while(mark).count();
    let spaced = start == 0 || text[start - 1].is_whitespace();
    if start == end {
        cut
    } else if spaced && text[end - 1] == '«' {
        // 프랑스말은 여는 따옴표 뒤도 띄운다.
        start
    } else if !text.get(end).is_some_and(|c| c.is_alphanumeric()) {
        // 뒤에 글자가 붙지 않은 묶음은 닫는 것이라 앞 조각의 것이다.
        end
    } else if spaced {
        start
    } else {
        // 글자 뒤의 묶음은 여는 부호부터 뒤 조각이다. `"` 는 닫는 부호이기도 해서 되돌아가지 않는다.
        (start..end)
            .find(|&at| OPENING.contains(text[at]) && (at >= next || text[at] != '"'))
            .unwrap_or(end)
    }
}

/// 두 글에 차례대로 함께 있는 가장 긴 글자들의 자리 짝
fn common(a: &[char], b: &[char]) -> Vec<(usize, usize)> {
    let width = b.len() + 1;
    // [i * width + j] 는 a[i..] 와 b[j..] 가 함께 가진 글자 수
    let mut most = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            most[i * width + j] = if a[i] == b[j] {
                most[(i + 1) * width + j + 1] + 1
            } else {
                most[(i + 1) * width + j].max(most[i * width + j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if most[(i + 1) * width + j] >= most[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_heard_again_is_divided_back_to_the_pieces() {
        // 처음에는 낱말 가운데에서 잘렸고 잘못 들은 데가 있다
        let divided = divide(
            &["今日はいい天", "木ですね参歩に", "行きましょう"],
            "今日はいい天気ですね。散歩に行きましょう。",
        );
        let expected = ["今日はいい天", "気ですね。散歩に", "行きましょう。"];
        assert_eq!(divided.unwrap(), expected);
        // 잘못 들은 가운데 조각은 앞뒤 사이의 글을 받는다
        let divided = divide(
            &["おはよう", "木", "元気ですか"],
            "おはよう。うん。元気ですか。",
        );
        assert_eq!(divided.unwrap(), ["おはよう。", "うん。", "元気ですか。"]);
        // 이어 들은 글에 없는 짧은 말은 처음 글, 말이 없던 조각은 빈 글
        let divided = divide(
            &["아침은 먹었어", "", "네", "이제 나가자"],
            "아침은 먹었어? 이제 나가자.",
        );
        let expected = ["아침은 먹었어?", "", "네", "이제 나가자."];
        assert_eq!(divided.unwrap(), expected);
        assert_eq!(
            divide(&["창문을 열어", "주세요"], "내일 회의는 세 시입니다"),
            None
        );
        assert_eq!(divide(&["창문을 열어", "주세요"], ""), None);
    }

    #[test]
    fn marks_and_numbers_stay_with_their_words() {
        let check = |parts: [&str; 2], joined: &str, expected: [&str; 2]| {
            assert_eq!(divide(&parts, joined).unwrap(), expected, "{joined}");
        };
        let money = ["이건 얼마야", "500달러"];
        for mark in ["$", "-", "-$", "“", "\"..."] {
            let joined = format!("이건 얼마야 {mark}500달러");
            check(money, &joined, ["이건 얼마야", &format!("{mark}500달러")]);
        }
        // 띄어 쓰지 않는 말, 거꾸로 선 물음표, 프랑스말의 띄운 물음표
        let japanese = ["これはいくら", "500です"];
        for mark in ["$", "“"] {
            let joined = format!("これはいくら{mark}500です");
            check(
                japanese,
                &joined,
                ["これはいくら", &format!("{mark}500です")],
            );
        }
        check(
            ["me dijo", "donde estas"],
            "me dijo ¿donde estas?",
            ["me dijo", "¿donde estas?"],
        );
        check(
            ["comment ça va", "bien merci"],
            "comment ça va ? bien merci",
            ["comment ça va ?", "bien merci"],
        );
        check(
            ["stop", "he said"],
            "\"Stop!\" he said.",
            ["\"Stop!\"", "he said."],
        );
        check(
            ["il a dit", "bonjour puis"],
            "il a dit « Bonjour » puis",
            ["il a dit", "« Bonjour » puis"],
        );
        check(
            ["이거 먹어 봤어", "아니"],
            "이거 먹어 봤어?!아니",
            ["이거 먹어 봤어?!", "아니"],
        );
        check(
            ["가격은 10", "000원이야"],
            "가격은 10,000원이야",
            ["가격은 10,000", "원이야"],
        );
        // 숫자뿐이면 옮길 데가 없다.
        check(["1,2,3", "4,5,6"], "1,2,3,4,5,6", ["1,2,3,", "4,5,6"]);
        check(["010123", "45678"], "01012345678", ["010123", "45678"]);
    }

    #[test]
    fn close_pieces_are_joined_and_no_sample_is_heard_twice() {
        let piece = |start: f64, end: f64, value: i16| Piece {
            start,
            end,
            sound: vec![value; ((end - start) * RATE).round() as usize],
        };
        let pieces = [
            piece(1.0, 2.0, 1),
            piece(2.5, 3.0, 2),
            piece(2.9, 4.0, 3),
            // 사이가 1초를 넘는다
            piece(5.5, 6.0, 4),
            // 붙이면 20초를 넘는다
            piece(6.5, 25.7, 5),
            piece(25.7, 26.4, 6),
        ];
        let join = Join {
            gap: 1.0,
            most: 20.0,
        };
        assert_eq!(groups(&pieces, &join), [0..3, 4..6]);
        let joined = sound(&pieces[..3]);
        assert_eq!(joined.len(), 3 * 16_000);
        let at = |second: f64| joined[(second * RATE) as usize];
        assert_eq!([at(0.5), at(1.2), at(1.95), at(2.5)], [1, 0, 2, 3]);
    }
}
