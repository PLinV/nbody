"""Métriques Prometheus (format texte, écrit à la main) — mêmes noms que le worker Node,
avec le label lang="python". Servies sur GET /metrics par un petit serveur HTTP de la
bibliothèque standard, dans un thread à part."""
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LANG = "python"
BUCKETS = [0.01, 0.05, 0.1, 0.25, 0.5, 1, 2, 5, 10, 30]


class Metrics:
    """Partagé entre la boucle du worker et le thread qui sert /metrics (d'où le verrou)."""

    def __init__(self):
        self._lock = threading.Lock()
        self.steps = 0
        self.busy = 0
        self.sum = 0.0
        self.count = 0
        self.buckets = [0] * len(BUCKETS)

    def observe_step(self, seconds):
        with self._lock:
            self.steps += 1
            self.sum += seconds
            self.count += 1
            for k, b in enumerate(BUCKETS):
                if seconds <= b:
                    self.buckets[k] += 1

    def set_busy(self, busy):
        with self._lock:
            self.busy = 1 if busy else 0

    def render(self):
        label = f'lang="{LANG}"'
        with self._lock:
            lines = [
                "# HELP nbody_worker_steps_total Pas calculés",
                "# TYPE nbody_worker_steps_total counter",
                f"nbody_worker_steps_total{{{label}}} {self.steps}",
                "# HELP nbody_worker_busy 1 si le worker simule une galaxie, 0 s'il attend",
                "# TYPE nbody_worker_busy gauge",
                f"nbody_worker_busy{{{label}}} {self.busy}",
                "# HELP nbody_worker_step_seconds Durée de calcul d'un pas",
                "# TYPE nbody_worker_step_seconds histogram",
            ]
            for b, c in zip(BUCKETS, self.buckets):
                lines.append(f'nbody_worker_step_seconds_bucket{{{label},le="{b}"}} {c}')
            lines.append(f'nbody_worker_step_seconds_bucket{{{label},le="+Inf"}} {self.count}')
            lines.append(f"nbody_worker_step_seconds_sum{{{label}}} {self.sum}")
            lines.append(f"nbody_worker_step_seconds_count{{{label}}} {self.count}")
        return "\n".join(lines) + "\n"


def serve(metrics, port):
    """Lance le serveur /metrics dans un thread. Port pris : on continue sans métriques (comme le Node)."""

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/metrics":
                body = metrics.render().encode()
                self.send_response(200)
                self.send_header("content-type", "text/plain; version=0.0.4")
                self.send_header("content-length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
            else:
                self.send_response(404)
                self.end_headers()

        def log_message(self, *args):  # pas une ligne de log par requête de Prometheus
            pass

    try:
        server = ThreadingHTTPServer(("0.0.0.0", port), Handler)
    except OSError as e:
        print(f"métriques : port {port} indisponible ({e}) ; lancez ce worker avec METRICS_PORT=<autre port>", flush=True)
        return None
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server
