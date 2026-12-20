//! One parameter map shared by the native application, editor, and plugin.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
}
macro_rules! controls {
    ($( $id:ident, $name:literal, $min:expr, $max:expr, $default:expr, $unit:literal; )*) => {
        #[repr(usize)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Control { $( $id, )* Count }
        const IDENTS: [&str; Control::Count as usize] = [$(stringify!($id),)*];
        pub const SPECS: [Spec; Control::Count as usize] = [$(Spec { name: $name, min: $min, max: $max, default: $default, unit: $unit },)*];
    }
}
controls! {
    Exciter, "Exciter type", 0., 7., 5., "";
    MaterialA, "Resonator A model", 0., 5., 2., "";
    MaterialB, "Resonator B model", 0., 5., 4., "";
    Brightness, "Brightness", 0., 1., 0.67, "%";
    Position, "Excitation position", 0.02, 0.98, 0.24, "%";
    Force, "Excitation force", 0., 1., 0.72, "%";
    Texture, "Excitation texture", 0., 1., 0.18, "%";
    TuneA, "A tuning", -24., 24., 0., "st";
    DecayA, "A decay", 0.1, 12., 4.2, "s";
    DampingA, "A damping", 0., 1., 0.32, "%";
    DispersionA, "A dispersion", 0., 1., 0.16, "%";
    TuneB, "B tuning", -24., 24., 0., "st";
    DecayB, "B decay", 0.1, 12., 6.8, "s";
    DampingB, "B damping", 0., 1., 0.46, "%";
    DispersionB, "B dispersion", 0., 1., 0.28, "%";
    Coupling, "Resonator coupling", 0., 1., 0.24, "%";
    Balance, "Resonator balance", 0., 1., 0.42, "%";
    Cutoff, "Filter cutoff", 0., 1., 0.79, "%";
    Space, "Space mix", 0., 1., 0.32, "%";
    Size, "Space size", 0., 1., 0.64, "%";
    Width, "Stereo width", 0., 1., 0.74, "%";
    Gain, "Output gain", -48., 0., -15., "dB";
    Attack, "Envelope attack", 0.001, 2., 0.004, "s";
    Release, "Envelope release", 0.03, 8., 2.4, "s";
    LfoRate, "LFO rate", 0.05, 12., 0.28, "Hz";
    LfoShape, "LFO shape", 0., 2., 0., "";
    Route1Source, "Mod 1 source", 0., 8., 0., "";
    Route1Dest, "Mod 1 destination", 0., 14., 4., "";
    Route1Amount, "Mod 1 amount", -1., 1., 0.18, "%";
    Route2Source, "Mod 2 source", 0., 8., 1., "";
    Route2Dest, "Mod 2 destination", 0., 14., 1., "";
    Route2Amount, "Mod 2 amount", -1., 1., 0.32, "%";
    Route3Source, "Mod 3 source", 0., 8., 2., "";
    Route3Dest, "Mod 3 destination", 0., 14., 3., "";
    Route3Amount, "Mod 3 amount", -1., 1., 0.14, "%";
    Route4Source, "Mod 4 source", 0., 8., 3., "";
    Route4Dest, "Mod 4 destination", 0., 14., 2., "";
    Route4Amount, "Mod 4 amount", -1., 1., 0., "%";
    ExciterMorph, "Exciter morph", 0., 1., 0.18, "%";
    Energy, "Sustained energy", 0., 1., 0.4, "%";
    Density, "Particle density", 0.5, 80., 12., "Hz";
    FmRatio, "FM ratio", 0.25, 8., 2., "x";
    FmIndex, "FM index", 0., 8., 1.8, "";
    Fold, "Wavefolder", 0., 1., 0.12, "%";
    MorphA, "A body morph", 0., 1., 0.12, "%";
    MorphB, "B body morph", 0., 1., 0.18, "%";
    Structure, "Modal structure", 0., 1., 0.68, "%";
    Scan, "Spectral scan", 0., 1., 0.35, "%";
    Motion, "Timbre motion", 0., 1., 0.55, "%";
    MotionRate, "Motion rate", 0.02, 5., 0.37, "Hz";
    Lfo2Rate, "LFO 2 rate", 0.03, 20., 0.71, "Hz";
    Lfo2Shape, "LFO 2 shape", 0., 2., 1., "";
    TimbreDecay, "Timbre envelope decay", 0.02, 12., 2.8, "s";
    Ring, "Cross ring modulation", 0., 1., 0.12, "%";
    Topology, "Signal topology", 0., 2., 0., "";
    Formant, "Formant position", 0., 1., 0.32, "%";
    FormantMix, "Formant mix", 0., 1., 0., "%";
    Route5Source, "Mod 5 source", 0., 8., 4., "";
    Route5Dest, "Mod 5 destination", 0., 14., 6., "";
    Route5Amount, "Mod 5 amount", -1., 1., 0.36, "%";
    Route6Source, "Mod 6 source", 0., 8., 5., "";
    Route6Dest, "Mod 6 destination", 0., 14., 9., "";
    Route6Amount, "Mod 6 amount", -1., 1., 0.25, "%";
    Route7Source, "Mod 7 source", 0., 8., 6., "";
    Route7Dest, "Mod 7 destination", 0., 14., 10., "";
    Route7Amount, "Mod 7 amount", -1., 1., 0.35, "%";
    Route8Source, "Mod 8 source", 0., 8., 8., "";
    Route8Dest, "Mod 8 destination", 0., 14., 13., "";
    Route8Amount, "Mod 8 amount", -1., 1., 0.3, "%";
    ScaleSnap, "MTS-ESP partial snap", 0., 1., 0., "%";
}
pub const N: usize = Control::Count as usize;
/// The stable parameter ID, as generate-params.py writes it: `FmRatio` is `fm_ratio`.
pub fn param_id(index: usize) -> String {
    let mut id = String::new();
    for c in IDENTS[index].chars() {
        if c.is_ascii_uppercase() && !id.is_empty() {
            id.push('_');
        }
        id.push(c.to_ascii_lowercase());
    }
    id
}
pub const SOURCES: [&str; 9] = [
    "LFO 1",
    "VELOCITY",
    "ENVELOPE",
    "MOD WHEEL",
    "LFO 2",
    "RANDOM",
    "TIMBRE ENV",
    "KEY TRACK",
    "PRESSURE",
];
pub const DESTS: [&str; 15] = [
    "A · TUNING",
    "BRIGHTNESS",
    "COUPLING",
    "B · DAMPING",
    "FILTER",
    "POSITION",
    "SPECTRAL SCAN",
    "STRUCTURE",
    "WAVEFOLD",
    "EXCITER MORPH",
    "FM INDEX",
    "BODY MORPH",
    "RING MOD",
    "ENERGY",
    "FORMANT",
];
pub const MODEL_NAMES: [&str; 6] = ["String", "Tube", "Plate", "Membrane", "Bell", "Crystal"];
pub const EXCITER_NAMES: [&str; 8] = [
    "PLUCK", "BOW", "BLOW", "HIT", "FM", "GRAINS", "DUST", "REED",
];
pub const SHAPE_NAMES: [&str; 3] = ["SINE", "TRIANGLE", "SQUARE"];
pub const TOPOLOGY_NAMES: [&str; 3] = ["PARALLEL", "SERIAL", "FEEDBACK"];
pub const ROUTES: [[Control; 3]; 8] = [
    [
        Control::Route1Source,
        Control::Route1Dest,
        Control::Route1Amount,
    ],
    [
        Control::Route2Source,
        Control::Route2Dest,
        Control::Route2Amount,
    ],
    [
        Control::Route3Source,
        Control::Route3Dest,
        Control::Route3Amount,
    ],
    [
        Control::Route4Source,
        Control::Route4Dest,
        Control::Route4Amount,
    ],
    [
        Control::Route5Source,
        Control::Route5Dest,
        Control::Route5Amount,
    ],
    [
        Control::Route6Source,
        Control::Route6Dest,
        Control::Route6Amount,
    ],
    [
        Control::Route7Source,
        Control::Route7Dest,
        Control::Route7Amount,
    ],
    [
        Control::Route8Source,
        Control::Route8Dest,
        Control::Route8Amount,
    ],
];
pub fn is_discrete(index: usize) -> bool {
    use Control::*;
    index == Exciter as usize
        || index == MaterialA as usize
        || index == MaterialB as usize
        || index == LfoShape as usize
        || index == Lfo2Shape as usize
        || index == Topology as usize
        || (index >= Route1Source as usize
            && index <= Route4Amount as usize
            && (index - Route1Source as usize) % 3 != 2)
        || (index >= Route5Source as usize
            && index <= Route8Amount as usize
            && (index - Route5Source as usize) % 3 != 2)
}
/// Value names of a discrete control.
pub fn choices(index: usize) -> Option<&'static [&'static str]> {
    use Control::*;
    if !is_discrete(index) {
        return None;
    }
    Some(if index == Exciter as usize {
        &EXCITER_NAMES
    } else if index == MaterialA as usize || index == MaterialB as usize {
        &MODEL_NAMES
    } else if index == LfoShape as usize || index == Lfo2Shape as usize {
        &SHAPE_NAMES
    } else if index == Topology as usize {
        &TOPOLOGY_NAMES
    } else if ROUTES.iter().any(|r| r[0] as usize == index) {
        &SOURCES
    } else {
        &DESTS
    })
}
pub fn cutoff_hz(value: f32) -> f32 {
    120. * 150_f32.powf(value)
}
/// The longest release doesn't damp the body at all.
pub fn is_ring_out(index: usize, value: f32) -> bool {
    index == Control::Release as usize && value >= SPECS[index].max - 0.005
}
/// A value as the host shows it. `parse_value` reads it back.
pub fn value_text(index: usize, value: f32) -> String {
    if let Some(names) = choices(index) {
        return names[(value.round().max(0.) as usize).min(names.len() - 1)].into();
    }
    if index == Control::Cutoff as usize {
        let hz = cutoff_hz(value);
        return if hz.round() < 1000. {
            format!("{hz:.0} Hz")
        } else {
            format!("{:.2} kHz", hz / 1000.)
        };
    }
    if is_ring_out(index, value) {
        return "Ring out".into();
    }
    match SPECS[index].unit {
        "%" => format!("{:.1}%", value * 100.),
        "s" if (value * 10000.).round() < 1000. => format!("{:.1} ms", value * 1000.),
        "s" => format!("{value:.2} s"),
        "st" => format!("{value:+.2} st"),
        "x" => format!("{value:.2}x"),
        "" => format!("{value:.2}"),
        unit => format!("{value:.2} {unit}"),
    }
}
/// Reads a typed value, with or without its unit. Out-of-range values are clamped.
pub fn parse_value(index: usize, text: &str) -> Option<f32> {
    let text = text.trim().to_lowercase();
    let s = SPECS[index];
    if let Some(names) = choices(index) {
        if let Some(i) = names.iter().position(|n| n.to_lowercase() == text) {
            return Some(i as f32);
        }
    }
    if index == Control::Release as usize && text == "ring out" {
        return Some(s.max);
    }
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c)))
        .unwrap_or(text.len());
    let number: f32 = text[..end].parse().ok()?;
    let unit = text[end..].trim();
    let value = if index == Control::Cutoff as usize {
        match unit {
            "khz" | "k" => (number * 1000. / 120.).max(1.).log(150.),
            "%" => number / 100.,
            // Below the filter's range in Hz, a bare number is the 0..1 setting.
            "" if number <= 1. => number,
            _ => (number / 120.).max(1.).log(150.),
        }
    } else {
        match (s.unit, unit) {
            ("%", _) => number / 100.,
            ("s", "ms") => number / 1000.,
            _ => number,
        }
    };
    value.is_finite().then(|| value.clamp(s.min, s.max))
}
#[derive(Clone, Copy)]
pub struct Patch {
    pub values: [f32; N],
}
impl Default for Patch {
    fn default() -> Self {
        Self {
            values: std::array::from_fn(|i| SPECS[i].default),
        }
    }
}
impl Patch {
    pub fn get(&self, c: Control) -> f32 {
        self.values[c as usize]
    }
    pub fn set(&mut self, c: Control, v: f32) {
        let s = SPECS[c as usize];
        self.values[c as usize] = if v.is_finite() {
            v.clamp(s.min, s.max)
        } else {
            s.default
        };
    }
    pub fn matches(&self, other: &Patch) -> bool {
        self.values
            .iter()
            .zip(other.values)
            .all(|(a, b)| (a - b).abs() < 0.00001)
    }
    pub fn normalized(&self, c: Control) -> f32 {
        let s = SPECS[c as usize];
        (self.get(c) - s.min) / (s.max - s.min)
    }
    pub fn set_normalized(&mut self, c: Control, v: f32) {
        let s = SPECS[c as usize];
        self.set(c, s.min + v.clamp(0., 1.) * (s.max - s.min));
    }
}
pub const PRESET_NAMES: [&str; 21] = [
    "01  /  Chromatic Weather",
    "02  /  Molten Glass",
    "03  /  Breathing Circuit",
    "04  /  Dust Cathedral",
    "05  /  Ceramic Tide",
    "06  /  Spectral Organ",
    "07  /  Rust & Voltage",
    "08  /  Alien Choir",
    "09  /  Woven Strings",
    "10  /  Glasshouse",
    "11  /  Copper Chimes",
    "12  /  Wooden Bars",
    "13  /  Thumb Tines",
    "14  /  Skin and Air",
    "15  /  Nylon Thread",
    "16  /  Bright Wire",
    "17  /  Slow Bell",
    "18  /  Initial State",
    "19  /  Scale Bells",
    "20  /  Scale Plate",
    "21  /  Odd Harp",
];
/// Headings of the list, each with the first patch under it.
pub const PRESET_GROUPS: [(&str, usize); 3] = [
    ("Textures", 0),
    ("Struck and plucked", 9),
    ("Microtonal", 18),
];
/// Legacy recipes disable the new layers, keeping a stable waveguide reference.
pub fn legacy_patch() -> Patch {
    use Control::*;
    let mut p = Patch::default();
    for (c, v) in [
        (Exciter, 0.),
        (MaterialA, 0.),
        (MaterialB, 1.),
        (TuneB, 12.),
        (ExciterMorph, 0.),
        (Energy, 0.),
        (Fold, 0.),
        (MorphA, 0.),
        (MorphB, 0.),
        (Motion, 0.),
        (Ring, 0.),
        (FormantMix, 0.),
    ] {
        p.set(c, v);
    }
    for route in &ROUTES[4..] {
        p.set(route[2], 0.);
    }
    p
}
/// A struck body left alone: it follows velocity by itself, and nothing moves.
fn struck_patch() -> Patch {
    use Control::*;
    let mut p = legacy_patch();
    for (c, v) in [(TuneB, 0.), (Texture, 0.1), (Attack, 0.001)] {
        p.set(c, v);
    }
    for route in &ROUTES {
        p.set(route[2], 0.);
    }
    p
}
pub fn preset(index: usize) -> Patch {
    use Control::*;
    let mut p = match index {
        0..8 => Patch::default(),
        8..11 | 17 => legacy_patch(),
        _ => struck_patch(),
    };
    // Gains bring every patch to one loudness; tests/levels.rs keeps it.
    let changes: &[(Control, f32)] = match index {
        1 => &[
            (Gain, -6.9),
            (Exciter, 4.),
            (MaterialA, 4.),
            (MaterialB, 5.),
            (FmRatio, 3.),
            (FmIndex, 4.2),
            (Fold, 0.42),
            (Energy, 0.48),
            (Scan, 0.62),
            (MorphA, 0.28),
            (MorphB, 0.22),
            (TimbreDecay, 4.),
            (Route5Amount, 0.62),
        ],
        2 => &[
            (Gain, -17.5),
            (Exciter, 7.),
            (MaterialA, 1.),
            (MaterialB, 3.),
            (Energy, 0.7),
            (ExciterMorph, 0.05),
            (FormantMix, 0.68),
            (Formant, 0.22),
            (Attack, 0.25),
            (Motion, 0.65),
            (Ring, 0.04),
            (Route5Dest, 14.),
            (Route5Amount, 0.62),
            (Fold, 0.12),
        ],
        3 => &[
            (Gain, -5.7),
            (Exciter, 6.),
            (ExciterMorph, 0.25),
            (Density, 5.),
            (MaterialA, 5.),
            (MaterialB, 2.),
            (Energy, 0.72),
            (Space, 0.65),
            (Size, 0.87),
            (DecayA, 10.),
            (DecayB, 11.),
            (Attack, 0.06),
            (Motion, 0.72),
            (Ring, 0.),
            (MorphA, 0.),
            (MorphB, 0.45),
        ],
        4 => &[
            (Gain, -19.4),
            (Exciter, 5.),
            (Density, 24.),
            (MaterialA, 3.),
            (MaterialB, 2.),
            (Energy, 0.7),
            (Structure, 0.9),
            (Scan, 0.42),
            (MorphA, 0.3),
            (MorphB, 0.25),
            (FmRatio, 1.5),
            (Motion, 0.8),
            (Lfo2Rate, 0.19),
            (Space, 0.45),
            (Ring, 0.14),
        ],
        5 => &[
            (Gain, -10.5),
            (Exciter, 4.),
            (MaterialA, 0.),
            (MaterialB, 1.),
            (MorphA, 0.35),
            (MorphB, 0.18),
            (Energy, 0.64),
            (ExciterMorph, 0.22),
            (FmRatio, 2.),
            (FmIndex, 2.8),
            (Fold, 0.24),
            (FormantMix, 0.25),
            (Attack, 0.15),
            (Route5Dest, 10.),
            (Route5Amount, 0.5),
        ],
        6 => &[
            (Gain, -14.5),
            (Exciter, 6.),
            (Density, 38.),
            (MaterialA, 2.),
            (MaterialB, 5.),
            (Topology, 2.),
            (Coupling, 0.66),
            (Ring, 0.65),
            (Fold, 0.63),
            (Energy, 0.7),
            (FmIndex, 6.),
            (ExciterMorph, 0.8),
            (Space, 0.25),
            (Motion, 0.85),
        ],
        7 => &[
            (Gain, -10.9),
            (Exciter, 4.),
            (MaterialA, 5.),
            (MaterialB, 4.),
            (Energy, 0.72),
            (FmRatio, 1.),
            (FmIndex, 2.),
            (FormantMix, 0.85),
            (Formant, 0.42),
            (Attack, 0.5),
            (Release, 4.),
            (Motion, 0.65),
            (Space, 0.5),
            (Route5Dest, 14.),
            (Route5Amount, 0.6),
            (Ring, 0.08),
        ],
        10 => &[
            (Gain, -6.8),
            (Exciter, 3.),
            (MaterialA, 4.),
            (MaterialB, 2.),
            (TuneB, 7.),
            (DispersionA, 0.5),
            (Energy, 0.),
            (DecayA, 3.),
            (Scan, 0.5),
            (Space, 0.28),
        ],
        8 => &[
            (Gain, -16.8),
            (Exciter, 1.),
            (MaterialB, 0.),
            (TuneB, 0.),
            (Attack, 0.32),
            (Texture, 0.28),
            (Space, 0.4),
            (Brightness, 0.56),
        ],
        17 => &[
            (Gain, -14.5),
            (TuneB, 0.),
            (Balance, 0.),
            (Coupling, 0.),
            (Space, 0.),
            (Route1Amount, 0.),
            (Route2Amount, 0.),
            (Route3Amount, 0.),
            (Texture, 0.),
        ],
        11 => &[
            (Gain, -12.0),
            (Exciter, 3.),
            (MaterialA, 5.),
            (MaterialB, 1.),
            (Structure, 0.75),
            (Scan, 0.3),
            (Brightness, 0.62),
            (Position, 0.35),
            (DecayA, 0.8),
            (DampingA, 0.85),
            (DecayB, 0.45),
            (DampingB, 0.7),
            (Balance, 0.35),
            (Coupling, 0.3),
            (Release, 1.2),
            (Space, 0.14),
            (Size, 0.3),
        ],
        12 => &[
            (Gain, -10.3),
            (MaterialA, 5.),
            (MaterialB, 2.),
            (TuneB, 12.),
            (Structure, 1.),
            (Scan, 0.28),
            (Brightness, 0.42),
            (Position, 0.2),
            (DecayA, 2.2),
            (DampingA, 0.6),
            (DecayB, 0.5),
            (DampingB, 0.8),
            (Balance, 0.22),
            (Coupling, 0.12),
            (Release, 1.6),
            (Space, 0.2),
            (Size, 0.4),
        ],
        13 => &[
            (Gain, -10.8),
            (Exciter, 3.),
            (Texture, 0.35),
            (MaterialA, 3.),
            (MaterialB, 1.),
            (TuneB, -12.),
            (Structure, 1.),
            (Scan, 0.08),
            (Brightness, 0.42),
            (Position, 0.3),
            (DecayA, 4.),
            (DampingA, 0.45),
            (DecayB, 0.5),
            (DampingB, 0.6),
            (Balance, 0.3),
            (Coupling, 0.4),
            (Release, 1.4),
            (Space, 0.18),
            (Size, 0.45),
        ],
        14 => &[
            (Gain, -10.4),
            (MaterialB, 2.),
            (Structure, 0.5),
            (Scan, 0.2),
            (Brightness, 0.24),
            (Position, 0.3),
            (DecayA, 3.),
            (DampingA, 0.68),
            (DispersionA, 0.04),
            (DecayB, 0.25),
            (DampingB, 0.5),
            (Balance, 0.25),
            (Coupling, 0.2),
            (Release, 0.8),
            (Space, 0.16),
            (Size, 0.35),
        ],
        15 => &[
            (Gain, -15.0),
            (MaterialB, 0.),
            (TuneB, 12.),
            (Brightness, 0.95),
            (Position, 0.09),
            (Texture, 0.),
            (DecayA, 5.),
            (DampingA, 0.06),
            (DispersionA, 0.1),
            (DecayB, 3.),
            (DampingB, 0.1),
            (DispersionB, 0.1),
            (Balance, 0.3),
            (Coupling, 0.05),
            (Cutoff, 0.95),
            (Release, 0.35),
            (Space, 0.18),
            (Size, 0.5),
        ],
        16 => &[
            (Gain, -6.6),
            (Exciter, 3.),
            (MaterialA, 4.),
            (MaterialB, 4.),
            (TuneB, -12.),
            (Structure, 1.),
            (Scan, 0.35),
            (Brightness, 0.62),
            (Position, 0.4),
            (DecayA, 9.),
            (DampingA, 0.25),
            (DecayB, 12.),
            (DampingB, 0.35),
            (Balance, 0.4),
            (Coupling, 0.1),
            (Release, 8.),
            (Space, 0.35),
            (Size, 0.8),
        ],
        // Made for other tunings: no detuning, no motion, and the upper modes of
        // the first two follow the master's scale.
        18 => &[
            (Gain, -8.8),
            (Exciter, 3.),
            (MaterialA, 4.),
            (MaterialB, 5.),
            (Structure, 1.),
            (ScaleSnap, 1.),
            (Scan, 0.3),
            (Brightness, 0.58),
            (Position, 0.28),
            (DecayA, 6.),
            (DampingA, 0.3),
            (DispersionA, 0.16),
            (DecayB, 3.),
            (DampingB, 0.4),
            (DispersionB, 0.16),
            (Balance, 0.3),
            (Coupling, 0.),
            (Release, 5.),
            (Space, 0.24),
            (Size, 0.55),
        ],
        19 => &[
            (Gain, -10.9),
            (MaterialA, 2.),
            (MaterialB, 5.),
            (Structure, 0.9),
            (ScaleSnap, 1.),
            (Scan, 0.22),
            (Brightness, 0.5),
            (Position, 0.2),
            (DecayA, 5.),
            (DampingA, 0.5),
            (DispersionA, 0.16),
            (DecayB, 2.),
            (DampingB, 0.5),
            (DispersionB, 0.16),
            (Balance, 0.25),
            (Coupling, 0.),
            (Release, 3.),
            (Space, 0.2),
            (Size, 0.5),
        ],
        // Exact odd harmonics only, as in Bohlen-Pierce tunings, so that intervals
        // beat or lock clearly.
        20 => &[
            (Gain, -13.2),
            (Brightness, 0.5),
            (Position, 0.3),
            (Texture, 0.),
            (DecayA, 6.),
            (DampingA, 0.3),
            (DispersionA, 0.),
            (MaterialB, 0.),
            (Balance, 0.),
            (Coupling, 0.),
            (Release, 4.),
            (Space, 0.12),
            (Size, 0.4),
            (MaterialA, 1.),
        ],
        _ => &[],
    };
    for &(c, v) in changes {
        p.set(c, v);
    }
    p
}
pub struct Shared {
    pub values: [AtomicU32; N],
    pub keys: AtomicU64,
    pub active_notes: AtomicU64,
    pub voices: AtomicU32,
    pub peak_l: AtomicU32,
    pub peak_r: AtomicU32,
    pub scope: [AtomicU32; 192],
    pub panic: AtomicU32,
    pub audio_ok: AtomicU32,
    pub mts_connected: AtomicU32,
    pub sample_rate: AtomicU32,
    pub fx: std::sync::RwLock<crate::fx::FxPatch>,
}
impl Default for Shared {
    fn default() -> Self {
        Self {
            values: std::array::from_fn(|i| AtomicU32::new(SPECS[i].default.to_bits())),
            keys: AtomicU64::new(0),
            active_notes: AtomicU64::new(0),
            voices: AtomicU32::new(0),
            peak_l: AtomicU32::new(0),
            peak_r: AtomicU32::new(0),
            scope: std::array::from_fn(|_| AtomicU32::new(0)),
            panic: AtomicU32::new(0),
            audio_ok: AtomicU32::new(0),
            mts_connected: AtomicU32::new(0),
            sample_rate: AtomicU32::new(48000),
            fx: std::sync::RwLock::new(crate::fx::FxPatch::default()),
        }
    }
}
impl Shared {
    pub fn read(&self) -> Patch {
        Patch {
            values: std::array::from_fn(|i| f32::from_bits(self.values[i].load(Ordering::Relaxed))),
        }
    }
    pub fn write(&self, patch: &Patch) {
        for (a, v) in self.values.iter().zip(patch.values) {
            a.store(v.to_bits(), Ordering::Relaxed);
        }
    }
    pub fn read_fx(&self) -> crate::fx::FxPatch {
        self.fx.read().map(|f| *f).unwrap_or_default()
    }
    pub fn write_fx(&self, fx: &crate::fx::FxPatch) {
        if let Ok(mut guard) = self.fx.write() {
            *guard = *fx;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn factory_patches_have_groups_names_and_values_of_their_own() {
        assert!(PRESET_GROUPS.windows(2).all(|g| g[0].1 < g[1].1));
        let count = PRESET_NAMES.len();
        for i in 0..count {
            assert!(PRESET_NAMES[i].starts_with(&format!("{:02}  /  ", i + 1)));
            for other in 0..i {
                assert!(!preset(i).matches(&preset(other)), "{i} and {other}");
            }
        }
        // Textures are held, the rest are struck or plucked and left alone.
        let held = |i: usize| ![0., 3.].contains(&preset(i).get(Control::Exciter));
        assert!((0..PRESET_GROUPS[1].1).all(held));
        assert!((PRESET_GROUPS[1].1..count).all(|i| !held(i)));
        let textures = PRESET_GROUPS[1].1;
        let struck = PRESET_GROUPS[2].1 - textures;
        assert!(struck.abs_diff(textures) <= 2, "{textures}, {struck}");
    }
    #[test]
    fn value_texts_read_back() {
        for (i, s) in SPECS.iter().enumerate() {
            for step in 0..=40 {
                let mut value = s.min + (s.max - s.min) * step as f32 / 40.;
                if is_discrete(i) {
                    value = value.round();
                }
                let text = value_text(i, value);
                let back = parse_value(i, &text).expect(&text);
                assert!(
                    (back - value).abs() <= (s.max - s.min) * 0.002 + 0.005,
                    "{}: {value} -> {text} -> {back}",
                    s.name
                );
                assert_eq!(value_text(i, back), text, "{}", s.name);
            }
        }
    }
    #[test]
    fn value_texts_name_choices_and_units() {
        use Control::*;
        for (control, value, text) in [
            (Exciter, 5., "GRAINS"),
            (MaterialA, 4., "Bell"),
            (Topology, 2., "FEEDBACK"),
            (Lfo2Shape, 1., "TRIANGLE"),
            (Route3Source, 6., "TIMBRE ENV"),
            (Route8Dest, 14., "FORMANT"),
            (Route2Amount, -0.32, "-32.0%"),
            (Attack, 0.004, "4.0 ms"),
            (Release, 2.4, "2.40 s"),
            (Release, 8., "Ring out"),
            (TuneB, 7., "+7.00 st"),
            (Gain, -15., "-15.00 dB"),
            (Cutoff, 1., "18.00 kHz"),
            (FmRatio, 2., "2.00x"),
        ] {
            assert_eq!(value_text(control as usize, value), text);
        }
        assert_eq!(parse_value(Exciter as usize, "grains"), Some(5.));
        assert_eq!(parse_value(Exciter as usize, "3"), Some(3.));
        assert_eq!(parse_value(Attack as usize, "300 ms"), Some(0.3));
        assert_eq!(parse_value(Force as usize, "50"), Some(0.5));
        assert_eq!(parse_value(Gain as usize, "+20 dB"), Some(0.));
        assert_eq!(parse_value(Gain as usize, "loud"), None);
    }
}
