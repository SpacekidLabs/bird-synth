//! The two engines from the 2026-12-16 ear test (~/Documents/distortion-ear-tests):
//!
//! * `Clipper`: an RC low-pass into a pair of diodes to ground, solved per sample (backward
//!   Euler + Newton). Each side of the wave has its own diode: silicon, germanium or LED, so
//!   the top and the bottom clip at different places and with different knees.
//! * `harmonics`: odd Chebyshev harmonics (3rd to 11th) added to a gently squashed copy.
//!
//! Both run oversampled, 4x (Low) or 8x (High): see `Oversampler`.

/// Thermal voltage at room temperature.
const VT: f32 = 0.025_85;
/// The series resistor.
const R: f32 = 2_200.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Silicon,
    Germanium,
    Led,
}

impl Kind {
    /// Saturation current and emission coefficient (1N4148, a germanium point-contact, a red LED).
    pub fn model(self) -> (f32, f32) {
        match self {
            Kind::Silicon => (2.52e-9, 1.752),
            Kind::Germanium => (2.0e-6, 1.3),
            Kind::Led => (1.0e-18, 1.9),
        }
    }

    /// Roughly where it starts to conduct (volts at 1 mA).
    pub fn knee(self) -> f32 {
        let (is, n) = self.model();
        n * VT * (1e-3 / is).ln()
    }
}

/// One side's diode and its own capacitor.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub kind: Kind,
    /// Farads.
    pub cap: f32,
}

pub struct Clipper {
    v: f32,
}

impl Default for Clipper {
    fn default() -> Self {
        Self { v: 0. }
    }
}

impl Clipper {
    pub fn reset(&mut self) {
        self.v = 0.;
    }

    /// `vin` in volts, `dt` the (oversampled) sample time. Returns the voltage across the diodes.
    #[inline]
    pub fn process(&mut self, vin: f32, up: &Side, down: &Side, dt: f32) -> f32 {
        let (is_p, n_p) = up.kind.model();
        let (is_n, n_n) = down.kind.model();
        let vp = self.v;
        // The capacitor of the side the wave is on.
        let c = if vp >= 0. { up.cap } else { down.cap };
        let (ip, inn) = ((n_p * VT).recip(), (n_n * VT).recip());
        let inv_c = c.recip();
        let a = dt * inv_c / R;
        let b = dt * inv_c;
        let mut v = vp;
        for _ in 0..8 {
            let xp = v * ip;
            let xn = -v * inn;
            let ep = if xp < -25. { 0. } else { xp.min(80.).exp() };
            let en = if xn < -25. { 0. } else { xn.min(80.).exp() };
            let i = is_p * (ep - 1.) - is_n * (en - 1.);
            let di = is_p * ep * ip + is_n * en * inn;
            let f = (v - vp) - a * (vin - v) + b * i;
            let df = 1. + a + b * di;
            let step = f / df;
            v -= step;
            if step.abs() < 1e-7 {
                break;
            }
        }
        if !v.is_finite() {
            v = 0.;
        }
        self.v = v;
        v
    }

    /// MULTI speed-up: `process` for two channels side by side, each with exactly its own
    /// steps (a channel that has settled stops while the other goes on).
    #[inline]
    pub fn process2(cl: [&mut Clipper; 2], vin: [f32; 2], up: &Side, down: &Side, dt: f32) -> [f32; 2] {
        let [a, b] = cl;
        [
            a.process(vin[0], up, down, dt),
            b.process(vin[1], up, down, dt),
        ]
    }

    /// MULTI, LIGHT quality: the same circuit with the divisions taken out of the loop.
    #[inline]
    pub fn process_light(&mut self, vin: f32, up: &Side, down: &Side, dt: f32) -> f32 {
        let (is_p, n_p) = up.kind.model();
        let (is_n, n_n) = down.kind.model();
        let vp = self.v;
        let c = if vp >= 0. { up.cap } else { down.cap };
        let (ip, inn) = (1. / (n_p * VT), 1. / (n_n * VT));
        let (a, b) = (dt / (R * c), dt / c);
        let mut v = vp;
        for _ in 0..8 {
            let ep = (v * ip).min(80.).exp();
            let en = (-v * inn).min(80.).exp();
            let i = is_p * (ep - 1.) - is_n * (en - 1.);
            let di = is_p * ep * ip + is_n * en * inn;
            let f = (v - vp) - a * (vin - v) + b * i;
            let df = 1. + a + b * di;
            let step = f / df;
            v -= step;
            if step.abs() < 1e-7 {
                break;
            }
        }
        if !v.is_finite() {
            v = 0.;
        }
        self.v = v;
        v
    }
}

/// Chebyshev polynomial T_k(u), u in -1..1.
pub fn cheby(k: usize, u: f32) -> f32 {
    let (mut a, mut b) = (1., u);
    if k == 0 {
        return a;
    }
    for _ in 1..k {
        let c = 2. * u * b - a;
        a = b;
        b = c;
    }
    b
}

/// The odd harmonics for one sample. `x` about -1..1 (driven), `levels` for 3, 5, 7, 9, 11.
#[inline]
pub fn harmonics(x: f32, levels: &[f32; 5]) -> f32 {
    const SQ: f32 = 1.3;
    const INV_TANH_SQ: f32 = 1.160_469_1; // 1.0 / 1.3_f32.tanh()
    let u = ((SQ * x).tanh() * INV_TANH_SQ).clamp(-1., 1.);
    // Single-pass odd Chebyshev recurrence: T_{2k+1}(u) = 2*T_2(u)*T_{2k-1}(u) - T_{2k-3}(u).
    let t2 = 2. * u * u - 1.;
    let two_t2 = 2. * t2;
    let t3 = two_t2 * u - u;
    let t5 = two_t2 * t3 - u;
    let t7 = two_t2 * t5 - t3;
    let t9 = two_t2 * t7 - t5;
    let t11 = two_t2 * t9 - t7;
    let y = 0.5 * u
        + levels[0] * t3
        + levels[1] * t5
        + levels[2] * t7
        + levels[3] * t9
        + levels[4] * t11;
    // Peak about 1 however many harmonics are up (every T_k is 1 at u = 1).
    y / (0.5 + levels[0] + levels[1] + levels[2] + levels[3] + levels[4])
}

/// Oversampling with linear-phase windowed-sinc filters: Low = 4x (65 taps at the high rate),
/// High = 8x (129 taps). Both are 16 * OS + 1 taps long, so up then down adds exactly `LATENCY`
/// samples at the base rate in either quality, and the dry path never has to change.
pub const MAX_OS: usize = 8;
const MAX_TAPS: usize = 16 * MAX_OS + 1;
pub const LATENCY: usize = 16;
/// History slots `up` reads (taps / OS + 1 = 17 in every quality).
const MAX_HIST: usize = 17;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Low,
    High,
    /// MULTI, LIGHT quality: 2x (33 taps, the same latency).
    Two,
}

impl Quality {
    pub fn factor(self) -> usize {
        match self {
            Quality::Low => 4,
            Quality::High => 8,
            Quality::Two => 2,
        }
    }
}

pub struct Oversampler {
    os: usize,
    taps: usize,
    h: [f32; MAX_TAPS],
    /// MULTI speed-up: `h` laid out per history slot, one lane per high-rate phase (0 where a
    /// phase has no tap), so `up` sums every phase at once in the same order as before.
    poly: [[f32; MAX_OS]; MAX_HIST],
    /// Base-rate input history, newest first, doubled so a slice never wraps.
    hist: [f32; 2 * (MAX_TAPS / 2 + 2)],
    hist_len: usize,
    hist_pos: usize,
    /// High-rate history for the down filter, newest first, doubled.
    down: [f32; 2 * MAX_TAPS],
    down_pos: usize,
}

impl Default for Oversampler {
    fn default() -> Self {
        Self::new(Quality::Low)
    }
}

impl Oversampler {
    pub fn new(q: Quality) -> Self {
        let os = q.factor();
        let taps = 16 * os + 1;
        let mut h = [0f32; MAX_TAPS];
        let fc = 0.45 / os as f64; // cutoff as a fraction of the high rate
        let mid = (taps - 1) as f64 / 2.;
        let mut sum = 0.;
        let tau = std::f64::consts::TAU;
        for (i, v) in h.iter_mut().enumerate().take(taps) {
            let t = i as f64 - mid;
            let sinc = if t == 0. { 2. * fc } else { (tau * fc * t).sin() / (std::f64::consts::PI * t) };
            // Blackman window.
            let n = (taps - 1) as f64;
            let w = 0.42 - 0.5 * (tau * i as f64 / n).cos() + 0.08 * (2. * tau * i as f64 / n).cos();
            *v = (sinc * w) as f32;
            sum += sinc * w;
        }
        for v in h.iter_mut().take(taps) {
            *v = (*v as f64 / sum) as f32;
        }
        let hist_len = taps / os + 1;
        let mut poly = [[0f32; MAX_OS]; MAX_HIST];
        for j in 0..os {
            let (first, skip) = if j == os - 1 { (0, 0) } else { (j + 1, 1) };
            let (mut t, mut q) = (first, skip);
            while t < taps {
                poly[q][j] = h[t];
                t += os;
                q += 1;
            }
        }
        Self { os, taps, h, poly, hist: [0.; 2 * (MAX_TAPS / 2 + 2)], hist_len, hist_pos: 0, down: [0.; 2 * MAX_TAPS], down_pos: 0 }
    }

    pub fn factor(&self) -> usize {
        self.os
    }

    pub fn reset(&mut self) {
        self.hist = [0.; 2 * (MAX_TAPS / 2 + 2)];
        self.down = [0.; 2 * MAX_TAPS];
    }

    /// One base-rate sample in, `factor()` high-rate samples out (the rest of the array is 0).
    ///
    /// The same as stuffing OS - 1 zeros before each sample (times OS) and filtering at the high
    /// rate, but polyphase: only the taps that land on real samples are summed.
    pub fn up(&mut self, x: f32) -> [f32; MAX_OS] {
        let (os, len) = (self.os, self.hist_len);
        debug_assert_eq!(len, MAX_HIST);
        self.hist_pos = if self.hist_pos == 0 { len - 1 } else { self.hist_pos - 1 };
        self.hist[self.hist_pos] = x * os as f32;
        self.hist[self.hist_pos + len] = x * os as f32;
        let xs = &self.hist[self.hist_pos..self.hist_pos + MAX_HIST]; // xs[q] = x[n - q] * OS
        // Each lane is one phase's sum, term by term in the old order (a phase's missing first
        // tap adds 0 * x to 0, which leaves it 0).
        let mut out = [0f32; MAX_OS];
        for (row, &v) in self.poly.iter().zip(xs) {
            for j in 0..MAX_OS {
                out[j] += row[j] * v;
            }
        }
        out
    }

    /// `factor()` high-rate samples in, one base-rate sample out.
    pub fn down(&mut self, x: &[f32; MAX_OS]) -> f32 {
        self.push_down(x);
        let d = &self.down[self.down_pos..self.down_pos + self.taps];
        self.h[..self.taps].iter().zip(d).fold(-0.0, |a, (h, v)| a + h * v)
    }

    fn push_down(&mut self, x: &[f32; MAX_OS]) {
        let taps = self.taps;
        for &v in &x[..self.os] {
            self.down_pos = if self.down_pos == 0 { taps - 1 } else { self.down_pos - 1 };
            self.down[self.down_pos] = v;
            self.down[self.down_pos + taps] = v;
        }
    }

    /// `down` for two channels at once (the same sums, side by side).
    #[inline]
    pub fn down2(a: &mut Self, b: &mut Self, xa: &[f32; MAX_OS], xb: &[f32; MAX_OS]) -> [f32; 2] {
        a.push_down(xa);
        b.push_down(xb);
        let taps = a.taps;
        let (da, db) = (&a.down[a.down_pos..a.down_pos + taps], &b.down[b.down_pos..b.down_pos + taps]);
        let ha = &a.h[..taps];
        #[cfg(target_arch = "aarch64")]
        unsafe {
            use std::arch::aarch64::*;
            let mut va0 = vdupq_n_f32(0.);
            let mut va1 = vdupq_n_f32(0.);
            let mut vb0 = vdupq_n_f32(0.);
            let mut vb1 = vdupq_n_f32(0.);
            let hp = ha.as_ptr();
            let dap = da.as_ptr();
            let dbp = db.as_ptr();
            let mut t = 0;
            while t + 8 <= taps {
                let h0 = vld1q_f32(hp.add(t));
                let h1 = vld1q_f32(hp.add(t + 4));
                va0 = vfmaq_f32(va0, h0, vld1q_f32(dap.add(t)));
                va1 = vfmaq_f32(va1, h1, vld1q_f32(dap.add(t + 4)));
                vb0 = vfmaq_f32(vb0, h0, vld1q_f32(dbp.add(t)));
                vb1 = vfmaq_f32(vb1, h1, vld1q_f32(dbp.add(t + 4)));
                t += 8;
            }
            let mut s0 = vaddvq_f32(vaddq_f32(va0, va1));
            let mut s1 = vaddvq_f32(vaddq_f32(vb0, vb1));
            while t < taps {
                s0 += ha[t] * da[t];
                s1 += ha[t] * db[t];
                t += 1;
            }
            return [s0, s1];
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            let hb = &b.h[..taps];
            let mut acc = [-0.0f32; 2];
            for t in 0..taps {
                acc[0] += ha[t] * da[t];
                acc[1] += hb[t] * db[t];
            }
            acc
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knees_are_in_order() {
        assert!(Kind::Germanium.knee() < Kind::Silicon.knee());
        assert!(Kind::Silicon.knee() < Kind::Led.knee());
        assert!((Kind::Silicon.knee() - 0.58).abs() < 0.05);
    }

    #[test]
    fn chebyshev_makes_the_harmonic() {
        // T_k(cos a) = cos(k a)
        for k in [3, 5, 11] {
            let a = 0.37f32;
            assert!((cheby(k, a.cos()) - (k as f32 * a).cos()).abs() < 1e-4);
        }
    }

    #[test]
    fn lopsided_diodes_clip_the_sides_differently() {
        let up = Side { kind: Kind::Germanium, cap: 22e-9 };
        let down = Side { kind: Kind::Led, cap: 22e-9 };
        let mut c = Clipper::default();
        let dt = 1. / 192_000.;
        let (mut hi, mut lo) = (0f32, 0f32);
        for t in 0..19_200 {
            let v = c.process(8. * (std::f32::consts::TAU * 100. * t as f32 * dt).sin(), &up, &down, dt);
            hi = hi.max(v);
            lo = lo.min(v);
        }
        assert!(hi > 0.15 && hi < 0.5, "germanium top {hi}");
        assert!(lo < -1.4 && lo > -2.2, "LED bottom {lo}");
    }

    #[test]
    fn oversampler_passes_a_low_tone_with_its_latency_in_both_qualities() {
        for q in [Quality::Low, Quality::High] {
            let mut o = Oversampler::new(q);
            let mut out = Vec::new();
            let input: Vec<f32> = (0..2000).map(|t| (std::f32::consts::TAU * 1000. * t as f32 / 48_000.).sin()).collect();
            for &x in &input {
                let hi = o.up(x);
                out.push(o.down(&hi));
            }
            for t in 500..1500 {
                assert!((out[t] - input[t - LATENCY]).abs() < 0.01, "{q:?} at {t}: {} vs {}", out[t], input[t - LATENCY]);
            }
        }
    }

    #[test]
    fn polyphase_up_matches_zero_stuffing() {
        for q in [Quality::Low, Quality::High] {
            let mut o = Oversampler::new(q);
            let (os, taps) = (o.os, o.taps);
            let h = o.h;
            let input: Vec<f32> = (0..300).map(|t| ((t * 7919) % 97) as f32 / 48. - 1.).collect();
            let mut stuffed = Vec::new();
            for &x in &input {
                for j in 0..os {
                    stuffed.push(if j == os - 1 { x * os as f32 } else { 0. });
                }
            }
            for (n, &x) in input.iter().enumerate() {
                let got = o.up(x);
                for j in 0..os {
                    let k = n * os + j;
                    let want: f32 = (0..taps).filter(|&t| t <= k).map(|t| h[t] * stuffed[k - t]).sum();
                    assert!((got[j] - want).abs() < 1e-4, "{q:?} n {n} j {j}: {} vs {want}", got[j]);
                }
            }
        }
    }
}
