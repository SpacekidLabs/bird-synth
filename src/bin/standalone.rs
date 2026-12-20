use bird::{
    controls::{Patch, Shared},
    dsp::Engine,
    editor::{EditorState, HEIGHT, MIN_HEIGHT, MIN_WIDTH, WIDTH},
    presets::Library,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::icon_data::IconDataExt;
use std::sync::{atomic::Ordering, Arc};

struct App {
    state: EditorState,
    shared: Arc<Shared>,
    _stream: Option<cpal::Stream>,
}
impl eframe::App for App {
    fn update(&mut self, ctx: &eframe::egui::Context, _: &mut eframe::Frame) {
        let mut p = self.shared.read();
        let mut fx = self.shared.read_fx();
        self.state.draw(ctx, &mut p, &mut fx, &self.shared, None);
        self.shared.write(&p);
        self.shared.write_fx(&fx);
        if ctx.input(|i| i.key_pressed(eframe::egui::Key::F12)) {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Screenshot(Default::default()));
        }
        for event in ctx.input(|i| i.events.clone()) {
            if let eframe::egui::Event::Screenshot { image, .. } = event {
                let rgba = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                let data = eframe::egui::IconData {
                    rgba,
                    width: image.size[0] as u32,
                    height: image.size[1] as u32,
                };
                if let Ok(png) = data.to_png_bytes() {
                    let path = std::env::temp_dir().join("bird-interface.png");
                    if let Err(error) = std::fs::write(&path, png) {
                        eprintln!("Screenshot: {error}");
                    } else {
                        println!("Saved {}", path.display());
                    }
                }
            }
        }
    }
}
fn audio_stream(shared: Arc<Shared>) -> Result<cpal::Stream, Box<dyn std::error::Error>> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("No output device")?;
    let supported = device.default_output_config()?;
    let config: cpal::StreamConfig = supported.clone().into();
    shared
        .sample_rate
        .store(config.sample_rate.0, Ordering::Relaxed);
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, shared)?,
        cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, shared)?,
        cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, shared)?,
        _ => return Err("Unsupported audio output format".into()),
    };
    stream.play()?;
    Ok(stream)
}
fn build_stream<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let mut engine = Engine::with_mts_esp(config.sample_rate.0 as f32);
    let channels = config.channels as usize;
    let errors = shared.clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            let patch = shared.read();
            let fx = shared.read_fx();
            engine.refresh_tuning(&shared);
            engine.sync_ui(&shared);
            engine.set_fx(
                &fx,
                bird::fx::Clock {
                    tempo: 120.,
                    beat: None,
                },
            );
            for frame in data.chunks_mut(channels) {
                let (l, r) = engine.tick(&patch);
                for (ch, sample) in frame.iter_mut().enumerate() {
                    *sample = T::from_sample(if channels == 1 {
                        (l + r) * 0.5
                    } else if ch % 2 == 0 {
                        l
                    } else {
                        r
                    });
                }
                engine.report_sample(&shared, l, r);
            }
            engine.report_voices(&shared);
        },
        move |error| {
            errors.audio_ok.store(0, Ordering::Relaxed);
            eprintln!("Audio stream: {error}");
        },
        None,
    )
}
fn main() -> eframe::Result<()> {
    let shared = Arc::new(Shared::default());
    shared.write(&Patch::default());
    let stream = match audio_stream(shared.clone()) {
        Ok(s) => {
            shared.audio_ok.store(1, Ordering::Relaxed);
            Some(s)
        }
        Err(e) => {
            eprintln!("Audio unavailable: {e}");
            None
        }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("BIRD — Waveguide Laboratory")
            .with_inner_size([WIDTH, HEIGHT])
            .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT]),
        ..Default::default()
    };
    eframe::run_native(
        "BIRD",
        options,
        Box::new(move |_| {
            Ok(Box::new(App {
                state: EditorState::with_library(Library::user()).with_update_check(),
                shared,
                _stream: stream,
            }))
        }),
    )
}
