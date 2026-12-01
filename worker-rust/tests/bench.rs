//! Mesure (pas un vrai test) : `cargo test --release --test bench -- --ignored --nocapture`
use nbody_worker::physics::{step, State};
use std::time::Instant;

#[test]
#[ignore]
fn ms_par_pas_2000_corps() {
    let n = 2000;
    let pos: Vec<f64> = (0..3 * n).map(|k| ((k * 7919 % 1000) as f64) / 100.0 - 5.0).collect();
    let mut s = State { step: 0, t: 0.0, pos, vel: vec![0.0; 3 * n], mass: vec![0.001; n] };
    let t0 = Instant::now();
    for _ in 0..50 {
        s = step(0.03, 0.2, &s, &[]);
    }
    println!("rust : {:.2} ms/pas ({} corps)", t0.elapsed().as_secs_f64() * 1000.0 / 50.0, n);
}
