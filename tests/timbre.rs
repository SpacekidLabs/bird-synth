use bird::{
    controls::{preset, Control::*, Patch, ROUTES},
    dsp::Engine,
};
fn power(x: &[(f32, f32)]) -> f64 {
    x.iter()
        .map(|(a, b)| ((*a as f64).powi(2) + (*b as f64).powi(2)) * 0.5)
        .sum::<f64>()
        / x.len() as f64
}
#[test]
fn all_exciters_and_topologies_make_bounded_sound() {
    for mode in 0..8 {
        let mut p = Patch::default();
        p.set(Exciter, mode as f32);
        p.set(ExciterMorph, 0.);
        p.set(Energy, 0.7);
        p.set(Topology, (mode % 3) as f32);
        p.set(Coupling, 0.65);
        p.set(Fold, 0.6);
        let mut e = Engine::new(48000.);
        e.note_on(60, 0.8, 0);
        let data: Vec<_> = (0..24000).map(|_| e.tick(&p)).collect();
        assert!(power(&data) > 1e-8, "exciter {mode} was silent");
        assert!(data
            .iter()
            .all(|(l, r)| l.is_finite() && r.is_finite() && l.abs() <= 1. && r.abs() <= 1.));
    }
}
#[test]
fn continuous_factory_patches_sustain_and_release() {
    for index in 0..8 {
        let mut p = preset(index);
        p.set(Release, 0.05);
        p.set(Space, 0.);
        let mut e = Engine::new(48000.);
        e.note_on(60, 0.8, 0);
        for _ in 0..72000 {
            e.tick(&p);
        }
        let held: Vec<_> = (0..12000).map(|_| e.tick(&p)).collect();
        assert!(power(&held) > 1e-9, "preset {index} had no sustained sound");
        e.note_off(60, 0);
        for _ in 0..48000 {
            e.tick(&p);
        }
        let tail: Vec<_> = (0..12000).map(|_| e.tick(&p)).collect();
        assert!(
            power(&tail) < power(&held) * 0.001,
            "preset {index} did not release"
        );
    }
}
#[test]
fn added_routes_change_the_sound_and_pressure_is_expressive() {
    let mut p = preset(1);
    p.set(Motion, 0.);
    p.set(FormantMix, 0.);
    for r in ROUTES {
        p.set(r[2], 0.);
    }
    p.set(Route8Source, 8.);
    p.set(Route8Dest, 8.);
    p.set(Route8Amount, 0.9);
    let (mut a, mut b) = (Engine::new(48000.), Engine::new(48000.));
    a.note_on(60, 0.8, 0);
    b.note_on(60, 0.8, 0);
    b.pressure(Some(60), 0, 1.);
    let mut difference = 0_f64;
    for _ in 0..24000 {
        let (x, _) = a.tick(&p);
        let (y, _) = b.tick(&p);
        difference += (x - y).abs() as f64;
    }
    assert!(difference > 0.1, "pressure route did not affect timbre");
}
