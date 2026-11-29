# BIRD 0.3 — Waveguide Laboratory

A semi-modular Rust instrument combining tuned waveguides with morphing modal bodies, continuous and particle excitation, and per-voice timbre modulation. The native interface is shared by the VST3, CLAP and standalone app.

![BIRD Evolution interface](assets/bird-evolution.png)

## Install (macOS)

Download `BIRD-<version>-universal.pkg` from [Releases](https://github.com/SpacekidLabs/bird-synth/releases) and open it. It runs on Apple Silicon and Intel (macOS 11 or later) and installs only the plug-ins:

- `/Library/Audio/Plug-Ins/VST3/BIRD.vst3`
- `/Library/Audio/Plug-Ins/CLAP/BIRD.clap`

The installer isn't signed by an Apple developer yet, so macOS refuses to open it the first time: right-click it and choose **Open**, or allow it in **System Settings → Privacy & Security**. After that, DAWs load the plug-ins without further warnings. Restart or rescan your DAW; BIRD shows up as an instrument. MTS-ESP is optional (see below).

## Start here

Load **Chromatic Weather**, **Molten Glass**, **Breathing Circuit**, or **Dust Cathedral** and hold a note. These are sustained evolving instruments, with different excitation and resonance behavior. Open **Evolution** to reshape the sound while it plays.

- **Instrument:** eight excitation types, two body models, tuning, damping, decay, stereo space and output. Click the circular arrow beside a body name to select another model.
- **Evolution:** energy, particle density, FM ratio/index, exciter morph, wavefolding, body morph, modal structure, spectral scan, cross-ring modulation, vowel/formant filtering, LFO 2, random-motion rate and the timbre envelope.
- **Patch Bay:** eight bipolar routes, nine sources and fifteen targets. Use the dropdowns or click a source jack followed by a destination. If every slot is occupied, a new cable replaces slot eight. Zero amount disconnects a route.
- Drag knobs vertically; Shift gives fine adjustment, double-click resets. The instrument page shows four routing slots at a time; use the ROUTES 1–4 / 5–8 button to switch pages.
- Play using MIDI in your DAW, the on-screen keyboard, or **A W S E D F T G Y H U J K**. The standalone app uses the default audio output and currently supports computer/on-screen keys rather than external MIDI devices.

## MTS-ESP microtonal tuning

VST3, CLAP and the standalone app automatically follow an active MTS-ESP master
(for example, MTS-ESP Mini). Install the shared library using the
[official MTS-ESP installers](https://github.com/ODDSound/MTS-ESP/tree/main/libMTS),
then start BIRD and load a tuning in your master. If you install the library while
BIRD or your DAW is open, restart it so the client can discover the library.
The footer shows **MTS-ESP CONNECTED** when a master is available.

New notes use the master's frequencies and keyboard mapping; unmapped notes are
ignored. Held and sustained notes, including release tails, follow tuning changes
once per audio block. MIDI channels use their corresponding tuning tables;
the computer/on-screen keyboard uses MIDI channel 16. Body tuning, pitch modulation
and pitch bend remain relative to the tuned frequency. Without a master, BIRD uses
A4 = 440 Hz equal temperament. Disconnecting the master also retunes active voices
back to equal temperament. Tuning is supplied by the master, not saved in BIRD's
preset. Direct Scala file loading and MIDI tuning SysEx are not included.

Offline demo renderers keep equal temperament for reproducible output. Building
requires a C++ compiler for the bundled official MTS-ESP client; the shared MTS
library is optional at runtime.

## What makes the sound

| Section | Behavior |
| --- | --- |
| String / Tube | Fractional-delay waveguide loops with frequency-specific phase compensation |
| Plate / Membrane / Bell / Crystal | Distinct twelve-mode resonator banks, with independently decaying partials and continuously adjustable structure |
| Body morph | Crossfade each model into its neighbor; first-mode frequency stays anchored while the upper spectrum changes |
| Spectral scan | Shift energy toward different groups of upper modes |
| Excitation | Pluck, bow, breath, impulse, FM, windowed granular bursts, random dust impulses, reed-like drive |
| Energy | Maintain excitation after the initial attack; particle density sets the rate of new events |
| Reactions | Wavefolding, cross-ring modulation, parallel/serial/feedback signal paths, and vowel-like formant filtering |
| Motion | Two LFOs, a separate timbre-decay envelope, smoothed per-voice random motion, velocity, pressure and key tracking |
| Routing | 8 bipolar routes × 9 sources × 15 destinations; timbral motion does not implicitly route into pitch |
| Output | Low-pass, four-line stereo diffusion, width and output gain |
| Performance | 12 voices, sustain, ±2-semitone pitch bend, mod wheel, channel/polyphonic pressure, oldest-voice stealing |
| Host | VST3 / CLAP, 69 automatable parameters, DAW state persistence |

These modal families use designed spectra rather than measurements of particular physical objects. The FM and folding stages are creative sound generators, not a claim of fully band-limited nonlinear processing. LFOs are free-running in Hz; there is no tempo sync or MPE. Pitch bend and mod wheel are global. The formant and output filters receive the average active-voice modulation depth.

The audio thread uses preallocated state and no locks or per-sample allocations. Meter data use atomics. Pole updates are smoothed and modal amplitudes are limited radially. The small body/exciter diagrams illustrate the model; the output scope displays audio samples.

## Build and validate

```sh
cargo test
cargo build --release
/usr/bin/python3 scripts/bundle-macos.py
/usr/bin/python3 scripts/validate-plugin.py
cargo run --release --bin bird
cargo run --release --bin render_textures
scripts/make-pkg.sh
```

The macOS bundler creates `dist/BIRD.app`, `dist/BIRD.vst3` and `dist/BIRD.clap` with local ad-hoc signatures for the build machine's architecture. `bundle-macos.py --universal` instead builds only the VST3 and CLAP for Apple Silicon and Intel (both Rust targets must be installed: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`), and `scripts/make-pkg.sh` packages those as `dist/pkg/BIRD-<version>-universal.pkg`. Nothing is notarized. Other platforms require their own packaging and host validation. NIH-plug and the resolved dependency graph are pinned in Cargo.lock. Run `python3 scripts/generate-params.py` after adding controls; existing parameter IDs must stay stable.

`render_textures` writes eight seven-second held-note demonstrations under `dist/demos/`, reports their audio levels, and times a twelve-voice render. This is an offline performance observation, not a real-time deadline guarantee. The native CLAP smoke host validates lifecycle, parameter count, stereo audio, event timing and state save/load. VST3 factory export is checked; the build is not certified across all DAWs.

Install VST3 into `~/Library/Audio/Plug-Ins/VST3/BIRD.vst3`, or CLAP into `~/Library/Audio/Plug-Ins/CLAP/BIRD.clap`. The bundler itself does not install anything. Restart the DAW after updating a loaded binary, then select a new factory preset to hear the new engine recipes. Existing sessions retain their saved parameter values; 0.2 expands model/routing selector ranges and changes the Plate model, so it is not a sound-identical replacement for earlier projects. The previous installed build is preserved under `dist/backups/` when installed by this task.

## Source

- `src/dsp.rs`: voices, waveguide tuning, envelopes, signal interaction and processing
- `src/timbre.rs`: modal banks, particle/FM excitation and formant filter
- `src/controls.rs`: parameter map and twelve factory patches
- `src/parameters.rs`: generated host parameter declarations
- `src/editor.rs`: native custom egui interface
- `src/plugin.rs`: VST3/CLAP lifecycle, automation and MIDI
- `tests/`: pointer/keyboard interaction and audio behavior regressions

The modal-bank approach follows the general parallel-resonator technique described in Julius O. Smith's [Physical Audio Signal Processing](https://www.dsprelated.com/freebooks/pasp/Modal_Expansion.html). Additional implementation references: [Faust physical modelling library](https://faustlibraries.grame.fr/libs/physmodels/), [NIH-plug](https://github.com/robbert-vdh/nih-plug), [egui](https://github.com/emilk/egui), [CPAL](https://github.com/RustAudio/cpal). No upstream model coefficient tables or proprietary assets were copied.

GPL-3.0-or-later; see LICENSE and THIRD_PARTY.md.
