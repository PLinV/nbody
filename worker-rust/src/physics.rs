//! La physique (G = 1) — la même dans tous les workers :
//!
//! ```text
//! a_i  = Σ_{j≠i} m_j (r_j − r_i) / (|r_j − r_i|² + eps²)^(3/2)
//! a_i += M_g (c_g − r_i) / (|c_g − r_i|² + 1)^(3/2)     pour chaque autre galaxie g (INTERACTIONS=1)
//! v_i += a_i·dt   puis   r_i += v_i·dt                  (Euler symplectique : avec le NOUVEAU v)
//! ```
//!
//! Résultat arrondi à 5 décimales. Les opérations sont faites dans le même ordre que dans
//! `worker-node/worker.js` : en double précision, on obtient les mêmes nombres que Node.

use serde::{Deserialize, Serialize};

/// L'état d'une galaxie : données « plates », `pos = [x0, y0, z0, x1, …]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub step: u64,
    pub t: f64,
    pub pos: Vec<f64>,
    pub vel: Vec<f64>,
    pub mass: Vec<f64>,
}

/// Une autre galaxie, vue comme une masse ponctuelle en son centre de masse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attractor {
    pub com: [f64; 3],
    pub mass: f64,
}

/// Arrondi à 5 décimales, comme `Math.round(x * 1e5) / 1e5` en JavaScript.
/// Attention : `f64::round` de Rust arrondit les demis « loin de zéro » (−2.5 → −3) alors que
/// `Math.round` les arrondit vers +∞ (−2.5 → −2) : on reproduit donc `floor(x + 0.5)`.
#[inline]
pub fn r5(x: f64) -> f64 {
    (x * 1e5 + 0.5).floor() / 1e5
}

/// Un pas de toute la galaxie. Le nombre de corps est `mass.len()` (il peut grandir avec les
/// interactions de l'utilisateur).
pub fn step(dt: f64, eps: f64, state: &State, others: &[Attractor]) -> State {
    let pos = &state.pos;
    let vel = &state.vel;
    let mass = &state.mass;
    let n = mass.len();
    let e2 = eps * eps;
    let mut new_pos = vec![0.0; n * 3];
    let mut new_vel = vec![0.0; n * 3];

    let acc = self_gravity(pos, mass, e2);

    for i in 0..n {
        let (xi, yi, zi) = (pos[3 * i], pos[3 * i + 1], pos[3 * i + 2]);
        let (mut ax, mut ay, mut az) = (acc[3 * i], acc[3 * i + 1], acc[3 * i + 2]);
        for g in others {
            let dx = g.com[0] - xi;
            let dy = g.com[1] - yi;
            let dz = g.com[2] - zi;
            let d2 = dx * dx + dy * dy + dz * dz + 1.0;
            let f = g.mass / (d2 * d2.sqrt());
            ax += f * dx;
            ay += f * dy;
            az += f * dz;
        }
        let vx = vel[3 * i] + ax * dt;
        let vy = vel[3 * i + 1] + ay * dt;
        let vz = vel[3 * i + 2] + az * dt;
        new_vel[3 * i] = r5(vx);
        new_vel[3 * i + 1] = r5(vy);
        new_vel[3 * i + 2] = r5(vz);
        new_pos[3 * i] = r5(xi + vx * dt);
        new_pos[3 * i + 1] = r5(yi + vy * dt);
        new_pos[3 * i + 2] = r5(zi + vz * dt);
    }

    State {
        step: state.step + 1,
        t: r5(state.t + dt),
        pos: new_pos,
        vel: new_vel,
        mass: mass.clone(),
    }
}

/// Nombre de corps `i` traités ensemble (voir `self_gravity`).
const LANES: usize = 4;

/// L'accélération de chaque corps due aux autres corps de la galaxie : `[ax0, ay0, az0, ax1, …]`.
///
/// Optimisation : au lieu d'un corps `i` à la fois, on en traite LANES ensemble. Pour chaque `j`,
/// les LANES calculs sont indépendants et identiques : le compilateur les fait en une seule
/// instruction vectorielle (SIMD), ce qui partage le coût de la division et de la racine.
/// Pour chaque `i`, les termes sont toujours ajoutés dans l'ordre j = 0, 1, 2… comme dans le Node :
/// le résultat est exactement le même. Le terme j == i est remplacé par 0 (ajouter 0 ne change rien).
fn self_gravity(pos: &[f64], mass: &[f64], e2: f64) -> Vec<f64> {
    let n = mass.len();
    let pos = &pos[..3 * n];
    let mut acc = vec![0.0; 3 * n];

    for start in (0..n).step_by(LANES) {
        let lanes = LANES.min(n - start);
        // positions des corps i = start..start+LANES (les cases en trop recopient le corps `start`)
        let (mut xi, mut yi, mut zi) = ([0.0; LANES], [0.0; LANES], [0.0; LANES]);
        for k in 0..LANES {
            let i = start + if k < lanes { k } else { 0 };
            xi[k] = pos[3 * i];
            yi[k] = pos[3 * i + 1];
            zi[k] = pos[3 * i + 2];
        }
        let (mut ax, mut ay, mut az) = ([0.0; LANES], [0.0; LANES], [0.0; LANES]);
        for (j, (p, &mj)) in pos.chunks_exact(3).zip(mass).enumerate() {
            for k in 0..LANES {
                let dx = p[0] - xi[k];
                let dy = p[1] - yi[k];
                let dz = p[2] - zi[k];
                let d2 = dx * dx + dy * dy + dz * dz + e2;
                let f = mj / (d2 * d2.sqrt());
                let f = if j == start + k { 0.0 } else { f }; // sans branche : un « blend » SIMD
                ax[k] += f * dx;
                ay[k] += f * dy;
                az[k] += f * dz;
            }
        }
        for k in 0..lanes {
            let i = start + k;
            acc[3 * i] = ax[k];
            acc[3 * i + 1] = ay[k];
            acc[3 * i + 2] = az[k];
        }
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La version par blocs de LANES donne exactement la même chose que la boucle simple du Node,
    /// y compris quand n n'est pas un multiple de LANES (dernier bloc incomplet).
    #[test]
    fn par_blocs_identique_a_la_boucle_simple() {
        for n in [1, 2, 3, 5, 7, 13] {
            let pos: Vec<f64> = (0..3 * n).map(|k| ((k * 37 % 11) as f64 - 5.0) * 0.37).collect();
            let mass: Vec<f64> = (0..n).map(|k| 0.1 + k as f64 * 0.01).collect();
            let e2 = 0.04;
            let acc = self_gravity(&pos, &mass, e2);
            for i in 0..n {
                let (mut ax, mut ay, mut az) = (0.0, 0.0, 0.0);
                for j in 0..n {
                    if j == i {
                        continue;
                    }
                    let (dx, dy, dz) = (pos[3 * j] - pos[3 * i], pos[3 * j + 1] - pos[3 * i + 1], pos[3 * j + 2] - pos[3 * i + 2]);
                    let d2 = dx * dx + dy * dy + dz * dz + e2;
                    let f = mass[j] / (d2 * d2.sqrt());
                    ax += f * dx;
                    ay += f * dy;
                    az += f * dz;
                }
                assert_eq!([acc[3 * i], acc[3 * i + 1], acc[3 * i + 2]], [ax, ay, az], "n = {n}, i = {i}");
            }
        }
    }

    #[test]
    fn r5_comme_math_round() {
        assert_eq!(r5(1.234564), 1.23456);
        assert_eq!(r5(1.234566), 1.23457);
        assert_eq!(r5(-0.000004), 0.0);
        // demi négatif : Math.round(-2.5) = -2 (et non -3)
        assert_eq!((-2.5f64 + 0.5).floor(), -2.0);
    }

    #[test]
    fn deux_corps_s_attirent() {
        let s = State {
            step: 0,
            t: 0.0,
            pos: vec![-1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            vel: vec![0.0; 6],
            mass: vec![1.0, 1.0],
        };
        let s2 = step(0.01, 0.0, &s, &[]);
        assert_eq!(s2.step, 1);
        assert!(s2.vel[0] > 0.0 && s2.vel[3] < 0.0, "les corps se rapprochent");
        // a = 1/4 → v = 0.0025, x = -1 + 0.000025
        assert_eq!(s2.vel[0], 0.0025);
        assert_eq!(s2.pos[0], r5(-1.0 + 0.0025 * 0.01));
    }

    #[test]
    fn une_autre_galaxie_attire() {
        let s = State { step: 3, t: 0.09, pos: vec![0.0; 3], vel: vec![0.0; 3], mass: vec![1.0] };
        let s2 = step(0.03, 0.2, &s, &[Attractor { com: [10.0, 0.0, 0.0], mass: 100.0 }]);
        assert!(s2.vel[0] > 0.0);
        assert_eq!(s2.vel[1], 0.0);
        assert_eq!(s2.t, 0.12);
    }
}
