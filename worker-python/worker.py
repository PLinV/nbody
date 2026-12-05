"""Worker nbody en Python — même contrat que le worker Node fourni (worker-node/worker.js) :
mêmes variables, mêmes routes, même physique, mêmes métriques, même arrêt propre.

    tant que pas d'arrêt :
      claim → 204 : attendre POLL_MS · 200 : simuler la galaxie
    simuler : tant que step < steps et pas d'arrêt :
      interactions (409/404 → perdue) → [field] → un pas → STEP_DELAY_MS → PUT state (409/404 → perdue)
    SIGTERM : le pas en cours est fini, puis release

Lancement : python worker.py   (bibliothèque standard uniquement, aucune dépendance)
"""
import math
import os
import signal
import socket
import threading
import time
from dataclasses import dataclass

import metrics as metrics_mod
from gateway import LANG, Gateway, Lost
from physics import step


def log(msg):
    print(msg, flush=True)  # flush : les logs apparaissent tout de suite dans docker/kubectl logs


@dataclass
class Config:
    gateway_url: str = "http://localhost:3000"
    poll_ms: int = 1000
    name: str = ""
    metrics_port: int = 9100
    step_delay_ms: int = 40
    interactions: bool = False

    @staticmethod
    def from_env():
        def num(key, default):
            try:
                return int(os.environ.get(key, default))
            except ValueError:
                return default

        return Config(
            gateway_url=os.environ.get("GATEWAY_URL", "http://localhost:3000").rstrip("/"),
            poll_ms=num("POLL_MS", 1000),
            name=os.environ.get("WORKER_NAME") or socket.gethostname(),  # dans Kubernetes : le nom du pod
            metrics_port=num("METRICS_PORT", 9100),
            step_delay_ms=num("STEP_DELAY_MS", 40),
            interactions=os.environ.get("INTERACTIONS", "0").lower() in ("1", "true", "oui"),
        )


def run(cfg, stop, metrics):
    """Tourne jusqu'à ce que `stop` (un threading.Event) soit levé. Rend la galaxie en cours avant de sortir."""
    gw = Gateway(cfg.gateway_url, cfg.name)
    log(f"worker {cfg.name} ({LANG}) prêt, gateway = {cfg.gateway_url}, métriques sur :{cfg.metrics_port}"
        + (", interactions entre galaxies" if cfg.interactions else ""))
    while not stop.is_set():
        try:
            claimed = gw.claim()
            if claimed is None:
                stop.wait(cfg.poll_ms / 1000)  # attente interrompue tout de suite par un SIGTERM
                continue
            metrics.set_busy(True)
            simulate(cfg, gw, stop, metrics, claimed["galaxy"], claimed["state"])
        except Exception as e:  # gateway injoignable, réponse inattendue…
            log(f"gateway injoignable ({e}), nouvel essai dans {cfg.poll_ms} ms")
            stop.wait(cfg.poll_ms / 1000)
        finally:
            metrics.set_busy(False)
    log(f"worker {cfg.name} arrêté")


def simulate(cfg, gw, stop, metrics, galaxy, state):
    """Simule la galaxie jusqu'au bout, jusqu'à la perdre, ou jusqu'à l'arrêt (et alors la rend)."""
    if state is None:
        raise RuntimeError(f"galaxie {galaxy['id']} sans état initial")
    gid = galaxy["id"]
    log(f"galaxie {gid} adoptée au pas {state['step']} / {galaxy['steps']} ({len(state['mass'])} corps)")
    mass_changed = False
    try:
        while not stop.is_set() and state["step"] < galaxy["steps"]:
            # 1. les interactions de l'utilisateur, ajoutées AVANT le pas
            for it in gw.interactions(gid):
                if apply_interaction(state, it):
                    mass_changed = True
                log(f"galaxie {gid} : interaction {it.get('type')} (+{len(it['mass'])} corps, "
                    f"{len(state['mass'])} en tout)")

            # 2. le champ des autres galaxies (mode avancé)
            others = gw.field(gid) if cfg.interactions else []

            # 3. le pas ; ms = temps de CALCUL seul (sans le champ ni STEP_DELAY_MS)
            t1 = time.perf_counter()
            state = step(galaxy["dt"], galaxy["eps"], state, others)
            ms = math.floor((time.perf_counter() - t1) * 1000 * 10 + 0.5) / 10  # comme Math.round(x*10)/10
            metrics.observe_step(ms / 1000)
            stop.wait(cfg.step_delay_ms / 1000)

            # 4. on rend le pas (ce qui renouvelle le bail)
            gw.put_state(gid, state, ms, mass_changed)
            mass_changed = False
            if state["step"] % 100 == 0:
                log(f"galaxie {gid} : pas {state['step']} ({ms} ms)")
    except Lost as e:
        why = "supprimée" if e.code == 404 else "en pause, ou reprise par un autre worker"
        log(f"galaxie {gid} perdue ({why})")
        return

    if stop.is_set():
        gw.release(gid)
        log(f"galaxie {gid} rendue au pas {state['step']}")
    else:
        log(f"galaxie {gid} terminée")


def apply_interaction(state, it):
    """Ajoute les corps reçus à la fin de la galaxie (pos, vel, mass concaténés, dans l'ordre reçu).
    Rend True si des corps ont été ajoutés."""
    state["pos"] = state["pos"] + it["pos"]
    state["vel"] = state["vel"] + it["vel"]
    state["mass"] = state["mass"] + it["mass"]
    return len(it["mass"]) > 0


def main():
    cfg = Config.from_env()
    stop = threading.Event()

    # SIGTERM (arrêt du pod, réduction de l'autoscaler) ou Ctrl-C : on lève le drapeau ;
    # la boucle finit le pas en cours, rend la galaxie et s'arrête.
    def on_signal(signum, _frame):
        log("arrêt demandé : fin du pas en cours")
        stop.set()

    signal.signal(signal.SIGTERM, on_signal)
    signal.signal(signal.SIGINT, on_signal)

    m = metrics_mod.Metrics()
    metrics_mod.serve(m, cfg.metrics_port)
    run(cfg, stop, m)


if __name__ == "__main__":
    main()
