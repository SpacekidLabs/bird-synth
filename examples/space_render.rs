//! Renders factory patches with much reverb, and times it.
use bird::{
    controls::{preset, Control::*, PRESET_NAMES},
    dsp::Engine,
};
const SR: u32 = 48000;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("dist/space".into()));
    std::fs::create_dir_all(&dir)?;
    for (index, size, name) in [
        (3, None, "dust-cathedral"),
        (3, Some(1.), "dust-cathedral-size-100"),
        (7, None, "alien-choir"),
        (10, None, "copper-chimes"),
        (16, None, "slow-bell"),
        (12, Some(0.2), "thumb-tines-size-20"),
    ] {
        let mut p = preset(index);
        if let Some(size) = size {
            p.set(Size, size);
        }
        let mut e = Engine::new(SR as f32);
        let mut w = hound::WavWriter::create(
            dir.join(format!("{name}.wav")),
            hound::WavSpec {
                channels: 2,
                sample_rate: SR,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        let mut power = [0_f64; 2];
        for t in 0..SR * 16 {
            for (k, note) in [48, 55, 60, 64].into_iter().enumerate() {
                if t == SR * k as u32 {
                    e.note_on(note, 0.8, 0);
                }
                if t == SR * 7 {
                    e.note_off(note, 0);
                }
            }
            let (l, r) = e.tick(&p);
            for (v, power) in [l, r].into_iter().zip(&mut power) {
                w.write_sample((v * 8388607.) as i32)?;
                *power += (v as f64).powi(2);
            }
        }
        w.finalize()?;
        let db = power.map(|p| 10. * (p / (SR as f64 * 16.)).log10());
        println!(
            "{name}: {:.1} {:.1} dBFS ({})",
            db[0], db[1], PRESET_NAMES[index]
        );
    }
    // Reverb alone: no voice sounds.
    let p = preset(3);
    let mut best = f32::MAX;
    for _ in 0..7 {
        let mut e = Engine::new(SR as f32);
        let start = std::time::Instant::now();
        for _ in 0..SR {
            std::hint::black_box(e.tick(&p));
        }
        best = best.min(start.elapsed().as_secs_f32());
    }
    println!("engine without voices: {:.2}% of one core", best * 100.);
    let mut best = f32::MAX;
    for _ in 0..5 {
        let mut e = Engine::new(SR as f32);
        for note in 48..60 {
            e.note_on(note, 0.8, 0);
        }
        let start = std::time::Instant::now();
        for _ in 0..SR / 2 {
            std::hint::black_box(e.tick(&p));
        }
        best = best.min(start.elapsed().as_secs_f32() * 2.);
    }
    println!("Dust Cathedral, 12 voices: {:.1}% of one core", best * 100.);
    Ok(())
}
