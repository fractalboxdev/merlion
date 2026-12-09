# @fractalboxdev/merlion-astro

An Astro integration that draws your Markdown's Mermaid blocks as static, themeable SVG at build time. It works with Astro 5.5 and later, Starlight included.

```sh
npm install @fractalboxdev/merlion-astro @fractalboxdev/merlion-rehype @fractalboxdev/merlion-themes @fractalboxdev/merlion-view @fractalboxdev/merlion-wasm
```

The integration's peers are the rehype plugin, the themes and the viewer, and the plugin's peer is the WebAssembly module, each at exactly the same version, so the five install together.

```js
// astro.config.mjs
import { defineConfig } from "astro/config";
import merlion from "@fractalboxdev/merlion-astro";

export default defineConfig({
  integrations: [merlion({ stylesheet: "src/styles/diagrams.css" })],
});
```

It loads the theme and font stylesheets on every page and the `<merlion-view>` element only on pages with a diagram. Diagnostics go to the Astro logger with the file's line and column. `.mdx` pages work too. `playground: "<url>"` puts an "Edit in playground" link beside each diagram's source.

- [Getting started](https://merlion.fractalbox.dev/getting-started/#astro)
- [Source](https://github.com/fractalboxdev/merlion/tree/main/packages/merlion-astro)

MIT licence.
