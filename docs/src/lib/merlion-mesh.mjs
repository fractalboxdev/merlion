// @ts-check
// Background art for the landing page: a merlion, a lion's head on a fish's body,
// spouting water to the left over a wave base, drawn as an abstract wireframe of
// triangles in a 520 × 500 box. Every shape is a triangle's three points.

/** @typedef {readonly [number, number]} P */

/** @param {P[]} ps */
const tri = (...ps) => ps.map((p) => p.join(",")).join(" ");

/** A fan of triangles from a centre to each edge of a closed rim. @param {P} c @param {P[]} rim */
const fan = (c, rim) => rim.map((p, i) => tri(p, rim[(i + 1) % rim.length], c));

/** A strip of triangles between two rows of points of equal length. @param {P[]} a @param {P[]} b */
const strip = (a, b) => a.slice(1).flatMap((p, i) => [tri(a[i], p, b[i]), tri(p, b[i + 1], b[i])]);

// The head: a ring of facets inside the mane's rim, spikes on the mane's crown and back,
// and the mouth open to the left.
/** @type {P} */ const face = [196, 170];
/** @type {P[]} */
const rim = [
  [128, 150], [146, 118], [176, 100], [214, 94], [250, 108], [274, 140], [280, 178],
  [266, 214], [232, 240], [192, 246], [160, 232], [140, 210], [122, 196], [118, 176],
];
/** @type {P[]} */ const inner = [[160, 140], [212, 122], [248, 152], [244, 206], [196, 222], [150, 206], [138, 176]];
const head = inner.flatMap((p, k) => {
  const [a, b, c] = [rim[2 * k], rim[2 * k + 1], rim[(2 * k + 2) % rim.length]];
  const next = inner[(k + 1) % inner.length];
  return [tri(a, b, p), tri(b, c, p), tri(c, next, p), tri(p, next, face)];
});
/** A spike out from the face between two rim points. @param {P} a @param {P} b @returns {string} */
const spike = (a, b) => {
  const [mx, my] = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const d = Math.hypot(mx - face[0], my - face[1]);
  /** @type {P} */ const tip = [Math.round(mx + ((mx - face[0]) / d) * 26), Math.round(my + ((my - face[1]) / d) * 26)];
  return tri(a, tip, b);
};
const mane = rim.slice(1, 9).map((p, i) => spike(p, rim[i + 2]));
const muzzle = [tri([118, 176], [96, 172], [122, 186]), tri([122, 196], [100, 204], [122, 186])];

// Water from the mouth, arcing down to the left.
/** @type {P[]} */ const jetTop = [[100, 186], [76, 170], [52, 166], [30, 176], [14, 200], [6, 236], [6, 272]];
/** @type {P[]} */ const jetLow = [[100, 192], [78, 180], [56, 177], [37, 186], [24, 206], [17, 238], [18, 272]];
const drops = [tri([4, 290], [12, 290], [8, 302]), tri([14, 312], [20, 312], [17, 322])];

// The body: a scaled fan from the neck down to the base.
/** @type {P} */ const belly = [262, 318];
/** @type {P[]} */
const body = [
  [266, 214], [300, 250], [322, 300], [334, 352], [338, 396], [290, 396], [236, 396],
  [212, 352], [204, 300], [212, 262], [232, 240],
];
const fin = [tri([226, 318], [184, 330], [214, 344]), tri([226, 318], [214, 344], [240, 340])];

// The tail curls up behind and fans out at the top.
/** @type {P[]} */ const tailOut = [[338, 396], [380, 382], [414, 352], [432, 310], [434, 266], [424, 232]];
/** @type {P[]} */ const tailIn = [[334, 360], [368, 350], [392, 324], [404, 292], [404, 262], [398, 238]];
/** @type {P} */ const fluke = [412, 228];
/** @type {P[]} */ const flukeRim = [[424, 232], [462, 210], [446, 182], [414, 188], [384, 196], [398, 238]];
const tail = [...strip(tailOut, tailIn), ...flukeRim.slice(0, -1).map((p, i) => tri(p, flukeRim[i + 1], fluke))];

// The wave base: crests over a band.
/** @type {P[]} */ const crest = [[170, 396], [222, 396], [274, 396], [326, 396], [378, 396], [430, 396], [482, 396]];
/** @type {P[]} */ const band = [[150, 470], [202, 470], [254, 470], [306, 470], [358, 470], [410, 470], [462, 470]];
const waves = [
  ...strip(crest, band),
  ...crest.slice(0, -1).map((p, i) => tri(p, [p[0] + 26, 376], crest[i + 1])),
];

/** Every outlined triangle. */
export const polygons = [...head, ...mane, ...muzzle, ...strip(jetTop, jetLow), ...drops, ...fan(belly, body), ...fin, ...tail, ...waves];

/** The eye, the one filled triangle. */
export const eye = tri([168, 150], [186, 143], [182, 157]);
