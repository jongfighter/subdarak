//! 화면에 쓰는 글: 넓은 글자를 센 줄이기, 한글 자판, 말 이름, 크기와 시간.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// 한글 자판에서 온 글자를 그 자리의 영문 키로. 영문은 Caps Lock 이어도 같게 본다.
pub fn latin(c: char) -> char {
    const HANGUL: &str = "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅋㅌㅊㅍㅠㅜㅡㅃㅉㄸㄲㅆㅒㅖ";
    const LATIN: &str = "qwertyuiopasdfghjklzxcvbnmqwertop";
    let found = HANGUL.chars().zip(LATIN.chars()).find(|(h, _)| *h == c);
    found.map_or(c.to_ascii_lowercase(), |(_, l)| l)
}

/// 폭이 0 인 글자(받침 자모, 탁점)는 앞 글자에 붙여 자른다.
fn pieces(s: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = s
        .char_indices()
        .filter(|(i, c)| *i == 0 || c.width().unwrap_or(0) > 0)
        .map(|(i, _)| i)
        .collect();
    starts.push(s.len());
    starts.windows(2).map(|w| &s[w[0]..w[1]]).collect()
}

fn take<'a>(pieces: impl Iterator<Item = &'a str>, width: usize) -> Vec<&'a str> {
    let mut used = 0;
    pieces
        .take_while(|p| {
            used += p.width();
            used <= width
        })
        .collect()
}

/// 길면 가운데를 줄인다. 앞의 제목과 뒤의 화 번호가 남는다.
pub fn middle(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let pieces = pieces(s);
    let head = width / 2;
    let front = take(pieces.iter().copied(), head).concat();
    let mut back = take(pieces.iter().rev().copied(), width - 1 - head);
    back.reverse();
    format!("{front}…{}", back.concat())
}

/// 정확히 `width` 칸으로
pub fn fit(s: &str, width: usize) -> String {
    let s = middle(s, width);
    let space = width.saturating_sub(s.width());
    s + &" ".repeat(space)
}

/// 잘리지 않게 여러 줄로. 원래의 줄바꿈은 그대로다.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for part in s.lines() {
        lines.push(String::new());
        for piece in pieces(part) {
            let line = lines.last_mut().expect("한 줄은 있다");
            if line.width() + piece.width() > width && !line.is_empty() {
                lines.push(piece.to_owned());
            } else {
                line.push_str(piece);
            }
        }
    }
    lines
}

/// 경로의 마지막 이름
pub fn file_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    if name.is_empty() { path } else { name }
}

pub fn lang_name(code: &str) -> String {
    let name = match code {
        "ja" => "일본어",
        "en" => "영어",
        "zh" => "중국어",
        "ko" => "한국어",
        "yue" => "광둥어",
        "es" => "스페인어",
        "fr" => "프랑스어",
        "de" => "독일어",
        "it" => "이탈리아어",
        "pt" => "포르투갈어",
        "ru" => "러시아어",
        "th" => "태국어",
        "vi" => "베트남어",
        "id" => "인도네시아어",
        "ar" => "아랍어",
        "hi" => "힌디어",
        "tr" => "터키어",
        "nl" => "네덜란드어",
        "pl" => "폴란드어",
        "sv" => "스웨덴어",
        "cs" => "체코어",
        "da" => "덴마크어",
        "el" => "그리스어",
        "fa" => "페르시아어",
        "fi" => "핀란드어",
        "fil" => "필리핀어",
        "hu" => "헝가리어",
        "mk" => "마케도니아어",
        "ms" => "말레이어",
        "ro" => "루마니아어",
        "auto" => "자동",
        other => other,
    };
    name.to_owned()
}

pub fn size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes >= 1024 * MB {
        format!("{:.1} GB", bytes as f64 / (1024 * MB) as f64)
    } else {
        format!("{} MB", bytes.div_ceil(MB))
    }
}

/// AI 의 크기. 창처럼 1000 씩 센다.
pub fn model_size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1}GB", bytes as f64 / 1e9)
    } else {
        format!("{}MB", bytes.div_ceil(1_000_000))
    }
}

pub fn left(seconds: u32) -> String {
    match (seconds / 3600, seconds % 3600 / 60) {
        (0, 0) => format!("{seconds}초"),
        (0, m) => format!("{m}분"),
        (h, m) => format!("{h}시간 {m}분"),
    }
}
