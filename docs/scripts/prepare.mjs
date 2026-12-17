#!/usr/bin/env node
// Build inputs of the docs site that come from elsewhere in the repository. Runs
// before `astro dev` and `astro build`; everything it writes is gitignored.
//
//   1. public/merlion.wasm and public/merlion-wasm.js: the WASM build of
//      packages/merlion-wasm and its glue, served as static files for the playground,
//      which imports the glue at runtime (build the module first:
//      sh packages/merlion-wasm/scripts/build-wasm.sh).
//   2. src/content/docs/gallery/*.md: one Markdown page per source, generated from the
//      files themselves, so the fixtures stay the single source of every diagram:
//        - showcase: src/gallery/showcase.json
//        - roles: bench/fixtures/roles/two-tier-roles.mmd, inline and as standalone
//          light and dark renders with the site stylesheet baked in (public/gallery/)
//        - fixtures: every crates/merlion-render/tests/fixtures/flowcharts/*.mmd
//        - sequence: every crates/merlion-render/tests/fixtures/sequence/*.mmd
//        - state: every crates/merlion-render/tests/fixtures/state/*.mmd
//        - gantt: every crates/merlion-render/tests/fixtures/gantt/*.mmd
//        - quadrant: every crates/merlion-render/tests/fixtures/quadrant/*.mmd
//        - rings: every crates/merlion-render/tests/fixtures/rings/*.mmd
//        - compat: twelve curated diagrams of bench/corpus/compat/
//      Each diagram is a ```mermaid block, rendered at build time by the Merlion
//      integration like any other page.
//   3. src/generated/landing.json: the landing page's hero collage and gallery tiles,
//      src/gallery/landing.json with each fixture rendered to SVG through the WASM
//      build, Mermaid sources and chart, layer map and architecture specs alike.
//   4. src/generated/guides.json: the renders that open each format's guide,
//      src/gallery/guides.json rendered the same way, keyed by the guide's id.
//
//   node scripts/prepare.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { playgroundHref } from "@fractalboxdev/merlion-rehype/playground-link";

const DOCS = fileURLToPath(new URL("..", import.meta.url));
const REPO = join(DOCS, "..");
const WASM_DIR = join(REPO, "packages", "merlion-wasm");
const THEMES_CSS = join(REPO, "packages", "merlion-themes", "merlion-themes.css");
const SITE_CSS = join(DOCS, "src", "styles", "diagrams.css");
const FIXTURES = join(REPO, "crates", "merlion-render", "tests", "fixtures", "flowcharts");
const SEQUENCE = join(REPO, "crates", "merlion-render", "tests", "fixtures", "sequence");
const STATE = join(REPO, "crates", "merlion-render", "tests", "fixtures", "state");
const GANTT = join(REPO, "crates", "merlion-render", "tests", "fixtures", "gantt");
const QUADRANT = join(REPO, "crates", "merlion-render", "tests", "fixtures", "quadrant");
const RINGS = join(REPO, "crates", "merlion-render", "tests", "fixtures", "rings");
const COMPAT = join(REPO, "bench", "corpus", "compat");
const ROLES = join(REPO, "bench", "fixtures", "roles");
const SHOWCASE = join(DOCS, "src", "gallery", "showcase.json");
const LANDING = join(DOCS, "src", "gallery", "landing.json");
const GUIDES = join(DOCS, "src", "gallery", "guides.json");
const GENERATED = join(DOCS, "src", "generated");
const GALLERY = join(DOCS, "src", "content", "docs", "gallery");
const PUBLIC = join(DOCS, "public");

/** The playground page; diagrams link to it with their source (astro.config.mjs). */
export const PLAYGROUND = "/playground/";

/** The roles fixture shown in the roles section. */
export const ROLE_FIXTURES = ["two-tier-roles"];
/** The themes baked into its standalone renders. */
export const BAKED_THEMES = ["light", "dark"];

/** Compat diagrams chosen for range: size, subgraphs, classes and styles, edge labels. */
export const CURATED = [
  "demos-flowchart-01",
  "demos-flowchart-09",
  "demos-flowchart-13",
  "demos-flowchart-23",
  "demos-flowchart-31",
  "demos-flowchart-38",
  "demos-flowchart-62",
  "demos-flowchart-elk-01",
  "docs-flowchart-08",
  "e2e-dagre-7213-should-render-dagre-edges-with-right-angles-not-curves",
  "e2e-flowchart-redux-color-subgraphs-01",
  "e2e-v2-18-should-render-nested-subgraphs-with-edge-from-cluster-containing-extractable-subgraph",
];

/** `ci-pipeline` → `Ci pipeline`. */
const titleOf = (stem) => stem.charAt(0).toUpperCase() + stem.slice(1).replaceAll("-", " ");

const mmd = (dir) =>
  readdirSync(dir)
    .filter((n) => n.endsWith(".mmd"))
    .sort()
    .map((n) => ({ stem: basename(n, ".mmd"), source: readFileSync(join(dir, n), "utf8") }));

/** A fenced block whose fence is longer than any backtick run in the source. */
export const fence = (source, meta = "") => {
  const longest = Math.max(2, ...(source.match(/`+/g) ?? []).map((r) => r.length));
  const f = "`".repeat(longest + 1);
  const body = source.endsWith("\n") ? source : `${source}\n`;
  return `${f}mermaid${meta ? ` ${meta}` : ""}\n${body}${f}\n`;
};

/** Heading text safe in Markdown: no leading `#`, no inline markup characters. */
const heading = (s) => s.replace(/[`*_[\]<>]/g, "");

/** The gallery's sections, in sidebar order: `{ slug, title, description, intro, entries }`. */
export const gallerySections = () => {
  const showcase = JSON.parse(readFileSync(SHOWCASE, "utf8"));
  const roles = mmd(ROLES).filter((f) => ROLE_FIXTURES.includes(f.stem));
  return [
    {
      slug: "showcase",
      from: "docs/src/gallery/showcase.json",
      title: "Showcase",
      description: "Hand-written Merlion diagrams: a wide pipeline for the viewer, subgraphs, shapes and a titled request lifecycle.",
      intro:
        "Hand-written diagrams from `docs/src/gallery/showcase.json`. The wide pipeline renders at 1600 px (`width=1600` in its fence), wider than the page, so `<merlion-view>` shows its zoom controls.",
      entries: showcase.map((e) => ({
        title: e.title,
        source: e.source,
        meta: e.options?.width ? `width=${e.options.width}` : "",
      })),
    },
    {
      slug: "roles",
      from: "bench/fixtures/roles/",
      title: "Roles and stylesheet",
      description: "Built-in roles and site stylesheet roles on nodes, edges and clusters, inline and as standalone SVG with light and dark themes baked in.",
      intro: [
        "Classes are roles. `accent`, `ok`, `warn`, `danger`, `muted`, the dashed cluster `group` and the edges `failure` and `async` take their tones from the theme; `queue` and `senders` come from the site stylesheet `docs/src/styles/diagrams.css`, which pages link only as compiled CSS. The inline diagram follows the theme switch in the header; the two images are standalone SVGs with the light and dark themes baked in, so they keep their colours in any host.",
        "Source: `bench/fixtures/roles/`, shared with the stylesheet parity gate.",
      ].join("\n\n"),
      entries: roles.map((f) => ({
        title: titleOf(f.stem),
        source: f.source,
        baked: BAKED_THEMES.map((theme) => ({ theme, file: `/gallery/roles-${f.stem}-${theme}.svg` })),
      })),
    },
    {
      slug: "fixtures",
      from: "crates/merlion-render/tests/fixtures/flowcharts/",
      title: "Test fixtures",
      description: "Every flowchart fixture of the Merlion core's test suite, rendered at build time: shapes, edges, labels, subgraphs, styles and LLM-style repairs.",
      intro:
        "Every file in `crates/merlion-render/tests/fixtures/flowcharts/`, the inputs of the core's snapshot tests. Fixtures with deliberate mistakes (`llm-repairs`, `llm-typographic`, `llm-unquoted-labels`) render through the parser's repairs.",
      entries: mmd(FIXTURES).map((f) => ({ title: titleOf(f.stem), source: f.source })),
    },
    {
      slug: "sequence-diagrams",
      from: "crates/merlion-render/tests/fixtures/sequence/",
      title: "Sequence diagrams",
      description:
        "Every sequence diagram fixture of the Merlion core's test suite: loops, alternatives, critical sections, notes, boxes, actors and LLM-style repairs.",
      intro: [
        "Every file in `crates/merlion-render/tests/fixtures/sequence/`. Participants keep their source order, and every message, note and fragment sits where the source puts it, so a sequence repeats byte for byte without a layout hint.",
        "The five `llm-` sources carry the mistakes a language model makes, such as a message with no `:`, a fragment left open or a stray `end`, and render through the parser's repairs.",
      ].join("\n\n"),
      entries: mmd(SEQUENCE).map((f) => ({ title: titleOf(f.stem), source: f.source })),
    },
    {
      slug: "state-diagrams",
      from: "crates/merlion-render/tests/fixtures/state/",
      title: "State diagrams",
      description:
        "State diagram fixtures from the Merlion test suite: composite and concurrent states, choice, fork, join, notes, styles and LLM repairs.",
      intro: [
        "Every file in `crates/merlion-render/tests/fixtures/state/`. A `stateDiagram-v2` lowers to the same layered graph a flowchart uses, so these run through the seven layout phases with no engine of their own ([how it works](/how-it-works/state-lowering/)).",
        "The five `llm-` sources carry the mistakes a language model makes — `->` for `-->`, a transition label with no `:`, a composite state left open, a stray `}` — and render through the parser's repairs ([State diagrams](/guides/state-diagrams/#diagnostics)).",
      ].join("\n\n"),
      entries: mmd(STATE).map((f) => ({ title: titleOf(f.stem), source: f.source })),
    },
    {
      slug: "gantt-diagrams",
      from: "crates/merlion-render/tests/fixtures/gantt/",
      title: "Gantt diagrams",
      description: "Dated tasks, dependencies, sections and milestones from the Gantt acceptance fixtures.",
      intro: "Every file in `crates/merlion-render/tests/fixtures/gantt/`, rendered through the same core used by the CLI and WASM. [Gantt diagrams](/guides/gantt-diagrams/) explains the schedule and date rules.",
      entries: mmd(GANTT).map((f) => ({ title: titleOf(f.stem), source: f.source })),
    },
    {
      slug: "quadrant-charts",
      from: "crates/merlion-render/tests/fixtures/quadrant/",
      title: "Quadrant charts",
      description: "Points on four labelled quadrants, with roles, point styles and theme colours, from the quadrant chart fixtures.",
      intro: "Every file in `crates/merlion-render/tests/fixtures/quadrant/`, rendered through the same core used by the CLI and WASM. [Quadrant charts](/guides/quadrant-charts/) explains the syntax, styles and configuration.",
      entries: mmd(QUADRANT).map((f) => ({ title: titleOf(f.stem), source: f.source })),
    },
    {
      slug: "rings",
      from: "crates/merlion-render/tests/fixtures/rings/",
      title: "Rings",
      description: "Flowchart cycles drawn as rings: loops in subgraphs, linked loops, a twelve-month cycle and a cycle that opts out.",
      intro: "Every file in `crates/merlion-render/tests/fixtures/rings/`. A subgraph or a connected group that is exactly one cycle of 3 to 16 nodes draws as a ring, from plain Mermaid; [Rings](/guides/rings/) gives the rules.",
      entries: mmd(RINGS).map((f) => ({ title: titleOf(f.stem), source: f.source })),
    },
    {
      slug: "mermaid-corpus",
      from: "bench/corpus/compat/",
      title: "Mermaid corpus",
      description: "Twelve diagrams from the mermaid 12.0.0 compatibility corpus, rendered by Merlion: large graphs, nested subgraphs, classes and edge labels.",
      intro:
        "Twelve diagrams from `bench/corpus/compat/`, the benchmark's compatibility corpus drawn from the mermaid repository at tag `mermaid@12.0.0` (MIT; see `THIRD_PARTY_NOTICES.md`). They are chosen for range: size, nested subgraphs, classes and styles, edge labels.",
      entries: CURATED.map((stem) => ({
        title: stem,
        // Upstream mermaid demo fixtures include relative click targets (`flowchart.html#link-clicked`)
        // that resolve to 404 under /gallery/mermaid-corpus/; rewrite them to the Flowcharts guide.
        source: readFileSync(join(COMPAT, `${stem}.mmd`), "utf8").replaceAll(
          '"flowchart.html#link-clicked"',
          '"/guides/flowcharts/"',
        ),
      })),
    },
  ];
};

/** One gallery page as Markdown. */
export const galleryPage = (section, order) => {
  const parts = [
    "---",
    `title: ${JSON.stringify(section.title)}`,
    `description: ${JSON.stringify(section.description)}`,
    "editUrl: false",
    `sidebar: { order: ${order} }`,
    "---",
    "",
    "<!-- Generated by docs/scripts/prepare.mjs from the repository's fixture files. -->",
    "",
    section.intro,
    "",
  ];
  for (const e of section.entries) {
    parts.push(`## ${heading(e.title)}`, "", fence(e.source, e.meta));
    if (e.baked) {
      for (const b of e.baked) {
        parts.push(`![${e.title}, standalone with the ${b.theme} theme baked in](${b.file})`, "");
      }
    }
  }
  return parts.join("\n");
};

const galleryIndex = (sections) =>
  [
    "---",
    'title: "Gallery"',
    'description: "Every diagram of the Merlion gallery, rendered at build time by the Merlion Astro integration from the repository\'s fixture files."',
    "editUrl: false",
    "sidebar: { order: 0 }",
    "---",
    "",
    "<!-- Generated by docs/scripts/prepare.mjs. -->",
    "",
    "Every diagram in the gallery is a ```` ```mermaid ```` block that the Merlion Astro integration renders to inline SVG when the site builds; no Mermaid runtime reaches the page. Switch the theme in the header and the diagrams restyle through CSS alone. Ctrl/⌘ + wheel or pinch zooms a diagram, drag pans, double-click resets.",
    "",
    "| Section | Diagrams | Source |",
    "|---|---|---|",
    ...sections.map((s) => `| [${s.title}](/gallery/${s.slug}/) | ${s.entries.length} | \`${s.from}\` |`),
    "",
  ].join("\n");

/**
 * Render kinds: the label on a tile, what the author writes (`mermaid` text or a `json`
 * spec) and the WASM function that draws it.
 */
export const KINDS = {
  flowchart: { label: "Flowchart", source: "mermaid", render: "render" },
  sequence: { label: "Sequence", source: "mermaid", render: "render" },
  state: { label: "State", source: "mermaid", render: "render" },
  gantt: { label: "Gantt", source: "mermaid", render: "render" },
  quadrant: { label: "Quadrant", source: "mermaid", render: "render" },
  ring: { label: "Ring", source: "mermaid", render: "render" },
  chart: { label: "Chart", source: "json", render: "renderChart" },
  "layer-map": { label: "Layer map", source: "json", render: "renderLayerMap" },
  architecture: { label: "Architecture map", source: "json", render: "renderArchitecture" },
};

/** One manifest entry with its kind checked and its fixture read. */
const readEntry = (e, where) => {
  const kind = KINDS[e.kind];
  if (!kind) throw new Error(`${where}: unknown kind ${JSON.stringify(e.kind)}`);
  return { ...e, ...kind, kind: e.kind, source: kind.source, text: readFileSync(join(REPO, e.file), "utf8") };
};

/** The playground link for a manifest entry: Mermaid only, at the tile's width; else null. */
export const playgroundOf = (e) =>
  e.source === "mermaid" && !e.view ? playgroundHref(PLAYGROUND, { source: e.text, width: e.width ?? 560 }) : null;

/** Draws one entry; `error` names a failure. */
const drawEntry = (wasm, e, id) => {
  const width = e.width ?? 560;
  const res = wasm[e.render](e.text, { width, idPrefix: id, ...(e.view ? { view: e.view } : {}) });
  const error = res.svg === null ? `${e.file}: ${res.diagnostics.map((d) => `${d.code} ${d.message}`).join("; ")}` : null;
  return {
    kind: e.kind,
    label: e.label,
    source: e.source,
    title: e.title,
    file: e.file,
    href: e.href ?? null,
    playground: playgroundOf(e),
    size: e.size ?? null,
    svg: res.svg,
    error,
  };
};

/** The landing manifest, `{ hero, tiles }`, with each entry's source read and its kind checked. */
export const landingEntries = () => {
  const manifest = JSON.parse(readFileSync(LANDING, "utf8"));
  const read = (list, part) => list.map((e, i) => readEntry(e, `src/gallery/landing.json/${part}/${i}`));
  return { hero: read(manifest.hero, "hero"), tiles: read(manifest.tiles, "tiles") };
};

/** Renders the hero collage and every tile. */
export const renderLanding = (wasm) => {
  const { hero, tiles } = landingEntries();
  return {
    hero: hero.map((e, i) => drawEntry(wasm, e, `hero-${i}`)),
    tiles: tiles.map((e, i) => drawEntry(wasm, e, `landing-${i}`)),
  };
};

/** The showcase manifest: guide id to the entries that open that guide. */
export const showcaseEntries = () => {
  const manifest = JSON.parse(readFileSync(GUIDES, "utf8"));
  return Object.fromEntries(
    Object.entries(manifest).map(([id, list]) => [id, list.map((e, i) => readEntry(e, `src/gallery/guides.json/${id}/${i}`))]),
  );
};

/** Renders every guide's showcase. */
export const renderShowcase = (wasm) =>
  Object.fromEntries(
    Object.entries(showcaseEntries()).map(([id, list]) => [
      id,
      list.map((e, i) => drawEntry(wasm, e, `${id.split("/").pop()}-show-${i}`)),
    ]),
  );

const loadWasm = async () => {
  const file = join(WASM_DIR, "merlion.wasm");
  if (!existsSync(file)) throw new Error("no packages/merlion-wasm/merlion.wasm; run sh packages/merlion-wasm/scripts/build-wasm.sh");
  const wasm = await import(pathToFileURL(join(WASM_DIR, "index.js")).href);
  wasm.initSync(readFileSync(file));
  return { wasm, file };
};

/** The stylesheet the standalone renders bake: theme tokens, then the site's roles. */
export const bakeStylesheet = () => `${readFileSync(THEMES_CSS, "utf8")}\n${readFileSync(SITE_CSS, "utf8")}`;

const main = async () => {
  let loaded;
  try {
    loaded = await loadWasm();
  } catch (err) {
    console.error(`prepare: ${err.message}`);
    return 1;
  }
  const { wasm, file } = loaded;
  mkdirSync(PUBLIC, { recursive: true });
  copyFileSync(file, join(PUBLIC, "merlion.wasm"));
  copyFileSync(join(WASM_DIR, "index.js"), join(PUBLIC, "merlion-wasm.js"));

  let commit = process.env.WORKERS_CI_COMMIT_SHA || process.env.CF_PAGES_COMMIT_SHA || process.env.GITHUB_SHA || "";
  if (!commit) {
    try {
      commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: REPO, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
    } catch {
      commit = "";
    }
  }
  const marker = join(PUBLIC, "build.txt");
  if (commit) writeFileSync(marker, `${commit}\n`);
  else rmSync(marker, { force: true });

  const sections = gallerySections();
  rmSync(GALLERY, { recursive: true, force: true });
  mkdirSync(GALLERY, { recursive: true });
  writeFileSync(join(GALLERY, "index.md"), galleryIndex(sections));
  sections.forEach((s, i) => writeFileSync(join(GALLERY, `${s.slug}.md`), galleryPage(s, i + 1)));

  // Landing tiles, read by src/pages/index.astro; guide showcases, read by
  // src/components/MarkdownContent.astro.
  let failed = 0;
  const landing = renderLanding(wasm);
  const showcase = renderShowcase(wasm);
  for (const t of [...landing.hero, ...landing.tiles, ...Object.values(showcase).flat()].filter((t) => t.error)) {
    failed++;
    console.error(`prepare: ${t.error}`);
  }
  const strip = (list) => list.map(({ error, ...t }) => t);
  mkdirSync(GENERATED, { recursive: true });
  writeFileSync(join(GENERATED, "landing.json"), `${JSON.stringify({ hero: strip(landing.hero), tiles: strip(landing.tiles) })}\n`);
  writeFileSync(
    join(GENERATED, "guides.json"),
    `${JSON.stringify(Object.fromEntries(Object.entries(showcase).map(([id, list]) => [id, strip(list)])))}\n`,
  );

  // Standalone renders: the theme's literals baked in, Inter embedded.
  mkdirSync(join(PUBLIC, "gallery"), { recursive: true });
  for (const theme of BAKED_THEMES) {
    const c = wasm.compileStylesheet(bakeStylesheet(), { theme, strict: true });
    if (!c.palette) {
      console.error(`prepare: theme ${theme} did not compile: ${c.diagnostics.map((d) => d.code).join(", ")}`);
      return 1;
    }
    for (const e of sections.find((s) => s.slug === "roles").entries) {
      for (const b of e.baked.filter((x) => x.theme === theme)) {
        const res = wasm.render(e.source, { idPrefix: `baked-${theme}`, palette: c.palette, font: "embed" });
        if (res.svg === null) {
          failed++;
          console.error(`prepare: ${b.file}: ${res.diagnostics.map((d) => `${d.code} ${d.message}`).join("; ")}`);
          continue;
        }
        writeFileSync(join(PUBLIC, b.file), res.svg);
      }
    }
  }
  const total = sections.reduce((n, s) => n + s.entries.length, 0);
  console.log(`prepare: public/merlion.wasm, public/merlion-wasm.js; gallery: ${sections.length} pages, ${total} diagrams; landing: ${landing.hero.length} hero, ${landing.tiles.length} tiles; showcases: ${Object.keys(showcase).length} guides`);
  return failed ? 1 : 0;
};

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) process.exitCode = await main();
