//! Plays the factory patches and measures how far apart they sound.
use bird::{
    controls::{preset, PRESET_NAMES},
    dsp::Engine,
};
const SR: f32 = 48000.;
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| x * x).sum::<f32>() / x.len().max(1) as f32).sqrt()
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
    (re * re + im * im) / (n * n)
}
fn play(index: usize, note: u8, velocity: f32) -> Vec<f32> {
    let p = preset(index);
    let mut e = Engine::new(SR);
    e.note_on(note, velocity, 0);
    (0..48000 * 3)
        .map(|_| {
            let (l, r) = e.tick(&p);
            (l + r) * 0.5
        })
        .collect()
}
/// Level in dB per third of an octave in three stretches of time.
fn picture(x: &[f32]) -> Vec<f32> {
    let mut out = Vec::new();
    for (from, to) in [(0, 4800), (9600, 19200), (38400, 57600)] {
        for band in 0..22 {
            let hz = 100. * 2_f32.powf(band as f32 / 3.);
            let sum: f64 = (0..10)
                .map(|k| power(&x[from..to], hz * 2_f32.powf(k as f32 / 30.)))
                .sum();
            out.push(10. * (sum + 1e-13).log10() as f32);
        }
    }
    let top = out.iter().fold(-200_f32, |a, &b| a.max(b));
    out.iter().map(|v| (v - top).max(-60.)).collect()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("dist/patches".into()));
    std::fs::create_dir_all(&dir)?;
    let mut pictures = Vec::new();
    for (i, name) in PRESET_NAMES.iter().enumerate() {
        let name = name.split("/  ").nth(1).unwrap();
        let x = play(i, 60, 0.8);
        let full = x.chunks(480).map(rms).fold(0_f32, f32::max);
        let gone = x
            .chunks(480)
            .rposition(|c| rms(c) > full * 0.1)
            .unwrap_or(0);
        let steps: f32 = x[..24000].windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
        let level: f32 = x[..24000].iter().map(|x| x * x).sum();
        let peak = x.iter().fold(0_f32, |m, x| m.max(x.abs()));
        let soft = play(i, 60, 0.3);
        println!(
            "{name:18} peak {:5.1} dBFS, -20 dB after {:4.2} s, centroid {:5.0} Hz, velocity 0.3 is {:5.1} dB",
            20. * peak.log10(),
            gone as f32 / 100.,
            (steps / level).sqrt() * SR / std::f32::consts::TAU,
            20. * (rms(&soft) / rms(&x)).log10()
        );
        pictures.push(picture(&x));
        // A short phrase: a run, a repeated note at rising velocity, and a chord.
        let p = preset(i);
        let mut e = Engine::new(SR);
        let mut w = hound::WavWriter::create(
            dir.join(format!(
                "{:02}-{}.wav",
                i + 1,
                name.to_lowercase().replace(' ', "-")
            )),
            hound::WavSpec {
                channels: 2,
                sample_rate: SR as u32,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        let run = [48, 55, 60, 64, 67, 72, 76, 60, 60, 60, 60];
        for t in 0..48000 * 8 {
            let step = t / 14400;
            if t % 14400 == 0 && step < run.len() {
                let velocity = if step < 7 {
                    0.8
                } else {
                    0.25 + 0.25 * (step - 7) as f32
                };
                e.note_on(run[step], velocity, 0);
            }
            if t % 14400 == 13000 && step < run.len() {
                e.note_off(run[step], 0);
            }
            if t == 14400 * 12 || t == 14400 * 20 {
                for note in [48, 55, 60, 64] {
                    if t == 14400 * 12 {
                        e.note_on(note, 0.8, 0);
                    } else {
                        e.note_off(note, 0);
                    }
                }
            }
            let (l, r) = e.tick(&p);
            for v in [l, r] {
                w.write_sample((v * 8388607.) as i32)?;
            }
        }
        w.finalize()?;
    }
    println!("nearest neighbour, mean difference in dB");
    for a in 0..pictures.len() {
        let (d, b) = (0..pictures.len())
            .filter(|&b| b != a)
            .map(|b| {
                let d: f32 = pictures[a]
                    .iter()
                    .zip(&pictures[b])
                    .map(|(x, y)| (x - y).abs())
                    .sum();
                (d / pictures[a].len() as f32, b)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        println!("  {:28} {d:4.1}  {}", PRESET_NAMES[a], PRESET_NAMES[b]);
    }
    Ok(())
}
