//! Render the real Rust synthesis engine to a stereo WAV, without a DAW or device.
use bird::{controls::preset, dsp::Engine};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "bird-demo.wav".into());
    let sr = 48000u32;
    let mut engine = Engine::new(sr as f32);
    let patch = preset(0);
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec)?;
    let sequence = [
        60, 67, 72, 76, 62, 69, 74, 77, 57, 64, 69, 72, 59, 66, 71, 74,
    ];
    let step = (sr as f32 * 0.37) as usize;
    let mut peak = 0_f32;
    for i in 0..sr as usize * 11 {
        if i % step == 0 && i / step < sequence.len() {
            engine.note_on(sequence[i / step], 0.66 + (i / step % 3) as f32 * 0.1, 0);
        }
        if i % step == step - 1 && i / step < sequence.len() {
            engine.note_off(sequence[i / step], 0);
        }
        let (l, r) = engine.tick(&patch);
        peak = peak.max(l.abs()).max(r.abs());
        for sample in [l, r] {
            writer.write_sample((sample * 8_388_607.) as i32)?;
        }
    }
    writer.finalize()?;
    println!(
        "Rendered {path}: 11s · 48 kHz · stereo · 24-bit · peak {:.1} dBFS",
        20. * peak.log10()
    );
    Ok(())
}
