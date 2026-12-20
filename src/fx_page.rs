//! BIRD's FX tab (NAPKIN "BIRD · FX tab" round 2 picks):
//! - Layout 1: Macros stay above, 5 slots below (y = 204..700, 220 px wide, 10 px gaps).
//! - Adding a: Empty by default, click a slot to open the dark add menu of the five free effects.
//! - Colour c: MULTI pastel cards with deeper pastel header bands and dark BIRD ink.
//! - Controls a: Mode dropdown, live visualiser, and five BIRD horizontal fill bars (4 params + Mix).

use crate::editor::{Canvas, BG, HEIGHT, HOVER, INK, MUTED, ON_INK, PANEL, WARM, WIDTH};
use crate::fx::{self, FxPatch, DEFAULT_ORDER, KNOBS, SLOTS, SPECS};
use nih_plug_egui::egui::*;
use std::f32::consts::PI;

#[derive(Default)]
pub(crate) struct FxUiState {
    pub(crate) add_menu: Option<usize>,
    pub(crate) mode_menu: Option<usize>,
    pub(crate) drag: Option<usize>,
    drag_value: f32,
}

impl FxUiState {
    pub(crate) fn close(&mut self) {
        self.add_menu = None;
        self.mode_menu = None;
    }
}

/// Exact MULTI pastel sheet + deeper band colours per effect (`SPECS` order:
/// Diode, Chorus, Delay, Reverb, Phaser).
fn pastel(fx: usize) -> (Color32, Color32) {
    match fx {
        0 => (
            Color32::from_rgb(0xb9, 0x9b, 0xe8),
            Color32::from_rgb(0xa4, 0x83, 0xdb),
        ), // Diode
        1 => (
            Color32::from_rgb(0x7f, 0xd3, 0xc4),
            Color32::from_rgb(0x65, 0xc2, 0xb2),
        ), // Chorus
        2 => (
            Color32::from_rgb(0x9c, 0xc4, 0xf2),
            Color32::from_rgb(0x81, 0xb1, 0xea),
        ), // Delay
        3 => (
            Color32::from_rgb(0xe3, 0xd3, 0xb0),
            Color32::from_rgb(0xd4, 0xbe, 0x91),
        ), // Reverb
        _ => (
            Color32::from_rgb(0xcf, 0xe2, 0x7a),
            Color32::from_rgb(0xba, 0xd1, 0x5a),
        ), // Phaser
    }
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0., 255.) as u8
    };
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn slot_box(i: usize) -> (f32, f32, f32, f32) {
    const TOP: f32 = 204.;
    const H: f32 = 496.;
    const W: f32 = 220.;
    const GAP: f32 = 10.;
    (20. + i as f32 * (W + GAP), TOP, W, H)
}

/// Dashed rounded rectangle in BIRD canvas coordinates.
fn dashed_rect(c: &Canvas, x: f32, y: f32, w: f32, h: f32, radius: f32, stroke: Stroke) {
    let r = c.rect(x, y, w, h);
    let rad = radius * c.s;
    let mut pts = Vec::with_capacity(32);
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -0.5_f32),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), 0.5),
        (pos2(r.left() + rad, r.top() + rad), 1.0),
    ];
    for (center, a0) in corners {
        for i in 0..=4 {
            let a = (a0 + i as f32 / 8.) * PI;
            pts.push(center + vec2(a.cos(), a.sin()) * rad);
        }
    }
    pts.push(pts[0]);
    c.p.extend(Shape::dashed_line(&pts, stroke, 5. * c.s, 4. * c.s));
}

fn grip(c: &Canvas, x: f32, y: f32, col: Color32) {
    for (dx, dy) in [(0., -4.), (0., 0.), (0., 4.), (4., -4.), (4., 0.), (4., 4.)] {
        c.p.circle_filled(c.pt(x + dx, y + dy), 1.15 * c.s, col);
    }
}

fn pull_bar(
    drag_value: &mut f32,
    ui: &Ui,
    r: &Response,
    left: f32,
    width: f32,
    now: f32,
) -> Option<f32> {
    if r.drag_started() {
        *drag_value = now;
    }
    if !(r.dragged() || r.clicked()) {
        return None;
    }
    if ui.input(|i| i.modifiers.shift) {
        *drag_value += r.drag_delta().x / width * 0.15;
    } else {
        *drag_value = (r.interact_pointer_pos()?.x - left) / width;
    }
    *drag_value = drag_value.clamp(0., 1.);
    Some(*drag_value)
}

pub(crate) fn draw(ui: &mut Ui, c: &Canvas, fx: &mut FxPatch, st: &mut FxUiState) {
    fx.clean();

    // Signal flow chevrons between slots.
    for i in 0..SLOTS - 1 {
        let (x, y, w, h) = slot_box(i);
        c.center(x + w + 5., y + h / 2., 13., "›", MUTED);
    }

    for i in 0..SLOTS {
        let (x, y, w, h) = slot_box(i);
        match fx::slot_fx(fx.slots[i]) {
            Some(effect) => {
                if draw_strip(ui, c, fx, st, i, effect, x, y, w, h) {
                    fx.slots[i] = 0;
                    if st.mode_menu == Some(i) {
                        st.mode_menu = None;
                    }
                }
            }
            None => {
                let r = c
                    .hit(ui, ("fx_empty", i), x, y, w, h, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let open = st.add_menu == Some(i);
                let bg = if r.hovered() || open {
                    PANEL
                } else {
                    mix_color(BG, PANEL, 0.55)
                };
                c.fill(x, y, w, h, 4., bg);
                if open || r.hovered() {
                    dashed_rect(
                        c,
                        x + 0.75,
                        y + 0.75,
                        w - 1.5,
                        h - 1.5,
                        4.,
                        Stroke::new(1.5 * c.s, INK),
                    );
                } else {
                    dashed_rect(
                        c,
                        x + 0.75,
                        y + 0.75,
                        w - 1.5,
                        h - 1.5,
                        4.,
                        Stroke::new(1.5 * c.s, INK.gamma_multiply(0.42)),
                    );
                }
                let cx = x + w / 2.;
                let cy = y + h / 2. - 20.;
                c.p.circle_stroke(
                    c.pt(cx, cy),
                    18. * c.s,
                    Stroke::new(1.5 * c.s, INK.gamma_multiply(0.42)),
                );
                c.center(cx, cy - 1., 23., "+", INK.gamma_multiply(0.65));
                c.center(cx, cy + 34., 16., "Add effect", INK.gamma_multiply(0.75));
                let slot_lbl = format!("Slot {}", i + 1);
                c.write(
                    cx,
                    cy + 54.,
                    Align2::CENTER_CENTER,
                    FontId::proportional(13. * c.s),
                    slot_lbl,
                    MUTED,
                );
                if r.clicked() {
                    st.add_menu = if open { None } else { Some(i) };
                    st.mode_menu = None;
                }
            }
        }
    }

    // Dragging a filled strip by its grip/number to swap slots.
    if let Some(from) = st.drag {
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let released = ui.input(|i| i.pointer.any_released());
        if let Some(pos) = pointer {
            let target = (0..SLOTS).find(|&j| {
                let (x, y, w, h) = slot_box(j);
                c.rect(x, y, w, h).contains(pos)
            });
            if let Some(to) = target {
                if to != from {
                    let (x, y, w, h) = slot_box(to);
                    c.p.rect_stroke(
                        c.rect(x, y, w, h),
                        4. * c.s,
                        Stroke::new(2.5 * c.s, INK),
                        StrokeKind::Inside,
                    );
                }
                if released && to != from {
                    fx.slots.swap(from, to);
                }
            }
            if let Some(effect) = fx::slot_fx(fx.slots[from]).filter(|_| !released) {
                let (sheet, _) = pastel(effect);
                let tag =
                    Rect::from_center_size(pos + vec2(0., -18. * c.s), vec2(110. * c.s, 28. * c.s));
                let painter = ui
                    .painter()
                    .clone()
                    .with_layer_id(LayerId::new(Order::Tooltip, Id::new("bird_fx_drag")));
                painter.rect_filled(tag, 4. * c.s, sheet);
                painter.rect_stroke(
                    tag,
                    4. * c.s,
                    Stroke::new(1.5 * c.s, INK),
                    StrokeKind::Inside,
                );
                painter.text(
                    tag.center(),
                    Align2::CENTER_CENTER,
                    fx::display_name(effect),
                    FontId::monospace(15. * c.s),
                    INK,
                );
            }
        }
        if released || pointer.is_none() {
            st.drag = None;
        }
    }

    // Foreground popups (Add effect menu / Mode dropdown).
    if let Some(slot) = st.add_menu {
        draw_add_menu(ui, c, fx, st, slot);
    }
    if let Some(slot) = st.mode_menu {
        match fx::slot_fx(fx.slots[slot]) {
            Some(effect) => draw_mode_menu(ui, c, fx, st, slot, effect),
            None => st.mode_menu = None,
        }
    }
}

/// Draws one filled FX strip. Returns `true` when its × remove button was clicked.
fn draw_strip(
    ui: &mut Ui,
    c: &Canvas,
    fx: &mut FxPatch,
    st: &mut FxUiState,
    slot: usize,
    effect: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> bool {
    let spec = &SPECS[effect];
    let on = fx.settings[effect].on;
    let (raw_sheet, raw_band) = pastel(effect);
    let card_bg = if on {
        raw_sheet
    } else {
        mix_color(raw_sheet, BG, 0.44)
    };
    let head_bg = if on {
        raw_band
    } else {
        mix_color(raw_band, BG, 0.44)
    };
    let fg = if on {
        INK
    } else {
        mix_color(INK, card_bg, 0.44)
    };
    let track_bg = mix_color(card_bg, INK, 0.16);
    let divider = mix_color(card_bg, INK, 0.16);
    let choice_bg = mix_color(card_bg, PANEL, 0.72);
    let head_h = 42.;

    // Card background + header band + crisp BIRD border.
    c.fill(x, y, w, h, 4., card_bg);
    c.fill(x, y, w, head_h, 4., head_bg);
    c.fill(x, y + head_h - 4., w, 4., 0., head_bg);
    c.border(
        x,
        y,
        w,
        h,
        4.,
        if on { INK } else { mix_color(INK, BG, 0.4) },
    );

    // Header: grip + slot number (drag to reorder), name, power dot, ×.
    let drag_r = c
        .hit(
            ui,
            ("fx_grip", slot),
            x + 4.,
            y + 4.,
            132.,
            head_h - 8.,
            Sense::drag(),
        )
        .on_hover_cursor(CursorIcon::Grab);
    if drag_r.drag_started() {
        st.drag = Some(slot);
        st.close();
    }
    grip(c, x + 12., y + head_h / 2., fg.gamma_multiply(0.75));
    c.write(
        x + 25.,
        y + head_h / 2.,
        Align2::LEFT_CENTER,
        FontId::proportional(13. * c.s),
        (slot + 1).to_string(),
        fg.gamma_multiply(0.75),
    );
    c.write(
        x + 38.,
        y + head_h / 2.,
        Align2::LEFT_CENTER,
        FontId::monospace(19. * c.s),
        fx::display_name(effect),
        fg,
    );

    // Power dot.
    let dot_cx = x + w - 42.;
    let dot_cy = y + head_h / 2.;
    let dot_r = c
        .hit(
            ui,
            ("fx_on", slot),
            dot_cx - 11.,
            dot_cy - 11.,
            22.,
            22.,
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if on {
        c.p.circle_filled(c.pt(dot_cx, dot_cy), 5.5 * c.s, fg);
    } else {
        c.p.circle_stroke(c.pt(dot_cx, dot_cy), 5.0 * c.s, Stroke::new(1.8 * c.s, fg));
    }
    if dot_r.hovered() {
        c.p.circle_stroke(
            c.pt(dot_cx, dot_cy),
            9.0 * c.s,
            Stroke::new(1.2 * c.s, fg.gamma_multiply(0.5)),
        );
    }
    if dot_r.clicked() {
        fx.settings[effect].on = !on;
    }

    // Remove × button.
    let x_cx = x + w - 18.;
    let x_cy = y + head_h / 2.;
    let x_r = c
        .hit(
            ui,
            ("fx_remove", slot),
            x_cx - 11.,
            x_cy - 11.,
            22.,
            22.,
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if x_r.hovered() {
        c.p.circle_filled(c.pt(x_cx, x_cy), 9.5 * c.s, mix_color(head_bg, INK, 0.14));
    }
    c.center(x_cx, x_cy - 0.5, 18., "×", fg);
    if x_r.clicked() {
        return true;
    }

    let (ix, iw) = (x + 14., w - 28.);

    // Mode dropdown box.
    let my = y + head_h + 12.;
    let mh = 34.;
    let mode_r = c
        .hit(ui, ("fx_mode", slot), ix, my, iw, mh, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let mode_open = st.mode_menu == Some(slot);
    c.fill(
        ix,
        my,
        iw,
        mh,
        4.,
        if mode_open || mode_r.hovered() {
            PANEL
        } else {
            choice_bg
        },
    );
    c.border(ix, my, iw, mh, 4., if on { INK } else { fg });
    let mode_idx = fx.settings[effect].mode.min(spec.modes.len() - 1);
    c.write(
        ix + 10.,
        my + mh / 2.,
        Align2::LEFT_CENTER,
        FontId::monospace(15. * c.s),
        fx::display_mode(effect, mode_idx),
        fg,
    );
    let (ax, ay) = (ix + iw - 17., my + mh / 2. - 2.5);
    c.path(vec![(ax, ay), (ax + 4.5, ay + 4.5), (ax + 9., ay)], 1.5, fg);
    if mode_r.clicked() {
        st.mode_menu = if mode_open { None } else { Some(slot) };
        st.add_menu = None;
    }

    // Live reactive effect visualiser.
    let vy = my + mh + 10.;
    let vh = 76.;
    draw_visualiser(c, effect, &fx.settings[effect], ix, vy, iw, vh, fg, divider);
    c.line((ix, vy + vh + 6.), (ix + iw, vy + vh + 6.), 1., divider);

    // Four parameter bars (BIRD horizontal fill bars).
    let bars_top = vy + vh + 18.;
    let pitch = 47.;
    for j in 0..KNOBS {
        let knob = &spec.knobs[j];
        let by = bars_top + j as f32 * pitch;
        let plain = fx.settings[effect].k[j];
        let norm = fx::knob_to_norm(knob, plain);
        let bipolar = knob.min < 0. && knob.max > 0.;
        let label = fx::display_knob(effect, j);
        let val_str = fx::text(knob.fmt, plain);
        let (changed, dbl) = draw_bar(
            ui,
            c,
            &mut st.drag_value,
            ("fx_k", slot, j),
            ix,
            by,
            iw,
            label,
            &val_str,
            norm,
            bipolar,
            fg,
            track_bg,
            on,
        );
        if let Some(new_norm) = changed {
            fx.settings[effect].k[j] = fx::knob_from_norm(knob, new_norm);
        }
        if dbl {
            fx.settings[effect].k[j] = knob.def;
        }
    }

    // Mix bar pinned to bottom under a hairline divider.
    let mix_div_y = y + h - 54.;
    c.line((ix, mix_div_y), (ix + iw, mix_div_y), 1., divider);
    let mix_y = mix_div_y + 11.;
    let mix_plain = fx.settings[effect].mix;
    let mix_norm = (mix_plain / 100.).clamp(0., 1.);
    let mix_str = format!("{mix_plain:.0}%");
    let (mix_changed, mix_dbl) = draw_bar(
        ui,
        c,
        &mut st.drag_value,
        ("fx_mix", slot),
        ix,
        mix_y,
        iw,
        "Mix",
        &mix_str,
        mix_norm,
        false,
        fg,
        track_bg,
        on,
    );
    if let Some(new_norm) = mix_changed {
        fx.settings[effect].mix = (new_norm * 1000.).round() / 10.;
    }
    if mix_dbl {
        fx.settings[effect].mix = spec.mix;
    }

    false
}

#[allow(clippy::too_many_arguments)]
fn draw_bar(
    ui: &mut Ui,
    c: &Canvas,
    drag_value: &mut f32,
    id: impl std::hash::Hash,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value: &str,
    norm: f32,
    bipolar: bool,
    fg: Color32,
    track: Color32,
    on: bool,
) -> (Option<f32>, bool) {
    let size = 14.;
    let top = 19.;
    let bh = 10.5;
    let r = c
        .hit(ui, id, x, y - 2., w, top + bh + 4., Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeHorizontal);
    let changed = pull_bar(drag_value, ui, &r, c.pt(x, y).x, w * c.s, norm);

    c.text(x, y, size, label, fg);
    c.right(x + w, y, size, value, fg);

    let ty = y + top;
    c.fill(x, ty, w, bh, 2., track);
    if bipolar {
        let mid_x = x + w * 0.5;
        c.line((mid_x, ty), (mid_x, ty + bh), 1.5, fg.gamma_multiply(0.38));
        let (a, b) = (norm.min(0.5), norm.max(0.5));
        let fw = (w * (b - a)).max(2.5);
        let fx_pos = if norm >= 0.5 {
            x + w * 0.5
        } else {
            x + w * 0.5 - fw
        };
        c.fill(fx_pos, ty, fw, bh, 2., fg);
    } else {
        c.fill(x, ty, (w * norm).max(2.), bh, 2., fg);
    }
    if r.hovered() || r.dragged() {
        c.border(x, ty, w, bh, 2., if on { INK } else { fg });
    }
    (changed, r.double_clicked())
}

/// Live reactive visualiser for each of the five signature effects.
fn draw_visualiser(
    c: &Canvas,
    effect: usize,
    s: &fx::Setting,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ink: Color32,
    grid: Color32,
) {
    let mid = y + h * 0.5;
    match effect {
        0 => {
            // DIODE: asymmetric diode transfer curve responding to Drive, Bias, Blend, Mode.
            c.line((x, mid), (x + w, mid), 1., grid);
            c.line((x + w * 0.5, y + 4.), (x + w * 0.5, y + h - 4.), 1., grid);
            let drive = 1.0 + (s.k[0] / 36.) * 4.5;
            let bias = (s.k[2] / 100.) * 0.65;
            let blend = s.k[3] / 100.;
            let (up_k, dn_k) = match s.mode {
                0 => (0.85_f32, 1.45_f32), // GE·LED
                1 => (1.15, 1.15),         // SI·SI
                2 => (0.78, 0.78),         // GE·GE
                3 => (1.65, 1.65),         // LED·LED
                _ => (1.2, 0.8),           // SI·GE
            };
            let pts: Vec<(f32, f32)> = (0..=64)
                .map(|i| {
                    let u = i as f32 / 64. * 2. - 1.;
                    let g = u * drive + bias;
                    let diode_y = if g >= 0. {
                        (g * up_k).tanh() * 0.85
                    } else {
                        (g * dn_k).tanh() * 0.92
                    };
                    let harm_y = (u * 2.4).tanh() * 0.78 + 0.14 * (u * 3. * PI * 0.5).sin();
                    let yv = diode_y * (1. - blend) + harm_y * blend;
                    (x + 6. + (i as f32 / 64.) * (w - 12.), mid - yv * (h * 0.42))
                })
                .collect();
            c.path(pts, 2.0, ink);
        }
        1 => {
            // CHORUS: dual braided BBD modulation waves responding to Rate, Depth, Width, Golden mode.
            c.line((x, mid), (x + w, mid), 1., grid);
            let rate_norm = fx::knob_to_norm(&SPECS[1].knobs[0], s.k[0]);
            let cycles = 1.4 + rate_norm * 3.2;
            let depth = 0.12 + (s.k[1] / 100.) * 0.30;
            let width = (s.k[2] / 100.) * PI;
            let ratio = if s.mode == 0 { 1.618 } else { 1.0 };
            let wave = |mult: f32, phase: f32| -> Vec<(f32, f32)> {
                (0..=80)
                    .map(|i| {
                        let u = i as f32 / 80.;
                        let yv = (u * cycles * mult * std::f32::consts::TAU + phase).sin() * depth;
                        (x + 4. + u * (w - 8.), mid + yv * h)
                    })
                    .collect()
            };
            c.path(wave(ratio, width + 0.6), 1.5, ink.gamma_multiply(0.45));
            c.path(wave(1.0, 0.0), 2.0, ink);
        }
        2 => {
            // DELAY: decaying stereo echo tap bars responding to Time, Feedback, Tone, Mode.
            let base = y + h - 6.;
            c.line((x + 4., base), (x + w - 4., base), 1.2, grid);
            let fb = (s.k[1] / 100.).clamp(0.05, 0.96);
            let n = 7usize;
            let step = (w - 24.) / (n - 1) as f32;
            for i in 0..n {
                let t = i as f32 / (n - 1) as f32;
                let bx = if s.mode == 4 {
                    // Bounce: accelerating spacing
                    x + 8. + (1. - (1. - t).powf(1.6)) * (w - 24.)
                } else {
                    x + 8. + i as f32 * step
                };
                let amp = if s.mode == 3 {
                    // Reverse: ramping taps
                    0.22 + 0.78 * (0.35 + 0.65 * fb).powf((n - 1 - i) as f32)
                } else {
                    (0.32 + 0.64 * fb).powf(i as f32)
                };
                let bh = (amp * (h - 16.)).max(4.);
                let op = if i == 0 { 1.0 } else { 0.38 + 0.54 * amp };
                c.fill(bx, base - bh, 7., bh, 1.5, ink.gamma_multiply(op));
            }
        }
        3 => {
            // REVERB: pre-delay gap + early reflections + diffuse tail responding to Decay, Pre-delay, Mode.
            let base = y + h - 6.;
            c.line((x + 4., base), (x + w - 4., base), 1.2, grid);
            c.fill(x + 6., y + 10., 3., base - (y + 10.), 0., ink);
            let pre_frac = (s.k[1] / 250.).clamp(0., 1.);
            let decay_frac = fx::knob_to_norm(&SPECS[3].knobs[0], s.k[0]);
            let pre_px = 14. + pre_frac * 42.;
            // Early reflections
            for &(dx, a) in &[(0., 0.55_f32), (8., 0.42), (15., 0.46)] {
                let eh = (base - y - 12.) * a;
                c.fill(
                    x + 6. + pre_px + dx,
                    base - eh,
                    2.2,
                    eh,
                    0.,
                    ink.gamma_multiply(0.6),
                );
            }
            let tx0 = x + 6. + pre_px + 22.;
            let tw = (x + w - 6. - tx0).max(20.);
            let exp_pow = 3.2 - decay_frac * 2.1;
            let bloom = s.mode == 5;
            let pts: Vec<(f32, f32)> = (0..=40)
                .map(|i| {
                    let u = i as f32 / 40.;
                    let mut env = (1. - u).powf(exp_pow);
                    if bloom {
                        env *= (u * 4.5).min(1.);
                    }
                    env *= 0.88 + 0.10 * (u * 26.).sin();
                    (tx0 + u * tw, base - env * (base - y - 14.))
                })
                .collect();
            // Soft fill under tail via vertical ribs
            for &(px, py) in pts.iter().step_by(2) {
                c.line((px, py), (px, base), 2.5, ink.gamma_multiply(0.18));
            }
            c.path(pts, 1.8, ink);
        }
        _ => {
            // PHASER: sweeping all-pass notch comb response responding to Depth, Centre, Feedback, Drift.
            let top_y = y + h * 0.24;
            c.line((x, top_y), (x + w, top_y), 1., grid);
            let depth = (s.k[0] / 100.).clamp(0.05, 1.);
            let centre = fx::knob_to_norm(&SPECS[fx::PHASER].knobs[1], s.k[1]);
            let fb = s.k[2] / 90.;
            let drift = s.k[3] / 100.;
            let width = 0.055 - fb * 0.025;
            let shift = (centre - 0.5) * 0.24;
            let notches = [
                0.22 + shift,
                0.42 + shift + drift * 0.03,
                0.63 + shift - drift * 0.02,
                0.82 + shift,
            ];
            let pts: Vec<(f32, f32)> = (0..=96)
                .map(|i| {
                    let u = i as f32 / 96.;
                    let mut dip = 0f32;
                    for &n in &notches {
                        let d = (u - n) / width;
                        dip += (-d * d).exp();
                    }
                    let py = top_y + dip.min(1.) * depth * (h * 0.64);
                    (x + 4. + u * (w - 8.), py)
                })
                .collect();
            c.path(pts, 1.9, ink);
        }
    }
}

fn draw_add_menu(ui: &mut Ui, c: &Canvas, fx: &mut FxPatch, st: &mut FxUiState, slot: usize) {
    let (sx, sy, sw, sh) = slot_box(slot);
    let mw = 200.;
    let row_h = 34.;
    let mh = 28. + DEFAULT_ORDER.len() as f32 * row_h + 8.;
    let mx = (sx + (sw - mw) / 2.).clamp(8., WIDTH - mw - 8.);
    let my = (sy + (sh - mh) / 2.).clamp(8., HEIGHT - mh - 8.);

    Area::new(Id::new("bird_fx_add_menu"))
        .order(Order::Foreground)
        .fixed_pos(c.pt(0., 0.))
        .show(ui.ctx(), |ui| {
            let list = Canvas {
                p: ui.painter().clone(),
                origin: c.origin,
                s: c.s,
            };
            let c = &list;
            let all = ui.allocate_rect(c.rect(0., 0., WIDTH, HEIGHT), Sense::click_and_drag());
            let close = all.clicked() || all.drag_started();

            c.fill(mx, my, mw, mh, 4., INK);
            c.bold(mx + 14., my + 10., 12., "ADD EFFECT", ON_INK);

            let (_, slotted) = fx.order_and_slotted();
            for (row, &effect) in DEFAULT_ORDER.iter().enumerate() {
                let ry = my + 28. + row as f32 * row_h;
                let used = slotted[effect];
                let r = c
                    .hit(
                        ui,
                        ("fx_add_opt", effect),
                        mx + 6.,
                        ry,
                        mw - 12.,
                        row_h,
                        Sense::click(),
                    )
                    .on_hover_cursor(if used {
                        CursorIcon::Default
                    } else {
                        CursorIcon::PointingHand
                    });
                if !used && r.hovered() {
                    c.fill(mx + 6., ry, mw - 12., row_h, 3., HOVER);
                }
                let (sw_col, _) = pastel(effect);
                let sw_col = if used {
                    sw_col.gamma_multiply(0.4)
                } else {
                    sw_col
                };
                c.fill(mx + 16., ry + row_h / 2. - 4.5, 9., 9., 2., sw_col);
                let text_col = if used {
                    ON_INK.gamma_multiply(0.48)
                } else if r.hovered() {
                    WARM
                } else {
                    PANEL
                };
                c.write(
                    mx + 34.,
                    ry + row_h / 2.,
                    Align2::LEFT_CENTER,
                    FontId::monospace(16. * c.s),
                    fx::display_name(effect),
                    text_col,
                );
                if used {
                    c.write(
                        mx + mw - 16.,
                        ry + row_h / 2.,
                        Align2::RIGHT_CENTER,
                        FontId::proportional(11.5 * c.s),
                        "in rack",
                        ON_INK.gamma_multiply(0.48),
                    );
                } else if r.clicked() {
                    fx.slots[slot] = (effect + 1) as u8;
                    fx.settings[effect].on = true;
                    st.add_menu = None;
                }
            }

            if close {
                st.add_menu = None;
            }
        });
}

fn draw_mode_menu(
    ui: &mut Ui,
    c: &Canvas,
    fx: &mut FxPatch,
    st: &mut FxUiState,
    slot: usize,
    effect: usize,
) {
    let (sx, sy, sw, _) = slot_box(slot);
    let modes = SPECS[effect].modes;
    let mx = sx + 14.;
    let mw = sw - 28.;
    let row_h = 32.;
    let mh = modes.len() as f32 * row_h + 12.;
    let my = (sy + 42. + 12. + 34. + 4.).min(HEIGHT - mh - 8.);

    Area::new(Id::new("bird_fx_mode_menu"))
        .order(Order::Foreground)
        .fixed_pos(c.pt(0., 0.))
        .show(ui.ctx(), |ui| {
            let list = Canvas {
                p: ui.painter().clone(),
                origin: c.origin,
                s: c.s,
            };
            let c = &list;
            let all = ui.allocate_rect(c.rect(0., 0., WIDTH, HEIGHT), Sense::click_and_drag());
            let close = all.clicked() || all.drag_started();

            c.fill(mx, my, mw, mh, 4., INK);
            let cur = fx.settings[effect].mode.min(modes.len() - 1);
            for i in 0..modes.len() {
                let ry = my + 6. + i as f32 * row_h;
                let r = c
                    .hit(
                        ui,
                        ("fx_mode_opt", effect, i),
                        mx + 4.,
                        ry,
                        mw - 8.,
                        row_h,
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if r.hovered() {
                    c.fill(mx + 4., ry, mw - 8., row_h, 3., HOVER);
                }
                let col = if i == cur { WARM } else { PANEL };
                c.write(
                    mx + 14.,
                    ry + row_h / 2.,
                    Align2::LEFT_CENTER,
                    FontId::monospace(15. * c.s),
                    fx::display_mode(effect, i),
                    col,
                );
                if r.clicked() {
                    fx.settings[effect].mode = i;
                    st.mode_menu = None;
                }
            }

            if close {
                st.mode_menu = None;
            }
        });
}
