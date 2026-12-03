// Logic of the chart interaction module (specs/chart-interaction.md): the scale read from the
// chart root, the nearest-key search, the brush's conversion to data units and linked
// matching, which take no DOM and run under `node --test`; then the readout and legend helpers
// that interact-chart.js and interact-facet.js share, which touch the DOM only when called.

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
  const e = String(domain ?? "").split(" ");
  const d = x === "band" ? [] : e.map((v) => valueOf(v, x));
  const ok = d.length === 2 && d[0] < d[1];
  // `e`: the domain's ends as numbers in data units, which a brush to the plot's edge reports.
  return { p, x, y, d: ok ? d : null, e: ok ? e.map(Number) : null };
};

/** The type of the index axis: `y` when it is a band, else `x` (specs/chart-interaction.md#model). */
export const indexType = (s) => (s.y === "band" ? "band" : s.x);

/** The index `step` (±1) from `at` among `n` entries, wrapping; from none (`at` < 0), the first or the last. */
export const walk = (n, at, step) => (at < 0 ? (step > 0 ? 0 : n - 1) : (at + step + n) % n);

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
 * numbers to the decimals of one viewBox unit, on a log axis to the significant digits one
 * viewBox unit resolves, `from` rounded down and `to` up so the range holds every value the
 * brush covers; the domain's own end at the plot's edge; or instants rounded to the second.
 * Null when the two ends are the same value (specs/chart-interaction.md#brush).
 */
export const toData = (a, b, s) => {
  const [x, , w] = s.p;
  const [d0, d1] = s.d;
  const log = s.x === "log";
  const u = (d1 - d0) / w;
  const k = Math.min(20, Math.max(0, Math.ceil(-Math.log10(u))));
  // One unit moves a log value by the factor 10^u.
  const g = Math.min(17, Math.max(1, 1 + Math.ceil(-Math.log10(10 ** u - 1))));
  const near = (n) => +(log ? n.toPrecision(g) : n.toFixed(k));
  // `dir` -1 rounds down, 1 up; a value within float noise of its rounding keeps it.
  const out = (q, dir) => {
    const f = (Math.min(Math.max(q, x), x + w) - x) / w;
    const t = d0 + f * (d1 - d0);
    if (s.x === "time") return new Date(Math.round(t / 1000) * 1000).toISOString().slice(0, 19) + "Z";
    if (f === 0 || f === 1) return s.e[f];
    const n = log ? 10 ** t : t;
    const r = near(n);
    return (r - n) * dir < -1e-14 * Math.abs(n) ? near(r + dir * 10 ** (log ? Math.floor(Math.log10(n)) - g + 1 : -k)) : r;
  };
  const from = out(a, -1);
  const to = out(b, 1);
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

/**
 * The crosshair's keys in `root` (specs/chart-interaction.md#model): each bar, dot and line
 * point is an entry under its key along the index axis (`y` when `onY`), with its series, its
 * readout text and its extent along that axis in viewBox units. A normalised segment's share
 * follows its value: `12.5 (41.3%)`. Keys come in document order, `{ k, es }` each.
 */
export const keysOf = (root, onY) => {
  const m = new Map();
  for (const el of root.querySelectorAll(".merlion-chart-bar>.merlion-chart-item,.merlion-chart-dot>.merlion-chart-item,.merlion-chart-point")) {
    const v = el.dataset;
    const k = onY ? v.merlionY : v.merlionX;
    if (k == null) continue;
    const b = el.getBBox();
    const e = {
      el,
      series: v.merlionSeries,
      v: (onY ? v.merlionX : v.merlionY) + (v.merlionY2 ? ` – ${v.merlionY2}` : "") + (v.merlionShare ? ` (${v.merlionShare})` : ""),
      lo: onY ? b.y : b.x,
      hi: onY ? b.y + b.height : b.x + b.width,
    };
    m.get(k)?.es.push(e) ?? m.set(k, { k, es: [e] });
  }
  return [...m.values()];
};

/** The middle of the extent of entries `es`, where the guide stands. */
export const mid = (es) => (Math.min(...es.map((e) => e.lo)) + Math.max(...es.map((e) => e.hi))) / 2;

/** Whether point `q` lies inside plot box `p`, both in viewBox units. */
export const within = (q, p) => q[0] >= p[0] && q[0] <= p[0] + p[2] && q[1] >= p[1] && q[1] <= p[1] + p[3];

/** The readout's rows for entries `es`: swatch colour and text, each pair once, so a line drawn with dots on its points reads out once. */
export const rowsOf = (es) => {
  const seen = new Set();
  const lines = [];
  for (const e of es) {
    const line = [getComputedStyle(e.el).color, (e.series != null ? `${e.series}: ` : "") + e.v];
    if (!seen.has(line + "")) seen.add(line + ""), lines.push(line);
  }
  return lines;
};

/** The readout's builder for `host.tip`, with textContent only: the heading, then each row's swatch and text. */
export const readout = (head, lines) => (pop) => {
  const add = (text) => Object.assign(pop.appendChild(document.createElement("div")), { textContent: text });
  add(head).style.fontWeight = 600;
  for (const [color, text] of lines) {
    const sw = document.createElement("span");
    sw.textContent = "■ ";
    sw.style.color = color;
    add(text).prepend(sw);
  }
};

export const NS = "http://www.w3.org/2000/svg";

/** Sets each attribute of `a` on `el` and returns `el`. */
export const set = (el, a) => {
  for (const k in a) el.setAttribute(k, a[k]);
  return el;
};

/** The guide across plot box `p` at position `at` along the index axis (`y` when `onY`), appended to `parent`. */
export const guideAt = (parent, onY, at, [x, y, w, h]) =>
  set(parent.appendChild(document.createElementNS(NS, "line")), {
    class: "merlion-chart-guide",
    x1: onY ? x : at,
    y1: onY ? at : y,
    x2: onY ? x + w : at,
    y2: onY ? at : y + h,
  });

/**
 * Hides the marks and labels of each series in `hidden` and dims its legend key
 * (specs/chart-interaction.md#legend); the host carries `data-merlion-hidden` while any is hidden.
 */
export const hide = (host, svg, hidden) => {
  for (const el of svg.querySelectorAll(".merlion-chart-mark [data-merlion-series],.merlion-chart-labels [data-merlion-series]"))
    el.classList.toggle("merlion-hidden", hidden.has(el.dataset.merlionSeries));
  for (const el of svg.querySelectorAll(".merlion-chart-key")) el.classList.toggle("merlion-chart-off", hidden.has(el.dataset.merlionSeries));
  host.toggleAttribute("data-merlion-hidden", !!hidden.size);
};

/**
 * Client coordinates of pointer event `e` in `svg`'s viewBox units: the base viewer scales and
 * translates the SVG only, and `preserveAspectRatio` centres the viewBox in the element's box.
 */
export const local = (svg, e) => {
  const r = svg.getBoundingClientRect();
  const b = svg.viewBox.baseVal;
  const z = Math.min(r.width / b.width, r.height / b.height);
  return [b.x + (e.clientX - r.left - (r.width - b.width * z) / 2) / z, b.y + (e.clientY - r.top - (r.height - b.height * z) / 2) / z];
};
