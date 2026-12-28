use std::sync::Arc;

use chooser::{Action, Need};
use contract::{AUTO, Answer, Ask, Kind, Pcm};
use ports::{Boxes, Fail, Holes, Line, Media, Piece, Record, Work};

use crate::needs::{Facts, kind};
use crate::sound::Audio;

pub(crate) struct Report {
    pub audio: Option<Audio>,
    pub result: Result<Vec<Record>, Fail>,
    /// 들어 보고 안 말
    pub spoken: Option<String>,
    /// 손님에게 줄 답
    pub answer: Option<Answer>,
}

/// 말을 알아내지 못한 영상의 까닭
pub(crate) const UNHEARD: &str = "어느 말인지 알아내지 못했습니다";

/// 말을 알아볼 때 앞에서 모으는 조각 수
const SAMPLE: usize = 256;

pub(crate) struct Input {
    /// 일을 맡은 PC. 빈 글이 이 PC.
    pub pc: String,
    /// 직접 쓴 번역 지시
    pub instructions: Option<String>,
    pub action: Action,
    pub work: Option<Work>,
    pub lines: Vec<Line>,
    pub translated: Vec<Option<String>>,
    pub has_lines: bool,
    pub translate_start: usize,
    spoken: Option<String>,
}

impl Input {
    pub fn new(action: Action, work: Option<Work>, facts: Option<&Facts>, count: usize) -> Self {
        let mut input = Self {
            pc: String::new(),
            instructions: None,
            action,
            work,
            lines: Vec::new(),
            translated: Vec::new(),
            has_lines: facts
                .is_some_and(|f| f.lines.iter().any(|line| !line.text.trim().is_empty())),
            translate_start: 0,
            spoken: None,
        };
        if let Some(facts) = facts {
            match action {
                Action::Do(_, Need::Publish(which)) => {
                    input.lines = facts.lines.clone();
                    if which == chooser::Kind::Translate {
                        input.translated = facts.translated.clone();
                    }
                }
                Action::Do(_, Need::Run(chooser::Kind::Translate)) => {
                    let start = facts
                        .translated
                        .iter()
                        .position(Option::is_none)
                        .unwrap_or(facts.lines.len());
                    let mut end = (start + count.max(1)).min(facts.lines.len());
                    if let Some(offset) = facts.translated[start..end]
                        .iter()
                        .position(Option::is_some)
                    {
                        end = start + offset;
                    }
                    input.translate_start = start;
                    input.lines = facts.lines[start..end].to_vec();
                }
                _ => {}
            }
        }
        input
    }
}

pub(crate) async fn execute<M: Media, B: Boxes>(
    mut input: Input,
    mut audio: Option<Audio>,
    media: Arc<M>,
    boxes: Arc<B>,
) -> Report {
    let mut result = perform(&mut input, &mut audio, media.as_ref(), boxes.as_ref()).await;
    // 영상을 못 읽게 됐으면 그 이유를 알린다. 디스크가 빠진 것은 영상이 아니라 이 PC 의 문제다.
    if matches!(result, Err(Fail::ThisVideo(_)))
        && let Some(work) = &input.work
        && let Err(gone) = media.size(&work.video)
    {
        result = Err(gone);
    }
    Report {
        audio,
        result,
        spoken: input.spoken,
        answer: None,
    }
}

/// 손님의 물음 하나를 이 PC 의 상자로 처리한다.
pub(crate) async fn serve<B: Boxes>(ask: Ask, boxes: Arc<B>) -> Report {
    let answer = answer(ask, boxes.as_ref()).await;
    let (answer, result) = match answer {
        Ok(answer) => (Some(answer), Ok(Vec::new())),
        Err(fail) => (None, Err(fail)),
    };
    Report {
        audio: None,
        result,
        spoken: None,
        answer,
    }
}

async fn answer<B: Boxes>(ask: Ask, boxes: &B) -> Result<Answer, Fail> {
    let piece = |start: f64, Pcm(sound): Pcm| Piece {
        start,
        end: start + sound.len() as f64 / 16_000.0,
        sound,
    };
    Ok(match ask {
        Ask::Spoken(sound) => {
            let pieces = sound.into_iter();
            let pieces: Vec<_> = pieces.map(|(s, sound)| piece(s.into(), sound)).collect();
            Answer::Spoken(boxes.spoken("", &pieces).await?)
        }
        Ask::Hear { from, sound } => {
            // 줄의 시각은 시킨 쪽이 안다. 여기의 시각은 이어진 조각을 아는 데 쓴다.
            let pieces = sound.into_iter();
            let pieces: Vec<_> = pieces
                .map(|(ms, sound)| piece(f64::from(ms) / 1000.0, sound))
                .collect();
            let lines = boxes.listen("", &pieces, &from).await?;
            Answer::Texts(lines.into_iter().map(|line| line.text).collect())
        }
        Ask::Render {
            from,
            to,
            lines,
            instructions,
        } => {
            let own = instructions.as_deref();
            Answer::Texts(boxes.translate("", &lines, &from, &to, own).await?)
        }
        _ => unreachable!("손님의 물음"),
    })
}

async fn perform<M: Media, B: Boxes>(
    input: &mut Input,
    audio: &mut Option<Audio>,
    media: &M,
    boxes: &B,
) -> Result<Vec<Record>, Fail> {
    match input.action {
        Action::Unload => {
            boxes.unload().await;
            Ok(Vec::new())
        }
        Action::Load(kind) => {
            boxes.load(crate::needs::kind(kind)).await?;
            Ok(Vec::new())
        }
        Action::Open(_) => {
            audio.as_mut().expect("열린 소리").opened().await?;
            Ok(Vec::new())
        }
        Action::Do(_, need) => {
            let work = input.work.as_ref().expect("작업이 있는 Do");
            match need {
                Need::ReadSource => {
                    let lines = media
                        .read_source(&work.video, &work.from, &work.to)?
                        .ok_or_else(|| Fail::ThisVideo("전사가 먼저 필요합니다".into()))?;
                    if lines.iter().all(|line| line.text.trim().is_empty()) {
                        return Err(Fail::ThisVideo("원어 자막을 읽을 수 없습니다".into()));
                    }
                    let listen = lines.last().map_or(0.0, |line| line.end);
                    Ok(vec![
                        Record::Listen { listen, lines },
                        Record::Listened {
                            listened: true,
                            holes: None,
                        },
                    ])
                }
                Need::Run(chooser::Kind::Listen) => {
                    let audio = audio.as_mut().expect("열린 소리");
                    if work.from == AUTO {
                        let pieces = audio.wait(SAMPLE).await?;
                        if !pieces.is_empty() {
                            let found = boxes.spoken(&input.pc, &pieces).await?;
                            input.spoken =
                                Some(found.ok_or_else(|| Fail::ThisVideo(UNHEARD.into()))?);
                            return Ok(Vec::new());
                        }
                    }
                    listen(audio, boxes, &input.pc, work, input.has_lines).await
                }
                Need::Run(chooser::Kind::Translate) => {
                    let text: Vec<_> = input.lines.iter().map(|line| line.text.clone()).collect();
                    let own = input.instructions.as_deref();
                    let lines = boxes
                        .translate(&input.pc, &text, &work.from, &work.to, own)
                        .await?;
                    Ok(vec![Record::Translate {
                        translate: input.translate_start,
                        lines,
                        to: work.to.clone(),
                    }])
                }
                Need::Publish(which) => {
                    let which = kind(which);
                    let mut lines = std::mem::take(&mut input.lines);
                    if which == Kind::Translate {
                        for (line, translated) in lines.iter_mut().zip(&input.translated) {
                            line.text = translated.clone().unwrap_or_default();
                        }
                    }
                    let language = if which == Kind::Listen {
                        &work.from
                    } else {
                        &work.to
                    };
                    media.write(&work.video, which, language, &lines)?;
                    Ok(vec![Record::Published {
                        published: which,
                        to: work.to.clone(),
                    }])
                }
            }
        }
    }
}

async fn listen<B: Boxes>(
    audio: &mut Audio,
    boxes: &B,
    pc: &str,
    work: &Work,
    has_lines: bool,
) -> Result<Vec<Record>, Fail> {
    let count = boxes.at_once(Kind::Listen).max(1);
    let pieces = audio.wait(count).await?;
    let mut records = Vec::new();
    let mut has_lines = has_lines;
    if let Some(last) = pieces.last() {
        let lines = boxes.listen(pc, &pieces, &work.from).await?;
        has_lines |= lines.iter().any(|line| !line.text.trim().is_empty());
        records.push(Record::Listen {
            listen: last.end,
            lines,
        });
    }
    if audio.done(pieces.len()) {
        if !has_lines {
            return Err(Fail::ThisVideo("말소리가 없습니다".into()));
        }
        let at = audio.ended.clone().unwrap_or_default();
        records.push(Record::Listened {
            listened: true,
            holes: audio
                .length
                .filter(|_| !at.is_empty())
                .map(|length| Holes { length, at }),
        });
    }
    Ok(records)
}
