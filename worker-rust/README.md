# worker-rust

Worker nbody en Rust : **même contrat** que `worker-node/worker.js` (routes, variables, physique,
arrondis, métriques, arrêt propre). Son champ `lang` vaut `"rust"`.

## Lancer

```sh
cargo build --release
GATEWAY_URL=http://localhost:3000 ./target/release/worker
# plusieurs workers sur la même machine :
WORKER_NAME=rust-1 METRICS_PORT=9201 GATEWAY_URL=http://localhost:3000 ./target/release/worker
```

Variables (mêmes noms et défauts que le worker Node) : `GATEWAY_URL`, `POLL_MS` (1000),
`STEP_DELAY_MS` (40), `INTERACTIONS` (`1`/`true`/`oui`), `WORKER_NAME` (défaut : `$HOSTNAME`, le nom
du pod dans Kubernetes), `METRICS_PORT` (9100). Métriques sur `GET /metrics`.

Arrêt : SIGTERM (ou Ctrl-C) → le pas en cours est fini, la galaxie est rendue (`release`), le
processus quitte avec le code 0.

## Tests

```sh
cargo test
```

| Fichier                  | Ce qu'il vérifie |
|--------------------------|------------------|
| `tests/same_as_node.rs`  | même galaxie (même graine), 50 pas : positions et vitesses identiques à celles du worker Node à 1e-3 près, avec et sans `INTERACTIONS` |
| `tests/protocol.rs`      | contre une fausse gateway : interactions appliquées (le nombre de corps augmente du bon nombre, `mass` jointe au PUT suivant), arrêt propre (le pas est fini puis `release`), galaxie perdue (409) abandonnée |
| `src/*.rs` (`#[cfg(test)]`) | arrondi identique à `Math.round`, calcul par blocs = boucle simple (bit à bit), format des métriques, encodage d'URL |

La référence Node (`tests/fixtures/node_reference.json`) est produite en exécutant la fonction
`step` **extraite de `worker-node/worker.js`** ; à régénérer si ce fichier change :

```sh
node tests/gen_fixture.mjs
```

Ce que les tests ne vérifient **pas** : le comportement contre la vraie gateway (à faire à la main,
les trois langages en même temps), la reprise d'une galaxie après expiration du bail, les
performances.

## Performances

```sh
cargo test --release --test bench -- --ignored --nocapture
```

Mesuré en local (2000 corps, un seul cœur, sans `STEP_DELAY_MS`) :

| Version | ms/pas |
|---------|--------|
| Node (V8) | ≈ 12,4 |
| Rust, boucle simple (copie directe du Node) | ≈ 12,0 |
| Rust, 4 corps `i` à la fois (vectorisé, SIMD) | ≈ 7,5 |

Une traduction directe n'est **pas** plus rapide que Node : le JIT de V8 produit à peu près le même
code machine, et le coût est dominé par la division et la racine carrée. Le gain vient de
`self_gravity` (`src/physics.rs`), qui calcule 4 corps `i` à la fois : le compilateur en fait des
instructions vectorielles. Le choix « sans branche » (`if j == i { 0.0 } else { f }` **après** la
division) est indispensable ; avec un `if` autour de la division, la boucle n'est pas vectorisée.
Pour chaque corps, les termes sont ajoutés dans le même ordre que dans le Node : le résultat est
**identique** (écart 0 dans `same_as_node`).

## Organisation du code

- `src/physics.rs` : un pas de la simulation (même ordre des opérations que le Node) ;
- `src/gateway.rs` : client REST (`claim`, `interactions`, `field`, `state`, `release`) ;
- `src/worker.rs` : la boucle du worker ;
- `src/metrics.rs` : métriques Prometheus écrites à la main + serveur `/metrics` ;
- `src/config.rs` : variables d'environnement ;
- `src/main.rs` : signaux, lancement.
