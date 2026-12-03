// @fractalboxdev/merlion-view/interact-chart: a crosshair with a value readout, a legend that
// hides series, a brush that reports an x range and linked crosshairs for merlion-chart/1
// SVGs in <merlion-view> (specs/chart-interaction.md). The logic lives in
// interact-chart-model.js; this layer reads the SVG, toggles classes and appends the guide and
// the brush rect while they show. Clearing restores the SVG's markup exactly.
import { MerlionView } from "./merlion-view.js";
import { scaleOf, valueOf, indexType, nearest, toData, follow, walk } from "./interact-chart-model.js";

const NS = "http://www.w3.org/2000/svg";
const HL = "var(--merlion-highlight,var(--merlion-accent,#0969da))";
MerlionView.style(`[data-merlion-interactive] .merlion-chart-key{cursor:pointer}
.merlion-hidden{display:none}
.merlion-chart-off{opacity:.4}
.merlion-chart-guide,.merlion-chart-brush{pointer-events:none;vector-effect:non-scaling-stroke}
.merlion-chart-guide{stroke:var(--merlion-fg,#1f2328);stroke-opacity:.5}
.merlion-chart-brush{fill:${HL};fill-opacity:.12;stroke:${HL};stroke-opacity:.6}
.merlion-chart-point.merlion-lit>circle{fill:currentColor;stroke:var(--merlion-bg,#fff);stroke-width:2}`);

// Every active chart, so a crosshair can move the others in its `link` group.
const charts = new Set();

const set = (el, a) => {
  for (const k in a) el.setAttribute(k, a[k]);
  return el;
};

/** The extension: attaches to one host and chart SVG and returns its cleanup (specs/chart-interaction.md#loading). */
export const chart = (host, svg) => {
  const d = svg.dataset;
  if (!svg.classList.contains("merlion-chart")) return;
  // A donut or pie carries its total, and a heatmap its fill scale; each has its own module
  // (specs/chart-interaction.md#arcs, #heatmaps), so a page of axis charts fetches neither.
  const lazy = d.merlionTotal != null ? import("./interact-arc.js") : d.merlionFillType && import("./interact-cell.js");
  if (lazy) {
    let off;
    let gone;
    lazy.then((m) => gone || (off = (m.arc ?? m.cell)(host, svg)));
    return () => ((gone = 1), off?.());
  }
  const s = scaleOf(d.merlionPlot, d.merlionAxes, d.merlionXDomain);
  if (!s) return;
  const [px, py, pw, ph] = s.p;
  const onY = s.y === "band";
  const t = indexType(s);
  const all = (sel) => [...svg.querySelectorAll(sel)];
  const hidden = new Set();
  const say = (text) => host.say(text);
  const fire = (detail) => host.dispatchEvent(new CustomEvent("merlion-brush", { bubbles: true, composed: true, detail }));

  // Entries grouped by key, read once on first use; `keys` holds the visible ones by position.
  let groups;
  let keys = [];
  let pos = [];
  let at = -1;
  let sticky = false; // placed by a key or a tap, so the pointer leaving keeps it
  let own = false; // placed here, not by a linked chart
  let lit = [];
  let guide = null;
  let rect = null;
  let brush = null; // { r, a, b }
  let drag = null;

  const relist = () => {
    keys = [];
    for (const g of groups) {
      const es = g.es.filter((e) => !hidden.has(e.series));
      if (!es.length) continue;
      let lo = Infinity;
      let hi = -Infinity;
      for (const e of es) (lo = Math.min(lo, e.lo)), (hi = Math.max(hi, e.hi));
      keys.push({ ...g, es, at: (lo + hi) / 2 });
    }
    keys.sort((a, b) => a.at - b.at);
    pos = keys.map((k) => k.at);
  };

  // Entries are measured in viewBox units once the SVG is rendered; an SVG under `display: none`
  // (a closed tab) measures every box as empty, so it builds nothing yet.
  const model = () => {
    if (groups || !svg.getClientRects().length) return;
    const m = new Map();
    for (const el of all(".merlion-chart-bar>.merlion-chart-item,.merlion-chart-dot>.merlion-chart-item,.merlion-chart-point")) {
      const v = el.dataset;
      const k = onY ? v.merlionY : v.merlionX;
      if (k == null) continue;
      const b = el.getBBox();
      const e = {
        el,
        series: v.merlionSeries,
        // A normalised segment's share follows its value, `12.5 (41.3%)`, a box's
        // quartiles its median, `22.6 (17.7 – 28.35)`, and a bubble's size its `y`,
        // `31.2, size 48.6`.
        v:
          (onY ? v.merlionX : v.merlionY) +
          (v.merlionY2 ? ` – ${v.merlionY2}` : "") +
          (v.merlionShare ? ` (${v.merlionShare})` : "") +
          (v.merlionQ1 ? ` (${v.merlionQ1} – ${v.merlionQ3})` : "") +
          (v.merlionSize ? `, size ${v.merlionSize}` : ""),
        lo: onY ? b.y : b.x,
        hi: onY ? b.y + b.height : b.x + b.width,
      };
      if (m.has(k)) m.get(k).es.push(e);
      else m.set(k, { k, n: valueOf(k, t), es: [e] });
    }
    groups = [...m.values()];
    relist();
  };

  // The readout's rows: swatch colour and text, each pair once, so a line drawn with dots on its
  // points reads out once.
  let lines = [];
  const paint = () => {
    for (const e of lit) e.el.classList.remove("merlion-lit");
    const k = keys[at];
    lit = k ? k.es : [];
    host.toggleAttribute("data-merlion-state", !!k);
    if (!k) {
      guide?.remove();
      guide = null;
      return host.tip(null);
    }
    const seen = new Set();
    lines = [];
    for (const e of lit) {
      const line = [getComputedStyle(e.el).color, (e.series != null ? `${e.series}: ` : "") + e.v];
      if (!seen.has(line + "")) seen.add(line + ""), lines.push(line);
    }
    guide ??= svg.appendChild(document.createElementNS(NS, "line"));
    set(guide, onY
      ? { class: "merlion-chart-guide", x1: px, y1: k.at, x2: px + pw, y2: k.at }
      : { class: "merlion-chart-guide", x1: k.at, y1: py, x2: k.at, y2: py + ph });
    for (const e of lit) e.el.classList.add("merlion-lit");
    // The readout, with textContent only: the key, then each entry's series and value.
    host.tip(guide, (pop) => {
      const add = (text) => Object.assign(pop.appendChild(document.createElement("div")), { textContent: text });
      add(k.k).style.fontWeight = 600;
      for (const [color, text] of lines) {
        const sw = document.createElement("span");
        sw.textContent = "■ ";
        sw.style.color = color;
        add(text).prepend(sw);
      }
    });
  };

  // Move the crosshair to key `i` (-1 hides it); `how` is "key", "ptr", "tap" or "link". A move
  // placed here moves the linked charts too, unless `quiet`: a repaint at the same key.
  const show = (i, how, quiet) => {
    sticky = i >= 0 && (how === "key" || how === "tap");
    if (i === at) return;
    at = i;
    own = how !== "link";
    paint();
    const k = keys[at];
    if (how === "key" && k) say([k.k, ...lines.map((l) => l[1])].join(". "));
    const l = own && !quiet && host.getAttribute("link");
    if (l) for (const c of charts) if (c.host !== host && c.host.getAttribute("link") === l) c.follow(k?.k);
  };

  // Client coordinates to viewBox units: the base viewer scales and translates the SVG only,
  // and `preserveAspectRatio` centres the viewBox in the element's box.
  const local = (e) => {
    const r = svg.getBoundingClientRect();
    const b = svg.viewBox.baseVal;
    const z = Math.min(r.width / b.width, r.height / b.height);
    return [b.x + (e.clientX - r.left - (r.width - b.width * z) / 2) / z, b.y + (e.clientY - r.top - (r.height - b.height * z) / 2) / z];
  };
  const inside = (q) => q[0] >= px && q[0] <= px + pw && q[1] >= py && q[1] <= py + ph;
  const snap = (q, how) => (model(), show(nearest(pos, q[onY ? 1 : 0]), how));

  // Hide and show series (specs/chart-interaction.md#legend).
  const apply = () => {
    for (const el of all(".merlion-chart-mark [data-merlion-series],.merlion-chart-labels [data-merlion-series]"))
      el.classList.toggle("merlion-hidden", hidden.has(el.dataset.merlionSeries));
    for (const el of all(".merlion-chart-key")) el.classList.toggle("merlion-chart-off", hidden.has(el.dataset.merlionSeries));
    host.toggleAttribute("data-merlion-hidden", hidden.size > 0);
    if (!groups) return;
    const k = keys[at]?.k;
    relist();
    const i = keys.findIndex((x) => x.k === k);
    // Repaint even at the same index: the key's entries changed, or the key left the list. The
    // linked charts follow only a crosshair placed here whose key left.
    at = -2;
    show(i, own ? (sticky ? "tap" : "ptr") : "link", keys[i]?.k === k);
  };
  const toggle = (name) => {
    if (name == null) return;
    // Entries are measured while drawn: a series hidden first would measure as empty.
    model();
    hidden.delete(name) || hidden.add(name);
    apply();
    say(`${name} ${hidden.has(name) ? "hidden" : "shown"}`);
  };
  const showAll = () => {
    hidden.clear();
    apply();
  };

  // The brush rect spans the plot's height between `a` and `b`; null removes it.
  const draw = (a, b) => {
    if (a == null) return rect?.remove(), (rect = null);
    rect ??= svg.appendChild(document.createElementNS(NS, "rect"));
    set(rect, { class: "merlion-chart-brush", x: a, y: py, width: b - a, height: ph });
  };
  const unbrush = () => {
    if (!brush) return;
    brush = null;
    draw();
    fire(null);
  };

  const onDown = (e) => {
    if (!s.d || e.pointerType === "touch" || e.button || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
    if (host.hasAttribute("pannable") || e.target.closest?.("text")) return;
    const q = local(e);
    if (!inside(q)) return;
    e.preventDefault();
    host.focus({ preventScroll: true });
    drag = { x: e.clientX, y: e.clientY, a: q[0], b: q[0] };
    try {
      host.setPointerCapture(e.pointerId);
    } catch {
      // A synthetic pointer: the drag still tracks moves over the host.
    }
  };

  const onMove = (e) => {
    if (e.pointerType === "touch") return;
    const q = local(e);
    if (drag && (drag.on || Math.hypot(e.clientX - drag.x, e.clientY - drag.y) >= 4)) {
      drag.on = 1;
      drag.b = Math.min(Math.max(q[0], px), px + pw);
      draw(Math.min(drag.a, drag.b), Math.max(drag.a, drag.b));
    }
    if (inside(q)) snap(q, "ptr");
    else if (!sticky) show(-1, "ptr");
  };

  const onUp = (e) => {
    const g = drag;
    drag = null;
    if (!g?.on) return;
    const a = Math.min(g.a, g.b);
    const b = Math.max(g.a, g.b);
    const r = e.type === "pointerup" && toData(a, b, s);
    // A cancelled drag, or one whose ends round to one value, leaves the previous brush.
    if (!r) return brush ? draw(brush.a, brush.b) : draw();
    brush = { r, a, b };
    fire(r);
  };

  const onLeave = () => sticky || drag || show(-1, "ptr");

  // Taps (specs/chart-interaction.md#crosshair, #legend): the base decides what is a tap.
  const onClick = (e) => {
    if (!host.tap(e)) return;
    const key = e.target.closest?.(".merlion-chart-key");
    if (key) return toggle(key.dataset.merlionSeries);
    const q = local(e);
    if (!inside(q)) return show(-1, "tap");
    unbrush();
    snap(q, "tap");
  };

  // Keyboard (specs/chart-interaction.md#keyboard), in the capture phase so a consumed key
  // never pans in the base viewer.
  const onKey = (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const k = e.key;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[k];
    const legend = all(".merlion-chart-key")[k - 1];
    if (step) {
      model();
      const n = keys.length;
      if (!n) return;
      show(walk(n, at, step), "key");
    } else if (/^[1-8]$/.test(k) && legend) toggle(legend.dataset.merlionSeries);
    else if (k === "Escape" && (at >= 0 || brush)) {
      show(-1, "key");
      unbrush();
    } else return;
    e.preventDefault();
  };

  const self = { host, follow: (k) => (model(), show(k == null ? -1 : follow(keys, s, k), "link")) };
  charts.add(self);
  const events = [
    ["pointerdown", onDown],
    ["pointermove", onMove],
    ["pointerup", onUp],
    ["pointercancel", onUp],
    ["pointerleave", onLeave],
    ["click", onClick],
    ["merlion-show-all", showAll],
  ];
  const on = (add) => {
    for (const [type, fn] of events) host[add](type, fn);
    host[add]("keydown", onKey, true);
  };
  on("addEventListener");
  host.toggleAttribute("data-merlion-interactive", true);

  return () => {
    charts.delete(self);
    on("removeEventListener");
    // A crosshair placed here leaves the linked charts with it.
    show(-1, own ? "ptr" : "link");
    drag = brush = null;
    draw();
    showAll();
    host.removeAttribute("data-merlion-interactive");
  };
};

// The base element loads this module for chart SVGs only while no registered extension marks itself as one.
chart.chart = true;
MerlionView.extend(chart);
