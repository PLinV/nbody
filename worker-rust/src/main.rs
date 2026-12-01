//! Point d'entrée : lit la configuration, branche SIGTERM/SIGINT, lance /metrics puis la boucle.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use nbody_worker::{config::Config, metrics, worker};
use signal_hook::consts::{SIGINT, SIGTERM};

fn main() {
    let cfg = Config::from_env();

    // SIGTERM (arrêt du pod, réduction de l'autoscaler) ou Ctrl-C : on lève un drapeau ;
    // la boucle finit le pas en cours, rend la galaxie et s'arrête.
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [SIGTERM, SIGINT] {
        signal_hook::flag::register(sig, Arc::clone(&stop)).expect("signal");
    }

    let m = metrics::Metrics::new();
    metrics::serve(Arc::clone(&m), cfg.metrics_port);

    worker::run(&cfg, &stop, &m);
    if stop.load(Ordering::SeqCst) {
        println!("arrêt demandé : terminé proprement");
    }
}
