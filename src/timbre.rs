//! Modal bodies, continuous/particle exciters, and a moving formant filter.
//! Mode families are artistic spectra, not measurements of specific objects.
use crate::dsp::{Guide, DAMPER_HIGHS};
use crate::tuning::Snap;
use std::f32::consts::{PI, TAU};

/// The most modes a body has; a multiple of `LANES`.
const MODES: usize = 32;
/// Modes computed side by side.
#[cfg_attr(target_arch = "aarch64", allow(dead_code))]
const LANES: usize = 4;
/// Level of each exciter alone next to GRAINS, averaged over all bodies
/// (measured at the default Energy). DUST is raised less than measured, so that
/// its sparse impulses stay inside the waveguides' limits.
/// The body limits the bow, the jet and the reed instead: `Touch` has them.
const EXCITER_LEVEL: [f32; 8] = [0.052, 0., 0., 0.05, 1.41, 1., 0.2, 0.];
/// Which of them an exciter is.
const LISTENS: [Option<usize>; 8] = [None, Some(0), Some(1), None, None, None, None, Some(2)];
/// Output gain that brings a waveguide to the level of a modal body.
const GUIDE_GAIN: [f32; 2] = [0.14, 0.111];
/// How a modal body is built and how it loses its sound.
struct Material {
    /// Ascending frequency ratios; their count is a multiple of `LANES`.
    ratios: &'static [f32],
    /// Dense bodies: at zero Structure, every mode goes to its nearest harmonic
    /// instead of the harmonic of its rank, so that they stay dense.
    nearest: bool,
    /// Decay time of the fundamental, next to the Decay control.
    life: f32,
    /// Loss of the upper modes without any damping, and per unit of damping.
    loss: [f32; 2],
    /// How the loss grows: 1 with the frequency, 0 with its square root.
    steep: f32,
    /// How fast the upper modes get weaker.
    tilt: f32,
    /// Strength of the upper modes next to the fundamental.
    upper: f32,
    /// Output level that keeps the bodies equally loud.
    level: f32,
    /// How it meets the bow, the jet and the reed.
    grip: [Grip; 3],
    /// How fast the upper modes lose touch with them: 0 is not at all.
    reach: f32,
    /// How much of their scraping and hissing it picks up.
    hiss: f32,
}
/// How one material answers one of the exciters that listen to it.
#[derive(Clone, Copy)]
struct Grip {
    /// Strength of the coupling: how soon the body sounds, and how rough.
    hold: f32,
    /// Amplitude that keeps the pairs equally loud.
    level: f32,
}
impl Grip {
    /// For an exciter that is only a share of two. A bow and a jet together also
    /// let go, or the weaker one would hold the body still.
    fn sized(self, share: f32, alone: bool) -> Self {
        Self {
            hold: if alone { self.hold } else { self.hold * share },
            level: self.level * share.max(0.001),
        }
    }
}
const fn grip(hold: f32, level: f32) -> Grip {
    Grip { hold, level }
}
const MATERIALS: [Material; 6] = [
    // String
    Material {
        ratios: &[1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12.],
        nearest: false,
        life: 1.,
        loss: [0., 1.7],
        steep: 1.,
        tilt: 1.,
        upper: 1.0,
        level: 1.0,
        grip: [grip(1.5, 0.32), grip(0.5, 1.15), grip(0.4, 0.48)],
        reach: 0.,
        hiss: 1.,
    },
    // Tube: odd harmonics
    Material {
        ratios: &[1., 3., 5., 7., 9., 11., 13., 15., 17., 19., 21., 23.],
        nearest: false,
        life: 1.,
        loss: [0., 1.7],
        steep: 1.,
        tilt: 1.,
        upper: 1.0,
        level: 1.0,
        grip: [grip(0.6, 0.44), grip(0.4, 0.62), grip(1., 0.56)],
        reach: 0.,
        hiss: 1.,
    },
    // Plate: a long rectangle, as dense at the top as at the bottom. It rings.
    Material {
        ratios: &[
            1., 1.47, 2.254, 3.351, 3.53, 4., 4.762, 4.784, 5.881, 6.486, 7.292, 7.746, 8.216,
            8.524, 9., 9.016, 10.097, 10.875, 11.053, 11.508, 13.232, 13.404, 13.539, 13.649,
            14.119, 14.903, 15.27, 16., 16.069, 16.517, 17.411, 17.621,
        ],
        nearest: true,
        life: 1.,
        loss: [0.06, 1.1],
        steep: 0.,
        tilt: 0.5,
        upper: 1.6,
        level: 0.93,
        grip: [grip(0.9, 0.48), grip(0.4, 0.69), grip(0.5, 0.64)],
        reach: 0.35,
        hiss: 2.6,
    },
    // Membrane: an ideal circular one, crowded and quickly dead.
    Material {
        ratios: &[
            1., 1.593, 2.136, 2.295, 2.653, 2.917, 3.155, 3.5, 3.598, 3.647, 4.059, 4.132, 4.23,
            4.601, 4.61, 4.832, 4.903, 5.084, 5.131, 5.412, 5.54, 5.553, 5.651, 5.977, 6.019,
            6.153, 6.163, 6.209, 6.483, 6.529, 6.669, 6.746,
        ],
        nearest: true,
        life: 0.3,
        loss: [0.5, 2.2],
        steep: 1.,
        tilt: 2.,
        upper: 1.2,
        level: 1.37,
        grip: [grip(1., 0.50), grip(0.9, 0.68), grip(0.65, 0.65)],
        reach: 1.4,
        hiss: 1.6,
    },
    // Bell: the upper modes come in pairs that beat, and die before the low ones.
    Material {
        ratios: &[
            1., 2., 2.008, 2.41, 2.417, 3.02, 3.031, 4.17, 4.186, 5.43, 5.447, 6.8, 6.83, 7.79,
            8.93, 8.96, 10.7, 10.74, 12., 13.3, 13.36, 16.1, 16.17, 19.5,
        ],
        nearest: true,
        life: 1.,
        loss: [0.03, 1.4],
        steep: 0.5,
        tilt: 1.,
        upper: 1.3,
        level: 0.95,
        grip: [grip(0.5, 0.27), grip(0.4, 0.68), grip(0.4, 0.36)],
        reach: 1.2,
        hiss: 0.8,
    },
    // Crystal: few modes, and the high ones ring almost as long as the low ones.
    Material {
        ratios: &[
            1., 1.414, 1.732, 2.236, 2.828, 3.317, 4.123, 5.099, 6.403, 8.062, 10.05, 12.04,
        ],
        nearest: false,
        life: 1.,
        loss: [0., 0.3],
        steep: 0.,
        tilt: 0.2,
        upper: 1.8,
        level: 0.9,
        grip: [grip(0.5, 0.50), grip(0.45, 0.68), grip(0.35, 0.66)],
        reach: 1.8,
        hiss: 0.25,
    },
];
/// Semitones that a membrane starts above its pitch when struck at full velocity.
const MEMBRANE_DROP: f32 = 2.;
/// Time constant in seconds of its drop to the pitch.
const MEMBRANE_DROP_TIME: f32 = 0.06;
/// How much of an exciter is a strike. Only strikes bend a membrane: it would
/// move off the pitch of an exciter that goes on.
pub(crate) fn struck(exciter: usize, morph: f32) -> f32 {
    const STRUCK: [f32; 8] = [1., 0., 0., 1., 0., 0., 0., 0.];
    STRUCK[exciter.min(7)] * (1. - morph) + STRUCK[(exciter + 1) % 8] * morph
}
impl Material {
    /// The fundamental is always 1:1. Structure moves only the upper modes.
    fn ratio(&self, i: usize, structure: f32) -> f32 {
        let ratio = self.ratios[i];
        if i == 0 {
            return 1.;
        }
        let harmonic = if self.nearest {
            ratio.round().max(2.)
        } else {
            (i + 1) as f32
        };
        harmonic + (ratio - harmonic) * structure
    }
    /// The decay time of a mode.
    fn life(&self, ratio: f32, decay: f32, damping: f32) -> f32 {
        let above = (ratio - 1.).max(0.);
        let growth = above.sqrt() * (1. - self.steep) + above * self.steep;
        let loss = (self.loss[0] + self.loss[1] * damping) * growth;
        (decay * self.life / (1. + loss)).max(0.025)
    }
    /// How strongly a mode is excited.
    fn gain(&self, i: usize, scan: f32, position: f32, damping: f32, guide: bool) -> f32 {
        if i == 0 {
            return 0.42;
        }
        let last = (self.ratios.len() - 1) as f32;
        let place = i as f32 / last;
        let focus = place - scan;
        // The waveguides have no scan.
        let scan_gain = if guide {
            1.
        } else {
            0.14 + 0.86 * (-focus * focus * 14.).exp()
        };
        let strike = 0.2 + 0.8 * ((i + 1) as f32 * PI * position).sin().abs();
        let rolloff = (1. + place * 11. * (0.08 + damping * 0.22) * self.tilt).recip();
        // More modes share the energy of the first bodies' eleven upper ones.
        0.22 * self.upper * (11. / last).sqrt() * scan_gain * strike * rolloff
    }
}
/// The partials of a model as ratio and strength, for drawing: the gains of the
/// modal bank at middle pitch, before decay. Waveguides are drawn the same way.
pub(crate) fn partials(
    model: usize,
    structure: f32,
    scan: f32,
    position: f32,
    damping: f32,
) -> impl Iterator<Item = (f32, f32)> {
    let guide = model < 2;
    let material = &MATERIALS[model];
    let structure = if guide { 1. } else { structure };
    (0..material.ratios.len()).map(move |i| {
        (
            material.ratio(i, structure),
            material.gain(i, scan, position, damping, guide),
        )
    })
}
/// How much harder an exciter holds a body that dies faster.
const PUSH: f32 = 40.;
/// Samples in the longest jet.
const JET: usize = 4096;
/// The exciters that listen to the body, as the voice plays them.
#[derive(Clone, Copy)]
pub(crate) struct Touch {
    /// Shares of the bow, the jet and the reed.
    pub shares: [f32; 3],
    /// How hard the player drives; sets the loudness.
    pub amount: f32,
    /// Bow force, breath and lip: 0 to 1. Sets the tone.
    pub pressure: f32,
    /// Unevenness of the drive.
    pub noise: f32,
    /// What scrapes and hisses past the body.
    pub hiss: f32,
    pub fold: f32,
    pub brightness: f32,
    /// Where it touches a string.
    pub position: f32,
}
impl Touch {
    #[cfg(test)]
    pub const NONE: Self = Self {
        shares: [0.; 3],
        amount: 0.,
        pressure: 0.,
        noise: 0.,
        hiss: 0.,
        fold: 0.,
        brightness: 0.5,
        position: 0.3,
    };
    fn active(&self) -> bool {
        self.amount > 1e-7 && self.shares != [0.; 3]
    }
}
/// Where an exciter meets a body. Every force below is limited, however the
/// body moves, so the loop stays bounded.
struct Contact {
    jet: Vec<f32>,
    write: usize,
    smooth: f32,
    /// The jet's force: a jet is slow.
    swing: f32,
    /// What the coefficients were made for, and they: of the smoothing and the
    /// jet, and the jet's travel.
    key: [f32; 4],
    coeffs: [f32; 2],
    travel: f32,
    used: bool,
}
/// Cutoff of the jet's slowness, next to the pitch.
const SLOW: f32 = 1.2;
impl Contact {
    fn new() -> Self {
        Self {
            jet: vec![0.; JET],
            write: 0,
            smooth: 0.,
            swing: 0.,
            key: [f32::NAN; 4],
            coeffs: [0.; 2],
            travel: 1.,
            used: false,
        }
    }
    fn reset(&mut self) {
        if self.used {
            self.jet.fill(0.);
        }
        self.write = 0;
        self.smooth = 0.;
        self.swing = 0.;
        self.used = false;
    }
    /// The force on a body that moves with `motion`.
    fn force(&mut self, touch: &Touch, grips: &[Grip; 3], motion: f32, freq: f32, sr: f32) -> f32 {
        self.used = true;
        let p = touch.pressure;
        let motion = motion / touch.amount;
        let key = [freq, touch.brightness, p, sr];
        if key != self.key {
            self.key = key;
            let w = TAU * freq.max(1.) / sr;
            let smooth = 3. + 60. * touch.brightness * touch.brightness * (0.2 + 1.8 * p);
            self.coeffs = [smooth, SLOW].map(|times| 1. - (-w * times).exp());
            // Half a period from the lip to the edge and back on the body, less
            // what the two filters take: the note stays in tune.
            let lag = |c: f32| ((1. - c) * w.sin()).atan2(1. - (1. - c) * w.cos());
            let late = lag(self.coeffs[0]) + lag(self.coeffs[1]);
            self.travel = ((PI - late) / w).clamp(1., (JET - 2) as f32);
        }
        self.jet[self.write] = motion;
        let travel = self.travel;
        let whole = travel as usize;
        let part = travel - whole as f32;
        let mask = JET - 1;
        let i0 = self.write.wrapping_sub(whole) & mask;
        let i1 = i0.wrapping_sub(1) & mask;
        let late = self.jet[i0] * (1. - part) + self.jet[i1] * part;
        self.write = (self.write + 1) & mask;
        let mut force = 0.;
        let [bow, jet, reed] = touch.shares;
        let alone = bow == 0. || jet == 0.;
        if bow > 0. {
            // Friction: grows while the bow sticks, falls once it slips. A heavier
            // bow sticks longer.
            let Grip { hold, level } = grips[0].sized(bow, alone);
            let a = 1.1 - 0.15 * p;
            let slip = 1. + touch.noise - motion / level;
            let friction = (2. * a).sqrt() * 1.6487 * slip * (-a * slip * slip).exp();
            force += level * hold * (0.2 + 0.16 * p) * friction;
        }
        if jet > 0. {
            // The jet swings from one side of the edge to the other, and misses it
            // when it is blown too far. A loud body spoils it.
            let Grip { hold, level } = grips[1].sized(jet, alone);
            let side = 0.08 + 0.2 * p;
            let x = (late / level * (0.8 + 0.6 * p) + side + touch.noise).clamp(-1., 1.);
            let loud = (motion / level).clamp(-1.4, 1.4);
            let swing = (0.25 + 0.45 * p) * (x - x * x * x);
            self.swing += self.coeffs[1] * (swing - self.swing);
            force -= level * hold * (self.swing + 0.25 * loud * loud * loud);
        }
        if reed > 0. {
            // Air flows through the reed until its own pressure shuts it.
            let Grip { hold, level } = grips[2].sized(reed, alone);
            let open = 0.64 + 0.2 * p;
            let across = (open + touch.noise - motion / level).clamp(-1., 1.);
            force += level * hold * (0.9 + 0.3 * p) * across * (1. - across.abs());
        }
        if touch.fold > 0. {
            let folded = (force * (1.6 + 6. * touch.fold)).sin() * 0.4;
            force += (folded - force) * touch.fold;
        }
        self.smooth += self.coeffs[0] * (force - self.smooth);
        self.smooth * touch.amount
    }
}
type Modes = [f32; MODES];
#[repr(C, align(16))]
struct ModalBank {
    re: Modes,
    im: Modes,
    cr: Modes,
    ci: Modes,
    gain: Modes,
    target_cr: Modes,
    target_ci: Modes,
    target_gain: Modes,
    /// How each mode feels an exciter that listens, and answers it.
    reach: Modes,
    push: f32,
    count: usize,
    /// The part of the gain that belongs to the pole.
    pole_gain: Modes,
    /// `pole_gain * strike(position) * rolloff(damping) * scale`: cached so `scan` modulation avoids sin/div.
    base_gain: Modes,
    base_gain_key: [f32; 2],
    /// What the poles and the gains were last made for.
    pole_key: [f32; 7],
    gain_key: [f32; 3],
    counter: u32,
    initialized: bool,
    poles_settled: bool,
    gain_settled: bool,
}
impl ModalBank {
    fn new() -> Self {
        let zero = [0.; MODES];
        Self {
            re: zero,
            im: zero,
            cr: zero,
            ci: zero,
            gain: zero,
            target_cr: zero,
            target_ci: zero,
            target_gain: zero,
            reach: zero,
            push: 0.,
            count: 0,
            pole_gain: zero,
            base_gain: zero,
            base_gain_key: [f32::NAN; 2],
            pole_key: [f32::NAN; 7],
            gain_key: [f32::NAN; 3],
            counter: 0,
            initialized: false,
            poles_settled: false,
            gain_settled: false,
        }
    }
    fn reset(&mut self) {
        *self = Self::new();
    }
    #[cfg(test)]
    fn tick(
        &mut self,
        input: f32,
        freq: f32,
        decay: f32,
        damping: f32,
        damper: f32,
        drop: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        model: usize,
        sr: f32,
    ) -> f32 {
        self.turn(
            freq, decay, damping, damper, drop, structure, scan, position, snap, model, sr,
        );
        self.drive(input, 0.)
    }
    /// The motion under an exciter, from what rings already.
    #[inline]
    #[allow(clippy::needless_return)]
    fn motion(&self) -> f32 {
        #[cfg(target_arch = "aarch64")]
        unsafe {
            use std::arch::aarch64::*;
            let mut v_sum0 = vdupq_n_f32(0.);
            let mut v_sum1 = vdupq_n_f32(0.);
            let re_ptr = self.re.as_ptr();
            let r_ptr = self.reach.as_ptr();
            let mut i = 0;
            while i + 8 <= self.count {
                v_sum0 = vfmaq_f32(v_sum0, vld1q_f32(re_ptr.add(i)), vld1q_f32(r_ptr.add(i)));
                v_sum1 = vfmaq_f32(
                    v_sum1,
                    vld1q_f32(re_ptr.add(i + 4)),
                    vld1q_f32(r_ptr.add(i + 4)),
                );
                i += 8;
            }
            if i < self.count {
                v_sum0 = vfmaq_f32(v_sum0, vld1q_f32(re_ptr.add(i)), vld1q_f32(r_ptr.add(i)));
            }
            return vaddvq_f32(vaddq_f32(v_sum0, v_sum1)) * 0.45;
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            let mut sums = [0.; LANES];
            let pairs = self
                .re
                .chunks_exact(LANES)
                .zip(self.reach.chunks_exact(LANES));
            for (re, reach) in pairs.take(self.count / LANES) {
                for k in 0..LANES {
                    sums[k] += re[k] * reach[k];
                }
            }
            sums.iter().sum::<f32>() * 0.45
        }
    }
    /// Updates target poles/gains every 32 samples.
    #[inline]
    fn update_coeffs(
        &mut self,
        freq: f32,
        decay: f32,
        damping: f32,
        damper: f32,
        drop: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        model: usize,
        sr: f32,
    ) {
        let material = &MATERIALS[model];
        let count = material.ratios.len();
        self.count = count;
        if self.counter == 0 {
            let freq = if model == 3 && drop > 0. {
                freq * (drop * MEMBRANE_DROP / 12.).exp2()
            } else {
                freq
            };
            let key = [freq, decay, damping, damper, structure, model as f32, sr];
            let moved = snap.is_some() || key != self.pole_key;
            if moved {
                // A scale can change under the same key.
                self.pole_key = if snap.is_some() { [f32::NAN; 7] } else { key };
                for i in 0..count {
                    let ratio = material.ratio(i, structure);
                    let hz = match snap {
                        Some(snap) if i > 0 => freq * ratio * snap.factor(ratio),
                        _ => freq * ratio,
                    };
                    let omega = TAU * hz.min(sr * 0.45) / sr;
                    let life = material.life(ratio, decay, damping);
                    let radius = (-6.907755 / (life * sr)).exp().min(0.99999);
                    let (sin, cos) = omega.sin_cos();
                    let damped = if damper > 0. {
                        let rate = damper * (1. + DAMPER_HIGHS * (ratio - 1.));
                        radius * (-6.907755 * rate / sr).exp()
                    } else {
                        radius
                    };
                    self.target_cr[i] = damped * cos;
                    self.target_ci[i] = damped * sin;
                    let nyquist = (1. - ((hz / sr - 0.35) / 0.1).clamp(0., 1.)).max(0.);
                    self.pole_gain[i] =
                        nyquist * ((1. - radius) * sr / 48000.).sqrt() * 1.5 * material.level;
                    self.reach[i] = if material.reach == 0. {
                        nyquist
                    } else {
                        nyquist * ratio.powf(-material.reach)
                    };
                }
                // As much per period as a waveguide takes, more for a body that dies
                // fast: too much would drag it off its pitch.
                let total: f32 = self.reach[..count].iter().map(|r| r * r).sum();
                let loss = 6.907755 / (material.life(1., decay, damping) * sr);
                let turn = 2. * freq / sr;
                self.push = (turn + (PUSH * loss).min(0.8 * turn)).min(0.8 / total.max(0.1)) / 0.45;
                self.poles_settled = false;
            }
            let bg_key = [position, damping];
            if moved || bg_key != self.base_gain_key {
                self.base_gain_key = bg_key;
                let last = (count - 1) as f32;
                let inv_last = last.recip();
                let scale = 0.22 * material.upper * (11. * inv_last).sqrt();
                let damp_term = 11. * (0.08 + damping * 0.22) * material.tilt;
                self.base_gain[0] = 0.42 * self.pole_gain[0];
                for i in 1..count {
                    let place = i as f32 * inv_last;
                    let strike = 0.2 + 0.8 * ((i + 1) as f32 * PI * position).sin().abs();
                    let rolloff = (1. + place * damp_term).recip();
                    self.base_gain[i] = scale * strike * rolloff * self.pole_gain[i];
                }
            }
            let key = [scan, position, damping];
            if moved || key != self.gain_key {
                self.gain_key = key;
                // Gaussian recurrence: exp(-14 * (i*h - scan)^2) needs only 2 exp() calls
                // instead of `count - 1` exp() calls, exact to f32 precision in f64.
                let h = 1.0_f64 / (count - 1) as f64;
                let s = scan as f64;
                let x1 = h - s;
                let mut g = (-14.0 * x1 * x1).exp();
                let mut r = (-14.0 * (2.0 * h * x1 + h * h)).exp();
                let d = (-28.0 * h * h).exp();
                self.target_gain[0] = self.base_gain[0];
                for i in 1..count {
                    let scan_gain = 0.14 + 0.86 * (g as f32);
                    self.target_gain[i] = self.base_gain[i] * scan_gain;
                    g *= r;
                    r *= d;
                }
                self.gain_settled = false;
            }
            if !self.initialized {
                self.cr = self.target_cr;
                self.ci = self.target_ci;
                self.gain = self.target_gain;
                self.poles_settled = true;
                self.gain_settled = true;
            }
            self.initialized = true;
        }
        self.counter = (self.counter + 1) & 31;
    }
    /// Moves on by one sample without any input. `drop` is the strike's share of
    /// the membrane's pitch drop, 0 to 1.
    #[allow(clippy::needless_return)]
    fn turn(
        &mut self,
        freq: f32,
        decay: f32,
        damping: f32,
        damper: f32,
        drop: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        model: usize,
        sr: f32,
    ) {
        self.update_coeffs(
            freq, decay, damping, damper, drop, structure, scan, position, snap, model, sr,
        );
        let count = self.count;
        #[cfg(target_arch = "aarch64")]
        unsafe {
            use std::arch::aarch64::*;
            let v_s = vdupq_n_f32(0.035);
            let re_ptr = self.re.as_mut_ptr();
            let im_ptr = self.im.as_mut_ptr();
            let cr_ptr = self.cr.as_mut_ptr();
            let ci_ptr = self.ci.as_mut_ptr();
            if !self.poles_settled {
                let tcr_ptr = self.target_cr.as_ptr();
                let tci_ptr = self.target_ci.as_ptr();
                let mut i = 0;
                while i < count {
                    let cr = vld1q_f32(cr_ptr.add(i));
                    let ci = vld1q_f32(ci_ptr.add(i));
                    let cr = vfmaq_f32(cr, vsubq_f32(vld1q_f32(tcr_ptr.add(i)), cr), v_s);
                    let ci = vfmaq_f32(ci, vsubq_f32(vld1q_f32(tci_ptr.add(i)), ci), v_s);
                    vst1q_f32(cr_ptr.add(i), cr);
                    vst1q_f32(ci_ptr.add(i), ci);
                    i += 4;
                }
            }
            if !self.gain_settled {
                let g_ptr = self.gain.as_mut_ptr();
                let tg_ptr = self.target_gain.as_ptr();
                let mut i = 0;
                while i < count {
                    let g = vld1q_f32(g_ptr.add(i));
                    let g = vfmaq_f32(g, vsubq_f32(vld1q_f32(tg_ptr.add(i)), g), v_s);
                    vst1q_f32(g_ptr.add(i), g);
                    i += 4;
                }
            }
            let mut i = 0;
            while i < count {
                let re = vld1q_f32(re_ptr.add(i));
                let im = vld1q_f32(im_ptr.add(i));
                let cr = vld1q_f32(cr_ptr.add(i));
                let ci = vld1q_f32(ci_ptr.add(i));
                let nr = vfmsq_f32(vmulq_f32(re, cr), im, ci);
                let ni = vfmaq_f32(vmulq_f32(re, ci), im, cr);
                vst1q_f32(re_ptr.add(i), nr);
                vst1q_f32(im_ptr.add(i), ni);
                i += 4;
            }
            return;
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            if !self.poles_settled {
                for i in 0..count {
                    self.cr[i] += (self.target_cr[i] - self.cr[i]) * 0.035;
                    self.ci[i] += (self.target_ci[i] - self.ci[i]) * 0.035;
                }
            }
            if !self.gain_settled {
                for i in 0..count {
                    self.gain[i] += (self.target_gain[i] - self.gain[i]) * 0.035;
                }
            }
            for start in (0..count).step_by(LANES) {
                let re = lane(&mut self.re, start);
                let im = lane(&mut self.im, start);
                let cr = lane(&mut self.cr, start);
                let ci = lane(&mut self.ci, start);
                for k in 0..LANES {
                    let x = re[k] * cr[k] - im[k] * ci[k];
                    im[k] = re[k] * ci[k] + im[k] * cr[k];
                    re[k] = x;
                }
            }
        }
    }
    /// Fused `turn` + `drive(input, 0)` when no listening exciter is active:
    /// halves memory traffic and uses 4-wide NEON SIMD on Apple Silicon.
    #[inline]
    #[allow(clippy::needless_return)]
    fn tick_direct(
        &mut self,
        input: f32,
        freq: f32,
        decay: f32,
        damping: f32,
        damper: f32,
        drop: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        model: usize,
        sr: f32,
    ) -> f32 {
        self.update_coeffs(
            freq, decay, damping, damper, drop, structure, scan, position, snap, model, sr,
        );
        let count = self.count;
        #[cfg(target_arch = "aarch64")]
        unsafe {
            use std::arch::aarch64::*;
            let v_in = vdupq_n_f32(input);
            let v_s = vdupq_n_f32(0.035);
            let mut v_sum0 = vdupq_n_f32(0.);
            let mut v_sum1 = vdupq_n_f32(0.);
            let mut v_max0 = vdupq_n_f32(0.);
            let mut v_max1 = vdupq_n_f32(0.);
            let re_ptr = self.re.as_mut_ptr();
            let im_ptr = self.im.as_mut_ptr();
            let cr_ptr = self.cr.as_mut_ptr();
            let ci_ptr = self.ci.as_mut_ptr();
            let g_ptr = self.gain.as_mut_ptr();
            let tcr_ptr = self.target_cr.as_ptr();
            let tci_ptr = self.target_ci.as_ptr();
            let tg_ptr = self.target_gain.as_ptr();
            let mut i = 0;
            if self.poles_settled && self.gain_settled {
                while i + 8 <= count {
                    let re0 = vld1q_f32(re_ptr.add(i));
                    let im0 = vld1q_f32(im_ptr.add(i));
                    let cr0 = vld1q_f32(cr_ptr.add(i));
                    let ci0 = vld1q_f32(ci_ptr.add(i));
                    let g0 = vld1q_f32(g_ptr.add(i));
                    let re1 = vld1q_f32(re_ptr.add(i + 4));
                    let im1 = vld1q_f32(im_ptr.add(i + 4));
                    let cr1 = vld1q_f32(cr_ptr.add(i + 4));
                    let ci1 = vld1q_f32(ci_ptr.add(i + 4));
                    let g1 = vld1q_f32(g_ptr.add(i + 4));
                    let nr0 = vfmaq_f32(vfmsq_f32(vmulq_f32(re0, cr0), im0, ci0), v_in, g0);
                    let ni0 = vfmaq_f32(vmulq_f32(re0, ci0), im0, cr0);
                    let nr1 = vfmaq_f32(vfmsq_f32(vmulq_f32(re1, cr1), im1, ci1), v_in, g1);
                    let ni1 = vfmaq_f32(vmulq_f32(re1, ci1), im1, cr1);
                    vst1q_f32(re_ptr.add(i), nr0);
                    vst1q_f32(im_ptr.add(i), ni0);
                    vst1q_f32(re_ptr.add(i + 4), nr1);
                    vst1q_f32(im_ptr.add(i + 4), ni1);
                    v_max0 = vmaxq_f32(v_max0, vfmaq_f32(vmulq_f32(nr0, nr0), ni0, ni0));
                    v_max1 = vmaxq_f32(v_max1, vfmaq_f32(vmulq_f32(nr1, nr1), ni1, ni1));
                    v_sum0 = vaddq_f32(v_sum0, ni0);
                    v_sum1 = vaddq_f32(v_sum1, ni1);
                    i += 8;
                }
                if i < count {
                    let re = vld1q_f32(re_ptr.add(i));
                    let im = vld1q_f32(im_ptr.add(i));
                    let cr = vld1q_f32(cr_ptr.add(i));
                    let ci = vld1q_f32(ci_ptr.add(i));
                    let g = vld1q_f32(g_ptr.add(i));
                    let nr = vfmaq_f32(vfmsq_f32(vmulq_f32(re, cr), im, ci), v_in, g);
                    let ni = vfmaq_f32(vmulq_f32(re, ci), im, cr);
                    vst1q_f32(re_ptr.add(i), nr);
                    vst1q_f32(im_ptr.add(i), ni);
                    v_max0 = vmaxq_f32(v_max0, vfmaq_f32(vmulq_f32(nr, nr), ni, ni));
                    v_sum0 = vaddq_f32(v_sum0, ni);
                }
            } else if self.poles_settled {
                while i + 8 <= count {
                    let re0 = vld1q_f32(re_ptr.add(i));
                    let im0 = vld1q_f32(im_ptr.add(i));
                    let cr0 = vld1q_f32(cr_ptr.add(i));
                    let ci0 = vld1q_f32(ci_ptr.add(i));
                    let g0 = vld1q_f32(g_ptr.add(i));
                    let tg0 = vld1q_f32(tg_ptr.add(i));
                    let g0 = vfmaq_f32(g0, vsubq_f32(tg0, g0), v_s);
                    let re1 = vld1q_f32(re_ptr.add(i + 4));
                    let im1 = vld1q_f32(im_ptr.add(i + 4));
                    let cr1 = vld1q_f32(cr_ptr.add(i + 4));
                    let ci1 = vld1q_f32(ci_ptr.add(i + 4));
                    let g1 = vld1q_f32(g_ptr.add(i + 4));
                    let tg1 = vld1q_f32(tg_ptr.add(i + 4));
                    let g1 = vfmaq_f32(g1, vsubq_f32(tg1, g1), v_s);
                    vst1q_f32(g_ptr.add(i), g0);
                    vst1q_f32(g_ptr.add(i + 4), g1);
                    let nr0 = vfmaq_f32(vfmsq_f32(vmulq_f32(re0, cr0), im0, ci0), v_in, g0);
                    let ni0 = vfmaq_f32(vmulq_f32(re0, ci0), im0, cr0);
                    let nr1 = vfmaq_f32(vfmsq_f32(vmulq_f32(re1, cr1), im1, ci1), v_in, g1);
                    let ni1 = vfmaq_f32(vmulq_f32(re1, ci1), im1, cr1);
                    vst1q_f32(re_ptr.add(i), nr0);
                    vst1q_f32(im_ptr.add(i), ni0);
                    vst1q_f32(re_ptr.add(i + 4), nr1);
                    vst1q_f32(im_ptr.add(i + 4), ni1);
                    v_max0 = vmaxq_f32(v_max0, vfmaq_f32(vmulq_f32(nr0, nr0), ni0, ni0));
                    v_max1 = vmaxq_f32(v_max1, vfmaq_f32(vmulq_f32(nr1, nr1), ni1, ni1));
                    v_sum0 = vaddq_f32(v_sum0, ni0);
                    v_sum1 = vaddq_f32(v_sum1, ni1);
                    i += 8;
                }
                if i < count {
                    let re = vld1q_f32(re_ptr.add(i));
                    let im = vld1q_f32(im_ptr.add(i));
                    let cr = vld1q_f32(cr_ptr.add(i));
                    let ci = vld1q_f32(ci_ptr.add(i));
                    let g = vld1q_f32(g_ptr.add(i));
                    let tg = vld1q_f32(tg_ptr.add(i));
                    let g = vfmaq_f32(g, vsubq_f32(tg, g), v_s);
                    vst1q_f32(g_ptr.add(i), g);
                    let nr = vfmaq_f32(vfmsq_f32(vmulq_f32(re, cr), im, ci), v_in, g);
                    let ni = vfmaq_f32(vmulq_f32(re, ci), im, cr);
                    vst1q_f32(re_ptr.add(i), nr);
                    vst1q_f32(im_ptr.add(i), ni);
                    v_max0 = vmaxq_f32(v_max0, vfmaq_f32(vmulq_f32(nr, nr), ni, ni));
                    v_sum0 = vaddq_f32(v_sum0, ni);
                }
            } else {
                while i + 8 <= count {
                    let re0 = vld1q_f32(re_ptr.add(i));
                    let im0 = vld1q_f32(im_ptr.add(i));
                    let cr0 = vld1q_f32(cr_ptr.add(i));
                    let ci0 = vld1q_f32(ci_ptr.add(i));
                    let g0 = vld1q_f32(g_ptr.add(i));
                    let cr0 = vfmaq_f32(cr0, vsubq_f32(vld1q_f32(tcr_ptr.add(i)), cr0), v_s);
                    let ci0 = vfmaq_f32(ci0, vsubq_f32(vld1q_f32(tci_ptr.add(i)), ci0), v_s);
                    let g0 = vfmaq_f32(g0, vsubq_f32(vld1q_f32(tg_ptr.add(i)), g0), v_s);
                    let re1 = vld1q_f32(re_ptr.add(i + 4));
                    let im1 = vld1q_f32(im_ptr.add(i + 4));
                    let cr1 = vld1q_f32(cr_ptr.add(i + 4));
                    let ci1 = vld1q_f32(ci_ptr.add(i + 4));
                    let g1 = vld1q_f32(g_ptr.add(i + 4));
                    let cr1 = vfmaq_f32(cr1, vsubq_f32(vld1q_f32(tcr_ptr.add(i + 4)), cr1), v_s);
                    let ci1 = vfmaq_f32(ci1, vsubq_f32(vld1q_f32(tci_ptr.add(i + 4)), ci1), v_s);
                    let g1 = vfmaq_f32(g1, vsubq_f32(vld1q_f32(tg_ptr.add(i + 4)), g1), v_s);
                    vst1q_f32(cr_ptr.add(i), cr0);
                    vst1q_f32(ci_ptr.add(i), ci0);
                    vst1q_f32(g_ptr.add(i), g0);
                    vst1q_f32(cr_ptr.add(i + 4), cr1);
                    vst1q_f32(ci_ptr.add(i + 4), ci1);
                    vst1q_f32(g_ptr.add(i + 4), g1);
                    let nr0 = vfmaq_f32(vfmsq_f32(vmulq_f32(re0, cr0), im0, ci0), v_in, g0);
                    let ni0 = vfmaq_f32(vmulq_f32(re0, ci0), im0, cr0);
                    let nr1 = vfmaq_f32(vfmsq_f32(vmulq_f32(re1, cr1), im1, ci1), v_in, g1);
                    let ni1 = vfmaq_f32(vmulq_f32(re1, ci1), im1, cr1);
                    vst1q_f32(re_ptr.add(i), nr0);
                    vst1q_f32(im_ptr.add(i), ni0);
                    vst1q_f32(re_ptr.add(i + 4), nr1);
                    vst1q_f32(im_ptr.add(i + 4), ni1);
                    v_max0 = vmaxq_f32(v_max0, vfmaq_f32(vmulq_f32(nr0, nr0), ni0, ni0));
                    v_max1 = vmaxq_f32(v_max1, vfmaq_f32(vmulq_f32(nr1, nr1), ni1, ni1));
                    v_sum0 = vaddq_f32(v_sum0, ni0);
                    v_sum1 = vaddq_f32(v_sum1, ni1);
                    i += 8;
                }
                if i < count {
                    let re = vld1q_f32(re_ptr.add(i));
                    let im = vld1q_f32(im_ptr.add(i));
                    let cr = vld1q_f32(cr_ptr.add(i));
                    let ci = vld1q_f32(ci_ptr.add(i));
                    let g = vld1q_f32(g_ptr.add(i));
                    let cr = vfmaq_f32(cr, vsubq_f32(vld1q_f32(tcr_ptr.add(i)), cr), v_s);
                    let ci = vfmaq_f32(ci, vsubq_f32(vld1q_f32(tci_ptr.add(i)), ci), v_s);
                    let g = vfmaq_f32(g, vsubq_f32(vld1q_f32(tg_ptr.add(i)), g), v_s);
                    vst1q_f32(cr_ptr.add(i), cr);
                    vst1q_f32(ci_ptr.add(i), ci);
                    vst1q_f32(g_ptr.add(i), g);
                    let nr = vfmaq_f32(vfmsq_f32(vmulq_f32(re, cr), im, ci), v_in, g);
                    let ni = vfmaq_f32(vmulq_f32(re, ci), im, cr);
                    vst1q_f32(re_ptr.add(i), nr);
                    vst1q_f32(im_ptr.add(i), ni);
                    v_max0 = vmaxq_f32(v_max0, vfmaq_f32(vmulq_f32(nr, nr), ni, ni));
                    v_sum0 = vaddq_f32(v_sum0, ni);
                }
            }
            if vmaxvq_f32(vmaxq_f32(v_max0, v_max1)) > 4. {
                let mut sum = 0.0_f32;
                for k in 0..count {
                    let e = self.re[k] * self.re[k] + self.im[k] * self.im[k];
                    if e > 4. {
                        let limit = 2. / e.sqrt();
                        self.re[k] *= limit;
                        self.im[k] *= limit;
                    }
                    sum += self.im[k];
                }
                return sum * 0.45;
            }
            return vaddvq_f32(vaddq_f32(v_sum0, v_sum1)) * 0.45;
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            if !self.poles_settled {
                for i in 0..count {
                    self.cr[i] += (self.target_cr[i] - self.cr[i]) * 0.035;
                    self.ci[i] += (self.target_ci[i] - self.ci[i]) * 0.035;
                }
            }
            if !self.gain_settled {
                for i in 0..count {
                    self.gain[i] += (self.target_gain[i] - self.gain[i]) * 0.035;
                }
            }
            let mut sums = [0.; LANES];
            let mut max_e = 0.0_f32;
            for start in (0..count).step_by(LANES) {
                let re = lane(&mut self.re, start);
                let im = lane(&mut self.im, start);
                let cr = lane(&mut self.cr, start);
                let ci = lane(&mut self.ci, start);
                let gain = lane(&mut self.gain, start);
                for k in 0..LANES {
                    let nr = re[k] * cr[k] - im[k] * ci[k] + input * gain[k];
                    let ni = re[k] * ci[k] + im[k] * cr[k];
                    re[k] = nr;
                    im[k] = ni;
                    max_e = max_e.max(nr * nr + ni * ni);
                    sums[k] += ni;
                }
            }
            if max_e > 4. {
                let mut sum = 0.0_f32;
                for k in 0..count {
                    let e = self.re[k] * self.re[k] + self.im[k] * self.im[k];
                    if e > 4. {
                        let limit = 2. / e.sqrt();
                        self.re[k] *= limit;
                        self.im[k] *= limit;
                    }
                    sum += self.im[k];
                }
                return sum * 0.45;
            }
            (sums[0] + sums[1] + sums[2] + sums[3]) * 0.45
        }
    }
    /// Adds the input and an exciter's force, and returns the output.
    #[inline]
    #[allow(clippy::needless_return)]
    fn drive(&mut self, input: f32, force: f32) -> f32 {
        let force = force * self.push;
        #[cfg(target_arch = "aarch64")]
        unsafe {
            use std::arch::aarch64::*;
            let v_in = vdupq_n_f32(input);
            let v_f = vdupq_n_f32(force);
            let mut v_sum = vdupq_n_f32(0.);
            let mut v_max_e = vdupq_n_f32(0.);
            let re_ptr = self.re.as_mut_ptr();
            let im_ptr = self.im.as_mut_ptr();
            let g_ptr = self.gain.as_ptr();
            let r_ptr = self.reach.as_ptr();
            let mut i = 0;
            while i < self.count {
                let mut re = vld1q_f32(re_ptr.add(i));
                let im = vld1q_f32(im_ptr.add(i));
                re = vfmaq_f32(
                    vfmaq_f32(re, v_in, vld1q_f32(g_ptr.add(i))),
                    v_f,
                    vld1q_f32(r_ptr.add(i)),
                );
                vst1q_f32(re_ptr.add(i), re);
                let e = vfmaq_f32(vmulq_f32(re, re), im, im);
                v_max_e = vmaxq_f32(v_max_e, e);
                v_sum = vaddq_f32(v_sum, im);
                i += 4;
            }
            if vmaxvq_f32(v_max_e) > 4. {
                let mut sum = 0.0_f32;
                for k in 0..self.count {
                    let e = self.re[k] * self.re[k] + self.im[k] * self.im[k];
                    if e > 4. {
                        let limit = 2. / e.sqrt();
                        self.re[k] *= limit;
                        self.im[k] *= limit;
                    }
                    sum += self.im[k];
                }
                return sum * 0.45;
            }
            return vaddvq_f32(v_sum) * 0.45;
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            let mut sums = [0.; LANES];
            for start in (0..self.count).step_by(LANES) {
                let re = lane(&mut self.re, start);
                let im = lane(&mut self.im, start);
                let gain = lane(&mut self.gain, start);
                let reach = lane(&mut self.reach, start);
                for k in 0..LANES {
                    re[k] += input * gain[k] + force * reach[k];
                }
                let energy: [f32; LANES] = std::array::from_fn(|k| re[k] * re[k] + im[k] * im[k]);
                if energy.iter().fold(0_f32, |a, &b| a.max(b)) > 4. {
                    for k in 0..LANES {
                        let limit = 2. / energy[k].max(4.).sqrt();
                        re[k] *= limit;
                        im[k] *= limit;
                    }
                }
                for k in 0..LANES {
                    sums[k] += im[k];
                }
            }
            sums.iter().sum::<f32>() * 0.45
        }
    }
}
/// Fixed-size lanes let the compiler use vector instructions.
#[cfg(not(target_arch = "aarch64"))]
fn lane(x: &mut Modes, start: usize) -> &mut [f32; LANES] {
    (&mut x[start..start + LANES]).try_into().unwrap()
}
/// The resonators of one model, and of the next one it can morph into.
struct Resonators {
    guide: Guide,
    banks: [ModalBank; 2],
    contact: Contact,
    model: usize,
}
impl Resonators {
    fn new() -> Self {
        Self {
            guide: Guide::new(),
            banks: [ModalBank::new(), ModalBank::new()],
            contact: Contact::new(),
            model: 0,
        }
    }
    fn reset(&mut self) {
        self.guide.reset();
        for b in &mut self.banks {
            b.reset();
        }
        self.contact.reset();
    }
    /// The raw output, and the same at matched levels.
    fn tick(
        &mut self,
        input: f32,
        touch: &Touch,
        freq: f32,
        decay: f32,
        damp: f32,
        disp: f32,
        damper: f32,
        drop: f32,
        morph: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        sr: f32,
    ) -> [f32; 2] {
        let chosen = [self.model, (self.model + 1) % 6];
        // A zero morph skips the second body; its state resumes from silence.
        let slots = if morph < 0.00001 { 1 } else { 2 };
        // Only String -> Tube has two guide models. Its alternate tube
        // is an odd-mode bank so no delay state is ticked twice.
        let guided = |slot: usize| chosen[slot] < 2 && !(slot == 1 && chosen[0] == 0);
        if !touch.active() {
            // Fast path: no listening exciter (Pluck, Hit, FM, Grains, Dust).
            let mut outputs = [0.; 2];
            let mut gains = [1.; 2];
            for slot in 0..slots {
                let model = chosen[slot];
                let hiss = touch.hiss * touch.amount * MATERIALS[model].hiss;
                let inp = input + hiss;
                outputs[slot] = if guided(slot) {
                    gains[slot] = GUIDE_GAIN[model];
                    self.guide.turn(
                        freq,
                        decay,
                        damp,
                        disp,
                        damper,
                        model as u8,
                        touch.position,
                        sr,
                    );
                    self.guide.drive(inp, 0.)
                } else {
                    self.banks[slot].tick_direct(
                        inp, freq, decay, damp, damper, drop, structure, scan, position, snap,
                        model, sr,
                    )
                };
            }
            let [a, b] = [outputs[0] * (1. - morph), outputs[1] * morph];
            return [a + b, a * gains[0] + b * gains[1]];
        }
        let sides = [(1. - morph).sqrt(), morph.sqrt()];
        let mut motion = 0.;
        for slot in 0..slots {
            let model = chosen[slot];
            if guided(slot) {
                self.guide.turn(
                    freq,
                    decay,
                    damp,
                    disp,
                    damper,
                    model as u8,
                    touch.position,
                    sr,
                );
                motion += sides[slot] * GUIDE_GAIN[model] * self.guide.motion();
            } else {
                let bank = &mut self.banks[slot];
                bank.turn(
                    freq, decay, damp, damper, drop, structure, scan, position, snap, model, sr,
                );
                motion += sides[slot] * bank.motion();
            }
        }
        let [a, b] = chosen.map(|model| &MATERIALS[model].grip);
        let grips = std::array::from_fn(|i| Grip {
            hold: a[i].hold + (b[i].hold - a[i].hold) * morph,
            level: a[i].level + (b[i].level - a[i].level) * morph,
        });
        let force = self.contact.force(touch, &grips, motion, freq, sr);
        let mut outputs = [0.; 2];
        let mut gains = [1.; 2];
        for slot in 0..slots {
            let force = force * sides[slot];
            let hiss = touch.hiss * touch.amount * MATERIALS[chosen[slot]].hiss;
            let input = input + hiss;
            outputs[slot] = if guided(slot) {
                gains[slot] = GUIDE_GAIN[chosen[slot]];
                self.guide.drive(input, force / gains[slot])
            } else {
                self.banks[slot].drive(input, force)
            };
        }
        let [a, b] = [outputs[0] * (1. - morph), outputs[1] * morph];
        [a + b, a * gains[0] + b * gains[1]]
    }
}
/// Seconds to crossfade from the old model to the new one.
const MODEL_FADE: f32 = 0.006;
pub(crate) struct Body {
    sets: [Resonators; 2],
    current: usize,
    started: bool,
    /// Share of the previous model in the output.
    fade: f32,
    /// What is left of the last strike's pitch drop.
    drop: f32,
    drop_sr: f32,
    drop_decay: f32,
    fade_step: f32,
    /// Raw output, which drives the coupling.
    pub output: f32,
}
impl Body {
    pub fn new() -> Self {
        Self {
            sets: [Resonators::new(), Resonators::new()],
            current: 0,
            started: false,
            fade: 0.,
            drop: 0.,
            drop_sr: 0.,
            drop_decay: 1.,
            fade_step: 0.,
            output: 0.,
        }
    }
    pub fn reset(&mut self) {
        for set in &mut self.sets {
            set.reset();
        }
        self.started = false;
        self.fade = 0.;
        self.drop = 0.;
        self.output = 0.;
    }
    /// A strike tightens the membrane for a moment.
    pub fn strike(&mut self, velocity: f32) {
        self.drop = self.drop.max(velocity);
    }
    pub fn tick(
        &mut self,
        input: f32,
        touch: &Touch,
        freq: f32,
        decay: f32,
        damp: f32,
        disp: f32,
        damper: f32,
        struck: f32,
        model: usize,
        morph: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        sr: f32,
    ) -> f32 {
        let model = model.min(5);
        let structure = (structure + (disp - 0.16) * 0.6).clamp(0., 1.);
        if !self.started {
            self.sets[self.current].model = model;
            self.started = true;
        } else if self.sets[self.current].model != model && self.fade <= 0. {
            // A change during a fade waits for the fade to end.
            self.current = 1 - self.current;
            self.sets[self.current].reset();
            self.sets[self.current].model = model;
            self.fade = 1.;
        }
        if sr != self.drop_sr {
            self.drop_sr = sr;
            self.drop_decay = (-1. / (MEMBRANE_DROP_TIME * sr)).exp();
            self.fade_step = (MODEL_FADE * sr).recip();
        }
        let drop = self.drop * struck;
        if self.drop > 0. {
            self.drop *= self.drop_decay;
            if self.drop < 0.0001 {
                self.drop = 0.;
            }
        }
        let mut run = |set: usize| {
            self.sets[set].tick(
                input, touch, freq, decay, damp, disp, damper, drop, morph, structure, scan,
                position, snap, sr,
            )
        };
        let mut output = run(self.current);
        if self.fade > 0. {
            let old = run(1 - self.current);
            for (new, old) in output.iter_mut().zip(old) {
                *new += (old - *new) * self.fade;
            }
            self.fade -= self.fade_step;
        }
        self.output = output[0].clamp(-16., 16.);
        output[1].clamp(-16., 16.)
    }
}
#[derive(Clone, Copy, Default)]
struct Grain {
    cos: f64,
    sin: f64,
    dcos: f64,
    dsin: f64,
    last_freq: f32,
    age: f32,
    step: f32,
    ratio: f32,
    noise: f32,
}
/// Seconds in which a repeated strike reaches its full strength.
const RESTRIKE_RISE: f32 = 0.001;
pub(crate) struct Excitation {
    phase: f32,
    fm_phase: f32,
    noise_lp: f32,
    burst: f32,
    burst_key: [f32; 3],
    burst_decay: f32,
    /// How hard the current strike is, next to the first one of the note.
    strike: f32,
    rising: bool,
    clock: f32,
    grains: [Grain; 8],
    grain_index: usize,
    rng: u32,
    previous: f32,
}
impl Excitation {
    pub fn new(seed: u32) -> Self {
        Self {
            phase: 0.,
            fm_phase: 0.,
            noise_lp: 0.,
            burst: 1.,
            burst_key: [f32::NAN; 3],
            burst_decay: 1.,
            strike: 1.,
            rising: false,
            clock: 1.,
            grains: [Grain::default(); 8],
            grain_index: 0,
            rng: seed,
            previous: 0.,
        }
    }
    pub fn trigger(&mut self) {
        self.phase = 0.;
        self.fm_phase = 0.;
        self.noise_lp = 0.;
        self.burst = 1.;
        self.strike = 1.;
        self.rising = false;
        self.clock = 1.;
        self.grains = [Grain::default(); 8];
        self.previous = 0.;
    }
    /// Strikes again without resetting the oscillators and grains.
    pub fn restrike(&mut self, strike: f32) {
        self.burst = (self.burst * self.strike / strike).min(1.);
        self.strike = strike;
        self.rising = true;
        self.clock = 1.;
    }
    pub fn tick(
        &mut self,
        mode: usize,
        morph: f32,
        frequency: f32,
        brightness: f32,
        position: f32,
        texture: f32,
        energy: f32,
        density: f32,
        ratio: f32,
        index: f32,
        fold: f32,
        env: f32,
        swell: f32,
        contact: f32,
        pressure: f32,
        sr: f32,
    ) -> (f32, Touch) {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        let mode = mode.min(7);
        let next = (mode + 1) % 8;
        let mut touch = Touch {
            shares: [0.; 3],
            amount: env * swell * (0.8 + 0.5 * pressure),
            pressure,
            noise: 0.,
            hiss: 0.,
            fold,
            brightness,
            position,
        };
        let inv_m = 1. - morph;
        let blend = (inv_m * inv_m + morph * morph).sqrt();
        let gain = match (LISTENS[mode], LISTENS[next]) {
            (None, None) => {
                let a = inv_m * EXCITER_LEVEL[mode];
                let b = morph * EXCITER_LEVEL[next];
                (a * a + b * b).sqrt().recip()
            }
            (None, Some(_)) => (EXCITER_LEVEL[mode] * blend).recip(),
            (Some(_), None) => (EXCITER_LEVEL[next] * blend).recip(),
            (Some(_), Some(_)) => 1.,
        };
        for (exciter, share) in [(mode, inv_m), (next, morph)] {
            if let Some(kind) = LISTENS[exciter] {
                touch.shares[kind] += share / blend;
            }
        }
        // The fundamental has to win: the bow stays off the ends, and the jet and
        // the reed stay where it answers best.
        let all = touch.shares[0] + touch.shares[1] + touch.shares[2];
        if all > 0. {
            let bow = touch.shares[0] / all;
            touch.position = (0.225 + 0.06 * position.min(1. - position)) * bow
                + (0.4 + 0.06 * position) * (1. - bow);
        }
        let random = self.rng as f32 / u32::MAX as f32;
        let noise = random * 2. - 1.;
        self.noise_lp += (0.03 + brightness * 0.9) * (noise - self.noise_lp);
        let sr_recip = sr.recip();
        self.phase = (self.phase + frequency * sr_recip).fract();
        self.fm_phase = (self.fm_phase + frequency * ratio * sr_recip).fract();
        let need_fm = mode == 4 || (morph > 0. && next == 4);
        let need_grains = mode == 5 || (morph > 0. && next == 5);
        let pulse = if self.phase < position {
            1. - position
        } else {
            -position
        };
        let raw = self.noise_lp * (1. - texture * 0.55) + pulse * texture * 0.55;
        let fm = if need_fm {
            (TAU * self.phase + (TAU * self.fm_phase).sin() * index).sin()
        } else {
            0.
        };
        self.clock += density * sr_recip;
        if self.clock >= 1. {
            self.clock -= 1.;
            let ratios: [f32; 8] = [1., 2., 3., 4., 5., 7., 9., 11.];
            let gratio = ratios[((self.rng >> 8) as usize) & 7];
            let omega = std::f64::consts::TAU
                * (frequency * gratio.min(sr * 0.4 / frequency)) as f64
                / sr as f64;
            let (dsin, dcos) = omega.sin_cos();
            self.grains[self.grain_index] = Grain {
                cos: 1.,
                sin: 0.,
                dcos,
                dsin,
                last_freq: frequency,
                age: 0.,
                step: (sr * (0.008 + texture * 0.12)).recip(),
                ratio: gratio,
                noise: random,
            };
            self.grain_index = (self.grain_index + 1) & 7;
        }
        let mut grains = 0.;
        if need_grains {
            let tone_w = 0.75 - texture * 0.65;
            let noise_term = self.noise_lp * (0.25 + texture * 0.65);
            for grain in &mut self.grains {
                if grain.step == 0. || grain.age >= 1. {
                    continue;
                }
                if frequency != grain.last_freq {
                    grain.last_freq = frequency;
                    let omega = std::f64::consts::TAU
                        * (frequency * grain.ratio.min(sr * 0.4 / frequency)) as f64
                        / sr as f64;
                    let (dsin, dcos) = omega.sin_cos();
                    grain.dcos = dcos;
                    grain.dsin = dsin;
                }
                let nc = grain.cos * grain.dcos - grain.sin * grain.dsin;
                let ns = grain.sin * grain.dcos + grain.cos * grain.dsin;
                grain.cos = nc;
                grain.sin = ns;
                let window = 4. * grain.age * (1. - grain.age);
                grains +=
                    (ns as f32 * tone_w + noise_term) * window * window * (0.5 + grain.noise * 0.5);
                grain.age += grain.step;
            }
        } else {
            for grain in &mut self.grains {
                if grain.step > 0. && grain.age < 1. {
                    grain.age += grain.step;
                }
            }
        }
        let particle = if random < density * 2. * sr_recip {
            (1. - random * sr / (density * 2.)) * 1.4
        } else {
            0.
        };
        if self.rising {
            self.burst += (RESTRIKE_RISE * sr).recip();
            if self.burst >= 1. {
                self.burst = 1.;
                self.rising = false;
            }
        }
        // A longer contact is weaker, so that its energy stays about the same.
        let burst = self.burst * self.strike / contact.sqrt();
        let sustained = (burst + energy * env).min(1.);
        let sources = [
            raw * (burst * 0.8 + energy * 0.04 * env),
            // The bow, the jet and the reed are in `Touch`.
            0.,
            0.,
            (if self.burst > 0.985 {
                0.9 * self.strike / contact
            } else {
                raw * burst * 0.12
            }) + particle * energy * env,
            fm * 0.085 * sustained,
            grains * 2.4 * sustained,
            (particle * 8. + self.noise_lp * texture * 0.06) * sustained,
            0.,
        ];
        let [bow, jet, reed] = touch.shares;
        touch.noise = self.noise_lp * (0.04 + texture * 0.5);
        touch.hiss = self.noise_lp
            * (bow * (0.08 + texture * 0.5)
                + jet * (0.1 + texture * 0.6) * (0.3 + 1.7 * pressure)
                + reed * (0.02 + texture * 0.2));
        if self.burst > 1e-12 {
            let bkey = [position, contact, sr];
            if bkey != self.burst_key {
                self.burst_key = bkey;
                self.burst_decay = (-1. / (sr * (0.002 + position * 0.022) * contact)).exp();
            }
            self.burst *= self.burst_decay;
        } else {
            self.burst = 0.;
        }
        let dry = sources[mode] * inv_m + sources[next] * morph;
        // Two evaluation points soften folding transients; this is not a claim
        // of a fully band-limited nonlinear exciter.
        let out = if fold == 0. {
            ((self.previous + dry) * 0.5 + dry) * 0.5
        } else {
            let drive = 1. + fold * 22.;
            let inv_fold = 1. - fold;
            let fold_gain = fold * 0.16;
            let shape = |x: f32| x * inv_fold + (x * drive).sin() * fold_gain;
            (shape((self.previous + dry) * 0.5) + shape(dry)) * 0.5
        };
        self.previous = dry;
        (out * gain, touch)
    }
}
#[derive(Clone, Copy, Default)]
struct Band {
    low: f32,
    band: f32,
}
pub(crate) struct Formants {
    bands: [[Band; 3]; 2],
    last_pos: f32,
    last_sr: f32,
    coeffs: [f32; 3],
    inv_denom: [f32; 3],
    active: bool,
}
impl Formants {
    pub fn new() -> Self {
        Self {
            bands: [[Band::default(); 3]; 2],
            last_pos: f32::NAN,
            last_sr: f32::NAN,
            coeffs: [0.; 3],
            inv_denom: [1.; 3],
            active: false,
        }
    }
    pub fn reset(&mut self) {
        self.bands = [[Band::default(); 3]; 2];
        self.active = false;
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, position: f32, mix: f32, sr: f32) -> (f32, f32) {
        if mix == 0. && !self.active {
            return (l, r);
        }
        // Morph through five vowel-like filter configurations, with stable TPT
        // state-variable sections. This layer changes spectral emphasis only.
        const VOWELS: [[f32; 3]; 5] = [
            [800., 1150., 2800.],
            [400., 1700., 2600.],
            [300., 2200., 3000.],
            [500., 850., 2400.],
            [350., 600., 2200.],
        ];
        if position != self.last_pos || sr != self.last_sr {
            self.last_pos = position;
            self.last_sr = sr;
            let x = position.clamp(0., 1.) * 4.;
            let i = x.floor() as usize;
            let j = (i + 1).min(4);
            let f = x - i as f32;
            for b in 0..3 {
                let g =
                    (PI * (VOWELS[i][b] * (1. - f) + VOWELS[j][b] * f).min(sr * 0.35) / sr).tan();
                let k = 0.22 + b as f32 * 0.04;
                self.coeffs[b] = g;
                self.inv_denom[b] = (1. + g * (g + k)).recip();
            }
        }
        if mix == 0. {
            self.bands = [[Band::default(); 3]; 2];
            self.active = false;
            return (l, r);
        }
        self.active = true;
        let mut out = [0.; 2];
        for (ch, input) in [l, r].into_iter().enumerate() {
            let mut sum = 0.;
            for (b, state) in self.bands[ch].iter_mut().enumerate() {
                let g = self.coeffs[b];
                let k = 0.22 + b as f32 * 0.04;
                let v1 = (state.band + g * (input - state.low)) * self.inv_denom[b];
                let v2 = state.low + g * v1;
                state.band = 2. * v1 - state.band;
                state.low = 2. * v2 - state.low;
                sum += v1 * k * [1., 0.8, 0.5][b];
            }
            out[ch] = input * (1. - mix) + sum * mix * 2.5;
        }
        (out[0], out[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spectral_power(samples: &[f32], freq: f32) -> f64 {
        let (mut re, mut im) = (0., 0.);
        let n = samples.len() as f64;
        for (i, &x) in samples.iter().enumerate() {
            let phase = std::f64::consts::TAU * freq as f64 * i as f64 / 48000.;
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
            re += x as f64 * window * phase.cos();
            im += x as f64 * window * phase.sin();
        }
        re * re + im * im
    }
    /// The NEON loops in ModalBank run 8 modes at a time, then one group of 4:
    /// every material needs a mode count that leaves 0 or 4 over.
    #[test]
    fn mode_counts_fit_the_simd_loops() {
        for m in &MATERIALS {
            let n = m.ratios.len();
            assert!(n <= MODES && n % 4 == 0 && n % 8 <= 4, "{n} modes");
        }
    }
    #[test]
    fn modal_families_have_distinct_inharmonic_modes() {
        let mut plate = ModalBank::new();
        let mut membrane = ModalBank::new();
        let mut a = Vec::new();
        let mut b = Vec::new();
        for i in 0..24000 {
            let input = if i == 0 { 1. } else { 0. };
            a.push(plate.tick(input, 220., 3., 0.1, 0., 0., 1., 0.3, 0.24, None, 2, 48000.));
            b.push(membrane.tick(input, 220., 3., 0.1, 0., 0., 1., 0.3, 0.24, None, 3, 48000.));
        }
        let plate_at_plate = spectral_power(&a, 220. * 1.47);
        let membrane_at_plate = spectral_power(&b, 220. * 1.47);
        let membrane_at_membrane = spectral_power(&b, 220. * 1.59);
        let plate_at_membrane = spectral_power(&a, 220. * 1.59);
        assert!(plate_at_plate > membrane_at_plate * 10.);
        assert!(membrane_at_membrane > plate_at_membrane * 10.);
    }
    fn ring(model: usize, drop: f32, count: usize) -> Vec<f32> {
        let mut bank = ModalBank::new();
        let mut drop = drop;
        (0..count)
            .map(|i| {
                let input = if i == 0 { 1. } else { 0. };
                drop *= (-1. / (MEMBRANE_DROP_TIME * 48000.)).exp();
                bank.tick(
                    input, 220., 3., 0.3, 0., drop, 1., 0.3, 0.24, None, model, 48000.,
                )
            })
            .collect()
    }
    #[test]
    fn material_tables_fit_and_ascend() {
        for material in &MATERIALS {
            let ratios = material.ratios;
            assert!(ratios.len() <= MODES && ratios.len() % LANES == 0);
            assert_eq!(ratios[0], 1.);
            assert!(ratios.windows(2).all(|w| w[0] < w[1]));
        }
    }
    #[test]
    fn each_material_loses_its_highs_in_its_own_way() {
        // How long a mode four times as high rings, next to the fundamental.
        let share = |model: usize| {
            let m = &MATERIALS[model];
            m.life(4., 3., 0.3) / m.life(1., 3., 0.3)
        };
        let (plate, membrane, bell, crystal) = (share(2), share(3), share(4), share(5));
        assert!(
            crystal > plate * 1.2 && plate > bell * 1.1 && bell > membrane * 1.2,
            "crystal {crystal}, plate {plate}, bell {bell}, membrane {membrane}"
        );
        let power = |x: &[f32]| x.iter().map(|x| x * x).sum::<f32>();
        let kept = |model: usize| {
            let x = ring(model, 0., 24000);
            power(&x[14400..]) / power(&x[..9600])
        };
        for metal in [2, 4, 5] {
            assert!(
                kept(metal) > kept(3) * 10.,
                "{metal}: {} {}",
                kept(metal),
                kept(3)
            );
        }
    }
    #[test]
    fn a_struck_membrane_drops_to_its_pitch() {
        let x = ring(3, 1., 48000);
        let crossings = |x: &[f32]| {
            let at: Vec<f32> = (1..x.len())
                .filter(|&i| x[i - 1] < 0. && x[i] >= 0.)
                .map(|i| i as f32 - x[i] / (x[i] - x[i - 1]))
                .collect();
            48000. * (at.len() - 1) as f32 / (at[at.len() - 1] - at[0])
        };
        // Late enough for only the fundamental to be left.
        let cents = 1200. * (crossings(&x[19200..28800]) / 220.).log2();
        assert!(cents.abs() < 3., "{cents} cents");
        let start = ring(3, 1., 2400);
        let sharp = spectral_power(&start, 220. * 2_f32.powf(1.4 / 12.));
        let flat = spectral_power(&ring(3, 0., 2400), 220. * 2_f32.powf(1.4 / 12.));
        assert!(sharp > flat * 1.2, "{sharp} {flat}");
    }
    #[test]
    fn a_tube_has_odd_harmonics() {
        let mut body = Body::new();
        let x: Vec<f32> = (0..24000)
            .map(|i| {
                let input = if i == 0 { 1. } else { 0. };
                body.tick(
                    input,
                    &Touch::NONE,
                    220.,
                    3.,
                    0.1,
                    0.,
                    0.,
                    0.,
                    1,
                    0.,
                    0.,
                    0.3,
                    0.3,
                    None,
                    48000.,
                )
            })
            .collect();
        for odd in [1., 3., 5.] {
            let even = spectral_power(&x, 220. * (odd + 1.));
            assert!(spectral_power(&x, 220. * odd) > even * 100., "{odd}");
        }
    }
    #[test]
    fn switching_models_makes_no_jump() {
        for (from, to) in (0..6).flat_map(|a| (0..6).map(move |b| (a, b))) {
            for morph in [0., 0.4] {
                let mut body = Body::new();
                let mut last = 0.;
                // A steady tone keeps every body ringing.
                let mut run = |model: usize, start: usize, count: usize| {
                    (start..start + count).fold(0_f32, |largest, i| {
                        let input = (TAU * 110. * i as f32 / 48000.).sin() * 0.05;
                        let x = body.tick(
                            input,
                            &Touch::NONE,
                            110.,
                            3.,
                            0.3,
                            0.,
                            0.,
                            1.,
                            model,
                            morph,
                            0.5,
                            0.3,
                            0.3,
                            None,
                            48000.,
                        );
                        let step = (x - last).abs();
                        last = x;
                        largest.max(step)
                    })
                };
                run(from, 0, 48000);
                let old = run(from, 48000, 2400);
                let step = run(to, 50400, 480);
                run(to, 50880, 48000);
                // The new body may end up louder; it must still get there smoothly.
                let new = run(to, 98880, 2400);
                assert!(
                    step < old.max(new) * 1.5 + 0.002,
                    "{from} -> {to}, morph {morph}: step {step}, old {old}, new {new}"
                );
            }
        }
    }
    #[test]
    fn models_automated_faster_than_the_fade_stay_smooth() {
        let mut body = Body::new();
        let (mut last, mut steady, mut largest) = (0., 0_f32, 0_f32);
        for i in 0..48000 * 7 {
            let input = (TAU * 110. * i as f32 / 48000.).sin() * 0.05;
            // Each model alone, then all of them in turn.
            let model = if i < 48000 * 6 {
                i / 48000
            } else {
                i / 100 % 6
            };
            let x = body.tick(
                input,
                &Touch::NONE,
                110.,
                3.,
                0.3,
                0.,
                0.,
                1.,
                model,
                0.,
                0.5,
                0.3,
                0.3,
                None,
                48000.,
            );
            let step = (x - last).abs();
            last = x;
            if i < 48000 * 6 {
                if i % 48000 > 24000 {
                    steady = steady.max(step);
                }
            } else {
                largest = largest.max(step);
            }
        }
        assert!(largest < steady * 1.5, "{largest}, steady {steady}");
    }
    #[test]
    fn scan_changes_upper_spectrum_without_moving_fundamental() {
        let mut a = ModalBank::new();
        let mut b = ModalBank::new();
        let mut low = Vec::new();
        let mut high = Vec::new();
        for i in 0..24000 {
            let input = if i == 0 { 1. } else { 0. };
            low.push(a.tick(input, 220., 3., 0.1, 0., 0., 1., 0., 0.24, None, 4, 48000.));
            high.push(b.tick(input, 220., 3., 0.1, 0., 0., 1., 1., 0.24, None, 4, 48000.));
        }
        let fundamental_ratio = spectral_power(&low, 220.) / spectral_power(&high, 220.);
        assert!((0.95..1.05).contains(&fundamental_ratio));
        assert!(spectral_power(&high, 220. * 16.1) > spectral_power(&low, 220. * 16.1) * 8.);
    }
}
