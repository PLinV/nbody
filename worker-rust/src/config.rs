//! Configuration, lue dans les variables d'environnement (mêmes noms et mêmes défauts que le worker Node).

use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    /// GATEWAY_URL (défaut http://localhost:3000)
    pub gateway_url: String,
    /// POLL_MS : attente entre deux `claim` quand aucune galaxie n'est libre (défaut 1000)
    pub poll_ms: u64,
    /// WORKER_NAME : défaut = nom de la machine (dans Kubernetes : le nom du pod)
    pub name: String,
    /// METRICS_PORT (défaut 9100)
    pub metrics_port: u16,
    /// STEP_DELAY_MS : pause après chaque pas (défaut 40 ; 0 = pure charge CPU)
    pub step_delay_ms: u64,
    /// INTERACTIONS=1|true|oui : les galaxies s'attirent entre elles
    pub interactions: bool,
}

impl Config {
    pub fn from_env() -> Config {
        Config {
            gateway_url: env::var("GATEWAY_URL")
                .unwrap_or_else(|_| "http://localhost:3000".into())
                .trim_end_matches('/')
                .to_string(),
            poll_ms: num("POLL_MS", 1000),
            name: env::var("WORKER_NAME").unwrap_or_else(|_| hostname()),
            metrics_port: num("METRICS_PORT", 9100),
            step_delay_ms: num("STEP_DELAY_MS", 40),
            interactions: matches!(
                env::var("INTERACTIONS").unwrap_or_default().to_lowercase().as_str(),
                "1" | "true" | "oui"
            ),
        }
    }
}

fn num<T: std::str::FromStr>(key: &str, default: T) -> T {
    env::var(key).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

/// Nom de la machine : $HOSTNAME (posé par Kubernetes = nom du pod), sinon /etc/hostname.
fn hostname() -> String {
    env::var("HOSTNAME")
        .ok()
        .filter(|h| !h.is_empty())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "worker-rust".into())
}
