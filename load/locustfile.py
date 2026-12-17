# Ne pas lancer avec --processes : chaque processus aurait ses propres compteurs.
import json, os, re, time
from collections import Counter, defaultdict
from locust import HttpUser, task, constant, events

TRANCHE = 10
POD = re.compile(r'"pod":"([^"]+)"')

debut = None
par_gateway = Counter()
par_tranche = defaultdict(Counter)


@events.test_start.add_listener
def demarrage(**_):
    global debut
    debut = time.time()


class Navigateur(HttpUser):
    wait_time = constant(0.12)  # la pause du front entre deux lectures

    @task
    def lire_univers(self):
        with self.client.get("/api/universe", name="/api/universe", catch_response=True) as r:
            if r.status_code != 200:
                r.failure(f"code {r.status_code}")
                return
            # seulement la fin de la réponse : décoder des centaines de Ko coûterait du CPU à Locust
            m = POD.search(r.content[-100:].decode(errors="replace"))
            pod = m.group(1) if m else "?"
            tranche = int(time.time() - debut) // TRANCHE * TRANCHE
            par_gateway[pod] += 1
            par_tranche[tranche][pod] += 1


@events.test_stop.add_listener
def resume(environment, **_):
    t = environment.stats.total
    out = {
        "debut": time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(debut)),
        "duree_s": round(time.time() - debut),
        "requetes": t.num_requests,
        "erreurs": t.num_failures,
        "req_par_s": round(t.total_rps, 1),
        "p50_ms": t.get_response_time_percentile(0.50),
        "p95_ms": t.get_response_time_percentile(0.95),
        "gateways": dict(par_gateway),
        f"gateways_par_{TRANCHE}s": {
            str(k): {"nb_gateways": len(v), **dict(v)} for k, v in sorted(par_tranche.items())
        },
    }
    fichier = os.environ.get("RESUME", "resume.json")
    os.makedirs(os.path.dirname(fichier) or ".", exist_ok=True)
    with open(fichier, "w") as f:
        json.dump(out, f, indent=2, ensure_ascii=False)
    print(f"résumé écrit dans {fichier}")
