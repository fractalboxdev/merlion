// @ts-check
// Background art for the site: the merlion in profile, a lion's head facing left over
// a fish's body whose tail curls up behind it, spouting a thin jet of water, drawn as
// a low-poly figure in a 520 × 500 box. The figure is an outline and a few interior
// points, joined by a Delaunay triangulation and kept where the triangles fall inside
// the outline; each facet takes a faint shade from one light, so the planes read
// without a single curve. Deterministic: the same build draws the same figure.

/** @typedef {readonly [number, number]} P */

/** The outline, clockwise from the crown. */
/** @type {P[]} */
const OUTLINE = [
  // the face: forehead, brow, a flat nose, the jaw open wide, the chin
  [188, 46], [184, 62], [164, 74], [150, 86], [126, 98], [106, 106], [98, 120], [102, 132],
  [150, 144], [104, 154], [108, 170], [130, 184], [148, 188],
  // the mane under the jaw, down to the collar; then the fish's chest and belly
  [152, 208], [144, 226], [168, 244], [174, 262], [180, 300], [194, 340], [218, 374], [254, 398], [302, 410], [352, 410],
  // the tail, rising behind, with a forked fin
  [394, 400], [424, 378], [444, 344], [452, 306], [450, 268],
  [490, 236], [460, 242], [428, 204], [428, 258],
  [426, 306], [410, 340], [382, 362], [348, 374],
  // the back, then the mane in angular lobes up to the crown
  [318, 368], [300, 344], [292, 310], [296, 276], [304, 252], [328, 234], [318, 206], [336, 180], [320, 152],
  [336, 120], [310, 98], [306, 64], [276, 50], [244, 26], [216, 36],
];

/** Where the face meets the mane, from the forehead down behind the jaw. */
/** @type {P[]} */
const BROW_LINE = [[202, 54], [192, 90], [182, 122], [180, 154], [176, 186], [170, 220]];

/** The face: the outline from the forehead to the jaw, closed along the brow line. */
/** @type {P[]} */
const FACE = [
  [188, 46], [184, 62], [164, 74], [150, 86], [126, 98], [106, 106], [98, 120], [102, 132],
  [150, 144], [104, 154], [108, 170], [130, 184], [148, 188], [152, 208], ...[...BROW_LINE].reverse(),
];

/** The collar: where the mane ends and the scales begin. */
/** @type {P[]} */
const COLLAR = [[178, 256], [210, 262], [244, 264], [276, 258]];

/** Interior points of the head: where the mane meets the face, and the mane's planes. */
/** @type {P[]} */
const HEAD = [
  ...BROW_LINE,
  [138, 116], [128, 168], [158, 124], [240, 76], [270, 108], [292, 146], [298, 196], [280, 230], [232, 120], [226, 176], [222, 222],
];

/** An even lattice of points over the fish's body below the collar: the scales. */
const scales = (/** @type {P[]} */ ring) => {
  /** @type {P[]} */
  const out = [];
  for (let row = 0, y = 284; y < 404; row++, y += 22) {
    for (let x = 160 + (row % 2) * 13; x < 470; x += 26) {
      const p = /** @type {P} */ ([x, y]);
      if (inside(p, ring) && toEdge(p, ring) > 9) out.push(p);
    }
  }
  return out;
};

/** Splits each outline edge longer than `max` so no triangle spans a concave notch. */
const densify = (/** @type {P[]} */ ring, max = 34) =>
  ring.flatMap((a, i) => {
    const b = ring[(i + 1) % ring.length];
    const n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / max);
    return Array.from({ length: n }, (_, k) => /** @type {P} */ ([a[0] + ((b[0] - a[0]) * k) / n, a[1] + ((b[1] - a[1]) * k) / n]));
  });

/** Whether `p` lies inside the ring (even-odd rule). */
const inside = (/** @type {P} */ p, /** @type {P[]} */ ring) => {
  let hit = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i];
    const [xj, yj] = ring[j];
    if (yi > p[1] !== yj > p[1] && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
};

/** Distance from `p` to the ring's nearest edge. */
const toEdge = (/** @type {P} */ p, /** @type {P[]} */ ring) =>
  Math.min(
    ...ring.map((a, i) => {
      const b = ring[(i + 1) % ring.length];
      const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
      const t = Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)));
      return Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
    }),
  );

/** Bowyer–Watson Delaunay triangulation; returns index triples into `pts`. */
const delaunay = (/** @type {P[]} */ pts) => {
  const all = [...pts, [-1e4, -1e4], [1e4, -1e4], [0, 1e4]];
  const s = pts.length;
  /** @type {[number, number, number][]} */
  let tris = [[s, s + 1, s + 2]];
  const circum = (/** @type {[number, number, number]} */ [a, b, c]) => {
    const [ax, ay] = all[a];
    const [bx, by] = all[b];
    const [cx, cy] = all[c];
    const d = 2 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    const ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d;
    const uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d;
    return { ux, uy, r2: (ax - ux) ** 2 + (ay - uy) ** 2 };
  };
  pts.forEach((p, i) => {
    const bad = tris.filter((t) => {
      const c = circum(t);
      return (p[0] - c.ux) ** 2 + (p[1] - c.uy) ** 2 < c.r2;
    });
    /** @type {Map<string, [number, number]>} */
    const edges = new Map();
    for (const [a, b, c] of bad) {
      for (const [u, v] of [[a, b], [b, c], [c, a]]) {
        const k = u < v ? `${u},${v}` : `${v},${u}`;
        if (edges.has(k)) edges.delete(k);
        else edges.set(k, [u, v]);
      }
    }
    tris = tris.filter((t) => !bad.includes(t));
    for (const [u, v] of edges.values()) tris.push([u, v, i]);
  });
  return tris.filter((t) => t.every((v) => v < s));
};

/** A small deterministic generator (mulberry32). */
const random = (seed = 0x6d65726c) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

// Light from the upper left, a little in front of the page.
const LIGHT = (() => {
  const l = [-0.55, -0.6, 0.58];
  const n = Math.hypot(...l);
  return l.map((v) => v / n);
})();

/** How far a facet whose corners stand at heights `z` turns from the light, 0 to 1. */
const shade = (/** @type {P[]} */ [a, b, c], /** @type {number[]} */ [za, zb, zc]) => {
  const u = [b[0] - a[0], b[1] - a[1], zb - za];
  const v = [c[0] - a[0], c[1] - a[1], zc - za];
  let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
  if (n[2] < 0) n = n.map((x) => -x);
  const len = Math.hypot(...n);
  const lit = (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]) / len;
  return 1 - lit;
};

/** Fill opacity by part: the face a light plane, the mane dark, the scales between. */
const TONE = { face: [0.02, 0.08], mane: [0.1, 0.22], scales: [0.03, 0.14] };

const pt = (/** @type {P} */ p) => `${Math.round(p[0])},${Math.round(p[1])}`;

/** @typedef {{ points: string, shade: number }} Facet */

/** The body: outline and interior points triangulated, kept inside the outline. */
const body = (() => {
  const ring = densify(OUTLINE);
  const pts = [...ring, ...HEAD, ...COLLAR, ...scales(ring)];
  const rand = random();
  const z = pts.map(() => rand() * 34);
  const keep = (/** @type {P} */ p) => inside(p, ring) || toEdge(p, ring) < 0.5;
  return delaunay(pts)
    .filter(([a, b, c]) => {
      const [pa, pb, pc] = [pts[a], pts[b], pts[c]];
      const centroid = /** @type {P} */ ([(pa[0] + pb[0] + pc[0]) / 3, (pa[1] + pb[1] + pc[1]) / 3]);
      const mid = (/** @type {P} */ p, /** @type {P} */ q) => /** @type {P} */ ([(p[0] + q[0]) / 2, (p[1] + q[1]) / 2]);
      return inside(centroid, ring) && keep(mid(pa, pb)) && keep(mid(pb, pc)) && keep(mid(pc, pa));
    })
    .map(([a, b, c]) => {
      const t = [pts[a], pts[b], pts[c]];
      const centroid = /** @type {P} */ ([(t[0][0] + t[1][0] + t[2][0]) / 3, (t[0][1] + t[1][1] + t[2][1]) / 3]);
      const part = inside(centroid, FACE) ? "face" : centroid[1] < 258 ? "mane" : "scales";
      const [base, range] = TONE[part];
      return { points: t.map(pt).join(" "), shade: Math.round((base + range * shade(t, [z[a], z[b], z[c]])) * 100) / 100 };
    });
})();

/** A strip of triangles between two rows of points of equal length, shaded lightly. */
const strip = (/** @type {P[]} */ a, /** @type {P[]} */ b, s = 0.04) =>
  a.slice(1).flatMap((p, i) => [
    { points: [a[i], p, b[i]].map(pt).join(" "), shade: s },
    { points: [p, b[i + 1], b[i]].map(pt).join(" "), shade: s },
  ]);

// The jet: a slender arc from the open jaw, rising a little before it falls.
/** @type {P[]} */ const jetTop = [[104, 138], [80, 128], [56, 127], [36, 136], [21, 154], [11, 180], [6, 212]];
/** @type {P[]} */ const jetLow = [[104, 149], [82, 140], [60, 140], [42, 148], [29, 164], [20, 188], [6, 212]];

// The base: a thin crest of water under the body.
/** @type {P[]} */ const swellTop = [[210, 416], [268, 410], [330, 418], [392, 410], [450, 416], [496, 404]];
/** @type {P[]} */ const swellLow = [[232, 430], [290, 426], [352, 432], [414, 426], [466, 428], [496, 404]];

/** Every facet: its points and its fill opacity. */
/** @type {Facet[]} */
export const facets = [...body, ...strip(jetTop, jetLow, 0.02), ...strip(swellTop, swellLow, 0.03)];

/** The eye: a narrow slit under the brow, the one filled facet. */
export const eye = [[150, 99], [165, 95], [160, 101]].map((p) => p.join(",")).join(" ");
