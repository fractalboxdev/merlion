import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { CURATED, KINDS, fence, galleryPage, gallerySections, landingEntries, playgroundOf, showcaseEntries } from "../scripts/prepare.mjs";
import { readPlaygroundHash } from "@fractalboxdev/merlion-rehype/playground-read";
import { formatOf } from "../src/lib/spec-figures.mjs";
import { check, relativeLinks } from "../../scripts/check-docs-alignment.mjs";
import { README_DIAGRAMS } from "../../scripts/render-readme-assets.mjs";
import { headingAndLead, specHref, specId, SPECS_BASE } from "../src/lib/specs.mjs";

const mmd = (dir) => readdirSync(new URL(dir, import.meta.url)).filter((n) => n.endsWith(".mmd"));
const fixtures = mmd("../../crates/merlion-render/tests/fixtures/flowcharts/");
const stateFixtures = mmd("../../crates/merlion-render/tests/fixtures/state/");
const ganttFixtures = mmd("../../crates/merlion-render/tests/fixtures/gantt/");
const quadrantFixtures = mmd("../../crates/merlion-render/tests/fixtures/quadrant/");
const sequenceFixtures = mmd("../../crates/merlion-render/tests/fixtures/sequence/");
const ringFixtures = mmd("../../crates/merlion-render/tests/fixtures/rings/");

test("the gallery lists the showcase, roles, all diagram fixtures and twelve compat diagrams", () => {
  const sections = gallerySections();
  const by = (slug) => sections.find((s) => s.slug === slug).entries;
  assert.deepEqual(
    sections.map((s) => s.slug),
    ["showcase", "roles", "fixtures", "sequence-diagrams", "state-diagrams", "gantt-diagrams", "quadrant-charts", "rings", "mermaid-corpus"],
  );
  assert.equal(by("fixtures").length, fixtures.length);
  assert.equal(by("sequence-diagrams").length, sequenceFixtures.length);
  for (const e of by("sequence-diagrams")) assert.match(e.source, /^(---[\s\S]*?---\n)?(%%.*\n)*sequenceDiagram\b/m, e.title);
  assert.equal(by("rings").length, ringFixtures.length);
  assert.equal(by("state-diagrams").length, stateFixtures.length);
  assert.equal(by("gantt-diagrams").length, ganttFixtures.length);
  for (const e of by("gantt-diagrams")) assert.match(e.source, /^(---[\s\S]*?---\n)?gantt\b/, e.title);
  assert.equal(by("quadrant-charts").length, quadrantFixtures.length);
  for (const e of by("quadrant-charts")) assert.match(e.source, /^(---[\s\S]*?---\n)?(%%\{.*\}%%\n)?quadrantChart\b/, e.title);
  // Every state entry is a state diagram, headed by the fixture's stem.
  for (const e of by("state-diagrams")) assert.match(e.source, /^(---[\s\S]*?---\n)?stateDiagram(-v2)?\b/, e.title);
  assert.equal(CURATED.length, 12);
  assert.equal(by("mermaid-corpus").length, 12);
  for (const s of sections) for (const e of s.entries) assert.ok(e.source.length > 0, e.title);
  const wide = by("showcase").find((e) => /wide pipeline/i.test(e.title));
  assert.equal(wide.meta, "width=1600");
  const [roles] = by("roles");
  for (const line of ["class cron accent", "class e2 failure", "class e1 async", "class wf group", "class q queue", "class consumers senders"]) {
    assert.ok(roles.source.includes(line), line);
  }
  assert.deepEqual(
    roles.baked.map((b) => b.theme),
    ["light", "dark"],
  );
});

test("a fence is longer than any backtick run in the source, so a fixture holding ``` stays one block", () => {
  assert.equal(fence("flowchart LR\n  a --> b\n"), "```mermaid\nflowchart LR\n  a --> b\n```\n");
  const inner = "```mermaid\nflowchart TD\n  A --> B\n```\n";
  assert.ok(fence(inner).startsWith("````mermaid\n"));
  assert.match(fence("x", "width=1600"), /^```mermaid width=1600\n/);
  const page = galleryPage({ title: "T", description: "D", intro: "I", entries: [{ title: "a `b`", source: "x" }] }, 1);
  assert.match(page, /^## a b$/m);
});

test("specs: README is its directory's index, titles and descriptions come from the file", () => {
  assert.equal(specId({ entry: "reference/specs/README.md", data: {} }), "reference/specs");
  assert.equal(specId({ entry: "reference/specs/adr/0009-stylesheet.md", data: {} }), "reference/specs/adr/0009-stylesheet");
  assert.equal(specId({ entry: "index.md", data: {} }), "index");
  const { title, lead } = headingAndLead("# `<merlion-view>`\n\nA custom element that adds pan.\nSecond line.\n\n## Next\n");
  assert.equal(title, "<merlion-view>");
  assert.equal(lead, "A custom element that adds pan. Second line.");
});

test("specs: relative links become site URLs, or GitHub URLs outside specs/", () => {
  const specs = new URL("../../specs/", import.meta.url).pathname;
  const from = join(specs, "layout.md");
  assert.equal(specHref("architecture.md#boundaries", from), `${SPECS_BASE}architecture/#boundaries`);
  assert.equal(specHref("adr/0004-layout-implementation.md", from), `${SPECS_BASE}adr/0004-layout-implementation/`);
  assert.equal(specHref("adr/", from), `${SPECS_BASE}adr/`);
  assert.equal(specHref("README.md", from), SPECS_BASE);
  assert.equal(specHref("research/", from), "https://github.com/fractalboxdev/merlion/tree/main/specs/research");
  assert.equal(specHref("../bench/README.md#stylesheet-parity", from), "https://github.com/fractalboxdev/merlion/blob/main/bench/README.md#stylesheet-parity");
  assert.equal(specHref("https://example.com/", from), null);
  assert.equal(specHref("#options", from), null);
});

test("the alignment check passes on the repository and fails on a drifted README", () => {
  const root = new URL("../../", import.meta.url).pathname;
  const gs = join(root, "docs/src/content/docs/getting-started.md");
  const overview = join(root, "docs/src/content/docs/overview.md");
  assert.deepEqual(check(join(root, "README.md"), gs, overview), []);

  const dir = mkdtempSync(join(tmpdir(), "merlion-align-"));
  try {
    const readme = join(dir, "README.md");
    const drifted = `${readFileSync(join(root, "README.md"), "utf8")
      .replace("cargo install --locked --git https://github.com/fractalboxdev/merlion merlion-cli\necho", "cargo install --git https://github.com/fractalboxdev/merlion merlion-cli\necho")
      .replace("(specs/README.md)", "(specs/missing.md)")
      .replace("docs/assets/readme/hero-dark.svg", "docs/assets/readme/missing-dark.svg")}\n## Guarantees\n\n| Property | Contract |\n|---|---|\n| Fit | The layout takes |\n`;
    writeFileSync(readme, drifted);
    const problems = check(readme, gs, overview);
    assert.ok(problems.some((p) => /Quick start block "cargo install --git https:\/\/github\.com\/fractalboxdev\/merlion merlion-cli"/.test(p)), problems.join("\n"));
    assert.ok(problems.some((p) => /missing file specs\/missing\.md/.test(p)), problems.join("\n"));
    assert.ok(problems.some((p) => /missing file docs\/assets\/readme\/missing-dark\.svg/.test(p)), problems.join("\n"));
    assert.ok(problems.some((p) => /Guarantees table differs/.test(p)), problems.join("\n"));
    assert.ok(!existsSync(join(dir, "specs")));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("relativeLinks strips queries and fragments and handles HTML href, src and srcset", () => {
  const sample = [
    "[doc](docs/README.md?plain=1#top)",
    "<a href=\"docs/a,b.md?x=1\">comma</a>",
    "<a href=\"docs/it's.md\">quote</a>",
    "<a href=\"?tab=readme\">query-only</a>",
    "<img src=\"docs/my file.svg?raw=1\" />",
    "<source srcset=\"docs/a.svg 1x, docs/b.svg?v=2 2x, https://example.com/c.svg 3x\" />",
  ].join("\n");
  assert.deepEqual(relativeLinks(sample), [
    "docs/README.md",
    "docs/a,b.md",
    "docs/it's.md",
    "docs/my file.svg",
    "docs/a.svg",
    "docs/b.svg",
  ]);
});

test("every README showcase asset comes from landing.json, has light and dark SVGs, and is embedded with no orphans", () => {
  const root = new URL("../../", import.meta.url).pathname;
  const { tiles } = landingEntries();
  const tileFiles = new Set(tiles.map((t) => t.file));
  const expected = new Set(["hero-light.svg", "hero-dark.svg"]);
  for (const d of README_DIAGRAMS) {
    assert.ok(tileFiles.has(d.file), `${d.id}: ${d.file} is not in landing.json`);
    expected.add(`${d.id}-light.svg`);
    expected.add(`${d.id}-dark.svg`);
  }
  const onDisk = new Set(readdirSync(join(root, "docs/assets/readme")).filter((f) => f.endsWith(".svg")));
  assert.deepEqual([...onDisk].sort(), [...expected].sort());
  const referenced = new Set(relativeLinks(readFileSync(join(root, "README.md"), "utf8")));
  for (const f of expected) {
    assert.ok(referenced.has(`docs/assets/readme/${f}`), `README.md does not embed docs/assets/readme/${f}`);
  }
});

/** Starlight's heading id for plain heading text. */
const slugOf = (text) =>
  text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s-]/gu, "")
    .trim()
    .replace(/\s+/g, "-");

test("the landing tiles cover every kind, Mermaid first, and link to pages and headings that exist", () => {
  const { hero, tiles } = landingEntries();
  assert.equal(hero.length, 3);
  for (const h of hero) assert.ok(h.text.length > 0 && !tiles.some((t) => t.file === h.file), h.file);
  assert.ok(tiles.length >= 12, `${tiles.length} tiles`);
  for (const kind of Object.keys(KINDS)) assert.ok(tiles.some((t) => t.kind === kind), kind);
  const firstJson = tiles.findIndex((t) => t.source === "json");
  assert.ok(tiles.slice(firstJson).every((t) => t.source === "json"), "Mermaid tiles come first");
  assert.equal(new Set(tiles.map((t) => t.file)).size, tiles.length, "no fixture repeats");
  const sections = gallerySections();
  const docs = new URL("../src/content/docs/", import.meta.url);
  for (const t of tiles) {
    assert.ok(KINDS[t.kind], t.title);
    assert.ok(t.text.length > 0, t.file);
    assert.match(t.href, /^\/[a-z0-9/-]*\/(#[a-z0-9-]+)?$/, t.href);
    const [path, anchor] = t.href.split("#");
    const gallery = /^\/gallery\/([a-z-]+)\/$/.exec(path);
    if (gallery) {
      const section = sections.find((s) => s.slug === gallery[1]);
      assert.ok(section, t.href);
      if (anchor) assert.ok(section.entries.some((e) => slugOf(e.title) === anchor), t.href);
      continue;
    }
    const file = new URL(`${path.slice(1, -1)}.md`, docs);
    assert.ok(existsSync(file), t.href);
    if (anchor) {
      const headings = readFileSync(file, "utf8").match(/^#{2,4} .+$/gm) ?? [];
      assert.ok(headings.some((h) => slugOf(h.replace(/^#+ /, "")) === anchor), t.href);
    }
  }
});

test("every format guide opens with a showcase of fixtures", () => {
  const showcases = showcaseEntries();
  const docs = new URL("../src/content/docs/", import.meta.url);
  const formats = [
    "flowcharts",
    "sequence-diagrams",
    "state-diagrams",
    "gantt-diagrams",
    "quadrant-charts",
    "charts",
    "layer-maps",
    "architecture-maps",
    "rings",
  ];
  assert.deepEqual(Object.keys(showcases).sort(), formats.map((f) => `guides/${f}`).sort());
  for (const [id, list] of Object.entries(showcases)) {
    assert.ok(existsSync(new URL(`${id}.md`, docs)), id);
    assert.ok(list.length >= 2, id);
    for (const e of list) assert.ok(KINDS[e.kind] && e.text.length > 0, `${id}: ${e.file}`);
  }
  // The charts guide shows a ring as well as charts on axes.
  assert.ok(showcases["guides/charts"].some((e) => JSON.parse(e.text).marks.some((m) => m.type === "arc")));
});

test("the JSON guides' spec examples are whole specs that render", () => {
  const docs = new URL("../src/content/docs/guides/", import.meta.url);
  for (const [guide, render] of [
    ["charts.md", "renderChart"],
    ["layer-maps.md", "renderLayerMap"],
    ["architecture-maps.md", "renderArchitecture"],
  ]) {
    const blocks = [...readFileSync(new URL(guide, docs), "utf8").matchAll(/^```json\n([\s\S]*?)^```$/gm)].map((m) => m[1]);
    assert.ok(blocks.length > 0, guide);
    assert.ok(blocks.some((b) => formatOf(b) === render), guide);
  }
  assert.equal(formatOf('{ "x": 1 }'), null);
  assert.equal(formatOf("not json"), null);
});

test("each Mermaid showcase tile links to the playground with its fixture and width; JSON tiles do not", async () => {
  let mermaid = 0;
  for (const e of Object.values(showcaseEntries()).flat()) {
    const href = playgroundOf(e);
    if (e.source !== "mermaid") {
      assert.equal(href, null, e.file);
      continue;
    }
    mermaid++;
    assert.ok(href.startsWith("/playground/#"), href);
    assert.deepEqual(await readPlaygroundHash(href.slice(href.indexOf("#"))), { source: e.text, width: e.width ?? 560 }, e.file);
  }
  assert.ok(mermaid >= 12, `${mermaid} Mermaid tiles`);
});
