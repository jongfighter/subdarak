//! 빌려주는 쪽: 다른 PC 가 맡긴 조각을 이 PC 의 상자로 처리한다. 제 일이 언제나 먼저다.

use std::time::Duration;

use chooser::Action;
use contract::{Answer, Ask};
use ports::{Fail, Work};
use tokio::time::Instant;

use crate::State;

/// 마지막으로 물은 뒤 이만큼은 상자를 내리지 않는다.
const KEPT: Duration = Duration::from_secs(120);
/// 마지막으로 답한 뒤 이만큼은 돕는 중이라고 보인다. 조각 사이의 틈을 덮는다.
const SHOWN: Duration = Duration::from_secs(10);
const BUSY: &str = "바쁨";

/// 마지막으로 도운 PC
pub(crate) struct Lent {
    pub screen: u64,
    name: String,
    at: Instant,
}

/// 한 번에 하나만 받는다.
pub(crate) struct Guest {
    pub screen: u64,
    id: u64,
    name: String,
    /// 상자를 기다리는 물음. 일꾼에게 넘기면 없다.
    pub ask: Option<Ask>,
}

fn needed(ask: &Ask) -> chooser::Kind {
    match ask {
        Ask::Render { .. } => chooser::Kind::Translate,
        _ => chooser::Kind::Listen,
    }
}

impl State {
    pub fn lend(&mut self, screen: u64, id: u64, ask: Ask) {
        let kind = crate::needs::kind(needed(&ask));
        let own = |work: &Work| !work.paused && work.problem.is_none() && !self.waiting_model(work);
        let why = if self.stop.is_some()
            || self.resting
            || self.look.unknown
            || self.moving()
            || self.guest.is_some()
            || self.queue.works.iter().any(own)
        {
            Some(BUSY)
        } else if self.models.unfit.is_some() || self.lacks(kind) {
            Some("모델이 없습니다")
        } else {
            None
        };
        if let Some(why) = why {
            return self.reply(screen, id, Err(why.into()));
        }
        let device = self.screens.get(&screen).and_then(|s| s.device.as_ref());
        let known = self.settings.devices.iter().find(|d| Some(&d.id) == device);
        let name = known.map_or_else(|| "다른 PC".into(), |d| d.name.clone());
        self.lent = Some(Lent {
            screen,
            name: name.clone(),
            at: Instant::now(),
        });
        self.guest = Some(Guest {
            screen,
            id,
            name,
            ask: Some(ask),
        });
    }

    /// 곧 또 물을 수 있는 PC
    pub fn lending(&self) -> Option<&Lent> {
        let resting = self.stop.is_some() || self.resting;
        (self.lent.as_ref()).filter(|lent| !resting && lent.at.elapsed() < KEPT)
    }

    /// 돕는 중이면 그 PC 의 이름
    pub fn helping(&self) -> Option<String> {
        self.lending()
            .filter(|lent| self.guest.is_some() || lent.at.elapsed() < SHOWN)
            .map(|lent| lent.name.clone())
    }

    /// 이 PC 의 줄이 비었을 때 손님에게 필요한 상자. 제 일이 있거나 쉬어야 하면 돌려보낸다.
    pub fn guest_turn(&mut self, own: bool) -> Option<chooser::Kind> {
        if own {
            self.lent = None;
        }
        if own || self.stop.is_some() || self.resting {
            self.turn_away();
        }
        self.guest.as_ref()?.ask.as_ref().map(needed)
    }

    /// 일꾼에게 넘길 물음
    pub fn guest_ask(&mut self) -> Option<Ask> {
        self.guest.as_mut()?.ask.take()
    }

    pub fn turn_away(&mut self) {
        if let Some(guest) = self.guest.take() {
            self.reply(guest.screen, guest.id, Err(BUSY.into()));
        }
    }

    /// 손님의 일에서 난 탈은 이 PC 의 목록을 멈추지 않고 손님에게만 알린다.
    pub fn guest_done(&mut self, action: Action, answer: Option<Answer>, result: Result<(), Fail>) {
        let result = match result {
            Ok(()) => {
                if action == Action::Unload {
                    self.force_unload = false;
                }
                // 상자를 올리거나 내린 것이면 물음은 아직 남아 있다.
                let Some(answer) = answer else { return };
                Ok(answer)
            }
            Err(fail) => {
                self.force_unload |= matches!(fail, Fail::Engine(_));
                if matches!((action, &fail), (Action::Load(_), Fail::ThisPc(_))) {
                    self.look_again();
                }
                Err(match fail {
                    Fail::ThisVideo(why) | Fail::ThisPc(why) | Fail::Engine(why) => why,
                    Fail::Away => BUSY.into(),
                })
            }
        };
        if let Some(guest) = self.guest.take() {
            // 그사이 끊긴 PC 는 더 묻지 않는다.
            let back = result.is_ok() && self.screens.contains_key(&guest.screen);
            self.lent = back.then(|| Lent {
                screen: guest.screen,
                name: guest.name,
                at: Instant::now(),
            });
            self.reply(guest.screen, guest.id, result);
        }
    }
}
