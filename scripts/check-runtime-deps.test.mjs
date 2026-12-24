import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { checkCrates, checkPackage } from "./check-runtime-deps.mjs";

test("runtime dependency checks include target-specific dependencies and verify the renderer path", () => {
  const root = "workspace";
  const renderer = { name: "merlion-render", path: join(root, "crates", "merlion-render"), source: null, kind: null };
  const crate = (name, dependencies) => ({ name, manifest_path: join(root, "crates", name, "Cargo.toml"), dependencies });
  const check = (render, cli) => checkCrates({
    workspace_root: root,
    packages: [crate("merlion-render", render), crate("merlion-cli", cli), crate("merlion-wasm", [renderer])],
  });
  assert.deepEqual(check([{ name: "fixture", kind: "dev" }], [renderer]), []);
  assert.equal(check([{ name: "extra", kind: null, target: "cfg(unix)" }], [renderer]).length, 1);
  assert.equal(check([], [{ ...renderer, path: "other" }]).length, 1);
  assert.equal(check([], [{ name: "foreign", kind: null, rename: "merlion-render" }]).length, 1);
});

test("every package needs a non-empty files allow-list and no dependencies", () => {
  const check = (pkg) => checkPackage("packages/x/package.json", { dependencies: {}, ...pkg });
  assert.deepEqual(check({ files: ["index.js", "!index.test.js"] }), []);
  for (const files of [undefined, [], "index.js", [""], [1], ["!test"]]) {
    assert.deepEqual(check({ files }), ['packages/x/package.json: "files" must be a non-empty allow-list']);
  }
  assert.equal(check({ files: ["index.js"], dependencies: { a: "1" } }).length, 1);
});
