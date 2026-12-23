//! Behavioral regression tests for the actual editor, using egui pointer events.
use bird::{
    controls::{Control, Patch, Shared},
    editor::{EditorState, Gestures, ParamHost},
    presets::Library,
};
use nih_plug_egui::egui::*;
use std::sync::atomic::Ordering;
fn frame(
    ctx: &Context,
    state: &mut EditorState,
    patch: &mut Patch,
    shared: &Shared,
    events: Vec<Event>,
    time: f64,
) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180., 720.))),
        events,
        time: Some(time),
        focused: true,
        ..Default::default()
    };
    let mut fx = bird::fx::FxPatch::default();
    let _ = ctx.run(input, |ctx| state.draw(ctx, patch, &mut fx, shared, None));
}
fn press(x: f32, y: f32, pressed: bool) -> Event {
    Event::PointerButton {
        pos: pos2(x, y),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
#[test]
fn a_bar_follows_the_drag_and_does_not_snap_back_on_idle_frames() {
    let ctx = Context::default();
    let mut state = EditorState::default();
    let mut p = Patch::default();
    let shared = Shared::default();
    frame(&ctx, &mut state, &mut p, &shared, vec![], 0.);
    frame(
        &ctx,
        &mut state,
        &mut p,
        &shared,
        vec![
            Event::PointerMoved(pos2(150., 511.)),
            press(150., 511., true),
        ],
        0.1,
    );
    frame(
        &ctx,
        &mut state,
        &mut p,
        &shared,
        vec![Event::PointerMoved(pos2(200., 511.))],
        0.2,
    );
    frame(
        &ctx,
        &mut state,
        &mut p,
        &shared,
        vec![Event::PointerMoved(pos2(264., 511.))],
        0.3,
    );
    let dragged = p.get(Control::Brightness);
    assert!(
        dragged > 0.85,
        "the value must be under the pointer, got {dragged}"
    );
    frame(&ctx, &mut state, &mut p, &shared, vec![], 0.4);
    assert_eq!(
        p.get(Control::Brightness),
        dragged,
        "holding the mouse still must not reset a bar"
    );
    frame(
        &ctx,
        &mut state,
        &mut p,
        &shared,
        vec![press(264., 511., false)],
        0.5,
    );
    assert_eq!(p.get(Control::Brightness), dragged);
}
#[test]
fn keyboard_press_release_and_focus_loss_update_note_state() {
    let ctx = Context::default();
    let mut state = EditorState::default();
    let mut p = Patch::default();
    let s = Shared::default();
    frame(&ctx, &mut state, &mut p, &s, vec![], 0.);
    frame(
        &ctx,
        &mut state,
        &mut p,
        &s,
        vec![Event::Key {
            key: Key::A,
            physical_key: Some(Key::A),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        0.3,
    );
    assert_eq!(s.keys.load(Ordering::Relaxed), 1 << 12);
    let _ = ctx.run(
        RawInput {
            focused: false,
            ..Default::default()
        },
        |ctx| state.draw(ctx, &mut p, &mut bird::fx::FxPatch::default(), &s, None),
    );
    assert_eq!(s.keys.load(Ordering::Relaxed), 0);
}

/// A host that applies edits one frame late, as CLAP and VST3 do.
#[derive(Default)]
struct LateHost {
    log: Vec<(&'static str, usize)>,
    pending: Vec<(usize, f32)>,
}
impl ParamHost for LateHost {
    fn begin(&mut self, index: usize) {
        self.log.push(("begin", index));
    }
    fn set(&mut self, index: usize, value: f32) {
        self.log.push(("set", index));
        self.pending.push((index, value));
    }
    fn end(&mut self, index: usize) {
        self.log.push(("end", index));
    }
    fn fx_set_on(&mut self, _: usize, _: bool) {}
    fn fx_set_mode(&mut self, _: usize, _: usize) {}
    fn fx_begin_knob(&mut self, _: usize, _: usize) {}
    fn fx_set_knob(&mut self, _: usize, _: usize, _: f32) {}
    fn fx_end_knob(&mut self, _: usize, _: usize) {}
    fn fx_begin_mix(&mut self, _: usize) {}
    fn fx_set_mix(&mut self, _: usize, _: f32) {}
    fn fx_end_mix(&mut self, _: usize) {}
    fn fx_set_slots(&mut self, _: [u8; bird::fx::SLOTS]) {}
}
#[test]
fn a_drag_is_one_host_gesture() {
    let ctx = Context::default();
    let mut state = EditorState::default();
    let mut gestures = Gestures::default();
    let mut host = LateHost::default();
    let mut values = Patch::default();
    let shared = Shared::default();
    let mut time = 0.;
    let mut step = |events: Vec<Event>, host: &mut LateHost| {
        let before = values;
        let mut patch = values;
        frame(&ctx, &mut state, &mut patch, &shared, events, time);
        time += 0.1;
        for (i, v) in host.pending.drain(..) {
            values.values[i] = v;
        }
        let down = ctx.input(|i| i.pointer.any_down());
        gestures.apply(&before, &patch, down, host);
    };
    step(vec![], &mut host);
    let start = vec![
        Event::PointerMoved(pos2(150., 511.)),
        press(150., 511., true),
    ];
    step(start, &mut host);
    for x in [180., 210., 240., 264.] {
        step(vec![Event::PointerMoved(pos2(x, 511.))], &mut host);
        step(vec![], &mut host);
    }
    step(vec![press(264., 511., false)], &mut host);
    step(vec![], &mut host);
    let knob = Control::Brightness as usize;
    let count = |kind: &str| host.log.iter().filter(|l| **l == (kind, knob)).count();
    assert_eq!((count("begin"), count("end")), (1, 1), "{:?}", host.log);
    assert!(count("set") >= 4, "{:?}", host.log);
    assert_eq!(host.log.first(), Some(&("begin", knob)));
    assert_eq!(host.log.last(), Some(&("end", knob)));
    assert!(host.log.iter().all(|l| l.1 == knob));
    // Choosing from a list sets its parameter in a gesture of its own.
    host.log.clear();
    let open = vec![
        Event::PointerMoved(pos2(100., 286.)),
        press(100., 286., true),
    ];
    step(open, &mut host);
    step(vec![press(100., 286., false)], &mut host);
    step(vec![], &mut host);
    assert!(host.log.is_empty());
    let click = vec![
        Event::PointerMoved(pos2(100., 366.)),
        press(100., 366., true),
    ];
    step(click, &mut host);
    step(vec![press(100., 366., false)], &mut host);
    let exciter = Control::Exciter as usize;
    assert_eq!(
        host.log,
        [("begin", exciter), ("set", exciter), ("end", exciter)]
    );
}

#[test]
fn presets_are_saved_replaced_loaded_and_deleted_from_the_menu() {
    let dir = std::env::temp_dir().join(format!("bird-menu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = Context::default();
    let mut state = EditorState::with_library(Library::at(&dir));
    let mut p = Patch::default();
    p.set(Control::Brightness, 0.21);
    let shared = Shared::default();
    let mut time = 0.;
    let mut click = |x: f32, y: f32, p: &mut Patch| {
        let events = [
            vec![Event::PointerMoved(pos2(x, y))],
            vec![press(x, y, true)],
            vec![press(x, y, false)],
            vec![],
        ];
        for events in events {
            frame(&ctx, &mut state, p, &shared, events, time);
            time += 0.4;
        }
    };
    click(300., 38., &mut p); // Open the menu
    click(660., 529., &mut p); // Save sound…
    click(880., 529., &mut p); // Save
    assert_eq!(Library::at(&dir).entries.len(), 1);
    assert_eq!(Library::at(&dir).entries[0].name, "My sound");
    // Saving again under the same name asks first.
    p.set(Control::Brightness, 0.83);
    click(660., 529., &mut p);
    click(880., 529., &mut p);
    assert_eq!(
        Library::at(&dir).entries[0].patch.get(Control::Brightness),
        0.21
    );
    click(880., 529., &mut p); // Replace
    assert_eq!(
        Library::at(&dir).entries[0].patch.get(Control::Brightness),
        0.83
    );
    // Another instance, as in another project, loads it.
    p = Patch::default();
    click(680., 124., &mut p);
    assert_eq!(p.get(Control::Brightness), 0.83);
    click(300., 38., &mut p);
    click(978., 124., &mut p); // Delete asks first
    assert_eq!(Library::at(&dir).entries.len(), 1);
    click(880., 124., &mut p);
    assert_eq!(Library::at(&dir).entries.len(), 0);
    assert_eq!(p.get(Control::Brightness), 0.83);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_group_of_factory_sounds_loads_from_the_menu() {
    let ctx = Context::default();
    let mut state = EditorState::default();
    let mut p = Patch::default();
    let shared = Shared::default();
    let mut time = 0.;
    // Rows of the textures, of what is struck and plucked, and of the microtonal.
    for (x, y, index) in [
        (230., 122., 0),
        (230., 378., 8),
        (430., 122., 9),
        (430., 378., 17),
        (430., 444., 18),
        (430., 508., 20),
    ] {
        for (x, y) in [(300., 38.), (x, y)] {
            for events in [
                vec![Event::PointerMoved(pos2(x, y))],
                vec![press(x, y, true)],
                vec![press(x, y, false)],
                vec![],
            ] {
                frame(&ctx, &mut state, &mut p, &shared, events, time);
                time += 0.4;
            }
        }
        assert!(p.matches(&bird::controls::preset(index)), "sound {index}");
    }
}

#[test]
fn dice_respects_locks_and_back_restores_the_sound() {
    let ctx = Context::default();
    let mut state = EditorState::default();
    let mut p = Patch::default();
    let shared = Shared::default();
    let mut time = 0.;
    let mut click = |x: f32, y: f32, p: &mut Patch| {
        let events = [
            vec![Event::PointerMoved(pos2(x, y))],
            vec![press(x, y, true)],
            vec![press(x, y, false)],
            vec![],
        ];
        for events in events {
            frame(&ctx, &mut state, p, &shared, events, time);
            time += 0.4;
        }
    };
    click(1056., 38., &mut p); // Advanced
    click(284., 96., &mut p); // Lock the exciter (its title bar)
    let before = p;
    click(700., 38., &mut p); // Dice
    assert_ne!(p.values, before.values);
    assert_eq!(p.get(Control::Brightness), before.get(Control::Brightness));
    assert_ne!(p.get(Control::Scan), before.get(Control::Scan));
    let first = p;
    click(700., 38., &mut p);
    p.set(Control::Gain, -20.);
    click(748., 38., &mut p); // Back
    assert_eq!(p.get(Control::Gain), -20.);
    assert_eq!(p.get(Control::Scan), first.get(Control::Scan));
    click(748., 38., &mut p);
    assert_eq!(p.get(Control::Scan), before.get(Control::Scan));
}

#[test]
fn a_macro_moves_its_controls_and_a_drag_back_restores_them() {
    let ctx = Context::default();
    let mut state = EditorState::default();
    let mut p = Patch::default();
    let shared = Shared::default();
    let before = p;
    // The strike macro is 337 wide from x = 36, and starts at the energy, 40%.
    let at = |v: f32| 36. + 337. * v;
    let mut time = 0.;
    let mut step = |events: Vec<Event>, p: &mut Patch| {
        frame(&ctx, &mut state, p, &shared, events, time);
        time += 0.1;
    };
    step(vec![], &mut p);
    let start = vec![
        Event::PointerMoved(pos2(at(0.4), 137.)),
        press(at(0.4), 137., true),
    ];
    step(start, &mut p);
    step(vec![Event::PointerMoved(pos2(at(0.9), 137.))], &mut p);
    step(vec![], &mut p);
    assert!((p.get(Control::Energy) - 0.9).abs() < 0.01);
    assert!(p.get(Control::DecayA) > before.get(Control::DecayA) * 2.);
    step(vec![Event::PointerMoved(pos2(at(0.4), 137.))], &mut p);
    step(vec![press(at(0.4), 137., false)], &mut p);
    for (a, b) in p.values.iter().zip(before.values) {
        assert!((a - b).abs() < 0.02, "{a} {b}");
    }
}
#[test]
fn every_control_is_on_the_advanced_page() {
    let source = include_str!("../src/editor.rs");
    let start = source.find("fn advanced(").unwrap();
    let page = &source[start..source.find("fn computer_keyboard").unwrap()];
    for i in 0..bird::controls::N {
        let id = bird::controls::param_id(i);
        if id.starts_with("route") {
            continue;
        }
        let name: String = id
            .split('_')
            .map(|w| w[..1].to_uppercase() + &w[1..])
            .collect();
        // In a row, `(Name, "Label")`, or passed to a list or an array: `Name,`.
        let shown = page.contains(&format!("({name}, "))
            || page.contains(&format!(" {name},"))
            || page.contains(&format!("[{name},"))
            || page.contains(&format!(" {name}]"));
        assert!(shown, "{name}");
    }
    assert!(page.contains("ROUTES.into_iter()"));
}

#[test]
fn factory_presets_leave_the_fx_rack_alone() {
    let ctx = Context::default();
    let mut state = EditorState::default();
    let mut p = Patch::default();
    let shared = Shared::default();
    let mut fx = bird::fx::FxPatch {
        slots: [1, 5, 0, 0, 0],
        ..Default::default()
    };
    fx.settings[0].mix = 42.;
    let rack = fx;
    let mut time = 0.;
    // The preset screen's ‹ arrow: the factory sound before this one.
    for events in [
        vec![Event::PointerMoved(pos2(224., 38.))],
        vec![press(224., 38., true)],
        vec![press(224., 38., false)],
        vec![],
    ] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180., 720.))),
            events,
            time: Some(time),
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| state.draw(ctx, &mut p, &mut fx, &shared, None));
        time += 0.4;
    }
    let last = bird::controls::PRESET_NAMES.len() - 1;
    assert!(p.matches(&bird::controls::preset(last)));
    assert_eq!(fx, rack);
}

/// The window closed and opened again: a new egui context, the same `EditorState`. (0.7.1 came back in egui's
/// own typeface.)
#[test]
fn opened_again_it_has_its_fonts() {
    let (mut state, mut patch, shared) =
        (EditorState::default(), Patch::default(), Shared::default());
    let mut open = |state: &mut EditorState| {
        let ctx = Context::default();
        state.window_opened();
        for i in 0..3 {
            frame(&ctx, state, &mut patch, &shared, vec![], i as f64);
        }
        ctx.fonts(|f| f.lock().fonts.definitions().families.clone())
    };
    let first = open(&mut state);
    assert_ne!(first, FontDefinitions::default().families);
    assert_eq!(open(&mut state), first);
}
