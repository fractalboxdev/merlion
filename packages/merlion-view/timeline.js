// Calendar navigation uses UTC throughout. Zoom changes the window, never the text size.
const DAY = 86400000;
const MIN = -62135596800000, MAX = 253402300800000;
const periods = { Month: 1, Quarter: 3, Year: 12 };
const clamp = (n, lo, hi) => Math.max(lo, Math.min(hi, n));

function boundary(ms, months, delta = 0) {
  const d = new Date(ms);
  d.setUTCHours(0, 0, 0, 0);
  d.setUTCMonth(Math.floor(d.getUTCMonth() / months) * months + delta * months, 1);
  return +d;
}

// Bound the number of ticks even for the full supported calendar.
function ticks(start, end) {
  const days = (end - start) / DAY;
  const step = days <= 8 ? 1 : days <= 55 ? 7 : 0;
  const months = days <= 370 ? 1 : days <= 1100 ? 3 : 12 * Math.ceil(days / 4383);
  const list = [];
  if (step) {
    for (let t = start; t < end; t += step * DAY) list.push(t);
  } else {
    const first = boundary(start, months);
    const stride = Math.ceil(months / 12);
    for (let t = first; t < end;) {
      if (t >= start) list.push(t);
      const d = new Date(t);
      if (months >= 12) d.setUTCFullYear(d.getUTCFullYear() + stride);
      else d.setUTCMonth(d.getUTCMonth() + months);
      t = +d;
    }
  }
  return { list, step, months };
}

function read(svg, options) {
  const lanes = new Map(), markers = [];
  for (const el of svg.querySelectorAll(".merlion-gantt-task")) {
    const d = el.dataset;
    const id = d.merlionId, label = d.merlionLabel;
    const a = Number(d.merlionStart), b = Number(d.merlionEnd);
    const flags = d.merlionFlags.split(" ");
    const anchor = el.closest("a");
    const mark = {
      a, b, id, label, detail: d.merlionDetail, href: anchor?.getAttribute("href"),
      blank: anchor?.getAttribute("target") === "_blank",
    };
    if (flags.includes("vert")) {
      markers.push({ ...mark, point: true, at: a });
      continue;
    }
    const lane = d.merlionSection || "Milestones";
    if (!lanes.has(lane)) lanes.set(lane, new Map());
    const rows = lanes.get(lane);
    const key = d.merlionRow ?? el;
    if (!rows.has(key)) {
      const title = d.merlionRow && Object.hasOwn(options.titles ?? {}, key) ? options.titles[key] : d.merlionRow;
      rows.set(key, { title: title ?? label, marks: [] });
    }
    const style = Object.hasOwn(options.marks ?? {}, id) ? options.marks[id] : {};
    const point = a === b || flags.includes("milestone");
    const shape = point ? (["diamond", "square"].includes(style.shape) ? style.shape : "dot")
      : style.shape === "outline" ? "outline" : "bar";
    rows.get(key).marks.push({
      ...mark, shape, point, at: point ? Math.floor((a + b) / 2) : a,
      kind: style.kind ?? (d.merlionRow ? label : point ? "Milestone" : "Period"),
    });
  }
  return { lanes, markers };
}

const css = `
:host{display:block;min-width:0;--ink:#f1f4f3;--muted:#b9c0bd;--line:#343937;--mint:#91e3d4;--surface:#171918;--band:#262a28;--active:#20332f}
*{box-sizing:border-box}
section{background:var(--surface);color:var(--ink);font:15px/1.45 system-ui;border-radius:14px;padding:clamp(10px,2vw,24px);container-type:inline-size}
nav,.controls,.group,footer{display:flex;align-items:center;flex-wrap:wrap;gap:8px}
nav{justify-content:space-between;margin-bottom:16px}.controls{margin-bottom:14px}
button{color:inherit;background:transparent;border:1px solid #646d69;cursor:pointer;font:inherit;padding:7px 12px;min-height:36px;border-radius:8px}
button:disabled{opacity:.45;cursor:default}button[aria-pressed=true],button:enabled:hover:not(.mark,.lane){background:var(--active);color:var(--mint);border-color:var(--mint)}
:focus-visible{outline:2px solid var(--ink);outline-offset:-2px}a{color:var(--mint);margin-left:10px}
.scroll{overflow:auto;max-height:var(--merlion-timeline-height,65vh);border:1px solid var(--line);border-radius:10px;--col:clamp(156px,27cqw,320px);scroll-padding:62px 8px 8px calc(var(--col) + 8px)}
.chart{min-width:calc(var(--col) + 700px)}
.row{display:grid;grid-template-columns:var(--col) 1fr;border-bottom:1px solid var(--line)}
.name{position:sticky;left:0;z-index:2;padding:14px;background:var(--surface);overflow-wrap:anywhere}
p.name{max-width:90cqw}
.name strong{display:block;font-weight:600}.name span{display:block;font-size:13px;color:var(--muted);margin-top:5px}
.name span.active{color:var(--mint)}.name b{font-weight:600}
.lane{display:block;text-align:left;background:var(--band);border:none;padding:0;width:100%;border-radius:0}
.lane span{position:sticky;left:0;display:inline-block;padding:10px 14px;font-weight:600;max-width:90cqw;overflow-wrap:anywhere}
.lane small{margin-left:10px;color:var(--muted)}
.scale{position:sticky;top:0;z-index:4;background:var(--surface);color:var(--muted)}
.track{position:relative;min-height:56px;margin:0 16px}
.tick,.line{position:absolute;inset-block:0;border-left:1px solid var(--line);font-size:13px;white-space:nowrap;pointer-events:none}
.tick span:not([hidden]){display:block;padding:9px 6px}.line{border-left:1px dashed var(--mint)}
.line button{pointer-events:auto;position:absolute;min-height:26px;padding:2px 4px;border:none;font-weight:600;color:var(--mint);font-size:12px;max-width:10em;overflow:hidden;text-overflow:ellipsis}
.mark{position:absolute;display:grid;align-items:center;height:32px;min-height:0;transform:translateY(-50%);padding:0;border:none}
button[data-selected]{outline:1px solid var(--mint)}.point{width:28px;justify-items:center;transform:translate(-50%,-50%)}
i{display:inline-block;background:var(--mint);height:13px;width:13px;border-radius:50%;vertical-align:middle}
.square{background:var(--ink);border-radius:2px}.diamond{border-radius:2px;transform:rotate(45deg);border:2px solid var(--mint);background:var(--surface)}
.bar,.outline{width:100%;border-radius:8px;background:#69b5a8}.outline{background:transparent;border:2px dashed var(--mint)}
.past{opacity:.65}.past.dot{background:transparent;border:2px solid var(--mint)}
.row:focus-within .name,.row:has(.mark:hover) .name{background:var(--active)}
footer,output,.preview{font-size:13px;color:var(--muted);overflow-wrap:anywhere}footer{gap:16px;margin:16px 0 10px}
footer i{margin-right:7px}footer .bar,footer .outline{width:32px}output{display:block;min-height:1.5em}
@container(max-width:600px){section,button{font-size:13px}button{padding:6px 9px}.name{padding:10px}.name span{font-size:12px}}
`;

export function attachTimeline(svg, options = {}) {
  const data = svg.dataset;
  const initial = options.window ?? { start: Number(data.merlionWindowStart), end: Number(data.merlionWindowEnd) };
  // An automatically sized static SVG includes its final point. A viewer
  // window is half-open, so include that last day on the first mount too.
  if (!options.window && [...svg.querySelectorAll(".merlion-gantt-task")].some(el =>
    Number(el.dataset.merlionStart) === initial.end)) {
    initial.end = Math.min(MAX, initial.end + (initial.end % DAY ? 1 : DAY));
  }
  const { start: originalStart, end: originalEnd } = initial;
  if (!svg.parentNode || !data.merlionWindowStart || !Number.isSafeInteger(originalStart) ||
      !Number.isSafeInteger(originalEnd) || originalStart < MIN || originalEnd > MAX || originalStart >= originalEnd)
    throw new TypeError("Expected a mounted Merlion timeline with a valid UTC window");
  const { lanes, markers } = read(svg, options);
  const today = markers.find(m => m.id === options.today)?.a;
  const hidden = new Set(), collapsed = new Set();
  const format = fields => new Intl.DateTimeFormat(options.locale ?? "en-US", { timeZone: "UTC", ...fields }).format;
  const date = format({ month: "short", day: "numeric", year: "numeric" });
  const month = format({ month: "short" }), day = format({ month: "short", day: "numeric" });
  const stamp = t => t % DAY === 0 ? date(t) : new Date(t).toISOString();
  const host = document.createElement("div");
  const root = host.attachShadow({ mode: "open" });
  function add(parent, tag, cls, text) {
    const el = document.createElement(tag);
    el.className = cls;
    if (text != null) el.textContent = text;
    parent.append(el);
    return el;
  }
  function button(parent, text, name, fn) {
    const el = add(parent, "button", "", text);
    el.type = "button";
    el.setAttribute("aria-label", name);
    el.onclick = fn;
    return el;
  }
  add(root, "style", "", css);
  const section = add(root, "section", "");
  const filters = add(section, "div", "controls");
  const nav = add(section, "nav", "");
  nav.setAttribute("aria-label", "Timeline dates");
  const range = add(nav, "strong", "");
  range.setAttribute("aria-live", "polite");
  const controls = add(nav, "div", "group");

  const scroll = add(section, "div", "scroll");
  scroll.tabIndex = 0;
  scroll.setAttribute("role", "region");
  scroll.setAttribute("aria-label", "Scrollable timeline");
  const chart = add(scroll, "div", "chart");
  const legend = add(section, "footer", "");
  const panel = add(section, "output", "");
  const preview = add(section, "small", "preview");
  const dates = m => m.a === m.b ? stamp(m.a) : stamp(m.a) + " – " + stamp(m.b);
  let start = originalStart, end = originalEnd, period = 0, selected, active, inspected, pinned;
  const inside = t => start <= t && t < end;
  function center() {
    return inside(selected) ? selected : inside(today) ? today : start + Math.floor((end - start) / 2);
  }
  function change(a, b, months, focus) {
    const length = Math.min(MAX - MIN, b - a);
    start = clamp(a, MIN, MAX - length);
    end = start + length;
    period = months;
    selected = inside(focus) ? focus : undefined;
    draw(true);
  }
  function zoom(factor) {
    const focus = center();
    const unit = start % DAY || end % DAY ? 1 : DAY;
    const length = clamp(Math.round((end - start) * factor / unit) * unit, unit, MAX - MIN);
    const a = Math.floor(focus / unit) * unit - Math.floor(length / (2 * unit)) * unit;
    change(a, a + length, 0, focus);
  }
  function move(direction) {
    const a = period ? boundary(start, period, direction) : start + direction * (end - start);
    change(a, period ? boundary(a, period, 1) : a + end - start, period);
  }
  const prev = button(controls, "‹", "Previous period", () => move(-1));
  const presets = Object.entries(periods).map(([label, n]) => button(controls, label, label, () => {
    const focus = center();
    change(boundary(focus, n), boundary(focus, n, 1), n, focus);
  }));
  const next = button(controls, "›", "Next period", () => move(1));
  const zoomControls = add(controls, "div", "group");
  const minus = button(zoomControls, "−", "Zoom out", () => zoom(2));
  const plus = button(zoomControls, "+", "Zoom in", () => zoom(0.5));
  button(zoomControls, "Reset", "Reset date range", () => change(originalStart, originalEnd, 0));
  for (const lane of lanes.keys()) {
    const filter = button(filters, lane, lane, () => {
      if (!hidden.delete(lane)) hidden.add(lane);
      filter.setAttribute("aria-pressed", !hidden.has(lane));
      draw(false);
    });
    filter.setAttribute("aria-pressed", "true");
  }
  const inline = add(filters, "label", "");
  const check = add(inline, "input", "");
  check.type = "checkbox";
  check.checked = true;
  check.onchange = () => draw(false);
  inline.append(" Show dates");

  function inspect(mark, line, text) {
    if (inspected === mark) return;
    inspected = mark;
    active?.classList.remove("active");
    active = line;
    line?.classList.add("active");
    panel.textContent = text;
    if (!mark.href) return;
    const link = document.createElement("a");
    link.href = mark.href;
    if (!["https:", "http:", "mailto:"].includes(link.protocol)) return;
    if (mark.blank) {
      link.target = "_blank";
      link.rel = "noopener noreferrer";
    }
    link.textContent = "Open record";
    panel.append(link);
  }

  // Hover and focus can preview another mark without changing the selected link.
  function markButton(parent, caption, m, line, text) {
    const el = button(parent, caption, text, () => {
      pinned?.removeAttribute("data-selected");
      pinned = el;
      el.setAttribute("data-selected", "");
      selected = m.point ? m.at : Math.floor((Math.max(start, m.a) + Math.min(end, m.b)) / 2);
      preview.textContent = "";
      inspect(m, line, text);
    });
    el.dataset.id = m.id;
    const show = () => {
      if (!pinned) inspect(m, line, text);
      else preview.textContent = inspected === m ? "" : text;
    };
    el.onpointermove = event => { if (event.pointerType !== "touch") show(); };
    el.onfocus = show;
    el.onpointerleave = el.onblur = () => { preview.textContent = ""; };
    el.onkeydown = event => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        el.click();
        panel.querySelector("a")?.focus();
      }
    };
    return el;
  }

  function draw(recenter) {
    const x = scroll.scrollLeft, y = scroll.scrollTop;
    chart.replaceChildren();
    legend.replaceChildren();
    panel.textContent = "Focus or tap a mark for details.";
    active = inspected = pinned = null;
    preview.textContent = "";
    range.textContent = start % DAY || end % DAY ? `${stamp(start)} – ${stamp(end)} (end excluded)`
      : end - start === DAY ? date(start) : `${date(start)} – ${date(end - 1)}`;
    prev.disabled = start === MIN;
    next.disabled = end === MAX;
    plus.disabled = end - start <= (start % DAY || end % DAY ? 1 : DAY);
    minus.disabled = end - start === MAX - MIN;
    presets.forEach(el => el.setAttribute("aria-pressed", periods[el.textContent] === period));
    const { list, step, months } = ticks(start, end);
    const ratio = t => (t - start) / (end - start);
    const percent = t => ratio(t) * 100 + "%";
    const kinds = new Map();
    chart.style.minWidth = `calc(var(--col) + ${Math.max(700, list.length * 86 + 32)}px)`;
    function row(header) {
      const wrap = add(chart, "div", header ? "row scale" : "row");
      const name = add(wrap, "div", "name", header ? "Milestones" : "");
      const track = add(wrap, "div", "track");
      for (const t of list) {
        const tick = add(track, "div", "tick");
        tick.style.left = percent(t);
        if (!header) continue;
        const year = new Date(t).getUTCFullYear();
        const text = step ? day(t) : months >= 12 ? year :
          month(t) + (t === list[0] || new Date(t).getUTCMonth() === 0 ? " " + year : "");
        const caption = add(tick, "span", "", text);
        if (ratio(t) > 1 - 0.75 / list.length) caption.hidden = true;
      }
      let markerCount = 0;
      for (const m of markers) if (inside(m.a)) {
        const line = add(track, "div", "line");
        line.style.left = percent(m.a);
        if (header) {
          const text = [m.label, dates(m), m.detail].filter(Boolean).join(" · ");
          const label = markButton(line, m.label, m, null, text);
          label.style.top = 30 + 28 * markerCount++ + "px";
          if (ratio(m.a) > .8) label.style.transform = "translateX(-100%)";
        }
      }
      if (header) {
        const height = Math.max(56, 30 + markerCount * 28);
        track.style.minHeight = height + "px";
        scroll.style.scrollPaddingTop = height + 6 + "px";
      }
      return { name, track };
    }
    const scale = row(true).track;
    const width = scale.clientWidth || 668;
    let count = 0;
    for (const [lane, rows] of lanes) {
      if (hidden.has(lane)) continue;
      const visible = [];
      for (const { title, marks } of rows.values()) {
        const items = marks.filter(m => m.point ? inside(m.at) : m.a < end && m.b > start);
        if (items.length) visible.push({ title, items: items.sort((a,b) => a.at - b.at) });
      }
      if (!visible.length) continue;
      count++;
      const closed = collapsed.has(lane);
      const toggle = button(chart, "", lane + " lane", () => {
        if (!collapsed.delete(lane)) collapsed.add(lane);
        draw(false);
        chart.querySelectorAll(".lane")[index].focus({ preventScroll: true });
      });
      const index = count - 1;
      toggle.className = "lane";
      toggle.setAttribute("aria-expanded", !closed);
      const heading = add(toggle, "span", "", (closed ? "▸ " : "▾ ") + lane);
      add(heading, "small", "", visible.length);
      if (closed) continue;
      for (const { title, items } of visible) {
        const { name, track } = row(false);
        add(name, "strong", "", title);
        const edges = [], buttons = [];
        for (const m of items) {
          const when = dates(m);
          const line = check.checked ? add(name, "span", "") : null;
          if (line) {
            add(line, "b", "", m.kind);
            line.append(" · " + when);
          }
          const text = [...new Set([title, m.kind, m.label, when, m.detail].filter(Boolean))].join(" · ");
          const left = Math.max(0, ratio(m.at) * width);
          const right = Math.min(width, ratio(m.b) * width);
          const hit = m.point ? left - 14 : Math.min(left, width - 4);
          let level = edges.findIndex(edge => edge + 4 <= hit);
          if (level < 0) level = edges.length;
          edges[level] = m.point ? left + 14 : Math.max(right, hit + 4);
          const el = markButton(track, "", m, line, text);
          el.className = m.point ? "mark point" : "mark";
          el.style.left = m.point ? percent(m.at) : hit / width * 100 + "%";
          if (!m.point) el.style.width = (edges[level] - hit) / width * 100 + "%";
          const shape = m.shape + ((m.point ? m.at < today : m.b <= today) ? " past" : "");
          add(el, "i", shape);
          kinds.set(shape + "/" + m.kind, [shape, m.kind]);
          buttons.push([el, level]);
        }
        track.style.minHeight = Math.max(56, edges.length * 36 + 12) + "px";
        for (const [el, level] of buttons) el.style.top = `calc(50% + ${(level - (edges.length - 1) / 2) * 36}px)`;
      }
    }
    if (!count) add(chart, "p", "name", hidden.size === lanes.size ? "Select a lane to show dates." : "No dates in this period.");
    for (const [shape, kind] of kinds.values()) {
      const item = add(legend, "span", "");
      add(item, "i", shape);
      item.append(shape.includes(" past") ? "Past · " + kind : kind);
    }
    scroll.scrollTop = recenter ? 0 : y;
    // The track is relative to the sticky header, independent of the host's page position.
    const gutter = scale.previousElementSibling.offsetWidth;
    scroll.scrollLeft = recenter ? scale.offsetLeft + ratio(center()) * width -
      (scroll.clientWidth + gutter) / 2 : x;
  }
  section.onkeydown = event => {
    if (event.key === "Escape") {
      if (panel.contains(event.target)) pinned?.focus();
      pinned?.removeAttribute("data-selected");
      active?.classList.remove("active");
      selected = active = inspected = pinned = undefined;
      panel.replaceChildren();
      preview.textContent = "";
    }
  };
  svg.replaceWith(host);
  draw(true);
  // Repack overlapping marks when the host changes width.
  let width = scroll.clientWidth;
  const observer = new ResizeObserver(() => {
    if (width !== scroll.clientWidth) {
      width = scroll.clientWidth;
      draw(true);
    }
  });
  observer.observe(scroll);
  return () => {
    observer.disconnect();
    host.replaceWith(svg);
  };
}
