import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { checkCrates } from "./release-check.mjs";
import { published, publishCrates, verifyAssets } from "./release-publish.mjs";

const version = "1.2.3";
const renderer = { name: "merlion-render", version };
const cli = { name: "merlion-cli", version, dependencies: [{ name: renderer.name, kind: null, req: "^1.2.3" }] };

test("release versions include both crates, the workspace and the CLI dependency", () => {
  assert.deepEqual(checkCrates(version, version, [renderer, cli]), []);
  assert.match(checkCrates(version, "1.2.2", [renderer, cli])[0], /workspace.package/);
  assert.match(checkCrates(version, version, [{ ...renderer, version: "1.2.2" }, cli])[0], /merlion-render version/);
  assert.match(checkCrates(version, version, [renderer, { ...cli, version: "1.2.2" }])[0], /merlion-cli version/);
  const stale = { ...cli, dependencies: [{ ...cli.dependencies[0], req: "^1.0.0" }] };
  assert.match(checkCrates(version, version, [renderer, stale])[0], /dependency merlion-render/);
});

test("an existing release needs all five CLI archives and both matching WASM modules", () => {
  const names = [
    "merlion.wasm",
    "merlion-node.wasm",
    "merlion-v1.2.3-x86_64-unknown-linux-gnu.tar.gz",
    "merlion-v1.2.3-aarch64-unknown-linux-gnu.tar.gz",
    "merlion-v1.2.3-aarch64-apple-darwin.tar.gz",
    "merlion-v1.2.3-x86_64-apple-darwin.tar.gz",
    "merlion-v1.2.3-x86_64-pc-windows-msvc.zip",
  ];
  const files = new Map(names.map((name) => [name, Buffer.from(name)]));
  files.set("SHA256SUMS", Buffer.from(names.map((name) =>
    `${createHash("sha256").update(files.get(name)).digest("hex")}  ${name}`).join("\n")));
  const read = (name) => {
    assert.ok(files.has(name), `Missing ${name}`);
    return files.get(name);
  };
  const verify = () => verifyAssets("v1.2.3", read, read);
  verify();
  for (const module of ["merlion.wasm", "merlion-node.wasm"]) {
    const build = (name) => (name === module ? Buffer.from("different") : read(name));
    assert.throws(() => verifyAssets("v1.2.3", read, build), new RegExp(`${module} differs`));
  }
  files.set(names[2], Buffer.from("corrupt"));
  assert.throws(verify, /Invalid SHA256SUMS/);
  files.delete(names[2]);
  assert.throws(verify, /Missing merlion/);
  files.set("SHA256SUMS", Buffer.from(""));
  assert.throws(verify, /seven entries/);
});

test("only a registry 404 permits publishing a missing version", async () => {
  const lookup = (status, yanked = false) => published(renderer.name, version, async () =>
    Response.json({ version: { crate: renderer.name, num: version, yanked } }, { status }));
  assert.equal(await lookup(200), true);
  assert.equal(await lookup(404), false);
  await assert.rejects(lookup(200, true), /yanked/);
  for (const status of [403, 429, 500]) await assert.rejects(lookup(status), /HTTP/);
  await assert.rejects(published(renderer.name, version, async () => { throw new Error("offline"); }), /offline/);
});

test("the CLI waits for renderer availability and a complete retry publishes nothing", async () => {
  const calls = [];
  const states = [false, false, true, false];
  await publishCrates(version, () => states.shift(), (name) => calls.push(name), async () => { calls.push("wait"); });
  assert.deepEqual(calls, ["merlion-render", "wait", "wait", "merlion-cli"]);
  await publishCrates(version, () => true, assert.fail, assert.fail);
});

test("a renderer timeout stops before publishing the CLI", async () => {
  const calls = [];
  await assert.rejects(publishCrates(version, () => false, (name) => calls.push(name), async () => {}), /Timed out/);
  assert.deepEqual(calls, ["merlion-render"]);
});
