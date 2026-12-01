// Pure logic of the chart interaction module (specs/chart-interaction.md): the scale read
// from the chart root, the nearest-key search, the brush's conversion to data units and
// linked matching. No DOM, so it runs under `node --test`.

const TYPES = ["band", "linear", "log", "time"];
const LINEAR = /^-?\d+(\.\d+)?([eE][-+]?\d+)?$/;
const TIME = /^\d{4}(-\d\d(-\d\d(T\d\d:\d\d(:\d\d)?Z)?)?)?$/;

/**
 * A value as written, read as its position on an axis of `type`: a number, log10 of a number
 * above zero on a log axis, or a UTC instant in ms; NaN otherwise.
 */
export const valueOf = (text, type) =>
  type === "time"
    ? TIME.test(text) ? Date.parse(text) : NaN
    : type !== "band" && LINEAR.test(text) ? (type === "log" ? (+text > 0 ? Math.log10(text) : NaN) : +text) : NaN;

/** `n` space-separated finite numbers, or null. */
const nums = (s, n) => {
  const a = String(s ?? "").split(" ").map((v) => (LINEAR.test(v) ? +v : NaN));
  return a.length === n && a.every(Number.isFinite) ? a : null;
};

/**
 * The chart's scale from its root attributes (specs/chart.md#svg): plot box `p`, axis types
 * `x` and `y`, and the `x` domain `d` when `x` is continuous and the domain is valid, read by
 * `valueOf`, so in decades on a log axis. Null when the plot box or the axis types are missing
 * or malformed.
 */
export const scaleOf = (plot, axes, domain) => {
  const p = nums(plot, 4);
  const [x, y, extra] = String(axes ?? "").split(" ");
  if (!p || !(p[2] > 0 && p[3] > 0) || extra !== undefined || !TYPES.includes(x) || !TYPES.includes(y)) return null;
  const d = x === "band" ? [] : String(domain ?? "").split(" ").map((v) => valueOf(v, x));
  return { p, x, y, d: d.length === 2 && d[0] < d[1] ? d : null };
};

/** The type of the index axis: `y` when it is a band, else `x` (specs/chart-interaction.md#model). */
export const indexType = (s) => (s.y === "band" ? "band" : s.x);

/** Index of the value in ascending `pos` nearest `v`; ties go to the lower index; -1 when empty. */
export const nearest = (pos, v) => {
  let lo = 0;
  let hi = pos.length - 1;
  if (hi < 0) return -1;
  while (lo < hi) {
    const m = (lo + hi) >> 1;
    if (pos[m] < v) lo = m + 1;
    else hi = m;
  }
  return lo > 0 && v - pos[lo - 1] <= pos[lo] - v ? lo - 1 : lo;
};

/**
 * The brushed range `[a, b]` (viewBox units, a < b) in data units, as `x.domain` accepts it:
 * numbers rounded to the decimals of one viewBox unit, on a log axis to the significant digits
 * one viewBox unit resolves, or instants rounded to the second. Null when the two ends round
 * to the same value (specs/chart-interaction.md#brush).
 */
export const toData = (a, b, s) => {
  const [x, , w] = s.p;
  const [d0, d1] = s.d;
  const u = (d1 - d0) / w;
  const v = (q) => d0 + ((Math.min(Math.max(q, x), x + w) - x) / w) * (d1 - d0);
  const k = Math.min(20, Math.max(0, Math.ceil(-Math.log10(u))));
  // One unit moves a log value by the factor 10^u.
  const g = Math.min(17, Math.max(1, 1 + Math.ceil(-Math.log10(10 ** u - 1))));
  const out = (q) =>
    s.x === "time"
      ? new Date(Math.round(v(q) / 1000) * 1000).toISOString().slice(0, 19) + "Z"
      : s.x === "log" ? +(10 ** v(q)).toPrecision(g) : +v(q).toFixed(k);
  const from = out(a);
  const to = out(b);
  return from === to ? null : { from, to };
};

/**
 * Where a follower's crosshair goes for the source key `text` (specs/chart-interaction.md#linked-hover):
 * the key with the same text on a band index axis, else the key nearest the value it reads as (log10 of
 * it on a log axis), provided the value lies inside the `x` domain. `keys` are ordered by position,
 * `{ k, n }` each. -1 for none.
 */
export const follow = (keys, s, text) => {
  const t = indexType(s);
  if (t === "band") return keys.findIndex((k) => k.k === text);
  const v = valueOf(text, t);
  return Number.isFinite(v) && !(s.d && (v < s.d[0] || v > s.d[1])) ? nearest(keys.map((k) => k.n), v) : -1;
};
