// Size budget for merlion.wasm (specs/integrations.md#size): ≤ 720 KiB gzipped at level 9,
// the transfer a browser pays before its first render. Run after scripts/build-wasm.sh.
import { readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const BUDGET = 720 * 1024;
const file = new URL("../merlion.wasm", import.meta.url);

let wasm;
try {
  wasm = readFileSync(file);
} catch (error) {
  if (error.code !== "ENOENT") throw error;
  console.error("merlion.wasm not found: run sh packages/merlion-wasm/scripts/build-wasm.sh first");
  process.exit(1);
}
const gz = gzipSync(wasm, { level: 9 }).length;
console.log(`merlion-wasm: ${wasm.length} B, ${gz} B gzip (budget ${BUDGET} B)`);
if (gz > BUDGET) {
  console.error(`merlion-wasm exceeds its size budget by ${gz - BUDGET} B`);
  process.exit(1);
}
