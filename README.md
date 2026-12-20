# BIRD

A semi-modular waveguide synthesizer plug-in for macOS (VST3, CLAP and AU). It combines tuned waveguides with morphing modal bodies, continuous and particle excitation, per-voice timbre modulation and MTS-ESP microtonal tuning.

![BIRD front page](assets/bird-front.png)

Watch and listen: [BIRD playing Satie's Gnossienne No. 1](https://www.youtube.com/watch?v=eVLXl1VvUfA).

## Install

You need a Mac with macOS 11 or later (Apple Silicon or Intel) and a DAW that hosts VST3, CLAP or AU instruments (AU is for Logic Pro and GarageBand).

1. Download `BIRD-<version>-universal.pkg` from [Releases](https://github.com/SpacekidLabs/bird-synth/releases).
2. Open it. The installer isn't signed with an Apple developer certificate, so macOS blocks it the first time. Open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**. On macOS 14 or earlier you can instead right-click the file and choose **Open**.
3. Restart your DAW or rescan its plug-ins. BIRD shows up as an instrument, by *SpaceKidLabs*.

It installs these three plug-ins and nothing else:

- `/Library/Audio/Plug-Ins/VST3/BIRD.vst3`
- `/Library/Audio/Plug-Ins/CLAP/BIRD.clap`
- `/Library/Audio/Plug-Ins/Components/BIRD.component` (AU)

**To uninstall**, delete those three files and restart your DAW.

### What's in the release

This page describes 0.6.3. New since 0.6.2:

- An AU (Audio Unit) version, so BIRD runs in Logic Pro and GarageBand. The installer puts `BIRD.component` in `/Library/Audio/Plug-Ins/Components` next to the VST3 and CLAP. The sound and the parameters are unchanged.

Fixed in 0.6.2, since 0.6.1, on Windows:

- Presets save. Windows has no home-folder setting, so the preset folder was missing and every save failed; your presets now go to `%APPDATA%\Audio\Presets\SpaceKidLabs\BIRD`.
- You can type a preset name. The window now takes the keyboard while you edit a name and gives it back to your DAW when you're done, so the spacebar and the computer keyboard still reach the DAW the rest of the time.

On macOS 0.6.2 worked the same as 0.6.1, and the sound and the parameters are unchanged.

New in 0.6.1, since 0.6.0:

- When a newer version is out, a banner at the bottom of the window says so and links to its release page. It checks spacekidlabs.com at most once a day, never while the audio runs, and shows nothing when you're offline. **Not now** hides it until the next version; **Stop checking** turns it off.

The sound and the parameters are the same as 0.6.0.

New in 0.6.0, since 0.5.0:

- A resizable window: drag the grip in the bottom-right corner. An outline and the new size show while you drag, and the window resizes when you let go. It keeps its shape, from 960 to 2360 pixels wide, and the size is saved with your project

The sound is the same as 0.5.0, so projects made with 0.5.0 sound the same.

New in 0.5.0, since 0.4.0:

- Bodies with more modes and a decay for each material; a tube with the odd harmonics of a closed pipe
- Bow, jet and reed listen to both bodies, and respond to each material in its own way
- Nine more factory patches: struck, plucked and microtonal
- A denser reverb with pre-delay
- A clean output limiter that hears 1.5 ms ahead. The host is told about that delay and can compensate for it; when you play live, it adds to your latency

The parameters are the same 70 with the same IDs, so projects made with 0.4.0 load with their settings, but they **sound different and can change in level**. Keep 0.4.0 for a project whose sound must not change.

## Tested with

| Host | Format | Result |
| --- | --- | --- |
| Ableton Live (macOS) | VST3 | 0.6.0's resizing and 0.5.0 were tested there by hand. 0.3.1 works: presets, automation, save and reopen, pitch bend, mod wheel, sustain, pressure and MTS-ESP |

The CLAP is checked by an automated smoke test, but hasn't been tried in a CLAP host yet. Reports from other DAWs are welcome.

## Not supported

- MPE
- Tempo-synced LFOs (they run freely in Hz)
- Loading Scala files, and MIDI tuning SysEx (use an [MTS-ESP](#mts-esp-microtonal-tuning) master for tunings)
- Windows and Linux: no builds yet

## Start here

Load **Chromatic Weather**, **Molten Glass**, **Breathing Circuit**, or **Dust Cathedral** and hold a note. These are sustained evolving instruments, with different excitation and resonance behavior. Play with MIDI in your DAW, or with the computer keys **A W S E D F T G Y H U J K** (**Z** and **X** change the octave).

- **Macros:** *Strike or sustain* sets the energy and scales both decays; *Material* goes through all six bodies, with B keeping its distance from A; *Movement* sets the motion and scales its rate. They move the ordinary controls, so a host records those.
- **Front page:** the signal path, from the exciter through bodies A and B to the output. The bars of a body are its partials.
- **Velocity:** harder notes are brighter, shorter in contact and struck nearer the edge, without any routing. A Velocity route to brightness, position or FM index takes the place of that part.
- **Release:** note-off puts a damper on the bodies, so a note ends like a touched string or bell, highs first. Short values damp harder; the longest, *Ring out*, leaves the bodies alone.
- **Advanced:** every control, and eight bipolar modulation routes with nine sources and fifteen targets. A route at zero is off.
- **FX:** a rack of five slots after the output, empty until you add an effect.
- Drag a bar or click in it; Shift gives fine steps, double-click resets.

## FX

The **FX** page is a rack of five slots that the sound goes through after Output, before the limiter. It starts empty. Click an empty slot and pick one of SpaceKidLabs' five free signature effects; each one can be in the rack once.

![BIRD FX page](assets/bird-fx.png)

| Effect | Modes | Bars |
| --- | --- | --- |
| Diode | GE-LED, SI-SI, GE-GE, LED-LED, SI-GE (which diodes clip each side) | Drive, Cap, Bias, Blend |
| Phaser | Free, Sync (to the host tempo), Hits | Depth, Centre, Feedback, Drift |
| Chorus | Golden, Plain | Rate, Depth, Width, Age |
| Delay | Tape, BBD, Dub, Reverse, Bounce; the time is a note value at the host tempo | Time, Feedback, Tone, Width |
| Reverb | Room, Hall, Room Hall, Spring A, Spring B, Bloom, Moving | Decay, Pre-delay, Tone, Drive |

Every strip also has **Mix**. The dot in a strip's header turns it off and on, × takes it out, and dragging a strip by its number moves it to another slot. The rack is saved with your session and in your saved sounds. Factory sounds don't change it, so you can step through them with your effects on.

## Presets

Click the preset name to open the menu. Factory sounds change only the synth; a sound you save keeps the FX rack with it. The factory sounds are nine textures, nine struck or plucked sounds and three for microtonal playing: the upper modes of *Scale Bells* and *Scale Plate* follow the MTS-ESP master's scale, and *Odd Harp* has odd harmonics only. **Save sound…** stores the current sound in *Your sounds*; saving under a taken name asks before replacing it, and the × on a row deletes its file after asking.

Each preset is one `.birdpreset` file in `~/Library/Audio/Presets/SpaceKidLabs/BIRD` (**Show folder** opens it). To share one, send the file; to add one, put it in that folder and reopen the menu. Files from older versions load, with new parameters at their defaults.

**Dice** rolls a new sound inside musical ranges. *Keep when rolling* on the Advanced page locks the exciter, bodies, motion or output; the output level never changes. **Back** returns to the sound before the roll.

## MTS-ESP microtonal tuning

BIRD automatically follows an active MTS-ESP master (for example, MTS-ESP Mini). Install the shared library using the
[official MTS-ESP installers](https://github.com/ODDSound/MTS-ESP/tree/main/libMTS),
then start BIRD and load a tuning in your master. If you install the library while
BIRD or your DAW is open, restart it so the client can discover the library.
**MTS-ESP connected** shows under the level meter when a master is available.

New notes use the master's frequencies and keyboard mapping; unmapped notes are
ignored. Held and sustained notes, including release tails, follow tuning changes
once per audio block. MIDI channels use their corresponding tuning tables;
the computer keyboard uses MIDI channel 16. Body tuning, pitch modulation
and pitch bend remain relative to the tuned frequency. Without a master, BIRD uses
A4 = 440 Hz equal temperament. Disconnecting the master also retunes active voices
back to equal temperament. Tuning is supplied by the master, not saved in BIRD's
preset. **Scale snap** (*Snap to MTS-ESP scale*) on the Advanced page moves the upper modes of the modal bodies
toward the nearest pitches of the master's scale, so a tuning sounds consonant with its
own timbre. The fundamental stays put, and without a master it does nothing. Direct Scala file loading and MIDI tuning SysEx are not included.

## What makes the sound

| Section | Behavior |
| --- | --- |
| String / Tube | Fractional-delay waveguide loops with frequency-specific phase compensation |
| Plate / Membrane / Bell / Crystal | Distinct resonator banks of 12 to 32 modes, with independently decaying partials and continuously adjustable structure |
| Body morph | Crossfade each model into its neighbor; first-mode frequency stays anchored while the upper spectrum changes |
| Spectral scan | Shift energy toward different groups of upper modes |
| Excitation | Pluck, stick-slip bow, air jet, impulse, FM, windowed granular bursts, random dust impulses, a reed that shuts under pressure |
| Energy | Maintain excitation after the initial attack; bow force, breath and lip pressure on the exciters that listen to the body; particle density sets the rate of new events |
| Reactions | Wavefolding, cross-ring modulation, parallel/serial/feedback signal paths, and vowel-like formant filtering |
| Motion | Two LFOs, a separate timbre-decay envelope, smoothed per-voice random motion, velocity, pressure and key tracking |
| Routing | 8 bipolar routes × 9 sources × 15 destinations; timbral motion does not implicitly route into pitch |
| Output | Low-pass, eight-line reverb with diffusion (Size sets its decay and pre-delay; the top dies first), width, output gain and a limiter that hears 1.5 ms ahead |
| Performance | 12 voices, repeated notes strike the ringing body, sustain, ±2-semitone pitch bend, mod wheel, channel/polyphonic pressure; a thirteenth note replaces the quietest releasing voice, or else the oldest |
| FX | A five-slot rack of SpaceKidLabs' free signature effects (Diode, Phaser, Chorus, Delay, Reverb) after Output and before the limiter |
| Host | VST3 / CLAP / AU, 70 automatable synth parameters plus 35 for the FX rack, DAW state persistence |

These modal families use designed spectra rather than measurements of particular physical objects. The FM and folding stages are creative sound generators, not a claim of fully band-limited nonlinear processing. LFOs are free-running in Hz; only the FX Delay and the Phaser's Sync mode follow the host tempo. There is no MPE. Pitch bend and mod wheel are global. The formant and output filters receive the average active-voice modulation depth.

The audio thread uses preallocated state and no locks or per-sample allocations. Meter data use atomics. Pole updates are smoothed and modal amplitudes are limited radially. The small body/exciter diagrams illustrate the model; the output scope displays audio samples.

## Build from source

Needs a recent stable Rust and a C++ compiler for the bundled MTS-ESP client.

```sh
cargo test
cargo build --release
/usr/bin/python3 scripts/bundle-macos.py
/usr/bin/python3 scripts/validate-plugin.py
cargo run --release --bin bird
cargo run --release --bin render_textures
scripts/make-pkg.sh
```

The macOS bundler creates `dist/BIRD.app`, `dist/BIRD.vst3`, `dist/BIRD.clap` and `dist/BIRD.component` (the AU: the same library, whose AUv2 entry point the clap-wrapper crate adds) with local ad-hoc signatures for the build machine's architecture. `bundle-macos.py --universal` instead builds only the VST3, CLAP and AU for Apple Silicon and Intel (both Rust targets must be installed: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`), and `scripts/make-pkg.sh` packages those as `dist/pkg/BIRD-<version>-universal.pkg`. Nothing is notarized. Other platforms require their own packaging and host validation. NIH-plug and the resolved dependency graph are pinned in Cargo.lock. Run `python3 scripts/third-party-licenses.py` after changing dependencies and `python3 scripts/generate-params.py` after adding controls; existing parameter IDs must stay stable.

`render_textures` writes eight seven-second held-note demonstrations under `dist/demos/`, reports their audio levels, and times a twelve-voice render. This is an offline performance observation, not a real-time deadline guarantee. It keeps equal temperament for reproducible output.

The native CLAP smoke host (`validate-plugin.py`) validates lifecycle, parameter count, stereo audio, event timing and state save/load. VST3 factory export is checked; the build is not certified across all DAWs.

To try a build, copy `dist/BIRD.vst3` into `~/Library/Audio/Plug-Ins/VST3/` `dist/BIRD.clap` into `~/Library/Audio/Plug-Ins/CLAP/` or `dist/BIRD.component` into `~/Library/Audio/Plug-Ins/Components/`, then restart the DAW. The bundler itself doesn't install anything.

### Standalone app

For development, `cargo run --release --bin bird` opens BIRD as an app. It isn't part of the installer. It uses the default audio output and plays from the keys **A W S E D F T G Y H U J K**, not external MIDI devices. It follows an MTS-ESP master like the plug-ins do.

## Source

- `src/dsp.rs`: voices, waveguide tuning, envelopes, signal interaction and processing
- `src/timbre.rs`: modal banks, particle/FM excitation and formant filter
- `src/controls.rs`: parameter map and twenty-one factory patches
- `src/dice.rs`: random patches with locked sections
- `src/presets.rs`: user preset files
- `src/space.rs`: reverb
- `src/parameters.rs`: generated host parameter declarations
- `src/editor.rs`: native custom egui interface
- `src/macros.rs`: the front page's macros
- `src/plugin.rs`: VST3/CLAP lifecycle, automation and MIDI
- `tests/`: pointer/keyboard interaction, audio behavior and factory patch levels

The modal-bank approach follows the general parallel-resonator technique described in Julius O. Smith's [Physical Audio Signal Processing](https://www.dsprelated.com/freebooks/pasp/Modal_Expansion.html). Additional implementation references: [Faust physical modelling library](https://faustlibraries.grame.fr/libs/physmodels/), [NIH-plug](https://github.com/robbert-vdh/nih-plug), [egui](https://github.com/emilk/egui), [CPAL](https://github.com/RustAudio/cpal). No upstream model coefficient tables or proprietary assets were copied.

## License

Copyright (C) 2026 BIRD contributors. GPL-3.0-or-later (version 3 or, at your option, any later version), without any warranty. See [LICENSE](LICENSE). What BIRD is built with is in [THIRD_PARTY.md](THIRD_PARTY.md), and the full licence texts are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). Both are inside each plug-in from 0.3.1 on.
