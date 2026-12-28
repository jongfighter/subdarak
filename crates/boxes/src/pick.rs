//! 적은 글에서 어느 모델인지 알아내고, 저장소의 파일 가운데 받을 것을 고른다.

use std::collections::BTreeMap;

pub(crate) const NO_MODEL: &str = "그런 모델이 없습니다";
const NO_GGUF: &str = "GGUF 파일이 없는 모델입니다";
const SPLIT_ONLY: &str = "나뉜 파일만 있는 모델입니다";
const NO_QUANT: &str = "그런 양자화의 파일이 없습니다";
const NO_FILE: &str = "그런 파일이 없습니다";

/// 파일이 카드 메모리의 이만큼 이하여야 들어간다.
pub(crate) const SHARE: f64 = 0.7;

/// 이름에 이것이 있으면 번역할 모델이 아니다. 대소문자를 가린다.
const EXTRAS: [&str; 6] = ["mmproj", "mtp-", "dflash-", "eagle3-", "dspark-", "imatrix"];
/// 지금 엔진이 읽지 못하는 형식. 대소문자를 가리지 않는다.
const UNREAD: [&str; 2] = ["q4_0_4_", "q4_0_8_"];

#[derive(Debug, PartialEq)]
pub(crate) enum Wanted {
    /// 모델 폴더에 있는 파일
    Local(String),
    /// Hugging Face 의 저장소. `file` 은 저장소 안의 위치.
    Repo {
        name: String,
        quant: Option<String>,
        file: Option<String>,
    },
}

/// `만든이/이름`, `만든이/이름:양자화`, 저장소나 그 안의 파일 주소, 파일 이름
pub(crate) fn read(text: &str) -> Result<Wanted, String> {
    let none = || NO_MODEL.to_owned();
    let text = text.trim().split('?').next().unwrap_or_default();
    let full = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    let rest = full.unwrap_or(text);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let address = rest
        .strip_prefix("huggingface.co/")
        .or_else(|| rest.strip_prefix("hf.co/"));
    if full.is_some() && address.is_none() {
        return Err(none());
    }
    let path = address.unwrap_or(text).trim_end_matches('/');
    if address.is_none() && !path.contains('/') && is_gguf(path) {
        return Ok(Wanted::Local(path.to_owned()));
    }
    let parts: Vec<&str> = path.split('/').collect();
    let [owner, name, rest @ ..] = parts.as_slice() else {
        return Err(none());
    };
    let (name, quant) = name.split_once(':').unwrap_or((name, ""));
    let file = match rest {
        [] => None,
        ["blob" | "resolve", _, file @ ..] if !file.is_empty() => Some(file.join("/")),
        _ if address.is_some() => None,
        _ => return Err(none()),
    };
    let plain = |part: &str| {
        let known = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        !part.is_empty() && !part.starts_with('.') && part.chars().all(known)
    };
    if !plain(owner) || !plain(name) {
        return Err(none());
    }
    Ok(Wanted::Repo {
        name: format!("{owner}/{name}"),
        quant: (!quant.is_empty()).then(|| quant.to_owned()),
        file,
    })
}

fn is_gguf(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".gguf")
}

/// 폴더를 뗀 이름
pub(crate) fn base(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

/// `-00001-of-00003` 처럼 나뉜 것이면 번호 앞의 이름
fn part_of(name: &str) -> Option<&str> {
    name.match_indices("-of-").find_map(|(at, _)| {
        let (set, number) = name[..at].rsplit_once('-')?;
        (number.len() == 5 && number.bytes().all(|b| b.is_ascii_digit())).then_some(set)
    })
}

/// 번역할 모델이 아니거나 엔진이 못 읽는 것
fn extra(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    EXTRAS.iter().any(|word| name.contains(word)) || UNREAD.iter().any(|word| lower.contains(word))
}

/// 줄이지 않은 것
fn wide(name: &str) -> bool {
    let words = ["f16", "fp16", "bf16", "f32"];
    words.iter().any(|word| has_word(name, word))
}

/// 온전한 낱말로 들어 있나. `Q4_K` 는 `Q4_K_M` 에 걸리지 않는다.
fn has_word(name: &str, word: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.strip_suffix(".gguf").unwrap_or(&name);
    let word = word.to_ascii_lowercase();
    name.match_indices(&word).any(|(at, _)| {
        let before = name[..at].chars().next_back();
        let after = name[at + word.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphanumeric())
            && !after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

pub(crate) fn fits(size: u64, card_mib: u64) -> bool {
    size as f64 <= card_mib as f64 * 1024.0 * 1024.0 * SHARE
}

pub(crate) fn too_big(which: &str, size: u64) -> String {
    let gb = size as f64 / 1e9;
    format!("이 그래픽카드에는 큽니다. {which} {gb:.1}GB입니다")
}

/// 저장소의 파일 (위치, 크기) 가운데 받을 것. 양자화를 안 적었으면 들어가는 가장 큰 것.
pub(crate) fn choose(
    files: &[(String, u64)],
    quant: Option<&str>,
    file: Option<&str>,
    card_mib: u64,
) -> Result<(String, u64), String> {
    let all: Vec<&(String, u64)> = files.iter().filter(|(name, _)| is_gguf(name)).collect();
    let Some(largest) = all.iter().map(|(_, size)| *size).max() else {
        return Err(NO_GGUF.to_owned());
    };
    if let Some(file) = file {
        let Some(&(name, size)) = all.iter().find(|(name, _)| name == file) else {
            return Err(NO_FILE.to_owned());
        };
        return if part_of(base(name)).is_some() {
            Err(SPLIT_ONLY.to_owned())
        } else if fits(*size, card_mib) {
            Ok((name.clone(), *size))
        } else {
            Err(too_big("그 파일은", *size))
        };
    }
    let mut pool: Vec<&(String, u64)> = all
        .iter()
        .copied()
        .filter(|(name, size)| {
            let name = base(name);
            !extra(name) && part_of(name).is_none() && size.saturating_mul(20) >= largest
        })
        .collect();
    let divided = |quant: Option<&str>| {
        all.iter().any(|(name, _)| {
            let name = base(name);
            part_of(name).is_some() && quant.is_none_or(|quant| has_word(name, quant))
        })
    };
    if pool.is_empty() {
        let why = if divided(None) { SPLIT_ONLY } else { NO_GGUF };
        return Err(why.to_owned());
    }
    match quant {
        Some(quant) => {
            pool.retain(|(name, _)| has_word(base(name), quant));
            if pool.is_empty() {
                let why = if divided(Some(quant)) {
                    SPLIT_ONLY
                } else {
                    NO_QUANT
                };
                return Err(why.to_owned());
            }
        }
        None => {
            pool.retain(|(name, _)| !wide(base(name)));
            // 나뉜 것은 묶음마다 크기를 더한다.
            let mut sets: BTreeMap<&str, u64> = BTreeMap::new();
            for (name, size) in &all {
                if let Some(set) = part_of(name) {
                    *sets.entry(set).or_default() += size;
                }
            }
            let single = pool.iter().map(|(name, size)| (name.as_str(), *size));
            let top = single
                .chain(sets.iter().map(|(set, size)| (*set, *size)))
                .filter(|(name, _)| has_word(base(name), "Q8_0"))
                .map(|(_, size)| size)
                .max();
            pool.retain(|(_, size)| top.is_none_or(|top| *size <= top));
            // 더 좋은 것이 나뉜 파일로만 있으면 작은 것을 말없이 고르지 않는다.
            let sizes = pool.iter().map(|(_, size)| *size);
            let picked = sizes.filter(|size| fits(*size, card_mib)).max();
            let better = sets.iter().any(|(set, &size)| {
                let name = base(set);
                !extra(name)
                    && !wide(name)
                    && top.is_none_or(|top| size <= top)
                    && picked.is_none_or(|picked| size > picked)
                    && fits(size, card_mib)
            });
            if better {
                return Err(SPLIT_ONLY.to_owned());
            }
        }
    }
    let Some(smallest) = pool.iter().map(|(_, size)| *size).min() else {
        return Err(NO_QUANT.to_owned());
    };
    let which = match quant {
        Some(_) => "그 파일은",
        None => "가장 작은 파일이",
    };
    pool.into_iter()
        .filter(|(_, size)| fits(*size, card_mib))
        .max_by_key(|(_, size)| *size)
        .cloned()
        .ok_or_else(|| too_big(which, smallest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(files: &[(&str, u64)]) -> Vec<(String, u64)> {
        let file = |&(name, size): &(&str, u64)| (name.to_owned(), size);
        files.iter().map(file).collect()
    }

    #[test]
    fn the_written_name_leads_to_the_file_that_fits_the_card() {
        let repo = |quant: Option<&str>, file: Option<&str>| Wanted::Repo {
            name: "maker/name".into(),
            quant: quant.map(Into::into),
            file: file.map(Into::into),
        };
        for text in [
            " maker/name ",
            "https://huggingface.co/maker/name/tree/main",
            "hf.co/maker/name?library=gguf",
        ] {
            assert_eq!(read(text), Ok(repo(None, None)), "{text}");
        }
        assert_eq!(read("maker/name:Q5_K_M"), Ok(repo(Some("Q5_K_M"), None)));
        let inside = "https://huggingface.co/maker/name/resolve/main/sub/x.gguf?download=true";
        assert_eq!(read(inside), Ok(repo(None, Some("sub/x.gguf"))));
        assert_eq!(read("x.gguf"), Ok(Wanted::Local("x.gguf".into())));
        assert!(read("name").is_err() && read("https://example.com/maker/name").is_err());

        // 진짜 저장소의 목록을 줄인 것
        let usual = list(&[
            ("Qwen3.5-9B-BF16.gguf", 18407321728),
            ("Qwen3.5-9B-Q4_0.gguf", 5551599968),
            ("Qwen3.5-9B-Q4_1.gguf", 6022541664),
            ("Qwen3.5-9B-Q4_K_M.gguf", 5868826976),
            ("Qwen3.5-9B-Q6_K.gguf", 7684551008),
            ("Qwen3.5-9B-Q8_0.gguf", 9786061152),
            ("Qwen3.5-9B-UD-Q6_K_XL.gguf", 8987439456),
            ("Qwen3.5-9B-UD-Q8_K_XL.gguf", 13245182304),
            ("mmproj-F16.gguf", 918165984),
        ]);
        let got = |files: &[(String, u64)], quant: Option<&str>, gb: u64| {
            choose(files, quant, None, gb * 1024).map(|(name, _)| name)
        };
        for (gb, file) in [
            (8, "Qwen3.5-9B-Q4_K_M.gguf"),
            (12, "Qwen3.5-9B-UD-Q6_K_XL.gguf"),
            (16, "Qwen3.5-9B-Q8_0.gguf"),
            (24, "Qwen3.5-9B-Q8_0.gguf"),
        ] {
            assert_eq!(got(&usual, None, gb), Ok(file.to_owned()), "{gb}GB");
        }
        let q4 = got(&usual, Some("q4_k_m"), 16);
        assert_eq!(q4, Ok("Qwen3.5-9B-Q4_K_M.gguf".to_owned()));
        assert_eq!(got(&usual, Some("Q4_K"), 16), Err(NO_QUANT.to_owned()));

        // 이름에 MTP 가 든 모델은 남는다.
        let named = list(&[
            ("Qwen3.5-9B.i1-MTP-Q4_K_M.gguf", 5939590816),
            ("Qwen3.5-9B-MTP-Q8_0.gguf", 9786078880),
            ("source/imatrix.gguf", 8719584),
        ]);
        let name = Ok("Qwen3.5-9B.i1-MTP-Q4_K_M.gguf".to_owned());
        assert_eq!(got(&named, None, 8), name);
        assert_eq!(got(&named, Some("Q4_K_M"), 8), name);

        // 작은 덤 파일(FastMTP, eagle3)은 고르지 않는다.
        let fast = list(&[
            ("Qwen3.8-27B-FastMTP-32K.gguf", 903453952),
            ("Qwen3.8-27B-IQ2_M.gguf", 10319906944),
            ("Qwen3.8-27B-Q8_K_P.gguf", 31457990784),
        ]);
        let big = too_big("가장 작은 파일이", 10319906944);
        assert_eq!(got(&fast, None, 8), Err(big));
        assert_eq!(got(&fast, None, 16), Ok("Qwen3.8-27B-IQ2_M.gguf".into()));
        let eagle = list(&[
            ("eagle3-gpt-oss-20b-Q8_0.gguf", 921488000),
            ("gpt-oss-20b-MXFP4.gguf", 12109566624),
        ]);
        assert_eq!(got(&eagle, None, 24), Ok("gpt-oss-20b-MXFP4.gguf".into()));

        // 지금 엔진이 읽지 못하는 Q4_0_8_8 은 더 커도 고르지 않는다.
        let unread = list(&[
            ("Gemma-10B-IQ4_XS.gguf", 5866745376),
            ("Gemma-10B-Q4_0_8_8.gguf", 5889281568),
        ]);
        assert_eq!(got(&unread, None, 8), Ok("Gemma-10B-IQ4_XS.gguf".into()));

        let parts = list(&[
            ("gpt-oss-120b-MXFP4-00001-of-00002.gguf", 39815566336),
            ("gpt-oss-120b-MXFP4-00002-of-00002.gguf", 23571779104),
        ]);
        assert_eq!(got(&parts, None, 16), Err(SPLIT_ONLY.to_owned()));
        let none = list(&[("model.safetensors", 100)]);
        assert_eq!(got(&none, None, 16), Err(NO_GGUF.to_owned()));
    }
}
