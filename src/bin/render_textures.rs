//! Render a held-note comparison of the evolving factory instruments.
use bird::{
    controls::{preset, PRESET_NAMES},
    dsp::Engine,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "dist/demos".into()),
    );
    std::fs::create_dir_all(&dir)?;
    for index in 0..8 {
        let start = std::time::Instant::now();
        let p = preset(index);
        let mut engine = Engine::new(48000.);
        let name = PRESET_NAMES[index]
            .split("/  ")
            .nth(1)
            .unwrap()
            .to_lowercase()
            .replace(' ', "-")
            .replace('&', "and");
        let mut writer = hound::WavWriter::create(
            dir.join(format!("{name}.wav")),
            hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        engine.note_on(60, 0.8, 0);
        let (mut peak, mut power) = (0_f32, 0_f64);
        for i in 0..48000 * 7 {
            if i == 48000 * 5 {
                engine.note_off(60, 0);
            }
            let (l, r) = engine.tick(&p);
            for v in [l, r] {
                peak = peak.max(v.abs());
                power += (v as f64).powi(2);
                writer.write_sample((v * 8388607.) as i32)?;
            }
        }
        writer.finalize()?;
        println!(
            "{}: peak {:.1} dBFS / RMS {:.1} dBFS / render {:.2}s",
            PRESET_NAMES[index],
            20. * peak.log10(),
            10. * (power / (48000. * 7. * 2.)).log10(),
            start.elapsed().as_secs_f32()
        );
    }
    // A worst-case polyphonic timing observation, not a hard real-time guarantee.
    let p = preset(1);
    let mut engine = Engine::new(48000.);
    for note in 48..60 {
        engine.note_on(note, 0.75, 0);
    }
    let start = std::time::Instant::now();
    for _ in 0..48000 {
        std::hint::black_box(engine.tick(&p));
    }
    println!(
        "12-voice modal/FM render: {:.3}s for 1s audio",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}
