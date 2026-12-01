//! Compares the six bodies with the same exciter: renders, how far apart they
//! sound, and the cost of twelve voices.
use bird::{
    controls::{Control::*, Patch, MODEL_NAMES, ROUTES},
    dsp::Engine,
};
const SR: f32 = 48000.;
const FRAMES: usize = 24;
fn patch(body: usize, exciter: usize) -> Patch {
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
        (Gain, -24.),
    ] {
        p.set(c, v);
    }
    for route in ROUTES {
        p.set(route[2], 0.);
    }
    // Struck and left alone.
    if exciter == 0 || exciter == 3 {
        p.set(Energy, 0.);
    }
    p
}
fn render(p: &Patch, note: u8, seconds: f32) -> Vec<f32> {
    let mut e = Engine::new(SR);
    e.note_on(note, 0.8, 0);
    let count = (seconds * SR) as usize;
    (0..count)
        .map(|i| {
            if i == count * 3 / 4 {
                e.note_off(note, 0);
            }
            let (l, r) = e.tick(p);
            (l + r) * 0.5
        })
        .collect()
}
/// Level in dB per third of an octave and 50 ms, with the mean level taken out.
fn picture(x: &[f32]) -> Vec<f32> {
    let hop = (0.05 * SR) as usize;
    let mut out = Vec::new();
    for band in 0..21 {
        let hz = 100. * 2_f32.powf(band as f32 / 3.);
        let w = std::f32::consts::TAU * hz / SR;
        let alpha = w.sin() / (2. * 4.3);
        let (a0, a1, a2) = (1. + alpha, -2. * w.cos(), 1. - alpha);
        let mut y: Vec<f64> = x.iter().map(|&x| x as f64).collect();
        for _ in 0..2 {
            let (mut s1, mut s2) = (0_f64, 0_f64);
            for v in &mut y {
                let input = *v * (alpha / a0) as f64;
                let o = input + s1;
                s1 = s2 - o * (a1 / a0) as f64;
                s2 = -input - o * (a2 / a0) as f64;
                *v = o;
            }
        }
        for f in 0..FRAMES {
            let power = y[f * hop..(f + 1) * hop].iter().map(|v| v * v).sum::<f64>() / hop as f64;
            out.push(10. * (power + 1e-12).log10() as f32);
        }
    }
    let top = out.iter().fold(-200_f32, |a, &b| a.max(b));
    // Nothing more than 60 dB under the top counts.
    out.iter().map(|v| (v - top).max(-60.)).collect()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("dist/bodies".into()));
    std::fs::create_dir_all(&dir)?;
    for (exciter, name) in [(0, "pluck"), (3, "hit"), (1, "bow"), (5, "grains")] {
        let mut pictures = Vec::new();
        for body in 0..6 {
            let mut joined = Vec::new();
            for note in [45, 57, 69] {
                let x = render(&patch(body, exciter), note, 2.4);
                pictures.push(picture(&x));
                joined.extend(x);
            }
            let peak = joined.iter().fold(1e-9_f32, |m, x| m.max(x.abs()));
            let mut w = hound::WavWriter::create(
                dir.join(format!(
                    "{name}-{}-{}.wav",
                    body,
                    MODEL_NAMES[body].to_lowercase()
                )),
                hound::WavSpec {
                    channels: 1,
                    sample_rate: SR as u32,
                    bits_per_sample: 24,
                    sample_format: hound::SampleFormat::Int,
                },
            )?;
            for v in joined {
                w.write_sample((v / peak * 0.7 * 8388607.) as i32)?;
            }
            w.finalize()?;
        }
        println!("{name}: mean difference in dB (note 45, 57, 69)");
        for a in 0..6 {
            let row: Vec<String> = (0..6)
                .map(|b| {
                    let d: f32 = (0..3)
                        .map(|n| {
                            let (x, y) = (&pictures[a * 3 + n], &pictures[b * 3 + n]);
                            x.iter().zip(y).map(|(x, y)| (x - y).abs()).sum::<f32>()
                                / x.len() as f32
                        })
                        .sum();
                    format!("{:5.1}", d / 3.)
                })
                .collect();
            println!("  {:10}{}", MODEL_NAMES[a], row.join(" "));
        }
    }
    for body in 0..6 {
        for morph in [0., 0.5] {
            let mut p = patch(body, 5);
            p.set(MaterialB, body as f32);
            p.set(Balance, 0.5);
            p.set(MorphA, morph);
            p.set(MorphB, morph);
            let mut best = f32::MAX;
            for _ in 0..7 {
                let mut e = Engine::new(SR);
                for note in 48..60 {
                    e.note_on(note, 0.75, 0);
                }
                let start = std::time::Instant::now();
                for _ in 0..24000 {
                    std::hint::black_box(e.tick(&p));
                }
                best = best.min(start.elapsed().as_secs_f32() * 2.);
            }
            println!(
                "12 voices, {} + {morph} morph: {:.1}% of one core",
                MODEL_NAMES[body],
                best * 100.
            );
        }
    }
    Ok(())
}
