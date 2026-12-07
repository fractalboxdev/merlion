// Host-bound scroll steps (specs/steps.md). The interaction module owns painting and pins.
import { MerlionView } from "./merlion-view.js";
import { diagrams } from "./interact.js";
import { focusSet } from "./interact-model.js";

/** Parse one attribute without consulting the DOM. Unknown target tokens remain for validation. */
export const parseStep = (text) => {
  const m = /^\s*([^\s:]+)\s*:\s*(\S[\s\S]*?)\s*$/.exec(text);
  if (!m) return null;
  const tokens = m[2].split(/\s+/);
  const mode = ["nodes", "path", "reveal", "all"].includes(tokens[0]) ? tokens.shift() : "set";
  if (mode === "all" ? tokens.length : mode === "reveal" ? tokens.length !== 1 || !/^\d+$/.test(tokens[0]) : mode === "path" ? tokens.length !== 1 : !tokens.length) return null;
  return { diagram: m[1], mode: mode === "nodes" ? "set" : mode, tokens };
};

/** Source-node selections and sequence indices share path mode's model and painter. */
export const stepSet = (step, ids, adj, edges, indices = []) => {
  const { mode, tokens } = step;
  const nodes = new Set();
  const lit = new Set();
  let invalid = false;
  if (mode === "all" || mode === "reveal") for (const id of ids) nodes.add(id);
  edges.forEach((e, i) => {
    if (mode === "all" || mode === "reveal" && indices[i] <= +tokens[0]) lit.add(i);
  });
  if (mode === "reveal") invalid = !indices.includes(+tokens[0]);
  if (mode === "set" || mode === "path") for (const key of tokens) {
    if (!ids.has(key)) { invalid = true; continue; }
    if (mode === "set") nodes.add(key);
    else {
      const f = focusSet(adj, edges, { n: key }, true);
      for (const n of f.nodes) nodes.add(n);
      for (const e of f.edges) lit.add(e);
    }
  }
  if (mode === "set") edges.forEach((e, i) => {
    if (nodes.has(e.from) && nodes.has(e.to)) lit.add(i);
  });
  return { nodes, edges: lit, invalid };
};

const warned = new Set();
const warn = (value) => {
  if (!warned.has(value)) warned.add(value), console.warn("Invalid Merlion step:", value);
};
const attribute = "data-merlion-step";
const triggerLine = () => innerHeight * (innerWidth <= 640 ? .75 : .55);
// Reveal changes only opacity and hit testing; a reader's pin restores ordinary highlighting.
MerlionView.style(`[data-merlion-reveal]:not(:has(.merlion-primary)) .merlion-edge:not(.merlion-lit){opacity:0;pointer-events:none}`);

export const steps = (host, svg) => {
  const model = diagrams.get(host);
  if (!model || !svg.matches(".merlion-flowchart,.merlion-sequence,.merlion-state")) return;
  const root = host.getRootNode();
  let observer, frame, current;
  const ids = new Set(model.nodes.map((n) => n.id));
  const indices = model.edges.map((e) => +e.el.dataset.merlionIndex);
  let entries = [];
  const update = () => {
    frame = 0;
    const next = entries.filter(([el]) => el.getBoundingClientRect().top <= triggerLine()).at(-1);
    if (next === current) return;
    current = next;
    model.step = next?.[1];
    host.toggleAttribute("data-merlion-reveal", !!next?.[2]);
    model.paint();
  };
  const schedule = () => { frame ||= requestAnimationFrame(update); };
  const resize = () => {
    observer?.disconnect();
    const line = triggerLine();
    observer = new IntersectionObserver(schedule, { rootMargin: `${-line}px 0px ${line - innerHeight + 1}px 0px` });
    for (const [el] of entries) observer.observe(el);
    schedule();
  };
  const start = () => {
    for (const el of root.querySelectorAll(`[${attribute}]`)) {
      const value = el.getAttribute(attribute);
      const step = parseStep(value);
      if (!step || root.getElementById(step.diagram)?.localName !== "merlion-view") { warn(value); continue; }
      if (step.diagram !== host.id) continue;
      const f = stepSet(step, ids, model.adj, model.edges, indices);
      const reveal = step.mode === "reveal";
      const invalid = f.invalid || reveal && !svg.classList.contains("merlion-sequence");
      if (invalid) warn(value);
      if (reveal && invalid) continue;
      entries.push([el, f, reveal]);
    }
    if (entries.length) {
      addEventListener("scroll", schedule, { passive: true });
      addEventListener("resize", resize);
      resize();
    }
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start, { once: true });
  else start();
  return () => {
    document.removeEventListener("DOMContentLoaded", start);
    removeEventListener("scroll", schedule);
    removeEventListener("resize", resize);
    observer?.disconnect();
    cancelAnimationFrame(frame);
    host.removeAttribute("data-merlion-reveal");
    model.step = null;
    if (diagrams.get(host) === model) model.paint();
  };
};

MerlionView.extend(steps);
