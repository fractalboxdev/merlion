/** Fixed locations inside the repository, resolved from this module's location. */
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const BENCH_DIR = resolve(dirname(fileURLToPath(import.meta.url)), "..");
export const REPO_DIR = resolve(BENCH_DIR, "..");
export const COMPAT_DIR = join(BENCH_DIR, "corpus", "compat");
export const COMPAT_SEQUENCE_DIR = join(BENCH_DIR, "corpus", "compat-sequence");
export const COMPAT_STATE_DIR = join(BENCH_DIR, "corpus", "compat-state");
export const COMPAT_GANTT_DIR = join(BENCH_DIR, "corpus", "compat-gantt");
export const COMPAT_QUADRANT_DIR = join(BENCH_DIR, "corpus", "compat-quadrant");
export const EDITS_DIR = join(BENCH_DIR, "corpus", "edits");
/** The core's sequence fixtures; the compat corpus holds no sequence diagram. */
export const SEQUENCE_DIR = join(REPO_DIR, "crates", "merlion-render", "tests", "fixtures", "sequence");
/** The core's state fixtures; the compat corpus holds no state diagram. */
export const STATE_DIR = join(REPO_DIR, "crates", "merlion-render", "tests", "fixtures", "state");
/** The core's deterministic schedule fixtures. */
export const GANTT_DIR = join(REPO_DIR, "crates", "merlion-render", "tests", "fixtures", "gantt");
/** The core's quadrant chart fixtures. */
export const QUADRANT_DIR = join(REPO_DIR, "crates", "merlion-render", "tests", "fixtures", "quadrant");
/** Flowcharts whose cycles are drawn as rings (specs/layout.md#rings). */
export const RINGS_DIR = join(REPO_DIR, "crates", "merlion-render", "tests", "fixtures", "rings");
export const RESULTS_DIR = join(BENCH_DIR, "results");
export const MERLION_BIN = join(REPO_DIR, "target", "release", "merlion");
export const MERLION_WASM_DIR = join(REPO_DIR, "packages", "merlion-wasm");
export const MERMAID_DIST = join(BENCH_DIR, "node_modules", "mermaid", "dist", "mermaid.min.js");
