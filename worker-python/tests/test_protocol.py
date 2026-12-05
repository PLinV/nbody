"""Le contrat avec la gateway, testé contre une FAUSSE gateway (un petit serveur HTTP local) :
- les interactions de l'utilisateur : le nombre de corps augmente du bon nombre, `mass` jointe au PUT suivant ;
- l'arrêt propre : le worker finit son pas puis rend la galaxie (release), y compris sur un vrai SIGTERM ;
- une galaxie perdue (409) est abandonnée.
"""
import json
import os
import signal
import subprocess
import sys
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import metrics as metrics_mod
import worker

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class FakeGateway:
    """Fausse gateway : enregistre chaque requête (méthode, chemin, corps) et répond avec
    handler(méthode, chemin, nombre de PUT reçus) → (code, corps)."""

    def __init__(self, handler):
        self.requests = []
        self.lock = threading.Lock()
        fake = self

        class H(BaseHTTPRequestHandler):
            def _do(self):
                n = int(self.headers.get("content-length") or 0)
                raw = self.rfile.read(n) if n else b""
                body = json.loads(raw) if raw else None
                with fake.lock:
                    fake.requests.append((self.command, self.path, body))
                    puts = sum(1 for r in fake.requests if r[0] == "PUT")
                code, out = handler(self.command, self.path, puts)
                data = json.dumps(out).encode() if code == 200 else b""
                self.send_response(code)
                if data:
                    self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            do_GET = do_POST = do_PUT = _do

            def log_message(self, *args):
                pass

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def reqs(self, method=None):
        with self.lock:
            return [r for r in self.requests if method is None or r[0] == method]

    def close(self):
        self.server.shutdown()
        self.server.server_close()


def claimed(steps):
    """Une galaxie de 3 corps, à simuler pendant `steps` pas."""
    return {
        "galaxy": {"id": "g1", "n": 3, "steps": steps, "dt": 0.03, "eps": 0.2,
                   "model": "disque", "seed": 42, "center": [0, 0, 0]},
        "state": {"step": 0, "t": 0, "pos": [0, 0, 0, 1, 0, 0, 0, 1, 0],
                  "vel": [0, 0, 0, 0, 0.5, 0, -0.5, 0, 0], "mass": [1, 0.01, 0.01]},
    }


def wait_until(what, cond, timeout=10):
    t0 = time.time()
    while not cond():
        if time.time() - t0 > timeout:
            raise AssertionError(f"délai dépassé : {what}")
        time.sleep(0.01)


class Protocole(unittest.TestCase):
    def start_worker(self, url):
        cfg = worker.Config(gateway_url=url, poll_ms=50, name="py-test", metrics_port=0, step_delay_ms=0)
        stop = threading.Event()
        t = threading.Thread(target=worker.run, args=(cfg, stop, metrics_mod.Metrics()))
        t.start()
        return stop, t

    def test_interactions_ajoutent_le_bon_nombre_de_corps(self):
        once = threading.Event()

        def handler(method, path, puts):
            if path == "/api/galaxies/claim":
                if once.is_set():
                    return 204, None
                once.set()
                return 200, claimed(5)
            if method == "GET" and path.startswith("/api/galaxies/g1/interactions?worker=py-test"):
                if puts == 0:  # avant le 1er pas : 2 interactions (4 + 1 corps)
                    return 200, [
                        {"id": "i1", "type": "particules", "pos": [2, 0, 0, 2, 1, 0, 2, 2, 0, 2, 3, 0],
                         "vel": [0.0] * 12, "mass": [0.001] * 4},
                        {"id": "i2", "type": "tir", "pos": [5, 5, 5], "vel": [-1, -1, -1], "mass": [0.3]},
                    ]
                if puts == 2:  # avant le 3e pas : 1 interaction (2 corps)
                    return 200, [{"id": "i3", "type": "particules", "pos": [3, 0, 0, 3, 1, 0],
                                  "vel": [0.0] * 6, "mass": [0.001] * 2}]
                return 200, []
            if method == "PUT" and path == "/api/galaxies/g1/state":
                return 204, None
            return 404, None

        gw = FakeGateway(handler)
        stop, t = self.start_worker(gw.url)
        try:
            wait_until("5 pas rendus", lambda: len(gw.reqs("PUT")) >= 5)
        finally:
            stop.set()
            t.join(5)
            gw.close()

        puts = [r[2] for r in gw.reqs("PUT")]
        self.assertEqual(len(puts), 5, "la galaxie a 5 pas : 5 PUT, pas plus")
        # 3 corps + 5 au 1er pas, +2 au 3e pas
        self.assertEqual([len(p["pos"]) // 3 for p in puts], [8, 8, 10, 10, 10])
        # mass jointe seulement quand le nombre de corps vient de changer
        self.assertEqual(["mass" in p for p in puts], [True, False, True, False, False])
        self.assertEqual(len(puts[0]["mass"]), 8)
        self.assertEqual(len(puts[2]["mass"]), 10)
        for k, p in enumerate(puts):
            self.assertEqual(p["step"], k + 1, "chaque PUT donne le pas suivant")
            self.assertEqual(p["worker"], "py-test")
            self.assertEqual(p["lang"], "python")
            self.assertIsInstance(p["ms"], float)
        self.assertFalse([r for r in gw.reqs() if r[1].endswith("/release")], "terminée : pas de release")

    def test_arret_propre_rend_la_galaxie(self):
        once = threading.Event()

        def handler(method, path, puts):
            if path == "/api/galaxies/claim":
                if once.is_set():
                    return 204, None
                once.set()
                return 200, claimed(1_000_000)
            if "/interactions" in path:
                return 200, []
            if method in ("PUT", "POST"):
                return 204, None
            return 404, None

        gw = FakeGateway(handler)
        stop, t = self.start_worker(gw.url)
        try:
            wait_until("quelques pas", lambda: len(gw.reqs("PUT")) >= 3)
            stop.set()  # = ce que fait SIGTERM
            t0 = time.time()
            t.join(5)
            self.assertFalse(t.is_alive(), "le worker doit s'arrêter")
            self.assertLess(time.time() - t0, 2)
        finally:
            stop.set()
            gw.close()
        reqs = gw.reqs()
        self.assertEqual(reqs[-1][:2], ("POST", "/api/galaxies/g1/release"), "la dernière requête est le release")
        self.assertEqual(reqs[-1][2], {"worker": "py-test"})
        self.assertEqual(reqs[-2][0], "PUT", "le pas en cours est fini (PUT) avant le release")

    def test_vrai_sigterm_rend_la_galaxie(self):
        """Le vrai programme (python worker.py), arrêté par un vrai SIGTERM, comme le fait Kubernetes."""
        once = threading.Event()

        def handler(method, path, puts):
            if path == "/api/galaxies/claim":
                if once.is_set():
                    return 204, None
                once.set()
                return 200, claimed(1_000_000)
            if "/interactions" in path:
                return 200, []
            if method in ("PUT", "POST"):
                return 204, None
            return 404, None

        gw = FakeGateway(handler)
        env = dict(os.environ, GATEWAY_URL=gw.url, WORKER_NAME="py-sigterm", METRICS_PORT="0",
                   STEP_DELAY_MS="0", POLL_MS="50")
        p = subprocess.Popen([sys.executable, "worker.py"], cwd=HERE, env=env,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        try:
            wait_until("quelques pas", lambda: len(gw.reqs("PUT")) >= 3)
            p.send_signal(signal.SIGTERM)
            out, _ = p.communicate(timeout=5)
        finally:
            if p.poll() is None:
                p.kill()
            gw.close()
        self.assertEqual(p.returncode, 0)
        self.assertIn("rendue au pas", out)
        releases = [r for r in gw.reqs() if r[1] == "/api/galaxies/g1/release"]
        self.assertEqual(len(releases), 1)
        self.assertEqual(releases[0][2], {"worker": "py-sigterm"})

    def test_galaxie_perdue_est_abandonnee(self):
        claims = []

        def handler(method, path, puts):
            if path == "/api/galaxies/claim":
                claims.append(1)
                return (200, claimed(100)) if len(claims) == 1 else (204, None)
            if "/interactions" in path:
                return 200, []
            if method == "PUT":  # au 3e pas, la galaxie a été reprise par un autre worker
                return (409, None) if puts >= 3 else (204, None)
            return 404, None

        gw = FakeGateway(handler)
        stop, t = self.start_worker(gw.url)
        try:
            wait_until("nouveau claim après la perte", lambda: len(claims) >= 2)
        finally:
            stop.set()
            t.join(5)
            gw.close()
        self.assertEqual(len(gw.reqs("PUT")), 3, "plus de PUT après le 409")
        self.assertFalse([r for r in gw.reqs() if r[1].endswith("/release")], "pas de release d'une galaxie perdue")


class Metriques(unittest.TestCase):
    def test_histogramme_cumulatif(self):
        m = metrics_mod.Metrics()
        m.observe_step(0.003)
        m.observe_step(0.2)
        txt = m.render()
        self.assertIn('nbody_worker_steps_total{lang="python"} 2', txt)
        self.assertIn('nbody_worker_step_seconds_bucket{lang="python",le="0.01"} 1', txt)
        self.assertIn('nbody_worker_step_seconds_bucket{lang="python",le="0.25"} 2', txt)
        self.assertIn('nbody_worker_step_seconds_bucket{lang="python",le="+Inf"} 2', txt)
        self.assertIn('nbody_worker_busy{lang="python"} 0', txt)


if __name__ == "__main__":
    unittest.main()
