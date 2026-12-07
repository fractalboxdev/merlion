// @fractalboxdev/merlion-view/interact: click to highlight, collapse and hide, a detail popover
// and keyboard traversal for Merlion flowcharts in <merlion-view> (specs/interaction.md).
// The logic lives in interact-model.js; this layer reads the SVG and toggles classes. It never
// re-renders or touches the SVG's <style>, and clearing restores the SVG's markup exactly.
// The popover and the live region are the base element's (`tip`, `say`).
import { MerlionView } from "./merlion-view.js";
import { adjacency, focusSet, collapseSets, outOfView, clickAction, lines, nameOf, prefix, outline } from "./interact-model.js";

const V = "[data-merlion-interactive] ";
// Shared adopted-SVG controllers for the opt-in steps module.
export const diagrams = new WeakMap();
// Classes only this module sets need no scope.
const ACCENT = "var(--merlion-highlight,var(--merlion-accent,#0969da))";
// Rules for the SVG, added to the base element's light-DOM sheet.
MerlionView.style(`${V}:is(.merlion-node,.merlion-edge,.merlion-cluster-title){cursor:pointer}
${V}.merlion-node:hover,${V}:has(.merlion-primary) .merlion-edge.merlion-lit,.merlion-primary{--merlion-stroke:var(--merlion-highlight-stroke,2.5px)}
[data-merlion-state]${V}:is(.merlion-node,.merlion-edge):not(.merlion-lit),.merlion-stub:not(.merlion-lit){opacity:var(--merlion-dim-opacity,.2)}
.merlion-primary{--merlion-node-border:${ACCENT}}
.merlion-hidden{display:none}
.merlion-collapsed{--merlion-dash:4 3}
.merlion-badge{fill-opacity:.6}
.merlion-active{outline:2px solid ${ACCENT};outline-offset:3px}
@media (prefers-reduced-motion:no-preference){${V}:is(.merlion-node,.merlion-edge){transition:opacity .15s}}`);

// Label text of a <text> element as lines (specs/interaction.md#text-reconstruction).
const textOf = (t) =>
  lines(
    [...(t?.childNodes ?? [])].map((c) => ({
      t: c.textContent,
      y: c.hasAttribute?.("y"),
      j: c.dataset?.merlionJoin,
      d: c.classList?.contains("merlion-detail"),
    })),
  );

// Enclosing cluster groups, outermost first.
const clustersOf = (g) => {
  const a = [];
  while ((g = g.parentElement?.closest(".merlion-cluster"))) a.unshift(g);
  return a;
};

const title = (c) => c.querySelector(":scope>.merlion-cluster-title");
const id = (g) => g.dataset.merlionId;
const all = (el, sel) => [...el.querySelectorAll(sel)];
const toggle = (el, c, on) => el.classList.toggle(c, on);
// Two targets ({ n } or { e }) name the same element.
const same = (a, b) => a && b && a.n === b.n && a.e === b.e && a.c === b.c;

/** The extension: attaches to one host and SVG and returns its cleanup (specs/interaction.md#loading). */
export const interact = (host, svg) => {
  const edgeEls = all(svg, ".merlion-edge");
  // A chart has its own module (interact-chart.js).
  if (!svg.matches(".merlion:not(.merlion-chart)") || edgeEls.some((g) => !g.dataset.merlionFrom)) return;

  // Model, from data-merlion-* attributes and label text.
  const cls = all(svg, ".merlion-cluster").map((g) => ({ g, id: id(g), cl: clustersOf(g).map(id) }));
  const nodes = all(svg, ".merlion-node").map((g) => {
    const L = textOf(g.querySelector(".merlion-label"));
    const cs = clustersOf(g);
    return { g, els: [g], id: id(g), L, name: nameOf(L), path: cs.map((c) => nameOf(textOf(title(c)))), cl: cs.map(id) };
  });
  const edges = edgeEls.map((el) => {
    const p = el.querySelector(".merlion-edge-path");
    const me = p?.hasAttribute("marker-end");
    const ms = p?.hasAttribute("marker-start");
    return {
      el,
      from: el.dataset.merlionFrom,
      to: el.dataset.merlionTo,
      u: !me && !ms,
      g: me ? (ms ? "↔" : "→") : ms ? "←" : "—",
      label: nameOf(textOf(el.querySelector(".merlion-edge-text"))),
    };
  });
  const adj = adjacency(edges);
  // Steps repaint idle views only; a pin or preview keeps its popover and announcement.
  const model = { adj, nodes, edges, paint: () => shown() || paint() };
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const name = (k) => byId.get(k)?.name ?? k;
  const desc = svg.querySelector(":scope>desc")?.textContent.split("\n") ?? [];
  const [at, order] = outline(nodes, desc);
  nodes.forEach((n, i) => (n.line = desc[at[i]] ?? prefix(n)));

  // State, all in the viewer.
  let pin = null; // { n } or { e }, plus `path`
  let active = null; // the keyboard's current target
  let gone;
  const collapsed = new Set();
  const hidden = new Set();
  const badges = new Map();
  // Lit sets an extension supplies for a cluster the viewer cannot derive one for, by its
  // `data-merlion-id`: a sequence's fragments and boxes (specs/interaction.md#highlight-set).
  const groups = new Map();
  // The keyboard's walk: every node in outline order. A diagram type with more to say fills in the
  // model above — a sequence appends its messages and lights the activation bars of a lit
  // participant (specs/sequence.md#interaction), a state machine names its label-less states,
  // walks them in declaration order and lights what a composite holds (specs/state.md#interaction).
  // Each module loads for the SVG that carries its class only, so a page of flowcharts fetches
  // neither and this one stays inside its budget (specs/viewer.md#constraints).
  const walk = order.map((i) => ({ n: nodes[i].id }));
  const ext = svg.classList.contains("merlion-sequence")
    ? import("./interact-seq.js")
    : svg.classList.contains("merlion-state")
      ? import("./interact-state.js")
      : null;
  ext?.then(
    (m) => (
      m.default({ svg, nodes, edges, cls, desc, walk, groups, text: (el) => nameOf(textOf(el)), style: MerlionView.style }),
      paint()
    ),
  );

  // Shown: the pin, else the keyboard's target as a preview.
  const shown = () => pin ?? active;
  const elOf = (t) => (t.c ? groups.get(t.c).g : t.e >= 0 ? edges[t.e].el : byId.get(t.n).g);
  const away = (t) => outOfView(gone, t);
  const visible = () => walk.filter((t) => !away(t));

  host.toggleAttribute("data-merlion-interactive", true);
  let details;
  let disposed = false;
  if (nodes.some((n) => n.g.dataset.merlionDescription)) import("./interact-details.js").then((m) => {
    if (!disposed) details = m.fillDetails, paint();
  });

  // Popover content, built with textContent only (specs/interaction.md#content): a bold heading,
  // muted detail lines and cluster path, then outgoing and incoming edges with their labels.
  const fill = (t) => (pop) => {
    const add = (text, css = "") =>
      text && (Object.assign(pop.appendChild(document.createElement("div")), { textContent: text }).style.cssText = css);
    const lbl = (e) => (e.label ? ` [${e.label}]` : "");
    const e = edges[t.e];
    const n = byId.get(t.n);
    // A supplied group heads with its own line and says what it holds; it has no edge list.
    const c = groups.get(t.c);
    if (c) return add(c.line, "font-weight:600"), add(c.sub, "opacity:.7");
    // A message's outline line is its heading and its whole story: number, arrow and text.
    const ln = e?.line;
    // A state that draws no label heads with the name its kind reads as, never with its generated id.
    add(ln ?? (e ? `${name(e.from)} ${e.g} ${name(e.to)}` : nameOf(n.L.filter((l) => !l.d)) || n.name || n.id), "font-weight:600");
    if (e) return ln || add(e.label);
    const description = n.g.dataset.merlionDescription;
    if (description) return details?.(pop, n.g, n.name, description, () => {
      pin = active = null;
      paint();
      host.focus({ preventScroll: true });
    });
    for (const l of n.L) if (l.d) add(l.t, "opacity:.7");
    add(n.path.join(" / "), "opacity:.7");
    for (const e of edges) if (e.from === n.id) add(`${e.g} ${name(e.to)}${lbl(e)}`);
    for (const e of edges) if (e.to === n.id) add(`← ${name(e.from)}${lbl(e)}`);
  };

  const paint = () => {
    for (const el of all(svg, ".merlion-lit,.merlion-primary,.merlion-active"))
      el.classList.remove("merlion-lit", "merlion-primary", "merlion-active");
    if (active) elOf(active).classList.add("merlion-active");
    const t = shown();
    const f = t ? (t.c ? groups.get(t.c) : focusSet(adj, edges, t, t.path)) : model.step;
    host.toggleAttribute("data-merlion-state", !!f);
    host.tip(t && elOf(t), t && fill(t));
    if (!f) return;
    // An edge may end on a cluster (`A --> subgraph`): that end has no node group to light.
    for (const k of f.nodes) for (const el of byId.get(k)?.els ?? []) el.classList.add("merlion-lit");
    for (const i of f.edges) edges[i].el.classList.add("merlion-lit");
    if (!t) return;
    elOf(t).classList.add("merlion-primary");
    // The polite live region reads the target's outline line.
    const ln = (edges[t.e] ?? byId.get(t.n) ?? groups.get(t.c))?.line;
    const detail = byId.get(t.n)?.g.dataset.merlionDescription;
    if (ln) host.say(detail ? `${name(t.n)}. ${detail}` : ln);
  };

  // Hide and collapse (specs/interaction.md#hide-and-collapse): classes, plus a "+N" badge per collapsed cluster.
  const apply = () => {
    gone = collapseSets(nodes, cls, edges, collapsed, hidden);
    // Everything a node owns goes with it: a sequence's activation bars, a state's notes.
    for (const n of nodes) for (const el of n.els) toggle(el, "merlion-hidden", gone.nodes.has(n.id));
    edges.forEach((e, i) => {
      toggle(e.el, "merlion-hidden", gone.edges.get(i) === "hidden");
      toggle(e.el, "merlion-stub", gone.edges.get(i) === "stub");
    });
    for (const c of cls) {
      toggle(c.g, "merlion-hidden", gone.clusters.has(c.id));
      toggle(c.g, "merlion-collapsed", collapsed.has(c.id));
      const n = gone.count.get(c.id);
      // The badge is a run appended to the title, so it follows the title's text and colour.
      let b = badges.get(c);
      if (n && !b) {
        badges.set(c, (b = document.createElementNS(svg.namespaceURI, "tspan")));
        b.setAttribute("class", "merlion-badge");
        title(c.g).append(b);
      }
      if (n) b.textContent = ` +${n}`;
      else b?.remove(), badges.delete(c);
    }
    // The base shows its "Show all" control while this is set.
    host.toggleAttribute("data-merlion-hidden", !!(collapsed.size + hidden.size));
    if (pin && away(pin)) pin = null;
    if (active && away(active)) active = null;
    paint();
  };

  const showAll = () => {
    collapsed.clear();
    hidden.clear();
    apply();
  };

  // Gestures (specs/interaction.md#gestures): the base decides what is a tap, the model what it does.
  const onClick = (e) => {
    const t = e.target;
    const g = t.closest?.(".merlion-node");
    const inspect = g?.dataset.merlionDescription && !e.ctrlKey && !e.metaKey && !e.shiftKey && !e.altKey;
    if (inspect) e.preventDefault();
    if (!host.tap(e)) return;
    const eg = !g && t.closest?.(".merlion-edge");
    const target = g ? { n: id(g) } : eg && { e: edgeEls.indexOf(eg) };
    const a = clickAction({
      hit: t.closest?.(".merlion-cluster-title")
          ? "title"
          : t.closest?.("a") && !inspect
            ? "link"
            : g
              ? "node"
              : eg
                ? "edge"
                : "bg",
      same: same(pin, target) && (pin.path ? "path" : "pin"),
      shift: e.shiftKey,
      alt: e.altKey,
    });
    if (a === "none") return;
    active = null;
    if (a === "hide") hidden.add(target.n);
    else if (a === "collapse") {
      // A cluster the SVG names collapses; one an extension lit set covers pins instead. A cluster
      // that does both — a composite state, which holds members to hide and states to light —
      // collapses on a plain tap and pins on Alt, the key that already pins an edge. Shift is not
      // that key: a title is text, and Shift+click extends the selection, which is never a tap.
      // A cluster with neither does nothing, so a title that names no cluster never reaches the
      // collapsed set.
      const k = id(t.closest(".merlion-cluster"));
      if (groups.has(k) && (e.altKey || !groups.get(k).collapse)) pin = same(pin, { c: k }) ? null : { c: k };
      else if (k) collapsed.delete(k) || collapsed.add(k);
    } else pin = a === "clear" ? null : { ...target, path: a === "path" };
    apply();
  };

  // Keyboard (specs/interaction.md#keyboard-and-screen-readers). Capture phase: the base viewer
  // skips a key this consumes (defaultPrevented), and Shift + arrows still pan.
  const onKey = (e) => {
    const k = e.key;
    if (k !== "Escape" && e.composedPath().some((el) => el.getAttribute?.("part") === "tooltip")) return;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[k];
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const vis = visible();
    if (step) {
      const i = vis.findIndex((t) => same(t, active));
      active = vis[i < 0 ? (step > 0 ? 0 : vis.length - 1) : (i + step + vis.length) % vis.length];
    } else if (k === "Enter" && active) pin = same(pin, active) ? null : active;
    else if (k === "Escape" && (pin || active)) {
      pin = active = null;
      host.focus({ preventScroll: true });
    }
    else return;
    e.preventDefault();
    paint();
  };

  const on = (add) => {
    host[add]("click", onClick);
    host[add]("keydown", onKey, true);
    host[add]("merlion-show-all", showAll);
  };
  on("addEventListener");
  diagrams.set(host, model);
  apply();

  return () => {
    disposed = true;
    diagrams.delete(host);
    model.step = null;
    on("removeEventListener");
    pin = active = null;
    showAll();
    host.removeAttribute("data-merlion-interactive");
  };
};

MerlionView.extend(interact);
