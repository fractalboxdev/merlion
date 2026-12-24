# ADR-0032: A second, speed-optimised WASM module for Node

Date: 2026-12-24. Status: Proposed.

## Context

`merlion.wasm` is built for size (`opt-level = "z"`) because a browser downloads it before its first render ([integrations.md](../integrations.md#size)). The rehype plugin and the Astro integration load it from disk at build time, where its size costs nothing per page view and its speed is paid on every build. An `opt-level = 3` build of the same crate renders the compat diagrams 2.4 to 2.9 times faster in Node once V8 has optimised it. A build renders each diagram once, so it mostly runs before that point.

## Decision

- `@fractalboxdev/merlion-wasm` ships two modules: `merlion.wasm` as before, and `merlion-node.wasm`, built with the `release-wasm-node` profile (`opt-level = 3`, `lto = "off"`, `codegen-units = 16`, `strip = true`). One JavaScript glue serves both.
- The rehype plugin's default renderer, which the Astro integration uses, loads `merlion-node.wasm`, and falls back to `merlion.wasm` in a package without it. `init()` and the worker keep fetching `merlion.wasm`.
- Both modules are release artifacts: built on two OS families and compared byte for byte, hashed in `package.json`, listed in `SHA256SUMS` and attested.
- The two modules must return the same results, checked by the package tests and by the determinism gate, which compares each with the native renderer.
- `merlion-node.wasm` has its own budget of 1,100 KiB gzipped; the browser budget stays at 720 KiB.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **A second module in the same package** | Faster builds from a few hundred diagrams up; browsers download what they did before | The npm install carries a further 973 KiB gzipped; two builds and two gates |
| A separate npm package | Browser-only users install nothing more | A sixth package to version, publish and set up trusted publishing for |
| The Node module with LTO, as the other profiles have | 2.1 to 2.4 times faster once warm | Builds of 50 to 390 diagrams take longer than with `merlion.wasm`, by up to 50%: V8 spends longer optimising the merged functions than the build saves |
| The Node module at `opt-level = "s"` | Faster than `merlion.wasm` from about 10 diagrams up; 835 KiB gzipped | 1.8 times faster once warm, no more than the chosen profile; not the `opt-level = 3` build this decision set out to ship |
| One module at `opt-level = 3` | One build | Over the browser budget |
| Keep one size-optimised module | No new work | Node builds stay slower |

## Consequences

- It matters only for sites with many diagrams. On 2026-12-24, in Node 22 on 4 loaded cores, total time to initialise and render the compat flowchart corpus (390 diagrams, repeated to reach larger counts) against `merlion.wasm` was 5 to 30 ms more for 1 to 10 diagrams, the same within 4% for 50 to 100, 11% less for 390, 23 to 32% less for 811 and about a third less for 2,000. These are wall-clock figures from a shared machine and no gate checks them.
- The WASM build, locally and in CI, compiles the core twice.
- A caller who passes `merlion.wasm` to `initSync` itself keeps the size-optimised module; `@fractalboxdev/merlion-wasm/merlion-node.wasm` is exported for those who want the other.
