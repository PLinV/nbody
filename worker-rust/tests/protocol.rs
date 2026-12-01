//! Le contrat avec la gateway, testé contre une FAUSSE gateway (un petit serveur HTTP local) :
//! - les interactions de l'utilisateur sont appliquées : le nombre de corps augmente du bon nombre,
//!   et le PUT suivant joint `mass` (une seule fois) ;
//! - à l'arrêt (le drapeau que lève SIGTERM), le worker finit son pas et rend la galaxie (release) ;
//! - une galaxie perdue (409) est abandonnée.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use nbody_worker::config::Config;
use nbody_worker::metrics::Metrics;
use nbody_worker::worker;
use serde_json::{json, Value};

/// Une requête reçue par la fausse gateway.
#[derive(Debug, Clone)]
struct Req {
    method: String,
    url: String,
    body: Value,
}

type Handler = Box<dyn Fn(&Req, usize) -> (u16, Value) + Send>;

/// Fausse gateway : enregistre chaque requête et répond avec `handler(requête, nombre de PUT reçus)`.
struct FakeGateway {
    url: String,
    log: Arc<Mutex<Vec<Req>>>,
}

impl FakeGateway {
    fn start(handler: Handler) -> FakeGateway {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr().to_ip().unwrap());
        let log = Arc::new(Mutex::new(Vec::<Req>::new()));
        let log2 = Arc::clone(&log);
        thread::spawn(move || {
            for mut r in server.incoming_requests() {
                let mut text = String::new();
                r.as_reader().read_to_string(&mut text).unwrap();
                let req = Req {
                    method: r.method().to_string(),
                    url: r.url().to_string(),
                    body: serde_json::from_str(&text).unwrap_or(Value::Null),
                };
                let puts = {
                    let mut l = log2.lock().unwrap();
                    l.push(req.clone());
                    l.iter().filter(|q| q.method == "PUT").count()
                };
                let (code, body) = handler(&req, puts);
                let res = if code == 200 {
                    tiny_http::Response::from_string(body.to_string()).with_header(
                        tiny_http::Header::from_bytes("content-type", "application/json").unwrap(),
                    )
                } else {
                    tiny_http::Response::from_string("").with_status_code(code)
                };
                let _ = r.respond(res);
            }
        });
        FakeGateway { url, log }
    }

    fn requests(&self) -> Vec<Req> {
        self.log.lock().unwrap().clone()
    }
}

fn config(url: &str) -> Config {
    Config {
        gateway_url: url.to_string(),
        poll_ms: 50,
        name: "rust-test".into(),
        metrics_port: 0,
        step_delay_ms: 0,
        interactions: false,
    }
}

/// Une galaxie de 3 corps, à simuler pendant `steps` pas.
fn claimed(steps: u64) -> Value {
    json!({
        "galaxy": {"id": "g1", "n": 3, "steps": steps, "dt": 0.03, "eps": 0.2,
                   "model": "disque", "seed": 42, "center": [0, 0, 0]},
        "state": {"step": 0, "t": 0, "pos": [0,0,0, 1,0,0, 0,1,0], "vel": [0,0,0, 0,0.5,0, -0.5,0,0],
                  "mass": [1, 0.01, 0.01]}
    })
}

/// Lance le worker dans un thread ; rend (drapeau d'arrêt, handle).
fn spawn_worker(url: &str) -> (Arc<AtomicBool>, thread::JoinHandle<()>) {
    let stop = Arc::new(AtomicBool::new(false));
    let (cfg, s) = (config(url), Arc::clone(&stop));
    let h = thread::spawn(move || worker::run(&cfg, &s, &Metrics::default()));
    (stop, h)
}

fn wait_until(what: &str, cond: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !cond() {
        assert!(t0.elapsed() < Duration::from_secs(10), "délai dépassé : {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn interactions_ajoutent_le_bon_nombre_de_corps() {
    let claimed_once = Arc::new(AtomicBool::new(false));
    let c2 = Arc::clone(&claimed_once);
    let gw = FakeGateway::start(Box::new(move |req, puts| match (req.method.as_str(), req.url.as_str()) {
        ("POST", "/api/galaxies/claim") if !c2.swap(true, Ordering::SeqCst) => (200, claimed(5)),
        ("POST", "/api/galaxies/claim") => (204, Value::Null),
        // avant le 1er pas : 2 interactions (4 + 1 corps) ; avant le 3e pas : 1 interaction (2 corps)
        ("GET", u) if u.starts_with("/api/galaxies/g1/interactions?worker=rust-test") => match puts {
            0 => (200, json!([
                {"id": "i1", "type": "particules", "pos": [2,0,0, 2,1,0, 2,2,0, 2,3,0], "vel": vec![0.0f64; 12],
                 "mass": [0.001, 0.001, 0.001, 0.001]},
                {"id": "i2", "type": "tir", "pos": [5,5,5], "vel": [-1,-1,-1], "mass": [0.3]}
            ])),
            2 => (200, json!([{"id": "i3", "type": "particules", "pos": [3,0,0, 3,1,0], "vel": vec![0.0f64; 6],
                               "mass": [0.001, 0.001]}])),
            _ => (200, json!([])),
        },
        ("PUT", "/api/galaxies/g1/state") => (204, Value::Null),
        _ => (404, Value::Null),
    }));
    let (stop, h) = spawn_worker(&gw.url);
    wait_until("5 pas rendus", || gw.requests().iter().filter(|r| r.method == "PUT").count() >= 5);
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();

    let puts: Vec<Value> = gw.requests().into_iter().filter(|r| r.method == "PUT").map(|r| r.body).collect();
    assert_eq!(puts.len(), 5, "la galaxie a 5 pas : 5 PUT, pas plus");
    let n = |p: &Value| p["pos"].as_array().unwrap().len() / 3;
    // 3 corps + 5 au 1er pas, +2 au 3e pas
    assert_eq!(puts.iter().map(n).collect::<Vec<_>>(), vec![8, 8, 10, 10, 10]);
    // mass jointe seulement quand le nombre de corps vient de changer
    let has_mass: Vec<bool> = puts.iter().map(|p| p.get("mass").is_some()).collect();
    assert_eq!(has_mass, vec![true, false, true, false, false]);
    assert_eq!(puts[0]["mass"].as_array().unwrap().len(), 8);
    assert_eq!(puts[2]["mass"].as_array().unwrap().len(), 10);
    // le contrat du PUT
    for (k, p) in puts.iter().enumerate() {
        assert_eq!(p["step"], json!(k + 1), "chaque PUT donne le pas suivant");
        assert_eq!(p["worker"], "rust-test");
        assert_eq!(p["lang"], "rust");
        assert!(p["ms"].is_number());
        assert_eq!(p["vel"].as_array().unwrap().len(), p["pos"].as_array().unwrap().len());
    }
    // galaxie terminée normalement : pas de release
    assert!(!gw.requests().iter().any(|r| r.url.ends_with("/release")));
}

#[test]
fn arret_propre_rend_la_galaxie() {
    let claimed_once = Arc::new(AtomicBool::new(false));
    let c2 = Arc::clone(&claimed_once);
    let gw = FakeGateway::start(Box::new(move |req, _| match (req.method.as_str(), req.url.as_str()) {
        ("POST", "/api/galaxies/claim") if !c2.swap(true, Ordering::SeqCst) => (200, claimed(1_000_000)),
        ("POST", "/api/galaxies/claim") => (204, Value::Null),
        ("GET", u) if u.contains("/interactions") => (200, json!([])),
        ("PUT", _) => (204, Value::Null),
        ("POST", "/api/galaxies/g1/release") => (204, Value::Null),
        _ => (404, Value::Null),
    }));
    let (stop, h) = spawn_worker(&gw.url);
    wait_until("quelques pas", || gw.requests().iter().filter(|r| r.method == "PUT").count() >= 3);
    stop.store(true, Ordering::SeqCst); // = SIGTERM
    let t0 = Instant::now();
    h.join().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(2), "le worker doit s'arrêter vite");

    let reqs = gw.requests();
    let release = reqs.iter().position(|r| r.url == "/api/galaxies/g1/release").expect("galaxie non rendue");
    assert_eq!(reqs[release].body["worker"], "rust-test");
    assert_eq!(reqs[release].method, "POST");
    // le release est la dernière requête : le pas en cours a été fini (PUT) avant
    assert_eq!(release, reqs.len() - 1);
    assert_eq!(reqs[release - 1].method, "PUT");
}

#[test]
fn galaxie_perdue_est_abandonnee() {
    let claims = Arc::new(Mutex::new(0));
    let c2 = Arc::clone(&claims);
    let gw = FakeGateway::start(Box::new(move |req, puts| match (req.method.as_str(), req.url.as_str()) {
        ("POST", "/api/galaxies/claim") => {
            let mut c = c2.lock().unwrap();
            *c += 1;
            if *c == 1 { (200, claimed(100)) } else { (204, Value::Null) }
        }
        ("GET", u) if u.contains("/interactions") => (200, json!([])),
        // au 3e pas, la galaxie a été reprise par un autre worker
        ("PUT", _) if puts >= 3 => (409, Value::Null),
        ("PUT", _) => (204, Value::Null),
        _ => (404, Value::Null),
    }));
    let (stop, h) = spawn_worker(&gw.url);
    wait_until("nouveau claim après la perte", || *claims.lock().unwrap() >= 2);
    stop.store(true, Ordering::SeqCst);
    h.join().unwrap();
    let reqs = gw.requests();
    assert_eq!(reqs.iter().filter(|r| r.method == "PUT").count(), 3, "plus de PUT après le 409");
    assert!(!reqs.iter().any(|r| r.url.ends_with("/release")), "pas de release d'une galaxie perdue");
}
