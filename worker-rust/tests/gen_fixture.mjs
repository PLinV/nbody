// Génère tests/fixtures/node_reference.json : la RÉFÉRENCE calculée par le worker Node fourni.
//
// On ne réécrit pas la physique : on extrait les fonctions `r5` et `step` du fichier
// ../../worker-node/worker.js lui-même, et on les exécute sur une galaxie fixée par une graine.
// Le test Rust (tests/same_as_node.rs) rejoue les mêmes pas et compare à 1e-3 près.
//
//   node tests/gen_fixture.mjs        (depuis worker-rust/, à relancer si worker.js change)
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const src = readFileSync(join(here, "../../worker-node/worker.js"), "utf8");
const r5Src = src.match(/^const r5 = .*$/m)[0];
const stepSrc = src.slice(src.indexOf("function step("), src.indexOf("\n}\n", src.indexOf("function step(")) + 2);
const step = new Function(`${r5Src}\n${stepSrc}\nreturn step;`)();
const r5 = (x) => Math.round(x * 1e5) / 1e5;

// même générateur que la gateway : même graine, même galaxie
function mulberry32(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// une petite galaxie en disque (masse centrale + corps en orbite), déterministe
function makeGalaxy(seed, n) {
  const rnd = mulberry32(seed);
  const pos = [0, 0, 0], vel = [0, 0, 0], mass = [10];
  for (let i = 1; i < n; i++) {
    const r = 0.5 + 3 * rnd(), a = 2 * Math.PI * rnd(), z = (rnd() - 0.5) * 0.2;
    const v = Math.sqrt(10 / r);
    pos.push(r5(r * Math.cos(a)), r5(r * Math.sin(a)), r5(z));
    vel.push(r5(-v * Math.sin(a)), r5(v * Math.cos(a)), 0);
    mass.push(r5(0.001 + 0.01 * rnd()));
  }
  return { step: 0, t: 0, pos, vel, mass };
}

function run(c) {
  let s = makeGalaxy(c.seed, c.n);
  const initial = structuredClone(s);
  for (let k = 0; k < c.steps; k++) s = step({ dt: c.dt, eps: c.eps }, s, c.others);
  return { ...c, initial, final: s };
}

const cases = [
  { name: "disque seul", seed: 42, n: 300, steps: 50, dt: 0.03, eps: 0.2, others: [] },
  {
    name: "INTERACTIONS=1 (deux autres galaxies)", seed: 7, n: 200, steps: 50, dt: 0.03, eps: 0.2,
    others: [{ id: "a", com: [12, 0, 0], mass: 15 }, { id: "b", com: [0, -12, 0.5], mass: 30 }],
  },
];

mkdirSync(join(here, "fixtures"), { recursive: true });
writeFileSync(join(here, "fixtures/node_reference.json"), JSON.stringify(cases.map(run)));
console.log(`fixtures/node_reference.json : ${cases.length} cas`);
