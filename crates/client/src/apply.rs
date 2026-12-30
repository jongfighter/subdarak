use std::collections::{HashMap, HashSet};

use contract::Tell;

use crate::View;

pub(super) fn apply(view: &mut View, tell: Tell) {
    let overview = &mut view.overview;
    match tell {
        Tell::Overview(all) => *overview = all,
        Tell::Batches(batches) => overview.batches = batches,
        Tell::Progress(progress) => overview.progress = progress,
        Tell::Stop(stop) => overview.stop = stop,
        Tell::Settings(settings) => overview.settings = settings,
        Tell::Made(made) => overview.made = made,
        Tell::KnockEnded => view.knock = None,
        Tell::Remote { port, reason } => {
            view.port = port;
            view.warning = reason;
        }
        Tell::Knock {
            device,
            name,
            number,
        } => view.knock = Some((device, name, number)),
        Tell::Works {
            changed,
            gone,
            order,
        } => {
            let works = &mut overview.works;
            if let Some(order) = order {
                let mut by_video: HashMap<_, _> = works
                    .drain(..)
                    .chain(changed)
                    .map(|work| (work.video.clone(), work))
                    .collect();
                works.extend(order.iter().filter_map(|video| by_video.remove(video)));
            } else {
                let gone: HashSet<_> = gone.into_iter().collect();
                works.retain(|work| !gone.contains(&work.video));
                for work in changed {
                    if let Some(old) = works.iter_mut().find(|old| old.video == work.video) {
                        *old = work;
                    } else {
                        works.push(work);
                    }
                }
            }
        }
        Tell::Reply { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{Kind, State, Video, WorkView};

    #[test]
    fn works_in_new_order() {
        let work = |name: &str| WorkView {
            video: Video(1, name.into()),
            batch: 1,
            todo: vec![Kind::Listen],
            done: vec![],
            from: "ja".into(),
            auto: false,
            to: "ko".into(),
            state: State::Waiting,
            can: vec![],
        };
        let (a, mut b, c, d) = (work("가"), work("나"), work("다"), work("라"));
        let mut view = View::default();
        view.overview.works = vec![a.clone(), b.clone(), c.clone()];
        b.state = State::Paused;
        apply(
            &mut view,
            Tell::Works {
                changed: vec![b.clone(), d.clone()],
                gone: vec![c.video.clone()],
                order: Some(vec![d.video.clone(), b.video.clone(), a.video.clone()]),
            },
        );
        assert_eq!(view.overview.works, [d, b, a]);
        apply(&mut view, Tell::Made(vec![c.video.clone()]));
        assert_eq!(view.overview.made, [c.video]);
    }
}
