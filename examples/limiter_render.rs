//! Loud chords, as the limiter leaves them, and how clean a loud tone stays.
use bird::{
    controls::{preset, Control::*, PRESET_NAMES},
    dsp::Engine,
};
use std::f32::consts::PI;
const SR: u32 = 48000;
/// The highest point of the wave between the samples, by windowed-sinc interpolation.
fn true_peak(x: &[f32]) -> f32 {
    let mut peak = 0_f32;
    for i in 16..x.len() - 16 {
        if x[i].abs().max(x[i + 1].abs()) < 0.5 {
            continue;
        }
        for k in 0..8 {
            let at = k as f32 / 8.;
            let sum = (-15..=16)
                .map(|j: i32| {
                    let d = j as f32 - at;
                    let sinc = if d == 0. {
                        1.
                    } else {
                        (PI * d).sin() / (PI * d)
                    };
                    x[(i as i32 + j) as usize] * sinc * (0.5 + 0.5 * (PI * d / 16.5).cos())
                })
                .sum::<f32>();
            peak = peak.max(sum.abs());
        }
    }
    peak
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("dist/limiter".into()));
    std::fs::create_dir_all(&dir)?;
    for (index, lift) in [
        (11, 0.),
        (14, 0.),
        (15, 0.),
        (9, 0.),
        (3, 6.),
        (8, 6.),
        (12, 6.),
    ] {
        let mut p = preset(index);
        p.set(Gain, (p.get(Gain) + lift).min(0.));
        let mut e = Engine::new(SR as f32);
        let name = PRESET_NAMES[index]
            .split("/  ")
            .nth(1)
            .unwrap()
            .to_lowercase();
        let mut w = hound::WavWriter::create(
            dir.join(format!("{}.wav", name.replace(' ', "-"))),
            hound::WavSpec {
                channels: 2,
                sample_rate: SR,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        let (mut peak, mut power) = (0_f32, 0_f64);
        let mut sides = [Vec::new(), Vec::new()];
        for t in 0..SR * 6 {
            for (k, chord) in [[48, 55, 60, 64], [41, 53, 60, 65], [43, 55, 59, 67]]
                .iter()
                .enumerate()
            {
                for &note in chord {
                    if t == SR * 3 / 2 * k as u32 {
                        e.note_on(note, 1., 0);
                    }
                    if t == SR * 3 / 2 * k as u32 + SR {
                        e.note_off(note, 0);
                    }
                }
            }
            let (l, r) = e.tick(&p);
            peak = peak.max(l.abs()).max(r.abs());
            sides[0].push(l);
            sides[1].push(r);
            for v in [l, r] {
                power += (v as f64).powi(2);
                w.write_sample((v * 8388607.) as i32)?;
            }
        }
        w.finalize()?;
        println!(
            "{name:16} +{lift} dB: peak {:5.2} dBFS, between samples {:5.2}, rms {:5.1} dBFS",
            20. * peak.log10(),
            20. * true_peak(&sides[0]).max(true_peak(&sides[1])).log10(),
            10. * (power / (SR as f64 * 12.)).log10()
        );
    }
    Ok(())
}
