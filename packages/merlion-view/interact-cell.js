// Heatmap support for @fractalboxdev/merlion-view/interact-chart (specs/chart-interaction.md#heatmaps).
// `interact-chart` imports this on demand, for a chart whose root carries `data-merlion-fill-type`
// only, so a page of other charts never fetches it. A heatmap has two band axes and no series:
// each cell is an entry of its own. Pointing at a cell or its label outlines the cell, reads it
// out and marks its value on the scale's strip; the arrow keys walk along its row and down its
// column. The cells, their shades and the scale stay as rendered.
import { MerlionView } from "./merlion-view.js";
import { walk } from "./interact-chart-model.js";

MerlionView.style(
  ".merlion-chart-cell>.merlion-lit>rect{stroke:var(--merlion-fg,#1f2328);stroke-width:2;vector-effect:non-scaling-stroke}.merlion-chart-scale>.merlion-chart-guide{stroke-opacity:1}",
);

/** Attaches to one host and heatmap SVG and returns its cleanup. */
export const cell = (host, svg) => {
  // Cells in document order: row by row from the top, each row from the left (specs/chart.md#svg).
  const cells = [...svg.querySelectorAll(".merlion-chart-cell>.merlion-chart-item")];
  const strip = svg.querySelector(".merlion-chart-strip");
  const [lo, hi] = (svg.dataset.merlionFillDomain ?? "").split(" ").map(Number);
  let lit = null;
  let mark = null; // the value's place on the strip
  let sticky = false; // placed by a key or a tap, so the pointer leaving keeps it

  // The cell a pointer event is on: its tile, its label or its tooltip.
  const at = (e) => {
    const t = e.target.closest?.(".merlion-chart-item");
    return t?.matches(".merlion-chart-cell>*") && svg.contains(t) ? t : null;
  };

  // Light cell `el` and read it out; null clears. `how` is "key", "ptr" or "tap". Every key
  // move announces its cell, the lit one included.
  const show = (el, how) => {
    sticky = !!el && how !== "ptr";
    const d = el?.dataset;
    const head = d && `${d.merlionY} · ${d.merlionX}`;
    const v = d?.merlionFill;
    if (d && how === "key") host.say(`${head}: ${v}`);
    if (el === lit) return;
    lit?.classList.remove("merlion-lit");
    mark?.remove();
    mark = null;
    lit = el;
    host.toggleAttribute("data-merlion-state", !!el);
    if (!el) return host.tip(null);
    el.classList.add("merlion-lit");
    if (strip) {
      // The strip runs linearly from the domain's low end to its high end, as the shades do;
      // a domain whose ends are equal shades it flat, and the guide stands at its centre.
      const n = (k) => +strip.getAttribute(k);
      const x = n("x") + n("width") * (hi > lo ? Math.min(Math.max((v - lo) / (hi - lo), 0), 1) : 0.5);
      mark = document.createElementNS("http://www.w3.org/2000/svg", "line");
      for (const [k, a] of [["class", "merlion-chart-guide"], ["x1", x], ["x2", x], ["y1", n("y") - 2], ["y2", n("y") + n("height") + 2]])
        mark.setAttribute(k, a);
      strip.after(mark);
    }
    // The readout, with textContent only: the row and the column, then the value as written.
    host.tip(el, (pop) => {
      const add = (text) => Object.assign(pop.appendChild(document.createElement("div")), { textContent: text });
      add(head).style.fontWeight = 600;
      add(v);
    });
  };

  const onMove = (e) => {
    if (e.pointerType === "touch") return;
    const el = at(e);
    if (el || !sticky) show(el, "ptr");
  };
  const onLeave = () => sticky || show(null, "ptr");
  // Taps: the base decides what is a tap. A tap on a cell keeps it lit; anywhere else clears.
  const onClick = (e) => host.tap(e) && show(at(e), "tap");

  // Keyboard, in the capture phase so a consumed key never pans in the base viewer.
  const onKey = (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const k = e.key;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[k];
    if (step) {
      // Left and right walk the lit cell's row, up and down its column; from none, every cell.
      const key = k === "ArrowLeft" || k === "ArrowRight" ? "merlionY" : "merlionX";
      const line = lit ? cells.filter((c) => c.dataset[key] === lit.dataset[key]) : cells;
      if (!line.length) return;
      show(line[walk(line.length, line.indexOf(lit), step)], "key");
    } else if (k === "Escape" && lit) show(null, "key");
    else return;
    e.preventDefault();
  };

  const events = [
    ["pointermove", onMove],
    ["pointerleave", onLeave],
    ["click", onClick],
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
    host.removeAttribute("data-merlion-interactive");
  };
};
