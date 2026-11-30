//! Behavioral regression tests for the actual editor, using egui pointer events.
use bird::{
    controls::{Control, Patch, Shared},
    editor::{EditorState, Gestures, ParamHost},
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
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 860.))),
        events,
        time: Some(time),
        focused: true,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| state.draw(ctx, patch, shared));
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
fn knob_drag_accumulates_and_does_not_snap_back_on_idle_frames() {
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
        vec![Event::PointerMoved(pos2(82., 395.)), press(82., 395., true)],
        0.1,
    );
    frame(
        &ctx,
        &mut state,
        &mut p,
        &shared,
        vec![Event::PointerMoved(pos2(82., 375.))],
        0.2,
    );
    frame(
        &ctx,
        &mut state,
        &mut p,
        &shared,
        vec![Event::PointerMoved(pos2(82., 355.))],
        0.3,
    );
    let dragged = p.get(Control::Brightness);
    assert!(
        dragged > 0.85,
        "expected substantial accumulated movement, got {dragged}"
    );
    frame(&ctx, &mut state, &mut p, &shared, vec![], 0.4);
    assert_eq!(
        p.get(Control::Brightness),
        dragged,
        "holding the mouse still must not reset a knob"
    );
    frame(
        &ctx,
        &mut state,
        &mut p,
        &shared,
        vec![press(82., 355., false)],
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
        vec![
            Event::PointerMoved(pos2(175., 797.)),
            press(175., 797., true),
        ],
        0.1,
    );
    assert_eq!(s.keys.load(Ordering::Relaxed), 1 << 12);
    frame(
        &ctx,
        &mut state,
        &mut p,
        &s,
        vec![press(175., 797., false)],
        0.2,
    );
    assert_eq!(s.keys.load(Ordering::Relaxed), 0);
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
        |ctx| state.draw(ctx, &mut p, &s),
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
    let start = vec![Event::PointerMoved(pos2(82., 395.)), press(82., 395., true)];
    step(start, &mut host);
    for y in [385., 375., 365., 355.] {
        step(vec![Event::PointerMoved(pos2(82., y))], &mut host);
        step(vec![], &mut host);
    }
    step(vec![press(82., 355., false)], &mut host);
    step(vec![], &mut host);
    let knob = Control::Brightness as usize;
    let count = |kind: &str| host.log.iter().filter(|l| **l == (kind, knob)).count();
    assert_eq!((count("begin"), count("end")), (1, 1), "{:?}", host.log);
    assert!(count("set") >= 4, "{:?}", host.log);
    assert_eq!(host.log.first(), Some(&("begin", knob)));
    assert_eq!(host.log.last(), Some(&("end", knob)));
    assert!(host.log.iter().all(|l| l.1 == knob));
    // A click sets its parameter in a gesture of its own.
    host.log.clear();
    let click = vec![
        Event::PointerMoved(pos2(220., 260.)),
        press(220., 260., true),
    ];
    step(click, &mut host);
    step(vec![press(220., 260., false)], &mut host);
    let exciter = Control::Exciter as usize;
    assert_eq!(
        host.log,
        [("begin", exciter), ("set", exciter), ("end", exciter)]
    );
}
