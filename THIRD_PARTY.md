# Third-party components

- NIH-plug: ISC. Pinned to de421011f41a6d10fc8c7a6084e4f4dee0143683. https://github.com/robbert-vdh/nih-plug
- nih_plug_egui: ISC, vendored from the same commit with local resize fixes. See `vendor/nih_plug_egui/LICENSE` and `vendor/nih_plug_egui/BIRD-PATCH.md`.
- The AU (macOS): the clap-wrapper crate 0.3.1 (MIT or Apache-2.0), which compiles free-audio clap-wrapper (MIT), the CLAP headers (MIT), Apple's AudioUnitSDK (Apache-2.0) and ghc::filesystem (MIT). https://github.com/free-audio/clap-wrapper
- vst3-sys (selected by NIH-plug): GPL-3.0. https://github.com/robbert-vdh/vst3-sys
- egui / eframe: MIT or Apache-2.0. https://github.com/emilk/egui
- egui-baseview / baseview: MIT or Apache-2.0. Patched copies in `vendor/`. See the pinned dependency sources for their exact license files.
- CPAL: Apache-2.0. https://github.com/RustAudio/cpal
- serde_json: MIT OR Apache-2.0. https://github.com/serde-rs/json
- hound: Apache-2.0. https://github.com/ruuda/hound
- MTS-ESP client SDK: permissive ODDSound license, vendored at commit f214739b8832e7f297cb9970d0c0efbf783f1462. https://github.com/ODDSound/MTS-ESP. Original sources and license are in `vendor/mts-esp/`; the optional shared libMTS runtime is installed separately.

- Space Mono 400 (latin subset), by Colophon Foundry: `assets/fonts/space-mono-latin-400-normal.ttf`, built into the editor for the SpaceKidLabs logo. SIL Open Font License 1.1 (https://openfontlicense.org/open-font-license-official-text/).

The interface uses egui's bundled fonts:

- Ubuntu Light: Ubuntu Font Licence 1.0
- Noto Emoji: SIL Open Font License 1.1
- Hack: MIT, with parts under the Bitstream Vera licence
- emoji-icon-font: MIT

These are the main components. [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) lists every library compiled into the plug-ins, with the licence texts; `scripts/third-party-licenses.py` writes it. eframe and CPAL are used only by the standalone app, which isn't in the installer, and hound only by the demo renderers. No proprietary graphics or font files are included.
