# @fractalboxdev/merlion-wasm

Merlion's renderer as WebAssembly. It turns Mermaid flowcharts, sequence, state and Gantt diagrams, quadrant charts, data charts, layer maps and architecture maps into static, themeable SVG, in Node or the browser, with no dependencies.

```sh
npm install @fractalboxdev/merlion-wasm
```

```js
import { readFileSync } from "node:fs";
import { initSync, render } from "@fractalboxdev/merlion-wasm";

initSync(readFileSync(new URL(import.meta.resolve("@fractalboxdev/merlion-wasm/merlion-node.wasm"))));
const { svg, diagnostics } = render("flowchart LR\n  a --> b\n", { width: 640, idPrefix: "d1" });
```

The package ships two builds that return the same results: `merlion-node.wasm`, optimised for speed, for Node, and `merlion.wasm`, optimised for size, for browsers.

In a browser, `await init()` fetches `merlion.wasm` next to the module. For source the page doesn't control, render in a Web Worker through `@fractalboxdev/merlion-wasm/worker.js`. `renderChart`, `renderLayerMap` and `renderArchitecture` take the JSON specs; `index.d.ts` lists every option.

- [Getting started](https://merlion.fractalbox.dev/getting-started/#webassembly)
- [Playground](https://merlion.fractalbox.dev/playground/)
- [Source](https://github.com/fractalboxdev/merlion/tree/main/packages/merlion-wasm)

MIT licence.
