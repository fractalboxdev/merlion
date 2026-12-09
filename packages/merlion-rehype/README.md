# @fractalboxdev/merlion-rehype

A rehype plugin that renders every ```` ```mermaid ```` block to inline SVG at build time, so no Mermaid runtime ships to the page. Works with `unified()` and with Astro's Sätteri processor.

```sh
npm install @fractalboxdev/merlion-rehype @fractalboxdev/merlion-wasm
```

```js
import { unified } from "unified";
import remarkParse from "remark-parse";
import remarkRehype from "remark-rehype";
import rehypeStringify from "rehype-stringify";
import rehypeMerlion from "@fractalboxdev/merlion-rehype";

const html = await unified()
  .use(remarkParse)
  .use(remarkRehype)
  .use(rehypeMerlion, { width: 720, cacheDir: ".merlion", fontCss: true })
  .use(rehypeStringify, { allowDangerousHtml: true })
  .process("```mermaid\nflowchart LR\n  a --> b\n```\n");
```

Each block becomes a `<figure>` with the SVG inside `<merlion-view>`, a caption, and the source in a collapsed `<details>`. A block that fails to parse stays a code block and its diagnostics go on the vfile. `cacheDir` keeps nodes in place across edits. `playground: "<url>"` adds an "Edit in playground" link beside the source that opens the diagram in a playground at the page's render width.

- [Getting started](https://merlion.fractalbox.dev/getting-started/#rehype)
- [Source](https://github.com/fractalboxdev/merlion/tree/main/packages/merlion-rehype)

MIT licence.
