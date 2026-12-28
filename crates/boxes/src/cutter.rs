//! 흘러드는 소리를 말 조각으로 자른다. 조각에는 소리와 영상 처음부터 잰 시각이 붙는다.

use std::ops::Range;

use ports::Piece;

use crate::pauses;

const RATE: f64 = 16_000.0;
pub struct PieceCutter {
    cutter: pauses::Cutter,
    /// 여기까지는 이미 들었다(초)
    second: f64,
    /// 아직 조각이 될 수 있는 소리와, 그 첫 표본의 위치
    kept: Vec<i16>,
    base: usize,
}

impl PieceCutter {
    pub fn new(second: f64) -> Self {
        Self {
            cutter: pauses::Cutter::new(),
            second,
            kept: Vec::new(),
            base: 0,
        }
    }

    /// 새 소리를 쌓고, 나온 조각을 만든 뒤, `keep_from` 앞의 소리를 버린다.
    fn take(&mut self, sound: &[i16], ranges: Vec<Range<usize>>, keep_from: usize) -> Vec<Piece> {
        self.kept.extend_from_slice(sound);
        let seconds = |sample: usize| sample as f64 / RATE;
        let pieces = ranges
            .into_iter()
            .filter(|r| seconds(r.start) >= self.second - 0.001)
            .map(|r| Piece {
                start: seconds(r.start),
                end: seconds(r.end),
                sound: self.kept[r.start - self.base..r.end - self.base].to_vec(),
            })
            .collect();
        if keep_from > self.base {
            self.kept.drain(..keep_from - self.base);
            self.base = keep_from;
        }
        pieces
    }
}

impl ports::Cutter for PieceCutter {
    fn push(&mut self, sound: &[i16]) -> Vec<Piece> {
        let ranges = self.cutter.push(sound);
        let keep_from = self.cutter.needed_from();
        self.take(sound, ranges, keep_from)
    }

    fn end(&mut self) -> Vec<Piece> {
        let ranges = self.cutter.finish();
        let pieces = self.take(&[], ranges, 0);
        self.kept.clear();
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_carry_their_sound_and_heard_ones_are_dropped() {
        let sound: Vec<i16> = (0..48_000).map(|n| n as i16).collect();
        let mut cutter = PieceCutter::new(1.0);
        // 앞 12000 표본은 이제 필요 없다
        assert!(cutter.take(&sound[..16_000], vec![], 12_000).is_empty());
        let pieces = cutter.take(
            &sound[16_000..],
            vec![14_000..20_000, 40_000..48_000],
            48_000,
        );
        // 1초까지는 이미 들었으니 앞 조각은 버린다
        assert_eq!(pieces.len(), 1);
        assert_eq!((pieces[0].start, pieces[0].end), (2.5, 3.0));
        assert_eq!(pieces[0].sound, sound[40_000..48_000]);
    }
}
