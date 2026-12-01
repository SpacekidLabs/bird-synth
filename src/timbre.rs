//! Modal bodies, continuous/particle exciters, and a moving formant filter.
//! Mode families are artistic spectra, not measurements of specific objects.
use crate::dsp::{Guide, DAMPER_HIGHS};
use crate::tuning::Snap;
use std::f32::consts::{PI, TAU};

const MODES: usize = 12;
/// Level of each exciter alone next to GRAINS, averaged over all bodies
/// (measured at the default Energy). DUST is raised less than measured, so that
/// its sparse impulses stay inside the waveguides' limits.
const EXCITER_LEVEL: [f32; 8] = [0.052, 0.037, 0.4, 0.05, 1.41, 1., 0.2, 2.8];
/// Output gain that brings a waveguide to the level of a modal body.
const GUIDE_GAIN: [f32; 2] = [0.14, 0.15];
const RATIOS: [[f32; MODES]; 6] = [
    [1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12.],
    [1., 3., 5., 7., 9., 11., 13., 15., 17., 19., 21., 23.],
    [
        1., 1.47, 2.09, 2.56, 3.20, 4.07, 5.21, 6.80, 8.30, 10.2, 13.1, 16.7,
    ],
    [
        1., 1.59, 2.14, 2.30, 2.65, 2.92, 3.16, 3.50, 3.60, 3.89, 4.06, 4.23,
    ],
    [
        1., 2.00, 2.41, 3.02, 4.17, 5.43, 6.80, 8.93, 10.7, 13.3, 16.1, 19.5,
    ],
    [
        1., 1.414, 1.732, 2.236, 2.828, 3.317, 4.123, 5.099, 6.403, 8.062, 10.05, 12.04,
    ],
];
/// The partials of a model as ratio and strength, for drawing: the gains of the
/// modal bank at middle pitch, before decay. Waveguides are drawn the same way.
pub(crate) fn partials(
    model: usize,
    structure: f32,
    scan: f32,
    position: f32,
    damping: f32,
) -> [(f32, f32); MODES] {
    // The waveguides have no structure and no scan.
    let guide = model < 2;
    std::array::from_fn(|i| {
        let harmonic = (i + 1) as f32;
        let ratio = if i == 0 {
            1.
        } else if guide {
            RATIOS[model][i]
        } else {
            harmonic + (RATIOS[model][i] - harmonic) * structure
        };
        let gain = if i == 0 { 0.42 } else { 0.22 } * strength(i, scan, position, damping, guide);
        (ratio, gain)
    })
}
/// How strongly a mode sounds next to the fundamental.
fn strength(i: usize, scan: f32, position: f32, damping: f32, guide: bool) -> f32 {
    if i == 0 {
        return 1.;
    }
    let focus = i as f32 / (MODES - 1) as f32 - scan;
    let scan_gain = if guide {
        1.
    } else {
        0.14 + 0.86 * (-focus * focus * 14.).exp()
    };
    let strike = 0.2 + 0.8 * ((i + 1) as f32 * PI * position).sin().abs();
    let rolloff = (1. + i as f32 * (0.08 + damping * 0.22)).recip();
    scan_gain * strike * rolloff
}
#[derive(Clone, Copy, Default)]
struct Mode {
    re: f32,
    im: f32,
    cr: f32,
    ci: f32,
    gain: f32,
    target_cr: f32,
    target_ci: f32,
    target_gain: f32,
}
struct ModalBank {
    modes: [Mode; MODES],
    counter: u32,
    initialized: bool,
}
impl ModalBank {
    fn new() -> Self {
        Self {
            modes: [Mode::default(); MODES],
            counter: 0,
            initialized: false,
        }
    }
    fn reset(&mut self) {
        *self = Self::new();
    }
    fn tick(
        &mut self,
        input: f32,
        freq: f32,
        decay: f32,
        damping: f32,
        damper: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        model: usize,
        sr: f32,
    ) -> f32 {
        if self.counter == 0 {
            for (i, mode) in self.modes.iter_mut().enumerate() {
                // The fundamental is always 1:1. Structure moves only the upper modes.
                let harmonic = (i + 1) as f32;
                let ratio = if i == 0 {
                    1.
                } else {
                    harmonic + (RATIOS[model][i] - harmonic) * structure
                };
                let hz = match snap {
                    Some(snap) if i > 0 => freq * ratio * snap.factor(ratio),
                    _ => freq * ratio,
                };
                let omega = TAU * hz.min(sr * 0.45) / sr;
                let life = (decay / (1. + damping * (ratio - 1.) * 1.7)).max(0.025);
                let radius = (-6.907755 / (life * sr)).exp().min(0.99999);
                let (sin, cos) = omega.sin_cos();
                let damped = if damper > 0. {
                    let rate = damper * (1. + DAMPER_HIGHS * (ratio - 1.));
                    radius * (-6.907755 * rate / sr).exp()
                } else {
                    radius
                };
                mode.target_cr = damped * cos;
                mode.target_ci = damped * sin;
                let focus = i as f32 / (MODES - 1) as f32 - scan;
                let scan_gain = 0.14 + 0.86 * (-focus * focus * 14.).exp();
                let strike = 0.2 + 0.8 * ((i + 1) as f32 * PI * position).sin().abs();
                let rolloff = (1. + i as f32 * (0.08 + damping * 0.22)).recip();
                let nyquist = (1. - ((hz / sr - 0.35) / 0.1).clamp(0., 1.)).max(0.);
                mode.target_gain = if i == 0 {
                    0.42
                } else {
                    0.22 * scan_gain * strike * rolloff
                } * nyquist
                    * ((1. - radius) * sr / 48000.).sqrt()
                    * 1.5;
                if !self.initialized {
                    mode.cr = mode.target_cr;
                    mode.ci = mode.target_ci;
                    mode.gain = mode.target_gain;
                }
            }
            self.initialized = true;
        }
        self.counter = (self.counter + 1) % 32;
        let mut sum = 0.;
        for mode in &mut self.modes {
            // Interpolating complex poles stays inside the unit disk and avoids
            // coefficient jumps while spectral structure is being modulated.
            mode.cr += (mode.target_cr - mode.cr) * 0.035;
            mode.ci += (mode.target_ci - mode.ci) * 0.035;
            mode.gain += (mode.target_gain - mode.gain) * 0.035;
            let re = mode.re * mode.cr - mode.im * mode.ci + input * mode.gain;
            let im = mode.re * mode.ci + mode.im * mode.cr;
            // Limit complex amplitude radially instead of clipping the waveform.
            let energy = re * re + im * im;
            let gain = if energy > 4. { 2. / energy.sqrt() } else { 1. };
            mode.im = im * gain;
            mode.re = re * gain;
            sum += mode.im;
        }
        sum * 0.45
    }
}
/// The resonators of one model, and of the next one it can morph into.
struct Resonators {
    guide: Guide,
    banks: [ModalBank; 2],
    model: usize,
}
impl Resonators {
    fn new() -> Self {
        Self {
            guide: Guide::new(),
            banks: [ModalBank::new(), ModalBank::new()],
            model: 0,
        }
    }
    fn reset(&mut self) {
        self.guide.reset();
        for b in &mut self.banks {
            b.reset();
        }
    }
    /// The raw output, and the same at matched levels.
    fn tick(
        &mut self,
        input: f32,
        freq: f32,
        decay: f32,
        damp: f32,
        disp: f32,
        damper: f32,
        morph: f32,
        structure: f32,
        scan: f32,
        position: f32,
        snap: Option<Snap>,
        sr: f32,
    ) -> [f32; 2] {
        let chosen = [self.model, (self.model + 1) % 6];
        let mut outputs = [0.; 2];
        let mut gains = [1.; 2];
        for slot in 0..2 {
            // A zero morph skips the second body; its state resumes from silence.
            if slot == 1 && morph < 0.00001 {
                continue;
            }
            outputs[slot] = if chosen[slot] < 2 {
                // Only String -> Tube has two guide models. Its alternate tube
                // is an odd-mode bank so no delay state is ticked twice.
                if slot == 1 && chosen[0] == 0 {
                    self.banks[slot].tick(
                        input, freq, decay, damp, damper, structure, scan, position, snap, 1, sr,
                    )
                } else {
                    gains[slot] = GUIDE_GAIN[chosen[slot]];
                    self.guide.tick(
                        input,
                        freq,
                        decay,
                        damp,
                        disp,
                        damper,
                        chosen[slot] as u8,
                        sr,
                    )
                }
            } else {
                self.banks[slot].tick(
                    input,
                    freq,
                    decay,
                    damp,
                    damper,
                    structure,
                    scan,
                    position,
                    snap,
                    chosen[slot],
                    sr,
                )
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
    /// Raw output, which drives the coupling and the bow and reed.
    pub output: f32,
}
impl Body {
    pub fn new() -> Self {
        Self {
            sets: [Resonators::new(), Resonators::new()],
            current: 0,
            started: false,
            fade: 0.,
            output: 0.,
        }
    }
    pub fn reset(&mut self) {
        for set in &mut self.sets {
            set.reset();
        }
        self.started = false;
        self.fade = 0.;
        self.output = 0.;
    }
    pub fn tick(
        &mut self,
        input: f32,
        freq: f32,
        decay: f32,
        damp: f32,
        disp: f32,
        damper: f32,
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
        let mut run = |set: usize| {
            self.sets[set].tick(
                input, freq, decay, damp, disp, damper, morph, structure, scan, position, snap, sr,
            )
        };
        let mut output = run(self.current);
        if self.fade > 0. {
            let old = run(1 - self.current);
            for (new, old) in output.iter_mut().zip(old) {
                *new += (old - *new) * self.fade;
            }
            self.fade -= (MODEL_FADE * sr).recip();
        }
        self.output = output[0].clamp(-16., 16.);
        output[1].clamp(-16., 16.)
    }
}
#[derive(Clone, Copy, Default)]
struct Grain {
    phase: f32,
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
        body: f32,
        swell: f32,
        contact: f32,
        edge: f32,
        sr: f32,
    ) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        let (next, level) = ((mode + 1) % 8, EXCITER_LEVEL);
        let gain = ((1. - morph) * level[mode.min(7)])
            .hypot(morph * level[next])
            .recip();
        // Bow and reed listen to the body at their own level.
        let body = body / gain;
        let random = self.rng as f32 / u32::MAX as f32;
        let noise = random * 2. - 1.;
        self.noise_lp += (0.03 + brightness * 0.9) * (noise - self.noise_lp);
        self.phase = (self.phase + frequency / sr).fract();
        self.fm_phase = (self.fm_phase + frequency * ratio / sr).fract();
        let pulse = if self.phase < position {
            1. - position
        } else {
            -position
        };
        let raw = self.noise_lp * (1. - texture * 0.55) + pulse * texture * 0.55;
        let fm = (TAU * self.phase + (TAU * self.fm_phase).sin() * index).sin();
        self.clock += density / sr;
        if self.clock >= 1. {
            self.clock -= 1.;
            let ratios = [1., 2., 3., 4., 5., 7., 9., 11.];
            self.grains[self.grain_index] = Grain {
                phase: 0.,
                age: 0.,
                step: (sr * (0.008 + texture * 0.12)).recip(),
                ratio: ratios[((self.rng >> 8) as usize) % 8],
                noise: random,
            };
            self.grain_index = (self.grain_index + 1) % 8;
        }
        let mut grains = 0.;
        for grain in &mut self.grains {
            if grain.step == 0. || grain.age >= 1. {
                continue;
            }
            grain.phase =
                (grain.phase + frequency * grain.ratio.min(sr * 0.4 / frequency) / sr).fract();
            let window = 4. * grain.age * (1. - grain.age);
            grains += ((TAU * grain.phase).sin() * (0.75 - texture * 0.65)
                + self.noise_lp * (0.25 + texture * 0.65))
                * window
                * window
                * (0.5 + grain.noise * 0.5);
            grain.age += grain.step;
        }
        let particle = if random < density * 2. / sr {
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
            (raw * 0.025 + (0.12 - body * 0.7).tanh() * 0.07) * env * swell,
            (self.noise_lp * 0.075 + (TAU * self.phase).sin() * 0.009) * env * swell,
            (if self.burst > 0.985 {
                0.9 * self.strike / contact
            } else {
                raw * burst * 0.12
            }) + particle * energy * env,
            fm * 0.085 * sustained,
            grains * 2.4 * sustained,
            (particle * 8. + self.noise_lp * texture * 0.06) * sustained,
            ((TAU * self.phase).sin() + 0.35 * edge * (TAU * self.phase * 3.).sin() - body * 0.1)
                .tanh()
                * 0.09
                * env
                * swell,
        ];
        self.burst *= (-1. / (sr * (0.002 + position * 0.022) * contact)).exp();
        let dry = sources[mode.min(7)] * (1. - morph) + sources[next] * morph;
        // Two evaluation points soften folding transients; this is not a claim
        // of a fully band-limited nonlinear exciter.
        let drive = 1. + fold * 22.;
        let shape = |x: f32| x * (1. - fold) + (x * drive).sin() * fold * 0.16;
        let out = (shape((self.previous + dry) * 0.5) + shape(dry)) * 0.5;
        self.previous = dry;
        out * gain
    }
}
#[derive(Clone, Copy, Default)]
struct Band {
    low: f32,
    band: f32,
}
pub(crate) struct Formants {
    bands: [[Band; 3]; 2],
}
impl Formants {
    pub fn new() -> Self {
        Self {
            bands: [[Band::default(); 3]; 2],
        }
    }
    pub fn reset(&mut self) {
        *self = Self::new();
    }
    pub fn tick(&mut self, l: f32, r: f32, position: f32, mix: f32, sr: f32) -> (f32, f32) {
        // Morph through five vowel-like filter configurations, with stable TPT
        // state-variable sections. This layer changes spectral emphasis only.
        const VOWELS: [[f32; 3]; 5] = [
            [800., 1150., 2800.],
            [400., 1700., 2600.],
            [300., 2200., 3000.],
            [500., 850., 2400.],
            [350., 600., 2200.],
        ];
        let x = position.clamp(0., 1.) * 4.;
        let i = x.floor() as usize;
        let j = (i + 1).min(4);
        let f = x - i as f32;
        let coeffs: [f32; 3] = std::array::from_fn(|b| {
            (PI * (VOWELS[i][b] * (1. - f) + VOWELS[j][b] * f).min(sr * 0.35) / sr).tan()
        });
        let mut out = [0.; 2];
        for (ch, input) in [l, r].into_iter().enumerate() {
            let mut sum = 0.;
            for (b, state) in self.bands[ch].iter_mut().enumerate() {
                let g = coeffs[b];
                let k = 0.22 + b as f32 * 0.04;
                let v1 = (state.band + g * (input - state.low)) / (1. + g * (g + k));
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
    #[test]
    fn modal_families_have_distinct_inharmonic_modes() {
        let mut plate = ModalBank::new();
        let mut membrane = ModalBank::new();
        let mut a = Vec::new();
        let mut b = Vec::new();
        for i in 0..24000 {
            let input = if i == 0 { 1. } else { 0. };
            a.push(plate.tick(input, 220., 3., 0.1, 0., 1., 0.3, 0.24, None, 2, 48000.));
            b.push(membrane.tick(input, 220., 3., 0.1, 0., 1., 0.3, 0.24, None, 3, 48000.));
        }
        let plate_at_plate = spectral_power(&a, 220. * 1.47);
        let membrane_at_plate = spectral_power(&b, 220. * 1.47);
        let membrane_at_membrane = spectral_power(&b, 220. * 1.59);
        let plate_at_membrane = spectral_power(&a, 220. * 1.59);
        assert!(plate_at_plate > membrane_at_plate * 10.);
        assert!(membrane_at_membrane > plate_at_membrane * 10.);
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
                            input, 110., 3., 0.3, 0., 0., model, morph, 0.5, 0.3, 0.3, None, 48000.,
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
                input, 110., 3., 0.3, 0., 0., model, 0., 0.5, 0.3, 0.3, None, 48000.,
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
            low.push(a.tick(input, 220., 3., 0.1, 0., 1., 0., 0.24, None, 4, 48000.));
            high.push(b.tick(input, 220., 3., 0.1, 0., 1., 1., 0.24, None, 4, 48000.));
        }
        let fundamental_ratio = spectral_power(&low, 220.) / spectral_power(&high, 220.);
        assert!((0.95..1.05).contains(&fundamental_ratio));
        assert!(spectral_power(&high, 220. * 16.1) > spectral_power(&low, 220. * 16.1) * 8.);
    }
}
