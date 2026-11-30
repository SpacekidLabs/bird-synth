//! Custom-drawn egui interface shared by the VST3/CLAP editor and standalone app.
use crate::controls::{
    self, Control, Patch, Shared, DESTS, EXCITER_NAMES, MODEL_NAMES, PRESET_NAMES, PRESET_TAGS,
    ROUTES, SOURCES, SPECS,
};
use crate::dice::{Dice, SECTION_NAMES};
use crate::presets::{Library, SaveError};
use nih_plug_egui::egui::{self, *};
use std::{f32::consts::PI, sync::atomic::Ordering};

pub const WIDTH: f32 = 1280.;
pub const HEIGHT: f32 = 860.;
const BG: Color32 = Color32::from_rgb(233, 232, 225);
const PANEL: Color32 = Color32::from_rgb(244, 243, 237);
const INK: Color32 = Color32::from_rgb(40, 46, 43);
const MUTED: Color32 = Color32::from_rgb(120, 125, 114);
const LINE: Color32 = Color32::from_rgb(207, 209, 197);
const ORANGE: Color32 = Color32::from_rgb(220, 91, 42);
const SAGE: Color32 = Color32::from_rgb(119, 140, 113);
const BLUE: Color32 = Color32::from_rgb(106, 144, 163);
const CREAM: Color32 = Color32::from_rgb(234, 231, 217);
const HOVER: Color32 = Color32::from_rgb(66, 73, 66);

pub struct EditorState {
    tab: usize,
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
    drag_start: f32,
    octave: i8,
    mouse_note: Option<u8>,
    keyboard_notes: u64,
    patch_source: Option<usize>,
    show_cables: bool,
    last_patch: Patch,
    loaded_this_frame: bool,
    route_page: usize,
}
impl Default for EditorState {
    fn default() -> Self {
        Self {
            tab: 0,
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
            status: "Drag a knob to shape your sound. Double-click to reset.".into(),
            drag_start: 0.,
            octave: 0,
            mouse_note: None,
            keyboard_notes: 0,
            patch_source: None,
            show_cables: true,
            last_patch: Patch::default(),
            loaded_this_frame: false,
            route_page: 0,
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
            Stroke::new(self.s, col),
            StrokeKind::Inside,
        );
    }
    fn text(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        self.p.text(
            self.pt(x, y),
            Align2::LEFT_TOP,
            text,
            FontId::proportional(size * self.s),
            col,
        );
    }
    fn mono(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        self.p.text(
            self.pt(x, y),
            Align2::LEFT_TOP,
            text,
            FontId::monospace(size * self.s),
            col,
        );
    }
    fn center(&self, x: f32, y: f32, size: f32, text: impl ToString, col: Color32) {
        self.p.text(
            self.pt(x, y),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size * self.s),
            col,
        );
    }
    fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, col: Color32) {
        self.p.line_segment(
            [self.pt(a.0, a.1), self.pt(b.0, b.1)],
            Stroke::new(width * self.s, col),
        );
    }
    fn circle(&self, x: f32, y: f32, r: f32, col: Color32) {
        self.p.circle_filled(self.pt(x, y), r * self.s, col);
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
    fn button(
        &self,
        ui: &mut Ui,
        id: impl std::hash::Hash,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        selected: bool,
    ) -> bool {
        let r = self
            .hit(ui, id, x, y, w, h, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if selected {
            self.fill(x, y, w, h, 4., INK);
        } else if r.hovered() {
            self.fill(x, y, w, h, 4., Color32::from_rgb(222, 224, 213));
        }
        self.center(
            x + w / 2.,
            y + h / 2.,
            11.,
            label,
            if selected { PANEL } else { INK },
        );
        r.clicked()
    }
    fn section(&self, x: f32, y: f32, num: &str, label: &str, w: f32) {
        self.mono(x, y, 10., num, ORANGE);
        self.text(x + 26., y - 1., 11., label, INK);
        self.line((x + w - 30., y + 6.), (x + w, y + 6.), 1., LINE);
    }
    fn panel(&self, x: f32, y: f32, w: f32, h: f32) {
        self.fill(x, y + 2., w, h, 7., Color32::from_rgb(219, 220, 209));
        self.fill(x, y, w, h, 7., PANEL);
        self.border(x, y, w, h, 7., LINE);
    }
    fn port(&self, x: f32, y: f32, color: Color32, active: bool) {
        self.circle(x, y, 6.8, LINE);
        self.circle(x, y, 5., if active { color } else { INK });
        self.circle(x, y, 2., if active { CREAM } else { MUTED });
    }
}
fn value_string(c: Control, p: &Patch) -> String {
    let s = SPECS[c as usize];
    let v = p.get(c);
    if controls::is_ring_out(c as usize, v) {
        return "RING OUT".into();
    }
    match s.unit {
        "%" => format!("{:.0}%", v * 100.),
        "s" => {
            if v < 0.1 {
                format!("{:.0} ms", v * 1000.)
            } else {
                format!("{v:.2} s")
            }
        }
        "st" => format!("{v:+.1}"),
        "Hz" => format!("{v:.2} Hz"),
        "dB" => format!("{v:.1} dB"),
        _ => format!("{v:.1}"),
    }
}
impl EditorState {
    pub fn with_library(library: Library) -> Self {
        Self {
            library,
            ..Self::default()
        }
    }
    fn preset_name(&self) -> &str {
        match self.user.and_then(|i| self.library.entries.get(i)) {
            Some(entry) => &entry.name,
            None => PRESET_NAMES[self.preset],
        }
    }
    pub fn draw(&mut self, ctx: &Context, p: &mut Patch, shared: &Shared) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        self.loaded_this_frame = false;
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
        visual.selection.bg_fill = ORANGE;
        ctx.set_visuals(visual);
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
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
                match self.tab {
                    0 => self.instrument(ui, &c, p, shared),
                    1 => self.evolution(ui, &c, p),
                    _ => self.patch_bay(ui, &c, p),
                }
                self.keyboard(ui, &c, shared);
                c.line((24., 829.), (1256., 829.), 1., LINE);
                c.circle(
                    29.,
                    845.,
                    2.5,
                    if shared.audio_ok.load(Ordering::Relaxed) > 0 {
                        SAGE
                    } else {
                        ORANGE
                    },
                );
                c.mono(
                    40.,
                    838.,
                    9.,
                    format!(
                        "{} kHz  /  {} OF 12 VOICES",
                        shared.sample_rate.load(Ordering::Relaxed) / 1000,
                        shared.voices.load(Ordering::Relaxed)
                    ),
                    MUTED,
                );
                c.text(365., 838., 10., &self.status, MUTED);
                let mts_connected = shared.mts_connected.load(Ordering::Relaxed) > 0;
                c.mono(
                    900.,
                    838.,
                    9.,
                    if mts_connected {
                        "MTS-ESP CONNECTED"
                    } else {
                        "TUNING: 12-TET"
                    },
                    if mts_connected { SAGE } else { MUTED },
                );
                c.mono(
                    1114.,
                    838.,
                    9.,
                    concat!("BIRD  /  v", env!("CARGO_PKG_VERSION")),
                    MUTED,
                );
                if self.preset_open {
                    self.preset_menu(ui, &c, p);
                }
                if self.help {
                    self.help_panel(ui, &c, shared);
                }
            });
        if p.values != before.values && !self.loaded_this_frame {
            self.modified = true;
        }
        self.last_patch = *p;
        self.computer_keyboard(ctx, shared);
    }
    fn header(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, s: &Shared) {
        // A small origami bird: the mark echoes the waveguide paths below.
        c.p.add(Shape::convex_polygon(
            vec![
                c.pt(25., 32.),
                c.pt(49., 45.),
                c.pt(69., 21.),
                c.pt(58., 53.),
                c.pt(43., 58.),
            ],
            INK,
            Stroke::NONE,
        ));
        c.p.add(Shape::convex_polygon(
            vec![c.pt(43., 58.), c.pt(53., 59.), c.pt(30., 69.)],
            ORANGE,
            Stroke::NONE,
        ));
        c.text(82., 22., 39., "BIRD", INK);
        c.line((198., 29.), (198., 65.), 1., LINE);
        c.text(218., 30., 13., "WAVEGUIDE", INK);
        c.mono(218., 48., 10., "LABORATORY", MUTED);
        c.mono(
            833.,
            37.,
            10.,
            "PHYSICAL MODELLING.  NEW POSSIBILITIES.",
            MUTED,
        );
        if c.button(ui, "help", 1209., 29., 34., 34., "?", false) {
            self.help = !self.help;
        }
        c.border(1209., 29., 34., 34., 17., LINE);
        c.line((24., 85.), (1256., 85.), 1., LINE);
        c.fill(24., 101., 390., 48., 5., INK);
        c.mono(
            40.,
            109.,
            8.,
            if self.user.is_some() {
                "YOUR PRESETS"
            } else {
                PRESET_TAGS[self.preset]
            },
            Color32::from_rgb(152, 165, 149),
        );
        c.text(
            40.,
            124.,
            15.,
            format!(
                "{}{}",
                self.preset_name(),
                if self.modified { "  ·" } else { "" }
            ),
            PANEL,
        );
        if c.hit(ui, "preset_open", 24., 101., 312., 48., Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.preset_open = !self.preset_open;
            self.open_presets();
        }
        c.path(vec![(323., 122.), (327., 126.), (331., 122.)], 1.2, CREAM);
        if c.button(ui, "previous", 346., 108., 28., 34., "‹", true) {
            self.step_preset(-1, p);
        }
        if c.button(ui, "next", 377., 108., 28., 34., "›", true) {
            self.step_preset(1, p);
        }
        for (i, (x, w, name)) in [
            (432., 114., "INSTRUMENT"),
            (550., 100., "EVOLUTION"),
            (654., 106., "PATCH BAY"),
        ]
        .iter()
        .enumerate()
        {
            let r = c
                .hit(ui, format!("tab{i}"), *x, 101., *w, 48., Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            c.center(
                x + w / 2.,
                121.,
                11.,
                *name,
                if i == self.tab { INK } else { MUTED },
            );
            if i == self.tab {
                c.fill(*x + 12., 146., *w - 24., 2.5, 1., ORANGE);
            }
            if r.clicked() {
                self.tab = i;
                self.preset_open = false;
            }
        }
        self.dice_buttons(ui, c, p);
        c.mono(1080., 109., 8., "OUTPUT", MUTED);
        for (row, peak) in [
            s.peak_l.load(Ordering::Relaxed),
            s.peak_r.load(Ordering::Relaxed),
        ]
        .into_iter()
        .enumerate()
        {
            let level = f32::from_bits(peak);
            let normalized = ((20. * level.max(0.00001).log10() + 60.) / 60.).clamp(0., 1.);
            for i in 0..25 {
                c.fill(
                    1080. + i as f32 * 5.8,
                    126. + row as f32 * 7.,
                    4.,
                    4.,
                    0.5,
                    if i as f32 / 25. < normalized {
                        if i > 21 {
                            ORANGE
                        } else {
                            SAGE
                        }
                    } else {
                        LINE
                    },
                );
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
        self.status = format!("Loaded {}", PRESET_NAMES[i]);
    }
    fn dice_buttons(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        let hint = "Random sound. Locked sections and the output level stay.";
        c.hit(ui, "dice_hint", 784., 108., 58., 34., Sense::hover())
            .on_hover_text(hint);
        if c.button(ui, "dice", 784., 108., 58., 34., "DICE", true) {
            let dice = self.dice.get_or_insert_with(|| {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                Dice::new(now.map_or(1, |t| t.as_nanos() as u64))
            });
            if self.history.len() == HISTORY {
                self.history.remove(0);
            }
            self.history.push(*p);
            *p = dice.roll(p, self.locked);
            self.status = "Rolled a new sound. BACK returns to the one before.".into();
        }
        if !self.history.is_empty()
            && c.button(ui, "dice_back", 846., 108., 50., 34., "BACK", false)
        {
            if let Some(mut previous) = self.history.pop() {
                previous.set(Control::Gain, p.get(Control::Gain));
                *p = previous;
                self.status = "Back to the sound before the roll.".into();
            }
        }
        c.mono(906., 108., 8., "LOCK", MUTED);
        for (i, name) in SECTION_NAMES.iter().enumerate() {
            let x = 904. + i as f32 * 41.;
            let r = c
                .hit(ui, ("lock", i), x, 121., 39., 21., Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let locked = self.locked[i];
            c.fill(x, 121., 39., 21., 3., if locked { ORANGE } else { PANEL });
            c.center(
                x + 19.5,
                131.5,
                8.,
                *name,
                if locked { PANEL } else { MUTED },
            );
            if r.clicked() {
                self.locked[i] = !locked;
            }
        }
    }
    fn load_user(&mut self, i: usize, p: &mut Patch) {
        let Some(entry) = self.library.entries.get(i) else {
            return;
        };
        self.loaded_this_frame = true;
        *p = entry.patch;
        self.status = format!("Loaded {}", entry.name);
        self.user = Some(i);
        self.modified = false;
        self.preset_open = false;
    }
    /// Factory patches come first, then your own.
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
                self.status = format!("Saved {}", self.library.entries[index].name);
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
        let Some(name) = self.library.entries.get(i).map(|e| e.name.clone()) else {
            return;
        };
        self.status = if self.library.delete(i) {
            format!("Deleted {name}")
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
    fn preset_menu(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        Area::new(Id::new("presets"))
            .order(Order::Foreground)
            .fixed_pos(c.pt(24., 157.))
            .show(ui.ctx(), |ui| {
                let panel = Canvas {
                    p: ui.painter().clone(),
                    origin: c.origin,
                    s: c.s,
                };
                let c = &panel;
                // Keeps clicks and drags off the controls below.
                ui.allocate_rect(c.rect(24., 157., 800., 489.), Sense::click_and_drag());
                c.fill(24., 157., 800., 489., 6., INK);
                self.factory_list(ui, c, p);
                c.line(
                    (424., 173.),
                    (424., 630.),
                    1.,
                    Color32::from_rgb(63, 72, 62),
                );
                self.user_list(ui, c, p);
            });
    }
    fn factory_list(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        c.mono(41., 173., 9., "EXPLORE THE COLLECTION", SAGE);
        for i in 0..PRESET_NAMES.len() {
            let y = 195. + i as f32 * 36.;
            let r = c.hit(ui, ("preset", i), 32., y, 384., 36., Sense::click());
            if r.hovered() {
                c.fill(32., y, 384., 36., 4., HOVER);
            }
            let loaded = self.user.is_none() && i == self.preset;
            c.text(
                43.,
                y + 8.,
                13.,
                PRESET_NAMES[i],
                if loaded { ORANGE } else { CREAM },
            );
            if r.clicked() {
                self.load_preset(i, p);
            }
        }
    }
    fn user_list(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        c.mono(441., 173., 9., "YOUR PRESETS", SAGE);
        let count = self.library.entries.len();
        if count == 0 {
            c.text(443., 203., 13., "Save a sound and it appears here.", MUTED);
        }
        let pages = count.div_ceil(USER_ROWS).max(1);
        self.user_page = self.user_page.min(pages - 1);
        let first = self.user_page * USER_ROWS;
        for (row, i) in (first..count.min(first + USER_ROWS)).enumerate() {
            let y = 195. + row as f32 * 36.;
            if self.confirm_delete == Some(i) {
                c.text(443., y + 8., 13., "Delete this preset file?", ORANGE);
                if c.button(ui, "delete_yes", 664., y + 5., 70., 26., "DELETE", true) {
                    self.delete_preset(i);
                    return;
                }
                if c.button(ui, "delete_no", 738., y + 5., 70., 26., "KEEP", true) {
                    self.confirm_delete = None;
                }
                continue;
            }
            let r = c.hit(ui, ("user_preset", i), 432., y, 346., 36., Sense::click());
            let x = c.hit(ui, ("user_delete", i), 780., y, 36., 36., Sense::click());
            if r.hovered() || x.hovered() {
                c.fill(432., y, 384., 36., 4., HOVER);
                c.center(798., y + 18., 15., "×", CREAM);
            }
            c.text(
                443.,
                y + 8.,
                13.,
                &self.library.entries[i].name,
                if self.user == Some(i) { ORANGE } else { CREAM },
            );
            if r.clicked() {
                self.load_user(i, p);
            }
            if x.clicked() {
                self.confirm_delete = Some(i);
            }
        }
        if pages > 1 {
            if c.button(ui, "user_back", 441., 562., 28., 24., "‹", true) {
                self.user_page = (self.user_page + pages - 1) % pages;
            }
            let label = format!("{} / {pages}", self.user_page + 1);
            c.center(494., 574., 10., label, CREAM);
            if c.button(ui, "user_forward", 519., 562., 28., 24., "›", true) {
                self.user_page = (self.user_page + 1) % pages;
            }
        }
        c.line(
            (441., 592.),
            (807., 592.),
            1.,
            Color32::from_rgb(63, 72, 62),
        );
        if self.naming.is_some() {
            self.name_field(ui, c, p);
            return;
        }
        if c.button(ui, "save_as", 432., 602., 110., 32., "SAVE SOUND…", true) {
            let loaded = self.user.and_then(|i| self.library.entries.get(i));
            self.naming = Some(match loaded {
                Some(entry) => entry.name.clone(),
                None => "My sound".into(),
            });
            ui.memory_mut(|m| m.request_focus(Id::new("preset_name")));
        }
        if let Some(folder) = self.library.folder() {
            if c.button(ui, "folder", 690., 602., 118., 32., "SHOW FOLDER", true) {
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
            c.text(443., 609., 13., "That name is taken. Replace it?", ORANGE);
        } else if let Some(name) = &mut self.naming {
            let field = TextEdit::singleline(name)
                .id(Id::new("preset_name"))
                .char_limit(48)
                .font(FontId::proportional(13. * c.s))
                .text_color(INK)
                .background_color(CREAM);
            ui.put(c.rect(443., 604., 205., 28.), field);
        }
        let label = if self.confirm_replace {
            "REPLACE"
        } else {
            "SAVE"
        };
        if c.button(ui, "save_name", 664., 602., 70., 32., label, true)
            || (enter && !self.confirm_replace)
        {
            self.save_preset(p);
        }
        if c.button(ui, "save_cancel", 738., 602., 70., 32., "CANCEL", true) {
            self.naming = None;
            self.confirm_replace = false;
        }
    }
    fn knob(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        id: Control,
        x: f32,
        y: f32,
        radius: f32,
        label: &str,
        color: Color32,
    ) {
        let r = c
            .hit(
                ui,
                ("knob", id as usize),
                x - radius - 10.,
                y - radius - 9.,
                radius * 2. + 20.,
                radius * 2. + 44.,
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeVertical)
            .on_hover_text(format!(
                "{} · Drag up/down. Shift = fine. Double-click = reset.",
                SPECS[id as usize].name
            ));
        if r.drag_started() {
            self.drag_start = p.normalized(id);
        }
        if r.dragged() {
            let fine = ui.input(|i| if i.modifiers.shift { 0.15 } else { 1. });
            self.drag_start =
                (self.drag_start - r.drag_delta().y / (170. * c.s) * fine).clamp(0., 1.);
            p.set_normalized(id, self.drag_start);
            self.status = format!("{}   {}", SPECS[id as usize].name, value_string(id, p));
        }
        if r.double_clicked() {
            p.set(id, SPECS[id as usize].default);
        }
        let value = p.normalized(id);
        let start = PI * 0.75;
        let sweep = PI * 1.5;
        let arc = |amount: f32| {
            (0..=56)
                .map(|i| {
                    let a = start + sweep * amount * i as f32 / 56.;
                    (x + (radius + 5.) * a.cos(), y + (radius + 5.) * a.sin())
                })
                .collect()
        };
        c.path(arc(1.), 2., LINE);
        c.path(arc(value.max(0.002)), 2.7, color);
        c.circle(x, y + 2.8, radius + 1., Color32::from_rgb(196, 198, 188));
        c.circle(x, y, radius, INK);
        c.circle(x, y - 1., radius - 3., Color32::from_rgb(52, 58, 53));
        let a = start + sweep * value;
        c.line(
            (x + (radius - 10.) * a.cos(), y + (radius - 10.) * a.sin()),
            (x + (radius - 3.) * a.cos(), y + (radius - 3.) * a.sin()),
            2.,
            CREAM,
        );
        c.center(x, y + radius + 18., 9.5, label, MUTED);
        c.center(x, y + radius + 32., 11., value_string(id, p), INK);
        if r.hovered() {
            c.p.circle_stroke(
                c.pt(x, y),
                (radius + 8.) * c.s,
                Stroke::new(0.7 * c.s, color),
            );
        }
    }
    fn slider(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        id: Control,
        x: f32,
        y: f32,
        w: f32,
        color: Color32,
    ) {
        let r = c
            .hit(
                ui,
                ("slider", id as usize),
                x,
                y - 8.,
                w,
                23.,
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if (r.dragged() || r.clicked()) && r.interact_pointer_pos().is_some() {
            let mouse = r.interact_pointer_pos().unwrap();
            p.set_normalized(id, ((mouse.x - c.pt(x, y).x) / (w * c.s)).clamp(0., 1.));
        }
        if r.double_clicked() {
            p.set(id, SPECS[id as usize].default);
        }
        c.fill(x, y, w, 3., 1., LINE);
        let v = p.normalized(id);
        c.fill(x, y, w * v, 3., 1., color);
        c.circle(x + w * v, y + 1.5, 5., PANEL);
        c.circle(x + w * v, y + 1.5, 3., color);
    }
    fn selectors(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        id: Control,
        x: f32,
        y: f32,
        w: f32,
        names: &[&str],
    ) {
        c.fill(x, y, w, 29., 4., BG);
        let step = w / names.len() as f32;
        for (i, name) in names.iter().enumerate() {
            if c.button(
                ui,
                ("selector", id as usize, i),
                x + i as f32 * step + 2.,
                y + 2.,
                step - 4.,
                25.,
                name,
                p.get(id).round() as usize == i,
            ) {
                p.set(id, i as f32);
            }
        }
    }
    fn instrument(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, s: &Shared) {
        use Control::*;
        c.section(24., 175., "01", "EXCITER", 250.);
        c.section(290., 175., "02", "COUPLED RESONATORS", 646.);
        c.section(952., 175., "03", "SPACE & OUTPUT", 304.);
        c.panel(24., 200., 250., 315.);
        c.panel(290., 200., 646., 315.);
        c.panel(952., 200., 304., 315.);
        c.text(42., 215., 19., "The beginning of sound.", INK);
        c.fill(42., 246., 214., 62., 4., BG);
        for (i, name) in EXCITER_NAMES.iter().enumerate() {
            if c.button(
                ui,
                ("exciter_mode", i),
                44. + (i % 4) as f32 * 53.,
                248. + (i / 4) as f32 * 29.,
                50.,
                26.,
                name,
                p.get(Exciter).round() as usize == i,
            ) {
                p.set(Exciter, i as f32);
            }
        }
        // Excitation impulse / friction visual.
        c.fill(42., 316., 214., 40., 4., BG);
        for i in 1..7 {
            c.line(
                (42. + i as f32 * 30., 320.),
                (42. + i as f32 * 30., 351.),
                0.5,
                LINE,
            );
        }
        c.line((47., 338.), (251., 338.), 0.6, LINE);
        let mode = p.get(Exciter) as usize;
        let points = (0..214)
            .map(|i| {
                let t = i as f32 / 214.;
                let amp = match mode {
                    0 => (-7. * t).exp(),
                    1 => 0.6 + (t * 10.).sin() * 0.2,
                    2 => 0.5 * (t * 31.).sin().abs() + 0.2,
                    _ => {
                        if t < 0.1 {
                            1. - t * 10.
                        } else {
                            0.03
                        }
                    }
                };
                let wave = (t * 88. + p.get(Position) * 10.).sin() * (t * 49.).cos();
                (42. + i as f32, 337. - wave * amp * 16.)
            })
            .collect();
        c.path(points, 1.3, ORANGE);
        self.knob(ui, c, p, Brightness, 82., 395., 24., "BRIGHTNESS", ORANGE);
        self.knob(ui, c, p, Position, 167., 395., 24., "POSITION", ORANGE);
        c.text(42., 471., 9., "FORCE", MUTED);
        self.slider(ui, c, p, Force, 91., 477., 72., ORANGE);
        c.mono(179., 470., 10., value_string(Force, p), INK);
        c.text(42., 492., 9., "TEXTURE", MUTED);
        self.slider(ui, c, p, Texture, 91., 498., 72., ORANGE);
        c.port(244., 489., ORANGE, true);
        // Two independent waveguides inside one physical module.
        c.line((613., 216.), (613., 459.), 1., LINE);
        self.resonator(ui, c, p, 0, 308.);
        self.resonator(ui, c, p, 1, 631.);
        c.fill(306., 468., 614., 31., 4., BG);
        c.port(322., 483., ORANGE, true);
        c.text(337., 478., 9., "A", INK);
        c.line((354., 483.), (398., 483.), 1., LINE);
        c.mono(407., 476., 9., "COUPLING", MUTED);
        self.slider(ui, c, p, Coupling, 482., 482., 163., ORANGE);
        c.mono(660., 476., 10., value_string(Coupling, p), INK);
        c.line((704., 483.), (739., 483.), 1., LINE);
        c.text(752., 478., 9., "A / B", MUTED);
        self.slider(ui, c, p, Balance, 791., 482., 82., SAGE);
        c.port(904., 483., SAGE, true);
        // A quiet, technical scope with actual audio samples.
        c.text(972., 215., 19., "A little room to breathe.", INK);
        c.fill(972., 250., 264., 91., 4., INK);
        c.mono(
            984.,
            260.,
            8.,
            "STEREO FIELD",
            Color32::from_rgb(151, 164, 145),
        );
        for i in 0..5 {
            c.line(
                (984., 282. + i as f32 * 10.),
                (1223., 282. + i as f32 * 10.),
                0.5,
                Color32::from_rgb(59, 69, 59),
            );
        }
        let points = (0..192)
            .map(|i| {
                let v = f32::from_bits(s.scope[i].load(Ordering::Relaxed));
                (984. + i as f32 * 1.25, 305. - (v * 150.).clamp(-25., 25.))
            })
            .collect();
        c.path(points, 1.1, SAGE);
        c.circle(1218., 265., 2.5, SAGE);
        self.knob(ui, c, p, Space, 1003., 379., 19., "MIX", SAGE);
        self.knob(ui, c, p, Size, 1071., 379., 19., "SIZE", SAGE);
        self.knob(ui, c, p, Width, 1139., 379., 19., "WIDTH", SAGE);
        self.knob(ui, c, p, Gain, 1207., 379., 19., "LEVEL", ORANGE);
        c.line((972., 449.), (1236., 449.), 1., LINE);
        c.mono(972., 465., 9., "LOW PASS", MUTED);
        self.slider(ui, c, p, Cutoff, 1050., 472., 127., SAGE);
        c.mono(
            1187.,
            465.,
            9.,
            format!("{:.1}k", controls::cutoff_hz(p.get(Cutoff)) / 1000.),
            INK,
        );
        c.text(972., 491., 9., "DIFFUSION NETWORK", MUTED);
        c.mono(1151., 491., 9., "STEREO  ↗", SAGE);
        self.modulators(ui, c, p);
    }
    fn resonator(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch, which: usize, x: f32) {
        use Control::*;
        let (mat, tune, decay, damp, disp, col, letter) = if which == 0 {
            (MaterialA, TuneA, DecayA, DampingA, DispersionA, ORANGE, "A")
        } else {
            (MaterialB, TuneB, DecayB, DampingB, DispersionB, SAGE, "B")
        };
        c.fill(x, 216., 27., 27., 4., col);
        c.center(x + 13.5, 229.5, 13., letter, PANEL);
        c.text(
            x + 39.,
            216.,
            18.,
            MODEL_NAMES[p.get(mat).round().clamp(0., 5.) as usize],
            INK,
        );
        c.mono(
            x + 39.,
            237.,
            8.,
            if p.get(mat) < 2. {
                "TUNED WAVEGUIDE"
            } else {
                "12-MODE RESONANT BODY"
            },
            MUTED,
        );
        if c.button(
            ui,
            ("material", which),
            x + 239.,
            216.,
            44.,
            27.,
            "↻",
            false,
        ) {
            p.set(mat, (p.get(mat) + 1.) % MODEL_NAMES.len() as f32);
        }
        let rect = c.rect(x, 262., 286., 80.);
        c.p.rect_filled(rect, 4. * c.s, BG);
        for i in 0..9 {
            c.line(
                (x + 14. + i as f32 * 32., 269.),
                (x + 14. + i as f32 * 32., 336.),
                0.5,
                LINE,
            );
        }
        c.line((x + 9., 302.), (x + 277., 302.), 0.7, LINE);
        let time = ui.input(|i| i.time) as f32;
        if p.get(mat) >= 2. {
            for i in 0..12 {
                let t = i as f32 / 11.;
                let focus = t - p.get(Control::Scan);
                let amplitude = (0.2 + 0.8 * (-focus * focus * 14.).exp())
                    * (20. + 7. * (time * 0.5 + t * 6.).sin());
                let px = x + 14. + t * 256.;
                c.line((px, 325.), (px, 325. - amplitude * 1.7), 2., col);
                c.circle(px, 325. - amplitude * 1.7, 2., col);
            }
        } else {
            for layer in 0..3 {
                let pts = (0..200)
                    .map(|i| {
                        let t = i as f32 / 199.;
                        let envelope = (t * PI).sin();
                        let freq = 3. + which as f32 * 2. + p.get(disp) * 4.;
                        let wave = (t * PI * freq + time * 0.35 + layer as f32 * 0.28).sin();
                        (
                            x + 12. + t * 263.,
                            302. + wave * envelope * (25. - layer as f32 * 4.),
                        )
                    })
                    .collect();
                c.path(
                    pts,
                    if layer == 0 { 1.4 } else { 0.8 },
                    if layer == 0 {
                        col
                    } else {
                        col.gamma_multiply(0.3)
                    },
                );
            }
        }
        c.circle(x + 12., 302., 3., col);
        c.circle(x + 275., 302., 3., col);
        c.mono(
            x + 10.,
            327.,
            7.,
            if which == 0 {
                "EXCITE →"
            } else {
                "← REFLECT"
            },
            MUTED,
        );
        let labels = ["TUNE", "DECAY", "DAMPING", "INHARMONIC"];
        for (i, id) in [tune, decay, damp, disp].into_iter().enumerate() {
            self.knob(
                ui,
                c,
                p,
                id,
                x + 32. + i as f32 * 73.,
                389.,
                23.,
                labels[i],
                col,
            );
        }
    }
    fn modulators(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        use Control::*;
        c.section(24., 541., "04", "MOTION", 666.);
        c.section(706., 541., "05", "MODULATION ROUTING", 550.);
        c.panel(24., 565., 340., 166.);
        c.panel(380., 565., 310., 166.);
        c.panel(706., 565., 550., 166.);
        c.text(42., 580., 14., "Amplitude envelope", INK);
        c.mono(278., 583., 9., "ENV 1", MUTED);
        c.fill(42., 611., 170., 79., 4., BG);
        for i in 0..4 {
            c.line(
                (49., 627. + i as f32 * 16.),
                (205., 627. + i as f32 * 16.),
                0.6,
                LINE,
            );
        }
        let attack = 10. + p.normalized(Attack) * 80.;
        let release = 30. + p.normalized(Release) * 70.;
        let pts = vec![
            (49., 680.),
            (49. + attack, 622.),
            (99., 640.),
            (205. - release, 640.),
            (205., 680.),
        ];
        c.p.add(Shape::convex_polygon(
            vec![
                c.pt(49., 680.),
                c.pt(49. + attack, 622.),
                c.pt(99., 640.),
                c.pt(205. - release, 640.),
                c.pt(205., 680.),
            ],
            SAGE.gamma_multiply(0.13),
            Stroke::NONE,
        ));
        c.path(pts, 1.7, SAGE);
        self.knob(ui, c, p, Attack, 250., 643., 18., "ATTACK", SAGE);
        self.knob(ui, c, p, Release, 316., 643., 18., "RELEASE", SAGE);
        c.port(48., 713., BLUE, true);
        c.mono(61., 706., 8., "GATE → ENVELOPE", MUTED);
        c.text(398., 580., 14., "Low frequency oscillator", INK);
        c.mono(643., 583., 9., "LFO 1", MUTED);
        c.fill(398., 611., 179., 59., 4., BG);
        c.line((405., 641.), (570., 641.), 0.6, LINE);
        let shape = p.get(LfoShape) as usize;
        let points = (0..170)
            .map(|i| {
                let t = i as f32 / 85.;
                let v = match shape {
                    1 => 1. - 4. * (t.fract() - 0.5).abs(),
                    2 => {
                        if t.fract() < 0.5 {
                            1.
                        } else {
                            -1.
                        }
                    }
                    _ => (t * PI * 2.).sin(),
                };
                (403. + i as f32, 640. - v * 20.)
            })
            .collect();
        c.path(points, 1.6, BLUE);
        self.knob(ui, c, p, LfoRate, 633., 642., 22., "RATE", BLUE);
        self.selectors(
            ui,
            c,
            p,
            LfoShape,
            398.,
            687.,
            179.,
            &["SINE", "TRI", "SQR"],
        );
        c.port(670., 713., BLUE, true);
        if c.button(
            ui,
            "route_page",
            1147.,
            534.,
            109.,
            22.,
            if self.route_page == 0 {
                "ROUTES 1–4"
            } else {
                "ROUTES 5–8"
            },
            false,
        ) {
            self.route_page = 1 - self.route_page;
        }
        self.routing_rows(ui, c, p, 716., 578., 529., 34., self.route_page * 4, 4);
    }
    fn choice(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        id: Control,
        x: f32,
        y: f32,
        w: f32,
        names: &[&str],
    ) {
        let mut value = p.get(id).round().clamp(0., (names.len() - 1) as f32) as usize;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(c.rect(x, y, w, 24.))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Button, FontId::proportional(10. * c.s));
                ui.style_mut()
                    .text_styles
                    .insert(TextStyle::Body, FontId::proportional(11. * c.s));
                ui.spacing_mut().interact_size.y = 20. * c.s;
                ComboBox::from_id_salt(("choice", id as usize))
                    .width(w * c.s)
                    .selected_text(names[value])
                    .show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            ui.selectable_value(&mut value, i, *name);
                        }
                    });
            },
        );
        p.set(id, value as f32);
    }
    fn routing_rows(
        &mut self,
        ui: &mut Ui,
        c: &Canvas,
        p: &mut Patch,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        start: usize,
        count: usize,
    ) {
        for (visible, i) in (start..start + count).enumerate() {
            let route = ROUTES[i];
            let yy = y + visible as f32 * h;
            let col = [BLUE, ORANGE, SAGE, INK, BLUE, SAGE, ORANGE, INK][i];
            c.port(x + 10., yy + 10., col, p.get(route[2]).abs() > 0.001);
            self.choice(ui, c, p, route[0], x + 24., yy - 2., w * 0.23, &SOURCES);
            c.line((x + w * 0.28, yy + 10.), (x + w * 0.3, yy + 10.), 1., MUTED);
            c.path(
                vec![
                    (x + w * 0.3 - 3., yy + 7.),
                    (x + w * 0.3, yy + 10.),
                    (x + w * 0.3 - 3., yy + 13.),
                ],
                1.,
                MUTED,
            );
            self.choice(ui, c, p, route[1], x + w * 0.32, yy - 2., w * 0.27, &DESTS);
            self.slider(ui, c, p, route[2], x + w * 0.63, yy + 10., w * 0.23, col);
            c.mono(
                x + w * 0.9,
                yy + 3.,
                10.,
                format!("{:+.0}", p.get(route[2]) * 100.),
                col,
            );
            if visible + 1 < count {
                c.line((x + 24., yy + h - 6.), (x + w, yy + h - 6.), 0.6, LINE);
            }
        }
    }
    fn patch_bay(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        c.section(
            24.,
            175.,
            "↳",
            "THE PATCH BAY · 9 SOURCES / 15 DESTINATIONS",
            1232.,
        );
        c.panel(24., 200., 1232., 315.);
        c.text(
            46.,
            218.,
            22.,
            "Connect the behavior, not just the sound.",
            INK,
        );
        c.text(
            46.,
            251.,
            12.,
            "Select a source jack, then a destination. Eight bipolar routes run for every voice.",
            MUTED,
        );
        if c.button(
            ui,
            "showcables",
            1092.,
            219.,
            142.,
            30.,
            if self.show_cables {
                "CABLES ON"
            } else {
                "CABLES OFF"
            },
            self.show_cables,
        ) {
            self.show_cables = !self.show_cables;
        }
        let colors = [BLUE, ORANGE, SAGE, INK, BLUE, SAGE, ORANGE, MUTED, INK];
        let srcpos = |i: usize| (310. + i as f32 * 110., 328.);
        let dstpos = |i: usize| {
            (
                326. + (i % 8) as f32 * 125.,
                if i < 8 { 415. } else { 476. },
            )
        };
        c.mono(48., 315., 9., "SOURCES", MUTED);
        c.mono(48., 432., 9., "DESTINATIONS", MUTED);
        if self.show_cables {
            for route in ROUTES {
                if p.get(route[2]).abs() < 0.001 {
                    continue;
                }
                let src = p.get(route[0]).round().clamp(0., 8.) as usize;
                let dst = p.get(route[1]).round().clamp(0., 14.) as usize;
                let a = srcpos(src);
                let b = dstpos(dst);
                let ap = c.pt(a.0, a.1);
                let bp = c.pt(b.0, b.1);
                c.p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [ap, ap + vec2(0., 80. * c.s), bp - vec2(0., 45. * c.s), bp],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(
                        (1. + p.get(route[2]).abs() * 2.) * c.s,
                        colors[src].gamma_multiply(0.65),
                    ),
                ));
            }
        }
        for (i, name) in SOURCES.iter().enumerate() {
            let (x, y) = srcpos(i);
            if self.patch_source == Some(i) {
                c.fill(x - 47., y - 32., 94., 46., 4., BG);
                c.border(x - 47., y - 32., 94., 46., 4., colors[i]);
            }
            c.center(x, y - 20., 9., *name, INK);
            c.port(x, y, colors[i], true);
            if c.hit(
                ui,
                ("source_port", i),
                x - 48.,
                y - 34.,
                96.,
                53.,
                Sense::click(),
            )
            .clicked()
            {
                self.patch_source = Some(i);
                self.status = format!("{} selected. Choose a destination.", name);
            }
        }
        for (i, name) in DESTS.iter().enumerate() {
            let (x, y) = dstpos(i);
            c.port(x, y, ORANGE, true);
            c.center(x, y + 20., 8.5, *name, MUTED);
            if c.hit(
                ui,
                ("dest_port", i),
                x - 58.,
                y - 13.,
                116.,
                48.,
                Sense::click(),
            )
            .clicked()
            {
                if let Some(src) = self.patch_source.take() {
                    let slot = ROUTES
                        .iter()
                        .position(|r| p.get(r[2]).abs() < 0.001)
                        .unwrap_or(7);
                    p.set(ROUTES[slot][0], src as f32);
                    p.set(ROUTES[slot][1], i as f32);
                    p.set(ROUTES[slot][2], 0.25);
                    self.status = format!("Slot {}: {} → {}", slot + 1, SOURCES[src], name);
                }
            }
        }
        c.section(24., 535., "01", "ROUTES 1–4", 600.);
        c.section(648., 535., "02", "ROUTES 5–8", 608.);
        c.panel(24., 559., 600., 172.);
        c.panel(640., 559., 616., 172.);
        self.routing_rows(ui, c, p, 34., 573., 576., 36., 0, 4);
        self.routing_rows(ui, c, p, 650., 573., 592., 36., 4, 4);
    }
    fn evolution(&mut self, ui: &mut Ui, c: &Canvas, p: &mut Patch) {
        use Control::*;
        c.section(24., 175., "04", "EXCITATION & ENERGY", 380.);
        c.section(420., 175., "05", "MATERIAL CONTINUUM", 430.);
        c.section(866., 175., "06", "SPECTRAL REACTIONS", 390.);
        c.panel(24., 200., 380., 246.);
        c.panel(420., 200., 430., 246.);
        c.panel(866., 200., 390., 246.);
        c.text(44., 215., 18., "Keep the material in motion.", INK);
        for (i, (id, label)) in [
            (Energy, "ENERGY"),
            (Density, "DENSITY"),
            (FmRatio, "FM RATIO"),
            (FmIndex, "FM INDEX"),
            (ExciterMorph, "EXCITER MIX"),
            (Fold, "WAVEFOLD"),
            (Motion, "MOTION"),
            (MotionRate, "DRIFT RATE"),
        ]
        .into_iter()
        .enumerate()
        {
            self.knob(
                ui,
                c,
                p,
                id,
                72. + (i % 4) as f32 * 94.,
                if i < 4 { 278. } else { 384. },
                21.,
                label,
                if i < 4 { ORANGE } else { BLUE },
            );
        }
        c.text(440., 215., 18., "Two bodies. Infinite material.", INK);
        for (i, (id, label)) in [
            (MorphA, "A MORPH"),
            (MorphB, "B MORPH"),
            (Structure, "STRUCTURE"),
            (Scan, "SCAN"),
            (ScaleSnap, "SCALE SNAP"),
        ]
        .into_iter()
        .enumerate()
        {
            self.knob(ui, c, p, id, 469. + i as f32 * 83., 283., 25., label, SAGE);
        }
        c.mono(
            440.,
            358.,
            9.,
            format!(
                "A: {} → {}",
                MODEL_NAMES[p.get(MaterialA) as usize],
                MODEL_NAMES[(p.get(MaterialA) as usize + 1) % 6]
            ),
            MUTED,
        );
        c.mono(
            650.,
            358.,
            9.,
            format!(
                "B: {} → {}",
                MODEL_NAMES[p.get(MaterialB) as usize],
                MODEL_NAMES[(p.get(MaterialB) as usize + 1) % 6]
            ),
            MUTED,
        );
        c.mono(440., 392., 9., "TOPOLOGY", MUTED);
        self.selectors(
            ui,
            c,
            p,
            Topology,
            517.,
            383.,
            311.,
            &controls::TOPOLOGY_NAMES,
        );
        c.text(
            440.,
            423.,
            10.,
            "Morph and scan preserve the fundamental frequency.",
            MUTED,
        );
        c.text(886., 215., 18., "Let the spectrum react.", INK);
        for (i, (id, label)) in [
            (Ring, "RING MOD"),
            (Formant, "VOWEL"),
            (FormantMix, "FORMANT MIX"),
        ]
        .into_iter()
        .enumerate()
        {
            self.knob(
                ui,
                c,
                p,
                id,
                925. + i as f32 * 123.,
                283.,
                25.,
                label,
                ORANGE,
            );
        }
        c.fill(886., 354., 350., 64., 4., BG);
        for peak in 0..3 {
            let center =
                0.15 + peak as f32 * 0.29 + (p.get(Formant) * 7. + peak as f32).sin() * 0.06;
            let pts = (0..180)
                .map(|i| {
                    let t = i as f32 / 179.;
                    let y = 409. - (-((t - center) * 13.).powi(2)).exp() * (38. - peak as f32 * 7.);
                    (891. + t * 340., y)
                })
                .collect();
            c.path(pts, 1.3, [ORANGE, SAGE, BLUE][peak]);
        }
        c.mono(886., 425., 9., "A       E       I       O       U", MUTED);
        c.section(24., 472., "07", "MOTION GENERATORS", 1232.);
        c.panel(24., 496., 380., 235.);
        c.panel(420., 496., 370., 235.);
        c.panel(806., 496., 450., 235.);
        c.text(44., 513., 18., "LFO 2", INK);
        c.mono(308., 520., 9., "BIPOLAR", BLUE);
        c.fill(44., 548., 234., 98., 4., BG);
        let shape = p.get(Lfo2Shape).round() as usize;
        let pts = (0..226)
            .map(|i| {
                let t = i as f32 / 113.;
                let v = match shape {
                    1 => 1. - 4. * (t.fract() - 0.5).abs(),
                    2 => {
                        if t.fract() < 0.5 {
                            1.
                        } else {
                            -1.
                        }
                    }
                    _ => (t * PI * 2.).sin(),
                };
                (48. + i as f32, 597. - v * 34.)
            })
            .collect();
        c.path(pts, 1.6, BLUE);
        self.knob(ui, c, p, Lfo2Rate, 336., 591., 25., "RATE", BLUE);
        self.selectors(ui, c, p, Lfo2Shape, 44., 673., 234., &controls::SHAPE_NAMES);
        c.text(440., 513., 18., "The timbre of a gesture.", INK);
        c.fill(440., 548., 236., 98., 4., BG);
        let pts = (0..226)
            .map(|i| {
                let t = i as f32 / 225.;
                (
                    445. + i as f32,
                    639. - (-t * 8. / p.get(TimbreDecay).sqrt()).exp() * 79.,
                )
            })
            .collect();
        c.path(pts, 1.6, SAGE);
        self.knob(ui, c, p, TimbreDecay, 731., 591., 24., "DECAY", SAGE);
        c.mono(440., 678., 9., "NOTE ON → TIMBRE ENVELOPE", SAGE);
        c.text(
            440.,
            702.,
            10.,
            "Separate from amplitude. Patch it into FM, scan or morph.",
            MUTED,
        );
        c.text(826., 513., 18., "A different life for every voice.", INK);
        c.fill(826., 548., 410., 98., 4., INK);
        let time = ui.input(|i| i.time) as f32;
        for layer in 0..3 {
            let pts = (0..240)
                .map(|i| {
                    let t = i as f32 / 239.;
                    let v = (t * 8. + time * 0.25 + layer as f32 * 2.).sin() * 0.6
                        + (t * 19. + layer as f32).cos() * 0.4;
                    (831. + t * 400., 596. + v * (15. + p.get(Motion) * 23.))
                })
                .collect();
            c.path(pts, 1.2, [BLUE, SAGE, ORANGE][layer]);
        }
        c.text(
            826.,
            661.,
            11.,
            "Smooth random motion, velocity, pressure and key tracking.",
            MUTED,
        );
        if c.button(
            ui,
            "evolution_to_patch",
            826.,
            686.,
            200.,
            30.,
            "OPEN PATCH BAY",
            true,
        ) {
            self.tab = 2;
        }
        c.mono(1040., 696., 9., "8 ROUTES / 15 TARGETS", MUTED);
    }
    fn keyboard(&mut self, ui: &mut Ui, c: &Canvas, s: &Shared) {
        c.fill(24., 749., 1232., 66., 5., INK);
        c.mono(40., 758., 8., "OCTAVE", Color32::from_rgb(150, 159, 146));
        if c.button(ui, "oct_down", 34., 777., 25., 26., "−", true) {
            self.octave = (self.octave - 1).max(-1);
            self.keyboard_notes = 0;
        }
        c.center(81., 790., 12., format!("{:+}", self.octave), CREAM);
        if c.button(ui, "oct_up", 103., 777., 25., 26., "+", true) {
            self.octave = (self.octave + 1).min(1);
            self.keyboard_notes = 0;
        }
        c.line(
            (143., 760.),
            (143., 803.),
            1.,
            Color32::from_rgb(63, 72, 62),
        );
        let start = 164.;
        let kw = 40.;
        let y = 755.;
        let key_h = 54.;
        let base = (48i16 + self.octave as i16 * 12) as u8;
        let active = s.active_notes.load(Ordering::Relaxed) | s.keys.load(Ordering::Relaxed);
        let mut rectangles = Vec::new();
        let whites = [0, 2, 4, 5, 7, 9, 11];
        for i in 0..21 {
            let note = base + (i / 7) as u8 * 12 + whites[i % 7];
            if note >= 96 {
                continue;
            }
            let x = start + i as f32 * kw;
            let on = active & (1u64 << (note - 36)) != 0;
            c.fill(
                x,
                y,
                kw - 2.,
                key_h,
                2.,
                if on {
                    Color32::from_rgb(219, 168, 126)
                } else {
                    CREAM
                },
            );
            if i % 7 == 0 {
                c.mono(
                    x + 7.,
                    y + 40.,
                    8.,
                    format!("C{}", note / 12 - 1),
                    if on { INK } else { MUTED },
                );
            }
            rectangles.push((c.rect(x, y, kw - 2., key_h), note));
        }
        for i in 0..21 {
            let sem = whites[i % 7];
            let note = base + (i / 7) as u8 * 12 + sem + 1;
            if sem == 4 || sem == 11 || note >= 96 {
                continue;
            }
            let x = start + i as f32 * kw + 28.;
            let on = active & (1u64 << (note - 36)) != 0;
            c.fill(x, y, 17., 33., 2., if on { ORANGE } else { INK });
            c.fill(
                x + 3.,
                y + 2.,
                11.,
                25.,
                1.,
                if on {
                    ORANGE
                } else {
                    Color32::from_rgb(54, 61, 53)
                },
            );
            rectangles.push((c.rect(x, y, 17., 33.), note));
        }
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let down = ui.input(|i| i.pointer.primary_down());
        self.mouse_note = if down {
            pointer.and_then(|pos| {
                rectangles
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(pos))
                    .map(|(_, n)| *n)
            })
        } else {
            None
        };
        c.line(
            (1028., 760.),
            (1028., 803.),
            1.,
            Color32::from_rgb(63, 72, 62),
        );
        c.mono(
            1050.,
            759.,
            8.,
            "PLAY SOMETHING",
            Color32::from_rgb(150, 159, 146),
        );
        c.text(1050., 782., 10., "A W S E D F T G …", CREAM);
        if c.button(ui, "panic", 1192., 765., 49., 36., "STOP", true) {
            s.panic.store(1, Ordering::Relaxed);
            self.keyboard_notes = 0;
            self.mouse_note = None;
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
        let mouse = if focused {
            self.mouse_note.map(|n| 1u64 << (n - 36)).unwrap_or(0)
        } else {
            0
        };
        s.keys.store(self.keyboard_notes | mouse, Ordering::Relaxed);
    }
    fn help_panel(&mut self, ui: &mut Ui, c: &Canvas, s: &Shared) {
        let c = Canvas {
            p: ui
                .ctx()
                .layer_painter(LayerId::new(Order::Foreground, Id::new("help"))),
            origin: c.origin,
            s: c.s,
        };
        c.fill(0., 0., WIDTH, HEIGHT, 0., Color32::from_black_alpha(95));
        c.panel(240., 150., 800., 560.);
        c.mono(276., 180., 10., "WELCOME TO THE LABORATORY", ORANGE);
        c.text(276., 206., 32., "Sound, with a life of its own.", INK);
        c.text(
            276.,
            256.,
            13.,
            "Start with a preset, then play. Turn the knobs to find your sound.",
            MUTED,
        );
        c.line((276., 290.), (1004., 290.), 1., LINE);
        for (i, (title, desc)) in [
            ("SHAPE", "Drag knobs up or down. Hold Shift for fine steps."),
            ("RESET", "Double-click a knob or slider."),
            ("PLAY", "Keys A W S E D F T G Y H U J K, or the mouse."),
            ("PATCH", "Click a source jack, then a destination."),
            ("EXPLORE", "Click the preset name to browse."),
            (
                "STOP",
                "Silences all voices and the space at once. Use it if a note hangs.",
            ),
        ]
        .iter()
        .enumerate()
        {
            let y = 310. + i as f32 * 49.;
            c.mono(276., y, 10., *title, ORANGE);
            c.text(276., y + 17., 12., *desc, MUTED);
        }
        c.line((676., 306.), (676., 600.), 1., LINE);
        let rate = format!("{} Hz", s.sample_rate.load(Ordering::Relaxed));
        for (i, (title, value)) in [
            ("ENGINE", "Waveguides and twelve-mode bodies"),
            ("POLYPHONY", "12 voices; releasing notes give way first"),
            ("SAMPLE RATE", &rate),
            (
                "AUDIO",
                if s.audio_ok.load(Ordering::Relaxed) > 0 {
                    "Running"
                } else {
                    "Not running"
                },
            ),
            (
                "MIDI",
                "Notes, sustain, bend, mod wheel, pressure, all notes off",
            ),
            (
                "TUNING",
                if s.mts_connected.load(Ordering::Relaxed) > 0 {
                    "MTS-ESP master"
                } else {
                    "12-TET; follows an MTS-ESP master when there is one"
                },
            ),
        ]
        .iter()
        .enumerate()
        {
            let y = 310. + i as f32 * 49.;
            c.mono(704., y, 10., *title, SAGE);
            c.text(704., y + 17., 12., *value, MUTED);
        }
        if c.button(
            ui,
            "closehelp",
            276.,
            636.,
            194.,
            43.,
            "LET’S MAKE SOME SOUND",
            true,
        ) {
            self.help = false;
        }
        c.mono(
            860.,
            652.,
            9.,
            concat!("BIRD ", env!("CARGO_PKG_VERSION"), "  /  VST3  /  CLAP"),
            MUTED,
        );
    }
}
