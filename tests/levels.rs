//! Keeps the factory patches at one loudness, and chords inside the limiter.
use bird::{
    controls::{preset, Control::*, Patch, PRESET_NAMES, ROUTES},
    dsp::Engine,
};
const SR: f32 = 48000.;
/// The common loudness of a single note at velocity 0.8, in LUFS.
const TARGET: f32 = -14.;
const TOLERANCE: f32 = 1.;

fn db(x: f32) -> f32 {
    20. * x.max(1e-9).log10()
}
/// The BS.1770 K-weighting filter at 48 kHz.
fn k_weighted(x: &[f32]) -> Vec<f64> {
    let stages = [
        (
            [1.53512485958697, -2.69169618940638, 1.19839281085285],
            [-1.69065929318241, 0.73248077421585],
        ),
        ([1., -2., 1.], [-1.99004745483398, 0.99007225036621]),
    ];
    let mut x: Vec<f64> = x.iter().map(|&x| x as f64).collect();
    for (b, a) in stages {
        let (mut s1, mut s2) = (0., 0.);
        for x in &mut x {
            let y = b[0] * *x + s1;
            s1 = b[1] * *x - a[0] * y + s2;
            s2 = b[2] * *x - a[1] * y;
            *x = y;
        }
    }
    x
}
/// Momentary loudness (the loudest 400 ms) and sample peak of notes held for two
/// seconds, as they would be at the patch's gain without the output limiter.
fn measure(p: &Patch, notes: &[u8]) -> (f32, f32) {
    let mut quiet = *p;
    // Just above the bottom of the Output knob: -48 dB itself is silence.
    quiet.set(Gain, -47.9);
    let lift = p.get(Gain) + 47.9;
    let mut e = Engine::new(SR);
    for &n in notes {
        e.note_on(n, 0.8, 0);
    }
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for _ in 0..(2. * SR) as usize {
        let (l, r) = e.tick(&quiet);
        left.push(l);
        right.push(r);
    }
    let peak = left.iter().chain(&right).fold(0_f32, |m, x| m.max(x.abs()));
    let (left, right) = (k_weighted(&left), k_weighted(&right));
    let window = (0.4 * SR) as usize;
    let loudest = (0..=left.len() - window)
        .step_by(window / 8)
        .map(|s| {
            let power = |x: &[f64]| x[s..s + window].iter().map(|x| x * x).sum::<f64>();
            (power(&left) + power(&right)) / window as f64
        })
        .fold(1e-20, f64::max);
    (
        (-0.691 + 10. * loudest.log10()) as f32 + lift,
        db(peak) + lift,
    )
}
/// Mean loudness over three octaves.
fn loudness(p: &Patch) -> f32 {
    let notes = [48, 60, 72];
    notes.iter().map(|&n| measure(p, &[n]).0).sum::<f32>() / notes.len() as f32
}
#[test]
fn factory_patches_share_one_loudness() {
    let loud: Vec<f32> = (0..PRESET_NAMES.len())
        .map(|i| loudness(&preset(i)))
        .collect();
    for (i, loud) in loud.iter().enumerate() {
        eprintln!(
            "{:30} {loud:6.1} LUFS, gain {:.1}",
            PRESET_NAMES[i],
            preset(i).get(Gain)
        );
    }
    for (i, loud) in loud.iter().enumerate() {
        assert!(
            (loud - TARGET).abs() <= TOLERANCE,
            "{}: {loud:.1} LUFS, not {TARGET}",
            PRESET_NAMES[i]
        );
    }
}
#[test]
fn four_note_chords_are_limited_by_less_than_9_db() {
    for i in 0..PRESET_NAMES.len() {
        let p = preset(i);
        for chord in [[48, 55, 60, 64], [60, 64, 67, 71]] {
            let (_, peak) = measure(&p, &chord);
            eprintln!("{:30} chord peak {peak:6.1} dBFS", PRESET_NAMES[i]);
            // The limiter's ceiling is -1 dBFS.
            assert!(peak < 8., "{}: {peak:.1} dBFS", PRESET_NAMES[i]);
        }
    }
}
#[test]
fn exciters_and_bodies_play_at_similar_levels() {
    let mut levels = Vec::new();
    for exciter in 0..8 {
        for body in 0..6 {
            let mut p = Patch::default();
            for (c, v) in [
                (Exciter, exciter as f32),
                (MaterialA, body as f32),
                (Balance, 0.),
                (Coupling, 0.),
                (ExciterMorph, 0.),
                (MorphA, 0.),
                (Fold, 0.),
                (Motion, 0.),
                (Ring, 0.),
                (Space, 0.),
            ] {
                p.set(c, v);
            }
            for route in ROUTES {
                p.set(route[2], 0.);
            }
            levels.push((loudness(&p), exciter, body));
        }
    }
    levels.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (loud, exciter, body) in &levels {
        eprintln!("exciter {exciter}, body {body}: {loud:.1} LUFS");
    }
    // Sparse impulses (DUST) are quieter by nature.
    let steady: Vec<f32> = levels.iter().filter(|l| l.1 != 6).map(|l| l.0).collect();
    let spread = steady[steady.len() - 1] - steady[0];
    assert!(spread < 14., "exciters and bodies differ by {spread:.1} dB");
}
