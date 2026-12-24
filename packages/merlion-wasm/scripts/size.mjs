// Size budgets for the two modules (specs/integrations.md#size), gzipped at level 9.
// merlion.wasm is the transfer a browser pays before its first render; merlion-node.wasm
// only weighs on the npm install. Run after scripts/build-wasm.sh.
import { readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const BUDGETS = { "merlion.wasm": 720 * 1024, "merlion-node.wasm": 1100 * 1024 };

for (const [name, budget] of Object.entries(BUDGETS)) {
  let wasm;
  try {
    wasm = readFileSync(new URL(`../${name}`, import.meta.url));
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    console.error(`${name} not found: run sh packages/merlion-wasm/scripts/build-wasm.sh first`);
    process.exit(1);
  }
  const gz = gzipSync(wasm, { level: 9 }).length;
  console.log(`${name}: ${wasm.length} B, ${gz} B gzip (budget ${budget} B)`);
  if (gz > budget) {
    console.error(`${name} exceeds its size budget by ${gz - budget} B`);
    process.exitCode = 1;
  }
}
