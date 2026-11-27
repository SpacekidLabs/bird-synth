//! Behavioral regression tests for the actual editor, using egui pointer events.
use bird::{
    controls::{Control, Patch, Shared},
    editor::EditorState,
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
