//! Custom-drawn egui interface shared by the VST3/CLAP editor and standalone app.
use crate::controls::{
    self, Control, Patch, Shared, MODEL_NAMES, PRESET_GROUPS, PRESET_NAMES, ROUTES, SHAPE_NAMES,
    SPECS,
};
use crate::dice::Dice;
use crate::macros::{Macro, MACROS};
use crate::presets::{Library, SaveError};
use crate::timbre;
use crate::update_check::{BannerStyle, UpdateCheck};
use nih_plug_egui::egui::*;
use nih_plug_egui::EguiState;
use std::f32::consts::{PI, TAU};
use std::sync::{atomic::Ordering, Arc};

pub const WIDTH: f32 = 1180.;
pub const HEIGHT: f32 = 720.;
/// The smallest standalone window.
pub const MIN_WIDTH: f32 = 960.;
pub const MIN_HEIGHT: f32 = 645.;
/// The plugin window's width range; its height keeps the 1180:720 shape.
const MIN_PLUGIN_WIDTH: f32 = 960.;
const MAX_PLUGIN_WIDTH: f32 = 2360.;
/// The plugin window size for a wanted width, in the editor's shape and within the limits.
pub fn window_size_for(width: f32) -> (u32, u32) {
    let width = width.clamp(MIN_PLUGIN_WIDTH, MAX_PLUGIN_WIDTH);
    (
        width.round() as u32,
        (width * HEIGHT / WIDTH).round() as u32,
    )
}
/// A grip in the plugin window's bottom-right corner. Dragging it shows the new size;
/// letting go asks the host for it. The window doesn't change while the pointer is down,
/// because hosts answer a resize at different times and some (Live) keep the bottom edge
/// rather than the top, so the pointer's place in the view would jump with every step.
/// Only the horizontal drag counts; the editor's shape gives the height.
fn resize_corner(ctx: &Context, state: &EguiState) {
    let size = 18.;
    let screen = ctx.screen_rect();
    let corner = Rect::from_min_size(screen.max - vec2(size, size), vec2(size, size));
    Area::new(Id::new("resize_corner"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let response = ui.interact(corner, Id::new("resize_grip"), Sense::drag());
            let grab = Id::new("resize_grab");
            let mut wanted = None;
            if let Some(pointer) = response.interact_pointer_pos() {
                // The window starts at 0, 0, and its points are window pixels.
                if response.drag_started() {
                    // Where on the grip the drag began, so the size follows the pointer.
                    let offset = state.size().0 as f32 - pointer.x;
                    ctx.data_mut(|d| d.insert_temp(grab, offset));
                }
                let offset = ctx.data(|d| d.get_temp::<f32>(grab)).unwrap_or_default();
                wanted = Some(window_size_for(pointer.x + offset));
            }
            let painter = ui.painter();
            if let Some((w, h)) = wanted.filter(|_| response.dragged()) {
                // The new size, as an outline (it may reach past the window) and in numbers.
                let outline = Rect::from_min_size(screen.min, vec2(w as f32, h as f32));
                painter.rect_stroke(
                    outline.shrink(1.),
                    6,
                    Stroke::new(2., INK),
                    StrokeKind::Inside,
                );
                let label = format!("{w} × {h}  ·  {:.0}%", w as f32 / WIDTH * 100.);
                let at = outline.max.min(screen.max) - vec2(28., 28.);
                let text = painter.layout_no_wrap(label, FontId::proportional(15.), INK);
                let back = Rect::from_min_size(at - text.size(), text.size()).expand(6.);
                painter.rect_filled(back, 4, PANEL);
                painter.rect_stroke(back, 4, Stroke::new(1., INK), StrokeKind::Inside);
                painter.galley(back.min + vec2(6., 6.), text, INK);
            }
            if response.drag_stopped() {
                if let Some(wanted) = wanted.filter(|&w| w != state.size()) {
                    state.set_requested_size(wanted);
                }
            }
            if response.hovered() || response.dragged() {
                ctx.set_cursor_icon(CursorIcon::ResizeNwSe);
            }
            let color = if response.hovered() || response.dragged() {
                INK
            } else {
                MUTED
            };
            for i in 1..=3 {
                let d = i as f32 * 4.;
                painter.line_segment(
                    [corner.max - vec2(d + 3., 3.), corner.max - vec2(3., d + 3.)],
                    Stroke::new(1.5, color),
                );
            }
        });
}
pub(crate) const BG: Color32 = Color32::from_rgb(230, 234, 232);
pub(crate) const PANEL: Color32 = Color32::from_rgb(248, 250, 249);
pub(crate) const INK: Color32 = Color32::from_rgb(24, 33, 30);
pub(crate) const MUTED: Color32 = Color32::from_rgb(74, 85, 81);
pub(crate) const LINE: Color32 = Color32::from_rgb(213, 220, 217);
const SLATE: Color32 = Color32::from_rgb(61, 74, 69);
const BODY_A: Color32 = Color32::from_rgb(166, 54, 10);
const BODY_B: Color32 = Color32::from_rgb(31, 95, 139);
pub(crate) const HOVER: Color32 = Color32::from_rgb(66, 73, 66);
pub(crate) const ON_INK: Color32 = Color32::from_rgb(160, 175, 168);
pub(crate) const WARM: Color32 = Color32::from_rgb(255, 150, 100);

/// The fonts are macOS's own; elsewhere egui's are used. "Monospace" is the bold face.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    if let Ok(file) = std::fs::read("/System/Library/Fonts/Avenir Next Condensed.ttc") {
        for (name, index, family) in [
            ("medium", 5, FontFamily::Proportional),
            ("bold", 2, FontFamily::Monospace),
        ] {
            let mut data = FontData::from_owned(file.clone());
            data.index = index;
            fonts.font_data.insert(name.into(), Arc::new(data));
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.into());
        }
    }
    // Space Mono, only for the SpaceKidLabs logo.
    fonts.font_data.insert(
        "mono".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/space-mono-latin-400-normal.ttf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Name("mono".into()), vec!["mono".into()]);
    fonts
}

/// The SpaceKidLabs logo: the Lissajous mark, SPACEKID over a spaced-out LABS. `(x, y)` is the
/// mark's left edge at its centre height; `s` scales logo units (the mark is 48 high). Returns its
/// right edge.
fn spacekidlabs(c: &Canvas, x: f32, y: f32, s: f32, ink: Color32) -> f32 {
    let at = c.pt(x, y);
    let k = s * c.s;
    let p = |px: f32, py: f32| pos2(at.x + (px - 16.) * k, at.y + (py - 40.) * k);
    let mark: Vec<Pos2> = (0..=240)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 240.;
            p(40. + 24. * (3. * t).cos(), 40. + 24. * (2. * t).sin())
        })
        .collect();
    c.p.add(Shape::line(mark, Stroke::new(1.25 * c.s, ink)));
    // The first frame runs before the fonts are set.
    let mono = FontFamily::Name("mono".into());
    if !c.p.ctx().fonts(|f| f.families().contains(&mono)) {
        return x + 257. * s;
    }
    let mut right = at.x;
    // (text, size, pitch per letter, baseline), in logo units; Space Mono's advance is 0.612 em.
    for (word, size, track, base) in [("SPACEKID", 32., 0.1, 41.92), ("LABS", 16., 1.15, 61.12)] {
        let pitch = size * (0.612 + track);
        for (i, ch) in word.chars().enumerate() {
            let g =
                c.p.layout_no_wrap(ch.to_string(), FontId::new(size * k, mono.clone()), ink);
            let baseline = g
                .rows
                .first()
                .and_then(|r| r.glyphs.first())
                .map_or(0., |gl| gl.pos.y);
            let pos = p(91.2 + pitch * i as f32, base) - vec2(0., baseline);
            right = right.max(pos.x + g.size().x);
            c.p.galley(pos, g, ink);
        }
    }
    x + (right - at.x) / c.s
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Front,
    Advanced,
    Fx,
}

pub struct EditorState {
    fonts_set: bool,
    page: Page,
    fx_ui: crate::fx_page::FxUiState,
    preset: usize,
    preset_open: bool,
    library: Library,
    /// The loaded user preset; `preset` is the factory patch otherwise.
    user: Option<usize>,
    user_page: usize,
    naming: Option<String>,
    confirm_replace: bool,
    confirm_delete: Option<usize>,
    dice: Option<Dice>,
    locked: [bool; 4],
    /// Patches before each roll, oldest first.
    history: Vec<Patch>,
    modified: bool,
    help: bool,
    status: String,
    /// Where a fine drag stands, and the patch a macro's drag started from.
    drag_value: f32,
    drag_base: Patch,
    /// The open dropdown.
    menu: Option<Control>,
    octave: i8,
    keyboard_notes: u64,
    last_patch: Patch,
    last_fx: crate::fx::FxPatch,
    loaded_this_frame: bool,
    /// The "Update available" banner; only the plugin and the standalone app check.
    update: Option<UpdateCheck>,
}
impl Default for EditorState {
    fn default() -> Self {
        Self {
            fonts_set: false,
            page: Page::Front,
            fx_ui: crate::fx_page::FxUiState::default(),
            preset: 0,
            preset_open: false,
            library: Library::default(),
            user: None,
            user_page: 0,
            naming: None,
            confirm_replace: false,
            confirm_delete: None,
            dice: None,
            locked: [false; 4],
            history: Vec::new(),
            modified: false,
            help: false,
            status: String::new(),
            drag_value: 0.,
            drag_base: Patch::default(),
            menu: None,
            octave: 0,
            keyboard_notes: 0,
            last_patch: Patch::default(),
            last_fx: crate::fx::FxPatch::default(),
            loaded_this_frame: false,
            update: None,
        }
    }
}
const HISTORY: usize = 32;
const USER_ROWS: usize = 10;
/// Where the editor sends parameter edits.
pub trait ParamHost {
    fn begin(&mut self, index: usize);
    fn set(&mut self, index: usize, value: f32);
    fn end(&mut self, index: usize);
    fn fx_set_on(&mut self, fx: usize, on: bool);
    fn fx_set_mode(&mut self, fx: usize, mode: usize);
    fn fx_begin_knob(&mut self, fx: usize, j: usize);
    fn fx_set_knob(&mut self, fx: usize, j: usize, value: f32);
    fn fx_end_knob(&mut self, fx: usize, j: usize);
    fn fx_begin_mix(&mut self, fx: usize);
    fn fx_set_mix(&mut self, fx: usize, value: f32);
    fn fx_end_mix(&mut self, fx: usize);
    fn fx_set_slots(&mut self, slots: [u8; crate::fx::SLOTS]);
}
/// Groups the edits made while the pointer is down into one host gesture per
/// parameter, so a drag is one automation pass and one undo step.
pub struct Gestures {
    open: [bool; controls::N],
    fx_knob_open: [[bool; crate::fx::KNOBS]; crate::fx::N],
    fx_mix_open: [bool; crate::fx::N],
}
impl Default for Gestures {
    fn default() -> Self {
        Self {
            open: [false; controls::N],
            fx_knob_open: [[false; crate::fx::KNOBS]; crate::fx::N],
            fx_mix_open: [false; crate::fx::N],
        }
    }
}
impl Gestures {
    /// Call once per frame with the patch before and after drawing.
    pub fn apply(
        &mut self,
        before: &Patch,
        after: &Patch,
        pointer_down: bool,
        host: &mut impl ParamHost,
    ) {
        for i in 0..controls::N {
            if before.values[i] != after.values[i] {
                if !self.open[i] {
                    host.begin(i);
                    self.open[i] = true;
                }
                host.set(i, after.values[i]);
            }
            if self.open[i] && !pointer_down {
                host.end(i);
                self.open[i] = false;
            }
        }
    }
    /// Call once per frame with the FX patch before and after drawing.
    pub fn apply_fx(
        &mut self,
        before: &crate::fx::FxPatch,
        after: &crate::fx::FxPatch,
        pointer_down: bool,
        host: &mut impl ParamHost,
    ) {
        if before.slots != after.slots {
            host.fx_set_slots(after.slots);
        }
        for i in 0..crate::fx::N {
            let a = &before.settings[i];
            let b = &after.settings[i];
            if a.on != b.on {
                host.fx_set_on(i, b.on);
            }
            if a.mode != b.mode {
                host.fx_set_mode(i, b.mode);
            }
            for j in 0..crate::fx::KNOBS {
                if a.k[j] != b.k[j] {
                    if !self.fx_knob_open[i][j] {
                        host.fx_begin_knob(i, j);
                        self.fx_knob_open[i][j] = true;
                    }
                    host.fx_set_knob(i, j, b.k[j]);
                }
                if self.fx_knob_open[i][j] && !pointer_down {
                    host.fx_end_knob(i, j);
                    self.fx_knob_open[i][j] = false;
                }
            }
            if a.mix != b.mix {
                if !self.fx_mix_open[i] {
                    host.fx_begin_mix(i);
                    self.fx_mix_open[i] = true;
                }
                host.fx_set_mix(i, b.mix);
            }
            if self.fx_mix_open[i] && !pointer_down {
                host.fx_end_mix(i);
                self.fx_mix_open[i] = false;
            }
        }
    }
}
pub(crate) struct Canvas {
    pub(crate) p: Painter,
    pub(crate) origin: Pos2,
    pub(crate) s: f32,
}
impl Canvas {
    pub(crate) fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x * self.s, y * self.s)
    }
    pub(crate) fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pt(x, y), vec2(w * self.s, h * self.s))
    }
    pub(crate) fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color32) {
        self.p.rect_filled(self.rect(x, y, w, h), r * self.s, col);
    }
    pub(crate) fn border(&self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color32) {
        self.p.rect_stroke(
            self.rect(x, y, w, h),
            r * self.s,
            Stroke::new(1.5 * self.s, col),
            StrokeKind::Inside,
        );
    }
    pub(crate) fn write(
        &self,
        x: f32,
        y: f32,
        at: Align2,
        font: FontId,
        text: impl ToString,
        col: Color32,
    ) {
        self.p.text(self.pt(x, y), at, text, font, col);
    }
    pub(crate) fn text(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::proportional(size * self.s);
        self.write(x, y, Align2::LEFT_TOP, font, text, col);
    }
    pub(crate) fn bold(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::monospace(size * self.s);
        self.write(x, y, Align2::LEFT_TOP, font, text, col);
    }
    pub(crate) fn right(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::monospace(size * self.s);
        self.write(x, y, Align2::RIGHT_TOP, font, text, col);
    }
    pub(crate) fn center(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::monospace(size * self.s);
        self.write(x, y, Align2::CENTER_CENTER, font, text, col);
    }
    pub(crate) fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, col: Color32) {
        self.p.line_segment(
            [self.pt(a.0, a.1), self.pt(b.0, b.1)],
            Stroke::new(width * self.s, col),
        );
    }
    pub(crate) fn path(&self, points: Vec<(f32, f32)>, width: f32, col: Color32) {
        self.p.add(Shape::line(
            points.into_iter().map(|(x, y)| self.pt(x, y)).collect(),
            Stroke::new(width * self.s, col),
        ));
    }
    pub(crate) fn hit(
        &self,
        ui: &mut Ui,
        id: impl std::hash::Hash,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        sense: Sense,
    ) -> Response {
        ui.interact(self.rect(x, y, w, h), Id::new(id), sense)
    }
    /// A die showing five: the Dice button.
    fn die(&self, cx: f32, cy: f32, size: f32, col: Color32) {
        let h = size / 2.;
        self.p.rect_stroke(
            self.rect(cx - h, cy - h, size, size),
            4. * self.s,
            Stroke::new(1.6 * self.s, col),
            StrokeKind::Inside,
        );
        let d = size * 0.26;
        for (dx, dy) in [(-d, -d), (d, -d), (0., 0.), (-d, d), (d, d)] {
            self.p
                .circle_filled(self.pt(cx + dx, cy + dy), size * 0.085 * self.s, col);
        }
    }
    /// A floppy disk: the Save button.
    fn floppy(&self, cx: f32, cy: f32, size: f32, col: Color32) {
        let h = size / 2.;
        let w = 1.6;
        self.path(
            vec![
                (cx - h, cy - h),
                (cx + h * 0.45, cy - h),
                (cx + h, cy - h * 0.45),
                (cx + h, cy + h),
                (cx - h, cy + h),
                (cx - h, cy - h),
            ],
            w,
            col,
        );
        self.fill(cx - h * 0.5, cy - h, h * 0.9, h * 0.6, 0., col);
        self.p.rect_stroke(
            self.rect(cx - h * 0.6, cy + h * 0.15, h * 1.2, h * 0.85),
            0.,
            Stroke::new(w * self.s, col),
            StrokeKind::Inside,
        );
    }
    /// A curved arrow back: undo the last roll.
    fn undo(&self, cx: f32, cy: f32, size: f32, col: Color32) {
        let r = size * 0.4;
        let arc: Vec<(f32, f32)> = (0..=20)
            .map(|i| {
                let a = std::f32::consts::PI * (1.1 - 1.3 * i as f32 / 20.);
                (cx + r * a.cos(), cy + 2. - r * a.sin())
            })
            .collect();
        let start = arc[0];
        self.path(arc, 1.8, col);
        self.path(
            vec![
                (start.0 - 4., start.1 - 5.),
                start,
                (start.0 + 5., start.1 - 3.),
            ],
            1.8,
            col,
        );
    }
    /// An outlined button; a filled one is on.
    fn key(
        &self,
        ui: &mut Ui,
        id: impl std::hash::Hash,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        on: bool,
    ) -> bool {
        let r = self
            .hit(ui, id, x, y, w, h, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let ground = match (on, r.hovered()) {
            (true, _) => INK,
            (false, true) => LINE,
            _ => PANEL,
        };
        self.fill(x, y, w, h, 4., ground);
        self.border(x, y, w, h, 4., INK);
        let col = if on { PANEL } else { INK };
        self.center(x + w / 2., y + h / 2., 15., label, col);
        r.clicked()
    }
    /// A button on an ink panel.
    fn button(
        &self,
        ui: &mut Ui,
        id: impl std::hash::Hash,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
    ) -> bool {
        let r = self
            .hit(ui, id, x, y, w, h, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        self.fill(x, y, w, h, 4., if r.hovered() { MUTED } else { HOVER });
        self.center(x + w / 2., y + h / 2., 14., label, PANEL);
        r.clicked()
    }
    /// A panel with a coloured title bar.
    fn panel(&self, x: f32, y: f32, w: f32, h: f32, head: f32, title: &str, col: Color32) {
        self.fill(x, y, w, h, 4., PANEL);
        if head > 0. {
            self.fill(x, y, w, head, 4., col);
            self.fill(x, y + head - 5., w, 5., 0., col);
            let font = FontId::monospace(head * 0.4 * self.s + 3. * self.s);
            let middle = y + head / 2.;
            self.write(x + 14., middle, Align2::LEFT_CENTER, font, title, PANEL);
        }
        self.border(x, y, w, h, 4., INK);
    }
}
fn value_string(c: Control, p: &Patch) -> String {
    let s = SPECS[c as usize];
    let v = p.get(c);
    if let Some(names) = controls::choices(c as usize) {
        let name = names[(v.round().max(0.) as usize).min(names.len() - 1)];
        return match c {
            Control::Exciter if name == "FM" => name.into(),
            _ => sentence(name),
        };
    }
    if c == Control::Cutoff {
        return format!("{:.1} kHz", controls::cutoff_hz(v) / 1000.);
    }
    if controls::is_ring_out(c as usize, v) {
        return "Ring out".into();
    }
    match s.unit {
        "%" if s.min < 0. => format!("{:+.0}", v * 100.),
        "%" => format!("{:.0}%", v * 100.),
        "s" => {
            if v < 0.1 {
                format!("{:.0} ms", v * 1000.)
            } else {
                format!("{v:.2} s")
            }
        }
        "st" => format!("{v:+.1} st"),
        "x" => format!("{v:.2}x"),
        "Hz" => format!("{v:.2} Hz"),
        "dB" => format!("{v:.1} dB"),
        _ => format!("{v:.1}"),
    }
}
/// "SPECTRAL SCAN" as "Spectral scan". Short names stay capital.
fn sentence(name: &str) -> String {
    let mut words = name.split(' ').map(|w| match w {
        "FM" | "LFO" | "A" | "B" | "·" => w.to_string(),
        _ => w.to_lowercase(),
    });
    let first = words.next().unwrap_or_default();
    let mut letters = first.chars();
    let first: String = letters
        .next()
        .map(|l| l.to_uppercase().collect::<String>() + letters.as_str())
        .unwrap_or_default();
    std::iter::once(first)
        .chain(words.filter(|w| w != "·"))
        .collect::<Vec<_>>()
        .join(" ")
}
/// Height of a row in the list of factory sounds.
const ROW: f32 = 32.;
fn patch_name(i: usize) -> &'static str {
    PRESET_NAMES[i].split("/  ").last().unwrap_or_default()
}
type Row = (Control, &'static str);
impl EditorState {
    pub fn with_library(library: Library) -> Self {
        Self {
            library,
            ..Self::default()
        }
    }
    /// Shows a banner when a newer BIRD is out (website#110).
    pub fn with_update_check(mut self) -> Self {
        self.update = Some(UpdateCheck::new("bird", "BIRD", env!("CARGO_PKG_VERSION")));
        self
    }
    /// The host opened a new window, with an egui context of its own: it has none of our fonts yet. (0.7.1 came
    /// back in egui's typeface.)
    pub fn window_opened(&mut self) {
        self.fonts_set = false;
    }
    fn preset_name(&self) -> &str {
        match self.user.and_then(|i| self.library.entries.get(i)) {
            Some(entry) => &entry.name,
            None => patch_name(self.preset),
        }
    }
    /// `resize` is the plugin window's state; the standalone app leaves it out.
    pub fn draw(
        &mut self,
        ctx: &Context,
        p: &mut Patch,
        fx: &mut crate::fx::FxPatch,
        shared: &Shared,
        resize: Option<&EguiState>,
    ) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        self.loaded_this_frame = false;
        if !self.fonts_set {
            ctx.set_fonts(fonts());
            self.fonts_set = true;
        }
        if p.values != self.last_patch.values || *fx != self.last_fx {
            // A factory preset is only the synth, so it matches whatever the rack holds;
            // a saved sound carries its rack and wins when one is loaded.
            let factory = (0..PRESET_NAMES.len()).find(|&i| controls::preset(i).matches(p));
            let user = self.library.find(p, fx);
            let empty_rack = fx.slots.iter().all(|&s| s == 0);
            match (factory, user) {
                (Some(_), Some(index)) if !empty_rack => {
                    self.user = Some(index);
                    self.modified = false;
                }
                (Some(index), _) => {
                    self.preset = index;
                    self.user = None;
                    self.modified = false;
                }
                (None, Some(index)) => {
                    self.user = Some(index);
                    self.modified = false;
                }
                (None, None) => self.modified = true,
            }
        }
        let before = *p;
        let before_fx = *fx;
        let mut visual = Visuals::light();
        visual.panel_fill = BG;
        visual.window_fill = PANEL;
        visual.override_text_color = Some(INK);
        visual.selection.bg_fill = LINE;
        ctx.set_visuals(visual);
        let body = |ui: &mut Ui| {
            let avail = ui.available_size();
            let scale = (avail.x / WIDTH).min(avail.y / HEIGHT);
            let c = Canvas {
                p: ui.painter().clone(),
                origin: ui.min_rect().min
                    + vec2(
                        (avail.x - WIDTH * scale) / 2.,
                        (avail.y - HEIGHT * scale) / 2.,
                    ),
                s: scale,
            };
            c.fill(0., 0., WIDTH, HEIGHT, 0., BG);
            self.header(ui, &c, p, fx, shared);
            match self.page {
                Page::Front => self.front(ui, &c, p, shared),
                Page::Advanced => self.advanced(ui, &c, p, shared),
                Page::Fx => {
                    for (i, m) in MACROS.into_iter().enumerate() {
                        self.macro_bar(ui, &c, p, m, 20. + i as f32 * 385.5);
                    }
                    crate::fx_page::draw(ui, &c, fx, &mut self.fx_ui);
                }
            }
            if self.menu.is_some() {
                self.dropdown(ui, &c, p);
            }
            if self.preset_open {
                self.preset_menu(ui, &c, p, fx);
            }
            if self.help {
                self.help_panel(ui, &c, shared);
            }
        };
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, body);
        // In a plugin the host owns the window, so a corner asks it for a new size.
        // The drawing scales to whatever it gets, as in the standalone window.
        if let Some(state) = resize {
            resize_corner(ctx, state);
        }
        // Rack edits only change a saved sound; factory presets don't carry the rack.
        let fx_edited = *fx != before_fx && self.user.is_some();
        if (p.values != before.values || fx_edited) && !self.loaded_this_frame {
            self.modified = true;
        }
        self.last_patch = *p;
        self.last_fx = *fx;
        self.computer_keyboard(ctx, shared);
        if let Some(update) = &mut self.update {
            update.show(
                ctx,
                BannerStyle {
                    fill: PANEL,
                    ink: INK,
                    accent: BODY_B,
                    line: LINE,
                },
            );
        }
    }
    fn header(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        fx: &mut crate::fx::FxPatch,
        s: &Shared,
    ) {
        // BIRD, a hairline, the SpaceKidLabs logo.
        c.bold(20., 17., 31., "BIRD", INK);
        c.fill(88., 24., 1., 28., 0., INK.gamma_multiply(0.45));
        spacekidlabs(c, 99., 38., 0.34, INK);
        // The preset screen: ‹ group · number / name ›, Save, Dice, Back, the level.
        let (x, y, w, h) = (204., 10., 730., 56.);
        c.fill(x, y, w, h, 6., INK);
        let prev = c
            .hit(ui, "previous", x, y, 40., h, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if prev.clicked() {
            self.step_preset(-1, p, fx);
        }
        c.center(
            x + 22.,
            y + h / 2.,
            18.,
            "‹",
            if prev.hovered() { PANEL } else { ON_INK },
        );
        let name = format!(
            "{}{}",
            self.preset_name(),
            if self.modified { ", edited" } else { "" }
        );
        let above = match self.user {
            Some(_) => "YOUR PRESETS".to_string(),
            None => {
                let group = PRESET_GROUPS
                    .iter()
                    .rev()
                    .find(|g| g.1 <= self.preset)
                    .map_or("", |g| g.0);
                format!(
                    "{} · {} / {}",
                    group.to_uppercase(),
                    self.preset + 1,
                    PRESET_NAMES.len()
                )
            }
        };
        let name_w =
            c.p.layout_no_wrap(name.clone(), FontId::monospace(20. * c.s), PANEL)
                .size()
                .x
                / c.s;
        let name_w = name_w.clamp(150., 330.);
        let open = c
            .hit(
                ui,
                "preset_open",
                x + 40.,
                y,
                name_w + 12.,
                h,
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if open.clicked() {
            self.preset_open = !self.preset_open;
            self.menu = None;
            self.fx_ui.close();
            self.open_presets();
        }
        let ink = if open.hovered() || self.preset_open {
            PANEL
        } else {
            ON_INK
        };
        c.write(
            x + 46.,
            y + 17.,
            Align2::LEFT_CENTER,
            FontId::proportional(12. * c.s),
            above,
            ink,
        );
        c.bold(x + 46., y + 24., 20., &name, PANEL);
        let nx = x + 46. + name_w + 12.;
        let next = c
            .hit(ui, "next", nx - 14., y, 28., h, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if next.clicked() {
            self.step_preset(1, p, fx);
        }
        c.center(
            nx,
            y + h / 2.,
            18.,
            "›",
            if next.hovered() { PANEL } else { ON_INK },
        );
        if c.button(ui, "save", x + 428., y + 12., 40., 32., "") {
            self.preset_open = true;
            self.menu = None;
            self.fx_ui.close();
            self.open_presets();
            self.start_naming(ui);
        }
        c.hit(ui, "save_hint", x + 428., y + 12., 40., 32., Sense::hover())
            .on_hover_text("Save this sound as a preset");
        c.floppy(x + 448., y + 28., 18., PANEL);
        self.dice_buttons(ui, c, p, x + 476., y + 12.);
        for (row, peak) in [&s.peak_l, &s.peak_r].into_iter().enumerate() {
            let level = f32::from_bits(peak.load(Ordering::Relaxed));
            let part = ((20. * level.max(0.00001).log10() + 60.) / 60.).clamp(0., 1.);
            let (mx, my, mw) = (x + 576., y + 19. + row as f32 * 12., 138.);
            c.fill(mx, my, mw, 6., 0., HOVER);
            c.fill(mx, my, mw * part, 6., 0., PANEL);
            // The limiter works above -3 dBFS.
            if part > 0.95 {
                c.fill(mx + mw * 0.95, my, mw * (part - 0.95), 6., 0., BODY_A);
            }
        }
        if s.mts_connected.load(Ordering::Relaxed) > 0 {
            c.right(x + w - 16., y + 38., 11., "MTS-ESP", ON_INK);
        }
        // Front | Advanced | FX: one box, the open page an ink pill (no effect count).
        let (px, total_w) = (944., 216.);
        c.fill(px, y, total_w, h, 6., PANEL);
        c.border(px, y, total_w, h, 6., INK);
        let tabs: [(Page, &str, f32, f32); 3] = [
            (Page::Front, "Front", 0., 70.),
            (Page::Advanced, "Advanced", 70., 84.),
            (Page::Fx, "FX", 154., 62.),
        ];
        for (i, (tab, label, ox, tw)) in tabs.into_iter().enumerate() {
            let on = self.page == tab;
            let bx = px + ox;
            let r = c
                .hit(ui, ("page", i), bx, y, tw, h, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if r.clicked() && !on {
                self.page = tab;
                self.preset_open = false;
                self.menu = None;
                self.fx_ui.close();
            }
            if on {
                c.fill(bx + 5., y + 5., tw - 10., h - 10., 4., INK);
            } else if r.hovered() {
                c.fill(bx + 5., y + 5., tw - 10., h - 10., 4., LINE);
            }
            c.center(
                bx + tw / 2.,
                y + h / 2.,
                15.,
                label,
                if on { PANEL } else { INK },
            );
        }
    }
    fn dice_buttons(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, x: f32, y: f32) {
        let hint = "Random sound. Sections locked on the Advanced page and the level stay.";
        if c.button(ui, "dice", x, y, 40., 32., "") {
            let dice = self.dice.get_or_insert_with(|| {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                Dice::new(now.map_or(1, |t| t.as_nanos() as u64))
            });
            if self.history.len() == HISTORY {
                self.history.remove(0);
            }
            self.history.push(*p);
            *p = dice.roll(p, self.locked);
        }
        c.hit(ui, "dice_hint", x, y, 40., 32., Sense::hover())
            .on_hover_text(hint);
        c.die(x + 20., y + 16., 20., PANEL);
        if !self.history.is_empty() {
            if c.button(ui, "dice_back", x + 48., y, 40., 32., "") {
                if let Some(mut previous) = self.history.pop() {
                    previous.set(Control::Gain, p.get(Control::Gain));
                    *p = previous;
                }
            }
            c.hit(ui, "dice_back_hint", x + 48., y, 40., 32., Sense::hover())
                .on_hover_text("Back to the sound before the last roll");
            c.undo(x + 68., y + 16., 20., PANEL);
        }
    }
    fn load_preset(&mut self, i: usize, p: &mut Patch) {
        self.loaded_this_frame = true;
        self.preset = i;
        self.user = None;
        // The FX rack stays as it is: factory presets are only the synth (as in ALIAS).
        *p = controls::preset(i);
        self.modified = false;
        self.preset_open = false;
        self.fx_ui.close();
        self.status.clear();
    }
    fn load_user(&mut self, i: usize, p: &mut Patch, fx: &mut crate::fx::FxPatch) {
        let Some(entry) = self.library.entries.get(i) else {
            return;
        };
        self.loaded_this_frame = true;
        *p = entry.patch;
        *fx = entry.fx;
        self.status.clear();
        self.user = Some(i);
        self.modified = false;
        self.preset_open = false;
        self.fx_ui.close();
    }
    fn step_preset(&mut self, by: isize, p: &mut Patch, fx: &mut crate::fx::FxPatch) {
        let factory = PRESET_NAMES.len();
        let count = factory + self.library.entries.len();
        let now = self.user.map_or(self.preset, |i| factory + i) as isize;
        let next = (now + by).rem_euclid(count as isize) as usize;
        if next < factory {
            self.load_preset(next, p);
        } else {
            self.load_user(next - factory, p, fx);
        }
    }
    fn open_presets(&mut self) {
        self.naming = None;
        self.confirm_replace = false;
        self.confirm_delete = None;
        self.status.clear();
        let loaded = self.user.and_then(|i| self.library.entries.get(i));
        let path = loaded.map(|e| e.path.clone());
        self.library.refresh();
        self.user = path.and_then(|p| self.library.entries.iter().position(|e| e.path == p));
        self.user_page = self.user.unwrap_or(0) / USER_ROWS;
    }
    fn save_preset(&mut self, p: &Patch, fx: &crate::fx::FxPatch) {
        let Some(name) = self.naming.clone() else {
            return;
        };
        match self.library.save(&name, p, fx, self.confirm_replace) {
            Ok(index) => {
                self.status.clear();
                self.user = Some(index);
                self.user_page = index / USER_ROWS;
                self.modified = false;
                self.naming = None;
                self.confirm_replace = false;
            }
            Err(SaveError::Exists) => self.confirm_replace = true,
            Err(SaveError::NoName) => self.status = "Give the preset a name first.".into(),
            Err(SaveError::Failed) => self.status = "The preset couldn’t be saved.".into(),
        }
    }
    fn delete_preset(&mut self, i: usize) {
        if i >= self.library.entries.len() {
            return;
        }
        self.status = if self.library.delete(i) {
            String::new()
        } else {
            "The preset couldn’t be deleted.".into()
        };
        self.confirm_delete = None;
        self.user = match self.user {
            Some(u) if u == i => {
                // The sound stays, but no longer has a saved copy.
                self.modified = true;
                None
            }
            Some(u) if u > i => Some(u - 1),
            user => user,
        };
    }
    fn start_naming(&mut self, ui: &Ui) {
        let loaded = self.user.and_then(|i| self.library.entries.get(i));
        self.naming = Some(match loaded {
            Some(entry) => entry.name.clone(),
            None => "My sound".into(),
        });
        ui.memory_mut(|m| m.request_focus(Id::new("preset_name")));
    }
    fn preset_menu(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, fx: &mut crate::fx::FxPatch) {
        // The lists below are laid out from (24, 157).
        let origin = c.origin + vec2(180., -89.) * c.s;
        Area::new(Id::new("presets"))
            .order(Order::Foreground)
            .fixed_pos(origin + vec2(24., 157.) * c.s)
            .show(ui.ctx(), |ui| {
                let panel = Canvas {
                    p: ui.painter().clone(),
                    origin,
                    s: c.s,
                };
                let c = &panel;
                // Keeps clicks and drags off the controls below.
                ui.allocate_rect(c.rect(24., 157., 800., 489.), Sense::click_and_drag());
                c.fill(24., 157., 800., 489., 4., INK);
                self.factory_list(ui, c, p);
                c.line((424., 173.), (424., 630.), 1., HOVER);
                self.user_list(ui, c, p, fx);
            });
    }
    fn factory_list(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        for (group, (title, first)) in PRESET_GROUPS.into_iter().enumerate() {
            // The textures on the left, what is struck and plucked on the right.
            let column = (group > 0) as usize;
            let end = PRESET_GROUPS
                .get(group + 1)
                .map_or(PRESET_NAMES.len(), |g| g.1);
            let x = 32. + column as f32 * 194.;
            // The last group goes under the one before it.
            let rows = if group == 2 {
                first - PRESET_GROUPS[1].1
            } else {
                0
            };
            let top = 173.
                + if group == 2 {
                    rows as f32 * ROW + 34.
                } else {
                    0.
                };
            c.bold(x + 9., top, 14., title, ON_INK);
            for (row, i) in (first..end).enumerate() {
                let y = top + 22. + row as f32 * ROW;
                let r = c.hit(ui, ("preset", i), x, y, 190., ROW, Sense::click());
                if r.hovered() {
                    c.fill(x, y, 190., ROW, 4., HOVER);
                }
                let loaded = self.user.is_none() && i == self.preset;
                let color = if loaded { WARM } else { PANEL };
                c.text(x + 11., y + 5., 16., patch_name(i), color);
                if r.clicked() {
                    self.load_preset(i, p);
                }
            }
        }
    }
    fn user_list(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, fx: &mut crate::fx::FxPatch) {
        // Only failures need saying; the list shows the rest.
        c.right(807., 173., 14., &self.status, WARM);
        c.bold(441., 173., 14., "Your sounds", ON_INK);
        let count = self.library.entries.len();
        if count == 0 {
            c.text(443., 203., 15., "Save a sound and it appears here.", ON_INK);
        }
        let pages = count.div_ceil(USER_ROWS).max(1);
        self.user_page = self.user_page.min(pages - 1);
        let first = self.user_page * USER_ROWS;
        for (row, i) in (first..count.min(first + USER_ROWS)).enumerate() {
            let y = 195. + row as f32 * 36.;
            if self.confirm_delete == Some(i) {
                c.text(443., y + 8., 15., "Delete this preset file?", WARM);
                if c.button(ui, "delete_yes", 664., y + 5., 70., 26., "Delete") {
                    self.delete_preset(i);
                    return;
                }
                if c.button(ui, "delete_no", 738., y + 5., 70., 26., "Keep") {
                    self.confirm_delete = None;
                }
                continue;
            }
            let r = c.hit(ui, ("user_preset", i), 432., y, 346., 36., Sense::click());
            let x = c.hit(ui, ("user_delete", i), 780., y, 36., 36., Sense::click());
            if r.hovered() || x.hovered() {
                c.fill(432., y, 384., 36., 4., HOVER);
                c.center(798., y + 18., 15., "×", PANEL);
            }
            c.text(
                443.,
                y + 7.,
                16.,
                &self.library.entries[i].name,
                if self.user == Some(i) { WARM } else { PANEL },
            );
            if r.clicked() {
                self.load_user(i, p, fx);
            }
            if x.clicked() {
                self.confirm_delete = Some(i);
            }
        }
        if pages > 1 {
            if c.button(ui, "user_back", 441., 562., 28., 24., "‹") {
                self.user_page = (self.user_page + pages - 1) % pages;
            }
            let label = format!("{} / {pages}", self.user_page + 1);
            c.center(494., 574., 10., label, PANEL);
            if c.button(ui, "user_forward", 519., 562., 28., 24., "›") {
                self.user_page = (self.user_page + 1) % pages;
            }
        }
        c.line((441., 592.), (807., 592.), 1., HOVER);
        if self.naming.is_some() {
            self.name_field(ui, c, p, fx);
            return;
        }
        if c.button(ui, "save_as", 432., 602., 110., 32., "Save sound…") {
            self.start_naming(ui);
        }
        if let Some(folder) = self.library.folder() {
            if c.button(ui, "folder", 690., 602., 118., 32., "Show folder") {
                let folder = folder.to_path_buf();
                std::thread::spawn(move || {
                    let _ = std::fs::create_dir_all(&folder);
                    // `open` is macOS only: the button did nothing on Windows and Linux.
                    let opener = if cfg!(target_os = "macos") {
                        "open"
                    } else if cfg!(windows) {
                        "explorer"
                    } else {
                        "xdg-open"
                    };
                    let _ = std::process::Command::new(opener).arg(&folder).status();
                });
            }
        }
    }
    fn name_field(&mut self, ui: &mut Ui, c: &Canvas, p: &Patch, fx: &crate::fx::FxPatch) {
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        if self.confirm_replace {
            c.text(443., 607., 15., "That name is taken. Replace it?", WARM);
        } else if let Some(name) = &mut self.naming {
            let field = TextEdit::singleline(name)
                .id(Id::new("preset_name"))
                .char_limit(48)
                .font(FontId::proportional(13. * c.s))
                .text_color(INK)
                .background_color(PANEL);
            ui.put(c.rect(443., 604., 205., 28.), field);
        }
        let label = if self.confirm_replace {
            "Replace"
        } else {
            "Save"
        };
        if c.button(ui, "save_name", 664., 602., 70., 32., label)
            || (enter && !self.confirm_replace)
        {
            self.save_preset(p, fx);
        }
        if c.button(ui, "save_cancel", 738., 602., 70., 32., "Cancel") {
            self.naming = None;
            self.confirm_replace = false;
        }
    }
    /// The new value of a bar being dragged or clicked. Shift moves it in fine steps.
    fn pull(&mut self, ui: &Ui, r: &Response, left: f32, width: f32, now: f32) -> Option<f32> {
        if r.drag_started() {
            self.drag_value = now;
        }
        if !(r.dragged() || r.clicked()) {
            return None;
        }
        if ui.input(|i| i.modifiers.shift) {
            self.drag_value += r.drag_delta().x / width * 0.15;
        } else {
            self.drag_value = (r.interact_pointer_pos()?.x - left) / width;
        }
        self.drag_value = self.drag_value.clamp(0., 1.);
        Some(self.drag_value)
    }
    /// A labelled bar, the one kind of control for values.
    fn bar(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        (id, label): Row,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        color: Color32,
    ) {
        let h = size * 0.75;
        let top = if label.is_empty() { 0. } else { size * 1.4 };
        let r = c
            .hit(
                ui,
                ("bar", id as usize),
                x,
                y - 2.,
                w,
                top + h + 4.,
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        if let Some(v) = self.pull(ui, &r, c.pt(x, y).x, w * c.s, p.normalized(id)) {
            p.set_normalized(id, v);
        }
        if r.double_clicked() {
            p.set(id, SPECS[id as usize].default);
        }
        if !label.is_empty() {
            c.text(x, y, size, label, INK);
            c.right(x + w, y, size, value_string(id, p), INK);
        }
        let y = y + top;
        c.fill(x, y, w, h, 2., LINE);
        let v = p.normalized(id);
        let from = if SPECS[id as usize].min < 0. && SPECS[id as usize].max > 0. {
            0.5
        } else {
            0.
        };
        let (a, b) = (v.min(from), v.max(from));
        c.fill(x + w * a, y, (w * (b - a)).max(2.), h, 2., color);
        if r.hovered() || r.dragged() {
            c.border(x, y, w, h, 2., INK);
        }
    }
    /// A box that opens a list.
    fn choice(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &Patch,
        id: Control,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let r = c
            .hit(ui, ("choice", id as usize), x, y, w, h, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        c.fill(x, y, w, h, 4., if r.hovered() { LINE } else { BG });
        c.border(x, y, w, h, 4., INK);
        let font = FontId::monospace((h * 0.2 + 8.5) * c.s);
        let middle = y + h / 2.;
        let text = value_string(id, p);
        c.write(x + 11., middle, Align2::LEFT_CENTER, font, text, INK);
        let (ax, ay) = (x + w - 18., middle - 2.5);
        c.path(vec![(ax, ay), (ax + 5., ay + 5.), (ax + 10., ay)], 1.5, INK);
        if r.clicked() {
            self.menu = Some(id);
            // The list opens under the box, or above it near the bottom.
            let rows = controls::choices(id as usize).map_or(0, |n| n.len()) as f32;
            let tall = rows * 32. + 12.;
            let top = if y + h + 4. + tall > HEIGHT - 8. {
                (y - 4. - tall).max(8.)
            } else {
                y + h + 4.
            };
            ui.data_mut(|d| d.insert_temp(Id::new("menu_at"), (x, top, w.max(150.))));
        }
    }
    fn dropdown(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        let Some(id) = self.menu else { return };
        let names = controls::choices(id as usize).unwrap_or(&[]);
        let (x, y, w): (f32, f32, f32) = ui
            .data(|d| d.get_temp(Id::new("menu_at")))
            .unwrap_or_default();
        let x = x.min(WIDTH - w - 8.);
        Area::new(Id::new("dropdown"))
            .order(Order::Foreground)
            .fixed_pos(c.pt(0., 0.))
            .show(ui.ctx(), |ui| {
                let list = Canvas {
                    p: ui.painter().clone(),
                    origin: c.origin,
                    s: c.s,
                };
                let c = &list;
                // A click anywhere else closes the list.
                let all = ui.allocate_rect(c.rect(0., 0., WIDTH, HEIGHT), Sense::click_and_drag());
                let close = all.clicked() || all.drag_started();
                c.fill(x, y, w, names.len() as f32 * 32. + 12., 4., INK);
                for (i, _) in names.iter().enumerate() {
                    let yy = y + 6. + i as f32 * 32.;
                    let r = c.hit(
                        ui,
                        ("option", id as usize, i),
                        x + 4.,
                        yy,
                        w - 8.,
                        32.,
                        Sense::click(),
                    );
                    if r.hovered() {
                        c.fill(x + 4., yy, w - 8., 32., 3., HOVER);
                    }
                    let mut named = *p;
                    named.set(id, i as f32);
                    let chosen = p.get(id).round() as usize == i;
                    let col = if chosen { WARM } else { PANEL };
                    c.bold(x + 14., yy + 6., 15., value_string(id, &named), col);
                    if r.clicked() {
                        p.set(id, i as f32);
                        self.menu = None;
                    }
                }
                if close {
                    self.menu = None;
                }
            });
    }
    fn macro_bar(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, m: Macro, x: f32) {
        let (y, w) = (76., 369.);
        c.panel(x, y, w, 112., 0., "", INK);
        let (bx, by, bw) = (x + 16., y + 44., w - 32.);
        let r = c
            .hit(
                ui,
                ("macro", m as usize),
                bx,
                by,
                bw,
                34.,
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        if r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            self.drag_base = *p;
        }
        if let Some(v) = self.pull(ui, &r, c.pt(bx, by).x, bw * c.s, m.value(p)) {
            m.apply(&self.drag_base, v, p);
        }
        c.bold(bx, y + 12., 20., m.name(), INK);
        c.right(bx + bw, y + 12., 20., m.text(p), INK);
        c.fill(bx, by, bw, 34., 2., LINE);
        if m == Macro::Material {
            for i in 1..MODEL_NAMES.len() - 1 {
                let x = bx + bw * i as f32 / (MODEL_NAMES.len() - 1) as f32;
                c.line((x, by), (x, by + 34.), 1.5, BG);
            }
        }
        c.fill(bx, by, (bw * m.value(p)).max(2.), 34., 2., INK);
        if r.hovered() || r.dragged() {
            c.border(bx, by, bw, 34., 2., INK);
        }
        let [from, to] = m.ends();
        c.text(bx, by + 41., 14., from, MUTED);
        let font = FontId::proportional(14. * c.s);
        c.write(bx + bw, by + 41., Align2::RIGHT_TOP, font, to, MUTED);
    }
    fn front(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, s: &Shared) {
        use Control::*;
        for (i, m) in MACROS.into_iter().enumerate() {
            self.macro_bar(ui, c, p, m, 20. + i as f32 * 385.5);
        }
        let columns: [(&str, Color32, Control, [Row; 5]); 4] = [
            (
                "Exciter",
                SLATE,
                Exciter,
                [
                    (Force, "Force"),
                    (Brightness, "Brightness"),
                    (Position, "Strike point"),
                    (Texture, "Texture"),
                    (ExciterMorph, "Morph"),
                ],
            ),
            (
                "Body A",
                BODY_A,
                MaterialA,
                [
                    (TuneA, "Tune"),
                    (DecayA, "Decay"),
                    (DampingA, "Damping"),
                    (DispersionA, "Dispersion"),
                    (Coupling, "Coupling with B"),
                ],
            ),
            (
                "Body B",
                BODY_B,
                MaterialB,
                [
                    (TuneB, "Tune"),
                    (DecayB, "Decay"),
                    (DampingB, "Damping"),
                    (DispersionB, "Dispersion"),
                    (Balance, "Share of B"),
                ],
            ),
            (
                "Output",
                SLATE,
                Topology,
                [
                    (Cutoff, "Filter"),
                    (Space, "Space"),
                    (Attack, "Attack"),
                    (Release, "Release"),
                    (Gain, "Level"),
                ],
            ),
        ];
        let w = 285.;
        for (i, (title, color, id, rows)) in columns.into_iter().enumerate() {
            let x = 20. + i as f32 * w;
            c.panel(x, 204., w + 1., 496., 46., title, color);
            if i < 3 {
                let (ax, ay) = (x + w - 34., 227.);
                c.line((ax, ay), (ax + 18., ay), 2., PANEL);
                let head = vec![(ax + 12., ay - 5.), (ax + 18., ay), (ax + 12., ay + 5.)];
                c.path(head, 2., PANEL);
            }
            let (ix, iw) = (x + 16., w - 32.);
            self.choice(ui, c, p, id, ix, 264., iw, 44.);
            match i {
                0 => self.exciter_view(c, p, ix, 322., iw, 94.),
                3 => scope(c, s, ix, 322., iw, 94.),
                _ => body_view(c, p, i - 1, ix, 322., iw, 94., color),
            }
            for (n, row) in rows.into_iter().enumerate() {
                let y = 432. + n as f32 * 52.;
                self.bar(ui, c, p, row, ix, y, iw, 15.5, color);
            }
        }
    }
    /// How hard the exciter drives the body over time.
    /// The excitation signal: its waveform for the chosen exciter, under its envelope.
    fn exciter_view(&self, c: &Canvas, p: &Patch, x: f32, y: f32, w: f32, h: f32) {
        use Control::*;
        let kind = p.get(Exciter).round() as usize;
        let mid = y + h / 2.;
        c.line((x, mid), (x + w, mid), 1., LINE);
        let cycles = 4. + p.get(Brightness) * 40.;
        let spacing = (60. / p.get(Density)).clamp(2., 24.);
        let points: Vec<(f32, f32)> = (0..=(w * 2.) as i32)
            .map(|i| {
                let u = i as f32 / (w * 2.);
                let ph = u * cycles;
                let raw = match kind {
                    0 => 1. - 4. * (ph.fract() - 0.5).abs() + noise(i as u32) * 0.15, // pluck
                    1 => 2. * ph.fract() - 1.,                                        // bow
                    2 => noise(i as u32) * 0.8 + (ph * TAU).sin() * 0.2,              // blow
                    4 => (ph * TAU + 2.5 * (ph * TAU * p.get(FmRatio).max(0.5)).sin()).sin(),
                    5 => (ph * TAU * 3.).sin() * ((u * w / spacing).fract() * PI).sin(), // grains
                    6 => {
                        // dust
                        if noise(i as u32) > 0.94 {
                            noise(i as u32 + 7)
                        } else {
                            0.
                        }
                    }
                    7 => {
                        // reed
                        if ph.fract() < 0.5 {
                            0.8
                        } else {
                            -0.8
                        }
                    }
                    _ => noise(i as u32), // hit
                };
                (x + u * w, mid - raw * exciter_level(p, u) * h * 0.46)
            })
            .collect();
        c.path(points, 1.3, SLATE);
    }
    /// The Advanced page: the signal path in columns (as on the Front page), Coupling under the
    /// two bodies, then the LFOs and mod routes. Each title bar's lock keeps its section on a roll.
    fn advanced(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, s: &Shared) {
        use Control::*;
        let exciter: &[Row] = &[
            (Force, "Force"),
            (Brightness, "Brightness"),
            (Position, "Strike point"),
            (Texture, "Texture"),
            (ExciterMorph, "Morph"),
            (Energy, "Energy"),
            (Density, "Density"),
            (FmRatio, "FM ratio"),
            (FmIndex, "FM index"),
            (Fold, "Wavefolder"),
        ];
        let body_a: &[Row] = &[
            (MorphA, "Morph"),
            (TuneA, "Tune"),
            (DecayA, "Decay"),
            (DampingA, "Damping"),
            (DispersionA, "Dispersion"),
        ];
        let body_b: &[Row] = &[
            (MorphB, "Morph"),
            (TuneB, "Tune"),
            (DecayB, "Decay"),
            (DampingB, "Damping"),
            (DispersionB, "Dispersion"),
        ];
        let coupling: &[Row] = &[
            (Coupling, "Coupling"),
            (Balance, "Share of B"),
            (Structure, "Structure"),
            (Scan, "Scan"),
            (Ring, "Ring mod"),
            (ScaleSnap, "MTS snap"),
            (Motion, "Motion"),
            (MotionRate, "Speed"),
        ];
        let output: &[Row] = &[
            (Attack, "Attack"),
            (Release, "Release"),
            (TimbreDecay, "Timbre decay"),
            (Cutoff, "Filter"),
            (Formant, "Vowel"),
            (FormantMix, "Vowel amount"),
            (Space, "Space"),
            (Size, "Space size"),
            (Width, "Width"),
            (Gain, "Level"),
        ];
        let (top, bottom, w) = (76., 470., 285.);
        for i in 0..4 {
            let x = 20. + i as f32 * w;
            let (title, color, section, rows) = [
                ("Exciter", SLATE, 0, exciter),
                ("Body A", BODY_A, 1, body_a),
                ("Body B", BODY_B, 1, body_b),
                ("Output", SLATE, 3, output),
            ][i];
            let h = if i == 1 || i == 2 { 262. } else { bottom - top };
            self.locked_panel(ui, c, x, top, w + 1., h, title, color, section);
            let (ix, iw) = (x + 14., w - 28.);
            let picture = match i {
                0 => {
                    self.choice(ui, c, p, Exciter, ix, top + 50., iw, 32.);
                    self.exciter_view(c, p, ix, top + 90., iw, 76.);
                    top + 90. + 76.
                }
                3 => {
                    scope(c, s, ix, top + 50., iw, 110.);
                    top + 50. + 110.
                }
                _ => {
                    let model = [MaterialA, MaterialB][i - 1];
                    self.choice(ui, c, p, model, ix, top + 50., iw, 32.);
                    body_view(c, p, i - 1, ix, top + 90., iw, 40., color);
                    top + 90. + 40.
                }
            };
            self.bar_grid(ui, c, p, rows, ix, picture + 12., iw, 2, color);
        }
        let (x, y) = (20. + w, top + 272.);
        self.locked_panel(
            ui,
            c,
            x,
            y,
            2. * w + 1.,
            bottom - y,
            "Coupling  ·  both bodies",
            SLATE,
            1,
        );
        self.choice(ui, c, p, Topology, x + 14., y + 50., 150., 32.);
        self.bar_grid(
            ui,
            c,
            p,
            coupling,
            x + 178.,
            y + 46.,
            2. * w - 192.,
            4,
            SLATE,
        );
        // Modulation: the two LFOs, then the eight routes.
        let (mx, my, mw, mh) = (20., 480., 1140., 220.);
        self.locked_panel(ui, c, mx, my, mw, mh, "Modulation", SLATE, 2);
        if c.key(
            ui,
            "panic",
            mx + mw - 120.,
            my + 6.,
            62.,
            28.,
            "Stop",
            false,
        ) {
            s.panic.store(1, Ordering::Relaxed);
            self.keyboard_notes = 0;
        }
        for (k, (shape, rate, name)) in
            [(LfoShape, LfoRate, "LFO 1"), (Lfo2Shape, Lfo2Rate, "LFO 2")]
                .into_iter()
                .enumerate()
        {
            let lx = mx + 14. + k as f32 * 150.;
            c.bold(lx, my + 50., 14., name, INK);
            self.choice(ui, c, p, shape, lx, my + 72., 136., 28.);
            self.bar(ui, c, p, (rate, "Rate"), lx, my + 110., 136., 12., SLATE);
            lfo_view(c, p, rate, shape, lx, my + 146., 136., 56.);
        }
        c.fill(mx + 316., my + 52., 1., 156., 0., LINE);
        let (rx0, ry0, rw) = (mx + 332., my + 56., mw - 346.);
        let cw = (rw - 20.) / 2.;
        for (i, route) in ROUTES.into_iter().enumerate() {
            let rx = rx0 + (i / 4) as f32 * (cw + 20.);
            let ry = ry0 + (i % 4) as f32 * 34.;
            self.choice(ui, c, p, route[0], rx, ry, 112., 28.);
            c.center(rx + 122., ry + 14., 14., "→", MUTED);
            self.choice(ui, c, p, route[1], rx + 132., ry, 132., 28.);
            let col = if p.get(route[2]).abs() < 0.001 {
                MUTED
            } else {
                INK
            };
            self.bar(
                ui,
                c,
                p,
                (route[2], ""),
                rx + 276.,
                ry + 8.,
                cw - 320.,
                16.,
                col,
            );
            c.right(rx + cw, ry + 5., 14., value_string(route[2], p), col);
        }
    }
    /// A panel whose title bar has a lock: a locked section stays when Dice rolls.
    fn locked_panel(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        title: &str,
        color: Color32,
        section: usize,
    ) {
        c.panel(x, y, w, h, 40., title, color);
        let (lx, ly) = (x + w - 30., y + 12.);
        let r = c
            .hit(
                ui,
                ("lock", section, title),
                lx - 6.,
                ly - 4.,
                28.,
                28.,
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Locked sections stay when Dice rolls");
        if r.clicked() {
            self.locked[section] = !self.locked[section];
        }
        let on = self.locked[section];
        let shackle: Vec<(f32, f32)> = (0..=16)
            .map(|k| {
                let a = PI * k as f32 / 16.;
                let lift = if on { 0. } else { 3. };
                (lx + 8. - 5. * a.cos(), ly + 8. - 6. * a.sin() - lift)
            })
            .collect();
        c.path(shackle, 1.8, PANEL);
        if on {
            c.fill(lx, ly + 7., 16., 11., 2., PANEL);
        } else {
            c.border(lx, ly + 7., 16., 11., 2., PANEL);
        }
    }
    /// Bars in `cols` columns, 38 apart.
    fn bar_grid(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        rows: &[Row],
        x: f32,
        y: f32,
        w: f32,
        cols: usize,
        color: Color32,
    ) {
        let cw = (w - 14. * (cols as f32 - 1.)) / cols as f32;
        for (k, row) in rows.iter().enumerate() {
            let bx = x + (k % cols) as f32 * (cw + 14.);
            let by = y + (k / cols) as f32 * 38.;
            self.bar(ui, c, p, *row, bx, by, cw, 13., color);
        }
    }
    fn computer_keyboard(&mut self, ctx: &Context, s: &Shared) {
        let keys = [
            Key::A,
            Key::W,
            Key::S,
            Key::E,
            Key::D,
            Key::F,
            Key::T,
            Key::G,
            Key::Y,
            Key::H,
            Key::U,
            Key::J,
            Key::K,
        ];
        let focused = ctx.input(|i| i.focused);
        if !focused || self.help || self.preset_open {
            self.keyboard_notes = 0;
        } else {
            self.keyboard_notes = 0;
            for (key, by) in [(Key::Z, -1), (Key::X, 1)] {
                if ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none()) {
                    self.octave = (self.octave + by).clamp(-1, 1);
                }
            }
            for (i, key) in keys.iter().enumerate() {
                if ctx.input(|input| {
                    input.key_down(*key) && !input.modifiers.command && !input.modifiers.alt
                }) {
                    let note = 48i16 + self.octave as i16 * 12 + i as i16;
                    if (36..96).contains(&note) {
                        self.keyboard_notes |= 1u64 << (note - 36);
                    }
                }
            }
        }
        s.keys.store(self.keyboard_notes, Ordering::Relaxed);
    }
    fn help_panel(&mut self, ui: &mut Ui, c: &Canvas, s: &Shared) {
        Area::new(Id::new("help_panel"))
            .order(Order::Foreground)
            .fixed_pos(c.pt(0., 0.))
            .show(ui.ctx(), |ui| {
                let c = &Canvas {
                    p: ui.painter().clone(),
                    origin: c.origin,
                    s: c.s,
                };
                let all = ui.allocate_rect(c.rect(0., 0., WIDTH, HEIGHT), Sense::click_and_drag());
                c.fill(0., 0., WIDTH, HEIGHT, 0., Color32::from_black_alpha(110));
                c.panel(190., 110., 800., 500., 46., "Help", SLATE);
                let on = |atom: &std::sync::atomic::AtomicU32| atom.load(Ordering::Relaxed) > 0;
                let rate = format!("{} Hz", s.sample_rate.load(Ordering::Relaxed));
                let octave = format!("Z and X change the octave, now {:+}", self.octave);
                let left = [
                    (
                        "Change a value",
                        "Drag its bar, or click in it. Shift for fine steps.",
                    ),
                    ("Reset a value", "Double-click its bar."),
                    (
                        "Macros",
                        "Strike, Material and Movement move the values below.",
                    ),
                    (
                        "Play",
                        "Keys A W S E D F T G Y H U J K, when the window has focus.",
                    ),
                    ("Octave", &octave),
                    ("Stop", "On the Advanced page. Silences everything at once."),
                ];
                let voices = format!("{} of 12 sounding", s.voices.load(Ordering::Relaxed));
                let right = [
                    ("Voices", voices.as_str()),
                    ("Sample rate", &rate),
                    (
                        "Audio",
                        if on(&s.audio_ok) {
                            "Running"
                        } else {
                            "Not running"
                        },
                    ),
                    (
                        "Tuning",
                        if on(&s.mts_connected) {
                            "MTS-ESP master"
                        } else {
                            "12-TET, until an MTS-ESP master is there"
                        },
                    ),
                    ("Level meter", "Red from -3 dBFS, where the limiter works"),
                    (
                        "Version",
                        concat!("BIRD ", env!("CARGO_PKG_VERSION"), ", VST3 and CLAP"),
                    ),
                ];
                for (x, items) in [(214., left), (616., right)] {
                    for (i, (title, text)) in items.into_iter().enumerate() {
                        let y = 178. + i as f32 * 58.;
                        c.bold(x, y, 16., title, INK);
                        c.text(x, y + 22., 15., text, MUTED);
                    }
                }
                if c.key(ui, "closehelp", 214., 544., 110., 44., "Close", true) || all.clicked() {
                    self.help = false;
                }
            });
    }
}
/// The partials of a body, at their pitch above the note and their strength.
/// How each partial of a body rings out: time across (8 s), pitch up, fading as it decays.
fn body_view(c: &Canvas, p: &Patch, which: usize, x: f32, y: f32, w: f32, h: f32, color: Color32) {
    use Control::*;
    let (model, morph, decay, damping) = [
        (MaterialA, MorphA, DecayA, DampingA),
        (MaterialB, MorphB, DecayB, DampingB),
    ][which];
    c.line((x, y + h), (x + w, y + h), 1., LINE);
    let model = p.get(model).round() as usize % 6;
    let share = p.get(morph);
    let along = |r: f32| (r.ln() / 24_f32.ln()).clamp(0., 1.);
    for (model, share) in [(model, 1. - share), ((model + 1) % 6, share)] {
        let partials = timbre::partials(
            model,
            p.get(Structure),
            p.get(Scan),
            p.get(Position),
            p.get(damping),
        );
        for (ratio, gain) in partials {
            let gain = gain * share;
            if gain < 0.002 {
                continue;
            }
            let row = y + h - 3. - along(ratio) * (h - 6.);
            let life = p.get(decay) * (1. - p.get(damping) * along(ratio) * 0.85);
            let len = (life / 8.).clamp(0.02, 1.) * w;
            let (a, b) = (c.pt(x, row - 1.), c.pt(x + len, row + 1.));
            let strong = color.gamma_multiply((gain.sqrt() * 1.6).min(1.));
            let mut mesh = epaint::Mesh::default();
            mesh.colored_vertex(pos2(a.x, a.y), strong);
            mesh.colored_vertex(pos2(b.x, a.y), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(b.x, b.y), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(a.x, b.y), strong);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            c.p.add(Shape::mesh(mesh));
        }
    }
    c.right(x + w, y + 2., 12., value_string(decay, p), MUTED);
}
/// The exciter's level across its view, 0..1.
fn exciter_level(p: &Patch, u: f32) -> f32 {
    use Control::*;
    // Bow, blow and reed are always held; the others burst, then hold at the energy.
    let held = matches!(p.get(Exciter).round() as usize, 1 | 2 | 7);
    let rise = (0.02 + p.get(Attack) * 0.4).min(0.5);
    let fall = 0.03 + p.get(Position) * 0.12;
    let sustain = 1. - (-u / rise * 3.).exp();
    let level = if held {
        sustain
    } else {
        ((-u / fall).exp() + p.get(Energy) * sustain).min(1.)
    };
    level * p.get(Force)
}
/// A steady pseudo-random value in -1..1, so the drawn noise doesn't flicker.
fn noise(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535. * 2. - 1.
}
/// The last output samples.
fn scope(c: &Canvas, s: &Shared, x: f32, y: f32, w: f32, h: f32) {
    c.line((x, y + h / 2.), (x + w, y + h / 2.), 1., LINE);
    let points = s.scope.iter().enumerate().map(|(i, v)| {
        let v = f32::from_bits(v.load(Ordering::Relaxed)).clamp(-1., 1.);
        let at = x + w * i as f32 / (s.scope.len() - 1) as f32;
        (at, y + h / 2. - v * h / 2.)
    });
    c.path(points.collect(), 1.6, SLATE);
}
/// Two seconds of an LFO.
fn lfo_view(c: &Canvas, p: &Patch, rate: Control, shape: Control, x: f32, y: f32, w: f32, h: f32) {
    let shape = p.get(shape).round() as usize;
    let points = (0..=240).map(|i| {
        let u = i as f32 / 240.;
        let phase = (u * 2. * p.get(rate)).fract();
        let v = match SHAPE_NAMES.get(shape) {
            Some(&"TRIANGLE") => 1. - 4. * (phase - 0.5).abs(),
            Some(&"SQUARE") => 1. - 2. * (phase >= 0.5) as u8 as f32,
            _ => (phase * std::f32::consts::TAU).sin(),
        };
        (x + w * u, y + h / 2. - v * h * 0.46)
    });
    c.path(points.collect(), 1.6, SLATE);
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    #[test]
    fn the_plugin_window_keeps_its_shape_and_limits() {
        assert_eq!(window_size_for(1180.), (1180, 720));
        assert_eq!(window_size_for(1770.), (1770, 1080));
        assert_eq!(window_size_for(10.), (960, 586));
        assert_eq!(window_size_for(9000.), (2360, 1440));
    }
}
