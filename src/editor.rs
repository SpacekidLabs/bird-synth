//! Custom-drawn egui interface shared by the VST3/CLAP editor and standalone app.
use crate::controls::{
    self, Control, Patch, Shared, MODEL_NAMES, PRESET_GROUPS, PRESET_NAMES, ROUTES, SHAPE_NAMES,
    SPECS,
};
use crate::dice::{Dice, SECTION_NAMES};
use crate::macros::{Macro, MACROS};
use crate::presets::{Library, SaveError};
use crate::timbre;
use crate::update_check::{BannerStyle, UpdateCheck};
use nih_plug_egui::egui::*;
use nih_plug_egui::EguiState;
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
const BG: Color32 = Color32::from_rgb(230, 234, 232);
const PANEL: Color32 = Color32::from_rgb(248, 250, 249);
const INK: Color32 = Color32::from_rgb(24, 33, 30);
const MUTED: Color32 = Color32::from_rgb(74, 85, 81);
const LINE: Color32 = Color32::from_rgb(213, 220, 217);
const SLATE: Color32 = Color32::from_rgb(61, 74, 69);
const BODY_A: Color32 = Color32::from_rgb(166, 54, 10);
const BODY_B: Color32 = Color32::from_rgb(31, 95, 139);
const HOVER: Color32 = Color32::from_rgb(66, 73, 66);
const ON_INK: Color32 = Color32::from_rgb(160, 175, 168);
const WARM: Color32 = Color32::from_rgb(255, 150, 100);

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
    fonts
}

pub struct EditorState {
    fonts_set: bool,
    advanced: bool,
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
    loaded_this_frame: bool,
    /// The "Update available" banner; only the plugin and the standalone app check.
    update: Option<UpdateCheck>,
}
impl Default for EditorState {
    fn default() -> Self {
        Self {
            fonts_set: false,
            advanced: false,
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
}
/// Groups the edits made while the pointer is down into one host gesture per
/// parameter, so a drag is one automation pass and one undo step.
pub struct Gestures {
    open: [bool; controls::N],
}
impl Default for Gestures {
    fn default() -> Self {
        Self {
            open: [false; controls::N],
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
}
struct Canvas {
    p: Painter,
    origin: Pos2,
    s: f32,
}
impl Canvas {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x * self.s, y * self.s)
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pt(x, y), vec2(w * self.s, h * self.s))
    }
    fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color32) {
        self.p.rect_filled(self.rect(x, y, w, h), r * self.s, col);
    }
    fn border(&self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color32) {
        self.p.rect_stroke(
            self.rect(x, y, w, h),
            r * self.s,
            Stroke::new(1.5 * self.s, col),
            StrokeKind::Inside,
        );
    }
    fn write(&self, x: f32, y: f32, at: Align2, font: FontId, text: impl ToString, col: Color32) {
        self.p.text(self.pt(x, y), at, text, font, col);
    }
    fn text(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::proportional(size * self.s);
        self.write(x, y, Align2::LEFT_TOP, font, text, col);
    }
    fn bold(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::monospace(size * self.s);
        self.write(x, y, Align2::LEFT_TOP, font, text, col);
    }
    fn right(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::monospace(size * self.s);
        self.write(x, y, Align2::RIGHT_TOP, font, text, col);
    }
    fn center(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        let font = FontId::monospace(size * self.s);
        self.write(x, y, Align2::CENTER_CENTER, font, text, col);
    }
    fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, col: Color32) {
        self.p.line_segment(
            [self.pt(a.0, a.1), self.pt(b.0, b.1)],
            Stroke::new(width * self.s, col),
        );
    }
    fn path(&self, points: Vec<(f32, f32)>, width: f32, col: Color32) {
        self.p.add(Shape::line(
            points.into_iter().map(|(x, y)| self.pt(x, y)).collect(),
            Stroke::new(width * self.s, col),
        ));
    }
    fn hit(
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
/// Title, colour, column, top, height and rows.
type Section = (&'static str, Color32, usize, f32, f32, &'static [Row]);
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
        shared: &Shared,
        resize: Option<&EguiState>,
    ) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        self.loaded_this_frame = false;
        if !self.fonts_set {
            ctx.set_fonts(fonts());
            self.fonts_set = true;
        }
        if p.values != self.last_patch.values {
            if let Some(index) = (0..PRESET_NAMES.len()).find(|&i| controls::preset(i).matches(p)) {
                self.preset = index;
                self.user = None;
                self.modified = false;
            } else if let Some(index) = self.library.find(p) {
                self.user = Some(index);
                self.modified = false;
            } else {
                self.modified = true;
            }
        }
        let before = *p;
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
            self.header(ui, &c, p, shared);
            if self.advanced {
                self.advanced(ui, &c, p, shared);
            } else {
                self.front(ui, &c, p, shared);
            }
            if self.menu.is_some() {
                self.dropdown(ui, &c, p);
            }
            if self.preset_open {
                self.preset_menu(ui, &c, p);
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
        if p.values != before.values && !self.loaded_this_frame {
            self.modified = true;
        }
        self.last_patch = *p;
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
    fn header(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, s: &Shared) {
        c.bold(20., 17., 31., "BIRD", INK);
        if c.key(ui, "previous", 104., 16., 44., 44., "‹", false) {
            self.step_preset(-1, p);
        }
        let name = format!(
            "{}{}",
            self.preset_name(),
            if self.modified { ", edited" } else { "" }
        );
        if c.key(
            ui,
            "preset_open",
            156.,
            16.,
            280.,
            44.,
            "",
            self.preset_open,
        ) {
            self.preset_open = !self.preset_open;
            self.menu = None;
            self.open_presets();
        }
        let col = if self.preset_open { PANEL } else { INK };
        c.bold(170., 27., 17., name, col);
        if c.key(ui, "next", 444., 16., 44., 44., "›", false) {
            self.step_preset(1, p);
        }
        if c.key(ui, "save", 500., 16., 64., 44., "Save", false) {
            self.preset_open = true;
            self.menu = None;
            self.open_presets();
            self.start_naming(ui);
        }
        self.dice_buttons(ui, c, p);
        for (row, peak) in [&s.peak_l, &s.peak_r].into_iter().enumerate() {
            let level = f32::from_bits(peak.load(Ordering::Relaxed));
            let part = ((20. * level.max(0.00001).log10() + 60.) / 60.).clamp(0., 1.);
            let y = 28. + row as f32 * 12.;
            c.fill(724., y, 250., 8., 0., LINE);
            c.fill(724., y, 250. * part, 8., 0., INK);
            // The limiter works above -3 dBFS.
            if part > 0.95 {
                c.fill(961.5, y, 250. * part - 237.5, 8., 0., BODY_A);
            }
        }
        if s.mts_connected.load(Ordering::Relaxed) > 0 {
            c.right(974., 49., 11., "MTS-ESP connected", BODY_B);
        }
        if c.key(ui, "help", 990., 16., 44., 44., "?", self.help) {
            self.help = !self.help;
        }
        let label = if self.advanced {
            "Front page"
        } else {
            "Advanced"
        };
        if c.key(ui, "page", 1042., 16., 118., 44., label, !self.advanced) {
            self.advanced = !self.advanced;
            self.preset_open = false;
            self.menu = None;
        }
    }
    fn dice_buttons(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        let hint = "Random sound. Sections locked on the Advanced page and the level stay.";
        if c.key(ui, "dice", 572., 16., 60., 44., "Dice", false) {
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
        c.hit(ui, "dice_hint", 572., 16., 60., 44., Sense::hover())
            .on_hover_text(hint);
        if !self.history.is_empty() && c.key(ui, "dice_back", 640., 16., 60., 44., "Back", false) {
            if let Some(mut previous) = self.history.pop() {
                previous.set(Control::Gain, p.get(Control::Gain));
                *p = previous;
            }
        }
    }
    fn load_preset(&mut self, i: usize, p: &mut Patch) {
        self.loaded_this_frame = true;
        self.preset = i;
        self.user = None;
        *p = controls::preset(i);
        self.modified = false;
        self.preset_open = false;
        self.status.clear();
    }
    fn load_user(&mut self, i: usize, p: &mut Patch) {
        let Some(entry) = self.library.entries.get(i) else {
            return;
        };
        self.loaded_this_frame = true;
        *p = entry.patch;
        self.status.clear();
        self.user = Some(i);
        self.modified = false;
        self.preset_open = false;
    }
    fn step_preset(&mut self, by: isize, p: &mut Patch) {
        let factory = PRESET_NAMES.len();
        let count = factory + self.library.entries.len();
        let now = self.user.map_or(self.preset, |i| factory + i) as isize;
        let next = (now + by).rem_euclid(count as isize) as usize;
        if next < factory {
            self.load_preset(next, p);
        } else {
            self.load_user(next - factory, p);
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
    fn save_preset(&mut self, p: &Patch) {
        let Some(name) = self.naming.clone() else {
            return;
        };
        match self.library.save(&name, p, self.confirm_replace) {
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
    fn preset_menu(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        // The lists below are laid out from (24, 157).
        let origin = c.origin + vec2(80., -89.) * c.s;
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
                self.user_list(ui, c, p);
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
    fn user_list(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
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
                self.load_user(i, p);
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
            self.name_field(ui, c, p);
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
                    let _ = std::process::Command::new("open").arg(&folder).status();
                });
            }
        }
    }
    fn name_field(&mut self, ui: &mut Ui, c: &Canvas, p: &Patch) {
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
            self.save_preset(p);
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
    fn exciter_view(&self, c: &Canvas, p: &Patch, x: f32, y: f32, w: f32, h: f32) {
        use Control::*;
        let kind = p.get(Exciter).round() as usize;
        // Bow, blow and reed are always held; the others burst, then hold at the energy.
        let held = matches!(kind, 1 | 2 | 7);
        let rise = (0.02 + p.get(Attack) * 0.4).min(0.5);
        let fall = 0.03 + p.get(Position) * 0.12;
        let grains = matches!(kind, 5 | 6);
        let spacing = (60. / p.get(Density)).clamp(2., 24.);
        let mut t = 0.;
        while t < w {
            let u = t / w;
            let sustain = 1. - (-u / rise * 3.).exp();
            let level = if held {
                sustain
            } else {
                ((-u / fall).exp() + p.get(Energy) * sustain).min(1.)
            } * p.get(Force);
            let half = (level * h * 0.46).max(0.8);
            let middle = y + h / 2.;
            c.line((x + t, middle - half), (x + t, middle + half), 1.6, SLATE);
            t += if grains { spacing } else { 3. };
        }
    }
    fn advanced(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, s: &Shared) {
        use Control::*;
        let panels: [Section; 7] = [
            (
                "Exciter",
                SLATE,
                0,
                76.,
                438.,
                &[
                    (Exciter, ""),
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
                ],
            ),
            (
                "Body A",
                BODY_A,
                1,
                76.,
                258.,
                &[
                    (MaterialA, ""),
                    (MorphA, "Morph to the next body"),
                    (TuneA, "Tune"),
                    (DecayA, "Decay"),
                    (DampingA, "Damping"),
                    (DispersionA, "Dispersion"),
                ],
            ),
            (
                "Body B",
                BODY_B,
                2,
                76.,
                258.,
                &[
                    (MaterialB, ""),
                    (MorphB, "Morph to the next body"),
                    (TuneB, "Tune"),
                    (DecayB, "Decay"),
                    (DampingB, "Damping"),
                    (DispersionB, "Dispersion"),
                ],
            ),
            (
                "LFO 1",
                SLATE,
                1,
                346.,
                168.,
                &[(LfoShape, ""), (LfoRate, "Rate")],
            ),
            (
                "LFO 2",
                SLATE,
                2,
                346.,
                168.,
                &[(Lfo2Shape, ""), (Lfo2Rate, "Rate")],
            ),
            (
                "Both bodies",
                SLATE,
                3,
                76.,
                438.,
                &[
                    (Topology, ""),
                    (Coupling, "Coupling"),
                    (Balance, "Share of B"),
                    (Structure, "Structure"),
                    (Scan, "Spectral scan"),
                    (Ring, "Ring modulation"),
                    (ScaleSnap, "Snap to MTS-ESP scale"),
                    (Motion, "Motion"),
                    (MotionRate, "Motion rate"),
                ],
            ),
            (
                "Envelope and output",
                SLATE,
                4,
                76.,
                438.,
                &[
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
                ],
            ),
        ];
        for (title, color, column, y, h, rows) in panels {
            let (x, w) = (20. + column as f32 * 230.4, 218.4);
            c.panel(x, y, w, h, 32., title, color);
            for (n, row) in rows.iter().enumerate() {
                let yy = y + 41. + n as f32 * 36.;
                if row.1.is_empty() {
                    self.choice(ui, c, p, row.0, x + 12., yy - 2., w - 24., 30.);
                } else {
                    self.bar(ui, c, p, *row, x + 12., yy, w - 24., 13.5, color);
                }
            }
        }
        for (x, rate, shape) in [(250.4, LfoRate, LfoShape), (480.8, Lfo2Rate, Lfo2Shape)] {
            lfo_view(c, p, rate, shape, x + 12., 462., 194.4, 42.);
        }
        c.panel(20., 526., 1140., 174., 0., "", SLATE);
        c.bold(34., 537., 16., "Modulation", INK);
        c.text(640., 538., 14., "Keep when rolling", MUTED);
        for (i, name) in SECTION_NAMES.iter().enumerate() {
            let x = 752. + i as f32 * 80.;
            if c.key(
                ui,
                ("lock", i),
                x,
                533.,
                76.,
                28.,
                &sentence(name),
                self.locked[i],
            ) {
                self.locked[i] = !self.locked[i];
            }
        }
        if c.key(ui, "panic", 1084., 533., 64., 28., "Stop", false) {
            s.panic.store(1, Ordering::Relaxed);
            self.keyboard_notes = 0;
        }
        for (i, route) in ROUTES.into_iter().enumerate() {
            let x = 34. + (i / 4) as f32 * 562.;
            let y = 569. + (i % 4) as f32 * 32.;
            self.choice(ui, c, p, route[0], x, y, 128., 28.);
            c.center(x + 141., y + 14., 15., "→", MUTED);
            self.choice(ui, c, p, route[1], x + 154., y, 146., 28.);
            let col = if p.get(route[2]).abs() < 0.001 {
                MUTED
            } else {
                INK
            };
            self.bar(ui, c, p, (route[2], ""), x + 312., y + 8., 190., 16., col);
            c.right(x + 546., y + 5., 14., value_string(route[2], p), col);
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
fn body_view(c: &Canvas, p: &Patch, which: usize, x: f32, y: f32, w: f32, h: f32, color: Color32) {
    use Control::*;
    let (model, morph, damping) =
        [(MaterialA, MorphA, DampingA), (MaterialB, MorphB, DampingB)][which];
    c.line((x, y + h), (x + w, y + h), 1., LINE);
    let model = p.get(model).round() as usize % 6;
    let share = p.get(morph);
    for (model, share) in [(model, 1. - share), ((model + 1) % 6, share)] {
        let partials = timbre::partials(
            model,
            p.get(Structure),
            p.get(Scan),
            p.get(Position),
            p.get(damping),
        );
        for (ratio, gain) in partials {
            let at = x + 5. + (w - 10.) * (ratio.ln() / 24_f32.ln()).min(1.);
            let tall = (gain * share).sqrt() * h * 1.5;
            if tall > 1. {
                c.line((at, y + h), (at, y + h - tall.min(h)), 2.5, color);
            }
        }
    }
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
