#!/usr/bin/env node
// Renders the standalone light and dark SVG assets embedded in README.md from the
// repository's own fixtures, theme tokens and Merlion mesh, through packages/merlion-wasm.
// Zero dependencies. Deterministic: running this script again produces identical bytes.
//
//   node scripts/render-readme-assets.mjs
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { eye, facets } from "../docs/src/lib/merlion-mesh.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const WASM_DIR = join(ROOT, "packages", "merlion-wasm");
const THEMES_CSS = join(ROOT, "packages", "merlion-themes", "merlion-themes.css");
const SITE_CSS = join(ROOT, "docs", "src", "styles", "diagrams.css");
const LANDING_MANIFEST = join(ROOT, "docs", "src", "gallery", "landing.json");
const OUT_DIR = join(ROOT, "docs", "assets", "readme");

/** GitHub README surface overrides so baked dark SVGs blend cleanly on GitHub Dark (#0d1117). */
const GITHUB_CSS = `
:root,
[data-theme="light"] {
  --merlion-bg: #ffffff;
  --merlion-fg: #1f2328;
  --merlion-surface: #f6f8fa;
}

[data-theme="dark"] {
  --merlion-bg: #0d1117;
  --merlion-fg: #e6edf3;
  --merlion-surface: #161b22;
}
`;

/** Hero card palette uses the card surface (#161b22 in dark) so edge cutouts match the card. */
const HERO_CARD_CSS = `
:root,
[data-theme="light"] {
  --merlion-bg: #ffffff;
  --merlion-fg: #1f2328;
  --merlion-surface: #f6f8fa;
}

[data-theme="dark"] {
  --merlion-bg: #161b22;
  --merlion-fg: #e6edf3;
  --merlion-surface: #1f2630;
}
`;

const RENDERERS = {
  flowchart: "render",
  sequence: "render",
  state: "render",
  gantt: "render",
  quadrant: "render",
  ring: "render",
  chart: "renderChart",
  "layer-map": "renderLayerMap",
  architecture: "renderArchitecture",
};

/**
 * Curated showcase diagrams shown in README.md — every fixture comes from
 * docs/src/gallery/landing.json so README and merlion.fractalbox.dev stay aligned.
 */
export const README_DIAGRAMS = [
  // Drawn from Mermaid (6 kinds, paired in 3 rows of 2)
  {
    id: "mermaid-flowchart",
    kind: "flowchart",
    file: "crates/merlion-render/tests/fixtures/flowcharts/microservices.mmd",
    width: 560,
    frame: { width: 560, height: 440, pad: 14 },
  },
  {
    id: "mermaid-sequence",
    kind: "sequence",
    file: "crates/merlion-render/tests/fixtures/sequence/checkout-order.mmd",
    width: 560,
    frame: { width: 560, height: 440, pad: 14 },
  },
  {
    id: "mermaid-ring",
    kind: "ring",
    file: "crates/merlion-render/tests/fixtures/rings/pdca.mmd",
    width: 520,
    frame: { width: 560, height: 400, pad: 14 },
  },
  {
    id: "mermaid-state",
    kind: "state",
    file: "crates/merlion-render/tests/fixtures/state/media-player.mmd",
    width: 520,
    frame: { width: 560, height: 400, pad: 14 },
  },
  {
    id: "mermaid-gantt",
    kind: "gantt",
    file: "crates/merlion-render/tests/fixtures/gantt/calendar.mmd",
    width: 560,
    frame: { width: 560, height: 370, pad: 14 },
  },
  {
    id: "mermaid-quadrant",
    kind: "quadrant",
    file: "crates/merlion-render/tests/fixtures/quadrant/campaigns.mmd",
    width: 520,
    frame: { width: 560, height: 370, pad: 14 },
  },

  // Drawn from a JSON spec (Architecture map, Data charts, Layer map)
  {
    id: "json-architecture",
    kind: "architecture",
    file: "crates/merlion-render/tests/fixtures/architecture/ecosystem.json",
    width: 920,
    frame: null,
  },
  {
    id: "json-chart-bars",
    kind: "chart",
    file: "crates/merlion-render/tests/fixtures/chart/grouped-bars.json",
    width: 520,
    frame: { width: 560, height: 340, pad: 14 },
  },
  {
    id: "json-chart-donut",
    kind: "chart",
    file: "crates/merlion-render/tests/fixtures/chart/arc-ownership.json",
    width: 520,
    frame: { width: 560, height: 340, pad: 14 },
  },
  {
    id: "json-chart-range",
    kind: "chart",
    file: "crates/merlion-render/tests/fixtures/chart/area-range.json",
    width: 520,
    frame: { width: 560, height: 340, pad: 14 },
  },
  {
    id: "json-chart-dumbbell",
    kind: "chart",
    file: "crates/merlion-render/tests/fixtures/chart/dumbbell.json",
    width: 520,
    frame: { width: 560, height: 340, pad: 14 },
  },
  {
    id: "json-layer-map",
    kind: "layer-map",
    file: "crates/merlion-render/tests/fixtures/layer-map/platform.json",
    width: 860,
    frame: null,
  },
];

const HERO_THEMES = {
  light: {
    bgStart: "#ffffff",
    bgEnd: "#f4f6fc",
    border: "#d0d7de",
    cardBg: "#ffffff",
    cardBorder: "#d0d7de",
    shadowColor: "#0f172a",
    shadowOpacity: "0.10",
    brand: "#3b5bdb",
    title: "#1f2328",
    sub: "#57606a",
    pillBg: "#eef2ff",
    pillBorder: "#c7d2fe",
    pillText: "#364fc7",
    meshColor: "#3b5bdb",
    meshOpacity: "0.14",
  },
  dark: {
    bgStart: "#0d1117",
    bgEnd: "#131926",
    border: "#30363d",
    cardBg: "#161b22",
    cardBorder: "#30363d",
    shadowColor: "#000000",
    shadowOpacity: "0.45",
    brand: "#748ffc",
    title: "#f0f6fc",
    sub: "#9198a1",
    pillBg: "#1c2438",
    pillBorder: "#36466b",
    pillText: "#91a7ff",
    meshColor: "#748ffc",
    meshOpacity: "0.19",
  },
};

const escapeXmlAttr = (s) =>
  s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");

/** Locates the opening `<svg ...>` tag, tolerating leading XML declarations or comments. */
const matchRootSvg = (svg) => {
  const m = /<svg\b[^>]*>/.exec(svg);
  if (!m) throw new Error("malformed svg: missing <svg> root tag");
  return { start: m.index, end: m.index + m[0].length, tag: m[0] };
};

/** Turns a standalone Merlion `<svg ...>` into a nested `<svg>` positioned at `(x, y, w, h)`. */
const nestSvg = (svg, x, y, width, height) => {
  const { end, tag } = matchRootSvg(svg);
  const open = tag
    .slice(0, -1)
    .replace(/\s+(?:xmlns|x|y|width|height|style|preserveAspectRatio|role|aria-label|aria-labelledby)="[^"]*"/g, "");
  return `${open} x="${x}" y="${y}" width="${width}" height="${height}" preserveAspectRatio="xMidYMid meet">${svg.slice(end)}`;
};

/**
 * Sets explicit pixel `width` and `height` from `viewBox` on an unframed standalone SVG so
 * `<img>` inside GitHub's `table { width: max-content; max-width: 100% }` keeps its intrinsic size.
 */
const withIntrinsicSize = (svg) => {
  const { start, end, tag } = matchRootSvg(svg);
  const vb = /\bviewBox="[^"]*?\s+([\d.]+)\s+([\d.]+)"/.exec(tag);
  if (!vb) throw new Error("malformed svg: missing viewBox dimensions");
  const w = Math.ceil(Number(vb[1]));
  const h = Math.ceil(Number(vb[2]));
  const open = tag.slice(0, -1).replace(/\s+(?:width|height|style)="[^"]*"/g, "");
  return `${svg.slice(0, start)}${open} width="${w}" height="${h}">${svg.slice(end)}\n`;
};

/** Wraps a rendered Merlion SVG inside a uniform-aspect viewport so 2-column GitHub cells align cleanly. */
const frameSvg = (svg, frame, title) => {
  const { width, height, pad } = frame;
  const inner = nestSvg(svg, pad, pad, width - pad * 2, height - pad * 2);
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}" role="img" aria-label="${escapeXmlAttr(title)}">`,
    inner,
    `</svg>`,
    "",
  ].join("\n");
};

/** Composes the GitHub hero banner: display typography + 3-card collage + Merlion mesh watermark. */
const buildHeroSvg = (heroCards, theme) => {
  const t = HERO_THEMES[theme];
  const W = 1040;
  const H = 390;

  // Low-poly Merlion mesh sitting softly along the bottom edge between the copy and the collage.
  const meshPolys = facets
    .map((f) => `<polygon points="${f.points}" fill-opacity="${f.shade}" vector-effect="non-scaling-stroke"/>`)
    .join("");
  const mesh = `<g transform="translate(320, 266) scale(0.295)" fill="${t.meshColor}" stroke="${t.meshColor}" stroke-width="0.95" stroke-linejoin="round" opacity="${t.meshOpacity}" aria-hidden="true">${meshPolys}<polygon points="${eye}" stroke="none"/></g>`;

  // Three overlapping tilted cards matching docs/src/pages/index.astro (.hero-card--1..3).
  const layout = [
    { x: 520, y: 34, w: 332, h: 162, rot: -2.8, pad: 10 },
    { x: 762, y: 66, w: 236, h: 242, rot: 2.8, pad: 10 },
    { x: 556, y: 186, w: 284, h: 174, rot: -1.0, pad: 10 },
  ];

  const cards = heroCards
    .map((svg, i) => {
      const c = layout[i];
      const cx = c.x + c.w / 2;
      const cy = c.y + c.h / 2;
      const nested = nestSvg(svg, c.x + c.pad, c.y + c.pad, c.w - c.pad * 2, c.h - c.pad * 2);
      return [
        `<g transform="rotate(${c.rot} ${cx} ${cy})">`,
        `  <rect x="${c.x}" y="${c.y}" width="${c.w}" height="${c.h}" rx="12" fill="${t.cardBg}" stroke="${t.cardBorder}" stroke-width="1" filter="url(#hero-shadow)"/>`,
        `  ${nested}`,
        `</g>`,
      ].join("\n");
    })
    .join("\n");

  const font = `-apple-system, BlinkMacSystemFont, "Segoe UI", Inter, ui-sans-serif, system-ui, sans-serif`;

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="Merlion — Diagrams and charts, drawn as plain SVG">
<defs>
  <linearGradient id="hero-bg" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0%" stop-color="${t.bgStart}"/>
    <stop offset="100%" stop-color="${t.bgEnd}"/>
  </linearGradient>
  <clipPath id="hero-clip">
    <rect x="0.5" y="0.5" width="${W - 1}" height="${H - 1}" rx="16"/>
  </clipPath>
  <filter id="hero-shadow" x="-25%" y="-25%" width="150%" height="160%">
    <feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="${t.shadowColor}" flood-opacity="${t.shadowOpacity}"/>
  </filter>
</defs>
<g clip-path="url(#hero-clip)">
  <rect x="0.5" y="0.5" width="${W - 1}" height="${H - 1}" rx="16" fill="url(#hero-bg)"/>
  ${mesh}
  <g font-family='${font}'>
    <rect x="44" y="48" width="84" height="26" rx="13" fill="${t.pillBg}" stroke="${t.pillBorder}" stroke-width="1"/>
    <text x="86" y="65.5" text-anchor="middle" font-size="13" font-weight="600" letter-spacing="0.02em" fill="${t.pillText}">Merlion</text>
    <text x="44" y="132" font-size="42" font-weight="700" letter-spacing="-0.03em" fill="${t.title}">Diagrams and charts,</text>
    <text x="44" y="180" font-size="42" font-weight="700" letter-spacing="-0.03em" fill="${t.title}">drawn as plain SVG</text>
    <text x="44" y="218" font-size="15.5" fill="${t.sub}">Flowcharts, sequence, state, Gantt, quadrant and rings from</text>
    <text x="44" y="240" font-size="15.5" fill="${t.sub}">Mermaid — plus data charts, layer maps and architecture</text>
    <text x="44" y="262" font-size="15.5" fill="${t.sub}">maps from JSON specs. Zero runtime dependencies.</text>
    <text x="44" y="330" font-size="14" font-weight="600" fill="${t.brand}">merlion.fractalbox.dev  &#8594;</text>
  </g>
  ${cards}
</g>
<rect x="0.5" y="0.5" width="${W - 1}" height="${H - 1}" rx="16" fill="none" stroke="${t.border}" stroke-width="1"/>
</svg>
`;
};

const loadWasm = async () => {
  const file = join(WASM_DIR, "merlion.wasm");
  if (!existsSync(file)) throw new Error("no packages/merlion-wasm/merlion.wasm; run sh packages/merlion-wasm/scripts/build-wasm.sh");
  const wasm = await import(pathToFileURL(join(WASM_DIR, "index.js")).href);
  wasm.initSync(readFileSync(file));
  return wasm;
};

const compilePalette = (wasm, overrideCss, theme) => {
  const css = `${readFileSync(THEMES_CSS, "utf8")}\n${readFileSync(SITE_CSS, "utf8")}\n${overrideCss}`;
  const res = wasm.compileStylesheet(css, { theme, strict: true });
  if (!res.palette) {
    throw new Error(`theme ${theme} did not compile: ${res.diagnostics.map((d) => `${d.code} ${d.message}`).join("; ")}`);
  }
  return res.palette;
};

const renderOne = (wasm, entry, idPrefix, palette) => {
  const fn = RENDERERS[entry.kind];
  if (!fn) throw new Error(`unknown kind: ${entry.kind}`);
  const src = readFileSync(join(ROOT, entry.file), "utf8");
  // Standalone <img> embeds have no merlion-font.css; `system` pads boxes for OS fallback fonts.
  const res = wasm[fn](src, { width: entry.width, idPrefix, palette, font: "system" });
  if (!res.svg) {
    throw new Error(`${entry.file}: ${res.diagnostics.map((d) => `${d.code} ${d.message}`).join("; ")}`);
  }
  return res.svg;
};

const main = async () => {
  const wasm = await loadWasm();
  const landing = JSON.parse(readFileSync(LANDING_MANIFEST, "utf8"));
  const titleByFile = new Map(landing.tiles.map((t) => [t.file, t.title]));

  rmSync(OUT_DIR, { recursive: true, force: true });
  mkdirSync(OUT_DIR, { recursive: true });

  let count = 0;
  let totalBytes = 0;

  for (const theme of ["light", "dark"]) {
    const heroPalette = compilePalette(wasm, HERO_CARD_CSS, theme);
    const heroCards = landing.hero.map((entry, i) => renderOne(wasm, entry, `hero-${i}`, heroPalette));
    const heroSvg = buildHeroSvg(heroCards, theme);
    writeFileSync(join(OUT_DIR, `hero-${theme}.svg`), heroSvg);
    count++;
    totalBytes += Buffer.byteLength(heroSvg);

    const tilePalette = compilePalette(wasm, GITHUB_CSS, theme);
    for (const d of README_DIAGRAMS) {
      const raw = renderOne(wasm, d, `rm-${d.id}`, tilePalette);
      const title = titleByFile.get(d.file) ?? d.id;
      const out = d.frame ? frameSvg(raw, d.frame, title) : withIntrinsicSize(raw);
      writeFileSync(join(OUT_DIR, `${d.id}-${theme}.svg`), out);
      count++;
      totalBytes += Buffer.byteLength(out);
    }
  }

  console.log(`render-readme-assets: wrote ${count} SVGs (${(totalBytes / 1024).toFixed(1)} KiB) to docs/assets/readme/`);
};

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  await main();
}
