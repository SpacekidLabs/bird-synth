//! The reverb: pre-delay and tone, four diffusers per side, and eight long delay
//! lines that all feed each other. Size sets the decay and the pre-delay.
use std::f32::consts::TAU;

const LINES: usize = 8;
/// Seconds of each line. No two are in a simple ratio.
const LENGTHS: [f32; LINES] = [
    0.0717, 0.0859, 0.0983, 0.1151, 0.1319, 0.1523, 0.1741, 0.1987,
];
/// The sides that feed the lines: as long on the left as on the right.
const SIDES: [usize; LINES] = [0, 1, 1, 0, 0, 1, 1, 0];
/// How both sides hear every line: equally loud, but not alike.
const SIGNS: [[f32; LINES]; 2] = [
    [1., 1., -1., -1., 1., 1., -1., -1.],
    [1., -1., -1., 1., 1., -1., -1., 1.],
];
/// Seconds of the diffusers, left and right.
const DIFFUSERS: [[f32; 4]; 2] = [
    [0.00217, 0.00473, 0.00859, 0.01327],
    [0.00241, 0.00431, 0.00911, 0.01259],
];
const DIFFUSION: [f32; 4] = [0.72, 0.72, 0.65, 0.65];
/// Seconds that the lines get longer and shorter, and how often per second. It
/// moves the pitch by less than two cents and keeps long tails from ringing on
/// single tones.
const SWAY: f32 = 0.0006;
const SWAY_RATES: [f32; 2] = [0.19, 0.27];
/// Pre-delay in seconds at the smallest and the largest size.
const BEFORE: [f32; 2] = [0.003, 0.032];
/// The most that a moving pre-delay may bend the pitch.
const BEND: f32 = 0.004;
/// The input's range in Hz.
const LOW_CUT: f32 = 90.;
const HIGH_CUT: f32 = 13000.;
/// How fast the top dies next to the low end.
const TOP: f32 = 0.06;
/// The darkest a line gets, which is at small sizes.
const DARKEST: f32 = 0.45;
/// Output level, next to the dry sound, and of the diffused sound before the tail.
const LEVEL: f32 = 0.37;
const EARLY: f32 = 0.35;
/// Seconds until the tail is 60 dB down.
fn decay(size: f32) -> f32 {
    -0.3 / (0.45 + size * 0.5).log10()
}

struct Diffuser {
    line: Vec<f32>,
    at: usize,
    gain: f32,
}
impl Diffuser {
    #[inline(always)]
    fn tick(&mut self, x: f32) -> f32 {
        let delayed = self.line[self.at];
        let v = x - self.gain * delayed;
        self.line[self.at] = v;
        self.at += 1;
        if self.at == self.line.len() {
            self.at = 0;
        }
        delayed + self.gain * v
    }
}
/// A ring that is read between samples (power-of-two capacity for branchless masking).
struct Ring {
    data: Vec<f32>,
    mask: usize,
    at: usize,
}
impl Ring {
    fn new(samples: f32) -> Self {
        let len = (samples as usize + 4).next_power_of_two();
        Self {
            data: vec![0.; len],
            mask: len - 1,
            at: 0,
        }
    }
    #[inline(always)]
    fn write(&mut self, x: f32) {
        self.at = (self.at + 1) & self.mask;
        self.data[self.at] = x;
    }
    /// `back` samples ago; 0 is the last one written.
    #[inline(always)]
    fn read(&self, back: f32) -> f32 {
        let whole = back as usize;
        let part = back - whole as f32;
        let i0 = self.at.wrapping_sub(whole) & self.mask;
        let i1 = i0.wrapping_sub(1) & self.mask;
        let a = self.data[i0];
        let b = self.data[i1];
        a + (b - a) * part
    }
}
pub(crate) struct Space {
    sr: f32,
    before: [Ring; 2],
    /// Samples of pre-delay now.
    wait: f32,
    low: [f32; 2],
    high: [f32; 2],
    diffusers: [[Diffuser; 4]; 2],
    lines: [Ring; LINES],
    tone: [f32; LINES],
    /// Feedback of each line and its low-pass, for the size they were made for.
    gain: [f32; LINES],
    dark: [f32; LINES],
    size: f32,
    /// Keeps a small space from being silent and a large one from drowning the sound.
    feed: f32,
    cuts: [f32; 2],
    /// Two slow turns, each as cosine and sine.
    turns: [[f32; 2]; 2],
    steps: [[f32; 2]; 2],
}
impl Space {
    pub(crate) fn new(sr: f32) -> Self {
        let diffusers = DIFFUSERS.map(|side| {
            std::array::from_fn(|i| Diffuser {
                line: vec![0.; (side[i] * sr) as usize | 1],
                at: 0,
                gain: DIFFUSION[i],
            })
        });
        Self {
            sr,
            before: [BEFORE[1], BEFORE[1]].map(|s| Ring::new(s * sr)),
            wait: f32::NAN,
            low: [0.; 2],
            high: [0.; 2],
            diffusers,
            lines: LENGTHS.map(|s| Ring::new((s + SWAY) * sr)),
            tone: [0.; LINES],
            gain: [0.; LINES],
            dark: [0.; LINES],
            size: f32::NAN,
            feed: 0.,
            cuts: [LOW_CUT, HIGH_CUT].map(|hz| 1. - (-TAU * hz / sr).exp()),
            turns: [[1., 0.]; 2],
            steps: SWAY_RATES.map(|hz| {
                let (sin, cos) = (TAU * hz / sr).sin_cos();
                [cos, sin]
            }),
        }
    }
    pub(crate) fn reset(&mut self) {
        for ring in self.before.iter_mut().chain(&mut self.lines) {
            ring.data.fill(0.);
        }
        for diffuser in self.diffusers.iter_mut().flatten() {
            diffuser.line.fill(0.);
        }
        self.low = [0.; 2];
        self.high = [0.; 2];
        self.tone = [0.; LINES];
        self.wait = f32::NAN;
        self.turns = [[1., 0.]; 2];
    }
    fn set_size(&mut self, size: f32) {
        self.size = size;
        let seconds = decay(size);
        let mean = LENGTHS.iter().sum::<f32>() / LINES as f32;
        let kept = 10_f32.powf(-6. * mean / seconds);
        self.feed =
            ((1. - kept) / kept).sqrt().min(3.) * 10_f32.powf((6.5 * size * size - 3.) / 20.);
        for i in 0..LINES {
            // Each line loses as much per second as the others, high and low.
            let low = 10_f32.powf(-3. * LENGTHS[i] / seconds);
            let ratio = 10_f32.powf(-3. * LENGTHS[i] / seconds * (1. / TOP - 1.));
            self.gain[i] = low;
            self.dark[i] = ((1. - ratio) / (1. + ratio)).min(DARKEST);
        }
    }
    pub(crate) fn tick(&mut self, l: f32, r: f32, size: f32) -> (f32, f32) {
        if size != self.size {
            self.set_size(size);
        }
        let wait = (BEFORE[0] + (BEFORE[1] - BEFORE[0]) * size) * self.sr;
        self.wait = if self.wait.is_nan() {
            wait
        } else {
            self.wait + (wait - self.wait).clamp(-BEND, BEND)
        };
        let [low_cut, high_cut] = self.cuts;
        let mut inputs = [0.; 2];
        for (side, x) in [l, r].into_iter().enumerate() {
            self.before[side].write(x);
            let x = self.before[side].read(self.wait);
            self.low[side] += low_cut * (x - self.low[side]);
            self.high[side] += high_cut * (x - self.low[side] - self.high[side]);
            inputs[side] = self.diffusers[side]
                .iter_mut()
                .fold(self.high[side], |x, d| d.tick(x));
        }
        for (turn, step) in self.turns.iter_mut().zip(&self.steps) {
            *turn = [
                turn[0] * step[0] - turn[1] * step[1],
                turn[0] * step[1] + turn[1] * step[0],
            ];
            // Keeps rounding from growing it over hours.
            let fix = 1.5 - 0.5 * (turn[0] * turn[0] + turn[1] * turn[1]);
            turn[0] *= fix;
            turn[1] *= fix;
        }
        let [[a, b], [c, d]] = self.turns;
        let sway = [a, c, b, d, -a, -c, -b, -d];
        let mut v = [0.; LINES];
        for i in 0..LINES {
            let back = (LENGTHS[i] + SWAY * sway[i]) * self.sr;
            let x = self.lines[i].read(back - 1.);
            self.tone[i] += (1. - self.dark[i]) * (x - self.tone[i]);
            v[i] = self.tone[i] * self.gain[i];
        }
        let mut out = inputs.map(|x| x * EARLY);
        for i in 0..LINES {
            out[0] += v[i] * SIGNS[0][i] * 0.707;
            out[1] += v[i] * SIGNS[1][i] * 0.707;
        }
        // Every line into every line, without gain or loss.
        for half in [1, 2, 4] {
            for start in (0..LINES).step_by(half * 2) {
                for i in start..start + half {
                    (v[i], v[i + half]) = (v[i] + v[i + half], v[i] - v[i + half]);
                }
            }
        }
        for i in 0..LINES {
            self.lines[i].write(v[i] * 0.353_553_4 + inputs[SIDES[i]] * self.feed);
        }
        (out[0] * LEVEL, out[1] * LEVEL)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The left side's answer to an impulse on both.
    fn impulse(size: f32, seconds: f32, sr: f32) -> Vec<f32> {
        let mut space = Space::new(sr);
        (0..(seconds * sr) as usize)
            .map(|i| {
                let x = if i == 0 { 1. } else { 0. };
                space.tick(x, x, size).0
            })
            .collect()
    }
    /// Seconds to -60 dB, from the energy that is left between -5 and -25 dB.
    fn measured_decay(x: &[f32], sr: f32) -> f32 {
        let mut left: Vec<f64> = x.iter().map(|&v| (v as f64).powi(2)).collect();
        for i in (0..left.len() - 1).rev() {
            left[i] += left[i + 1];
        }
        let at = |db: f64| {
            let level = left[0] * 10_f64.powf(db / 10.);
            left.iter().position(|&e| e < level).unwrap() as f32 / sr
        };
        (at(-25.) - at(-5.)) * 3.
    }
    /// The low end, which sets the decay.
    fn low(x: &[f32], sr: f32) -> Vec<f32> {
        let c = 1. - (-TAU * 400. / sr).exp();
        let mut state = [0.; 2];
        x.iter()
            .map(|x| {
                state[0] += c * (x - state[0]);
                state[1] += c * (state[0] - state[1]);
                state[1]
            })
            .collect()
    }
    #[test]
    fn size_sets_the_decay_at_every_sample_rate() {
        for sr in [44100., 96000., 192000.] {
            for size in [0., 0.3, 0.64, 0.87, 1.] {
                let x = low(&impulse(size, decay(size) * 1.2 + 1., sr), sr);
                let measured = measured_decay(&x, sr);
                let wanted = decay(size);
                assert!(
                    (measured / wanted - 1.).abs() < 0.2,
                    "{sr}/{size}: {measured} s, not {wanted} s"
                );
            }
        }
    }
    #[test]
    fn the_top_dies_first() {
        let x = impulse(0.87, 8., 48000.);
        let top: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
        let (top, low) = (
            measured_decay(&top, 48000.),
            measured_decay(&low(&x, 48000.), 48000.),
        );
        assert!(top < low * 0.7, "{top} {low}");
    }
    #[test]
    fn the_tail_is_dense_and_waits_for_the_pre_delay() {
        for (size, wait) in [(0., BEFORE[0]), (1., BEFORE[1])] {
            let x = impulse(size, 1., 48000.);
            let first = x.iter().position(|v| v.abs() > 1e-5).unwrap() as f32 / 48000.;
            assert!((first - wait).abs() < 0.001, "{size}: {first} s");
            // As many samples beyond one deviation as noise has; echoes have few.
            for at in [14400, 19200] {
                let w = &x[at..at + 2400];
                let deviation = (w.iter().map(|v| v * v).sum::<f32>() / 2400.).sqrt();
                let beyond = w.iter().filter(|v| v.abs() > deviation).count() as f32 / 2400.;
                assert!(beyond / 0.3173 > 0.75, "{size}/{at}: {}", beyond / 0.3173);
            }
        }
    }
    #[test]
    fn no_single_tone_rings_out_of_a_long_tail() {
        let x = impulse(1., 6., 48000.);
        let tail = &x[96000..240000];
        let n = tail.len() as f64;
        let powers: Vec<f64> = (0..1200)
            .map(|k| {
                let hz = 200. + k as f64 * 0.5;
                let (re, im) = tail.iter().enumerate().fold((0., 0.), |(re, im), (i, &v)| {
                    let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
                    let phase = std::f64::consts::TAU * hz * i as f64 / 48000.;
                    let v = v as f64 * window;
                    (re + v * phase.cos(), im + v * phase.sin())
                });
                re * re + im * im
            })
            .collect();
        let mean = powers.iter().sum::<f64>() / powers.len() as f64;
        let top = powers.iter().fold(0_f64, |m, p| m.max(*p));
        let over = 10. * (top / mean).log10();
        // Noise over as many tones reaches about 9 dB.
        eprintln!("{over} dB");
        assert!(over < 13., "{over} dB");
    }
    #[test]
    fn it_stays_bounded_and_resets_to_silence() {
        let mut space = Space::new(44100.);
        let mut rng = 1_u32;
        let mut loudest = 0_f32;
        for i in 0..44100 * 20 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let x = if rng & 1 == 0 { 1. } else { -1. };
            // Size moves as fast as automation may.
            let size = if i < 44100 * 12 {
                1.
            } else {
                (i / 441 % 100) as f32 / 99.
            };
            let (l, r) = space.tick(x, -x, size);
            loudest = loudest.max(l.abs()).max(r.abs());
        }
        assert!(loudest < 8., "{loudest}");
        space.reset();
        for _ in 0..44100 {
            assert_eq!(space.tick(0., 0., 1.), (0., 0.));
        }
    }
    #[test]
    fn moving_size_makes_no_jump_and_keeps_the_pitch() {
        let mut space = Space::new(48000.);
        let mut last = 0.;
        let mut run = |from: usize, to: usize, size: &dyn Fn(usize) -> f32| {
            (from..to).fold(0_f32, |largest, i| {
                let x = (TAU * 220. * (i as f32 / 48000. % 1.)).sin();
                let y = space.tick(x, x, size(i)).0;
                let step = (y - last).abs();
                last = y;
                largest.max(step)
            })
        };
        run(0, 144000, &|_| 0.5);
        let small = run(144000, 192000, &|_| 0.5);
        let moving = run(192000, 240000, &|i| {
            0.5 + 0.5 * (i - 192000) as f32 / 48000.
        });
        let large = run(240000, 912000, &|_| 1.);
        assert!(
            moving < small.max(large) * 1.2,
            "{moving}, {small} to {large}"
        );
        // The lines move by less than this many cents, and so does the pre-delay.
        let sway = TAU * SWAY_RATES[1] * SWAY;
        assert!(1200. * (1. + sway).log2() < 2.1);
        assert!(1200. * (1. + BEND).log2() < 7.);
    }
    #[test]
    fn one_side_comes_back_on_both() {
        let mut space = Space::new(48000.);
        let mut energy = [0_f32; 2];
        for i in 0..96000 {
            let x = if i == 0 { 1. } else { 0. };
            let (l, r) = space.tick(x, 0., 0.64);
            energy[0] += l * l;
            energy[1] += r * r;
        }
        let apart = 10. * (energy[0] / energy[1]).log10();
        assert!(apart.abs() < 3., "{apart} dB");
    }
}
