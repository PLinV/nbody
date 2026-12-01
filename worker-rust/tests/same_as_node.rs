//! Même galaxie (même graine), mêmes pas : les positions du worker Rust = celles du worker Node, à 1e-3 près.
//! La référence (tests/fixtures/node_reference.json) est calculée par la fonction `step` de
//! worker-node/worker.js elle-même (voir tests/gen_fixture.mjs).

use nbody_worker::physics::{step, Attractor, State};
use serde::Deserialize;

#[derive(Deserialize)]
struct Other {
    com: [f64; 3],
    mass: f64,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    steps: u64,
    dt: f64,
    eps: f64,
    others: Vec<Other>,
    initial: State,
    #[serde(rename = "final")]
    expected: State,
}

#[test]
fn memes_positions_que_le_worker_node() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/node_reference.json")).expect("fixture illisible");
    assert!(!cases.is_empty());
    for c in cases {
        let others: Vec<Attractor> = c.others.iter().map(|o| Attractor { com: o.com, mass: o.mass }).collect();
        let mut s = c.initial.clone();
        for _ in 0..c.steps {
            s = step(c.dt, c.eps, &s, &others);
        }
        assert_eq!(s.step, c.expected.step, "{}", c.name);
        assert_eq!(s.pos.len(), c.expected.pos.len(), "{}", c.name);
        let max_pos = max_diff(&s.pos, &c.expected.pos);
        let max_vel = max_diff(&s.vel, &c.expected.vel);
        println!("{} : écart max pos = {max_pos:e}, vel = {max_vel:e}", c.name);
        assert!(max_pos <= 1e-3, "{} : positions trop différentes ({max_pos})", c.name);
        assert!(max_vel <= 1e-3, "{} : vitesses trop différentes ({max_vel})", c.name);
        assert!((s.t - c.expected.t).abs() <= 1e-9, "{}", c.name);
    }
}

fn max_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max)
}
