//! La boucle du worker :
//!
//! ```text
//! tant que pas d'arrêt :
//!   claim → 204 : attendre POLL_MS · 200 : simuler la galaxie
//! simuler : tant que step < steps et pas d'arrêt :
//!   interactions (409/404 → perdue) → [field] → un pas → STEP_DELAY_MS → PUT state (409/404 → perdue)
//! arrêt (SIGTERM) : le pas en cours est fini, puis release
//! ```

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::gateway::{Claimed, Gateway, Outcome};
use crate::metrics::Metrics;
use crate::physics::{self, State};
use crate::{Result, LANG};

/// Tourne jusqu'à ce que `stop` passe à vrai (SIGTERM). Rend la galaxie en cours avant de sortir.
pub fn run(cfg: &Config, stop: &AtomicBool, metrics: &Metrics) {
    let gw = Gateway::new(&cfg.gateway_url, &cfg.name);
    println!(
        "worker {} ({LANG}) prêt, gateway = {}, métriques sur :{}{}",
        cfg.name,
        cfg.gateway_url,
        cfg.metrics_port,
        if cfg.interactions { ", interactions entre galaxies" } else { "" }
    );
    while !stop.load(Ordering::SeqCst) {
        let result = gw.claim().and_then(|claimed| match claimed {
            None => {
                sleep_unless_stopped(cfg.poll_ms, stop);
                Ok(())
            }
            Some(c) => {
                metrics.set_busy(true);
                let r = simulate(cfg, &gw, stop, metrics, c);
                metrics.set_busy(false);
                r
            }
        });
        if let Err(e) = result {
            eprintln!("gateway injoignable ({e}), nouvel essai dans {} ms", cfg.poll_ms);
            sleep_unless_stopped(cfg.poll_ms, stop);
        }
    }
    println!("worker {} arrêté", cfg.name);
}

/// Simule la galaxie jusqu'au bout, jusqu'à la perdre, ou jusqu'à l'arrêt (et alors la rend).
fn simulate(cfg: &Config, gw: &Gateway, stop: &AtomicBool, metrics: &Metrics, c: Claimed) -> Result<()> {
    let galaxy = c.galaxy;
    let mut state = c.state.ok_or_else(|| format!("galaxie {} sans état initial", galaxy.id))?;
    println!(
        "galaxie {} adoptée au pas {} / {} ({} corps)",
        galaxy.id, state.step, galaxy.steps, state.mass.len()
    );
    let mut mass_changed = false;

    while !stop.load(Ordering::SeqCst) && state.step < galaxy.steps {
        // 1. les interactions de l'utilisateur, ajoutées AVANT le pas
        match gw.interactions(&galaxy.id)? {
            Outcome::Lost(_) => {
                println!("galaxie {} perdue (en pause, supprimée ou reprise par un autre worker)", galaxy.id);
                return Ok(());
            }
            Outcome::Ok(list) => {
                for it in list {
                    if apply_interaction(&mut state, &it.pos, &it.vel, &it.mass) {
                        mass_changed = true;
                    }
                    println!(
                        "galaxie {} : interaction {} (+{} corps, {} en tout)",
                        galaxy.id, it.kind, it.mass.len(), state.mass.len()
                    );
                }
            }
        }

        // 2. le champ des autres galaxies (mode avancé)
        let others = if cfg.interactions { gw.field(&galaxy.id)? } else { vec![] };

        // 3. le pas ; ms = temps de CALCUL seul (sans le champ ni STEP_DELAY_MS)
        let t1 = Instant::now();
        state = physics::step(galaxy.dt, galaxy.eps, &state, &others);
        let ms = (t1.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
        metrics.observe_step(ms / 1000.0);
        thread::sleep(Duration::from_millis(cfg.step_delay_ms));

        // 4. on rend le pas (ce qui renouvelle le bail)
        match gw.put_state(&galaxy.id, &state, ms, mass_changed)? {
            Outcome::Lost(code) => {
                let why = if code == 404 { "supprimée" } else { "en pause, ou reprise par un autre worker" };
                println!("galaxie {} perdue ({why})", galaxy.id);
                return Ok(());
            }
            Outcome::Ok(()) => mass_changed = false,
        }
        if state.step % 100 == 0 {
            println!("galaxie {} : pas {} ({ms} ms)", galaxy.id, state.step);
        }
    }

    if stop.load(Ordering::SeqCst) {
        gw.release(&galaxy.id)?;
        println!("galaxie {} rendue au pas {}", galaxy.id, state.step);
    } else {
        println!("galaxie {} terminée", galaxy.id);
    }
    Ok(())
}

/// Ajoute des corps à la fin de la galaxie (pos, vel, mass concaténés dans l'ordre reçu).
/// Rend vrai si des corps ont été ajoutés.
pub fn apply_interaction(state: &mut State, pos: &[f64], vel: &[f64], mass: &[f64]) -> bool {
    state.pos.extend_from_slice(pos);
    state.vel.extend_from_slice(vel);
    state.mass.extend_from_slice(mass);
    !mass.is_empty()
}

/// Attend `ms` millisecondes, mais se réveille tout de suite si l'arrêt est demandé.
fn sleep_unless_stopped(ms: u64, stop: &AtomicBool) {
    let end = Instant::now() + Duration::from_millis(ms);
    while !stop.load(Ordering::SeqCst) && Instant::now() < end {
        thread::sleep(Duration::from_millis(20.min(ms.max(1))));
    }
}
