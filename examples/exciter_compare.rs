//! Bow, blow and reed on each body: renders, levels, pitch, how far apart the
//! bodies sound, the answer to Energy, and the cost of twelve voices.
use bird::{
    controls::{Control::*, Patch, EXCITER_NAMES, MODEL_NAMES, ROUTES},
    dsp::Engine,
};
const SR: f32 = 48000.;
fn patch(body: usize, exciter: usize, energy: f32) -> Patch {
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
        (Energy, energy),
        (Attack, 0.03),
    ] {
        p.set(c, v);
    }
    for route in ROUTES {
        p.set(route[2], 0.);
    }
    p
}
fn render(p: &Patch, note: u8, seconds: f32) -> Vec<f32> {
    let mut e = Engine::new(SR);
    e.note_on(note, 0.8, 0);
    let count = (seconds * SR) as usize;
    (0..count)
        .map(|i| {
            if i == count * 4 / 5 {
                e.note_off(note, 0);
            }
            let (l, r) = e.tick(p);
            (l + r) * 0.5
        })
        .collect()
}
fn power(x: &[f32], hz: f32) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0_f64, 0_f64);
    for (i, &v) in x.iter().enumerate() {
        let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let phase = std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
        re += v as f64 * window * phase.cos();
        im += v as f64 * window * phase.sin();
    }
    (re * re + im * im) / (n * n / 16.) / 2.
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
}
fn db(x: f32) -> f32 {
    20. * x.max(1e-6).log10()
}
/// Cents of the strongest peak near the note, and its share of the power.
fn pitch(x: &[f32], f: f32) -> (f32, f32) {
    let peak = |cents: Vec<f32>| {
        let at = |c: f32| power(x, f * (c / 1200.).exp2());
        let found: Vec<(f64, f32)> = cents.into_iter().map(|c| (at(c), c)).collect();
        found.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
    };
    let near = peak((-16..=16).map(|c| c as f32 * 4.).collect());
    let best = peak((-8..=8).map(|c| near + c as f32 * 0.5).collect());
    let whole = x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64;
    let share = power(x, f * (best / 1200.).exp2()) / whole;
    (best, share as f32)
}
/// Level in dB of the first harmonics and the thirds of an octave while held.
fn picture(x: &[f32]) -> Vec<f32> {
    let x = &x[48000..96000];
    let out: Vec<f32> = (0..24)
        .map(|band| {
            let hz = 80. * 2_f32.powf(band as f32 / 3.);
            let sum: f64 = (0..16)
                .map(|k| power(&x[..12000], hz * 2_f32.powf(k as f32 / 48.)))
                .sum();
            10. * (sum + 1e-13).log10() as f32
        })
        .collect();
    let top = out.iter().fold(-200_f32, |a, &b| a.max(b));
    out.iter().map(|v| (v - top).max(-60.)).collect()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("dist/exciters".into()));
    std::fs::create_dir_all(&dir)?;
    // Every body over the keyboard, pressure, position and decay.
    let (mut worst, mut odd) = (Vec::new(), Vec::new());
    let jobs: Vec<_> = [1, 2, 7]
        .into_iter()
        .flat_map(|e| (0..6).map(move |b| (e, b)))
        .collect();
    let found: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = jobs.iter().map(|&(exciter, body)| s.spawn(move || {
            let (mut worst, mut odd) = (Vec::new(), Vec::new());
            for note in [38, 45, 57, 69, 84] {
                for energy in [0., 0.4, 1.] {
                    for position in [0.02, 0.24, 0.5] {
                        for decay in [1., 4.2, 12.] {
                            let mut p = patch(body, exciter, energy);
                            p.set(Position, position);
                            p.set(DecayA, decay);
                            let x = render(&p, note, 2.5);
                            let held = &x[72000..90000];
                            let f = 440. * ((note as f32 - 69.) / 12.).exp2();
                            let (cents, share) = pitch(held, f);
                            let tag = format!(
                                "{} {} note {note} energy {energy} position {position} decay {decay}: {cents}c {:.0}% {:.1} dB",
                                EXCITER_NAMES[exciter], MODEL_NAMES[body], share * 100., db(rms(held))
                            );
                            if share < 0.1 {
                                odd.push(tag.clone());
                            }
                            worst.push((cents.abs(), tag));
                        }
                    }
                }
            }
            (worst, odd)
        })).collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (w, o) in found {
        worst.extend::<Vec<(f32, String)>>(w);
        odd.extend::<Vec<String>>(o);
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!(
        "{} cases, {} over 5 cents",
        worst.len(),
        worst.iter().filter(|w| w.0 > 5.).count()
    );
    for w in worst.iter().take(40) {
        println!("  {}", w.1);
    }
    println!("{} with a weak fundamental", odd.len());
    for o in odd.iter().step_by(odd.len() / 40 + 1) {
        println!("  {o}");
    }
    for exciter in [1, 2, 7] {
        let name = EXCITER_NAMES[exciter].to_lowercase();
        println!("{name}: per body and note 33 45 57 69 81: level dB, cents, % in the fundamental, seconds to half");
        let mut pictures = Vec::new();
        for body in 0..6 {
            let mut joined = Vec::new();
            let mut line = String::new();
            for note in [33, 45, 57, 69, 81] {
                let x = render(&patch(body, exciter, 0.4), note, 3.);
                let f = 440. * ((note as f32 - 69.) / 12.).exp2();
                let held = &x[48000..96000];
                let (cents, share) = pitch(held, f);
                let full = rms(held);
                let half = x
                    .chunks(480)
                    .position(|c| rms(c) > full * 0.5)
                    .unwrap_or(999);
                line += &format!(
                    " {:6.1} {cents:5.1}c {:3.0}% {:4.2}s |",
                    db(full),
                    share * 100.,
                    half as f32 / 100.
                );
                if (45..=69).contains(&note) {
                    pictures.push(picture(&x));
                    joined.extend(x);
                }
            }
            println!("  {:9}{line}", MODEL_NAMES[body]);
            let peak = joined.iter().fold(1e-9_f32, |m, x| m.max(x.abs()));
            let mut w = hound::WavWriter::create(
                dir.join(format!(
                    "{name}-{body}-{}.wav",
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
        println!("{name}: difference between bodies in dB, held");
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
        println!("{name}: Energy 0, 0.4, 1 at note 57: level dB, centroid Hz");
        for body in 0..6 {
            let row: Vec<String> = [0., 0.4, 1.]
                .iter()
                .map(|&energy| {
                    let x = render(&patch(body, exciter, energy), 57, 3.);
                    let held = &x[48000..96000];
                    let steps: f32 = held.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
                    let level: f32 = held.iter().map(|x| x * x).sum();
                    let hz = (steps / level).sqrt() * SR / std::f32::consts::TAU;
                    format!("{:6.1} {hz:5.0}", db(rms(held)))
                })
                .collect();
            println!("  {:10}{}", MODEL_NAMES[body], row.join(" | "));
        }
    }
    // One held note on each body, from no pressure to full.
    for exciter in [1, 2, 7] {
        let mut w = hound::WavWriter::create(
            dir.join(format!(
                "pressure-{}.wav",
                EXCITER_NAMES[exciter].to_lowercase()
            )),
            hound::WavSpec {
                channels: 1,
                sample_rate: SR as u32,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for body in 0..6 {
            let mut e = Engine::new(SR);
            e.note_on(50, 0.8, 0);
            let mut x = Vec::new();
            for i in 0..240000 {
                let p = patch(body, exciter, (i as f32 / 192000.).min(1.));
                if i == 206400 {
                    e.note_off(50, 0);
                }
                let (l, r) = e.tick(&p);
                x.push((l + r) * 0.5);
            }
            let peak = x.iter().fold(1e-9_f32, |m, x| m.max(x.abs()));
            for v in x {
                w.write_sample((v / peak * 0.7 * 8388607.) as i32)?;
            }
        }
        w.finalize()?;
    }
    for exciter in [1, 2, 7] {
        for body in [0, 1, 2, 4] {
            let mut p = patch(body, exciter, 0.4);
            p.set(MaterialB, body as f32);
            p.set(Balance, 0.5);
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
                "12 voices, {} {}: {:.1}% of one core",
                EXCITER_NAMES[exciter],
                MODEL_NAMES[body],
                best * 100.
            );
        }
    }
    Ok(())
}
