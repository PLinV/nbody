//! Le client REST de la gateway : les 5 routes qu'utilise un worker.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::physics::{Attractor, State};
use crate::{Result, LANG};

/// La galaxie reçue au `claim` (seuls les champs utiles au calcul ; les autres sont ignorés).
#[derive(Debug, Clone, Deserialize)]
pub struct Galaxy {
    pub id: String,
    pub steps: u64,
    pub dt: f64,
    pub eps: f64,
}

#[derive(Debug, Deserialize)]
pub struct Claimed {
    pub galaxy: Galaxy,
    /// `null` si la galaxie n'a pas (encore) d'état dans le store
    pub state: Option<State>,
}

/// Une interaction de l'utilisateur : des corps à ajouter à la fin de la galaxie.
#[derive(Debug, Deserialize)]
pub struct Interaction {
    #[serde(rename = "type", default)]
    pub kind: String,
    pub pos: Vec<f64>,
    pub vel: Vec<f64>,
    pub mass: Vec<f64>,
}

#[derive(Debug, Deserialize)]
struct FieldEntry {
    id: String,
    com: Option<[f64; 3]>,
    mass: Option<f64>,
}

#[derive(Serialize)]
struct PutState<'a> {
    worker: &'a str,
    lang: &'a str,
    ms: f64,
    step: u64,
    t: f64,
    pos: &'a [f64],
    vel: &'a [f64],
    #[serde(skip_serializing_if = "Option::is_none")]
    mass: Option<&'a [f64]>,
}

/// Réponse d'une route : on distingue les cas « galaxie perdue » (404/409) des vraies erreurs.
pub enum Outcome<T> {
    Ok(T),
    /// 409 (reprise par un autre, en pause) ou 404 (supprimée)
    Lost(u16),
}

pub struct Gateway {
    base: String,
    worker: String,
    agent: ureq::Agent,
}

impl Gateway {
    pub fn new(base: &str, worker: &str) -> Gateway {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .build();
        Gateway { base: base.trim_end_matches('/').to_string(), worker: worker.to_string(), agent }
    }

    /// Une requête ; rend (code HTTP, corps si 200). Les codes 4xx/5xx ne sont PAS des erreurs ici :
    /// seul un problème réseau (gateway injoignable) en est une.
    fn call<B: Serialize>(&self, method: &str, path: &str, body: Option<&B>) -> Result<(u16, Option<String>)> {
        let req = self.agent.request(method, &format!("{}{}", self.base, path));
        let res = match body {
            Some(b) => req.send_json(b),
            None => req.call(),
        };
        match res {
            Ok(r) => {
                let status = r.status();
                let text = if status == 200 { Some(r.into_string()?) } else { None };
                Ok((status, text))
            }
            Err(ureq::Error::Status(code, _)) => Ok((code, None)),
            Err(e) => Err(Box::new(e)),
        }
    }

    /// POST /api/galaxies/claim → Some(galaxie) | None (204 : aucune de libre)
    pub fn claim(&self) -> Result<Option<Claimed>> {
        let body = serde_json::json!({ "worker": self.worker, "lang": LANG });
        match self.call("POST", "/api/galaxies/claim", Some(&body))? {
            (204, _) => Ok(None),
            (200, Some(text)) => Ok(Some(serde_json::from_str(&text)?)),
            (code, _) => Err(format!("claim → {code}").into()),
        }
    }

    /// GET /api/galaxies/:id/interactions?worker=<nom> (vide la file d'un coup)
    pub fn interactions(&self, id: &str) -> Result<Outcome<Vec<Interaction>>> {
        let path = format!("/api/galaxies/{}/interactions?worker={}", encode(id), encode(&self.worker));
        match self.call::<()>("GET", &path, None)? {
            (200, Some(text)) => Ok(Outcome::Ok(serde_json::from_str(&text)?)),
            (code @ (404 | 409), _) => Ok(Outcome::Lost(code)),
            (code, _) => Err(format!("interactions → {code}").into()),
        }
    }

    /// GET /api/galaxies/field → les AUTRES galaxies (INTERACTIONS=1). Erreur ou réponse vide : aucune.
    pub fn field(&self, own_id: &str) -> Result<Vec<Attractor>> {
        let (status, text) = self.call::<()>("GET", "/api/galaxies/field", None)?;
        let entries: Vec<FieldEntry> = match (status, text) {
            (200, Some(t)) => serde_json::from_str(&t).unwrap_or_default(),
            _ => vec![],
        };
        Ok(entries
            .into_iter()
            .filter(|g| g.id != own_id)
            .filter_map(|g| Some(Attractor { com: g.com?, mass: g.mass? }))
            .collect())
    }

    /// PUT /api/galaxies/:id/state → 204 ok (bail renouvelé) | 404/409 perdue
    pub fn put_state(&self, id: &str, state: &State, ms: f64, with_mass: bool) -> Result<Outcome<()>> {
        let body = PutState {
            worker: &self.worker,
            lang: LANG,
            ms,
            step: state.step,
            t: state.t,
            pos: &state.pos,
            vel: &state.vel,
            mass: with_mass.then_some(state.mass.as_slice()),
        };
        match self.call("PUT", &format!("/api/galaxies/{}/state", encode(id)), Some(&body))? {
            (204, _) => Ok(Outcome::Ok(())),
            (code @ (404 | 409), _) => Ok(Outcome::Lost(code)),
            (code, _) => Err(format!("state → {code}").into()),
        }
    }

    /// POST /api/galaxies/:id/release (arrêt propre : la galaxie est libre tout de suite)
    pub fn release(&self, id: &str) -> Result<()> {
        let body = serde_json::json!({ "worker": self.worker });
        self.call("POST", &format!("/api/galaxies/{}/release", encode(id)), Some(&body))?;
        Ok(())
    }
}

/// Encodage d'un segment d'URL (comme `encodeURIComponent`).
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn encode_comme_encode_uri_component() {
        assert_eq!(super::encode("rust-1"), "rust-1");
        assert_eq!(super::encode("a b/é"), "a%20b%2F%C3%A9");
    }
}
