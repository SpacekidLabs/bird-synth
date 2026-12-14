//! Musical random patches, with lockable sections.
use crate::controls::{Control, Control::*, Patch, DESTS, ROUTES, SOURCES};

/// The sections a lock keeps, as the Advanced page groups them: the Exciter panel, the two bodies
/// with Coupling, the LFOs with the mod routes, and the Output panel.
pub const SECTION_NAMES: [&str; 4] = ["EXCITER", "BODIES", "MODULATION", "OUTPUT"];
const EXCITER: [Control; 11] = [
    Exciter,
    Brightness,
    Position,
    Force,
    Texture,
    ExciterMorph,
    Energy,
    Density,
    FmRatio,
    FmIndex,
    Fold,
];
const BODIES: [Control; 20] = [
    MaterialA,
    MaterialB,
    TuneA,
    DecayA,
    DampingA,
    DispersionA,
    TuneB,
    DecayB,
    DampingB,
    DispersionB,
    Coupling,
    Balance,
    MorphA,
    MorphB,
    Structure,
    Scan,
    Topology,
    Ring,
    Motion,
    MotionRate,
];
const MODULATION: [Control; 4] = [LfoRate, LfoShape, Lfo2Rate, Lfo2Shape];
const OUTPUT: [Control; 9] = [
    Attack,
    Release,
    TimbreDecay,
    Cutoff,
    Space,
    Size,
    Width,
    Formant,
    FormantMix,
];
const FM_RATIOS: [f32; 8] = [0.5, 1., 1.5, 2., 3., 4., 5., 7.];
/// Body B against A, in semitones.
const INTERVALS: [f32; 8] = [0., 0., 0., 12., 7., -12., 5., 19.];
/// Pitch is never a random destination.
const FIRST_DEST: usize = 1;

/// The controls of a section. Output gain and the scale snap belong to none.
pub fn section(index: usize) -> Vec<Control> {
    match index {
        0 => EXCITER.to_vec(),
        1 => BODIES.to_vec(),
        2 => MODULATION.into_iter().chain(ROUTES.concat()).collect(),
        _ => OUTPUT.to_vec(),
    }
}

pub struct Dice {
    rng: u64,
}
impl Dice {
    pub fn new(seed: u64) -> Self {
        Self { rng: seed | 1 }
    }
    fn unit(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1 << 24) as f32
    }
    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
    /// Even over ratios, for times and rates.
    fn scaled(&mut self, low: f32, high: f32) -> f32 {
        low * (high / low).powf(self.unit())
    }
    fn pick(&mut self, count: usize) -> usize {
        ((self.unit() * count as f32) as usize).min(count - 1)
    }
    /// Zero, or with probability `p` something in the range.
    fn sometimes(&mut self, p: f32, low: f32, high: f32) -> f32 {
        if self.chance(p) {
            self.between(low, high)
        } else {
            0.
        }
    }
    pub fn roll(&mut self, patch: &Patch, locked: [bool; 4]) -> Patch {
        let mut p = *patch;
        // Everything is rolled, so a lock doesn't change what the others get; then each
        // unlocked section takes its rolled values.
        let mut rolled = *patch;
        self.exciter(&mut rolled);
        self.bodies(&mut rolled);
        self.motion(&mut rolled);
        self.output(&mut rolled);
        for s in 0..SECTION_NAMES.len() {
            if !locked[s] {
                for c in section(s) {
                    p.set(c, rolled.get(c));
                }
            }
        }
        p
    }
    fn exciter(&mut self, p: &mut Patch) {
        let kind = self.pick(8);
        p.set(Exciter, kind as f32);
        p.set(Brightness, self.between(0.3, 0.95));
        p.set(Position, self.between(0.08, 0.6));
        p.set(Force, self.between(0.55, 0.95));
        p.set(Texture, self.between(0., 0.6));
        p.set(ExciterMorph, self.sometimes(0.4, 0.05, 0.5));
        let struck = [0, 3].contains(&kind) && self.chance(0.5);
        let energy = self.between(0.3, 0.8);
        p.set(Energy, if struck { 0. } else { energy });
        p.set(Density, self.scaled(4., 40.));
        p.set(FmRatio, FM_RATIOS[self.pick(FM_RATIOS.len())]);
        p.set(FmIndex, self.between(0.5, 5.));
        p.set(Fold, self.sometimes(0.5, 0.05, 0.5));
    }
    fn bodies(&mut self, p: &mut Patch) {
        p.set(MaterialA, self.pick(6) as f32);
        p.set(MaterialB, self.pick(6) as f32);
        p.set(TuneA, 0.);
        p.set(TuneB, INTERVALS[self.pick(INTERVALS.len())]);
        for c in [DecayA, DecayB] {
            p.set(c, self.scaled(0.8, 10.));
        }
        for c in [DampingA, DampingB] {
            p.set(c, self.between(0.05, 0.65));
        }
        for c in [DispersionA, DispersionB] {
            p.set(c, self.between(0., 0.5));
        }
        p.set(Coupling, self.between(0., 0.6));
        p.set(Balance, self.between(0.25, 0.75));
        for c in [MorphA, MorphB] {
            p.set(c, self.sometimes(0.6, 0., 0.5));
        }
        p.set(Structure, self.between(0.2, 1.));
        p.set(Scan, self.between(0.1, 0.75));
        let topology = [0., 0., 0., 0., 0., 0., 0., 1., 1., 2.];
        p.set(Topology, topology[self.pick(topology.len())]);
    }
    fn motion(&mut self, p: &mut Patch) {
        let fast = self.chance(0.75);
        let quick = self.scaled(0.001, 0.02);
        let slow = self.scaled(0.05, 0.5);
        p.set(Attack, if fast { quick } else { slow });
        p.set(Release, self.scaled(0.3, 5.));
        p.set(LfoRate, self.scaled(0.1, 6.));
        p.set(Lfo2Rate, self.scaled(0.06, 4.));
        for c in [LfoShape, Lfo2Shape] {
            p.set(c, self.pick(3) as f32);
        }
        p.set(Motion, self.sometimes(0.7, 0.1, 0.8));
        p.set(MotionRate, self.scaled(0.05, 2.));
        p.set(TimbreDecay, self.scaled(0.3, 6.));
        for route in ROUTES {
            let amount = self.sometimes(0.5, 0.1, 0.5);
            let sign = if self.chance(0.75) { 1. } else { -1. };
            p.set(route[0], self.pick(SOURCES.len()) as f32);
            let dest = FIRST_DEST + self.pick(DESTS.len() - FIRST_DEST);
            p.set(route[1], dest as f32);
            p.set(route[2], amount * sign);
        }
    }
    fn output(&mut self, p: &mut Patch) {
        p.set(Cutoff, self.between(0.6, 1.));
        p.set(Space, self.between(0., 0.6));
        p.set(Size, self.between(0.2, 0.9));
        p.set(Width, self.between(0.3, 1.));
        p.set(Ring, self.sometimes(0.35, 0.05, 0.5));
        p.set(Formant, self.unit());
        p.set(FormantMix, self.sometimes(0.3, 0.1, 0.7));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        controls::{preset, N, SPECS},
        dsp::Engine,
    };

    #[test]
    fn every_control_but_gain_and_tuning_is_in_one_section() {
        let mut seen = [0; N];
        for s in 0..4 {
            for c in section(s) {
                seen[c as usize] += 1;
            }
        }
        for i in 0..N {
            let expected = ![Gain as usize, ScaleSnap as usize].contains(&i) as i32;
            assert_eq!(seen[i], expected, "{}", SPECS[i].name);
        }
    }
    #[test]
    fn locked_sections_and_gain_never_change() {
        let mut dice = Dice::new(42);
        for locks in 0..16 {
            let locked = [0, 1, 2, 3].map(|s| locks & (1 << s) != 0);
            for i in 0..50 {
                let before = preset(i % crate::controls::PRESET_NAMES.len());
                let after = dice.roll(&before, locked);
                assert_eq!(after.get(Gain), before.get(Gain));
                for s in 0..4 {
                    let same = section(s).iter().all(|&c| after.get(c) == before.get(c));
                    assert_eq!(same, locked[s], "section {s}");
                }
            }
        }
    }
    #[test]
    fn most_rolls_are_playable() {
        const ROLLS: usize = 120;
        let mut dice = Dice::new(7);
        let mut playable = 0;
        for roll in 0..ROLLS {
            let p = dice.roll(&Patch::default(), [false; 4]);
            let good = [43, 67].into_iter().all(|note| {
                let mut e = Engine::new(48000.);
                e.note_on(note, 0.8, 0);
                let out: Vec<f32> = (0..48000).map(|_| e.tick(&p).0).collect();
                assert!(out.iter().all(|x| x.is_finite()));
                let loudest = out
                    .chunks(9600)
                    .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
                    .fold(0_f32, f32::max);
                let clipped = out.iter().filter(|x| x.abs() > 0.97).count();
                let good = loudest > 0.005 && clipped < out.len() / 50;
                if !good {
                    eprintln!("roll {roll}, note {note}: rms {loudest:.4}, clipped {clipped}");
                }
                good
            });
            playable += good as usize;
        }
        eprintln!("{playable} of {ROLLS} rolls are playable");
        assert!(playable * 10 >= ROLLS * 9, "{playable} of {ROLLS}");
    }
}
