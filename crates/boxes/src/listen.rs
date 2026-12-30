//! 말 조각마다 엔진에 한 번씩 물어 시각이 있는 글을 만든다.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use contract::AUTO;
use futures_util::{StreamExt, TryStreamExt, stream};
use ports::{Fail, Line, Piece};
use serde_json::{Value, json};

use crate::engine::{Engine, context};
use crate::manual::{Listen, Manual, Work};
use crate::{join, repeat};

const RATE: u32 = 16_000;
/// 말을 알아볼 때 한 번에 묻는 조각 수
const SAMPLE: usize = 32;
/// 여기까지의 말은 뒤에 말이 없을 때만 본다. 앞에 다른 말로 된 광고가 붙은 영상이 있다.
const OPENING: f64 = 120.0;
/// 서로 다른 글자가 이만큼 있어야 말로 친다. 말이 아닌 소리는 한두 글자를 되풀이한 글이 되고, 엔진은 그것을 엉뚱한 말로 안다.
const WORDS: usize = 4;
/// 영상의 말을 모르는 AI 로 바꾼 뒤에 차례가 온 영상
const DEAF: &str = "지금 고른 전사 AI로는 이 영상을 받아 적을 수 없습니다. 여러 언어 전사로 바꾸고 다시 시도하세요";
/// 말을 알아내지 못하는 AI 로 바꾼 뒤에 차례가 온, 자동으로 시킨 영상
const NO_AUTO: &str = "지금 고른 전사 AI는 어느 말인지 알아내지 못합니다. 영상에서 쓰는 말을 골라 다시 시키거나 여러 언어 전사로 바꾸고 다시 시도하세요";

/// 조각 하나가 줄 하나다. `language` 는 ISO 부호. 시각은 조각의 시각 그대로.
/// 설명서에 `join` 이 있으면 이어지는 조각은 붙여 한 번 더 듣는다.
pub async fn transcribe(
    engine: &Engine,
    manual: &Manual,
    pieces: &[Piece],
    language: &str,
) -> Result<Vec<Line>, Fail> {
    let Work::Listen(listen) = &manual.work else {
        return Err(Fail::ThisPc("전사 설명서가 아님".to_owned()));
    };
    let name = manual
        .languages
        .get(language)
        .ok_or_else(|| Fail::ThisVideo(DEAF.to_owned()))?;

    // 번호만 클로저 인자로 넘긴다(빌린 값을 넘기면 Send 검사가 막힌다).
    let asks = (0..pieces.len()).map(|n| ask_piece(engine, manual, listen, name, n, &pieces[n]));
    let mut lines: Vec<(usize, Line)> = stream::iter(asks)
        .buffer_unordered(manual.parallel)
        .try_collect()
        .await?;
    lines.sort_by_key(|&(n, _)| n);
    let mut lines: Vec<Line> = lines.into_iter().map(|(_, line)| line).collect();
    if let Some(join) = &listen.join {
        join::again(engine, manual, listen, join, name, pieces, &mut lines).await?;
    }
    Ok(lines)
}

/// 앞의 조각들을 말을 알려 주지 않고 물어, 말다운 말이 가장 많은 말을 고른다. 말다운 것이 나오면 뒤는 묻지 않는다.
pub async fn spoken(
    engine: &Engine,
    manual: &Manual,
    pieces: &[Piece],
) -> Result<Option<String>, Fail> {
    let Work::Listen(listen) = &manual.work else {
        return Err(Fail::ThisPc("전사 설명서가 아님".to_owned()));
    };
    // `auto` 가 없는 AI 는 말을 알아보지 못하고, 무슨 말이든 시킨 말로 적어 버린다.
    if !manual.languages.contains_key(AUTO) {
        return Err(Fail::ThisVideo(NO_AUTO.to_owned()));
    }
    let (opening, rest): (Vec<&Piece>, Vec<&Piece>) =
        pieces.iter().partition(|piece| piece.start < OPENING);
    let mut found: Option<String> = None;
    for pieces in [rest, opening] {
        let mut heard = Vec::new();
        for pieces in pieces.chunks(SAMPLE) {
            let asks = (0..pieces.len()).map(|n| name_piece(engine, manual, listen, pieces[n]));
            let names: Vec<_> = stream::iter(asks)
                .buffer_unordered(manual.parallel)
                .try_collect()
                .await?;
            heard.extend(names.into_iter().flatten());
            // 헛들은 말 한 조각으로 정하지 않는다.
            if most(&heard).is_some_and(|(_, pieces)| pieces > 1) {
                break;
            }
        }
        let Some((name, count)) = most(&heard) else {
            continue;
        };
        match &found {
            None if count > 1 => return Ok(Some(name)),
            None => found = Some(name),
            // 뒤의 한 조각과 앞의 말이 다르면 어느 쪽을 헛들었는지 알 수 없다.
            Some(behind) if *behind != name => return Ok(None),
            Some(_) => {}
        }
    }
    Ok(found)
}

async fn name_piece(
    engine: &Engine,
    manual: &Manual,
    listen: &Listen,
    piece: &Piece,
) -> Result<Option<(String, usize)>, Fail> {
    let data = STANDARD.encode(wav(&piece.sound));
    let body = json!({
        "messages": [{"role": "user", "content": [
            {"type": "input_audio", "input_audio": {"data": data, "format": "wav"}}
        ]}],
        "temperature": 0,
        "max_tokens": 64,
    });
    let message = engine.message(&body).await?;
    // 엔진은 말 이름을 글이 아니라 생각 칸에 넣기도 한다.
    let text = ["reasoning_content", "content"]
        .iter()
        .filter_map(|key| message[key].as_str())
        .collect::<String>();
    Ok(named(manual, listen, &text))
}

/// 답에 적힌 말과, 받아 적은 글에 있는 서로 다른 글자의 수
fn named(manual: &Manual, listen: &Listen, text: &str) -> Option<(String, usize)> {
    let (before, _) = listen.answer_start.split_once("{language}")?;
    let text = text.trim_start().strip_prefix(before)?;
    let (code, words) = manual
        .languages
        .iter()
        .filter(|(_, known)| !known.is_empty())
        .find_map(|(code, known)| Some((code, text.strip_prefix(known.as_str())?)))?;
    let words = words.replace(&listen.text_marker, "");
    let letters: BTreeSet<char> = words.chars().filter(|c| c.is_alphanumeric()).collect();
    Some((code.clone(), letters.len()))
}

/// 말다운 말이 가장 많은 말과 그런 조각의 수. 두 조각에서 들은 말이 긴 한 조각의 말보다 앞선다.
fn most(heard: &[(String, usize)]) -> Option<(String, usize)> {
    let mut sums = BTreeMap::<&str, (usize, usize)>::new();
    for (name, letters) in heard.iter().filter(|(_, letters)| *letters >= WORDS) {
        let (sum, pieces) = sums.entry(name).or_default();
        *sum += letters;
        *pieces += 1;
    }
    sums.into_iter()
        .max_by_key(|(_, (sum, pieces))| (*pieces > 1, *sum))
        .map(|(name, (_, pieces))| (name.to_owned(), pieces))
}

async fn ask_piece(
    engine: &Engine,
    manual: &Manual,
    listen: &Listen,
    language: &str,
    n: usize,
    piece: &Piece,
) -> Result<(usize, Line), Fail> {
    let line = Line {
        start: piece.start,
        end: piece.end,
        text: ask_sound(engine, manual, listen, language, &piece.sound, piece.start).await?,
    };
    Ok((n, line))
}

/// 소리 하나를 받아 적는다. 되풀이가 폭주하면 다시 묻고, 남은 되풀이는 줄인다.
/// `language` 는 모델이 아는 언어 이름, `at` 은 영상에서 이 소리가 시작하는 초.
pub(crate) async fn ask_sound(
    engine: &Engine,
    manual: &Manual,
    listen: &Listen,
    language: &str,
    sound: &[i16],
    at: f64,
) -> Result<String, Fail> {
    let data = STANDARD.encode(wav(sound));
    let mut body = request(listen, language, &data, manual.max_tokens);
    let mut text = heard(engine, listen, &body, at).await?;
    if repeat::ran_away(&text) {
        repeat::add_dry(&mut body);
        text = heard(engine, listen, &body, at).await?;
    }
    Ok(repeat::shorten(&text, repeat::HEARD))
}

/// 받아 적기를 시키는 물음. `data` 는 base64 로 옮긴 wav.
fn request(listen: &Listen, language: &str, data: &str, max_tokens: u32) -> Value {
    let filled = |text: &str| text.replace("{language}", language);
    let mut messages = Vec::new();
    if let Some(system) = &listen.system {
        messages.push(json!({"role": "system", "content": filled(system)}));
    }
    messages.push(json!({"role": "user", "content": [
        {"type": "input_audio", "input_audio": {"data": data, "format": "wav"}}
    ]}));
    if !listen.answer_start.is_empty() {
        let start = filled(&listen.answer_start);
        messages.push(json!({"role": "assistant", "content": start}));
    }
    json!({"messages": messages, "temperature": 0, "max_tokens": max_tokens})
}

/// 답에서 글 표시 뒤의 것. 표시가 없는 모델은 답 전체가 글이다.
fn after_marker<'a>(listen: &Listen, content: &'a str) -> &'a str {
    match listen.text_marker.as_str() {
        "" => content,
        marker => content.rsplit(marker).next().unwrap_or(content),
    }
}

/// 한 번 묻고 답에서 말한 글만 받는다.
async fn heard(engine: &Engine, listen: &Listen, body: &Value, at: f64) -> Result<String, Fail> {
    let content = engine
        .chat(body)
        .await
        .map_err(|e| context(e, &format!("전사 실패 ({at:.1}초)")))?;
    Ok(words_only(after_marker(listen, &content)))
}

/// 음표로 감싼 노래는 빼고, 글자 없이 기호만 남으면 말이 없는 것으로 친다.
/// 글자 바로 뒤의 음표는 말끝에 붙은 것이라 음표만 뗀다.
fn words_only(text: &str) -> String {
    let is_note = |c| matches!(c, '♪' | '♫' | '♬' | '♩' | '🎵' | '🎶');
    let mut words = String::new();
    let mut song: Option<String> = None;
    let mut last = ' ';
    for c in text.chars() {
        match &mut song {
            _ if is_note(c) && is_note(last) => {}
            Some(_) if is_note(c) => song = None,
            None if is_note(c) && !last.is_alphanumeric() => song = Some(String::new()),
            None if is_note(c) => words.push(' '),
            Some(sung) => sung.push(c),
            None => words.push(c),
        }
        last = c;
    }
    let speaks = |text: &str| text.contains(char::is_alphanumeric);
    // 말 뒤에서 열리고 닫히지 않은 것은 노래인지 알 수 없어 남긴다.
    if let Some(rest) = song.filter(|_| speaks(&words)) {
        words += &rest;
    }
    if speaks(&words) {
        words.trim().to_owned()
    } else {
        String::new()
    }
}

/// 16 kHz 모노 16비트 wav
fn wav(samples: &[i16]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // PCM, 채널 하나
    out.extend([1, 0, 1, 0]);
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    // 샘플 하나 2바이트, 16비트
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_and_signs_are_no_speech() {
        assert_eq!(words_only("♪～"), "");
        assert_eq!(words_only("……?"), "");
        assert_eq!(words_only("♪♪ 春が来た ♪♪"), "");
        assert_eq!(words_only("♪ 春が来た"), "");
        assert_eq!(words_only("ねえ ♪ 春が来た ♪ 聞いて"), "ねえ  聞いて");
        assert_eq!(words_only("楽しい♪"), "楽しい");
        assert_eq!(words_only("楽しい♪嬉しい♪"), "楽しい 嬉しい");
        assert_eq!(words_only("楽しい！♪ また明日"), "楽しい！ また明日");
        assert_eq!(words_only("え？"), "え？");
    }

    #[test]
    fn without_an_answer_start_and_a_marker_the_whole_answer_is_the_text() {
        let text = include_str!("../../../boxes/listen-cohere.toml");
        let manual = Manual::parse(text, "listen-cohere").unwrap();
        let Work::Listen(listen) = &manual.work else {
            panic!()
        };
        let body = request(listen, "ja", "", manual.max_tokens);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], "<|clean|><|ja|>");
        assert_eq!(body["messages"][1]["role"], "user");
        assert_eq!(body["messages"].as_array().map(Vec::len), Some(2));
        assert_eq!(after_marker(listen, " こんにちは。"), " こんにちは。");
    }

    #[test]
    fn the_language_with_the_most_words_wins_and_repeated_sounds_do_not_count() {
        let text = include_str!("../../../boxes/listen-many.toml");
        let manual = Manual::parse(text, "listen-many").unwrap();
        let Work::Listen(listen) = &manual.work else {
            panic!()
        };
        let name = |text| named(&manual, listen, text);
        assert_eq!(name("language Japanese"), Some(("ja".into(), 0)));
        assert_eq!(
            name("language English<asr_text>see, see"),
            Some(("en".into(), 2))
        );
        assert_eq!(name("language None<asr_text>"), None);
        assert_eq!(name("안녕하세요"), None);
        let sound = || ("zh".to_owned(), 1);
        let mut heard = vec![sound(), sound(), sound(), sound(), sound(), sound()];
        assert_eq!(most(&heard), None);
        heard.push(("ja".into(), 5));
        assert_eq!(most(&heard), Some(("ja".into(), 1)));
        heard.extend([("zh".into(), 40), ("ja".into(), 5)]);
        assert_eq!(most(&heard), Some(("ja".into(), 2)));
    }
}
