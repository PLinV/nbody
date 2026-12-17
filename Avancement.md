# Ce fichier décrit mon avancement séance par séance

## 1er cours

- Mise en place du projet sur ma machine
- lecture de tout le sujet et assimilation 
- test du site en local 
- compréhension de tout les modules et toute les communiquations entre service. 
- lecture de doc générale notament sur locust pour choix des outils 
- faire une liste d'issue  

## 2éme cours 

- je fais le deuxiéme worker avec RUST car j'ai envie de voire si c'est vraiment plus performant (IA)
- je test le worker et je regarde la différence de performance: 

### Performances (2000 corps, 1 cœur, sans STEP_DELAY_MS)

| Worker | ms/pas |
|--------|--------|
| Node | ≈ 12,4 |
| Rust (boucle simple) | ≈ 12,0 |
| Rust (SIMD, 4 corps à la fois) | ≈ 7,5 |

le probléme de performance vient du faite que à chaque boucle on doit faire une division et une racine ce qui prend du temps, RUST ne change pas grand chose à ça.  

Avec la version SIMD qu'on peut faire avec RUST et non Node, on peut calculer 4 corps en même temps, en gardant l'odre de calcule. Le compilateur peut alors utiliser les instructions vectorielles du processeur, qui font plusieurs divisions et racines en une seule fois. Le pas prend environ 1,6 fois moins de temps car on calcule plus de corps en même temps. 

### Comment le SIMD calcule (4 corps à la fois, ordre des additions gardé)

| Étape | corps 0 | corps 1 | corps 2 | corps 3 | |
|-------|---------|---------|---------|---------|---|
| j = 5 | ax0 += terme(0,5) | ax1 += terme(1,5) | ax2 += terme(2,5) | ax3 += terme(3,5) | 1 instruction |
| j = 6 | ax0 += terme(0,6) | ax1 += terme(1,6) | ax2 += terme(2,6) | ax3 += terme(3,6) | 1 instruction |
| ...     | ...       | ...       | ...       | ...       | |

* en largeur (4 corps) : en même temps
* en longueur (les termes j d'un même corps) : un par un, dans le même ordre que Node -> même résultat

- on passe maintenant au docker 

```
pverriere@paulylap:~/Documents/polytechM/s7/kube/project/nbody-main$ curl -si localhost:3000/api/health
HTTP/1.1 503 Service Unavailable
X-Powered-By: Express
Content-Type: application/json; charset=utf-8
Content-Length: 56
ETag: W/"38-3RL5x6sLZ1/MSMxXS3/u352Zi74"
Date: Thu, 03 Dec 2026 08:23:30 GMT
Connection: keep-alive
Keep-Alive: timeout=5

{"status":"degraded","store":false,"pod":"06781db1ffff"}
```

on a bien ce qu'on veut il n'arrive pas à joindre les services d'où l'erreur 503, tourne donc en degraded

| Image | Taille |
|-------|--------|
| worker-node | 239 Mo |
| worker-rust | 47 Mo |

- worker-node : le code (`worker.js`) ne pèse que quelques Ko, mais l'image doit contenir tout Node.js (l'interpréteur) pour l'exécuter.
- worker-rust : image de base distroless (≈ 43 Mo : glibc, certificats) + le binaire compilé (≈ 3 Mo) ; le compilateur Rust (2,37 Go) reste dans l'étape de build grâce au multi-étapes.

## 3éme cours 

- un `Dockerfile` et un `.dockerignore` par service : store, gateway, front, worker-node, worker-rust
- un `compose.yaml` à la racine qui lance les 5 services ensemble
- tous les conteneurs tournent **sans root** (`node`, `nginx`, `nonroot`)
- le store garde ses données dans un volume nommé (`store-data` sur `/data`)
- les services se parlent par leur nom (`http://store:4000`, `http://gateway:3000`)
- healthchecks : store (`/health`) et front (`/healthz`) en `healthy`
- healthcheck de la gateway et ordre de démarrage selon la santé des services.

## worker python

- worker python écrit (sans dépendance), avec ses tests : python3 -m unittest -v
- même résultat que node (écart 0), interactions ok, rend sa galaxie au SIGTERM
- Dockerfile : python:3.13-slim, utilisateur créé avec useradd
- ajouté au compose : les 3 langages tournent en même temps
- python est très lent : environ 640 ms par pas pour 2000 corps (node 12 ms, rust 7,5 ms), car python interprète chaque opération de la boucle
- passage à numpy (donc maintenant il y a une dépandance): il ne reste qu'une boucle python sur j, et numpy calcule en C la contribution de j sur tous les corps d'un coup -> environ 31 ms par pas (20 fois plus rapide), avec toujours le même résultat que node
- le prix : une dépendance (requirements.txt, pip install dans le Dockerfile) et une image plus lourde (278 Mo au lieu de 176 Mo)

## cluster (k3s)

- images publiées sur ghcr.io (`ghcr.io/plinv/nbody-<service>:1.0.0`), rendues publiques pour que le cluster les télécharge sans identifiants 
- un namespace à part, `nbody`
- un fichier par composant dans `k8s/` 
- problème : PVC bloqué en `Pending`, le provisioner de k3s n'arrivait plus à joindre l'API (`10.43.0.1:443 i/o timeout`) -> réglé en redémarrant k3s
- tests : on tue le pod du store -> un nouveau pod revient avec les mêmes données ; on tue un worker -> il est recréé tout de suite avec un autre nom ; `kubectl scale` pour ajouter un worker rust
- le site marche avec `kubectl port-forward svc/front 8080:8080` (front -> gateway -> store)
- reste : Ingress, kustomization (déploiement en une commande), probes, resources


## 4éme cours ou 5éme j'ai perdu le compte : 

- ingress : redirection des routes (sympa), `/api` part vers la gateway et `/` vers le front, tout passe par Traefik (fourni avec k3s) sur `http://localhost/`, plus besoin de port-forward
- les 2 gateways se partagent bien les requêtes (le champ `pod` de `/api/health` change)
- kustomization : tout se déploie avec `kubectl apply -k k8s/`, testé dans un namespace vide -> tout est prêt en 7s
- probes : readiness (prêt à recevoir du trafic ? sinon on le sort du service) et liveness (encore vivant ? sinon on le redémarre)
  - store `/health`, gateway `/api/health`, front `/healthz` en readiness ; `tcpSocket` en liveness
  - mémoire selon le langage : rust 16Mi/64Mi, node 64Mi/256Mi, python 96Mi/256Mi

mesures avec `kubectl top pods`, 3 galaxies de 2000 corps (une par worker) :

| pod | repos | rythme normal (40 ms) | sans pause |
|-----|-------|-----------------------|------------|
| front | 1m / 12Mi | 1m / 12Mi | 1m / 12Mi |
| gateway (×2) | 15-20m / 25Mi | 150m et 400m / 36Mi | 145m et 450m / 38Mi |
| store | 36m / 17Mi | 445m / 29Mi | 491m / 29Mi |
| worker-node | 2m / 16Mi | 200m / 28Mi | 236m / 28Mi |
| worker-python | 2m / 20Mi | 330m / 22Mi | 367m / 23Mi |
| worker-rust | 2m / 1Mi | 108m / 1Mi | 139m / 1Mi |

- même sans pause les workers ne montent pas à 1 cœur. c'est le store le goulot : il est bloqué à 491m pour une limite de 500m, le noyau l'a freiné dans 52 % des périodes.
- donc ajouter des workers sert à rien tant que le store est bridé
- autre problème : le store ignore SIGTERM, il reste `Terminating` 30 s jusqu'à ce que kubernetes le tue de force (et il continue à répondre pendant ce temps), du coup chaque mise à jour du store coupe 30 s de plus
- worker tué en plein calcul : supprimé en 1,2 s, il rend sa galaxie au pas 6711 et le nouveau pod la reprend au pas 6711, aucun pas perdu
- après la coupure du store les galaxies sont toujours là (PVC) et tout repart tout seul
- j'ai modifier le server.js pour gérer le SIGTERM
## comparaison des langages

- mêmes galaxies (graine 42, 2000 corps), `STEP_DELAY_MS=0`, `kubectl scale` par langage, 60 s de mesure

| config | pas/s par galaxie | ms/pas (calcul) | CPU par worker | mémoire |
|--------|-------------------|-----------------|----------------|---------|
| node ×1 | 29 | 11,7 | 477m | 28Mi |
| rust ×1 | 41 | 7,6 | 336m | 1Mi |
| python ×1 | 21 | 27,8 | 648m | 23Mi |
| node ×3 | 24 | 12,8 | 420m | 28Mi |
| rust ×3 | 25 à 28 | 10 | 255m | 1Mi |
| python ×3 | 14 | 36,9 | 565m | 23Mi |
| 3 de chaque (9 galaxies) | node 11 / rust 13 / python 8 | 18,5 / 11,7 / 34,7 | 240m / 145m / 380m | |

- calcul : rust le plus rapide, puis node, puis python (numpy)
- mais un pas c'est surtout l'envoi de l'état à la gateway -> store : rust ×1 = 24 ms par pas dont 7,6 de calcul
- node ×3 et rust ×3 sont plus proches qu'en 1 contre 1 : seul, chaque worker a le store et la gateway pour lui, donc la différence de calcul se voit (41 vs 29 pas/s). à 3, ils attendent tous le même store qui écrit une requête à la fois, cette attente est la même pour les deux langages et devient la plus grosse partie du pas (≈ 40 ms), donc les 3 ms de calcul d'écart ne pèsent presque plus
- avec 9 workers : store à 1215m et gateways à ~760m, c'est eux le goulot, pas les workers
- mémoire : rust 1Mi, python 23Mi, node 28Mi
- on ne peut pas scale le store : son verrou `serial` est en mémoire (un seul processus) et ses données sont sur un disque RWO -> 2 stores = 2 workers sur la même galaxie, écritures écrasées
- amélioration possible : remplacer le store par une vraie db (Redis ou PostgreSQL) qui gère les verrous et la réplication elle-même -> plus de goulot sur un seul pod, meilleures performances quand on ajoute des workers (mais il faut changer le code de la gateway)

## monitoring

- kube-prometheus-stack dans un namespace `monitoring` : prometheus, grafana, operator, kube-state-metrics, node-exporter
- prometheus va lire les `/metrics` toutes les 15 s, garde l'historique, répond en JSON (`/api/v1/query`) ; grafana interroge prometheus et dessine
- `podmonitor.yaml` : prometheus lit la gateway (port `gateway`) et les 3 workers (port `metrics`) -> 5 cibles up. pas le store ni le front : ils n'ont pas de `/metrics`
- dashboard grafana `nbody` (exporté dans `monitoring/dashboard-nbody.json`) : galaxies en cours / en attente, pas/s par langage, réplicas, CPU par pod
- avec Charge ×5 : 3 en cours, 2 en attente, store le plus chargé en CPU puis python et les gateways, rust en bas

## autoscaling des workers

- `hpa-workers.yaml` : un HPA par langage, min 1 (jamais 0), max 3, sur le CPU en % de la request (500m)
- max 3 par langage = 9 workers : au-delà le store est le goulot (mesuré : 95 pas/s avec 9 workers), des workers en plus ne feraient qu'attendre
- cible différente par langage, juste en dessous du CPU d'un worker qui calcule (avec la pause de 40 ms) : rust 18 % (calcule à ~22 %), node 35 % (~40 %), python 55 % (~66 %). avec 15 % partout, node et python montaient direct au max même sans galaxie en attente
- `replicas:` enlevé des 3 workers, sinon chaque `apply -k` remet 1 par-dessus la décision de l'HPA

test avec 15 galaxies (3 × Charge ×5) :

- J'ai remarqué que la montée est rapide : 1 -> 3 en 30 s, par paliers de +1. chaque nouveau worker prend une galaxie en attente, donc la moyenne CPU reste au-dessus de la cible et l'HPA continue
- J'ai remarqué que la descente est lente : 5 min après la fin des dernières galaxies. c'est voulu : l'HPA attend 5 min de calme (fenêtre de stabilisation) avant d'enlever des pods, pour ne pas faire le yoyo si une nouvelle charge arrive
- les langages redescendent l'un après l'autre (node, puis python, puis rust) : chacun attend 5 min après SA dernière galaxie, et ils ne finissent pas en même temps
- le store qui n'est pas 'scalable' pose probléme, on aurait pu mettre plus de réplicas de worker mais le store saturerait

## hpa gateway + locust

- `load/locustfile.py` : des navigateurs qui relisent `/api/universe` en boucle avec 120 ms de pause comme le front, compte quelle gateway répond (champ `pod` à la fin de la réponse) par tranche de 10 s, résumé JSON à la fin
- `hpa-gateway.yaml` : min 1, max 5, cible 300 % de la request (250m). `replicas` enlevé de `gateway.yaml`
- pourquoi 300 % : même sans navigateur, les 3 galaxies en calcul suffisent à mettre une gateway à ~190 % (les workers écrivent chaque pas). à 100 % l'hpa montait avant même locust
- 50 navigateurs suffisent à saturer une gateway (locust lui-même ne prend que ~9 % de CPU)
- mêmes conditions pour A et B : onglets du front fermés, 3 galaxies identiques (graine 42), 50 navigateurs, 5 min. résultats dans `load/resultats/`

| | A : 1 gateway | B : hpa |
|---|---|---|
| requêtes | 25 814 | 30 429 |
| débit | 86 req/s | 104 req/s |
| p50 / p95 | 460 / 510 ms | 355 / 390 ms |
| erreurs | 0 | 0 |
| gateways | 1 (bloquée à 1000m) | 2 (~750m chacune) |
| store | ~990m | ~1280m |

- montée : ~45 s (le CPU est une moyenne sur 1 min, puis un cycle hpa de 15 s, puis le pod qui démarre)
- descente : ~5 min 25 après l'arrêt de locust (fenêtre de stabilisation de 5 min)
- on remarque que l'utilisateur gagne ~20 % de débit et ~100 ms par lecture
- on remarque que l'hpa s'arrête à 2 alors que le max est 5 : les 2 gateways restent pile à la cible car elles attendent le store, qui est au max (~1280m, un seul thread node). une 3e gateway n'aiderait pas
- la gateway peut monter car elle ne garde rien, le store non (verrou en mémoire, disque RWO) -> c'est lui qui fixe le plafond, comme pour les workers
- défauts du CPU : il faut régler la cible au-dessus de la charge des workers, et pendant 5 min on garde 2 gateways pour rien
- différence entre A et B : pas la même répartition des workers (A : 1 de chaque, B : 1 rust + 2 python)
