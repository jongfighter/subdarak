//! 말 찾기 신경망 silero VAD (16 kHz). 창 하나마다 말일 확률 하나를 낸다.
//! `silero/` 의 무게는 silero VAD 6.2.1 `silero_vad.jit` 의 16 kHz 값을 safetensors
//! 모양으로 옮긴 것이다 (같이 배포되는 safetensors 파일은 값이 다르다).

pub(crate) const WINDOW: usize = 512;
/// 앞 창의 끝에서 가져와 붙이는 길이
const CONTEXT: usize = 64;
/// 뒤에 거울처럼 덧대는 길이
const PAD: usize = 64;
const INPUT: usize = CONTEXT + WINDOW;
const BINS: usize = 129;
const HIDDEN: usize = 128;

static WEIGHTS: &[u8] = include_bytes!("../silero/silero_vad_16k.safetensors");

/// 합성곱 하나 (폭이 1이면 선형층). 소리와 결과는 [시간][채널],
/// 무게는 [탭][입력][출력] 순서라 안쪽 고리가 벡터 연산이 된다.
struct Conv<const N: usize> {
    weights: Vec<[f32; N]>,
    bias: Vec<f32>,
    inputs: usize,
    stride: usize,
    pad: usize,
}

impl<const N: usize> Conv<N> {
    fn run(&self, x: &[f32], out: &mut [f32]) {
        let frames = x.len() / self.inputs;
        for (t, y) in out.as_chunks_mut::<N>().0.iter_mut().enumerate() {
            y.copy_from_slice(&self.bias);
            for (k, weights) in self.weights.chunks_exact(self.inputs).enumerate() {
                let at = (t * self.stride + k).checked_sub(self.pad);
                let Some(at) = at.filter(|&at| at < frames) else {
                    continue;
                };
                let x = &x[at * self.inputs..][..self.inputs];
                Self::add(x, weights, y);
            }
        }
    }

    // 출력 하나를 읽고 쓸 때 입력 넷을 차례대로 더해 덧셈 순서를 유지한다.
    fn add(x: &[f32], weights: &[[f32; N]], y: &mut [f32; N]) {
        let (blocks, rest) = x.as_chunks::<4>();
        let (groups, tail) = weights.as_chunks::<4>();
        for (block, group) in blocks.iter().zip(groups) {
            for j in 0..N {
                for i in 0..4 {
                    y[j] += block[i] * group[i][j];
                }
            }
        }
        for (&a, column) in rest.iter().zip(tail) {
            for (y, &w) in y.iter_mut().zip(column) {
                *y += a * w;
            }
        }
    }
}

/// safetensors 의 값들. 파일에 쓰인 순서대로 읽는다.
struct Reader(&'static [u8]);

impl Reader {
    fn new() -> Self {
        let header = u64::from_le_bytes(WEIGHTS[..8].try_into().unwrap()) as usize;
        Self(&WEIGHTS[8 + header..])
    }

    fn take(&mut self, count: usize) -> Vec<f32> {
        let (head, rest) = self.0.split_at(count * 4);
        self.0 = rest;
        let values = head.as_chunks::<4>().0;
        values.iter().map(|&b| f32::from_le_bytes(b)).collect()
    }

    /// 파일의 [출력][입력][탭] 을 [탭][입력][출력] 으로 옮긴다. 치우침은 0으로 둔다.
    fn weights<const N: usize>(&mut self, inputs: usize, taps: usize) -> Conv<N> {
        let from = self.take(N * inputs * taps);
        let mut weights = vec![[0.0; N]; inputs * taps];
        for (n, &w) in from.iter().enumerate() {
            let (o, i, k) = (n / (inputs * taps), n / taps % inputs, n % taps);
            weights[k * inputs + i][o] = w;
        }
        Conv {
            weights,
            bias: vec![0.0; N],
            inputs,
            stride: 1,
            pad: 0,
        }
    }

    fn conv<const N: usize>(&mut self, inputs: usize, stride: usize) -> Conv<N> {
        let mut conv = self.weights(inputs, 3);
        conv.bias = self.take(N);
        (conv.stride, conv.pad) = (stride, 1);
        conv
    }
}

fn relu(x: &mut [f32]) {
    x.iter_mut().for_each(|v| *v = v.max(0.0));
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// 신경망과, 창에서 창으로 이어지는 상태
pub(crate) struct Silero {
    stft: Conv<{ 2 * BINS }>,
    convs: (Conv<128>, Conv<64>, Conv<64>, Conv<128>),
    from_input: Conv<{ 4 * HIDDEN }>,
    from_hidden: Conv<{ 4 * HIDDEN }>,
    last: Conv<1>,
    context: [f32; CONTEXT],
    hidden: [f32; HIDDEN],
    cell: [f32; HIDDEN],
}

impl Silero {
    pub(crate) fn new() -> Self {
        let mut r = Reader::new();
        let mut stft = r.weights(1, 256);
        // 256개 표본을 128개씩 옮겨 가며 본다. 한 번에 128개를 한 탭으로 묶는다.
        stft.inputs = 128;
        let convs = (
            r.conv(BINS, 1),
            r.conv(128, 2),
            r.conv(64, 2),
            r.conv(64, 1),
        );
        // LSTM 의 네 문 (입력, 잊기, 새 값, 출력) 을 한 번에 낸다
        let mut from_input = r.weights(HIDDEN, 1);
        let mut from_hidden = r.weights(HIDDEN, 1);
        from_input.bias = r.take(4 * HIDDEN);
        from_hidden.bias = r.take(4 * HIDDEN);
        let mut last = r.weights(HIDDEN, 1);
        last.bias = r.take(1);
        Self {
            stft,
            convs,
            from_input,
            from_hidden,
            last,
            context: [0.0; CONTEXT],
            hidden: [0.0; HIDDEN],
            cell: [0.0; HIDDEN],
        }
    }

    pub(crate) fn step(&mut self, window: &[f32; WINDOW]) -> f32 {
        let mut x = [0.0; INPUT + PAD];
        x[..CONTEXT].copy_from_slice(&self.context);
        x[CONTEXT..INPUT].copy_from_slice(window);
        for i in 0..PAD {
            x[INPUT + i] = x[INPUT - 2 - i];
        }
        self.context.copy_from_slice(&window[WINDOW - CONTEXT..]);

        // 4개 시점: 실수부 129개와 허수부 129개에서 크기를 낸다
        let mut spectrum = [0.0; 4 * 2 * BINS];
        self.stft.run(&x, &mut spectrum);
        let mut magnitude = [0.0; 4 * BINS];
        let magnitudes = magnitude.as_chunks_mut::<BINS>().0;
        let spectra = spectrum.as_chunks::<{ 2 * BINS }>().0;
        for (m, s) in magnitudes.iter_mut().zip(spectra) {
            let (re, im) = s.split_at(BINS);
            for ((m, &re), &im) in m.iter_mut().zip(re).zip(im) {
                *m = (re * re + im * im).sqrt();
            }
        }

        // 시점 수: 4 -> 4 -> 2 -> 1 -> 1
        let (first, second, third, fourth) = &self.convs;
        let mut a = [0.0; 4 * 128];
        first.run(&magnitude, &mut a);
        relu(&mut a);
        let mut b = [0.0; 2 * 64];
        second.run(&a, &mut b);
        relu(&mut b);
        let mut c = [0.0; 64];
        third.run(&b, &mut c);
        relu(&mut c);
        let mut features = [0.0; HIDDEN];
        fourth.run(&c, &mut features);
        relu(&mut features);

        let mut gates = [0.0; 4 * HIDDEN];
        self.from_input.run(&features, &mut gates);
        let mut recurrent = [0.0; 4 * HIDDEN];
        self.from_hidden.run(&self.hidden, &mut recurrent);
        gates.iter_mut().zip(recurrent).for_each(|(g, r)| *g += r);
        for i in 0..HIDDEN {
            let [input, forget, new, output] = [0, 1, 2, 3].map(|n| gates[n * HIDDEN + i]);
            self.cell[i] = sigmoid(forget) * self.cell[i] + sigmoid(input) * new.tanh();
            self.hidden[i] = sigmoid(output) * self.cell[i].tanh();
        }

        let mut out = self.hidden;
        relu(&mut out);
        let mut score = [0.0];
        self.last.run(&out, &mut score);
        sigmoid(score[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn network_gives_reference_probabilities() {
        let expected = [
            0.2704, 0.2174, 0.0865, 0.0583, 0.0433, 0.0452, 0.0178, 0.0142, 0.0117, 0.0067, 0.0032,
            0.0017, 0.0037, 0.0035, 0.0043, 0.0041, 0.0029, 0.0048, 0.0015, 0.0013,
        ];
        // 140 Hz 의 배음을 4 Hz 로 흔든 소리
        let sound: Vec<f32> = (0..WINDOW * expected.len())
            .map(|n| {
                let t = n as f64 / 16000.0;
                let tone: f64 = (1..=24)
                    .map(|k| (TAU * 140.0 * k as f64 * t).sin() / k as f64)
                    .sum();
                (0.15 * (0.6 + 0.4 * (TAU * 4.0 * t).sin()) * tone) as f32
            })
            .collect();
        let mut net = Silero::new();
        for (window, want) in sound.as_chunks().0.iter().zip(expected) {
            let got = net.step(window);
            assert!((got - want).abs() < 0.002, "{got} != {want}");
        }
    }
}
