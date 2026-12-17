#!/usr/bin/env node
// Checks that a release tag matches the npm packages, then prints their directories in
// publish order, one per line (specs/supply-chain.md#releases). Zero dependencies.
//
//   node scripts/release-check.mjs v0.2.0
//   node scripts/release-check.mjs          the tag the packages' current version implies
//
// The npm packages and Rust crates version in lockstep: every packages/*/package.json,
// Cargo.toml [workspace.package], and crates/merlion-cli's dependency on merlion-render
// carry the tag's version; every npm peer range on another @fractalboxdev/merlion-*
// package names exactly that version; and every publishConfig names the public npm
// registry, public access and provenance. Peers publish before the packages that name
// them, so an install never resolves a peer range against a version the registry doesn't
// have yet.
// Exits 1 listing each mismatch.
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** The only registry the packages publish to. */
export const REGISTRY = "https://registry.npmjs.org/";

/** Package directories, each after every workspace package it names as a peer. */
export const PUBLISH_ORDER = [
  "packages/merlion-themes",
  "packages/merlion-wasm",
  "packages/merlion-view",
  "packages/merlion-rehype",
  "packages/merlion-astro",
];

export const checkCrates = (version, workspaceVersion, packages) => {
  const problems = [];
  const compare = (field, actual) => {
    if (actual !== version) problems.push(`${field} version ${actual ?? "missing"}, tag v${version}`);
  };
  compare("Cargo.toml [workspace.package]", workspaceVersion);
  for (const name of ["merlion-render", "merlion-cli"]) {
    const pkg = packages.find((p) => p.name === name);
    compare(name, pkg?.version);
    if (name === "merlion-cli") {
      // Cargo normalises a bare dependency version to a caret requirement.
      const dep = pkg?.dependencies.find((d) => d.name === "merlion-render" && d.kind === null);
      compare("merlion-cli dependency merlion-render", dep?.req.replace(/^[=^]/, ""));
    }
  }
  return problems;
};

export const check = (tag, root = ROOT) => {
  const problems = [];
  const m = /^v(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)$/.exec(tag ?? "");
  if (!m) return [`tag ${JSON.stringify(tag)} is not v<semver>`];
  const version = m[1];

  const dirs = readdirSync(join(root, "packages"), { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .map((d) => `packages/${d.name}`)
    .sort();
  const listed = [...PUBLISH_ORDER].sort();
  if (JSON.stringify(dirs) !== JSON.stringify(listed)) {
    problems.push(`PUBLISH_ORDER lists ${listed.join(", ")}; packages/ holds ${dirs.join(", ")}`);
  }

  const names = new Map();
  for (const dir of PUBLISH_ORDER) {
    const pkg = JSON.parse(readFileSync(join(root, dir, "package.json"), "utf8"));
    names.set(pkg.name, dir);
    if (pkg.private) problems.push(`${dir}: "private": true`);
    if (pkg.publishConfig?.registry !== REGISTRY) problems.push(`${dir}: publishConfig.registry is not ${REGISTRY}`);
    if (pkg.publishConfig?.access !== "public") problems.push(`${dir}: publishConfig.access is not "public"`);
    if (pkg.publishConfig?.provenance !== true) problems.push(`${dir}: publishConfig.provenance is not true`);
    if (pkg.version !== version) problems.push(`${dir}: version ${pkg.version}, tag ${tag}`);
    for (const [peer, range] of Object.entries(pkg.peerDependencies ?? {})) {
      if (peer.startsWith("@fractalboxdev/merlion-") && range !== version) {
        problems.push(`${dir}: peer ${peer}@${range}, tag ${tag}`);
      }
    }
  }
  for (const dir of PUBLISH_ORDER) {
    const pkg = JSON.parse(readFileSync(join(root, dir, "package.json"), "utf8"));
    for (const peer of Object.keys(pkg.peerDependencies ?? {})) {
      const peerDir = names.get(peer);
      if (peerDir && PUBLISH_ORDER.indexOf(peerDir) > PUBLISH_ORDER.indexOf(dir)) {
        problems.push(`${dir} publishes before its peer ${peerDir}`);
      }
    }
  }
  const rootCargo = readFileSync(join(root, "Cargo.toml"), "utf8");
  const wsSection = /\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/.exec(rootCargo)?.[1] ?? "";
  const cargoVersion = /^\s*version\s*=\s*"([^"]+)"/m.exec(wsSection)?.[1];
  const metadata = execFileSync("cargo", ["metadata", "--locked", "--no-deps", "--format-version", "1"], {
    cwd: root, encoding: "utf8",
  });
  return problems.concat(checkCrates(version, cargoVersion, JSON.parse(metadata).packages));
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const current = JSON.parse(readFileSync(join(ROOT, PUBLISH_ORDER[0], "package.json"), "utf8")).version;
  const problems = check(process.argv[2] ?? `v${current}`);
  if (problems.length) {
    for (const p of problems) console.error(p);
    process.exit(1);
  }
  console.log(PUBLISH_ORDER.join("\n"));
}
