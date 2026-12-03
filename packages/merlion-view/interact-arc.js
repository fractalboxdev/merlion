// Arc support for @fractalboxdev/merlion-view/interact-chart (specs/chart-interaction.md#arcs).
// `interact-chart` imports this on demand, for a chart whose root carries `data-merlion-total`
// only, so a page of axis charts never fetches it. A donut or pie has no axes and so no
// crosshair: each slice is an entry of its own. Pointing at a slice, its label or its legend key
// lights the slice and reads it out, the arrow keys walk the slices clockwise, and a legend key
// hides its slice. The ring, the shares and the total stay as rendered.
import { MerlionView } from "./merlion-view.js";
import { walk } from "./interact-chart-model.js";

MerlionView.style(
  "[data-merlion-state] .merlion-chart-arc>.merlion-chart-item:not(.merlion-lit){opacity:var(--merlion-dim-opacity,.35)}",
);

/** Attaches to one host and arc chart SVG and returns its cleanup. */
export const arc = (host, svg) => {
  const all = (sel) => [...svg.querySelectorAll(sel)];
  // Slices in document order, which is clockwise from 12 o'clock (specs/chart.md#svg).
  const slices = all(".merlion-chart-arc>.merlion-chart-item");
  const hidden = new Set();
  let lit = null;
  let sticky = false; // placed by a key or a tap, so the pointer leaving keeps it

  // The visible slice of series `name`, or null.
  const of = (name) => (hidden.has(name) ? null : (slices.find((el) => el.dataset.merlionSeries === name) ?? null));
  // The slice a pointer event is on: the one whose series its target, a label or a legend key carries.
  const at = (e) => {
    const t = e.target.closest?.("[data-merlion-series]");
    return t && svg.contains(t) ? of(t.dataset.merlionSeries) : null;
  };

  // Light slice `el` and read it out; null clears. `how` is "key", "ptr" or "tap".
  const show = (el, how) => {
    sticky = !!el && how !== "ptr";
    if (el === lit) return;
    lit?.classList.remove("merlion-lit");
    lit = el;
    host.toggleAttribute("data-merlion-state", !!el);
    if (!el) return host.tip(null);
    el.classList.add("merlion-lit");
    const d = el.dataset;
    const row = `${d.merlionTheta} (${d.merlionShare})`;
    // The readout, with textContent only: the series, then the value and its share.
    host.tip(el, (pop) => {
      const add = (text) => Object.assign(pop.appendChild(document.createElement("div")), { textContent: text });
      add(d.merlionSeries).style.fontWeight = 600;
      const sw = document.createElement("span");
      sw.textContent = "■ ";
      sw.style.color = getComputedStyle(el).color;
      add(row).prepend(sw);
    });
    if (how === "key") host.say(`${d.merlionSeries}. ${row}`);
  };

  // Hide and show slices (specs/chart-interaction.md#legend).
  const apply = () => {
    for (const el of all(".merlion-chart-mark [data-merlion-series],.merlion-chart-labels [data-merlion-series]"))
      el.classList.toggle("merlion-hidden", hidden.has(el.dataset.merlionSeries));
    for (const el of all(".merlion-chart-key")) el.classList.toggle("merlion-chart-off", hidden.has(el.dataset.merlionSeries));
    host.toggleAttribute("data-merlion-hidden", hidden.size > 0);
    if (lit && hidden.has(lit.dataset.merlionSeries)) show(null, "ptr");
  };
  const toggle = (name) => {
    if (name == null) return;
    hidden.delete(name) || hidden.add(name);
    apply();
    host.say(`${name} ${hidden.has(name) ? "hidden" : "shown"}`);
  };
  const showAll = () => {
    hidden.clear();
    apply();
  };

  const onMove = (e) => {
    if (e.pointerType === "touch") return;
    const el = at(e);
    if (el || !sticky) show(el, "ptr");
  };
  const onLeave = () => sticky || show(null, "ptr");

  // Taps: the base decides what is a tap. A tap on a slice or its label keeps it lit.
  const onClick = (e) => {
    if (!host.tap(e)) return;
    const key = e.target.closest?.(".merlion-chart-key");
    if (key) return toggle(key.dataset.merlionSeries);
    show(at(e), "tap");
  };

  // Keyboard, in the capture phase so a consumed key never pans in the base viewer.
  const onKey = (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const k = e.key;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[k];
    const legend = all(".merlion-chart-key")[k - 1];
    if (step) {
      const vis = slices.filter((el) => !hidden.has(el.dataset.merlionSeries));
      if (!vis.length) return;
      show(vis[walk(vis.length, vis.indexOf(lit), step)], "key");
    } else if (/^[1-8]$/.test(k) && legend) toggle(legend.dataset.merlionSeries);
    else if (k === "Escape" && lit) show(null, "key");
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
