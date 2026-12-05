# worker-python

Worker nbody en Python : **même contrat** que `worker-node/worker.js` (routes, variables, physique,
arrondis, métriques, arrêt propre). Son champ `lang` vaut `"python"`.

Une seule dépendance : **NumPy** (`requirements.txt`), pour le calcul. Le reste vient de la
bibliothèque standard de Python (≥ 3.10) : `urllib` pour appeler la gateway, `http.server` pour
`/metrics`, `signal` pour SIGTERM.

## Lancer

```sh
pip install -r requirements.txt          # NumPy (dans un environnement virtuel de préférence)
GATEWAY_URL=http://localhost:3000 python3 worker.py
# plusieurs workers sur la même machine :
WORKER_NAME=py-1 METRICS_PORT=9301 GATEWAY_URL=http://localhost:3000 python3 worker.py
```

Variables (mêmes noms et défauts que le worker Node) : `GATEWAY_URL`, `POLL_MS` (1000),
`STEP_DELAY_MS` (40), `INTERACTIONS` (`1`/`true`/`oui`), `WORKER_NAME` (défaut : le nom de la
machine, c'est-à-dire le nom du pod dans Kubernetes), `METRICS_PORT` (9100). Métriques sur `GET /metrics`.

Arrêt : SIGTERM (ou Ctrl-C) → le pas en cours est fini, la galaxie est rendue (`release`), le
processus quitte avec le code 0.

## Tests

Une commande, depuis `worker-python/` (NumPy installé) :

```sh
python3 -m unittest -v
```

| Fichier | Ce qu'il vérifie |
|---------|------------------|
| `tests/test_physics.py` | même galaxie (même graine), 50 pas : positions et vitesses **identiques** à celles du worker Node (écart 0, exigé : 1e-3), avec et sans `INTERACTIONS`, pour les deux versions (NumPy et pure) ; la version NumPy donne les mêmes nombres que la version pure **au bit près** ; sa sortie est sérialisable en JSON ; arrondi identique à `Math.round` |
| `tests/test_protocol.py` | contre une fausse gateway : interactions appliquées (le nombre de corps augmente du bon nombre, `mass` jointe au PUT suivant) ; arrêt propre (le pas est fini puis `release`) ; un **vrai SIGTERM** envoyé au programme `worker.py` ; galaxie perdue (409) abandonnée ; format des métriques |

La référence Node (`tests/fixtures/node_reference.json`) est produite en exécutant la fonction
`step` extraite de `worker-node/worker.js` (script `worker-rust/tests/gen_fixture.mjs`).

Ce que les tests ne vérifient **pas** : le comportement contre la vraie gateway (à faire à la main,
les trois langages en même temps), la reprise d'une galaxie après expiration du bail, les
performances.

## Performances

2000 corps, un seul cœur, sans `STEP_DELAY_MS` :

| Version | ms/pas |
|---------|--------|
| Python pur (`step_pure`) | ≈ 630 |
| **Python + NumPy (`step`, utilisée par le worker)** | **≈ 31** (≈ 39 mesuré contre la vraie gateway) |
| Node | ≈ 12 |
| Rust (SIMD) | ≈ 7,5 |

Python (CPython) **interprète** chaque opération : en pur Python, les deux boucles imbriquées font
4 millions de tours interprétés par pas. Avec NumPy, il ne reste qu'une boucle Python sur `j`
(2000 tours) ; à chaque tour, NumPy calcule en C la contribution de `j` sur **tous** les corps `i`
d'un coup. Pour chaque corps, les termes sont ajoutés dans le même ordre que dans le Node : le
résultat est identique, au bit près. La version pure est gardée (`step_pure`) comme référence
lisible et pour la comparaison.

Le prix : une dépendance (NumPy) et une image plus lourde.

## Organisation du code

- `physics.py` : un pas de la simulation, version NumPy (`step`) et version pure (`step_pure`) ;
- `requirements.txt` : NumPy, version fixée ;
- `gateway.py` : client REST (`claim`, `interactions`, `field`, `state`, `release`) ;
- `metrics.py` : métriques Prometheus écrites à la main + serveur `/metrics` ;
- `worker.py` : configuration, boucle du worker, signaux, point d'entrée.
