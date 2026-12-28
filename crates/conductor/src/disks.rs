//! 디스크가 빠져서 멈췄으면, 돌아왔을 때 이어서 한다.
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use contract::Stop;
use ports::{Fail, Media, Store};
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

use crate::{Message, State};

#[derive(Default)]
pub struct Disks {
    at: Option<Instant>,
    running: bool,
    /// 지금 멈춘 까닭이 빠진 디스크다
    gone: bool,
}

impl State {
    /// 멈춰 있는 동안 5초마다, 시킨 영상이 있는 폴더마다 한 편씩 본다.
    pub fn look_disks<M: Media>(&mut self, media: &Arc<M>, reports: &UnboundedSender<Message>) {
        if !matches!(self.stop, Some(Stop::Pc(_))) {
            self.disks.gone = false;
            self.disks.at = None;
            return;
        }
        let soon = |at: Instant| at.elapsed() < Duration::from_secs(5);
        if self.disks.running || self.disks.at.is_some_and(soon) {
            return;
        }
        self.disks.running = true;
        self.disks.at = Some(Instant::now());
        let works = self.queue.works.iter();
        let videos: HashMap<_, _> = works.map(|w| (w.video.0, w.video.clone())).collect();
        let (media, reports) = (media.clone(), reports.clone());
        tokio::task::spawn_blocking(move || {
            let gone = |video| matches!(media.size(video), Err(Fail::ThisPc(_)));
            let _ = reports.send(Message::Disks(videos.values().any(gone)));
        });
    }

    pub fn looked_disks<S: Store>(&mut self, gone: bool, store: &S) {
        self.disks.running = false;
        if !matches!(self.stop, Some(Stop::Pc(_))) || gone == self.disks.gone {
            return;
        }
        self.disks.gone = gone;
        if gone {
            // 사람이 멈춘 것이 아니니, 껐다 켜도 다시 해 본다.
            self.queue.paused = false;
            let _ = self.save_queue(store);
        } else {
            self.stop = None;
        }
    }
}
