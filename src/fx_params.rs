//! The FX tab's host parameters: one nested group per effect, kept out of
//! src/parameters.rs because scripts/generate-params.py writes that file.
use crate::{fx, parameters::BirdParams};
use nih_plug::prelude::*;
use std::sync::Arc;

#[derive(Params)]
pub(crate) struct FxParams {
    #[id = "on"]
    pub(crate) on: BoolParam,
    #[id = "mode"]
    pub(crate) mode: IntParam,
    #[id = "k1"]
    pub(crate) k1: FloatParam,
    #[id = "k2"]
    pub(crate) k2: FloatParam,
    #[id = "k3"]
    pub(crate) k3: FloatParam,
    #[id = "k4"]
    pub(crate) k4: FloatParam,
    #[id = "mix"]
    pub(crate) mix: FloatParam,
}

impl FxParams {
    pub(crate) fn new(i: usize) -> Self {
        let s = &fx::SPECS[i];
        let fx_name = fx::display_name(i);
        let knob = |j: usize| {
            let k = s.knobs[j];
            let fmt = k.fmt;
            let mut p = FloatParam::new(
                format!("{fx_name} {}", fx::display_knob(i, j)),
                k.def,
                fx::knob_range(&k),
            )
            .with_smoother(SmoothingStyle::Linear(30.))
            .with_value_to_string(Arc::new(move |v| fx::text(fmt, v)));
            if k.step > 0. {
                p = p.with_step_size(k.step);
            }
            p
        };
        let mode_count = s.modes.len();
        Self {
            on: BoolParam::new(format!("{fx_name} on"), true),
            mode: IntParam::new(
                format!("{fx_name} mode"),
                s.def_mode as i32,
                IntRange::Linear {
                    min: 0,
                    max: mode_count as i32 - 1,
                },
            )
            .with_value_to_string(Arc::new(move |v| {
                fx::display_mode(i, (v.max(0) as usize).min(mode_count - 1)).to_string()
            })),
            k1: knob(0),
            k2: knob(1),
            k3: knob(2),
            k4: knob(3),
            mix: FloatParam::new(
                format!("{fx_name} Mix"),
                s.mix,
                FloatRange::Linear { min: 0., max: 100. },
            )
            .with_smoother(SmoothingStyle::Linear(30.))
            .with_step_size(0.1)
            .with_unit(" %"),
        }
    }

    pub(crate) fn knob(&self, j: usize) -> &FloatParam {
        [&self.k1, &self.k2, &self.k3, &self.k4][j]
    }
}
impl BirdParams {
    /// Reads the FX tab state for the UI (unsmoothed current values).
    pub(crate) fn fx_patch_ui(&self) -> fx::FxPatch {
        let slots = self
            .fx_slots
            .read()
            .map(|s| fx::clean_slots(*s))
            .unwrap_or([0; fx::SLOTS]);
        let settings = std::array::from_fn(|i| {
            let f = &self.fx[i];
            fx::Setting {
                on: f.on.value(),
                mode: (f.mode.value().max(0) as usize).min(fx::SPECS[i].modes.len() - 1),
                k: std::array::from_fn(|j| f.knob(j).value()),
                mix: f.mix.value(),
            }
        });
        fx::FxPatch { slots, settings }
    }
    /// Reads the FX tab state on the audio thread, advancing parameter smoothers by `steps`.
    pub(crate) fn fx_patch_audio(&self, steps: u32) -> fx::FxPatch {
        let slots = self
            .fx_slots
            .try_read()
            .map(|s| fx::clean_slots(*s))
            .unwrap_or([0; fx::SLOTS]);
        let settings = std::array::from_fn(|i| {
            let f = &self.fx[i];
            fx::Setting {
                on: f.on.value(),
                mode: (f.mode.value().max(0) as usize).min(fx::SPECS[i].modes.len() - 1),
                k: std::array::from_fn(|j| f.knob(j).smoothed.next_step(steps)),
                mix: f.mix.smoothed.next_step(steps),
            }
        });
        fx::FxPatch { slots, settings }
    }
}
