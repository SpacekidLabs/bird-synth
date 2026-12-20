//! The effect around the modes: the input summed to mono, Pre-delay, the chosen mode's tail
//! (a 40 ms crossfade when the mode changes, the new mode starting from silence), then Mix.

use crate::comp::{Comp, CompSettings};
use crate::dsp::{Biquad, Kind};
use crate::reverb::{Delay, Mode, Modes, Settings};
use crate::wet::{DiodeSettings, WetDiode};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub mode: Mode,
    pub s: Settings,
    /// Seconds.
    pub predelay: f32,
    /// 0..1
    pub mix: f32,
    /// A compressor on the tail only (ear test; off in the plugin).
    pub comp: CompSettings,
    /// Drive: a basic ODD DIODE on the tail only.
    pub diode: DiodeSettings,
}

/// Longest Pre-delay, seconds.
pub const MAX_PREDELAY: f32 = 0.25;
const FADE: f32 = 0.04;

pub struct Engine {
    sr: f32,
    modes: Modes,
    pre: Delay,
    pre_len: f32,
    now: Mode,
    /// The mode fading out, and how far the fade is (1 → 0).
    old: Option<Mode>,
    fade: f32,
    fade_step: f32,
    started: bool,
    diode: WetDiode,
    comp: Comp,
    /// Polish eq: low cut and box dip per side.
    eq: [[Biquad; 2]; 2],
    /// Polish duck: the input's level, and how fast it follows.
    duck_env: f32,
    duck_att: f32,
    duck_rel: f32,
}

impl Engine {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sr: sample_rate,
            modes: Modes::new(sample_rate),
            pre: Delay::new((MAX_PREDELAY * sample_rate) as usize + 4),
            pre_len: 1.,
            now: Mode::Hall,
            old: None,
            fade: 0.,
            fade_step: 1. / (FADE * sample_rate),
            started: false,
            diode: WetDiode::new(sample_rate),
            comp: Comp::new(sample_rate),
            eq: std::array::from_fn(|_| [Biquad::new(Kind::Hp, sample_rate, 90., 0.6, 0.), Biquad::new(Kind::Peak, sample_rate, 350., 0.8, -2.5)]),
            duck_env: 0.,
            duck_att: crate::dsp::coef(sample_rate, 0.008),
            duck_rel: crate::dsp::coef(sample_rate, 0.35),
        }
    }

    pub fn reset(&mut self) {
        for m in Mode::ALL {
            self.modes.reset(m);
        }
        self.pre.reset();
        self.diode.reset();
        self.comp.reset();
        for b in self.eq.iter_mut().flatten() {
            b.reset();
        }
        self.duck_env = 0.;
        self.old = None;
    }

    /// Call every 32 samples or so (not per sample: it works out gains with `powf`).
    pub fn prepare(&mut self, c: &Controls) {
        if !self.started || c.mode != self.now {
            if self.started {
                self.old = Some(self.now);
                self.fade = 1.;
            }
            self.modes.reset(c.mode);
            self.now = c.mode;
            self.started = true;
        }
        self.modes.prepare(self.now, &c.s);
        if let Some(o) = self.old {
            self.modes.prepare(o, &c.s);
        }
        self.pre_len = (c.predelay.clamp(0., MAX_PREDELAY) * self.sr).max(1.);
    }

    #[inline]
    pub fn process(&mut self, x: [f32; 2], channels: usize, c: &Controls) -> [f32; 2] {
        let mono = if channels > 1 { 0.5 * (x[0] + x[1]) } else { x[0] };
        self.pre.push(mono);
        let d = self.pre.frac(self.pre_len);
        let mut wet = self.modes.run(self.now, d, c.s.drive);
        if let Some(o) = self.old {
            let w = self.modes.run(o, d, c.s.drive);
            let (a, b) = (self.fade, 1. - self.fade);
            wet = [w[0] * a + wet[0] * b, w[1] * a + wet[1] * b];
            self.fade -= self.fade_step;
            if self.fade <= 0. {
                self.old = None;
            }
        }
        let p = c.s.polish;
        if p.eq {
            for (k, w) in wet.iter_mut().enumerate() {
                for b in &mut self.eq[k] {
                    *w = b.run(*w);
                }
            }
        }
        wet = self.comp.process(wet, &c.comp);
        if p.duck {
            // Up to about 6 dB under loud playing; full again ~0.3 s after it stops.
            let lvl = if channels > 1 { 0.5 * (x[0].abs() + x[1].abs()) } else { x[0].abs() };
            let a = if lvl > self.duck_env { self.duck_att } else { self.duck_rel };
            self.duck_env += a * (lvl - self.duck_env);
            let g = 1. / (1. + 4. * self.duck_env);
            wet = [wet[0] * g, wet[1] * g];
        }
        // Drive (off at 0: then only the clean tail's 16-sample latency).
        wet = self.diode.process(wet, &c.diode);
        let dry = if channels > 1 { x } else { [x[0], x[0]] };
        let out = [dry[0] * (1. - c.mix) + wet[0] * c.mix, dry[1] * (1. - c.mix) + wet[1] * c.mix];
        if channels > 1 {
            out
        } else {
            [0.5 * (out[0] + out[1]), 0.]
        }
    }
}
