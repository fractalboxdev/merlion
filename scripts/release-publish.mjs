// The release job validates archived CLI bytes against the checksums from the same
// release. Only the two WASM modules must also match the current build byte for byte.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

export const WASM_ASSETS = ["merlion.wasm", "merlion-node.wasm"];

const archives = [
  "x86_64-unknown-linux-gnu.tar.gz",
  "aarch64-unknown-linux-gnu.tar.gz",
  "aarch64-apple-darwin.tar.gz",
  "x86_64-apple-darwin.tar.gz",
  "x86_64-pc-windows-msvc.zip",
];

/** `build(name)` returns the bytes of a module from the verified build. */
export const verifyAssets = (tag, read, build) => {
  const sums = read("SHA256SUMS").toString().trimEnd().split("\n");
  const expected = [...WASM_ASSETS, ...archives.map((suffix) => `merlion-${tag}-${suffix}`)];
  if (sums.length !== expected.length) throw new Error("Expected seven entries in SHA256SUMS");
  for (const name of expected) {
    const bytes = read(name);
    const digest = createHash("sha256").update(bytes).digest("hex");
    if (!bytes.length || !sums.includes(`${digest}  ${name}`)) throw new Error(`Invalid SHA256SUMS entry for ${name}`);
    if (WASM_ASSETS.includes(name) && !bytes.equals(build(name))) throw new Error(`Released ${name} differs from the verified build`);
  }
};

export const published = async (name, version, request = fetch) => {
  const response = await request(`https://crates.io/api/v1/crates/${name}/${version}`, {
    headers: { "User-Agent": "merlion-release (https://github.com/fractalboxdev/merlion)" },
    signal: AbortSignal.timeout(15000),
  });
  if (response.status === 404) return false;
  if (response.status !== 200) throw new Error(`crates.io lookup for ${name} failed with HTTP ${response.status}`);
  const body = await response.json();
  if (body.version?.num !== version || body.version.crate !== name || body.version.yanked !== false) {
    throw new Error(`Invalid or yanked crate ${name}@${version}`);
  }
  return true;
};

export const publishCrates = async (version, exists, publish, wait = () => sleep(5000)) => {
  const renderer = "merlion-render";
  if (!(await exists(renderer, version))) {
    await publish(renderer);
    for (let attempt = 1; ; attempt++) {
      await wait();
      if (await exists(renderer, version)) break;
      if (attempt === 18) throw new Error(`Timed out waiting for ${renderer}@${version} on crates.io`);
    }
  }
  if (!(await exists("merlion-cli", version))) await publish("merlion-cli");
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { TAG } = process.env;
  if (!TAG?.startsWith("v")) throw new Error("Missing release tag");
  if (process.argv[2] === "verify") {
    verifyAssets(TAG, (name) => readFileSync(join(process.argv[3], name)), (name) => readFileSync(join("packages/merlion-wasm", name)));
  } else if (process.argv[2] === "crates") {
    await publishCrates(TAG.slice(1), published, (name) =>
      // The pack job verified the packaged sources; nothing compiles with the token set.
      execFileSync("cargo", ["publish", "--locked", "--no-verify", "-p", name], { stdio: "inherit" }));
  } else {
    throw new Error("Expected verify or crates");
  }
}
