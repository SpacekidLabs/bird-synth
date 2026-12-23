use crate::{
    controls::{param_id, Shared, SPECS},
    dsp::Engine,
    editor::{EditorState, Gestures, ParamHost},
    fx,
    parameters::BirdParams,
};
use nih_plug::{prelude::*, wrapper::state::ParamValue};
use nih_plug_egui::create_egui_editor;
use std::sync::{
    atomic::{AtomicI32, Ordering},
    Arc,
};

static FX_EDITS: AtomicI32 = AtomicI32::new(0);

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
    fn fx_set_on(&mut self, fx: usize, on: bool) {
        let p = &self.params.fx[fx].on;
        self.setter.begin_set_parameter(p);
        self.setter.set_parameter(p, on);
        self.setter.end_set_parameter(p);
    }
    fn fx_set_mode(&mut self, fx: usize, mode: usize) {
        let p = &self.params.fx[fx].mode;
        self.setter.begin_set_parameter(p);
        self.setter.set_parameter(p, mode as i32);
        self.setter.end_set_parameter(p);
    }
    fn fx_begin_knob(&mut self, fx: usize, j: usize) {
        self.setter.begin_set_parameter(self.params.fx[fx].knob(j));
    }
    fn fx_set_knob(&mut self, fx: usize, j: usize, value: f32) {
        self.setter.set_parameter(self.params.fx[fx].knob(j), value);
    }
    fn fx_end_knob(&mut self, fx: usize, j: usize) {
        self.setter.end_set_parameter(self.params.fx[fx].knob(j));
    }
    fn fx_begin_mix(&mut self, fx: usize) {
        self.setter.begin_set_parameter(&self.params.fx[fx].mix);
    }
    fn fx_set_mix(&mut self, fx: usize, value: f32) {
        self.setter.set_parameter(&self.params.fx[fx].mix, value);
    }
    fn fx_end_mix(&mut self, fx: usize) {
        self.setter.end_set_parameter(&self.params.fx[fx].mix);
    }
    fn fx_set_slots(&mut self, slots: [u8; fx::SLOTS]) {
        if let Ok(mut guard) = self.params.fx_slots.write() {
            *guard = fx::clean_slots(slots);
        }
        let next = (FX_EDITS
            .load(Ordering::Relaxed)
            .max(self.params.edits.value())
            + 1)
            % 1_000_000;
        FX_EDITS.store(next, Ordering::Relaxed);
        self.setter.begin_set_parameter(&self.params.edits);
        self.setter.set_parameter(&self.params.edits, next);
        self.setter.end_set_parameter(&self.params.edits);
    }
}
pub struct Bird {
    params: Arc<BirdParams>,
    shared: Arc<Shared>,
    engine: Engine,
    sr: f32,
    fx_latency: u32,
    sustain: [bool; 16],
    deferred: [[bool; 128]; 16],
}
impl Default for Bird {
    fn default() -> Self {
        Self {
            params: Arc::new(BirdParams::default()),
            shared: Arc::new(Shared::default()),
            engine: Engine::with_mts_esp(48000.),
            sr: 48000.,
            fx_latency: 0,
            sustain: [false; 16],
            deferred: [[false; 128]; 16],
        }
    }
}
impl Bird {
    fn handle(&mut self, event: NoteEvent<()>) {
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
                120 | 123 if channel < 16 => {
                    self.deferred[channel as usize] = [false; 128];
                    if cc == 120 {
                        self.engine.all_sound_off(channel);
                    } else {
                        self.engine.all_notes_off(channel);
                    }
                }
                _ => (),
            },
            _ => (),
        }
    }
}
impl Plugin for Bird {
    const NAME: &'static str = "BIRD";
    const VENDOR: &'static str = "SpaceKidLabs";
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
    /// Projects saved before a parameter existed get its default, not whatever an
    /// instance that is being reused was set to.
    fn filter_state(state: &mut PluginState) {
        for (i, spec) in SPECS.iter().enumerate() {
            state
                .params
                .entry(param_id(i))
                .or_insert(ParamValue::F32(spec.default));
        }
    }
    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }
    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let params = self.params.clone();
        let shared = self.shared.clone();
        let window = self.params.editor.clone();
        create_egui_editor(
            self.params.editor.clone(),
            (
                EditorState::with_library(crate::presets::Library::user()).with_update_check(),
                Gestures::default(),
            ),
            |_, (state, _)| state.window_opened(),
            move |ctx, setter, (state, gestures)| {
                let mut patch = params.patch();
                let before = patch;
                let mut fx_patch = params.fx_patch_ui();
                let before_fx = fx_patch;
                state.draw(ctx, &mut patch, &mut fx_patch, &shared, Some(&window));
                let mut host = HostSetter {
                    setter,
                    params: &params,
                };
                let down = ctx.input(|i| i.pointer.any_down());
                gestures.apply(&before, &patch, down, &mut host);
                gestures.apply_fx(&before_fx, &fx_patch, down, &mut host);
            },
        )
    }
    fn initialize(
        &mut self,
        _: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.sr = config.sample_rate;
        self.fx_latency = 0;
        context.set_latency_samples(Engine::latency(config.sample_rate) as u32);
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
        let tr = context.transport();
        let tempo = tr.tempo.unwrap_or(120.0) as f32;
        let beat0 = tr.pos_beats();
        let beats_per_sample = tempo as f64 / 60.0 / self.sr as f64;
        let mut next = context.next_event();
        let total = buffer.samples();
        let channels = buffer.as_slice();
        let mut pos = 0;
        let mut tmp_l = [0.0_f32; fx::FX_BLOCK];
        let mut tmp_r = [0.0_f32; fx::FX_BLOCK];
        let editor_open = self.params.editor.is_open();
        while pos < total {
            // Update FX chain every FX_BLOCK (32) samples.
            let steps = if pos == 0 { 1 } else { fx::FX_BLOCK as u32 };
            let fx_patch = self.params.fx_patch_audio(steps);
            let clock = fx::Clock {
                tempo,
                beat: beat0.map(|b| b + pos as f64 * beats_per_sample),
            };
            self.engine.set_fx(&fx_patch, clock);
            let fx_lat = self.engine.fx_latency();
            if fx_lat != self.fx_latency {
                self.fx_latency = fx_lat;
                context.set_latency_samples(Engine::latency(self.sr) as u32 + fx_lat);
            }
            let block_end = (pos + fx::FX_BLOCK).min(total);
            while pos < block_end {
                while let Some(event) = next {
                    if event.timing() as usize > pos {
                        break;
                    }
                    self.handle(event);
                    next = context.next_event();
                }
                let next_ev = next
                    .map(|e| e.timing() as usize)
                    .unwrap_or(block_end)
                    .min(block_end);
                let n = (next_ev - pos).max(1).min(block_end - pos);
                self.engine
                    .process_block(&patch, &mut tmp_l[..n], &mut tmp_r[..n]);
                if let Some(ch0) = channels.first_mut() {
                    ch0[pos..pos + n].copy_from_slice(&tmp_l[..n]);
                }
                if let Some(ch1) = channels.get_mut(1) {
                    ch1[pos..pos + n].copy_from_slice(&tmp_r[..n]);
                }
                if editor_open {
                    for i in 0..n {
                        self.engine.report_sample(&self.shared, tmp_l[i], tmp_r[i]);
                    }
                }
                pos += n;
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
// The AU: scripts/bundle-macos.py puts this same library in BIRD.component.
#[cfg(target_os = "macos")]
clap_wrapper::export_auv2!();

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{Control, Patch};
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
        assert_eq!(show("gain"), "-15.00 dB");
    }
    fn cc(bird: &mut Bird, channel: u8, cc: u8, value: f32) {
        bird.handle(NoteEvent::MidiCC {
            timing: 0,
            channel,
            cc,
            value,
        });
    }
    fn note_on(bird: &mut Bird, channel: u8, note: u8) {
        bird.handle(NoteEvent::NoteOn {
            timing: 0,
            voice_id: None,
            channel,
            note,
            velocity: 0.8,
        });
    }
    /// Peak level and largest step over `samples`.
    fn run(bird: &mut Bird, patch: &Patch, samples: usize, last: &mut f32) -> (f32, f32) {
        (0..samples).fold((0_f32, 0_f32), |(peak, step), _| {
            let x = bird.engine.tick(patch).0;
            let moved = (x - *last).abs();
            *last = x;
            (peak.max(x.abs()), step.max(moved))
        })
    }
    fn playing() -> (Bird, Patch, f32) {
        let mut bird = Bird::default();
        // A low, nearly sinusoidal sound in which a jump stands out.
        let mut patch = crate::controls::legacy_patch();
        for (c, v) in [
            (Control::Exciter, 4.),
            (Control::FmIndex, 0.),
            (Control::Energy, 1.),
            (Control::MaterialA, 2.),
            (Control::MaterialB, 2.),
            (Control::TuneB, 0.),
            (Control::Structure, 0.),
            (Control::Space, 0.6),
        ] {
            patch.set(c, v);
        }
        bird.engine.bend = 0.3;
        cc(&mut bird, 0, 1, 0.7);
        note_on(&mut bird, 0, 40);
        note_on(&mut bird, 1, 47);
        let mut last = 0.;
        run(&mut bird, &patch, 48000, &mut last);
        (bird, patch, last)
    }
    #[test]
    fn all_notes_off_releases_one_channel_and_keeps_controllers() {
        let (mut bird, patch, mut last) = playing();
        let (mut other, _, mut other_last) = playing();
        cc(&mut bird, 0, 123, 0.);
        other.handle(NoteEvent::NoteOff {
            timing: 0,
            voice_id: None,
            channel: 0,
            note: 40,
            velocity: 0.,
        });
        assert_eq!((bird.engine.wheel, bird.engine.bend), (0.7, 0.3));
        // The tail rings exactly as after an ordinary note-off.
        let tail = run(&mut bird, &patch, 24000, &mut last);
        assert_eq!(tail, run(&mut other, &patch, 24000, &mut other_last));
        assert!(tail.0 > 0.01, "{tail:?}");
    }
    #[test]
    fn all_notes_off_releases_sustained_notes() {
        let mut bird = Bird::default();
        let patch = Patch::default();
        cc(&mut bird, 0, 64, 1.);
        note_on(&mut bird, 0, 50);
        bird.handle(NoteEvent::NoteOff {
            timing: 0,
            voice_id: None,
            channel: 0,
            note: 50,
            velocity: 0.,
        });
        cc(&mut bird, 0, 123, 0.);
        run(&mut bird, &patch, 48000 * 6, &mut 0.);
        bird.engine.report_voices(&bird.shared);
        assert_eq!(bird.shared.voices.load(Ordering::Relaxed), 0);
        // The pedal is still down, and still holds the next note.
        assert!(bird.sustain[0]);
    }
    #[test]
    fn all_sound_off_silences_without_a_click() {
        let (mut bird, patch, mut last) = playing();
        let (_, before) = run(&mut bird, &patch, 4800, &mut last);
        cc(&mut bird, 0, 120, 0.);
        cc(&mut bird, 1, 120, 0.);
        let (_, step) = run(&mut bird, &patch, 2400, &mut last);
        assert!(step < before * 1.5, "step {step}, before {before}");
        let (peak, _) = run(&mut bird, &patch, 48000, &mut last);
        assert!(peak < 1e-4, "still sounding at {peak}");
        assert_eq!((bird.engine.wheel, bird.engine.bend), (0.7, 0.3));
        note_on(&mut bird, 0, 50);
        assert!(run(&mut bird, &patch, 24000, &mut last).0 > 0.01);
    }
    #[test]
    fn preset_ids_are_the_host_parameter_ids() {
        let params = BirdParams::default();
        let map = params.param_map();
        assert!(map.len() >= crate::controls::N);
        for (i, (id, _, _)) in map.iter().take(crate::controls::N).enumerate() {
            assert_eq!(crate::controls::param_id(i), *id);
        }
    }
    #[test]
    fn fx_chain_processes_cleanly_and_empty_is_transparent() {
        let mut dry_bird = Bird::default();
        let mut fx_bird = Bird::default();
        let patch = Patch::default();
        let clock = fx::Clock {
            tempo: 120.,
            beat: Some(0.),
        };
        dry_bird.engine.set_fx(&fx::FxPatch::default(), clock);
        // Diode -> Delay -> Reverb
        let with_fx = fx::FxPatch {
            slots: [1, 3, 4, 0, 0],
            ..Default::default()
        };
        fx_bird.engine.set_fx(&with_fx, clock);
        note_on(&mut dry_bird, 0, 60);
        note_on(&mut fx_bird, 0, 60);
        let (dry_peak, _) = run(&mut dry_bird, &patch, 4800, &mut 0.);
        let (fx_peak, _) = run(&mut fx_bird, &patch, 4800, &mut 0.);
        assert!(dry_peak > 0.01 && dry_peak <= 0.9);
        assert!(fx_peak > 0.01 && fx_peak <= 0.9, "fx_peak={fx_peak}");
    }
    #[test]
    fn older_states_get_defaults_for_new_parameters() {
        let mut state = PluginState {
            version: "0.3.0".into(),
            params: [("gain".to_string(), ParamValue::F32(-20.))].into(),
            fields: Default::default(),
        };
        Bird::filter_state(&mut state);
        assert_eq!(state.params.len(), crate::controls::N);
        assert!(matches!(state.params["gain"], ParamValue::F32(v) if v == -20.));
        assert!(matches!(state.params["scale_snap"], ParamValue::F32(0.)));
    }
    #[test]
    fn host_defaults_match_the_shared_patch() {
        assert_eq!(
            BirdParams::default().patch().values,
            crate::controls::Patch::default().values
        );
    }
}
