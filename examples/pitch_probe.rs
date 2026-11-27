use bird::{
    controls::{Control, Patch},
    dsp::Engine,
};
fn main() {
    for coupling in [0., 0.24] {
        let mut e = Engine::new(48000.);
        let mut p = Patch::default();
        p.set(Control::Space, 0.);
        p.set(Control::Coupling, coupling);
        e.note_on(81, 0.8, 0);
        let samples: Vec<f32> = (0..144000)
            .map(|_| {
                let (l, r) = e.tick(&p);
                (l + r) * 0.5
            })
            .collect();
        for start in [4800, 36000, 60000, 96000] {
            let win = &samples[start..start + 9600];
            let mean = win.iter().sum::<f32>() / win.len() as f32;
            let rms = (win.iter().map(|x| x * x).sum::<f32>() / win.len() as f32).sqrt();
            let mut peaks: Vec<_> = (1..2000)
                .map(|i| {
                    let f = i as f64 * 5.;
                    let w = std::f64::consts::TAU * f / 48000.;
                    let (mut re, mut im) = (0., 0.);
                    for (i, x) in win.iter().enumerate() {
                        re += *x as f64 * (i as f64 * w).cos();
                        im += *x as f64 * (i as f64 * w).sin();
                    }
                    (re * re + im * im, f)
                })
                .collect();
            peaks.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!(
                "coupling={coupling} t={:.2} mean={mean:.7} rms={rms:.7} peaks={:?}",
                start as f32 / 48000.,
                &peaks[..5]
            );
        }
    }
}
