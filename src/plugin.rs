use crate::{
    controls::Shared,
    dsp::Engine,
    editor::{EditorState, Gestures, ParamHost},
    parameters::BirdParams,
};
use nih_plug::prelude::*;
use nih_plug_egui::create_egui_editor;
use std::sync::{atomic::Ordering, Arc};

struct HostSetter<'a, 'b> {
    setter: &'a ParamSetter<'b>,
    params: &'a BirdParams,
}
impl ParamHost for HostSetter<'_, '_> {
    fn begin(&mut self, index: usize) {
        self.setter.begin_set_parameter(self.params.refs()[index]);
    }
    fn set(&mut self, index: usize, value: f32) {
        self.setter.set_parameter(self.params.refs()[index], value);
    }
    fn end(&mut self, index: usize) {
        self.setter.end_set_parameter(self.params.refs()[index]);
    }
}
pub struct Bird {
    params: Arc<BirdParams>,
    shared: Arc<Shared>,
    engine: Engine,
    sustain: [bool; 16],
    deferred: [[bool; 128]; 16],
}
impl Default for Bird {
    fn default() -> Self {
        Self {
            params: Arc::new(BirdParams::default()),
            shared: Arc::new(Shared::default()),
            engine: Engine::with_mts_esp(48000.),
            sustain: [false; 16],
            deferred: [[false; 128]; 16],
        }
    }
}
impl Plugin for Bird {
    const NAME: &'static str = "BIRD";
    const VENDOR: &'static str = "Bird Instruments";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;
    type SysExMessage = ();
    type BackgroundTask = ();
    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }
    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let params = self.params.clone();
        let shared = self.shared.clone();
        create_egui_editor(
            self.params.editor.clone(),
            (EditorState::default(), Gestures::default()),
            |_, _| {},
            move |ctx, setter, (state, gestures)| {
                let mut patch = params.patch();
                let before = patch;
                state.draw(ctx, &mut patch, &shared);
                let mut host = HostSetter {
                    setter,
                    params: &params,
                };
                gestures.apply(
                    &before,
                    &patch,
                    ctx.input(|i| i.pointer.any_down()),
                    &mut host,
                );
            },
        )
    }
    fn initialize(
        &mut self,
        _: &AudioIOLayout,
        config: &BufferConfig,
        _: &mut impl InitContext<Self>,
    ) -> bool {
        self.engine = Engine::with_mts_esp(config.sample_rate);
        self.shared
            .sample_rate
            .store(config.sample_rate as u32, Ordering::Relaxed);
        self.shared.audio_ok.store(1, Ordering::Relaxed);
        true
    }
    fn reset(&mut self) {
        self.engine.reset();
        self.sustain = [false; 16];
        self.deferred = [[false; 128]; 16];
        self.shared.keys.store(0, Ordering::Relaxed);
    }
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let patch = self.params.patch();
        self.engine.refresh_tuning(&self.shared);
        self.engine.sync_ui(&self.shared);
        let mut next = context.next_event();
        for (index, mut samples) in buffer.iter_samples().enumerate() {
            while let Some(event) = next {
                if event.timing() > index as u32 {
                    break;
                }
                match event {
                    NoteEvent::NoteOn {
                        note,
                        velocity,
                        channel,
                        ..
                    } => {
                        if channel < 16 && note < 128 {
                            self.deferred[channel as usize][note as usize] = false;
                            self.engine.note_on(note, velocity, channel);
                        }
                    }
                    NoteEvent::NoteOff { note, channel, .. } => {
                        if channel < 16 && note < 128 {
                            if self.sustain[channel as usize] {
                                self.deferred[channel as usize][note as usize] = true;
                            } else {
                                self.engine.note_off(note, channel);
                            }
                        }
                    }
                    NoteEvent::Choke { note, channel, .. } => self.engine.note_off(note, channel),
                    NoteEvent::PolyPressure {
                        note,
                        channel,
                        pressure,
                        ..
                    } => self.engine.pressure(Some(note), channel, pressure),
                    NoteEvent::MidiChannelPressure {
                        channel, pressure, ..
                    } => self.engine.pressure(None, channel, pressure),
                    NoteEvent::MidiPitchBend { value, .. } => {
                        self.engine.bend = (value * 2. - 1.).clamp(-1., 1.)
                    }
                    NoteEvent::MidiCC {
                        cc, value, channel, ..
                    } => match cc {
                        1 => self.engine.wheel = value,
                        64 if channel < 16 => {
                            let ch = channel as usize;
                            self.sustain[ch] = value >= 0.5;
                            if !self.sustain[ch] {
                                for note in 0..128 {
                                    if self.deferred[ch][note] {
                                        self.engine.note_off(note as u8, channel);
                                        self.deferred[ch][note] = false;
                                    }
                                }
                            }
                        }
                        120 | 123 => {
                            self.engine.reset();
                            self.sustain = [false; 16];
                            self.deferred = [[false; 128]; 16];
                        }
                        _ => (),
                    },
                    _ => (),
                }
                next = context.next_event();
            }
            let (l, r) = self.engine.tick(&patch);
            for (ch, sample) in samples.iter_mut().enumerate() {
                *sample = if ch == 0 { l } else { r };
            }
            if self.params.editor.is_open() {
                self.engine.report_sample(&self.shared, l, r);
            }
        }
        self.engine.report_voices(&self.shared);
        ProcessStatus::KeepAlive
    }
    fn deactivate(&mut self) {
        self.shared.audio_ok.store(0, Ordering::Relaxed);
    }
}
impl ClapPlugin for Bird {
    const CLAP_ID: &'static str = "audio.bird.waveguide";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A semi-modular coupled waveguide instrument");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}
impl Vst3Plugin for Bird {
    const VST3_CLASS_ID: [u8; 16] = *b"BirdWaveguide001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}
nih_export_vst3!(Bird);
nih_export_clap!(Bird);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_shows_names_and_units() {
        let params = BirdParams::default();
        let map = params.param_map();
        let show = |id: &str| {
            let (_, param, _) = map.iter().find(|(i, _, _)| i == id).unwrap();
            // SAFETY: `params` outlives the pointer.
            unsafe { param.normalized_value_to_string(param.default_normalized_value(), true) }
        };
        assert_eq!(show("exciter"), "GRAINS");
        assert_eq!(show("material_a"), "Plate");
        assert_eq!(show("route1_dest"), "FILTER");
        assert_eq!(show("release"), "2.40 s");
        assert_eq!(show("gain"), "-12.00 dB");
    }
    #[test]
    fn host_defaults_match_the_shared_patch() {
        assert_eq!(
            BirdParams::default().patch().values,
            crate::controls::Patch::default().values
        );
    }
}
