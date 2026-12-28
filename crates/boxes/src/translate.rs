//! 줄을 묶어 엔진에 보내고, 번호로 맞춰 돌려준다.

use std::collections::BTreeMap;

use futures_util::{StreamExt, TryStreamExt, stream};
use serde_json::json;

use ports::Fail;

use crate::engine::{Engine, context};
use crate::level::{Level, ends_polite, level, surely_casual};
use crate::manual::{Levels, Manual, Translate, Work};
use crate::repeat;

/// 번역 결과. `lines` 는 입력과 같은 길이와 순서다.
#[derive(Debug)]
pub struct Translated {
    /// 번역된 줄 (원래 비었거나 끝내 답이 없으면 빈 문자열)
    pub lines: Vec<String>,
    /// 한 번 더 따로 물은 줄 수
    pub retried: usize,
    /// 다시 물어도 답이 없었던 줄의 위치 (0부터)
    pub missing: Vec<usize>,
}

/// 영상의 말을 모르는 AI 로 바꾼 뒤에 차례가 온 영상
const DEAF: &str =
    "지금 고른 번역 AI는 이 영상의 말을 모릅니다. 지시를 따르는 번역으로 바꾸고 다시 시도하세요";

const NOTHING: &str = "번역 AI가 한 줄도 옮기지 못했습니다. 다른 번역 AI를 고르고 다시 시도하세요";

/// 말투를 넣은 지시문. `own` 은 직접 쓴 글이다. `{style}` 이 없는 지시문은 지시를 받지 않는다.
fn instructed(spec: &Translate, own: Option<&str>) -> String {
    let own = own.filter(|text| !text.trim().is_empty());
    spec.prompt
        .replace("{style}", own.unwrap_or(&spec.style).trim_end())
}

/// 말투와 언어를 채운 지시문. `{source_text}` 만 남는다.
fn filled(
    manual: &Manual,
    spec: &Translate,
    from: &str,
    to: &str,
    own: Option<&str>,
) -> Result<String, Fail> {
    let from_name = manual
        .languages
        .get(from)
        .ok_or_else(|| Fail::ThisVideo(DEAF.to_owned()))?;
    let to_name = manual
        .languages
        .get(to)
        .ok_or_else(|| Fail::ThisVideo(format!("이 모델이 모르는 언어: {to}")))?;
    Ok(instructed(spec, own)
        .replace("{source_language}", from_name)
        .replace("{target_language}", to_name)
        .replace("{context_block}", ""))
}

/// `lines` 를 `from` 에서 `to` 로 번역한다. 언어는 ISO 부호. `own` 은 직접 쓴 번역 지시.
pub async fn translate(
    engine: &Engine,
    manual: &Manual,
    lines: &[String],
    from: &str,
    to: &str,
    own: Option<&str>,
) -> Result<Translated, Fail> {
    let Work::Translate(spec) = &manual.work else {
        return Err(Fail::ThisPc("번역 설명서가 아님".to_owned()));
    };
    let template = filled(manual, spec, from, to, own)?;

    let mut out = vec![String::new(); lines.len()];
    // 빌린 값을 클로저 인자로 넘기면 Send 검사가 막혀서, 가진 값으로 넘긴다.
    let active: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let trimmed = s.trim();
            // 기존 자막의 폭주한 반복이 답 길이를 다 쓰면 뒤의 번호가 빠진다.
            (!trimmed.is_empty()).then(|| (i, repeat::shorten(trimmed, repeat::RUNAWAY)))
        })
        .collect();

    let batches = active
        .chunks(spec.batch)
        .map(<[_]>::to_vec)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|chunk| ask_batch(engine, manual, spec, &template, chunk));

    let results = stream::iter(batches)
        .buffer_unordered(manual.parallel)
        .try_collect::<Vec<_>>()
        .await?;

    let mut retry = Vec::new();
    for (chunk, mut parsed) in results {
        for (n, (orig, src)) in chunk.into_iter().enumerate() {
            match parsed.remove(&(n + 1)) {
                Some(text) if !repeat::ran_away(&text) => {
                    if from == "ja" && to != "ja" && text.contains(is_kana) {
                        retry.push((orig, src, None));
                    }
                    out[orig] = text;
                }
                answer => retry.push((orig, src, answer)),
            }
        }
    }
    retry.sort_by_key(|&(orig, ..)| orig);

    let retried = retry.len();
    let mut missing = Vec::new();
    if !retry.is_empty() {
        let singles = retry.into_iter().map(|(orig, src, runaway)| {
            ask_single(engine, manual, spec, &template, orig, src, runaway)
        });
        let mut again: Vec<(usize, Option<String>)> = stream::iter(singles)
            .buffer_unordered(manual.parallel)
            .try_collect()
            .await?;
        again.sort_by_key(|&(orig, _)| orig);
        for (orig, text) in again {
            // 다시 물어도 가나가 남으면 앞뒤 줄을 보고 옮긴 첫 답을 둔다.
            let better = |text: &String| out[orig].is_empty() || !text.contains(is_kana);
            if let Some(text) = text.filter(better) {
                out[orig] = text;
            } else if out[orig].is_empty() {
                missing.push(orig);
            }
        }
    }

    // 높임은 일본어를 한국어로 옮길 때만 바로잡는다.
    let levels = spec.levels.as_ref();
    if let Some(levels) = levels.filter(|_| from == "ja" && to == "ko") {
        retone(engine, manual, spec, levels, &active, &mut out).await?;
    }

    // 답을 한 줄도 못 얻었으면 빈 자막을 된 것으로 치지 않는다. 끝에 남은 한 줄은 그럴 수 있다.
    if active.len() > 1 && out.iter().all(String::is_empty) {
        return Err(Fail::ThisVideo(NOTHING.to_owned()));
    }

    Ok(Translated {
        lines: out,
        retried,
        missing,
    })
}

fn is_kana(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ' | 'ｦ'..='ﾝ')
}

fn is_hangul(c: char) -> bool {
    matches!(c, '가'..='힣')
}

/// 원문과 높임이 어긋난 줄만 모아 말투만 바꾸게 한 번 묻는다. 반말은 틀림없는 줄만 고친다.
async fn retone(
    engine: &Engine,
    manual: &Manual,
    spec: &Translate,
    levels: &Levels,
    lines: &[(usize, String)],
    out: &mut [String],
) -> Result<(), Fail> {
    // 두 줄짜리 자막은 이어서 읽는다.
    let source: Vec<String> = lines
        .iter()
        .map(|(_, src)| src.replace('\n', " "))
        .collect();
    let mut casual = Vec::new();
    let mut polite = Vec::new();
    for (at, &(orig, _)) in lines.iter().enumerate() {
        let text = &out[orig];
        if ends_polite(text) {
            if surely_casual(&source, at) {
                casual.push((orig, text.clone()));
            }
        } else if text.contains(is_hangul) && level(&source[at]) == Some(Level::Polite) {
            polite.push((orig, text.clone()));
        }
    }
    for (wrong, template, wanted) in [
        (casual, &levels.casual, false),
        (polite, &levels.polite, true),
    ] {
        let batches = wrong
            .chunks(spec.batch)
            .map(<[_]>::to_vec)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|chunk| ask_batch(engine, manual, spec, template, chunk));
        let results = stream::iter(batches)
            .buffer_unordered(manual.parallel)
            .try_collect::<Vec<_>>()
            .await?;
        for (chunk, mut parsed) in results {
            for (n, (orig, _)) in chunk.into_iter().enumerate() {
                let fixed = |text: &String| ends_polite(text) == wanted && !repeat::ran_away(text);
                if let Some(text) = parsed.remove(&(n + 1)).filter(fixed) {
                    out[orig] = text;
                }
            }
        }
    }
    Ok(())
}

/// 한 묶음을 물어 번호별 답을 받는다.
async fn ask_batch(
    engine: &Engine,
    manual: &Manual,
    spec: &Translate,
    template: &str,
    chunk: Vec<(usize, String)>,
) -> Result<(Vec<(usize, String)>, BTreeMap<usize, String>), Fail> {
    let numbered: String = chunk
        .iter()
        .enumerate()
        .map(|(n, (_, text))| format!("<{}> {text}", n + 1))
        .collect::<Vec<_>>()
        .join("\n");
    let content = ask(engine, manual, spec, template, &numbered, false).await?;
    Ok((chunk, parse_answer(&content)))
}

/// 빠진 줄과 가나가 남은 줄은 따로 묻고, 폭주한 답은 반복을 막아 다시 묻는다.
async fn ask_single(
    engine: &Engine,
    manual: &Manual,
    spec: &Translate,
    template: &str,
    orig: usize,
    src: String,
    runaway: Option<String>,
) -> Result<(usize, Option<String>), Fail> {
    let numbered = format!("<1> {src}");
    let mut text = runaway;
    if text.is_none() {
        let content = ask(engine, manual, spec, template, &numbered, false).await?;
        text = parse_answer(&content).remove(&1);
    }
    if text.as_deref().is_some_and(repeat::ran_away) {
        let content = ask(engine, manual, spec, template, &numbered, true).await?;
        text = parse_answer(&content).remove(&1).or(text);
    }
    Ok((
        orig,
        text.map(|text| repeat::shorten(&text, repeat::RUNAWAY)),
    ))
}

async fn ask(
    engine: &Engine,
    manual: &Manual,
    spec: &Translate,
    template: &str,
    numbered: &str,
    dry: bool,
) -> Result<String, Fail> {
    let prompt = template.replace("{source_text}", numbered);
    let mut body = json!({
        "messages": [{"role": "user", "content": prompt}],
        "temperature": spec.temperature,
        "seed": spec.seed,
        "top_k": spec.top_k,
        "top_p": spec.top_p,
        "max_tokens": manual.max_tokens,
        // 늘 생각부터 하는 모델도 답을 바로 쓰게 한다.
        "reasoning_budget_tokens": 0,
    });
    if !spec.stop.is_empty() {
        body["stop"] = json!(spec.stop);
    }
    if !spec.chat_template_kwargs.is_empty() {
        body["chat_template_kwargs"] = json!(spec.chat_template_kwargs);
    }
    if dry {
        repeat::add_dry(&mut body);
    }
    engine
        .chat(&body)
        .await
        .map_err(|e| context(e, "번역 실패"))
}

/// `<번호> 글` 형식을 다음 `<번호>` 또는 끝까지 읽는다. 모델이 `<12]` 나 `<12)` 로 잘못 닫은
/// 것도 번호다. 놓치면 그 글이 앞줄의 자막에 붙는다.
fn parse_answer(text: &str) -> BTreeMap<usize, String> {
    let bytes = text.as_bytes();
    let mut tags = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > start
                && j < bytes.len()
                && matches!(bytes[j], b'>' | b']' | b')')
                && let Ok(num) = text[start..j].parse::<usize>()
            {
                tags.push((i, j + 1, num));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }

    let mut map = BTreeMap::new();
    for (idx, &(_, content_start, num)) in tags.iter().enumerate() {
        let end = tags.get(idx + 1).map_or(text.len(), |&(s, _, _)| s);
        let body = text[content_start..end].trim();
        if !body.is_empty() {
            map.insert(num, body.to_owned());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_words_take_the_place_of_the_style() {
        let text = include_str!("../../../boxes/translate-9b-q4.toml");
        let Work::Translate(spec) = Manual::parse(text, "q4").unwrap().work else {
            panic!()
        };
        let usual = instructed(&spec, None);
        assert!(usual.contains(spec.style.trim_end()) && !usual.contains("{style}"));
        assert_eq!(instructed(&spec, Some("  ")), usual);
        let own = instructed(&spec, Some("MINE"));
        assert_eq!(own, usual.replace(spec.style.trim_end(), "MINE"));
    }

    #[test]
    fn a_prompt_without_style_is_sent_as_the_model_wants_it() {
        let text = include_str!("../../../boxes/translate-plamo-8b.toml");
        let manual = Manual::parse(text, "plamo").unwrap();
        let Work::Translate(spec) = &manual.work else {
            panic!()
        };
        let prompt = filled(&manual, spec, "ja", "ko", Some("MINE")).unwrap();
        assert_eq!(
            prompt,
            "<|plamo:tag|>dataset<|plamo:msg|>translation\
             <|plamo:tag|>input<|plamo:key|>lang<|plamo:val|>ja<|plamo:msg|>{source_text}\
             <|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>ko<|plamo:msg|>"
        );
    }

    #[test]
    fn parses_out_of_order_missing_and_multiline_answers() {
        let raw = "<3> 셋째 줄\n<1> 첫째 줄\n이어진 줄\n";
        let got = parse_answer(raw);
        assert_eq!(got.len(), 2);
        assert_eq!(got.get(&1).map(String::as_str), Some("첫째 줄\n이어진 줄"));
        assert!(!got.contains_key(&2));
        assert_eq!(got.get(&3).map(String::as_str), Some("셋째 줄"));
    }

    #[test]
    fn a_wrongly_closed_number_is_still_a_number() {
        let got = parse_answer("<1> 첫째\n<2] 둘째\n<3) 셋째 (<3 좋아)");
        let lines: Vec<_> = got.values().map(String::as_str).collect();
        assert_eq!(lines, ["첫째", "둘째", "셋째 (<3 좋아)"]);
    }
}
