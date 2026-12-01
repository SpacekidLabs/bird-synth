//! The front page's macros. They write ordinary parameters, starting from the
//! patch as it was when the drag began, so a drag there and back changes nothing.
use crate::controls::{Control, Control::*, Patch, MODEL_NAMES, SPECS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Macro {
    /// From a short hit to a held, fed body: energy, and both decays with it.
    Strike,
    /// One path through all bodies. B keeps its distance from A.
    Material,
    /// How much the sound changes by itself, and how fast.
    Movement,
}
pub const MACROS: [Macro; 3] = [Macro::Strike, Macro::Material, Macro::Movement];
const MODELS: f32 = MODEL_NAMES.len() as f32;
/// How many times longer the decays are at the held end.
const STRIKE_DECAY: f32 = 6.;
/// How many times faster the motion is at the restless end.
const MOVEMENT_RATE: f32 = 8.;

fn scale(p: &mut Patch, c: Control, base: &Patch, factor: f32) {
    let s = SPECS[c as usize];
    p.set(c, (base.get(c) * factor).clamp(s.min, s.max));
}
/// A body's place on the path through the models.
fn place(p: &Patch, model: Control, morph: Control) -> f32 {
    p.get(model).round() + p.get(morph)
}
fn set_place(p: &mut Patch, model: Control, morph: Control, place: f32) {
    let place = place.rem_euclid(MODELS);
    p.set(model, place.floor().min(MODELS - 1.));
    p.set(morph, place - place.floor().min(MODELS - 1.));
}
impl Macro {
    pub fn name(self) -> &'static str {
        match self {
            Macro::Strike => "Strike or sustain",
            Macro::Material => "Material",
            Macro::Movement => "Movement",
        }
    }
    pub fn ends(self) -> [&'static str; 2] {
        match self {
            Macro::Strike => ["short hit", "held"],
            Macro::Material => ["string", "crystal"],
            Macro::Movement => ["still", "restless"],
        }
    }
    /// Where the patch stands on the macro, 0 to 1.
    pub fn value(self, p: &Patch) -> f32 {
        match self {
            Macro::Strike => p.get(Energy),
            Macro::Material => (place(p, MaterialA, MorphA) / (MODELS - 1.)).min(1.),
            Macro::Movement => p.get(Motion),
        }
    }
    pub fn text(self, p: &Patch) -> String {
        match self {
            Macro::Material => {
                let model = p.get(MaterialA).round() as usize % MODEL_NAMES.len();
                let name = MODEL_NAMES[model];
                match (p.get(MorphA) * 100.).round() as u32 {
                    0 => name.into(),
                    // The next model, with the morph's share of it.
                    share => format!("{name}, {share}% {}", MODEL_NAMES[(model + 1) % 6]),
                }
            }
            _ => format!("{:.0}%", self.value(p) * 100.),
        }
    }
    /// Moves the patch to `value`, from `base`, the patch when the drag began.
    pub fn apply(self, base: &Patch, value: f32, p: &mut Patch) {
        let value = value.clamp(0., 1.);
        match self {
            Macro::Strike => {
                let factor = STRIKE_DECAY.powf(value - base.get(Energy));
                p.set(Energy, value);
                scale(p, DecayA, base, factor);
                scale(p, DecayB, base, factor);
            }
            Macro::Material => {
                let a = place(base, MaterialA, MorphA);
                let b = place(base, MaterialB, MorphB);
                // Crystal can lean towards String; the end of the path keeps that.
                let last = MODELS - 1.;
                let to = if value < 1. {
                    value * last
                } else {
                    a.max(last)
                };
                set_place(p, MaterialA, MorphA, to);
                set_place(p, MaterialB, MorphB, to + b - a);
            }
            Macro::Movement => {
                let factor = MOVEMENT_RATE.powf(value - base.get(Motion));
                p.set(Motion, value);
                scale(p, MotionRate, base, factor);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{preset, PRESET_NAMES};
    #[test]
    fn a_drag_there_and_back_changes_nothing() {
        for i in 0..PRESET_NAMES.len() {
            let base = preset(i);
            for m in MACROS {
                let mut p = base;
                for v in [0., 1., 0.3, m.value(&base)] {
                    m.apply(&base, v, &mut p);
                }
                for (n, (a, b)) in p.values.iter().zip(base.values).enumerate() {
                    assert!((a - b).abs() < 0.001, "{m:?}, patch {i}, control {n}");
                }
            }
        }
    }
    #[test]
    fn values_read_back_and_stay_in_range() {
        for i in 0..PRESET_NAMES.len() {
            let base = preset(i);
            for m in MACROS {
                for step in 0..=20 {
                    let v = step as f32 / 20.;
                    let mut p = base;
                    m.apply(&base, v, &mut p);
                    assert!((m.value(&p) - v).abs() < 0.001, "{m:?} {v}");
                    for (value, s) in p.values.iter().zip(SPECS) {
                        assert!((s.min..=s.max).contains(value), "{}", s.name);
                    }
                }
            }
        }
    }
    #[test]
    fn material_visits_every_body_and_keeps_the_distance_to_b() {
        let base = preset(0);
        let apart = |p: &Patch| {
            (place(p, MaterialB, MorphB) - place(p, MaterialA, MorphA)).rem_euclid(MODELS)
        };
        for model in 0..6 {
            let mut p = base;
            Macro::Material.apply(&base, model as f32 / 5., &mut p);
            let at = place(&p, MaterialA, MorphA);
            assert!((at - model as f32).abs() < 0.001, "{at}");
            assert!((apart(&p) - apart(&base)).abs() < 0.001);
        }
    }
    #[test]
    fn macros_leave_the_other_controls_alone() {
        let base = preset(0);
        for (m, own) in [
            (Macro::Strike, vec![Energy, DecayA, DecayB]),
            (Macro::Material, vec![MaterialA, MorphA, MaterialB, MorphB]),
            (Macro::Movement, vec![Motion, MotionRate]),
        ] {
            let mut p = base;
            m.apply(&base, 0.9, &mut p);
            for i in 0..p.values.len() {
                if !own.iter().any(|c| *c as usize == i) {
                    assert_eq!(p.values[i], base.values[i], "{m:?}");
                }
            }
        }
    }
}
