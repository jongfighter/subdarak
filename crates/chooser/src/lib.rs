//! 판단 함수: 해도 되는 일 가운데 다음 하나를 고른다. 파일, 시계, 네트워크를 모른다.

/// 작업 번호
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Work(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Listen,
    Translate,
}

/// 이 작업에 다음으로 필요한 것
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// 옆의 원어 자막 읽기
    ReadSource,
    /// 다음 구간들 돌리기
    Run(Kind),
    /// 자막 쓰기
    Publish(Kind),
}

/// 목록의 차례가 곧 할 차례다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub work: Work,
    pub need: Need,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Now {
    /// 전사 상자가 올라와 있다
    pub listen: bool,
    /// 번역 상자가 올라와 있다
    pub translate: bool,
    /// 두 상자를 함께 올려 둘 수 있다
    pub both: bool,
    /// 소리가 열려 있는 작업
    pub audio: Option<Work>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// 소리 뽑기 시작
    Open(Work),
    Load(Kind),
    Unload,
    Do(Work, Need),
}

/// `None` 이면 다음 알림까지 기다린다.
pub type Choose = fn(&[Candidate], Now) -> Option<Action>;

/// 처음 판: 맨 앞 작업만 본다. 할 것이 없으면 상자를 내린다.
pub fn choose(candidates: &[Candidate], now: Now) -> Option<Action> {
    let Some(&Candidate { work, need }) = candidates.first() else {
        return (now.listen || now.translate).then_some(Action::Unload);
    };
    let Need::Run(kind) = need else {
        return Some(Action::Do(work, need));
    };
    if kind == Kind::Listen && now.audio != Some(work) {
        return Some(Action::Open(work));
    }
    let up = match kind {
        Kind::Listen => now.listen,
        Kind::Translate => now.translate,
    };
    Some(if up {
        Action::Do(work, need)
    } else if now.both || !(now.listen || now.translate) {
        Action::Load(kind)
    } else {
        Action::Unload
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_loads_and_runs_the_first_work() {
        let (a, b) = (Work(1), Work(2));
        let listen = Need::Run(Kind::Listen);
        let list = [
            Candidate {
                work: a,
                need: listen,
            },
            Candidate {
                work: b,
                need: Need::Publish(Kind::Translate),
            },
        ];
        let now = |listen, translate, audio| Now {
            listen,
            translate,
            both: false,
            audio,
        };
        assert_eq!(
            choose(&list, now(false, false, Some(b))),
            Some(Action::Open(a))
        );
        let other = now(false, true, Some(a));
        assert_eq!(choose(&list, other), Some(Action::Unload));
        let beside = Now {
            both: true,
            ..other
        };
        assert_eq!(choose(&list, beside), Some(Action::Load(Kind::Listen)));
        assert_eq!(
            choose(&list, now(false, false, Some(a))),
            Some(Action::Load(Kind::Listen))
        );
        let ready = now(true, false, Some(a));
        assert_eq!(choose(&list, ready), Some(Action::Do(a, listen)));
        assert_eq!(choose(&list[1..], ready), Some(Action::Do(b, list[1].need)));
        assert_eq!(choose(&[], ready), Some(Action::Unload));
        assert_eq!(choose(&[], Now::default()), None);
    }
}
