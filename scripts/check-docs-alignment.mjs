#!/usr/bin/env node
// README.md and the docs site agree (zero dependencies):
//   1. every fenced code block in README's "## Quick start" section appears verbatim in
//      docs/src/content/docs/getting-started.md;
//   2. every relative Markdown link and HTML href/src/srcset in README.md names a file or
//      directory that exists;
//   3. when README carries a "## Guarantees" section, its table matches the docs overview page.
// Exits 1 listing each mismatch.
//
//   node scripts/check-docs-alignment.mjs [README.md] [getting-started.md] [overview.md]
import { existsSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** Fenced code blocks (``` or longer, any info string) with their bodies. */
export const codeBlocks = (md) => {
  const out = [];
  const lines = md.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const open = /^(`{3,})(.*)$/.exec(lines[i]);
    if (!open) continue;
    const fence = open[1];
    const body = [];
    let j = i + 1;
    while (j < lines.length && !(lines[j].startsWith(fence) && lines[j].slice(fence.length).trim() === "")) body.push(lines[j++]);
    out.push({ info: open[2].trim(), body: body.join("\n"), line: i + 1 });
    i = j;
  }
  return out;
};

/** The text of a `## heading` section, up to the next `## `. */
export const section = (md, heading) => {
  const lines = md.split("\n");
  const start = lines.findIndex((l) => l.trim() === `## ${heading}`);
  if (start < 0) return null;
  const end = lines.findIndex((l, i) => i > start && /^## /.test(l));
  return lines.slice(start, end < 0 ? undefined : end).join("\n");
};

const isRelativeTarget = (target) => target.length > 0 && !/^(?:[a-z][a-z0-9+.-]*:|#|\?|\/)/i.test(target);

const stripQueryAndFragment = (target) => decodeURI(target.split(/[?#]/, 1)[0]);

/** Relative link and asset targets of Markdown links and HTML href/src/srcset, outside code. */
export const relativeLinks = (md) => {
  const prose = md.replace(/^(`{3,})[^\n]*\n[\s\S]*?^\1[ \t]*$/gm, "").replace(/`[^`\n]*`/g, "");
  const links = [];
  for (const m of prose.matchAll(/\]\(([^)\s]+)\)/g)) {
    const target = m[1];
    if (!isRelativeTarget(target)) continue;
    links.push(stripQueryAndFragment(target));
  }
  for (const m of prose.matchAll(/\b(href|src|srcset)=(["'])((?:(?!\2)[\s\S])+?)\2/gi)) {
    const attr = m[1].toLowerCase();
    const raw = m[3];
    if (attr === "srcset") {
      // srcset lists comma-separated candidates with optional width/density descriptors (`path 2x`).
      for (const part of raw.split(",")) {
        const target = part.trim().split(/\s+/)[0] ?? "";
        if (!isRelativeTarget(target)) continue;
        links.push(stripQueryAndFragment(target));
      }
      continue;
    }
    const target = raw.trim();
    if (!isRelativeTarget(target)) continue;
    links.push(stripQueryAndFragment(target));
  }
  return links;
};

/** The first Markdown table following a `## Guarantees` heading, as trimmed rows. */
const guarantees = (md) => (section(md, "Guarantees") ?? "").split("\n").filter((l) => l.startsWith("|")).map((l) => l.trim());

export const check = (readmePath, gettingStartedPath, overviewPath) => {
  const problems = [];
  const readme = readFileSync(readmePath, "utf8");
  const gettingStarted = readFileSync(gettingStartedPath, "utf8");
  const quick = section(readme, "Quick start");
  if (quick === null) problems.push(`${readmePath}: no "## Quick start" section`);
  else {
    const docBodies = new Set(codeBlocks(gettingStarted).map((b) => b.body));
    const blocks = codeBlocks(quick);
    if (blocks.length === 0) problems.push(`${readmePath}: "## Quick start" has no code block`);
    for (const b of blocks) {
      if (!docBodies.has(b.body)) {
        problems.push(`${readmePath}: Quick start block "${b.body.split("\n")[0]}" (${b.info || "no language"}) is not in ${gettingStartedPath}`);
      }
    }
  }
  for (const link of relativeLinks(readme)) {
    if (!existsSync(resolve(dirname(readmePath), link))) problems.push(`${readmePath}: link to missing file ${link}`);
  }
  if (overviewPath && section(readme, "Guarantees") !== null) {
    const a = guarantees(readme);
    const b = guarantees(readFileSync(overviewPath, "utf8"));
    if (a.length === 0 || a.join("\n") !== b.join("\n")) problems.push(`${readmePath}: the Guarantees table differs from ${overviewPath}`);
  }
  return problems;
};

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  const [readme, gs, overview] = [
    process.argv[2] ?? resolve(ROOT, "README.md"),
    process.argv[3] ?? resolve(ROOT, "docs/src/content/docs/getting-started.md"),
    process.argv[4] ?? resolve(ROOT, "docs/src/content/docs/overview.md"),
  ];
  const problems = check(readme, gs, overview);
  for (const p of problems) console.error(p);
  if (problems.length) process.exitCode = 1;
  else console.log("docs alignment: README quick start, links and assets match the docs site");
}
