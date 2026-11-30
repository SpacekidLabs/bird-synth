# Third-party components

- NIH-plug: ISC. Pinned to de421011f41a6d10fc8c7a6084e4f4dee0143683. https://github.com/robbert-vdh/nih-plug
- vst3-sys (selected by NIH-plug): GPL-3.0. https://github.com/robbert-vdh/vst3-sys
- egui / eframe: MIT or Apache-2.0. https://github.com/emilk/egui
- egui-baseview / baseview: MIT or Apache-2.0. See the pinned dependency sources for their exact license files.
- CPAL: Apache-2.0. https://github.com/RustAudio/cpal
- serde_json: MIT OR Apache-2.0. https://github.com/serde-rs/json
- hound: Apache-2.0. https://github.com/ruuda/hound
- MTS-ESP client SDK: permissive ODDSound license, vendored at commit f214739b8832e7f297cb9970d0c0efbf783f1462. https://github.com/ODDSound/MTS-ESP. Original sources and license are in `vendor/mts-esp/`; the optional shared libMTS runtime is installed separately.

The lockfile records the complete dependency graph. Upstream source distributions carry their license texts and copyright notices. No proprietary graphics or font files are included; the interface is drawn with egui's bundled fonts and vector geometry.
