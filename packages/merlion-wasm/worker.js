// Web Worker entry: runs `render`/`check`/`renderChart`/`checkChart`/`renderLayerMap`/
// `checkLayerMap`/`renderArchitecture`/`checkArchitecture`/`compileStylesheet` off the main
// thread
// (specs/integrations.md#fractalboxdevmerlion-wasm).
//
// Request:  { id, type: "render" | "check" | "renderChart" | "checkChart" |
//             "renderLayerMap" | "checkLayerMap" | "renderArchitecture" | "checkArchitecture" |
//             "compileStylesheet", source, options?, wasm? }
//           `source` is the spec for the chart, layer-map and architecture types and the
//           stylesheet text for "compileStylesheet".
//           `wasm` (bytes, Module, URL or Response) is used by the first message only;
//           without it the worker fetches merlion.wasm next to this file.
// Response: { id, result } or { id, error: string }
import {
  init,
  render,
  check,
  renderChart,
  checkChart,
  renderLayerMap,
  checkLayerMap,
  renderArchitecture,
  checkArchitecture,
  compileStylesheet,
} from "./index.js";

/** @type {Promise<void> | null} */
let ready = null;

self.addEventListener("message", async (event) => {
  const { id, type, source, options, wasm } = event.data ?? {};
  try {
    if (!ready) {
      ready = init(wasm).catch((e) => {
        // Let a later message retry initialisation.
        ready = null;
        throw e;
      });
    }
    await ready;
    const result =
      type === "check"
        ? check(source, options)
        : type === "renderChart"
          ? renderChart(source, options)
          : type === "checkChart"
            ? checkChart(source, options)
            : type === "renderLayerMap"
              ? renderLayerMap(source, options)
              : type === "checkLayerMap"
                ? checkLayerMap(source, options)
                : type === "renderArchitecture"
                  ? renderArchitecture(source, options)
                  : type === "checkArchitecture"
                    ? checkArchitecture(source, options)
                    : type === "compileStylesheet"
                      ? compileStylesheet(source, options)
                      : render(source, options);
    self.postMessage({ id, result });
  } catch (err) {
    self.postMessage({ id, error: err instanceof Error ? err.message : String(err) });
  }
});
