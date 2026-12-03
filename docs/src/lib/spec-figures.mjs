// @ts-check
// JSON spec examples in the guides. The Astro integration draws ```mermaid blocks; a
// guide's ```json block that holds a whole chart, layer map or architecture map spec is
// drawn here, through the same WASM build, and the drawing goes above the spec, so a
// guide for a JSON format shows the picture before the source as the Mermaid guides do.
// A block that is not such a spec stays code; a spec that does not render fails the
// build. Other pages, specs/ among them, keep every JSON block as code, fragments too.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { sep } from "node:path";
import { fileURLToPath } from "node:url";
import { svgToHast } from "@fractalboxdev/merlion-rehype/svg-hast";
import * as merlion from "@fractalboxdev/merlion-wasm";

/** A spec's version key, and the WASM function that draws it. */
export const SPEC_FORMATS = /** @type {const} */ ([
  ["chart", "renderChart"],
  ["layerMap", "renderLayerMap"],
  ["architecture", "renderArchitecture"],
]);

/** Render width, as for the integration's Mermaid diagrams (astro.config.mjs). */
const WIDTH = 720;

let ready = false;
/** The WASM package, initialised on first use. */
const wasm = () => {
  if (!ready) {
    merlion.initSync(readFileSync(createRequire(import.meta.url).resolve("@fractalboxdev/merlion-wasm/merlion.wasm")));
    ready = true;
  }
  return /** @type {Record<string, Function>} */ (/** @type {unknown} */ (merlion));
};

/**
 * The WASM function for a spec's source, or null when the source is not a whole spec.
 * @param {string} source
 */
export const formatOf = (source) => {
  let value;
  try {
    value = JSON.parse(source);
  } catch {
    return null;
  }
  if (value === null || typeof value !== "object" || Array.isArray(value)) return null;
  return SPEC_FORMATS.find(([key]) => key in value)?.[1] ?? null;
};

/** @param {any} node */
const jsonCode = (node) => {
  const kids = (node.children ?? []).filter((/** @type {any} */ c) => c.type === "element");
  const code = kids.length === 1 ? kids[0] : null;
  if (code?.tagName !== "code") return null;
  const c = code.properties?.className;
  const list = Array.isArray(c) ? c : typeof c === "string" ? c.split(/\s+/) : [];
  return list.includes("language-json") || code.data?.lang === "json" ? code : null;
};

/** @param {string} tagName @param {Record<string, unknown>} properties @param {any[]} children */
const el = (tagName, properties, children) => ({ type: "element", tagName, properties, children });

/** The guides' directory, as a path fragment. */
const GUIDES = `${sep}src${sep}content${sep}docs${sep}guides${sep}`;

/** Sätteri hast plugin, one instance per document. @param {{ fileURL?: URL }} [doc] */
export const specFigures = ({ fileURL } = {}) => {
  const inGuides = fileURL !== undefined && fileURLToPath(fileURL).includes(GUIDES);
  let n = 0;
  return {
    name: "spec-figures",
    element: {
      filter: ["pre"],
      /** @param {any} node @param {any} ctx */
      async visit(node, ctx) {
        if (!inGuides) return;
        const code = jsonCode(node);
        if (!code) return;
        const source = ctx.textContent(code);
        const render = formatOf(source);
        if (!render) return;
        const index = ++n;
        const res = wasm()[render](source, { width: WIDTH, idPrefix: `spec-${index}` });
        const at = node.position?.start?.line ? `:${node.position.start.line}` : "";
        if (typeof res.svg !== "string") {
          const why = res.diagnostics.map((/** @type {any} */ d) => `${d.code} ${d.message}`).join("; ");
          throw new Error(`spec-figures${at}: a ${render.slice(6)} spec did not render: ${why}`);
        }
        const graphic = svgToHast(res.svg);
        if (graphic === null) throw new Error(`spec-figures${at}: the SVG did not match the core's output grammar`);
        const title = JSON.parse(source).title;
        const figure = el("figure", { id: `spec-${index}`, className: ["merlion-figure"] }, [
          el("merlion-view", {}, [graphic]),
          ...(typeof title === "string" ? [el("figcaption", {}, [{ type: "text", value: title }])] : []),
        ]);
        ctx.replaceNode(node, el("div", { className: ["spec-example"] }, [figure, { ...node }]));
      },
    },
  };
};
