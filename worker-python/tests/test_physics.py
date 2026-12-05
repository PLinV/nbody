"""La physique : mêmes résultats que le worker Node fourni, et arrondi identique à Math.round."""
import json
import os
import unittest

from physics import r5, step, step_pure

FIXTURE = os.path.join(os.path.dirname(__file__), "fixtures", "node_reference.json")


class MemeResultatQueNode(unittest.TestCase):
    """Même galaxie (même graine), mêmes pas : positions et vitesses = celles du worker Node, à 1e-3 près.

    La référence (fixtures/node_reference.json) est calculée en exécutant la fonction `step` de
    worker-node/worker.js elle-même (voir worker-rust/tests/gen_fixture.mjs, qui la génère)."""

    def test_memes_positions_que_le_worker_node(self):
        with open(FIXTURE) as f:
            cases = json.load(f)
        self.assertTrue(cases)
        for version, fn in (("numpy", step), ("pure", step_pure)):
            for c in cases:
                with self.subTest(version=version, cas=c["name"]):
                    self.compare(fn, c, version)

    def compare(self, fn, c, version):
        others = [(o["com"], o["mass"]) for o in c["others"]]
        s = c["initial"]
        for _ in range(c["steps"]):
            s = fn(c["dt"], c["eps"], s, others)
        exp = c["final"]
        self.assertEqual(s["step"], exp["step"])
        self.assertEqual(len(s["pos"]), len(exp["pos"]))
        max_pos = max(abs(a - b) for a, b in zip(s["pos"], exp["pos"]))
        max_vel = max(abs(a - b) for a, b in zip(s["vel"], exp["vel"]))
        print(f"\n  {version}, {c['name']} : écart max pos = {max_pos:g}, vel = {max_vel:g}")
        self.assertLessEqual(max_pos, 1e-3)
        self.assertLessEqual(max_vel, 1e-3)
        self.assertAlmostEqual(s["t"], exp["t"], places=9)


class NumpyEgalPure(unittest.TestCase):
    """La version NumPy donne exactement (au bit près) les mêmes nombres que la version pure,
    y compris quand des corps ont des masses et des positions variées et que d'autres galaxies attirent."""

    def test_meme_resultat_au_bit_pres(self):
        n = 37
        pos = [((k * 7919) % 1000) / 100 - 5 for k in range(3 * n)]
        vel = [((k * 104729) % 200) / 1000 - 0.1 for k in range(3 * n)]
        mass = [0.001 + (k % 7) * 0.01 for k in range(n)]
        s = {"step": 0, "t": 0, "pos": pos, "vel": vel, "mass": mass}
        others = [([12, 0, 0], 15.0), ([0, -12, 0.5], 30.0)]
        a, b = s, s
        for _ in range(5):
            a = step_pure(0.03, 0.2, a, others)
            b = step(0.03, 0.2, b, others)
        self.assertEqual(a["pos"], b["pos"])
        self.assertEqual(a["vel"], b["vel"])
        self.assertEqual(a["t"], b["t"])

    def test_sortie_serialisable_en_json(self):
        s = {"step": 0, "t": 0, "pos": [0, 0, 0, 1, 0, 0], "vel": [0] * 6, "mass": [1, 1]}
        out = step(0.03, 0.2, s, [])
        json.dumps(out)  # pas de types NumPy dans la sortie
        self.assertIsInstance(out["pos"][0], float)
        self.assertIsInstance(out["t"], float)


class Arrondi(unittest.TestCase):
    def test_r5_comme_math_round(self):
        self.assertEqual(r5(1.234564), 1.23456)
        self.assertEqual(r5(1.234566), 1.23457)
        # demi : Math.round(0.5) = 1 et Math.round(-0.5) = -0, alors que round() de Python donne 0 et -0
        self.assertEqual(r5(0.000005), 0.00001)
        self.assertEqual(r5(-0.000005), 0.0)


class Physique(unittest.TestCase):
    def test_deux_corps_s_attirent(self):
        s = {"step": 0, "t": 0, "pos": [-1, 0, 0, 1, 0, 0], "vel": [0] * 6, "mass": [1, 1]}
        s2 = step(0.01, 0.0, s, [])
        self.assertEqual(s2["step"], 1)
        # a = 1/4 → v = 0.0025, x = -1 + 0.0025 × 0.01
        self.assertEqual(s2["vel"][0], 0.0025)
        self.assertEqual(s2["vel"][3], -0.0025)
        self.assertEqual(s2["pos"][0], r5(-1 + 0.0025 * 0.01))

    def test_une_autre_galaxie_attire(self):
        s = {"step": 3, "t": 0.09, "pos": [0, 0, 0], "vel": [0, 0, 0], "mass": [1]}
        s2 = step(0.03, 0.2, s, [([10, 0, 0], 100)])
        self.assertGreater(s2["vel"][0], 0)
        self.assertEqual(s2["vel"][1], 0)
        self.assertEqual(s2["t"], 0.12)


if __name__ == "__main__":
    unittest.main()
