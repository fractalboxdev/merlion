// Native scrolling keeps touch, trackpads and keyboard scrolling in the browser.
// Work on a copy so disposal restores the exact static SVG and its links.
export function attachGantt(svg, panel) {
  const scroller = svg.parentElement;
  const chart = svg.cloneNode(true);
  const { width, height } = chart.viewBox.baseVal;
  const gutter = Number(chart.dataset.merlionPlotX) - 9;
  const top = Number(chart.dataset.merlionPlotY);
  if (!scroller || !(gutter > 0) || !(top >= 0) || !panel || scroller.contains(panel))
    throw new TypeError("Expected a mounted timeline SVG and a separate details panel");
  chart.style.cssText = `display:block;overflow:hidden;width:${width}px;max-width:none;height:${height}px`;
  chart.setAttribute("role", "group");
  svg.replaceWith(chart);
  const diagram = chart.querySelector(".merlion-diagram");
  const layer = (w, h, y) => {
    const group = document.createElementNS(chart.namespaceURI, "g");
    const bg = document.createElementNS(chart.namespaceURI, "rect");
    bg.setAttribute("width", w);
    bg.setAttribute("height", h);
    bg.setAttribute("y", y);
    bg.setAttribute("fill", "var(--merlion-bg, Canvas)");
    group.append(bg);
    diagram.append(group);
    return group;
  };
  // The title, top ticks and vertical marker captions sit above the plot.
  const rows = layer(gutter, height - top, top);
  rows.append(...chart.querySelectorAll("[data-merlion-section-heading]"));
  const ticks = [...chart.querySelectorAll(".merlion-gantt-axis")];
  // A schedule can have both axes. Only pin the lower one.
  const bottom = ticks.filter(t => t.getBBox().y >= top);
  const baseline = Math.min(height, ...bottom.map(t => t.getBBox().y - 5));
  const axis = layer(width, height - baseline, baseline);
  axis.append(...bottom);
  const pin = () => {
    rows.setAttribute("transform", `translate(${scroller.scrollLeft} 0)`);
    const dy = Math.min(0, scroller.scrollTop + scroller.clientHeight - height);
    axis.setAttribute("transform", `translate(0 ${dy})`);
  };
  const resize = new ResizeObserver(pin);
  resize.observe(scroller);
  scroller.addEventListener("scroll", pin);
  pin();

  const date = ms => new Date(Number(ms)).toISOString().replace(/T00:00:00.000Z$/, "");
  let current;
  const escape = event => {
    if (event.key === "Escape") {
      current = null;
      panel.replaceChildren();
    }
  };
  chart.addEventListener("keydown", escape);
  panel.addEventListener("keydown", escape);
  for (const mark of chart.querySelectorAll(".merlion-gantt-task")) {
    const data = mark.dataset;
    const label = mark.querySelector(".merlion-gantt-task-text");
    if (label && !data.merlionFlags.includes("vert") && label.getBBox().x < gutter) rows.append(label);
    const anchor = mark.closest("a");
    const href = anchor?.getAttribute("href");
    if (anchor) anchor.replaceWith(mark);
    const start = date(data.merlionStart);
    const end = date(data.merlionEnd);
    const text = [data.merlionLabel, start === end ? start : `${start} – ${end}`, data.merlionDetail].filter(Boolean).join(" · ");
    mark.setAttribute("tabindex", "0");
    mark.setAttribute("role", "button");
    mark.setAttribute("aria-label", text);
    mark.style.cursor = "pointer";
    mark.style.scrollMargin = `8px 8px ${height - baseline + 8}px ${gutter + 8}px`;
    let action;
    const show = () => {
      if (current === mark) return;
      current = mark;
      panel.textContent = text;
      action = null;
      if (!href) return;
      const link = document.createElement("a");
      link.href = href;
      if (!["https:", "http:", "mailto:"].includes(link.protocol)) return;
      if (anchor.getAttribute("target") === "_blank") {
        link.target = "_blank";
        link.rel = "noopener noreferrer";
      }
      link.textContent = "Open record";
      panel.append(" ", link);
      action = link;
    };
    // Scrolling can fire pointerenter under a stationary cursor. Only explicit
    // movement should replace the record selected by keyboard or touch.
    mark.addEventListener("pointermove", event => {
      if (event.pointerType !== "touch") show();
    });
    mark.addEventListener("focus", () => {
      show();
      // A focused mark may be inside the viewport but behind a pinned label.
      if (mark.matches(":focus-visible")) {
        mark.scrollIntoView({ inline: "nearest", block: "nearest" });
      }
    });
    mark.addEventListener("click", show);
    mark.addEventListener("keydown", event => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        show();
        action?.focus({ preventScroll: true });
      }
    });
  }
  return () => {
    panel.removeEventListener("keydown", escape);
    resize.disconnect();
    scroller.removeEventListener("scroll", pin);
    chart.replaceWith(svg);
    panel.replaceChildren();
  };
}
