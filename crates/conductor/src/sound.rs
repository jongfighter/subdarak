//! 소리를 앞서 읽는다: 뒤에서 뽑고 잘라, 말 조각만 RAM 에 둔다.

use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use contract::Video;
use ports::{Cutter, Fail, Media, Piece, Sound};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, mpsc},
    task::JoinHandle,
};

/// 읽어 둔 소리는 모두 합쳐 256MB 까지 (KB)
const ROOM: usize = 256 * 1024;

/// 모든 영상이 함께 쓰는 것
#[derive(Clone)]
pub(crate) struct Reading {
    /// 디스크는 한 편씩 읽는다
    turn: Arc<Semaphore>,
    room: Arc<Semaphore>,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            turn: Arc::new(Semaphore::new(1)),
            room: Arc::new(Semaphore::new(ROOM)),
        }
    }
}

enum Heard {
    /// 영상의 길이. 받다 만 영상은 다 읽어야 안다.
    Length(Option<f64>),
    Piece(Piece, OwnedSemaphorePermit),
    /// 못 읽은 곳
    End(Vec<(f64, f64)>),
}

/// 버리면 읽기도 멈춘다.
struct Reader(JoinHandle<()>);

impl Drop for Reader {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(crate) struct Audio {
    pub work: chooser::Work,
    pub length: Option<f64>,
    /// 다 읽었으면 못 읽은 곳
    pub ended: Option<Vec<(f64, f64)>>,
    pieces: VecDeque<(Piece, OwnedSemaphorePermit)>,
    heard: mpsc::UnboundedReceiver<Result<Heard, Fail>>,
    failed: Arc<AtomicBool>,
    /// 첫 소식이 왔다
    open: bool,
    _reader: Reader,
}

impl Audio {
    /// 바로 돌아온다. 못 여는 까닭은 [`Audio::opened`] 나 [`Audio::wait`] 에서 나온다.
    pub fn open<M: Media>(
        work: chooser::Work,
        video: Video,
        from: String,
        media: Arc<M>,
        cutter: impl Cutter,
        reading: Reading,
    ) -> Self {
        let (tell, heard) = mpsc::unbounded_channel();
        let failed = Arc::new(AtomicBool::new(false));
        let broke = failed.clone();
        let reader = tokio::spawn(async move {
            let _turn = reading.turn.acquire().await;
            let all = read(&video, &from, media.as_ref(), cutter, &reading.room, &tell);
            if let Err(fail) = all.await {
                broke.store(true, Ordering::Release);
                let _ = tell.send(Err(fail));
            }
        });
        Self {
            work,
            length: None,
            ended: None,
            pieces: VecDeque::new(),
            heard,
            failed,
            open: false,
            _reader: Reader(reader),
        }
    }

    /// 읽다가 안 됐다.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    async fn hear(&mut self) -> Result<(), Fail> {
        let lost = || Fail::ThisVideo("소리 읽기가 멈췄습니다".into());
        match self.heard.recv().await.ok_or_else(lost)?? {
            Heard::Length(length) => self.length = length,
            Heard::Piece(piece, room) => self.pieces.push_back((piece, room)),
            Heard::End(holes) => self.ended = Some(holes),
        }
        self.open = true;
        Ok(())
    }

    /// 열렸는지 기다린다. 다른 줄이 읽던 것은 이미 열려 있다.
    pub async fn opened(&mut self) -> Result<(), Fail> {
        if self.open {
            return Ok(());
        }
        self.hear().await
    }

    /// 조각 `count` 개가 모이거나 소리가 끝날 때까지 기다린 뒤, 앞의 것들을 보여 준다.
    pub async fn wait(&mut self, count: usize) -> Result<Vec<Piece>, Fail> {
        while self.pieces.len() < count && self.ended.is_none() {
            self.hear().await?;
        }
        Ok(self
            .pieces
            .iter()
            .take(count)
            .map(|p| p.0.clone())
            .collect())
    }

    /// 들은 조각을 버린다. 남은 것이 없고 소리도 끝났으면 참.
    pub fn done(&mut self, count: usize) -> bool {
        self.pieces.drain(..count);
        self.pieces.is_empty() && self.ended.is_some()
    }
}

async fn read<M: Media>(
    video: &Video,
    from: &str,
    media: &M,
    mut cutter: impl Cutter,
    room: &Arc<Semaphore>,
    tell: &mpsc::UnboundedSender<Result<Heard, Fail>>,
) -> Result<(), Fail> {
    let mut sound = media.open(video, from).await?;
    let _ = tell.send(Ok(Heard::Length(sound.length())));
    loop {
        let more = sound.next(16_000).await?;
        let pieces = match &more {
            Some(samples) => cutter.push(samples),
            None => cutter.end(),
        };
        for piece in pieces {
            let size = (piece.sound.len() / 512 + 1) as u32;
            let Ok(kept) = room.clone().acquire_many_owned(size).await else {
                return Ok(());
            };
            let _ = tell.send(Ok(Heard::Piece(piece, kept)));
        }
        if more.is_none() {
            let _ = tell.send(Ok(Heard::Length(sound.length())));
            let _ = tell.send(Ok(Heard::End(sound.holes())));
            return Ok(());
        }
    }
}
