//! Métriques Prometheus (format texte, écrit à la main) — mêmes noms que le worker Node,
//! avec le label `lang="rust"`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::LANG;

const BUCKETS: [f64; 10] = [0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0];

#[derive(Default)]
struct Histogram {
    sum: f64,
    count: u64,
    buckets: [u64; BUCKETS.len()],
}

/// Partagé entre la boucle du worker et le thread qui sert `/metrics`.
#[derive(Default)]
pub struct Metrics {
    steps: AtomicU64,
    busy: AtomicU64,
    hist: Mutex<Histogram>,
}

impl Metrics {
    pub fn new() -> Arc<Metrics> {
        Arc::new(Metrics::default())
    }

    /// Un pas calculé, en `seconds` de calcul.
    pub fn observe_step(&self, seconds: f64) {
        self.steps.fetch_add(1, Ordering::Relaxed);
        let mut h = self.hist.lock().unwrap();
        h.sum += seconds;
        h.count += 1;
        for (i, b) in BUCKETS.iter().enumerate() {
            if seconds <= *b {
                h.buckets[i] += 1;
            }
        }
    }

    pub fn set_busy(&self, busy: bool) {
        self.busy.store(busy as u64, Ordering::Relaxed);
    }

    pub fn steps(&self) -> u64 {
        self.steps.load(Ordering::Relaxed)
    }

    /// Le texte servi sur GET /metrics.
    pub fn render(&self) -> String {
        let l = format!("lang=\"{LANG}\"");
        let h = self.hist.lock().unwrap();
        let mut out = vec![
            "# HELP nbody_worker_steps_total Pas calculés".to_string(),
            "# TYPE nbody_worker_steps_total counter".to_string(),
            format!("nbody_worker_steps_total{{{l}}} {}", self.steps()),
            "# HELP nbody_worker_busy 1 si le worker simule une galaxie, 0 s'il attend".to_string(),
            "# TYPE nbody_worker_busy gauge".to_string(),
            format!("nbody_worker_busy{{{l}}} {}", self.busy.load(Ordering::Relaxed)),
            "# HELP nbody_worker_step_seconds Durée de calcul d'un pas".to_string(),
            "# TYPE nbody_worker_step_seconds histogram".to_string(),
        ];
        for (i, b) in BUCKETS.iter().enumerate() {
            out.push(format!("nbody_worker_step_seconds_bucket{{{l},le=\"{b}\"}} {}", h.buckets[i]));
        }
        out.push(format!("nbody_worker_step_seconds_bucket{{{l},le=\"+Inf\"}} {}", h.count));
        out.push(format!("nbody_worker_step_seconds_sum{{{l}}} {}", h.sum));
        out.push(format!("nbody_worker_step_seconds_count{{{l}}} {}", h.count));
        out.join("\n") + "\n"
    }
}

/// Sert GET /metrics dans un thread à part. Si le port est pris, on continue sans métriques
/// (comme le worker Node).
pub fn serve(metrics: Arc<Metrics>, port: u16) {
    let server = match tiny_http::Server::http(("0.0.0.0", port)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("métriques : port {port} indisponible ({e}) ; lancez ce worker avec METRICS_PORT=<autre port>");
            return;
        }
    };
    thread::spawn(move || {
        for req in server.incoming_requests() {
            let res = if req.url() == "/metrics" {
                let header = tiny_http::Header::from_bytes("content-type", "text/plain; version=0.0.4").unwrap();
                tiny_http::Response::from_string(metrics.render()).with_header(header)
            } else {
                tiny_http::Response::from_string("").with_status_code(404)
            };
            let _ = req.respond(res);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogramme_cumulatif() {
        let m = Metrics::default();
        m.observe_step(0.003);
        m.observe_step(0.2);
        let txt = m.render();
        assert!(txt.contains("nbody_worker_steps_total{lang=\"rust\"} 2"));
        assert!(txt.contains("nbody_worker_step_seconds_bucket{lang=\"rust\",le=\"0.01\"} 1"));
        assert!(txt.contains("nbody_worker_step_seconds_bucket{lang=\"rust\",le=\"0.25\"} 2"));
        assert!(txt.contains("nbody_worker_step_seconds_bucket{lang=\"rust\",le=\"+Inf\"} 2"));
        assert!(txt.contains("nbody_worker_busy{lang=\"rust\"} 0"));
    }
}
