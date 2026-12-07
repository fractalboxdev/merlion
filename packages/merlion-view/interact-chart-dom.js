// The DOM side of the chart crosshair that interact-chart.js and interact-facet.js share
// (specs/chart-interaction.md): the keys read from the SVG, the readout, the guide, the legend
// toggle and pointer coordinates. Each helper touches the DOM only when called.

/**
 * The crosshair's keys in `root` (specs/chart-interaction.md#model): each bar, dot and line
 * point is an entry under its key along the index axis (`y` when `onY`), with its series, its
 * readout text and its extent along that axis in viewBox units. A normalised segment's share
 * follows its value, `12.5 (41.3%)`, a box's quartiles its median, `22.6 (17.7 – 28.35)`, and
 * a bubble's size its `y`, `31.2, size 48.6`.
 * Keys come in document order, `{ k, es }` each.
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
      v:
        (onY ? v.merlionX : v.merlionY) +
        (v.merlionY2 ? ` – ${v.merlionY2}` : "") +
        (v.merlionShare ? ` (${v.merlionShare})` : "") +
        (v.merlionQ1 ? ` (${v.merlionQ1} – ${v.merlionQ3})` : "") +
        (v.merlionSize ? `, size ${v.merlionSize}` : ""),
      lo: onY ? b.y : b.x,
      hi: onY ? b.y + b.height : b.x + b.width,
    };
    m.get(k)?.es.push(e) ?? m.set(k, { k, es: [e] });
  }
  return [...m.values()];
};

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
