// Small multiples support for @fractalboxdev/merlion-view/interact-chart
// (specs/chart-interaction.md#facets). `interact-chart` imports this on demand, for a chart whose
// root carries `data-merlion-facet` only, so a page of single-plot charts never fetches it. Each
// panel group carries its own plot box: the crosshair snaps to the nearest key in the panel under
// the pointer, and the readout names the panel. The legend hides a series in every panel. There is
// no brush and no link. Clearing restores the SVG's markup exactly.
import { walk, mid, within } from "./interact-chart-model.js";
import { keysOf, rowsOf, readout, guideAt, hide, local } from "./interact-chart-dom.js";

/** Attaches to one host and faceted chart SVG and returns its cleanup. */
export const facet = (host, svg) => {
  // The index axis: `y` when it is a band, else `x` (specs/chart-interaction.md#model).
  const onY = svg.dataset.merlionAxes?.endsWith(" band") ? 1 : 0;
  const hidden = new Set();
  const shows = (e) => !hidden.has(e.series);
  // A key shows while one of its entries does.
  const open = (x) => x.es.some(shows);
  let keys; // every panel's keys by position, panel by panel, read once on first use
  let panels; // each panel's own keys
  let cur; // the lit key: { g, p, k, es, at }
  let sticky; // placed by a key or a tap, so the pointer leaving keeps it
  let guide;

  // Entries are measured in viewBox units once the SVG is rendered; an SVG under `display: none`
  // measures every box as empty, so it builds nothing yet.
  const model = () => {
    if (keys || !svg.getClientRects().length) return;
    panels = [...svg.querySelectorAll(".merlion-chart-panel")].map((g) => {
      const p = g.dataset.merlionPlot.split(" ").map(Number);
      return keysOf(g, onY).map((x) => ({ ...x, g, p }));
    });
    order();
  };
  // Each key stands at the middle of its visible entries, or of all of them while every one is
  // hidden; the walk takes a panel's keys in that order, then the next panel's.
  const order = () => {
    for (const ks of panels) {
      for (const x of ks) {
        const es = x.es.filter(shows);
        x.at = mid(es.length ? es : x.es);
      }
      ks.sort((a, b) => a.at - b.at);
    }
    keys = panels.flat();
  };

  // Light `key` and read it out; null clears. `how` is "key", "ptr" or "tap".
  const show = (key, how) => {
    sticky = key && how !== "ptr";
    if (key === cur) return;
    for (const e of cur?.es ?? []) e.el.classList.remove("merlion-lit");
    guide?.remove();
    cur = key;
    host.toggleAttribute("data-merlion-state", !!key);
    if (!key) return host.tip(null);
    const es = key.es.filter(shows);
    const lines = rowsOf(es);
    const head = `${key.g.dataset.merlionPanel} · ${key.k}`;
    guide = guideAt(key.g, onY, key.at, key.p);
    for (const e of es) e.el.classList.add("merlion-lit");
    if (how === "key") host.say([head, ...lines.map((l) => l[1])].join(". "));
    host.tip(guide, readout(head, lines));
  };

  // The nearest showing key in the panel under a pointer event, or null outside every plot.
  const under = (e) => {
    const q = local(svg, e);
    model();
    let best = null;
    for (const x of keys ?? []) if (open(x) && within(q, x.p) && !(Math.abs(best?.at - q[onY]) <= Math.abs(x.at - q[onY]))) best = x;
    return best;
  };

  // Hide and show series in every panel (specs/chart-interaction.md#legend). The lit key stays,
  // read out again, while one of its series shows.
  const apply = () => {
    hide(host, svg, hidden);
    if (panels) order();
    const c = cur;
    const how = sticky ? "tap" : "ptr";
    show(null, how);
    if (c && open(c)) show(c, how);
  };
  const toggle = (name) => {
    if (name == null) return;
    // Entries are measured while drawn: a series hidden first would measure as empty.
    model();
    hidden.delete(name) || hidden.add(name);
    apply();
    host.say(`${name} ${hidden.has(name) ? "hidden" : "shown"}`);
  };
  const showAll = () => (hidden.clear(), apply());

  const onMove = (e) => {
    if (e.pointerType === "touch") return;
    const key = under(e);
    if (key || !sticky) show(key, "ptr");
  };
  const onLeave = () => sticky || show(null, "ptr");
  // Taps: the base decides what is a tap. A legend key toggles its series.
  const onClick = (e) => {
    if (!host.tap(e)) return;
    const key = e.target.closest?.(".merlion-chart-key");
    if (key) toggle(key.dataset.merlionSeries);
    else show(under(e), "tap");
  };

  // Keyboard, in the capture phase so a consumed key never pans in the base viewer. The arrows
  // walk every showing key, a panel's in order of position, then the next panel's.
  const onKey = (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const k = e.key;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[k];
    // Digit `n` names the legend's nth key, as in interact-chart.
    const legend = svg.querySelectorAll(".merlion-chart-key")[k - 1];
    if (step) {
      model();
      const list = keys?.filter(open) ?? [];
      if (!list.length) return;
      show(list[walk(list.length, list.indexOf(cur), step)], "key");
    } else if (legend) toggle(legend.dataset.merlionSeries);
    else if (k === "Escape" && cur) show(null, "key");
    else return;
    e.preventDefault();
  };

  const events = [
    ["pointermove", onMove],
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
    on("removeEventListener");
    show(null, "ptr");
    showAll();
    host.removeAttribute("data-merlion-interactive");
  };
};
