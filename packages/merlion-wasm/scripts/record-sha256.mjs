// Records the SHA-256 of <pkg>/merlion.wasm and <pkg>/merlion-node.wasm in
// <pkg>/package.json under merlion.wasmSha256 and merlion.nodeWasmSha256. Each value is what a consumer compares against the release's build
// attestation and published checksums (specs/integrations.md#fractalboxdevmerlion-wasm).
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const dir = process.argv[2];
if (!dir) {
  console.error("usage: record-sha256.mjs <package dir>");
  process.exit(2);
}
const path = join(dir, "package.json");
const pkg = JSON.parse(readFileSync(path, "utf8"));
for (const [field, file] of [["wasmSha256", "merlion.wasm"], ["nodeWasmSha256", "merlion-node.wasm"]]) {
  const sha = createHash("sha256").update(readFileSync(join(dir, file))).digest("hex");
  pkg.merlion = { ...pkg.merlion, [field]: sha };
  console.log(`${file} sha256 ${sha}`);
}
writeFileSync(path, `${JSON.stringify(pkg, null, 2)}\n`);
