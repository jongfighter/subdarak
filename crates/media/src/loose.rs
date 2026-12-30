//! 받다 만 범위를 확인하고, 색인(moov)이 없는 mp4 에서 소리를 건진다.
//!
//! 색인은 끝에 있고, 앞에는 그림과 소리가 번갈아 놓인 `mdat` 뿐이다. 그림은 조각마다 길이가
//! 적혀 있어 따라갈 수 있고, 그림이 끊긴 곳부터 다음 그림까지가 소리(AAC)다. 소리 묶음 안의
//! 경계는 디코더가 스스로 찾는다. 소리의 빠르기는 그림 수와 견주어 안다.
//! 이어지지 않는 첫 자리에서 멈춘다. 그 뒤는 몇 초인지 알 수 없다.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const KB: usize = 1 << 10;
const MB: usize = 1 << 20;
/// 그림 조각 하나와 소리 묶음 하나의 가장 큰 크기. 이보다 멀리 끊기면 이어진 것으로 보지 않는다.
const PICTURE: usize = 4 * MB;
const SOUND: usize = 128 * KB;
/// 이보다 큰 조각은 속에 다른 조각들이 보이면 잘못 짚은 것이다.
const LARGE: usize = 64 * KB;
/// 긴 영상의 색인도 이보다 작다.
const INDEX: u64 = 64 << 20;
/// 한 번 짚는 데 앞으로 필요한 만큼
const AHEAD: usize = PICTURE + SOUND + LARGE;

/// 조각별 시각 색인(mfra)이 끝에 붙은 녹화인가.
pub(crate) fn fragmented(path: &Path) -> Option<bool> {
    let mut file = File::open(path).ok()?;
    let mut tail = [0; 16];
    file.seek(SeekFrom::End(-16)).ok()?;
    file.read_exact(&mut tail).ok()?;
    Some(&tail[..8] == b"\0\0\0\x10mfro")
}

/// 크기만 잡아 두고 받다 만 파일은 뒤가 모두 0이다. 그런 파일이면 받은 몫. `estimate` 면 0이
/// 시작하는 곳을 뒤에서부터 띄엄띄엄 찾는다. 반씩 나누어 찾으면 중간의 빈 곳에서 멈춘다.
pub(crate) fn received(path: &Path, estimate: bool) -> Option<f64> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut block = vec![0; 64 * KB];
    let last = size.checked_sub(block.len() as u64)?;
    let mut at = last;
    loop {
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut block).ok()?;
        if block.iter().any(|&byte| byte != 0) {
            return (at < last).then_some(at as f64 / size as f64);
        }
        if !estimate {
            return Some(1.0);
        }
        at = at.checked_sub((size / 256).max(block.len() as u64))?;
    }
}

/// 그림이 1초에 몇 장인가. 소리의 빠르기는 이것이 맞아떨어지는 것이다.
const PACES: [f64; 9] = [
    24_000.0 / 1001.0,
    24.0,
    25.0,
    30_000.0 / 1001.0,
    30.0,
    48.0,
    50.0,
    60_000.0 / 1001.0,
    60.0,
];

/// 소리 묶음 하나.
struct Bundle {
    at: u64,
    long: usize,
    /// 이 묶음 앞의 그림 수
    pictures: u32,
}

pub(crate) struct Loose {
    path: PathBuf,
    bundles: Vec<Bundle>,
    /// 소리 조각이 두 채널짜리로 시작한다.
    pair: bool,
    /// 읽은 몫
    share: f64,
}

#[derive(Clone, Copy)]
enum Codec {
    H264,
    Hevc,
}

/// 읽어 둔 데이터. 그림 조각을 짚는 일은 모두 여기서 한다.
struct Data<'a>(&'a [u8], Codec);

impl Data<'_> {
    /// `at` 에 그림 조각이 있으면 그 끝. `first` 면 새 그림이 시작하는 조각만.
    fn header(&self, at: usize, first: bool) -> Option<usize> {
        let head = self.0.get(at..at + 7)?;
        let long = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if !(2..=PICTURE).contains(&long) {
            return None;
        }
        let (h, next) = (head[4], head[5]);
        let ok = match self.1 {
            Codec::H264 => {
                let referenced = h >> 5 > 0;
                h & 0x80 == 0
                    && match h & 31 {
                        1 => !first || (next & 0x80 > 0 && next & 0x78 > 0),
                        5 => referenced && (!first || (next & 0x80 > 0 && next & 0x78 > 0)),
                        6 => !referenced && next < 0x40,
                        7 => referenced && long < KB,
                        8 => referenced && long < KB && !first,
                        9 => !referenced && long == 2,
                        12 => !referenced && !first,
                        _ => false,
                    }
            }
            Codec::Hevc => {
                h & 0x81 == 0
                    && (1..=7).contains(&next)
                    && match h >> 1 {
                        0..=9 | 16..=21 => !first || head[6] & 0x80 > 0,
                        32 | 33 | 35 | 39 => true,
                        34 | 36..=38 | 40 => !first,
                        _ => false,
                    }
            }
        };
        ok.then_some(at + 4 + long)
    }

    /// 한 장의 첫 조각인가
    fn picture(&self, at: usize) -> bool {
        let b = &self.0[at + 4..];
        match self.1 {
            Codec::H264 => matches!(b[0] & 31, 1 | 5) && b[1] & 0x80 > 0,
            Codec::Hevc => b[0] >> 1 < 32 && b[2] & 0x80 > 0,
        }
    }

    /// AAC 조각은 첫 바이트가 거의 정해져 있다. 가끔 만든 프로그램의 이름이 앞선다.
    fn sound(&self, at: usize) -> bool {
        self.0.get(at).is_some_and(|b| b & 0xde == 0) || self.0.get(at + 2..at + 6) == Some(b"Lavc")
    }

    /// AAC 조각은 1 셋과 바이트를 채우는 0으로 끝난다.
    fn sound_ends(&self, at: usize) -> bool {
        let last = u16::from_be_bytes([self.0[at - 2], self.0[at - 1]]);
        last & 0xff > 0 && (last >> last.trailing_zeros()) & 7 == 7
    }

    /// `header` 이면서 그 끝에도 그림이나 소리가 있다.
    fn linked(&self, at: usize, first: bool) -> Option<usize> {
        self.header(at, first)
            .filter(|&end| self.sound(end) || self.header(end, false).is_some())
    }

    /// 소리 뒤에 그림이 시작하는 곳.
    fn after_sound(&self, from: usize, to: usize) -> impl Iterator<Item = (usize, usize)> {
        (from.max(2)..to.min(self.0.len()))
            .filter(|&at| self.0[at] == 0 && self.sound_ends(at))
            .filter_map(|at| Some((at, self.linked(at, true)?)))
    }

    /// 그림 조각. 큰 것은 속에 소리와 그림이 잇달아 보이지 않아야 한다.
    fn block(&self, at: usize, first: bool) -> Option<usize> {
        let end = self.linked(at, first)?;
        if end - at > LARGE
            && let Some((_, inner)) = self.after_sound(at + 5, end).next()
            && self
                .after_sound(inner + 1, end.min(inner + 2 * LARGE))
                .next()
                .is_some()
        {
            return None;
        }
        Some(end)
    }

    fn next_block(&self, from: usize) -> Option<usize> {
        self.after_sound(from, from + SOUND)
            .map(|(at, _)| at)
            .find(|&at| self.block(at, true).is_some())
    }
}

/// `mdat` 의 내용이 시작하는 곳과, 머리에 적힌 길이.
fn mdat(file: &mut File) -> io::Result<Option<(u64, u64)>> {
    let size = file.metadata()?.len();
    let mut at = 0;
    while at + 16 <= size {
        let mut head = [0; 16];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut head)?;
        let short = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let (skip, long) = if short == 1 {
            (
                16,
                u64::from_be_bytes(head[8..].try_into().unwrap_or_default()),
            )
        } else {
            (8, u64::from(short))
        };
        if &head[4..8] == b"mdat" {
            // 끝맺지 못한 녹화는 길이가 비어 있다.
            let long = if long > skip {
                long - skip
            } else {
                size - at - skip
            };
            return Ok(Some((at + skip, long)));
        }
        if long < skip || long > size - at || !head[4..8].iter().all(u8::is_ascii_alphanumeric) {
            break;
        }
        at += long;
    }
    Ok(None)
}

/// 끝에 있는 색인(moov)의 자리. 첫머리가 깨지면 차례로 따라가서는 닿지 못하므로 뒤에서 찾는다.
pub(crate) fn index_at_end(path: &Path) -> io::Result<Option<u64>> {
    let mut file = File::open(path)?;
    let from = file.metadata()?.len().saturating_sub(INDEX);
    file.seek(SeekFrom::Start(from))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    let found = tail
        .windows(12)
        .rposition(|w| &w[..4] == b"moov" && &w[8..] == b"mvhd");
    Ok(found.and_then(|at| Some(from + at.checked_sub(4)? as u64)))
}

impl Loose {
    /// 그림을 따라가며 소리가 있는 곳을 모두 적는다. 파일을 한 번 읽는다.
    pub fn scan(path: &Path) -> io::Result<Option<Loose>> {
        let mut file = File::open(path)?;
        let Some((start, whole)) = mdat(&mut file)? else {
            return Ok(None);
        };
        file.seek(SeekFrom::Start(start))?;
        let mut data = Vec::new();
        let mut codec = None;
        // `data[0]` 의 자리와, 지금 보는 곳
        let (mut base, mut at) = (start, 0);
        let mut more = true;
        let mut pictures = 0;
        let mut pairs = 0;
        let mut bundles = Vec::new();
        loop {
            if more && data.len() - at < AHEAD {
                data.drain(..at);
                base += at as u64;
                at = 0;
                more = (&file).take(4 * AHEAD as u64).read_to_end(&mut data)? > 0;
            }
            let found = codec.or_else(|| {
                [Codec::H264, Codec::Hevc]
                    .into_iter()
                    .filter_map(|codec| {
                        let data = Data(&data, codec);
                        let first = data.block(0, true).map(|_| 0);
                        Some((first.or_else(|| data.next_block(0))?, codec))
                    })
                    .min_by_key(|&(at, _)| at)
                    .map(|(_, codec)| codec)
            });
            let Some(known) = found else { break };
            codec = found;
            let view = Data(&data, known);
            if let Some(end) = view.block(at, false) {
                pictures += u32::from(view.picture(at));
                at = end;
            } else if let Some(next) = view.next_block(at) {
                pairs += usize::from(data[at] & 0x20 > 0);
                bundles.push(Bundle {
                    at: base + at as u64,
                    long: next - at,
                    pictures,
                });
                at = next;
            } else {
                break;
            }
        }
        if bundles.is_empty() {
            return Ok(None);
        }
        let read = base - start + at as u64;
        Ok(Some(Loose {
            path: path.to_owned(),
            pair: pairs * 2 > bundles.len(),
            bundles,
            share: if read + SOUND as u64 > whole {
                1.0
            } else {
                read as f64 / whole as f64
            },
        }))
    }

    /// 풀어 볼 AAC 설정. 모두 48000 Hz 로 친다. 채널 수가 틀린 설정으로도 풀리지만
    /// 옛 ffmpeg 는 남는 채널에 찌꺼기를 섞는다.
    pub fn configs(&self) -> [u16; 2] {
        if self.pair {
            // 스테레오, 낮은 비트율에 쓰는 HE-AAC
            [0x1190, 0x1310]
        } else {
            // 모노, 5.1
            [0x1188, 0x11b0]
        }
    }

    /// 빠르기를 재려고 풀어 보는 묶음 수
    pub const SAMPLE: usize = 20_000;

    /// `config` 로 푼 처음 [`Loose::SAMPLE`] 묶음이 `seconds` 초였다. 그림 수와 맞는 빠르기로 고친
    /// 설정과 영상 전체의 길이. 맞는 빠르기가 없으면 설정이 틀렸다.
    pub fn tune(&self, config: u16, seconds: f64) -> Option<(u16, f64)> {
        let last = self.bundles.last()?;
        let seen = self.bundles.get(Self::SAMPLE).unwrap_or(last);
        (0..)
            .zip([48_000.0, 44_100.0, 32_000.0])
            .find_map(|(step, rate)| {
                let pace = f64::from(seen.pictures) / seconds * rate / 48_000.0;
                let pace = PACES.iter().find(|&p| (pace / p - 1.0).abs() < 0.01)?;
                let length = f64::from(last.pictures) / pace / self.share;
                Some((config + (step << 7), length))
            })
    }

    /// 소리 묶음을 `many` 개까지 FLV 로 싸서 내보낸다. 시각은 적지 않는다.
    pub fn feed(
        &self,
        config: u16,
        many: usize,
        mut put: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut file = BufReader::with_capacity(LARGE, File::open(&self.path)?);
        put(b"FLV\x01\x04\0\0\0\x09\0\0\0\0")?;
        let mut tag = Vec::new();
        let mut pack = |kind: u8, body: &mut dyn Read, long: usize| {
            let size = (long + 2) as u32;
            tag.clear();
            tag.push(8);
            tag.extend(&size.to_be_bytes()[1..]);
            tag.extend([0, 0, 0, 0, 0, 0, 0, 0xaf, kind]);
            body.read_to_end(&mut tag)?;
            tag.write_all(&(size + 11).to_be_bytes())?;
            put(&tag)
        };
        pack(0, &mut config.to_be_bytes().as_slice(), 2)?;
        let mut from = 0;
        for bundle in self.bundles.iter().take(many) {
            file.seek_relative(bundle.at as i64 - from)?;
            pack(1, &mut (&mut file).take(bundle.long as u64), bundle.long)?;
            from = bundle.at as i64 + bundle.long as i64;
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn box_lengths_that_wrap_around_come_back() {
    let path = std::env::temp_dir().join(format!("wrap-{}.mp4", std::process::id()));
    let mut bytes = vec![0; 48];
    bytes[..8].copy_from_slice(b"\0\0\0\x20ftyp");
    bytes[32..40].copy_from_slice(b"\0\0\0\x01free");
    bytes[40..].copy_from_slice(&(u64::MAX - 31).to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    assert!(Loose::scan(&path).unwrap().is_none());
    std::fs::remove_file(path).unwrap();
}
