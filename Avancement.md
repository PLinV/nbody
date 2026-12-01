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
| …     | …       | …       | …       | …       | |

- en largeur (4 corps) : en même temps
- en longueur (les termes j d'un même corps) : un par un, dans le même ordre que Node → même résultat
