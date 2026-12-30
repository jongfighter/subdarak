//! 일을 나눌 PC 의 상태. 켜고 끄는 것은 창에서만 한다.

use client::View;
use client::contract::{HelperState, Kind, Progress, Video};
use ratatui::text::Line;

use crate::text::{file_name, middle};

/// 그 영상을 지금 하는 것: 이 PC 나 도와주는 PC
pub fn doing<'a>(progress: &'a Progress, video: &Video) -> Option<&'a (Video, Kind, f32)> {
    let far = progress.helpers.iter().filter_map(|h| h.now.as_ref());
    progress.now.iter().chain(far).find(|now| &now.0 == video)
}

/// PC 마다 한 줄
pub fn lines(view: &View, width: usize) -> Vec<Line<'static>> {
    if !view.connected {
        return vec![];
    }
    let helpers = view.overview.progress.helpers.iter();
    helpers
        .map(|helper| {
            let state = match (helper.state, &helper.now) {
                (_, Some((video, kind, part))) => {
                    let what = match kind {
                        Kind::Listen => "전사 중",
                        Kind::Translate => "번역 중",
                    };
                    let percent = (part * 100.0) as u8;
                    format!("{what} {percent}%  {}", file_name(&video.1))
                }
                (_, None) if helper.why.is_some() => helper.why.clone().unwrap_or_default(),
                (HelperState::Disconnected, None) => {
                    "연결 안 됨: 그 PC와 ‘다른 PC에서 제어’가 켜져 있는지 확인".into()
                }
                (HelperState::Waiting(number), None) => {
                    format!("허용 대기: 그 PC에서 숫자 {number:04}")
                }
                (HelperState::Busy, None) => "그 PC가 쉬고 있거나 자기 일을 합니다".into(),
                (HelperState::NoModel, None) => {
                    "그 PC에 쓸 AI가 없거나 자막을 만들 수 없는 PC입니다".into()
                }
                (HelperState::Unheard, None) => {
                    "그 PC의 전사 AI로는 못 함 (자동은 여러 언어 전사)".into()
                }
                (HelperState::Ready, None) => "도울 수 있습니다".into(),
                (HelperState::Other, None) => {
                    "이 화면의 subdarak이 옛 판이라 알 수 없습니다".into()
                }
            };
            let line = format!(" {}  {state}", middle(&helper.name, 20));
            Line::from(middle(&line, width))
        })
        .collect()
}
