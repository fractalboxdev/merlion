// @fractalboxdev/merlion-view/interact-chart: a crosshair with a value readout, a legend that
// hides series, a brush that reports an x range and linked crosshairs for merlion-chart/1
// SVGs in <merlion-view> (specs/chart-interaction.md). The logic lives in
// interact-chart-model.js and the DOM helpers it shares with interact-facet.js in
// interact-chart-dom.js; this layer toggles classes and appends the guide and the brush rect
// while they show. Clearing restores the SVG's markup exactly.
import { MerlionView } from "./merlion-view.js";
import { scaleOf, valueOf, indexType, nearest, toData, follow, walk, mid, within } from "./interact-chart-model.js";
import { keysOf, rowsOf, readout, guideAt, hide, local, NS, set } from "./interact-chart-dom.js";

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

/** The extension: attaches to one host and chart SVG and returns its cleanup (specs/chart-interaction.md#loading). */
export const chart = (host, svg) => {
  const d = svg.dataset;
  if (!svg.classList.contains("merlion-chart")) return;
  // A donut or pie carries its total, a heatmap its fill scale and small multiples their facet
  // field; each has its own module (specs/chart-interaction.md#arcs, #heatmaps, #facets), so a
  // page of single-plot axis charts fetches none.
  const lazy =
    d.merlionTotal != null ? import("./interact-arc.js") : d.merlionFillType ? import("./interact-cell.js") : d.merlionFacet && import("./interact-facet.js");
  if (lazy) {
    let off;
    let gone;
    lazy.then((m) => gone || (off = (m.arc ?? m.cell ?? m.facet)(host, svg)));
    return () => ((gone = 1), off?.());
  }
  const s = scaleOf(d.merlionPlot, d.merlionAxes, d.merlionXDomain);
  if (!s) return;
  const [px, py, pw, ph] = s.p;
  const onY = s.y === "band";
  const t = indexType(s);
  const hidden = new Set();
  const fire = (detail) => host.dispatchEvent(new CustomEvent("merlion-brush", { bubbles: true, composed: true, detail }));

  // Entries grouped by key, read once on first use; `keys` holds the visible ones by position.
  let groups;
  let keys = [];
  let pos = []; // the keys' positions, for the search on each pointer move
  let at = -1;
  let sticky = false; // placed by a key or a tap, so the pointer leaving keeps it
  let own = false; // placed here, not by a linked chart
  let lit = [];
  let guide;
  let rect;
  let brush; // { r, a, b }
  let drag;

  const relist = () => {
    keys = [];
    for (const g of groups) {
      const es = g.es.filter((e) => !hidden.has(e.series));
      if (es.length) keys.push({ ...g, es, at: mid(es) });
    }
    keys.sort((a, b) => a.at - b.at);
    pos = keys.map((k) => k.at);
  };

  // Entries are measured in viewBox units once the SVG is rendered; an SVG under `display: none`
  // (a closed tab) measures every box as empty, so it builds nothing yet.
  const model = () => {
    if (groups || !svg.getClientRects().length) return;
    groups = keysOf(svg, onY);
    for (const g of groups) g.n = valueOf(g.k, t);
    relist();
  };

  // The readout's rows (specs/chart-interaction.md#crosshair).
  let lines;
  const paint = () => {
    for (const e of lit) e.el.classList.remove("merlion-lit");
    const k = keys[at];
    lit = k?.es ?? [];
    host.toggleAttribute("data-merlion-state", !!k);
    guide?.remove();
    if (!k) return host.tip(null);
    lines = rowsOf(lit);
    guide = guideAt(svg, onY, k.at, s.p);
    for (const e of lit) e.el.classList.add("merlion-lit");
    host.tip(guide, readout(k.k, lines));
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
    if (how === "key" && k) host.say([k.k, ...lines.map((l) => l[1])].join(". "));
    const l = own && !quiet && host.getAttribute("link");
    if (l) for (const c of charts) if (c.host !== host && c.host.getAttribute("link") === l) c.follow(k?.k);
  };

  const inside = (q) => within(q, s.p);
  const snap = (q, how) => (model(), show(nearest(pos, q[+onY]), how));

  // Hide and show series (specs/chart-interaction.md#legend).
  const apply = () => {
    hide(host, svg, hidden);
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
    host.say(`${name} ${hidden.has(name) ? "hidden" : "shown"}`);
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
    const q = local(svg, e);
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
    const q = local(svg, e);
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
    const q = local(svg, e);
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
    // Digit `n` names the legend's nth key; a legend holds at most eight, and no other key
    // reads as a whole number from 1.
    const legend = svg.querySelectorAll(".merlion-chart-key")[k - 1];
    if (step) {
      model();
      const n = keys.length;
      if (!n) return;
      show(walk(n, at, step), "key");
    } else if (legend) toggle(legend.dataset.merlionSeries);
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
