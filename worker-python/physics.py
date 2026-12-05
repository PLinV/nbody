"""La physique (G = 1) — la même dans tous les workers.

    a_i  = Σ_{j≠i} m_j (r_j − r_i) / (|r_j − r_i|² + eps²)^(3/2)
    a_i += M_g (c_g − r_i) / (|c_g − r_i|² + 1)^(3/2)     pour chaque autre galaxie g (INTERACTIONS=1)
    v_i += a_i·dt   puis   r_i += v_i·dt                  (Euler symplectique : avec le NOUVEAU v)

Résultat arrondi à 5 décimales. Les opérations sont faites dans le même ordre que dans
worker-node/worker.js : les flottants Python et NumPy sont des doubles, comme en JavaScript, donc on
obtient exactement les mêmes nombres que le worker Node.

Deux versions :
- step       : NumPy, celle qu'utilise le worker (≈ 30 ms/pas à 2000 corps) ;
- step_pure  : Python pur, deux boucles imbriquées (≈ 630 ms/pas) ; gardée comme référence lisible
               et pour comparer (les tests vérifient que les deux donnent les mêmes nombres).
"""
import math

import numpy as np


def r5(x):
    """Arrondi à 5 décimales, comme Math.round(x * 1e5) / 1e5 en JavaScript.

    On n'utilise pas round() de Python : il arrondit les demis au pair le plus proche
    (round(0.5) = 0, round(2.5) = 2), alors que Math.round les arrondit vers +∞ (0.5 → 1).
    """
    return math.floor(x * 1e5 + 0.5) / 1e5


def step_pure(dt, eps, state, others=()):
    """Un pas de toute la galaxie, en Python pur.

    state : {"step", "t", "pos", "vel", "mass"}, données plates (pos = [x0, y0, z0, x1, …]).
    others : liste de (com, mass) des AUTRES galaxies (vide si INTERACTIONS=0).
    Le nombre de corps est len(mass) : il peut grandir avec les interactions de l'utilisateur.
    """
    pos, vel, mass = state["pos"], state["vel"], state["mass"]
    n = len(mass)
    e2 = eps * eps
    sqrt = math.sqrt  # variable locale : plus rapide qu'un accès à math.sqrt dans la boucle

    # (x, y, z, m) de chaque corps : la boucle interne lit un tuple au lieu de 4 index dans des listes
    bodies = list(zip(pos[0::3], pos[1::3], pos[2::3], mass))
    new_pos = [0.0] * (3 * n)
    new_vel = [0.0] * (3 * n)

    for i in range(n):
        xi, yi, zi, _ = bodies[i]
        ax = ay = az = 0.0
        # j = 0..i-1 puis j = i+1..n-1 : même ordre de sommation que le Node, sans le corps i
        for xj, yj, zj, mj in bodies[:i] + bodies[i + 1:]:
            dx = xj - xi
            dy = yj - yi
            dz = zj - zi
            d2 = dx * dx + dy * dy + dz * dz + e2
            f = mj / (d2 * sqrt(d2))
            ax += f * dx
            ay += f * dy
            az += f * dz
        for com, gm in others:
            dx = com[0] - xi
            dy = com[1] - yi
            dz = com[2] - zi
            d2 = dx * dx + dy * dy + dz * dz + 1
            f = gm / (d2 * sqrt(d2))
            ax += f * dx
            ay += f * dy
            az += f * dz
        vx = vel[3 * i] + ax * dt
        vy = vel[3 * i + 1] + ay * dt
        vz = vel[3 * i + 2] + az * dt
        new_vel[3 * i] = r5(vx)
        new_vel[3 * i + 1] = r5(vy)
        new_vel[3 * i + 2] = r5(vz)
        new_pos[3 * i] = r5(xi + vx * dt)
        new_pos[3 * i + 1] = r5(yi + vy * dt)
        new_pos[3 * i + 2] = r5(zi + vz * dt)

    return {
        "step": state["step"] + 1,
        "t": r5(state["t"] + dt),
        "pos": new_pos,
        "vel": new_vel,
        "mass": mass,
    }


def step(dt, eps, state, others=()):
    """Un pas de toute la galaxie, avec NumPy. Même entrée, même sortie que step_pure.

    Idée (la même que le SIMD du worker Rust) : la boucle Python ne tourne plus que sur j (n tours) ;
    pour chaque j, NumPy calcule en C la contribution du corps j sur TOUS les corps i d'un coup.
    Pour chaque corps i, les termes sont donc toujours ajoutés dans l'ordre j = 0, 1, 2…, comme en
    Node : le résultat est identique. Le terme j == i est remplacé par 0 (ajouter 0 ne change rien).
    """
    p = np.asarray(state["pos"], dtype=np.float64).reshape(-1, 3)
    v = np.asarray(state["vel"], dtype=np.float64).reshape(-1, 3)
    m = np.asarray(state["mass"], dtype=np.float64)
    n = len(m)
    x, y, z = p[:, 0].copy(), p[:, 1].copy(), p[:, 2].copy()
    e2 = eps * eps

    ax, ay, az = np.zeros(n), np.zeros(n), np.zeros(n)
    # tableaux de travail réutilisés à chaque tour (out=…) : pas d'allocation dans la boucle
    dx, dy, dz, d2, f, tmp = (np.empty(n) for _ in range(6))
    for j in range(n):
        np.subtract(x[j], x, out=dx)          # dx = x_j − x_i, pour tous les i d'un coup
        np.subtract(y[j], y, out=dy)
        np.subtract(z[j], z, out=dz)
        np.multiply(dx, dx, out=d2)           # d2 = ((dx² + dy²) + dz²) + e2 : même ordre qu'en JS
        np.multiply(dy, dy, out=tmp)
        d2 += tmp
        np.multiply(dz, dz, out=tmp)
        d2 += tmp
        d2 += e2
        np.sqrt(d2, out=tmp)                  # f = m_j / (d2 · √d2)
        tmp *= d2
        np.divide(m[j], tmp, out=f)
        f[j] = 0.0                            # un corps ne s'attire pas lui-même
        np.multiply(f, dx, out=tmp)
        ax += tmp
        np.multiply(f, dy, out=tmp)
        ay += tmp
        np.multiply(f, dz, out=tmp)
        az += tmp

    for com, gm in others:                    # les autres galaxies (INTERACTIONS=1)
        gx = com[0] - x
        gy = com[1] - y
        gz = com[2] - z
        g2 = gx * gx + gy * gy + gz * gz + 1
        gf = gm / (g2 * np.sqrt(g2))
        ax += gf * gx
        ay += gf * gy
        az += gf * gz

    vx = v[:, 0] + ax * dt
    vy = v[:, 1] + ay * dt
    vz = v[:, 2] + az * dt
    new_vel = np.stack([_r5(vx), _r5(vy), _r5(vz)], axis=1).ravel()
    new_pos = np.stack([_r5(x + vx * dt), _r5(y + vy * dt), _r5(z + vz * dt)], axis=1).ravel()
    return {
        "step": state["step"] + 1,
        "t": r5(state["t"] + dt),
        "pos": new_pos.tolist(),               # retour en listes Python : sérialisables en JSON
        "vel": new_vel.tolist(),
        "mass": state["mass"],
    }


def _r5(a):
    """r5 sur un tableau NumPy entier."""
    return np.floor(a * 1e5 + 0.5) / 1e5
