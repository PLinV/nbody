//! Worker nbody en Rust — même contrat que le worker Node fourni (`worker-node/worker.js`).
//!
//! - `physics` : le calcul d'un pas (identique au Node, arrondi à 5 décimales) ;
//! - `metrics` : les métriques Prometheus, format texte écrit à la main ;
//! - `gateway` : le client REST de la gateway ;
//! - `worker`  : la boucle claim → (interactions → pas → PUT)* → release.

pub mod config;
pub mod gateway;
pub mod metrics;
pub mod physics;
pub mod worker;

/// Le nom du langage, tel qu'il apparaît dans le front, `/api/stats` et les métriques.
pub const LANG: &str = "rust";

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
