//! 한 말을 적는 여러 방법. 자막 이름과 영상의 소리 꼬리표에 같이 쓴다.

const NAMES: &[&[&str]] = &[
    &["ar", "ara", "arabic"],
    &["cs", "cze", "ces", "czech"],
    &["da", "dan", "danish"],
    &["de", "ger", "deu", "german"],
    &["el", "gre", "ell", "greek"],
    &["en", "eng", "english"],
    &["es", "spa", "spanish"],
    &["fa", "per", "fas", "persian"],
    &["fi", "fin", "finnish"],
    &["fil", "tgl", "filipino"],
    &["fr", "fre", "fra", "french"],
    &["hi", "hin", "hindi"],
    &["hu", "hun", "hungarian"],
    &["id", "ind", "indonesian"],
    &["it", "ita", "italian"],
    &["ja", "jpn", "japanese"],
    &["ko", "kor", "korean"],
    &["mk", "mac", "mkd", "macedonian"],
    &["ms", "may", "msa", "malay"],
    &["nl", "dut", "nld", "dutch"],
    &["pl", "pol", "polish"],
    &["pt", "por", "portuguese"],
    &["ro", "rum", "ron", "romanian"],
    &["ru", "rus", "russian"],
    &["sv", "swe", "swedish"],
    &["th", "tha", "thai"],
    &["tr", "tur", "turkish"],
    // 무슨 말인지 모르는 자막
    &["und"],
    &["vi", "vie", "vietnamese"],
    &["yue", "cantonese"],
    &["zh", "chi", "zho", "cmn", "chinese"],
];

fn row(name: &str) -> Option<usize> {
    NAMES
        .iter()
        .position(|row| row.iter().any(|n| n.eq_ignore_ascii_case(name)))
}

/// 표에 있는 이름인가
pub(crate) fn known(tag: &str) -> bool {
    row(tag).is_some()
}

/// `ko-KR` 처럼 꼬리가 붙어도 표에 있는 말인가
pub(crate) fn listed(tag: &str) -> bool {
    known(tag.split(['-', '_']).next().unwrap_or(tag))
}

/// `tag`(`jpn`, `ko-KR`, `English`)가 ISO 부호 `code` 의 말인가
pub(crate) fn same(tag: &str, code: &str) -> bool {
    let primary = tag.split(['-', '_']).next().unwrap_or(tag);
    primary.eq_ignore_ascii_case(code) || row(primary).is_some_and(|at| row(code) == Some(at))
}
