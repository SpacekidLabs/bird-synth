//! Allocation-free, 12-voice coupled fractional-delay waveguide synthesis.
use crate::controls::{is_discrete, Control::*, Patch, Shared, DESTS, ROUTES, SOURCES, SPECS};
use crate::timbre::{struck, Body, Excitation, Formants, Touch};
use crate::tuning::{Scale, Snap};
use std::{collections::VecDeque, f32::consts::TAU, sync::atomic::Ordering};
const MAX_DELAY: usize = 8192;
const POLYPHONY: usize = 12;
/// Spare voices let stolen ones fade out while their replacements start at once.
const VOICES: usize = POLYPHONY * 2;
const VELOCITY_SOURCE: usize = 1;
const STEAL_FADE: f32 = 0.004;
const SPACE_FADE: f32 = 0.005;
/// Fixed output gain, at 0 dB on the gain control.
const OUTPUT: f32 = 5.7;
/// BIRD's output runs near 0 dBFS, hotter than the level MULTI's effects are tuned for
/// (ALIAS had the same, c313158): the rack hears it 6 dB down and gives that back after.
/// A power of two, so an empty rack stays bit-exact.
const FX_PAD: f32 = 0.5;
/// The limiter leaves peaks below here, -3 dBFS, alone and eases higher ones under the ceiling.
const KNEE: f32 = 0.708;
/// The highest output sample, -1 dBFS.
const CEILING: f32 = 0.891;
/// Seconds the limiter hears ahead, to be quiet enough when a peak arrives. The plugin reports it
/// to the host as latency.
const LIMITER_AHEAD: f32 = 0.0015;
/// Seconds it stays down after a peak, so that its gain doesn't move inside a low wave.
const LIMITER_HOLD: f32 = 0.02;
/// Seconds for the limiter to let go of a peak.
const LIMITER_RELEASE: f32 = 0.2;
/// At this velocity the built-in velocity response changes nothing.
const VELOCITY_PIVOT: f32 = 0.8;
/// Brightness per unit of velocity; as much as the factory route Velocity to
/// Brightness adds, which takes its place.
const VELOCITY_BRIGHTNESS: f32 = 0.16;
/// Strike position per unit of velocity: harder is nearer the edge.
const VELOCITY_POSITION: f32 = -0.12;
/// Octaves of contact time per unit of velocity: harder is shorter.
const VELOCITY_CONTACT: f32 = -1.5;
/// FM index per unit of velocity.
const VELOCITY_INDEX: f32 = 0.8;
/// Pressure of the bow, the jet and the reed per unit of velocity.
const VELOCITY_PRESSURE: f32 = 0.5;
/// Cutoff in Hz of the exciter's low-pass for the softest note.
const SOFTEST_TONE: f32 = 1500.;
/// Seconds for the damper to reach the body after note-off, or to lift.
const DAMPER_CONTACT: f32 = 0.006;
/// How much faster the damper takes the highs: the extra decay of a partial per
/// step of its frequency ratio, next to that of the fundamental.
pub(crate) const DAMPER_HIGHS: f32 = 0.35;
/// The exciter lifts within Release, but never slower than this.
const EXCITER_RELEASE: f32 = 0.12;
/// Release settings from here to the maximum fade the damper away.
const RING_OUT_FROM: f32 = 6.;
/// A released voice ends when it stays below this level, about -100 dB.
const SILENCE: f32 = 0.00001;
/// Nothing rings longer than this after note-off.
const RING_LIMIT: f32 = 60.;
const LIMIT_FADE: f32 = 0.1;
/// Seconds over which a repeated note's velocity, pressure and timbre envelope
/// glide to their new values in the modulation routes.
const RESTRIKE_GLIDE: f32 = 0.004;
/// A repeated note adds less the louder the body already rings, down to
/// RESTRIKE_FLOOR at this multiple of the first strike's level.
const RESTRIKE_LIMIT: f32 = 1.5;
const RESTRIKE_FLOOR: f32 = 0.15;
/// Seconds after the first strike in which its level is measured.
const STRIKE_WINDOW: f32 = 0.5;

pub(crate) struct Guide {
    delay: Vec<f32>,
    write: usize,
    lowpass: f32,
    allpass: f32,
    output: f32,
    tuning_key: [f32; 7],
    phase_key: [f32; 4],
    cached_w: f64,
    cached_sin: f64,
    cached_cos: f64,
    cached_ap_phase: f64,
    delay_samples: usize,
    inverted: bool,
    fraction: f32,
    tone: f32,
    dispersion_coeff: f32,
    feedback: f32,
    wave: f32,
    /// Samples from one end to the exciter: only a string has an inner one.
    inner: f32,
}
impl Guide {
    pub(crate) fn new() -> Self {
        Self {
            delay: vec![0.; MAX_DELAY],
            write: 0,
            lowpass: 0.,
            allpass: 0.,
            output: 0.,
            tuning_key: [f32::NAN; 7],
            phase_key: [f32::NAN; 4],
            cached_w: 0.,
            cached_sin: 0.,
            cached_cos: 1.,
            cached_ap_phase: 0.,
            delay_samples: 2,
            inverted: false,
            fraction: 0.,
            tone: 0.5,
            dispersion_coeff: 0.,
            feedback: 0.,
            wave: 0.,
            inner: 0.,
        }
    }
    pub(crate) fn reset(&mut self) {
        self.delay.fill(0.);
        self.write = 0;
        self.lowpass = 0.;
        self.allpass = 0.;
        self.output = 0.;
    }
    #[cfg(test)]
    pub(crate) fn tick(
        &mut self,
        excitation: f32,
        frequency: f32,
        decay: f32,
        damping: f32,
        dispersion: f32,
        damper: f32,
        material: u8,
        sr: f32,
    ) -> f32 {
        self.turn(
            frequency, decay, damping, dispersion, damper, material, 0.3, sr,
        );
        self.drive(excitation, 0.)
    }
    /// Moves on by one sample: the wave that comes back, before any input.
    pub(crate) fn turn(
        &mut self,
        frequency: f32,
        decay: f32,
        damping: f32,
        dispersion: f32,
        damper: f32,
        material: u8,
        position: f32,
        sr: f32,
    ) {
        let key = [
            frequency,
            decay,
            damping,
            dispersion,
            damper,
            material as f32,
            sr,
        ];
        if key != self.tuning_key {
            self.tuning_key = key;
            self.tone =
                (0.98 - damping * 0.83 - if material == 1 { 0.06 } else { 0. }).clamp(0.08, 0.98);
            if damper > 0. {
                // Steepen the loop's low-pass so that its fourth harmonic decays at
                // the damper's rate, whatever the pitch.
                let w = TAU * frequency.max(8.) / sr;
                // An inverting tube goes round twice per period.
                let loops = if material == 1 { 2. } else { 1. };
                let loss = 6.9078 * damper * DAMPER_HIGHS * 3. / (frequency.max(8.) * loops);
                let q = 1. - self.tone;
                let r = q / (1. - q).powi(2) + 2. * loss / (4. * w).powi(2);
                let q = (2. * r + 1. - (4. * r + 1.).sqrt()) / (2. * r);
                self.tone = (1. - q).clamp(0.08, 0.98);
            }
            self.dispersion_coeff = dispersion * if material == 2 { 0.74 } else { 0.38 };
            // Tune to phase delay at the fundamental, not DC group delay. For the
            // tube this includes the phase of the parallel dry/all-pass branches.
            let pkey = [frequency, dispersion, material as f32, sr];
            if pkey != self.phase_key {
                self.phase_key = pkey;
                let w = std::f64::consts::TAU * frequency.max(8.) as f64 / sr as f64;
                let (sin, cos) = w.sin_cos();
                let ap = self.dispersion_coeff as f64;
                let (nr, ni) = (cos - ap, -sin);
                let (dr, di) = (1. - ap * cos, ap * sin);
                let denominator = dr * dr + di * di;
                let (mut real, mut imag) = (
                    (nr * dr + ni * di) / denominator,
                    (ni * dr - nr * di) / denominator,
                );
                if material == 1 {
                    real = 0.55 + 0.45 * real;
                    imag *= 0.45;
                }
                self.cached_w = w;
                self.cached_sin = sin;
                self.cached_cos = cos;
                self.cached_ap_phase = imag.atan2(real);
            }
            let (w, sin, cos) = (self.cached_w, self.cached_sin, self.cached_cos);
            let q = 1. - self.tone as f64;
            let lp_phase = (q * sin).atan2(1. - q * cos);
            let filter_phase = lp_phase - self.cached_ap_phase;
            // A tube closed at one end inverts the wave on half the length, which
            // leaves the odd harmonics. Very high notes have no room for that.
            let half = (std::f64::consts::PI - filter_phase) / w;
            self.inverted = material == 1 && half >= 2.;
            let length = if self.inverted {
                half
            } else {
                (std::f64::consts::TAU - filter_phase) / w
            }
            .clamp(2., (MAX_DELAY - 2) as f64);
            self.delay_samples = length.floor() as usize;
            // Linear interpolation itself has a frequency-dependent phase. Solve
            // its blend coefficient so that the complete loop is exactly 2π.
            let phase = (length - length.floor()) * w;
            self.fraction =
                (phase.sin() / ((w - phase).sin() + phase.sin()).max(1e-15)).clamp(0., 1.) as f32;
            self.feedback = (-6.9077554
                * (length as f32 / sr * (decay.max(0.05).recip() + damper)))
                .exp()
                .min(0.9998);
        }
        // Integer indexing prevents the fractional delay from being quantized by
        // subtracting it from a large f32 write position as the ring wraps.
        let i = (self.write + MAX_DELAY - self.delay_samples) % MAX_DELAY;
        let previous = (i + MAX_DELAY - 1) % MAX_DELAY;
        let delayed = self.delay[i] * (1. - self.fraction) + self.delay[previous] * self.fraction;
        let tone = self.tone;
        let coeff = self.dispersion_coeff;
        self.lowpass += tone * (delayed - self.lowpass);
        let dispersed = -coeff * self.lowpass + self.allpass;
        self.allpass = self.lowpass + coeff * dispersed;
        let feedback = self.feedback;
        let wave = if material == 1 {
            self.lowpass * 0.55 + dispersed * 0.45
        } else {
            dispersed
        };
        let feedback = if self.inverted { -feedback } else { feedback };
        self.wave = wave * feedback;
        self.inner = if material == 0 {
            let length = self.delay_samples as f32;
            // At the highest notes the delay is only 2 samples long, and clamp() panics when max < min.
            (length * position.clamp(0.08, 0.92)).clamp(0., (length - 3.).max(0.))
        } else {
            0.
        };
        // What comes back to the exciter, after the reflection.
        self.output = if self.inverted { -delayed } else { delayed };
    }
    /// Where the inner contact lies in the delay, and how far past it.
    fn inner(&self) -> (usize, usize, f32) {
        let whole = self.inner as usize;
        let near = (self.write + MAX_DELAY - whole) % MAX_DELAY;
        (
            near,
            (near + MAX_DELAY - 1) % MAX_DELAY,
            self.inner - whole as f32,
        )
    }
    /// The motion under an exciter: on a string, both waves that pass it; on a
    /// tube, the pressure at its end.
    pub(crate) fn motion(&self) -> f32 {
        if self.inner < 1. {
            return self.wave;
        }
        let (near, far, part) = self.inner();
        self.wave - self.delay[near] * (1. - part) - self.delay[far] * part
    }
    /// Adds the input and an exciter's force, and returns the output.
    pub(crate) fn drive(&mut self, excitation: f32, force: f32) -> f32 {
        if self.inner >= 1. && force != 0. {
            let (near, far, part) = self.inner();
            self.delay[near] -= force * (1. - part);
            self.delay[far] -= force * part;
        }
        self.delay[self.write] = (excitation + self.wave + force).clamp(-16., 16.);
        self.write = (self.write + 1) % MAX_DELAY;
        self.output
    }
}
/// Strength of the damper for a Release setting; none at the maximum.
fn damper_rate(release: f32) -> f32 {
    let max = SPECS[Release as usize].max;
    ((max - release) / (max - RING_OUT_FROM)).clamp(0., 1.) / release.max(0.01)
}
/// Per-sample / per-patch cached coefficients shared across all voices.
#[derive(Clone, Copy)]
struct FrameCache {
    sr: f32,
    sr_recip: f32,
    attack_coeff: f32,
    release_env_coeff: f32,
    release_drive_coeff: f32,
    damper_rate: f32,
    damper_contact_coeff: f32,
    timbre_decay_coeff: f32,
    random_smooth_coeff: f32,
    motion_rate_step: f32,
    restrike_glide_coeff: f32,
    level_decay_coeff: f32,
    bend_ratio: f32,
    tune_a_ratio: f32,
    tune_b_ratio: f32,
    bal_a: f32,
    bal_b: f32,
    gain_lin: f32,
    routes: [(usize, usize, f32); 8],
    route_count: usize,
    bright_share: f32,
    position_share: f32,
    index_share: f32,
}
impl FrameCache {
    fn new(sr: f32) -> Self {
        let approach = |time: f32| 1. - (-1. / (time * sr).max(1.)).exp();
        let mut c = Self {
            sr,
            sr_recip: sr.recip(),
            attack_coeff: 0.,
            release_env_coeff: 0.,
            release_drive_coeff: 0.,
            damper_rate: 0.,
            damper_contact_coeff: approach(DAMPER_CONTACT / 2.),
            timbre_decay_coeff: 0.,
            random_smooth_coeff: 0.,
            motion_rate_step: 0.,
            restrike_glide_coeff: (-1. / (RESTRIKE_GLIDE / 4. * sr)).exp(),
            level_decay_coeff: (-1. / (0.05 * sr)).exp(),
            bend_ratio: 1.,
            tune_a_ratio: 1.,
            tune_b_ratio: 1.,
            bal_a: 1.,
            bal_b: 0.,
            gain_lin: 0.,
            routes: [(0, 0, 0.); 8],
            route_count: 0,
            bright_share: 1.,
            position_share: 1.,
            index_share: 1.,
        };
        c.update(&Patch::default(), 0.);
        c
    }
    fn update(&mut self, p: &Patch, bend: f32) {
        let sr = self.sr;
        let approach = |time: f32| 1. - (-1. / (time * sr).max(1.)).exp();
        let release = p.get(Release);
        self.attack_coeff = approach(p.get(Attack));
        self.release_env_coeff = approach(release / 6.9);
        self.release_drive_coeff = approach(release.min(EXCITER_RELEASE) / 6.9);
        self.damper_rate = damper_rate(release);
        self.timbre_decay_coeff = (-1. / (sr * p.get(TimbreDecay))).exp();
        let motion_rate = p.get(MotionRate);
        self.motion_rate_step = motion_rate * self.sr_recip;
        self.random_smooth_coeff = 1. - (-8. * motion_rate * self.sr_recip).exp();
        self.bend_ratio = if bend == 0. {
            1.
        } else {
            2_f32.powf(bend * 2. / 12.)
        };
        let ta = p.get(TuneA);
        self.tune_a_ratio = if ta == 0. { 1. } else { 2_f32.powf(ta / 12.) };
        let tb = p.get(TuneB);
        self.tune_b_ratio = if tb == 0. { 1. } else { 2_f32.powf(tb / 12.) };
        let balance = p.get(Balance);
        self.bal_a = (1. - balance).sqrt();
        self.bal_b = balance.sqrt();
        self.gain_lin = if p.get(Gain) <= -47.95 {
            0.
        } else {
            10_f32.powf(p.get(Gain) / 20.) * OUTPUT
        };
        let mut rv1 = 0.;
        let mut rv5 = 0.;
        let mut rv10 = 0.;
        let mut rc = 0usize;
        for route in ROUTES {
            let amt = p.get(route[2]);
            if amt == 0. {
                continue;
            }
            let source = p
                .get(route[0])
                .round()
                .clamp(0., (SOURCES.len() - 1) as f32) as usize;
            let dest = p.get(route[1]).round().clamp(0., (DESTS.len() - 1) as f32) as usize;
            self.routes[rc] = (source, dest, amt);
            rc += 1;
            if source == VELOCITY_SOURCE {
                match dest {
                    1 => rv1 += amt,
                    5 => rv5 += amt,
                    10 => rv10 += amt,
                    _ => {}
                }
            }
        }
        self.route_count = rc;
        let built_in = |amount: f32, routed: f32| (1. - (routed / amount).abs()).max(0.);
        self.bright_share = built_in(VELOCITY_BRIGHTNESS, rv1 * 0.5);
        self.position_share = built_in(VELOCITY_POSITION, rv5 * 0.35);
        self.index_share = built_in(VELOCITY_INDEX, rv10 * 4.);
    }
}
struct Voice {
    a: Body,
    b: Body,
    excitation: Excitation,
    note: u8,
    base_frequency: f32,
    channel: u8,
    velocity: f32,
    contact: f32,
    pressure: f32,
    gate: bool,
    active: bool,
    /// Stolen: fading out, no longer counted against the polyphony.
    fading: bool,
    fade: f32,
    fade_time: f32,
    /// Peak follower of the voice's own output.
    level: f32,
    /// Loudest level of the first strike, for velocity 1.
    strike_level: f32,
    since_strike: f32,
    /// What is left of the old velocity, timbre envelope and pressure after a repeat.
    glide: [f32; 3],
    age: u64,
    env: f32,
    /// The envelope's level at note-off; the body fades by damping, not by volume.
    amp: f32,
    /// The envelope of the continuous exciters.
    drive: f32,
    /// Extra decay from the damper, as the inverse of its -60 dB time.
    damper: f32,
    damper_press: f32,
    /// State of the soft-note low-pass on the exciter.
    tone: f32,
    softness_key: f32,
    softness_coeff: f32,
    /// Samples since note-off.
    released: u32,
    timbre_env: f32,
    random: f32,
    random_target: f32,
    random_phase: f32,
    rng: u32,
    dc_x: f32,
    dc_y: f32,
    pub filter_mod: f32,
    pub formant_mod: f32,
}
impl Voice {
    fn new(seed: u32) -> Self {
        Self {
            a: Body::new(),
            b: Body::new(),
            excitation: Excitation::new(seed),
            note: 60,
            base_frequency: crate::tuning::equal_temperament(60),
            channel: 0,
            velocity: 0.,
            contact: 1.,
            pressure: 0.,
            gate: false,
            active: false,
            fading: false,
            fade: 1.,
            fade_time: STEAL_FADE,
            level: 0.,
            strike_level: 0.,
            since_strike: 0.,
            glide: [0.; 3],
            age: 0,
            env: 0.,
            amp: 0.,
            drive: 0.,
            damper: 0.,
            damper_press: 0.,
            tone: 0.,
            softness_key: f32::NAN,
            softness_coeff: 0.,
            released: 0,
            timbre_env: 1.,
            random: 0.,
            random_target: 0.,
            random_phase: 0.,
            rng: seed,
            dc_x: 0.,
            dc_y: 0.,
            filter_mod: 0.,
            formant_mod: 0.,
        }
    }
    fn trigger(&mut self, note: u8, velocity: f32, channel: u8, age: u64) {
        self.a.reset();
        self.b.reset();
        self.excitation.trigger();
        self.note = note;
        self.base_frequency = crate::tuning::equal_temperament(note);
        self.channel = channel;
        self.velocity = velocity.clamp(0., 1.);
        self.contact = ((self.velocity - VELOCITY_PIVOT) * VELOCITY_CONTACT).exp2();
        self.a.strike(self.velocity);
        self.b.strike(self.velocity);
        self.pressure = 0.;
        self.gate = true;
        self.active = true;
        self.fading = false;
        self.fade = 1.;
        self.fade_time = STEAL_FADE;
        self.level = 0.;
        self.strike_level = 0.;
        self.since_strike = 0.;
        self.glide = [0.; 3];
        self.age = age;
        self.env = 0.;
        self.amp = 0.;
        self.drive = 0.;
        self.damper = 0.;
        self.damper_press = 0.;
        self.tone = 0.;
        self.released = 0;
        self.timbre_env = 1.;
        self.random_phase = 1.;
        self.dc_x = 0.;
        self.dc_y = 0.;
    }
    /// Excites the ringing body again.
    fn restrike(&mut self, velocity: f32, age: u64) {
        let velocity = velocity.clamp(0., 1.);
        let ringing = self.level / (self.strike_level * RESTRIKE_LIMIT).max(1e-9);
        let strike = (1. - ringing * ringing).clamp(RESTRIKE_FLOOR, 1.);
        self.excitation.restrike(strike);
        // A ringing membrane is stretched already.
        self.a.strike(velocity * strike);
        self.b.strike(velocity * strike);
        self.glide[0] += self.velocity - velocity;
        self.glide[1] += self.timbre_env - 1.;
        self.glide[2] += self.pressure;
        self.velocity = velocity;
        self.contact = ((self.velocity - VELOCITY_PIVOT) * VELOCITY_CONTACT).exp2();
        self.timbre_env = 1.;
        self.pressure = 0.;
        self.gate = true;
        self.age = age;
    }
    fn tick(
        &mut self,
        p: &Patch,
        c: &FrameCache,
        lfo: f32,
        lfo2: f32,
        wheel: f32,
        scale: &Scale,
    ) -> (f32, f32) {
        if !self.active {
            return (0., 0.);
        }
        let sr = c.sr;
        if self.fading {
            self.fade -= (self.fade_time * sr).recip();
            if self.fade <= 0. {
                self.active = false;
                return (0., 0.);
            }
        }
        let damper = if self.gate {
            let attack = c.attack_coeff;
            if self.env < 1. {
                self.env += (1. - self.env) * attack;
                if 1. - self.env < 1e-6 {
                    self.env = 1.;
                }
            }
            if self.amp < 1. {
                self.amp += (1. - self.amp) * attack;
                if 1. - self.amp < 1e-6 {
                    self.amp = 1.;
                }
            }
            if self.drive < 1. {
                self.drive += (1. - self.drive) * attack;
                if 1. - self.drive < 1e-6 {
                    self.drive = 1.;
                }
            }
            self.released = 0;
            0.
        } else {
            self.env -= self.env * c.release_env_coeff;
            self.drive -= self.drive * c.release_drive_coeff;
            self.released += 1;
            c.damper_rate
        };
        // Two stages, so that the damper sets in without a kink in the loop filter.
        if self.damper != damper || self.damper_press != damper {
            let contact = c.damper_contact_coeff;
            self.damper_press += (damper - self.damper_press) * contact;
            self.damper += (self.damper_press - self.damper) * contact;
            if (self.damper - damper).abs() <= damper * 0.001 + 0.0001
                && (self.damper_press - damper).abs() <= damper * 0.001 + 0.0001
            {
                self.damper = damper;
                self.damper_press = damper;
            }
        }
        self.timbre_env *= c.timbre_decay_coeff;
        if !self.gate {
            let released = self.released as f32 * c.sr_recip;
            let silent = self.level < SILENCE && self.drive < 0.0001 && released > 0.1;
            if silent || (self.amp == 0. && self.level == 0.) {
                self.active = false;
                return (0., 0.);
            }
            let limit = (2.5 / damper.max(0.001) + 0.5).min(RING_LIMIT);
            if released > limit && !self.fading {
                self.fading = true;
                self.fade_time = LIMIT_FADE;
            }
        }
        self.random_phase += c.motion_rate_step;
        if self.random_phase >= 1. {
            self.random_phase -= 1.;
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            self.random_target = self.rng as f32 / u32::MAX as f32 * 2. - 1.;
        }
        self.random += (self.random_target - self.random) * c.random_smooth_coeff;
        let sources = [
            lfo,
            self.velocity + self.glide[0],
            self.env,
            wheel,
            lfo2,
            self.random,
            self.timbre_env + self.glide[1],
            (self.note as f32 - 60.) / 48.,
            self.pressure + self.glide[2],
        ];
        if self.glide[0] != 0. || self.glide[1] != 0. || self.glide[2] != 0. {
            let glide = c.restrike_glide_coeff;
            for offset in &mut self.glide {
                *offset *= glide;
                if offset.abs() < 1e-12 {
                    *offset = 0.;
                }
            }
        }
        let mut mods = [0.; DESTS.len()];
        for &(source, dest, amt) in &c.routes[..c.route_count] {
            mods[dest] += sources[source] * amt;
        }
        self.filter_mod = mods[4];
        self.formant_mod = mods[14];
        let motion = p.get(Motion);
        let drift = (lfo2 * 0.6 + self.random * 0.4) * motion;
        let frequency = self.base_frequency * c.bend_ratio;
        let fa = if mods[0] == 0. {
            frequency * c.tune_a_ratio
        } else {
            frequency * 2_f32.powf((p.get(TuneA) + mods[0] * 2.) / 12.)
        };
        let fb = frequency * c.tune_b_ratio;
        let accent = sources[VELOCITY_SOURCE] - VELOCITY_PIVOT;
        let brightness =
            (p.get(Brightness) + mods[1] * 0.5 + accent * VELOCITY_BRIGHTNESS * c.bright_share)
                .clamp(0.01, 1.);
        let position =
            (p.get(Position) + mods[5] * 0.35 + accent * VELOCITY_POSITION * c.position_share)
                .clamp(0.02, 0.98);
        let contact = self.contact;
        let energy = (p.get(Energy) + mods[13] * 0.5).clamp(0., 1.);
        let morph = (p.get(ExciterMorph) + mods[9] * 0.5 + drift * 0.2).clamp(0., 1.);
        let index = (p.get(FmIndex)
            + mods[10] * 4.
            + drift * 1.5
            + accent * VELOCITY_INDEX * c.index_share)
            .clamp(0., 8.);
        let fold = (p.get(Fold) + mods[8] * 0.5).clamp(0., 1.);
        // Continuous exciters glide to the new velocity; strikes take it at once.
        let swell = if self.glide[0] == 0. {
            1.
        } else {
            (1. + self.glide[0] / self.velocity.max(0.01)).max(0.)
        };
        let (input, touch) = self.excitation.tick(
            p.get(Exciter) as usize,
            morph,
            frequency,
            brightness,
            position,
            p.get(Texture),
            energy,
            p.get(Density),
            p.get(FmRatio),
            index,
            fold,
            self.drive,
            swell,
            contact,
            (energy + accent * VELOCITY_PRESSURE).clamp(0., 1.),
            sr,
        );
        let drive = p.get(Force) * self.velocity;
        let input = input * drive;
        let touch = |share: f32| Touch {
            amount: touch.amount * drive * share,
            ..touch
        };
        let softness = (-accent / VELOCITY_PIVOT).clamp(0., 1.) * c.bright_share;
        let input = if softness > 0. {
            if softness != self.softness_key {
                self.softness_key = softness;
                let hz = SOFTEST_TONE / (softness * softness);
                self.softness_coeff = 1. - (-TAU * hz * c.sr_recip).exp();
            }
            self.tone += self.softness_coeff * (input - self.tone);
            self.tone
        } else {
            self.tone = input;
            input
        };
        let coupling = (p.get(Coupling) + mods[2] * 0.3).clamp(0., 1.);
        let topology = p.get(Topology).round() as usize;
        let (ca, cb) = if coupling == 0. {
            (0., 0.)
        } else {
            match topology {
                1 => (0., self.a.output.tanh() * coupling * 0.18),
                2 => (
                    (self.b.output * 2.).tanh() * coupling * 0.06,
                    (self.a.output * 2.).tanh() * coupling * 0.06,
                ),
                _ => (
                    (self.b.output - self.a.output) * coupling * 0.035,
                    (self.a.output - self.b.output) * coupling * 0.035,
                ),
            }
        };
        let scan = (p.get(Scan) + mods[6] * 0.5 + drift * 0.34).clamp(0., 1.);
        let structure = (p.get(Structure) + mods[7] * 0.5).clamp(0., 1.);
        let ma = (p.get(MorphA) + mods[11] * 0.5 + drift * 0.13).clamp(0., 1.);
        let mb = (p.get(MorphB) + mods[11] * 0.5 - drift * 0.13).clamp(0., 1.);
        let amount = p.get(ScaleSnap);
        let base = self.base_frequency;
        let snap = |tune: f32| {
            (amount > 0. && !scale.is_empty()).then(|| Snap {
                scale,
                amount,
                pitch: base.log2() + tune / 12.,
            })
        };
        let struck = struck(p.get(Exciter) as usize, morph);
        let a = self.a.tick(
            input + ca,
            &touch(1.),
            fa,
            p.get(DecayA),
            p.get(DampingA),
            p.get(DispersionA),
            self.damper,
            struck,
            p.get(MaterialA) as usize,
            ma,
            structure,
            scan,
            position,
            snap(p.get(TuneA)),
            sr,
        );
        let share = if topology == 1 { 0.12 } else { 0.78 };
        let b = self.b.tick(
            input * share + cb,
            &touch(share),
            fb,
            p.get(DecayB),
            (p.get(DampingB) + mods[3] * 0.5).clamp(0., 1.),
            p.get(DispersionB),
            self.damper,
            struck,
            p.get(MaterialB) as usize,
            mb,
            structure,
            (1. - scan) * 0.6 + scan * 0.4,
            position,
            snap(p.get(TuneB)),
            sr,
        );
        let ring = (p.get(Ring) + mods[12] * 0.5).clamp(0., 1.);
        let mixed = a * c.bal_a + b * c.bal_b;
        let mono = if ring == 0. {
            mixed * self.amp
        } else {
            (mixed * (1. - ring * 0.75) + (a * b * 3.).tanh() * ring) * self.amp
        };
        let dc = mono - self.dc_x + 0.995 * self.dc_y;
        self.dc_x = mono;
        self.dc_y = dc;
        let side = (a - b) * p.get(Width) * 0.25 * self.amp;
        self.level = (dc.abs() + side.abs()).max(self.level * c.level_decay_coeff);
        if self.since_strike < STRIKE_WINDOW {
            self.since_strike += c.sr_recip;
            self.strike_level = self.strike_level.max(self.level / self.velocity.max(0.01));
        }
        ((dc + side) * self.fade, (dc - side) * self.fade)
    }
}
/// Where a peak of this height comes out.
fn limited(peak: f32) -> f32 {
    let over = (peak - KNEE).max(0.) / (CEILING - KNEE);
    peak.min(KNEE) + (CEILING - KNEE) * over.tanh()
}
/// The mean of the last values.
struct Mean {
    values: Vec<f64>,
    at: usize,
    sum: f64,
    inv_len: f64,
}
impl Mean {
    fn new(length: usize) -> Self {
        Self {
            values: vec![1.; length],
            at: 0,
            sum: length as f64,
            inv_len: (length as f64).recip(),
        }
    }
    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        self.sum += x - std::mem::replace(&mut self.values[self.at], x);
        self.at += 1;
        if self.at == self.values.len() {
            self.at = 0;
        }
        self.sum * self.inv_len
    }
}
/// A stereo-linked peak limiter that hears a little ahead: its gain glides down to
/// what a peak needs before the peak arrives, and back up slowly after it, so that
/// loud chords get quieter instead of distorting.
struct Limiter {
    /// The sound on its way to the output.
    ahead: Vec<(f32, f32)>,
    at: usize,
    /// When and how low the gain must go, lowest first: a sliding minimum (only < 1.0 stored).
    low: VecDeque<(u64, f32)>,
    window: u64,
    now: u64,
    gain: f32,
    release: f32,
    /// Two in a row: the gain starts and stops moving gently too.
    smooth: [Mean; 2],
    /// Countdown of samples until `smooth` has fully settled back to 1.0.
    active_samples: usize,
    smooth_len: usize,
}
impl Limiter {
    /// The delay in samples.
    fn latency(sr: f32) -> usize {
        ((LIMITER_AHEAD * sr).round() as usize).max(1)
    }
    fn new(sr: f32) -> Self {
        let latency = Self::latency(sr);
        let hold = (LIMITER_HOLD * sr) as usize;
        let window = latency + 1 + hold;
        let l1 = latency / 2 + 1;
        let l2 = latency - latency / 2 + 1;
        Self {
            ahead: vec![(0., 0.); latency],
            at: 0,
            low: VecDeque::with_capacity(window + 1),
            window: window as u64,
            now: 0,
            gain: 1.,
            release: 1. - (-1. / (LIMITER_RELEASE * sr)).exp(),
            // Together they reach back over the delay and no further.
            smooth: [Mean::new(l1), Mean::new(l2)],
            active_samples: 0,
            smooth_len: l1 + l2,
        }
    }
    fn reset(&mut self) {
        self.ahead.fill((0., 0.));
        self.low.clear();
        self.gain = 1.;
        self.active_samples = 0;
        for mean in &mut self.smooth {
            mean.values.fill(1.);
            mean.sum = mean.values.len() as f64;
        }
    }
    #[inline]
    fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let l = if l.is_finite() { l } else { 0. };
        let r = if r.is_finite() { r } else { 0. };
        let peak = l.abs().max(r.abs());
        self.now += 1;
        if peak <= KNEE && self.low.is_empty() && self.gain >= 1. && self.active_samples == 0 {
            let (ol, or) = std::mem::replace(&mut self.ahead[self.at], (l, r));
            self.at += 1;
            if self.at == self.ahead.len() {
                self.at = 0;
            }
            return (ol.clamp(-CEILING, CEILING), or.clamp(-CEILING, CEILING));
        }
        while let Some(&(t, _)) = self.low.front() {
            if t + self.window <= self.now {
                self.low.pop_front();
            } else {
                break;
            }
        }
        if peak > KNEE {
            let need = limited(peak) / peak;
            while self.low.back().is_some_and(|&(_, g)| g >= need) {
                self.low.pop_back();
            }
            self.low.push_back((self.now, need));
        }
        let min_gain = self.low.front().map_or(1., |&(_, g)| g);
        self.gain += (1. - self.gain) * self.release;
        if self.gain > 0.9999995 {
            self.gain = 1.;
        }
        self.gain = self.gain.min(min_gain);
        if self.gain < 1. {
            self.active_samples = self.smooth_len;
        } else if self.active_samples > 0 {
            self.active_samples -= 1;
        }
        let [first, second] = &mut self.smooth;
        let gain = second.tick(first.tick(self.gain as f64)) as f32;
        let (ol, or) = std::mem::replace(&mut self.ahead[self.at], (l, r));
        self.at += 1;
        if self.at == self.ahead.len() {
            self.at = 0;
        }
        (
            (ol * gain).clamp(-CEILING, CEILING),
            (or * gain).clamp(-CEILING, CEILING),
        )
    }
}
pub struct Engine {
    tuning: Option<Box<dyn crate::tuning::TuningSource>>,
    /// The master's scale per channel, read while scale snap is on.
    scales: [Scale; 16],
    /// On the heap: too big for the stack of a host's thread.
    voices: Vec<Voice>,
    sr: f32,
    counter: u64,
    lfo: f32,
    lfo2: f32,
    formants: Formants,
    fx: crate::space::Space,
    /// All sound off fades the reverb out, empties it and fades it back in.
    flushing: bool,
    fx_gain: f32,
    chain: crate::fx::Chain,
    fx_order: [usize; crate::fx::N],
    fx_clock: crate::fx::Clock,
    fx_initialized: bool,
    limiter: Limiter,
    filter: [f32; 2],
    pub wheel: f32,
    pub bend: f32,
    keys: u64,
    scope_counter: usize,
    scope_index: usize,
    smoothed: Patch,
    smoothing: f32,
    patch_initialized: bool,
    patch_settled: bool,
    last_bend: f32,
    cache: FrameCache,
    last_cutoff: f32,
    filter_coeff: f32,
    idle_samples: u32,
}
impl Engine {
    pub fn new(sr: f32) -> Self {
        Self {
            tuning: None,
            scales: [Scale::EMPTY; 16],
            voices: (0..VOICES)
                .map(|i| Voice::new(1337 + i as u32 * 7919))
                .collect(),
            sr,
            counter: 0,
            lfo: 0.,
            lfo2: 0.,
            formants: Formants::new(),
            fx: crate::space::Space::new(sr),
            flushing: false,
            fx_gain: 1.,
            chain: crate::fx::Chain::new(sr),
            fx_order: std::array::from_fn(|i| i),
            fx_clock: crate::fx::Clock {
                tempo: 120.,
                beat: None,
            },
            fx_initialized: false,
            limiter: Limiter::new(sr),
            filter: [0.; 2],
            wheel: 0.,
            bend: 0.,
            keys: 0,
            scope_counter: 0,
            scope_index: 0,
            smoothed: Patch::default(),
            smoothing: 1. - (-1. / (0.012 * sr)).exp(),
            patch_initialized: false,
            patch_settled: false,
            last_bend: 0.,
            cache: FrameCache::new(sr),
            last_cutoff: f32::NAN,
            filter_coeff: 1.,
            idle_samples: (sr * 0.2) as u32,
        }
    }
    /// Construct on the control thread; registers one MTS-ESP client per engine.
    /// Offline renderers use `new()` for reproducible equal-tempered output.
    pub fn with_mts_esp(sr: f32) -> Self {
        let mut engine = Self::new(sr);
        engine.tuning = crate::tuning::MtsClient::new()
            .map(|client| Box::new(client) as Box<dyn crate::tuning::TuningSource>);
        engine
    }

    /// Call once per audio block, before UI/MIDI note events. Active voices,
    /// including sustain and release tails, follow live master tuning changes.
    pub fn refresh_tuning(&mut self, shared: &Shared) {
        let mut connected = false;
        if let Some(tuning) = &mut self.tuning {
            connected = tuning.connected();
            let wanted = connected && self.smoothed.get(ScaleSnap) > 0.;
            for (channel, scale) in self.scales.iter_mut().enumerate() {
                let channel = channel as u8;
                if !wanted {
                    scale.clear();
                } else if self.voices.iter().any(|v| v.active && v.channel == channel) {
                    scale.read(tuning.as_mut(), channel);
                }
            }
            for voice in self.voices.iter_mut().filter(|voice| voice.active) {
                voice.base_frequency = crate::tuning::valid_frequency(
                    tuning.frequency(voice.note, voice.channel),
                    voice.note,
                );
            }
        }
        shared
            .mts_connected
            .store(connected as u32, Ordering::Relaxed);
    }

    /// How late the sound is, in samples, because the limiter hears ahead.
    pub fn latency(sr: f32) -> usize {
        Limiter::latency(sr)
    }
    /// Extra latency from the active FX tab effects (e.g. DIODE's 16-sample oversampling).
    pub fn fx_latency(&self) -> u32 {
        self.chain.latency()
    }
    /// Updates the FX tab chain from current settings and transport clock.
    pub fn set_fx(&mut self, fx: &crate::fx::FxPatch, clock: crate::fx::Clock) {
        let (settings, order) = fx.chain_settings();
        self.fx_order = order;
        self.fx_clock = clock;
        if !self.fx_initialized {
            self.chain.settle(&settings, &clock);
            self.fx_initialized = true;
        } else {
            self.chain.update(&settings, &clock);
        }
    }
    pub fn reset(&mut self) {
        for v in &mut self.voices {
            v.active = false;
            v.gate = false;
            v.env = 0.;
            v.a.reset();
            v.b.reset();
        }
        self.fx.reset();
        self.chain.reset();
        self.fx_initialized = false;
        self.flushing = false;
        self.fx_gain = 1.;
        self.limiter.reset();
        self.filter = [0.; 2];
        self.lfo = 0.;
        self.lfo2 = 0.;
        self.formants.reset();
        self.keys = 0;
        self.wheel = 0.;
        self.bend = 0.;
        self.patch_initialized = false;
        self.patch_settled = false;
        self.last_bend = 0.;
        self.last_cutoff = f32::NAN;
        self.idle_samples = (self.sr * 0.2) as u32;
    }
    pub fn note_on(&mut self, note: u8, velocity: f32, channel: u8) {
        if note >= 128 || channel >= 16 {
            return;
        }
        if velocity <= 0. {
            self.note_off(note, channel);
            return;
        }
        self.idle_samples = 0;
        let frequency = if let Some(tuning) = &mut self.tuning {
            if tuning.should_filter(note, channel) {
                return;
            }
            crate::tuning::valid_frequency(tuning.frequency(note, channel), note)
        } else {
            crate::tuning::equal_temperament(note)
        };
        self.counter += 1;
        let same = |v: &Voice| v.active && !v.fading && v.note == note && v.channel == channel;
        let idx = if let Some(idx) = self.voices.iter().position(same) {
            self.voices[idx].restrike(velocity, self.counter);
            idx
        } else {
            let idx = self.free_voice();
            self.voices[idx].trigger(note, velocity, channel, self.counter);
            idx
        };
        self.voices[idx].base_frequency = frequency;
    }
    /// At full polyphony, steals the quietest releasing voice, or else the oldest one.
    fn free_voice(&mut self) -> usize {
        let sounding = |v: &&mut Voice| v.active && !v.fading;
        if self.voices.iter_mut().filter(sounding).count() >= POLYPHONY {
            let stolen = self.voices.iter_mut().filter(sounding).min_by(|a, b| {
                a.gate.cmp(&b.gate).then(if a.gate {
                    a.age.cmp(&b.age)
                } else {
                    a.level.total_cmp(&b.level)
                })
            });
            if let Some(voice) = stolen {
                voice.fading = true;
                voice.fade_time = STEAL_FADE;
                voice.gate = false;
            }
        }
        // With every spare still fading, reuse the one closest to silence.
        let fading_level = |v: &Voice| if v.active { v.fade * v.level } else { -1. };
        (0..VOICES)
            .filter(|&i| !self.voices[i].active || self.voices[i].fading)
            .min_by(|&a, &b| {
                fading_level(&self.voices[a]).total_cmp(&fading_level(&self.voices[b]))
            })
            .unwrap_or(0)
    }
    pub fn note_off(&mut self, note: u8, channel: u8) {
        for v in &mut self.voices {
            if v.note == note && v.channel == channel {
                v.gate = false;
            }
        }
    }
    /// Releases every note of a channel, including those held by the pedal.
    pub fn all_notes_off(&mut self, channel: u8) {
        for v in self.voices.iter_mut().filter(|v| v.channel == channel) {
            v.gate = false;
        }
    }
    /// Fades a channel's voices and the shared reverb to silence.
    pub fn all_sound_off(&mut self, channel: u8) {
        for v in self.voices.iter_mut().filter(|v| v.channel == channel) {
            v.gate = false;
            v.fading = true;
            v.fade_time = STEAL_FADE;
        }
        self.flushing = true;
    }
    pub fn pressure(&mut self, note: Option<u8>, channel: u8, value: f32) {
        for v in &mut self.voices {
            if v.active && v.channel == channel && note.is_none_or(|n| v.note == n) {
                v.pressure = value.clamp(0., 1.);
            }
        }
    }
    pub fn sync_ui(&mut self, shared: &Shared) {
        if shared.panic.swap(0, Ordering::Relaxed) > 0 {
            self.reset();
            shared.keys.store(0, Ordering::Relaxed);
        }
        let keys = shared.keys.load(Ordering::Relaxed);
        let changed = keys ^ self.keys;
        for i in 0..60 {
            if changed & (1 << i) != 0 {
                if keys & (1 << i) != 0 {
                    self.note_on(36 + i, 0.8, 15)
                } else {
                    self.note_off(36 + i, 15)
                }
            }
        }
        self.keys = keys;
    }
    pub fn tick(&mut self, p: &Patch) -> (f32, f32) {
        // Seed restored/new patches before their first sample. Ramping from the
        // factory tunings would bend the start of notes after project loading.
        if !self.patch_initialized {
            self.smoothed = *p;
            self.patch_initialized = true;
            self.patch_settled = true;
            self.last_bend = self.bend;
            self.cache.update(&self.smoothed, self.bend);
        } else if !self.patch_settled || self.smoothed.values != p.values {
            let mut settled = true;
            for (i, value) in p.values.iter().enumerate() {
                if is_discrete(i) {
                    self.smoothed.values[i] = *value;
                } else {
                    let diff = *value - self.smoothed.values[i];
                    if diff.abs() <= 1e-7 {
                        self.smoothed.values[i] = *value;
                    } else {
                        self.smoothed.values[i] += self.smoothing * diff;
                        settled = false;
                    }
                }
            }
            self.patch_settled = settled;
            self.last_bend = self.bend;
            self.cache.update(&self.smoothed, self.bend);
        } else if self.bend != self.last_bend {
            self.last_bend = self.bend;
            self.cache.bend_ratio = if self.bend == 0. {
                1.
            } else {
                2_f32.powf(self.bend * 2. / 12.)
            };
        }
        let p = &self.smoothed;
        self.lfo = (self.lfo + p.get(LfoRate) * self.cache.sr_recip).fract();
        self.lfo2 = (self.lfo2 + p.get(Lfo2Rate) * self.cache.sr_recip).fract();

        // Idle fast-path: when no voices, filter, reverb, FX, or limiter have energy, skip all DSP.
        let idle_thresh = (self.sr * 0.1) as u32;
        if self.idle_samples >= idle_thresh && !self.chain.any_running() {
            return (0., 0.);
        }

        let lfo = match p.get(LfoShape).round() as u8 {
            1 => 1. - 4. * (self.lfo - 0.5).abs(),
            2 => {
                if self.lfo < 0.5 {
                    1.
                } else {
                    -1.
                }
            }
            _ => (self.lfo * TAU).sin(),
        };
        let lfo2 = match p.get(Lfo2Shape).round() as usize {
            1 => 1. - 4. * (self.lfo2 - 0.5).abs(),
            2 => {
                if self.lfo2 < 0.5 {
                    1.
                } else {
                    -1.
                }
            }
            _ => (self.lfo2 * TAU).sin(),
        };
        let (mut l, mut r) = (0., 0.);
        let (mut cutoff_mod, mut formant_mod, mut count) = (0., 0., 0.);
        for v in &mut self.voices {
            if !v.active {
                continue;
            }
            let (a, b) = v.tick(
                p,
                &self.cache,
                lfo,
                lfo2,
                self.wheel,
                &self.scales[v.channel as usize],
            );
            l += a;
            r += b;
            if v.active {
                cutoff_mod += v.filter_mod;
                formant_mod += v.formant_mod;
                count += 1.;
            }
        }
        let divisor = if count > 0. { count } else { 1. };
        let cutoff = (p.get(Cutoff) + cutoff_mod / divisor * 0.5).clamp(0., 1.);
        (l, r) = self.formants.tick(
            l,
            r,
            (p.get(Formant) + formant_mod / divisor * 0.5).clamp(0., 1.),
            p.get(FormantMix),
            self.sr,
        );
        if cutoff != self.last_cutoff {
            self.last_cutoff = cutoff;
            let hz = 120. * (150_f32).powf(cutoff);
            self.filter_coeff = 1. - (-TAU * hz * self.cache.sr_recip).exp();
        }
        let coeff = self.filter_coeff;
        self.filter[0] += coeff * (l - self.filter[0]);
        self.filter[1] += coeff * (r - self.filter[1]);
        if self.flushing {
            self.fx_gain -= (SPACE_FADE * self.sr).recip();
            if self.fx_gain <= 0. {
                self.fx_gain = 0.;
                self.fx.reset();
                self.chain.reset();
                self.flushing = false;
            }
        } else if self.fx_gain < 1. {
            self.fx_gain = (self.fx_gain + (SPACE_FADE * self.sr).recip()).min(1.);
        }
        let send = self.fx_gain;
        let (wet_l, wet_r) =
            self.fx
                .tick(self.filter[0] * send, self.filter[1] * send, p.get(Size));
        let (wet_l, wet_r) = (wet_l * send, wet_r * send);
        let mix = p.get(Space);
        let gain = self.cache.gain_lin;
        let pre = [
            (self.filter[0] * (1. - mix * 0.5) + wet_l * mix) * gain,
            (self.filter[1] * (1. - mix * 0.5) + wet_r * mix) * gain,
        ];
        let post = self.fx_chain(pre);
        let out = self.limiter.tick(post[0], post[1]);
        if count == 0. && out.0.abs().max(out.1.abs()) < 1e-8 && !self.flushing {
            self.idle_samples = self.idle_samples.saturating_add(1);
        } else {
            self.idle_samples = 0;
        }
        out
    }
    #[inline]
    fn fx_chain(&mut self, x: [f32; 2]) -> [f32; 2] {
        let [l, r] = self.chain.process(
            [x[0] * FX_PAD, x[1] * FX_PAD],
            &self.fx_order,
            &self.fx_clock,
        );
        [l / FX_PAD, r / FX_PAD]
    }
    /// Voice-first block processing: keeps each voice's modal banks hot in L1 cache
    /// across 32-sample blocks, producing identical output to calling `tick` per sample.
    pub fn process_block(&mut self, p: &Patch, out_l: &mut [f32], out_r: &mut [f32]) {
        const BLOCK: usize = 32;
        let total = out_l.len().min(out_r.len());
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(BLOCK);
            let steady = self.patch_initialized
                && self.patch_settled
                && self.smoothed.values == p.values
                && self.bend == self.last_bend;
            if !steady {
                for i in 0..n {
                    let (l, r) = self.tick(p);
                    out_l[pos + i] = l;
                    out_r[pos + i] = r;
                }
                pos += n;
                continue;
            }
            let idle_thresh = (self.sr * 0.1) as u32;
            if self.idle_samples >= idle_thresh && !self.chain.any_running() {
                let sp = &self.smoothed;
                self.lfo = (self.lfo + sp.get(LfoRate) * self.cache.sr_recip * n as f32).fract();
                self.lfo2 = (self.lfo2 + sp.get(Lfo2Rate) * self.cache.sr_recip * n as f32).fract();
                out_l[pos..pos + n].fill(0.);
                out_r[pos..pos + n].fill(0.);
                pos += n;
                continue;
            }
            let sp = &self.smoothed;
            let lfo_step = sp.get(LfoRate) * self.cache.sr_recip;
            let lfo2_step = sp.get(Lfo2Rate) * self.cache.sr_recip;
            let lfo_shape = sp.get(LfoShape).round() as u8;
            let lfo2_shape = sp.get(Lfo2Shape).round() as usize;
            let mut lfo_buf = [0.0_f32; BLOCK];
            let mut lfo2_buf = [0.0_f32; BLOCK];
            if lfo_shape == 0 {
                let w = lfo_step as f64 * std::f64::consts::TAU;
                let (ds, dc) = w.sin_cos();
                let (mut s, mut c) = (self.lfo as f64 * std::f64::consts::TAU).sin_cos();
                for i in 0..n {
                    let ns = s * dc + c * ds;
                    let nc = c * dc - s * ds;
                    s = ns;
                    c = nc;
                    lfo_buf[i] = ns as f32;
                    self.lfo = (self.lfo + lfo_step).fract();
                }
            } else {
                for i in 0..n {
                    self.lfo = (self.lfo + lfo_step).fract();
                    lfo_buf[i] = if lfo_shape == 1 {
                        1. - 4. * (self.lfo - 0.5).abs()
                    } else if self.lfo < 0.5 {
                        1.
                    } else {
                        -1.
                    };
                }
            }
            if lfo2_shape == 0 {
                let w = lfo2_step as f64 * std::f64::consts::TAU;
                let (ds, dc) = w.sin_cos();
                let (mut s, mut c) = (self.lfo2 as f64 * std::f64::consts::TAU).sin_cos();
                for i in 0..n {
                    let ns = s * dc + c * ds;
                    let nc = c * dc - s * ds;
                    s = ns;
                    c = nc;
                    lfo2_buf[i] = ns as f32;
                    self.lfo2 = (self.lfo2 + lfo2_step).fract();
                }
            } else {
                for i in 0..n {
                    self.lfo2 = (self.lfo2 + lfo2_step).fract();
                    lfo2_buf[i] = if lfo2_shape == 1 {
                        1. - 4. * (self.lfo2 - 0.5).abs()
                    } else if self.lfo2 < 0.5 {
                        1.
                    } else {
                        -1.
                    };
                }
            }
            let mut acc_l = [0.0_f32; BLOCK];
            let mut acc_r = [0.0_f32; BLOCK];
            let mut cut_mod = [0.0_f32; BLOCK];
            let mut form_mod = [0.0_f32; BLOCK];
            let mut vcount = [0.0_f32; BLOCK];
            for v in &mut self.voices {
                if !v.active {
                    continue;
                }
                let scale = &self.scales[v.channel as usize];
                for i in 0..n {
                    if !v.active {
                        break;
                    }
                    let (a, b) =
                        v.tick(sp, &self.cache, lfo_buf[i], lfo2_buf[i], self.wheel, scale);
                    acc_l[i] += a;
                    acc_r[i] += b;
                    if v.active {
                        cut_mod[i] += v.filter_mod;
                        form_mod[i] += v.formant_mod;
                        vcount[i] += 1.;
                    }
                }
            }
            let base_cut = sp.get(Cutoff);
            let base_form = sp.get(Formant);
            let form_mix = sp.get(FormantMix);
            let size = sp.get(Size);
            let mix = sp.get(Space);
            let dry_mix = 1. - mix * 0.5;
            let gain = self.cache.gain_lin;
            let flush_step = (SPACE_FADE * self.sr).recip();
            for i in 0..n {
                let divisor = if vcount[i] > 0. { vcount[i] } else { 1. };
                let cutoff = (base_cut + cut_mod[i] / divisor * 0.5).clamp(0., 1.);
                let (fl, fr) = self.formants.tick(
                    acc_l[i],
                    acc_r[i],
                    (base_form + form_mod[i] / divisor * 0.5).clamp(0., 1.),
                    form_mix,
                    self.sr,
                );
                if cutoff != self.last_cutoff {
                    self.last_cutoff = cutoff;
                    let hz = 120. * (150_f32).powf(cutoff);
                    self.filter_coeff = 1. - (-TAU * hz * self.cache.sr_recip).exp();
                }
                let coeff = self.filter_coeff;
                self.filter[0] += coeff * (fl - self.filter[0]);
                self.filter[1] += coeff * (fr - self.filter[1]);
                if self.flushing {
                    self.fx_gain -= flush_step;
                    if self.fx_gain <= 0. {
                        self.fx_gain = 0.;
                        self.fx.reset();
                        self.chain.reset();
                        self.flushing = false;
                    }
                } else if self.fx_gain < 1. {
                    self.fx_gain = (self.fx_gain + flush_step).min(1.);
                }
                let send = self.fx_gain;
                let (wet_l, wet_r) =
                    self.fx
                        .tick(self.filter[0] * send, self.filter[1] * send, size);
                let pre = [
                    (self.filter[0] * dry_mix + wet_l * send * mix) * gain,
                    (self.filter[1] * dry_mix + wet_r * send * mix) * gain,
                ];
                let post = self.fx_chain(pre);
                let out = self.limiter.tick(post[0], post[1]);
                out_l[pos + i] = out.0;
                out_r[pos + i] = out.1;
                if vcount[i] == 0. && out.0.abs().max(out.1.abs()) < 1e-8 && !self.flushing {
                    self.idle_samples = self.idle_samples.saturating_add(1);
                } else {
                    self.idle_samples = 0;
                }
            }
            pos += n;
        }
    }
    pub fn report_sample(&mut self, s: &Shared, l: f32, r: f32) {
        for (atom, value) in [(&s.peak_l, l), (&s.peak_r, r)] {
            let old = f32::from_bits(atom.load(Ordering::Relaxed));
            atom.store(value.abs().max(old * 0.99985).to_bits(), Ordering::Relaxed);
        }
        self.scope_counter += 1;
        if self.scope_counter >= 16 {
            self.scope_counter = 0;
            s.scope[self.scope_index].store(((l + r) * 0.5).to_bits(), Ordering::Relaxed);
            self.scope_index = (self.scope_index + 1) % 192;
        }
    }
    pub fn report_voices(&self, s: &Shared) {
        s.voices.store(
            self.voices.iter().filter(|v| v.active && !v.fading).count() as u32,
            Ordering::Relaxed,
        );
        let mut bits = 0;
        for v in &self.voices {
            if v.active && v.gate && (36..96).contains(&v.note) {
                bits |= 1u64 << (v.note - 36);
            }
        }
        s.active_notes.store(bits, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicU32, Arc};

    // A controllable master substitutes only the external SDK reads, exercising
    // the same note allocation, block refresh and voice rendering as live audio.
    struct TestTuning(Arc<AtomicU32>);
    impl crate::tuning::TuningSource for TestTuning {
        fn frequency(&mut self, note: u8, channel: u8) -> f64 {
            let hz = self.0.load(Ordering::Relaxed);
            if hz == 0 {
                crate::tuning::equal_temperament(note) as f64
            } else {
                hz as f64 + channel as f64
            }
        }
        fn should_filter(&mut self, note: u8, channel: u8) -> bool {
            self.connected() && note == 60 && channel == 2
        }
        fn connected(&mut self) -> bool {
            self.0.load(Ordering::Relaxed) != 0
        }
    }
    fn tuned_engine() -> (Engine, Arc<AtomicU32>) {
        let master = Arc::new(AtomicU32::new(432));
        let mut engine = Engine::new(48000.);
        engine.tuning = Some(Box::new(TestTuning(master.clone())));
        (engine, master)
    }

    #[test]
    fn limiter_stays_under_the_ceiling_and_keeps_a_loud_tone_clean() {
        for freq in [55., 220., 1760.] {
            let mut limiter = Limiter::new(48000.);
            let (mut s, mut c, mut power, n) = (0_f64, 0_f64, 0_f64, 48000);
            for i in 0..n * 2 {
                let phase = TAU as f64 * freq * i as f64 / 48000.;
                // 8 dB over full scale.
                let x = 2.5 * phase.sin() as f32;
                let (l, r) = limiter.tick(x, -x * 0.5);
                assert!(l.abs() <= CEILING && r.abs() <= CEILING);
                if i >= n {
                    let l = l as f64;
                    s += l * phase.sin();
                    c += l * phase.cos();
                    power += l * l;
                }
            }
            let tone = (s * s + c * c) * 2. / n as f64;
            let distortion = ((power - tone).max(0.) / power).sqrt();
            eprintln!("{freq} Hz: {:.2}% distortion", distortion * 100.);
            assert!(distortion < 0.03, "{freq} Hz: {distortion}");
        }
    }
    #[test]
    fn limiter_turns_a_sudden_peak_down_smoothly_at_every_rate() {
        for sr in [8000., 44100., 48000., 96000., 192000.] {
            let mut limiter = Limiter::new(sr);
            let late = Limiter::latency(sr);
            let start = late * 4;
            let mut last = 1_f32;
            for i in 0..(sr * 0.5) as usize {
                // A steady part, whose gain can be read, with a 12 dB burst.
                let x = if (start..start + 5).contains(&i) {
                    2.
                } else {
                    0.5
                };
                let (l, r) = limiter.tick(x, -x);
                assert!(l.abs() <= CEILING && r == -l);
                if i < late {
                    continue;
                }
                let sent = i - late;
                let input = if (start..start + 5).contains(&sent) {
                    2.
                } else {
                    0.5
                };
                let gain = l / input;
                assert!(
                    (gain - last).abs() < 2.5 / late as f32,
                    "{sr}: {last} {gain}"
                );
                // It moves only once the peak can be heard coming.
                assert!(sent + late >= start || gain == 1., "{sr}: {gain}");
                last = gain;
            }
            assert!(last > 0.8, "{sr}: {last}");
        }
    }
    #[test]
    fn limiter_reset_drops_the_sound_on_its_way() {
        let mut limiter = Limiter::new(48000.);
        for _ in 0..500 {
            limiter.tick(3., f32::NAN);
        }
        limiter.reset();
        for _ in 0..500 {
            assert_eq!(limiter.tick(0., 0.), (0., 0.));
        }
        let late = Limiter::latency(48000.);
        let out = (0..=late).map(|_| limiter.tick(0.5, 0.5)).last();
        assert_eq!(out, Some((0.5, 0.5)));
    }
    #[test]
    fn limiter_leaves_quiet_sound_alone() {
        let mut limiter = Limiter::new(48000.);
        let late = Limiter::latency(48000.);
        let input = |i: usize| (i as f32 * 0.07).sin() * KNEE;
        for i in 0..4800 {
            let x = if i < late { 0. } else { input(i - late) };
            assert_eq!(limiter.tick(input(i), -input(i)), (x, -x));
        }
    }
    #[test]
    fn mts_mapping_channels_and_zero_velocity_note_off() {
        let (mut engine, _) = tuned_engine();
        engine.note_on(60, 0.8, 2); // Unmapped: must not consume a voice.
        engine.note_on(128, 0.8, 0);
        engine.note_on(69, 0.8, 16);
        assert_eq!(engine.voices.iter().filter(|v| v.active).count(), 0);
        engine.note_on(69, 0.8, 0);
        engine.note_on(69, 0.8, 1);
        assert_eq!(engine.voices[0].base_frequency, 432.);
        assert_eq!(engine.voices[1].base_frequency, 433.);
        engine.note_on(69, 0., 0);
        assert!(!engine.voices[0].gate);
        assert!(engine.voices[1].gate);
    }

    #[test]
    fn mts_retunes_held_and_released_voices_and_falls_back_on_disconnect() {
        let (mut engine, master) = tuned_engine();
        let shared = Shared::default();
        engine.note_on(69, 0.8, 0);
        engine.note_on(69, 0.8, 1);
        engine.note_off(69, 1);
        master.store(450, Ordering::Relaxed);
        engine.refresh_tuning(&shared);
        assert_eq!(engine.voices[0].base_frequency, 450.);
        assert_eq!(engine.voices[1].base_frequency, 451.);
        assert_eq!(shared.mts_connected.load(Ordering::Relaxed), 1);
        master.store(0, Ordering::Relaxed);
        engine.refresh_tuning(&shared);
        assert_eq!(engine.voices[0].base_frequency, 440.);
        assert_eq!(engine.voices[1].base_frequency, 440.);
        assert_eq!(shared.mts_connected.load(Ordering::Relaxed), 0);
        master.store(432, Ordering::Relaxed);
        engine.reset(); // Reset preserves the client and its live tuning.
        shared.keys.store(1 << (69 - 36), Ordering::Relaxed);
        engine.refresh_tuning(&shared);
        engine.sync_ui(&shared);
        assert_eq!(engine.voices[0].channel, 15);
        assert_eq!(engine.voices[0].base_frequency, 447.);
    }

    #[test]
    fn mts_frequency_reaches_audio_and_composes_with_bend_and_body_tuning() {
        let (mut tuned, _) = tuned_engine();
        let mut reference = Engine::new(48000.);
        let mut patch = crate::controls::legacy_patch();
        patch.set(Space, 0.);
        // Noise-only excitation makes the reference independent of the exciter's
        // tuned oscillator, so this compares both resonators' pitch paths.
        patch.set(Texture, 0.);
        let mut reference_patch = patch;
        let offset = 12. * (432_f32 / 440.).log2();
        reference_patch.set(TuneA, patch.get(TuneA) + offset);
        reference_patch.set(TuneB, patch.get(TuneB) + offset);
        tuned.bend = 0.37;
        reference.bend = 0.37;
        tuned.note_on(69, 0.8, 0);
        reference.note_on(69, 0.8, 0);
        let (mut error, mut energy) = (0_f64, 0_f64);
        for _ in 0..12000 {
            let (l, r) = tuned.tick(&patch);
            let (a, b) = reference.tick(&reference_patch);
            error += ((l - a).powi(2) + (r - b).powi(2)) as f64;
            energy += (a * a + b * b) as f64;
        }
        assert!(energy > 0.01);
        assert!(
            error / energy < 0.0001,
            "relative audio error: {}",
            error / energy
        );
    }

    #[test]
    fn held_notes_survive_while_releasing_ones_exist() {
        let mut e = Engine::new(48000.);
        let mut p = Patch::default();
        p.set(Release, 8.);
        for note in 40..52 {
            e.note_on(note, 0.8, 0);
        }
        for _ in 0..4800 {
            e.tick(&p);
        }
        e.note_off(50, 0);
        for _ in 0..24000 {
            e.tick(&p);
        }
        e.note_off(45, 0);
        for _ in 0..480 {
            e.tick(&p);
        }
        let sounding = |e: &Engine, note: u8| {
            e.voices
                .iter()
                .any(|v| v.active && !v.fading && v.note == note)
        };
        // Whichever of 45 and 50 is quieter goes first, then the other.
        e.note_on(70, 0.8, 0);
        e.note_on(71, 0.8, 0);
        assert!(!sounding(&e, 45) && !sounding(&e, 50));
        for note in (40..52).filter(|n| ![45, 50].contains(n)) {
            assert!(sounding(&e, note), "held note {note} was stolen");
        }
        // Nothing is releasing any more: now the oldest held note goes.
        e.note_on(72, 0.8, 0);
        assert!(!sounding(&e, 40) && sounding(&e, 41));
    }
    #[test]
    fn the_quietest_releasing_voice_is_stolen_first() {
        let mut e = Engine::new(48000.);
        let mut p = smooth_patch();
        p.set(Release, 8.);
        for note in 40..52 {
            e.note_on(note, if note == 47 { 0.1 } else { 0.9 }, 0);
        }
        for _ in 0..48000 {
            e.tick(&p);
        }
        for note in 40..52 {
            e.note_off(note, 0);
        }
        e.note_on(70, 0.8, 0);
        let kept = e.voices.iter().filter(|v| v.active && !v.fading);
        assert!(kept.clone().count() == POLYPHONY);
        assert!(kept.clone().all(|v| v.note != 47));
    }
    /// Largest sample-to-sample step of the left channel.
    fn largest_step(e: &mut Engine, p: &Patch, samples: usize, previous: &mut f32) -> f32 {
        (0..samples).fold(0_f32, |largest, _| {
            let x = e.tick(p).0;
            let step = (x - *previous).abs();
            *previous = x;
            largest.max(step)
        })
    }
    /// A steady, nearly sinusoidal sound in which a jump stands out.
    fn smooth_patch() -> Patch {
        let mut p = crate::controls::legacy_patch();
        for (c, v) in [
            (Exciter, 4.),
            (FmIndex, 0.),
            (Energy, 1.),
            (MaterialA, 2.),
            (MaterialB, 2.),
            (TuneB, 0.),
            (Coupling, 0.),
            (Structure, 0.),
            (Cutoff, 1.),
            (Space, 0.),
            (Attack, 0.5),
        ] {
            p.set(c, v);
        }
        for route in ROUTES {
            p.set(route[2], 0.);
        }
        p
    }
    fn active(e: &Engine) -> usize {
        e.voices.iter().filter(|v| v.active).count()
    }
    #[test]
    fn repeated_notes_share_one_voice_and_keep_ringing() {
        let mut p = crate::controls::legacy_patch();
        for (c, v) in [(Exciter, 3.), (MaterialA, 4.), (Space, 0.), (DecayA, 8.)] {
            p.set(c, v);
        }
        for gate in [true, false] {
            let mut e = Engine::new(48000.);
            e.note_on(60, 1., 0);
            let peak = |e: &mut Engine, n: usize| {
                (0..n).fold(0_f32, |m, _| {
                    e.tick(&p);
                    m.max(e.voices.iter().map(|v| v.level).fold(0., f32::max))
                })
            };
            let first = peak(&mut e, 24000);
            if !gate {
                e.note_off(60, 0);
                peak(&mut e, 480);
            }
            let ringing = peak(&mut e, 1);
            e.note_on(60, 0.3, 0);
            assert_eq!(active(&e), 1);
            assert!(e.voices[0].gate);
            let after = peak(&mut e, 12000);
            assert!(after >= ringing * 0.99, "{after} after {ringing}, {first}");
            // Other channels and notes get voices of their own.
            e.note_on(60, 0.3, 1);
            e.note_on(61, 0.3, 0);
            assert_eq!(active(&e), 3);
        }
    }
    #[test]
    fn a_repeat_adds_energy_and_fast_repeats_stay_bounded() {
        for (exciter, material) in (0..8).flat_map(|x| (0..6).map(move |m| (x, m))) {
            let mut p = smooth_patch();
            for (c, v) in [
                (Exciter, exciter as f32),
                (MaterialA, material as f32),
                (MaterialB, material as f32),
                (FmIndex, 2.),
                (Energy, 0.3),
                (Attack, 0.004),
                (DecayA, 12.),
                (DecayB, 12.),
                (DampingA, 0.05),
                (DampingB, 0.05),
            ] {
                p.set(c, v);
            }
            let peak = |e: &mut Engine, n: usize| {
                (0..n).fold(0_f32, |m, _| {
                    e.tick(&p);
                    m.max(e.voices[0].level)
                })
            };
            let mut e = Engine::new(48000.);
            e.note_on(60, 1., 0);
            peak(&mut e, 48000);
            // One strike, with the continuous part given as long to build up.
            let mut held = Engine::new(48000.);
            held.note_on(60, 1., 0);
            let single = peak(&mut held, 48000 * 3);
            let mut roll = 0_f32;
            for _ in 0..40 {
                e.note_on(60, 1., 0);
                roll = roll.max(peak(&mut e, 2400));
            }
            assert_eq!(active(&e), 1);
            assert!(
                roll < single * 2.5,
                "{exciter}/{material}: {single} -> {roll}"
            );
            // Continuous exciters have no strike to add.
            if ![1, 2, 7].contains(&exciter) {
                let mut once = Engine::new(48000.);
                once.note_on(60, 1., 0);
                peak(&mut once, 60000);
                once.note_off(60, 0);
                let mut twice = Engine::new(48000.);
                twice.note_on(60, 1., 0);
                peak(&mut twice, 60000);
                twice.note_on(60, 1., 0);
                let (a, b) = (peak(&mut once, 4800), peak(&mut twice, 4800));
                assert!(b > a * 1.02, "{exciter}/{material}: {a} -> {b}");
            }
        }
    }
    #[test]
    fn repeating_a_note_makes_no_jump() {
        // Every timbre route that could leap with a new velocity or envelope.
        for dest in [1., 5., 7., 8., 10., 11., 12.] {
            for source in [1., 6., 8.] {
                let mut p = smooth_patch();
                p.set(Exciter, 4.);
                p.set(Energy, 0.6);
                p.set(Attack, 0.004);
                p.set(Route1Source, source);
                p.set(Route1Dest, dest);
                p.set(Route1Amount, 0.8);
                let mut e = Engine::new(48000.);
                e.note_on(40, 0.9, 0);
                e.pressure(None, 0, 0.8);
                let mut last = 0.;
                let before = largest_step(&mut e, &p, 48000, &mut last);
                e.note_on(40, 0.5, 0);
                let after = largest_step(&mut e, &p, 2400, &mut last);
                assert!(
                    after < before * 1.3,
                    "source {source}, dest {dest}: {after}, before {before}"
                );
            }
        }
    }
    /// Amplitude of one frequency in a windowed block.
    fn partial(x: &[f32], hz: f32) -> f32 {
        let n = x.len() as f32;
        let (re, im) = x.iter().enumerate().fold((0., 0.), |(re, im), (i, &x)| {
            let window = 0.5 - 0.5 * (TAU * i as f32 / n).cos();
            let phase = TAU * hz * (i as f32 / 48000.);
            (re + x * window * phase.cos(), im + x * window * phase.sin())
        });
        (re * re + im * im).sqrt() / n
    }
    fn struck_patch(material: usize, release: f32) -> Patch {
        let mut p = smooth_patch();
        for (c, v) in [
            (Exciter, 0.),
            (Energy, 0.),
            (Attack, 0.001),
            (MaterialA, material as f32),
            (MaterialB, material as f32),
            (DampingA, 0.02),
            (DampingB, 0.02),
            (DispersionA, 0.),
            (DispersionB, 0.),
            (Release, release),
        ] {
            p.set(c, v);
        }
        p
    }
    #[test]
    fn the_damper_takes_the_highs_first() {
        for (material, note) in [0, 2, 4].into_iter().flat_map(|m| [(m, 45), (m, 69)]) {
            // Bright minus dull, over the 0.4 s after note-off or while held.
            let run = |release: Option<f32>| -> (f32, f32) {
                let mut e = Engine::new(48000.);
                let p = struck_patch(material, release.unwrap_or(1.));
                e.note_on(note, 0.8, 0);
                let mut block = |n: usize| -> Vec<f32> { (0..n).map(|_| e.tick(&p).0).collect() };
                block(9600);
                let first = block(9600);
                if release.is_some() {
                    e.note_off(note, 0);
                }
                let mut block = |n: usize| -> Vec<f32> { (0..n).map(|_| e.tick(&p).0).collect() };
                block(9600);
                let later = block(9600);
                let f = crate::tuning::equal_temperament(note);
                let high = f * if material == 4 { 3. } else { 4. };
                let fell = |hz: f32| 20. * (partial(&first, hz) / partial(&later, hz)).log10();
                (fell(f), fell(high))
            };
            let (held_low, held_high) = run(None);
            let (low, high) = run(Some(1.));
            let (damped_low, damped_high) = (low - held_low, high - held_high);
            eprintln!("{material}/{note}: low {damped_low:.1} dB, high {damped_high:.1} dB");
            // 0.4 s of a one-second release is 24 dB for the fundamental.
            assert!((12. ..36.).contains(&damped_low), "low {damped_low}");
            if material != 4 {
                assert!(
                    damped_high > damped_low * 1.3,
                    "{damped_high}, {damped_low}"
                );
            }
        }
    }
    #[test]
    fn the_longest_release_rings_out_like_a_held_note() {
        for material in 0..6 {
            let p = struck_patch(material, 8.);
            let (mut held, mut released) = (Engine::new(48000.), Engine::new(48000.));
            held.note_on(57, 0.8, 0);
            released.note_on(57, 0.8, 0);
            for i in 0..96000 {
                if i == 9600 {
                    released.note_off(57, 0);
                }
                let (a, b) = (held.tick(&p).0, released.tick(&p).0);
                // The envelope stops just short of 1 at note-off.
                assert!((a - b).abs() < 0.00001, "{material}, sample {i}: {a} {b}");
            }
        }
    }
    #[test]
    fn released_voices_end() {
        let sr = 16000.;
        for release in [0.03, 1., 5., 7.5, 8.] {
            for topology in 0..3 {
                let mut e = Engine::new(sr);
                let mut p = Patch::default();
                for (c, v) in [
                    (Release, release),
                    (Topology, topology as f32),
                    (Coupling, 1.),
                    (DecayA, 12.),
                    (DecayB, 12.),
                    (DampingA, 0.),
                    (DampingB, 0.),
                    (Force, 1.),
                    (Energy, 1.),
                ] {
                    p.set(c, v);
                }
                for note in [30, 60, 90] {
                    e.note_on(note, 1., 0);
                }
                for _ in 0..16000 {
                    e.tick(&p);
                }
                for note in [30, 60, 90] {
                    e.note_off(note, 0);
                }
                let mut seconds = 0.;
                while active(&e) > 0 && seconds < 70. {
                    for _ in 0..1600 {
                        e.tick(&p);
                    }
                    seconds += 0.1;
                }
                let limit = (2.5 / damper_rate(release).max(0.001) + 0.7).min(60.3);
                assert!(seconds <= limit, "{release}/{topology}: {seconds} s");
            }
        }
    }
    #[test]
    fn note_off_and_damped_repeats_make_no_jump() {
        for material in 0..6 {
            for release in [0.03, 0.5, 8.] {
                let mut p = smooth_patch();
                // Below the output saturation, which would flatten the steps.
                p.set(Gain, -36.);
                p.set(MaterialA, material as f32);
                p.set(MaterialB, material as f32);
                p.set(Release, release);
                let mut e = Engine::new(48000.);
                e.note_on(45, 1., 0);
                let mut last = 0.;
                largest_step(&mut e, &p, 72000, &mut last);
                let before = largest_step(&mut e, &p, 4800, &mut last);
                e.note_off(45, 0);
                let off = largest_step(&mut e, &p, 960, &mut last);
                e.note_on(45, 1., 0);
                let on = largest_step(&mut e, &p, 4800, &mut last);
                assert!(
                    off < before * 1.3 && on < before * 1.5,
                    "{material}/{release}: {before}, off {off}, on {on}"
                );
            }
        }
    }
    /// Steps against level: rises with the share of high frequencies.
    fn velocity_run(p: &Patch, velocity: f32) -> (f32, f32) {
        let mut e = Engine::new(48000.);
        e.note_on(52, velocity, 0);
        let (mut level, mut steps, mut last) = (0_f64, 0_f64, 0.);
        for _ in 0..24000 {
            let x = e.tick(p).0;
            level += (x * x) as f64;
            steps += ((x - last) as f64).powi(2);
            last = x;
        }
        (
            (level / 24000.).sqrt() as f32,
            (steps / level).sqrt() as f32,
        )
    }
    #[test]
    fn harder_notes_are_louder_and_brighter_without_routes() {
        for (exciter, material) in (0..8).flat_map(|x| [(x, 0), (x, 1), (x, 4)]) {
            // Steady exciters mostly sound the bell's fundamental.
            if material == 4 && ![0, 3].contains(&exciter) {
                continue;
            }
            let mut p = struck_patch(material, 2.);
            p.set(Exciter, exciter as f32);
            p.set(Gain, -36.);
            p.set(Energy, 0.4);
            p.set(FmIndex, 2.);
            p.set(Structure, 0.8);
            p.set(Scan, 0.7);
            let runs = [0.2, 0.5, 0.8, 1.].map(|v| velocity_run(&p, v));
            eprintln!("{exciter}/{material}: {runs:.4?}");
            // A bell's upper modes are quiet next to its fundamental.
            let more = if material == 4 { 1.01 } else { 1.1 };
            for pair in runs.windows(2) {
                assert!(
                    pair[1].0 > pair[0].0 * 1.05,
                    "{exciter}/{material}: {runs:?}"
                );
            }
            assert!(
                runs[3].1 > runs[0].1 * more,
                "{exciter}/{material}: {runs:?}"
            );
        }
    }
    #[test]
    fn a_velocity_route_replaces_the_built_in_brightness() {
        // The factory route is as deep as the built-in response, so it adds nothing
        // on top: only contact and position still follow velocity.
        let mut routed = struck_patch(0, 2.);
        routed.set(Route2Source, 1.);
        routed.set(Route2Dest, 1.);
        routed.set(Route2Amount, 0.32);
        let mut unrouted = routed;
        unrouted.set(Route2Amount, 0.);
        // The pivot velocity keeps the patch's own brightness, so match it there.
        let base = routed.get(Brightness) + VELOCITY_PIVOT * VELOCITY_BRIGHTNESS;
        unrouted.set(Brightness, base);
        for v in [0.8, 1.] {
            let (a, b) = (velocity_run(&routed, v), velocity_run(&unrouted, v));
            assert!((a.0 / b.0 - 1.).abs() < 0.01, "{v}: {a:?} {b:?}");
            assert!((a.1 / b.1 - 1.).abs() < 0.01, "{v}: {a:?} {b:?}");
        }
    }
    #[test]
    fn stealing_a_voice_makes_no_jump() {
        let p = smooth_patch();
        for offset in 0..8 {
            let mut e = Engine::new(48000.);
            e.note_on(40, 1., 0);
            for note in 41..52 {
                e.note_on(note, 0.05, 0);
            }
            let mut last = 0.;
            largest_step(&mut e, &p, 96000 + offset * 37, &mut last);
            let before = largest_step(&mut e, &p, 4800, &mut last);
            e.note_on(60, 0.05, 0);
            let after = largest_step(&mut e, &p, 960, &mut last);
            eprintln!("steal step {after:.5}, before {before:.5}");
            assert!(
                after < before * 1.5,
                "offset {offset}: {after} after stealing, {before} before"
            );
        }
    }
    /// A stretched 5-tone scale whose size the test can change.
    struct StretchedScale(Arc<AtomicU32>);
    impl crate::tuning::TuningSource for StretchedScale {
        fn frequency(&mut self, note: u8, _: u8) -> f64 {
            let cents = self.0.load(Ordering::Relaxed) as f64;
            440. * 2_f64.powf((note as f64 - 69.) * cents / 1200.)
        }
        fn should_filter(&mut self, _: u8, _: u8) -> bool {
            false
        }
        fn connected(&mut self) -> bool {
            self.0.load(Ordering::Relaxed) != 0
        }
    }
    fn stretched() -> (Engine, Arc<AtomicU32>) {
        let step = Arc::new(AtomicU32::new(245));
        let mut engine = Engine::new(48000.);
        engine.tuning = Some(Box::new(StretchedScale(step.clone())));
        (engine, step)
    }
    fn snap_patch(amount: f32) -> Patch {
        let mut p = struck_patch(2, 8.);
        p.set(DispersionA, 0.16);
        p.set(Structure, 1.);
        p.set(Scan, 0.2);
        p.set(DecayA, 8.);
        p.set(Balance, 0.);
        p.set(ScaleSnap, amount);
        p
    }
    fn render(e: &mut Engine, p: &Patch, blocks: usize) -> Vec<f32> {
        let shared = Shared::default();
        let mut out = Vec::new();
        for _ in 0..blocks {
            e.refresh_tuning(&shared);
            out.extend((0..256).map(|_| e.tick(p).0));
        }
        out
    }
    #[test]
    fn scale_snap_moves_upper_modes_and_not_the_fundamental() {
        // The plate's second mode, 667 cents up, and the nearest 245-cent step.
        let f = 440.;
        let plate = f * 1.47;
        let snapped = f * 2_f32.powf(735. / 1200.);
        let [off, on] = [0., 1.].map(|amount| {
            let (mut e, _) = stretched();
            let p = snap_patch(amount);
            render(&mut e, &p, 8);
            e.note_on(69, 0.8, 0);
            render(&mut e, &p, 20);
            render(&mut e, &p, 188)
        });
        assert!(partial(&off, plate) > partial(&off, snapped) * 5.);
        assert!(partial(&on, snapped) > partial(&on, plate) * 5.);
        let ratio = partial(&on, f) / partial(&off, f);
        assert!(
            (0.9..1.1).contains(&ratio),
            "fundamental changed by {ratio}"
        );
    }
    #[test]
    fn microtonal_patches_play_the_masters_pitches() {
        use crate::controls::{preset, PRESET_GROUPS, PRESET_NAMES};
        for index in PRESET_GROUPS[2].1..PRESET_NAMES.len() {
            let mut p = preset(index);
            p.set(Space, 0.);
            for note in [60, 69, 74] {
                let (mut e, _) = stretched();
                let f = 440. * 2_f32.powf((note as f32 - 69.) * 245. / 1200.);
                render(&mut e, &p, 4);
                e.note_on(note, 0.8, 0);
                render(&mut e, &p, 30);
                let x = render(&mut e, &p, 100);
                let cents = (-80..=80)
                    .map(|c| c as f32 * 0.5)
                    .max_by(|a, b| {
                        let at = |c: &f32| partial(&x, f * (c / 1200.).exp2());
                        at(a).total_cmp(&at(b))
                    })
                    .unwrap();
                assert!(cents.abs() < 3., "{index}/{note}: {cents} cents");
            }
            // Nothing moves the pitch, and B is on the note: not every scale has octaves.
            assert_eq!(p.get(TuneA), 0.);
            assert_eq!(p.get(TuneB), 0.);
            assert!(ROUTES.iter().all(|r| p.get(r[2]) == 0.));
            assert_eq!((p.get(Motion), p.get(Ring), p.get(Coupling)), (0., 0., 0.));
        }
        // The strongest upper modes of the scale patches lie on the scale.
        for index in PRESET_GROUPS[2].1..PRESET_GROUPS[2].1 + 2 {
            let p = preset(index);
            let (mut e, _) = stretched();
            let scale = |hz: f32| {
                let steps = 1200. * (hz / 440.).log2() / 245.;
                (steps - steps.round()).abs() * 245.
            };
            render(&mut e, &p, 4);
            e.note_on(69, 0.8, 0);
            render(&mut e, &p, 8);
            let x = render(&mut e, &p, 80);
            let levels: Vec<(f32, f32)> = (0..700)
                .map(|k| 460. * (k as f32 * 5. / 1200.).exp2())
                .map(|hz| (partial(&x, hz), hz))
                .collect();
            let mut peaks: Vec<_> = levels
                .windows(3)
                .filter(|w| w[1].0 > w[0].0 && w[1].0 > w[2].0)
                .map(|w| w[1])
                .collect();
            peaks.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (level, hz) in &peaks[..2] {
                assert!(scale(*hz) < 12., "{index}: {hz} Hz, level {level}");
            }
        }
    }
    #[test]
    fn scale_snap_does_nothing_at_zero_or_without_a_master() {
        let play = |e: &mut Engine, amount: f32| {
            let p = snap_patch(amount);
            render(e, &p, 4);
            e.note_on(69, 0.8, 0);
            render(e, &p, 60)
        };
        let reference = play(&mut Engine::new(48000.), 0.);
        assert_eq!(play(&mut stretched().0, 0.), reference);
        let (mut offline, step) = stretched();
        step.store(0, Ordering::Relaxed);
        assert_eq!(play(&mut offline, 1.), reference);
        assert_eq!(play(&mut Engine::new(48000.), 1.), reference);
        assert_ne!(play(&mut stretched().0, 1.), reference);
    }
    #[test]
    fn scale_changes_and_disconnects_make_no_jump() {
        let (mut e, step) = stretched();
        let p = snap_patch(1.);
        render(&mut e, &p, 4);
        e.note_on(69, 1., 0);
        let steps = |x: &[f32]| {
            x.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0_f32, f32::max)
        };
        render(&mut e, &p, 40);
        for cents in [100, 171, 0, 245, 100] {
            let before = steps(&render(&mut e, &p, 4));
            step.store(cents, Ordering::Relaxed);
            let after = steps(&render(&mut e, &p, 4));
            assert!(after < before * 1.2, "{cents}: {after}, before {before}");
        }
    }
    #[test]
    fn idle_is_silent() {
        let mut e = Engine::new(48000.);
        for _ in 0..5000 {
            assert_eq!(e.tick(&Patch::default()), (0., 0.));
        }
    }
    #[test]
    fn notes_sound_and_release() {
        let mut e = Engine::new(48000.);
        let mut p = Patch::default();
        p.set(Release, 0.05);
        e.note_on(60, 0.8, 0);
        let energy = (0..12000)
            .map(|_| {
                let (l, r) = e.tick(&p);
                l * l + r * r
            })
            .sum::<f32>();
        assert!(energy > 0.01);
        e.note_off(60, 0);
        for _ in 0..48000 {
            e.tick(&p);
        }
        assert!(!e.voices.iter().any(|v| v.active));
    }
    #[test]
    fn extreme_patches_are_finite_and_bounded() {
        for (mode, topology) in (0..8).flat_map(|m| (0..3).map(move |t| (m, t))) {
            // Every body under every exciter, over the runs.
            let body = (mode + topology * 2) % 6;
            let mut p = Patch::default();
            p.set(Exciter, mode as f32);
            p.set(MaterialA, body as f32);
            p.set(Topology, topology as f32);
            p.set(Energy, 1.);
            p.set(Force, 1.);
            p.set(Fold, topology as f32 * 0.5);
            p.set(Texture, 1.);
            p.set(Coupling, 1.);
            p.set(DecayA, 12.);
            p.set(DecayB, 12.);
            p.set(DampingA, 0.);
            p.set(DispersionA, 1.);
            p.set(Space, 1.);
            p.set(Size, 1.);
            let mut e = Engine::new(44100.);
            for note in 40..56 {
                e.note_on(note, 1., 0);
            }
            for _ in 0..30000 {
                let (l, r) = e.tick(&p);
                assert!(l.is_finite() && r.is_finite() && l.abs() <= 1. && r.abs() <= 1.);
                let wild = |b: &Body| !b.output.is_finite() || b.output.abs() > 15.9;
                assert!(
                    !e.voices.iter().any(|v| wild(&v.a) || wild(&v.b)),
                    "{mode}/{body}/{topology}"
                );
            }
        }
    }
    /// The bow, the jet or the reed on one body alone.
    fn held_patch(exciter: usize, body: usize, energy: f32) -> Patch {
        let mut p = smooth_patch();
        for (c, v) in [
            (Exciter, exciter as f32),
            (MaterialA, body as f32),
            (Balance, 0.),
            (Energy, energy),
            (Attack, 0.03),
            (Structure, 0.68),
            (Texture, 0.18),
            (DecayA, 4.2),
            (DampingA, 0.32),
            (Gain, -24.),
        ] {
            p.set(c, v);
        }
        p
    }
    /// The last half second of a held note.
    fn held(p: &Patch, note: u8, seconds: f32, sr: f32) -> Vec<f32> {
        let mut e = Engine::new(sr);
        e.note_on(note, 0.8, 0);
        let count = (seconds * sr) as usize;
        let x: Vec<f32> = (0..count).map(|_| e.tick(p).0).collect();
        x[count - (sr * 0.5) as usize..].to_vec()
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
    }
    #[test]
    fn bow_blow_and_reed_hold_in_tune_on_every_body() {
        for exciter in [1, 2, 7] {
            for (body, note) in (0..6).flat_map(|b| [45, 57, 69, 81].map(|n| (b, n))) {
                let f = crate::tuning::equal_temperament(note);
                let mut last = 0.;
                for energy in [0.1, 0.4, 0.9] {
                    let x = held(&held_patch(exciter, body, energy), note, 2., 48000.);
                    let cents = (-120..=120)
                        .map(|c| c as f32 * 0.5)
                        .max_by(|a, b| {
                            let at = |c: &f32| partial(&x, f * (c / 1200.).exp2());
                            at(a).total_cmp(&at(b))
                        })
                        .unwrap();
                    let tag = format!("{exciter}/{body}/{note}/{energy}: {cents} cents");
                    assert!(cents.abs() < 8., "{tag}");
                    let level = rms(&x);
                    assert!(level > 0.01, "{tag}, level {level}");
                    // The note is the note, not an overblown partial of the body.
                    assert!(partial(&x, f) > level * 0.07, "{tag}");
                    // More pressure is louder.
                    assert!(level > last * 1.03, "{tag}, level {level} after {last}");
                    last = level;
                }
            }
        }
    }
    #[test]
    fn held_exciters_stay_in_tune_at_every_sample_rate() {
        for (sr, exciter) in [44100., 96000., 192000.]
            .into_iter()
            .flat_map(|sr| [1, 2, 7].map(|e| (sr, e)))
        {
            for body in [0, 1, 4] {
                let p = held_patch(exciter, body, 0.4);
                let x = held(&p, 57, 1.5, sr);
                let at = |hz: f32| partial(&x, hz * 48000. / sr);
                let best = (-40..=40)
                    .map(|c| c as f32)
                    .max_by(|a, b| {
                        let power = |c: &f32| at(220. * (c / 1200.).exp2());
                        power(a).total_cmp(&power(b))
                    })
                    .unwrap();
                assert!(best.abs() < 8., "{sr}/{exciter}/{body}: {best} cents");
            }
        }
    }
    #[test]
    fn note_off_and_repeats_make_no_jump_under_a_bow_a_jet_or_a_reed() {
        for (exciter, body) in [1, 2, 7]
            .into_iter()
            .flat_map(|e| (0..6).map(move |b| (e, b)))
        {
            let p = held_patch(exciter, body, 0.4);
            let mut e = Engine::new(48000.);
            e.note_on(57, 0.8, 0);
            let mut last = 0.;
            largest_step(&mut e, &p, 96000, &mut last);
            let before = largest_step(&mut e, &p, 9600, &mut last);
            e.note_on(57, 0.8, 0);
            let on = largest_step(&mut e, &p, 4800, &mut last);
            e.note_off(57, 0);
            let off = largest_step(&mut e, &p, 4800, &mut last);
            assert!(
                on < before * 1.4 && off < before * 1.4,
                "{exciter}/{body}: {before}, on {on}, off {off}"
            );
            for _ in 0..48000 * 8 {
                e.tick(&p);
            }
            assert_eq!(active(&e), 0, "{exciter}/{body}");
        }
    }
    #[test]
    fn each_body_answers_the_same_exciter_differently() {
        for exciter in [1, 2, 7] {
            let spectra: Vec<Vec<f32>> = (0..6)
                .map(|body| {
                    let x = held(&held_patch(exciter, body, 0.4), 57, 2., 48000.);
                    let level = rms(&x);
                    (1..40)
                        .map(|k| {
                            let hz = 220. * (k as f32 + 1.) * 0.5;
                            20. * (partial(&x, hz) / level).max(0.0001).log10()
                        })
                        .collect()
                })
                .collect();
            for (a, b) in (0..6).flat_map(|a| (0..a).map(move |b| (a, b))) {
                let d: f32 = spectra[a]
                    .iter()
                    .zip(&spectra[b])
                    .map(|(a, b)| (a - b).abs())
                    .sum::<f32>()
                    / 39.;
                eprintln!("{exciter}: {a} {b} {d:.1} dB");
                assert!(d > 2., "{exciter}: bodies {a} and {b} differ by {d} dB");
            }
        }
    }
    #[test]
    fn a_morph_between_exciters_has_no_hole() {
        for exciter in [1, 7] {
            for body in 0..6 {
                let level = |morph: f32| {
                    let mut p = held_patch(exciter, body, 0.4);
                    p.set(ExciterMorph, morph);
                    rms(&held(&p, 57, 2., 48000.))
                };
                let alone = level(0.);
                for morph in [0.1, 0.3, 0.5, 0.7, 0.9] {
                    // A pluck dies, so a reed may only fade out towards it.
                    let floor = if exciter == 7 { 1. - morph } else { 1. };
                    let blend = level(morph);
                    assert!(
                        blend > alone * 0.35 * floor,
                        "{exciter}/{body}, morph {morph}: {blend}, alone {alone}"
                    );
                }
            }
        }
    }
    #[test]
    fn reset_clears_tails() {
        let mut e = Engine::new(48000.);
        e.note_on(60, 1., 0);
        for _ in 0..8000 {
            e.tick(&Patch::default());
        }
        e.reset();
        assert_eq!(e.tick(&Patch::default()), (0., 0.));
    }
    #[test]
    fn note_off_respects_midi_channel() {
        let mut e = Engine::new(48000.);
        e.note_on(60, 0.8, 1);
        e.note_on(60, 0.8, 2);
        e.note_off(60, 1);
        assert!(!e.voices[0].gate);
        assert!(e.voices[1].gate);
    }
}

#[cfg(test)]
mod tuning_tests {
    use super::*;
    fn pitch(samples: &[f32], sr: f32, expected: f32) -> f32 {
        let period = sr / expected;
        let lo = (period * 0.9) as usize;
        let hi = (period * 1.1).ceil() as usize;
        let count = samples.len() - hi - 2;
        let corr = |lag: usize| -> f64 {
            let (mut xy, mut xx, mut yy) = (0., 0., 0.);
            let mean = samples.iter().map(|x| *x as f64).sum::<f64>() / samples.len() as f64;
            for i in 0..count {
                let x = samples[i] as f64 - mean;
                let y = samples[i + lag] as f64 - mean;
                xy += x * y;
                xx += x * x;
                yy += y * y;
            }
            xy / (xx * yy).sqrt().max(1e-100)
        };
        let best = (lo..=hi)
            .max_by(|&a, &b| corr(a).total_cmp(&corr(b)))
            .unwrap();
        let (a, b, c) = (corr(best - 1), corr(best), corr(best + 1));
        let offset = (0.5 * (a - c) / (a - 2. * b + c)).clamp(-0.5, 0.5);
        sr / (best as f32 + offset as f32)
    }
    #[test]
    fn waveguide_fundamentals_track_midi_tuning() {
        for sr in [44100., 48000., 96000.] {
            for note in [48., 69., 84.] {
                for material in 0..3 {
                    let f = 440. * 2_f32.powf((note - 69.) / 12.);
                    let mut g = Guide::new();
                    let mut samples = Vec::new();
                    let mut filter = [0.; 4];
                    let alpha = 1. - (-TAU * f * 1.15 / sr).exp();
                    for i in 0..(sr * 0.55) as usize {
                        let mut x = g.tick(
                            if i == 0 { 0.5 } else { 0. },
                            f,
                            12.,
                            0.32,
                            0.8,
                            0.,
                            material,
                            sr,
                        );
                        for state in &mut filter {
                            *state += alpha * (x - *state);
                            x = *state;
                        }
                        if i > (sr * 0.18) as usize {
                            samples.push(x);
                        }
                    }
                    let measured = pitch(&samples, sr, f);
                    let cents = 1200. * (measured / f).log2();
                    assert!(cents.abs()<3.,"sr={sr}, note={note}, material={material}: {cents:.2} cents ({measured:.3} Hz)");
                }
            }
        }
    }
    #[test]
    fn default_held_note_does_not_wobble() {
        for note in [60u8, 69, 81] {
            let sr = 48000.;
            let mut e = Engine::new(sr);
            let mut p = crate::controls::legacy_patch();
            p.set(Space, 0.);
            e.note_on(note, 0.8, 0);
            let target = 440. * 2_f32.powf((note as f32 - 69.) / 12.);
            // Exclude the sub-audible DC decay from the pitch estimator. It can
            // outlive the musical partials, particularly on upper-register plucks.
            let hp = (-TAU * target * 0.25 / sr).exp();
            let mut previous = [0.; 2];
            let mut filtered = [0.; 2];
            let samples: Vec<f32> = (0..144000)
                .map(|_| {
                    let (l, r) = e.tick(&p);
                    let mut x = (l + r) * 0.5;
                    for stage in 0..2 {
                        filtered[stage] = hp * (filtered[stage] + x - previous[stage]);
                        previous[stage] = x;
                        x = filtered[stage];
                    }
                    x
                })
                .collect();
            let cents: Vec<f32> = [4800, 9600, 14400, 36000, 60000, 96000]
                .into_iter()
                .filter_map(|start| {
                    let window = &samples[start..start + 9600];
                    let rms =
                        (window.iter().map(|x| x * x).sum::<f32>() / window.len() as f32).sqrt();
                    // A plucked waveguide eventually decays into numerical noise;
                    // pitch is meaningful only while there is measurable sound.
                    if rms < 0.00001 {
                        return None;
                    }
                    Some(1200. * (pitch(window, sr, target) / target).log2())
                })
                .collect();
            assert!(
                cents.len() >= 3,
                "Insufficient audible windows for MIDI {note}"
            );
            let low = cents.iter().copied().fold(f32::INFINITY, f32::min);
            let high = cents.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            eprintln!("Held MIDI {note}: {cents:?} cents");
            assert!(
                high - low < 3.,
                "Held MIDI {note} drifted {:.2} cents",
                high - low
            );
            assert!(
                low.abs().max(high.abs()) < 5.,
                "Held MIDI {note} is detuned: {cents:?}"
            );
        }
    }
    #[test]
    fn restored_patch_starts_at_its_own_tuning() {
        let mut e = Engine::new(48000.);
        let mut p = Patch::default();
        p.set(TuneA, -12.);
        p.set(TuneB, 7.);
        e.note_on(60, 0.8, 0);
        e.tick(&p);
        assert_eq!(e.smoothed.get(TuneA), -12.);
        assert_eq!(e.smoothed.get(TuneB), 7.);
        e.reset();
        p.set(TuneA, 5.);
        e.tick(&p);
        assert_eq!(e.smoothed.get(TuneA), 5.);
    }
    #[test]
    #[ignore]
    fn bench_cpu() {
        use std::time::Instant;
        let sr = 48000.;
        let secs = 4.0_f32;
        let n = (sr * secs) as usize;
        let run_case = |name: &str, patch: Patch, notes: &[u8], fx: crate::fx::FxPatch| {
            let mut e = Engine::new(sr);
            let clock = crate::fx::Clock {
                tempo: 120.,
                beat: Some(0.),
            };
            e.set_fx(&fx, clock);
            for &note in notes {
                e.note_on(note, 0.8, 0);
            }
            let t0 = Instant::now();
            let mut sum = 0.0_f64;
            let mut bl = [0.0_f32; 128];
            let mut br = [0.0_f32; 128];
            let mut pos = 0;
            let off_at = n * 3 / 4;
            let mut sent_off = false;
            while pos < n {
                if !sent_off && pos >= off_at {
                    for &note in notes {
                        e.note_off(note, 0);
                    }
                    sent_off = true;
                }
                let chunk = (n - pos).min(128);
                e.process_block(&patch, &mut bl[..chunk], &mut br[..chunk]);
                for i in 0..chunk {
                    sum += (bl[i] + br[i]) as f64;
                }
                pos += chunk;
            }
            let dt = t0.elapsed().as_secs_f64();
            let ms = dt * 1000.;
            let cpu = dt / secs as f64 * 100.0;
            let rt = secs as f64 / dt;
            eprintln!("{name:28} {ms:7.2} ms for {secs:.0}s  ({cpu:5.2}% of 1 core, {rt:6.1}x realtime)  chk={sum:.3}");
        };
        let empty = crate::fx::FxPatch::default();
        // Diode, Phaser, Chorus, Delay, Reverb
        let all_fx = crate::fx::FxPatch {
            slots: [1, 5, 2, 3, 4],
            ..Default::default()
        };
        run_case("idle (0 voices)", Patch::default(), &[], empty);
        run_case(
            "default 6-voice chord",
            Patch::default(),
            &[48, 55, 60, 64, 67, 71],
            empty,
        );
        run_case(
            "default 12-voice chord",
            Patch::default(),
            &[48, 50, 52, 55, 57, 60, 62, 64, 67, 69, 71, 72],
            empty,
        );
        let mut bow = Patch::default();
        bow.set(Exciter, 1.); // Bow
        bow.set(MaterialA, 0.); // String
        bow.set(MaterialB, 1.); // Tube
        run_case(
            "bow+waveguide 6-voice",
            bow,
            &[48, 55, 60, 64, 67, 71],
            empty,
        );
        run_case(
            "default 6v + all 5 FX",
            Patch::default(),
            &[48, 55, 60, 64, 67, 71],
            all_fx,
        );
        // Per-FX breakdown on 4s of audio:
        for (fx_idx, name) in [
            (0, "FX: Diode"),
            (4, "FX: Phaser"),
            (1, "FX: Chorus"),
            (2, "FX: Delay"),
            (3, "FX: Reverb"),
        ] {
            let mut single = crate::fx::FxPatch::default();
            single.slots[0] = (fx_idx + 1) as u8;
            let mut chain = crate::fx::Chain::new(sr);
            let (s, order) = single.chain_settings();
            let clock = crate::fx::Clock {
                tempo: 120.,
                beat: Some(0.),
            };
            chain.settle(&s, &clock);
            let t0 = Instant::now();
            let mut acc = 0.0_f64;
            for i in 0..n {
                let x = (i as f32 * 0.01).sin() * 0.3;
                let y = chain.process([x, -x], &order, &clock);
                acc += (y[0] + y[1]) as f64;
            }
            let ms = t0.elapsed().as_secs_f64() * 1000.;
            eprintln!(
                "{name:28} {ms:7.2} ms for {secs:.0}s  ({:5.2}% of 1 core)  chk={acc:.2}",
                ms / (secs as f64 * 10.)
            );
        }
        // Per-component breakdown on 1 voice x 6 (default preset):
        {
            let p = Patch::default();
            let mut v = Voice::new(1337);
            v.trigger(60, 0.8, 0, 1);
            let c = FrameCache::new(sr);
            let scale = Scale::EMPTY;
            let t0 = Instant::now();
            let mut acc = 0.0_f64;
            for _ in 0..n {
                let (l, r) = v.tick(&p, &c, 0.3, -0.2, 0., &scale);
                acc += (l + r) as f64;
            }
            let ms = t0.elapsed().as_secs_f64() * 1000.;
            eprintln!(
                "1 voice default (x6={:6.1}ms) {ms:7.2} ms  chk={acc:.3}",
                ms * 6.
            );
        }
        {
            let mut ex = Excitation::new(1337);
            ex.trigger();
            let t0 = Instant::now();
            let mut acc = 0.0_f64;
            for _ in 0..n {
                let (x, _) = ex.tick(
                    5, 0.18, 261.63, 0.67, 0.24, 0.18, 0.4, 12., 2., 1.8, 0.12, 1., 1., 1., 0.4, sr,
                );
                acc += x as f64;
            }
            let ms = t0.elapsed().as_secs_f64() * 1000.;
            eprintln!(
                "1 excitation Grains (x6)     {ms:7.2} ms (x6={:6.1}ms)  chk={acc:.3}",
                ms * 6.
            );
        }
        {
            let mut sp = crate::space::Space::new(sr);
            let t0 = Instant::now();
            let mut acc = 0.0_f64;
            for i in 0..n {
                let x = if i == 0 { 1. } else { 0. };
                let (l, r) = sp.tick(x, -x, 0.64);
                acc += (l + r) as f64;
            }
            let ms = t0.elapsed().as_secs_f64() * 1000.;
            eprintln!("Space reverb alone           {ms:7.2} ms  chk={acc:.3}");
        }
    }
    #[test]
    #[ignore]
    fn fingerprint() {
        let path = std::path::Path::new("/tmp/bird-baseline-fingerprint.bin");
        let sr = 48000.;
        let mut out: Vec<f32> = Vec::new();
        // Cover several diverse presets + Bow/Blow/Reed + FX chain.
        let presets: &[usize] = &[0, 1, 2, 5, 8, 12, 16, 20];
        for &idx in presets {
            let mut e = Engine::new(sr);
            let p = crate::controls::preset(idx);
            e.note_on(48, 0.85, 0);
            e.note_on(60, 0.65, 0);
            e.note_on(67, 0.9, 0);
            for i in 0..12000 {
                if i == 8000 {
                    e.note_off(60, 0);
                }
                let (l, r) = e.tick(&p);
                out.push(l);
                out.push(r);
            }
        }
        // Also test with FX active.
        {
            let mut e = Engine::new(sr);
            let fx = crate::fx::FxPatch {
                slots: [1, 5, 2, 3, 4],
                ..Default::default()
            };
            e.set_fx(
                &fx,
                crate::fx::Clock {
                    tempo: 120.,
                    beat: Some(0.),
                },
            );
            let p = crate::controls::preset(0);
            e.note_on(60, 0.8, 0);
            for _ in 0..8000 {
                let (l, r) = e.tick(&p);
                out.push(l);
                out.push(r);
            }
        }
        let bytes: Vec<u8> = out.iter().flat_map(|f| f.to_le_bytes()).collect();
        if std::env::var("BIRD_RECORD_FP").is_ok() {
            std::fs::write(path, &bytes).unwrap();
            eprintln!("Recorded {} samples to {}", out.len(), path.display());
        } else {
            let ref_bytes = std::fs::read(path).expect("run with BIRD_RECORD_FP=1 first");
            assert_eq!(ref_bytes.len(), bytes.len());
            let mut max_diff = 0.0_f32;
            let mut rms_diff = 0.0_f64;
            let mut exact = 0usize;
            for (a, b) in ref_bytes.chunks_exact(4).zip(out.iter()) {
                let ra = f32::from_le_bytes(a.try_into().unwrap());
                let d = (ra - *b).abs();
                if d == 0. {
                    exact += 1;
                }
                max_diff = max_diff.max(d);
                rms_diff += (d as f64) * (d as f64);
            }
            rms_diff = (rms_diff / out.len() as f64).sqrt();
            let db = if max_diff > 0. {
                20. * max_diff.log10()
            } else {
                -200.
            };
            eprintln!("Fingerprint: {exact}/{} exact, max_diff={max_diff:.3e} ({db:.1} dB), rms_diff={rms_diff:.3e}", out.len());
            assert!(
                max_diff < 1e-4 && rms_diff < 1e-5,
                "Output drifted! max_diff={max_diff} ({db:.1} dB), rms={rms_diff}"
            );
            // Also verify process_block matches tick bit-for-bit!
            let mut e1 = Engine::new(sr);
            let mut e2 = Engine::new(sr);
            let p = crate::controls::preset(0);
            for &note in &[48, 60, 67] {
                e1.note_on(note, 0.8, 0);
                e2.note_on(note, 0.8, 0);
            }
            let mut bl = [0.0_f32; 256];
            let mut br = [0.0_f32; 256];
            e2.process_block(&p, &mut bl, &mut br);
            for i in 0..256 {
                let (l, r) = e1.tick(&p);
                assert!(
                    (l - bl[i]).abs() <= 1e-7 && (r - br[i]).abs() <= 1e-7,
                    "block vs tick mismatch at {i}: ({l},{r}) vs ({},{})",
                    bl[i],
                    br[i]
                );
            }
        }
    }
}
