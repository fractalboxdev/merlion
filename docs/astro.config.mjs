// @ts-check
import { defineConfig } from "astro/config";
import { satteri } from "@astrojs/markdown-satteri";
import starlight from "@astrojs/starlight";
import merlion from "@fractalboxdev/merlion-astro";
import starlightLinksValidator from "starlight-links-validator";
import { specFigures } from "./src/lib/spec-figures.mjs";
import { specLinks } from "./src/lib/specs.mjs";
import { PLAYGROUND } from "./scripts/prepare.mjs";

export default defineConfig({
  site: "https://merlion.fractalbox.dev",
  trailingSlash: "always",
  markdown: {
    // Relative links inside specs/ point at sibling files, as on GitHub; on the site they
    // point at spec pages (src/lib/specs.mjs). A ```json block holding a whole chart,
    // layer map or architecture map spec is drawn above its source (src/lib/spec-figures.mjs).
    processor: satteri({ hastPlugins: [specLinks, specFigures] }),
  },
  integrations: [
    starlight({
      title: "Merlion",
      description:
        "Zero-dependency no_std Rust and WebAssembly renderer for Mermaid diagrams, data charts, layer maps and architecture maps as static, themeable SVG.",
      social: [{ icon: "github", label: "GitHub", href: "https://github.com/fractalboxdev/merlion" }],
      editLink: { baseUrl: "https://github.com/fractalboxdev/merlion/edit/main/docs/" },
      lastUpdated: false,
      customCss: ["./src/styles/starlight.css"],
      // Head adds normalized titles, og:image and JSON-LD; MarkdownContent adds guide showcases.
      components: {
        Head: "./src/components/Head.astro",
        MarkdownContent: "./src/components/MarkdownContent.astro",
      },
      head: [
        { tag: "link", attrs: { rel: "alternate", type: "text/plain", href: "/llms.txt", title: "llms.txt" } },
      ],
      plugins: [
        starlightLinksValidator({
          errorOnLocalLinks: true,
          exclude: ({ link, slug }) =>
            // Pages outside the docs collection.
            ["/", "/playground/", "/examples/scroll-steps/", "/examples/timeline/", "/llms.txt", "/llms-full.txt"].includes(link) ||
            // "Edit in playground" links carry the diagram in the fragment, not an anchor.
            link.startsWith("/playground/#") ||
            // The validator keys pages by file name; the two spec indexes are README.md
            // files served at their directory (src/lib/specs.mjs).
            /^\/reference\/specs\/(adr\/)?(#.*)?$/.test(link) ||
            // `click` links inside gallery diagrams belong to the diagram's own source.
            (slug.startsWith("gallery/") && !link.startsWith("/") && !link.startsWith("#")),
        }),
      ],
      sidebar: [
        { label: "Overview", slug: "overview" },
        { label: "Getting started", slug: "getting-started" },
        {
          label: "Guides",
          items: [
            "guides/theming",
            "guides/roles-and-stylesheets",
            "guides/labels",
            "guides/flowcharts",
            "guides/sequence-diagrams",
            "guides/state-diagrams",
            "guides/gantt-diagrams",
            "guides/quadrant-charts",
            "guides/charts",
            "guides/layer-maps",
            "guides/architecture-maps",
            "guides/rings",
            "guides/stable-layout",
            "guides/viewer",
            "guides/scroll-steps",
            "guides/diagnostics",
            "guides/diagrams-from-models",
          ],
        },
        {
          label: "How it works",
          items: [
            "how-it-works/architecture",
            "how-it-works/render-pipeline",
            {
              label: "Layout",
              items: [
                "how-it-works/layout/cycle-removal",
                "how-it-works/layout/layer-assignment",
                "how-it-works/layout/crossing-minimisation",
                "how-it-works/layout/coordinate-assignment",
                "how-it-works/layout/container-fit",
                "how-it-works/layout/edge-routing",
                "how-it-works/layout/stable-layout",
              ],
            },
            "how-it-works/state-lowering",
            "how-it-works/stylesheet",
          ],
        },
        { label: "Playground", link: "/playground/" },
        { label: "Gallery", items: [{ autogenerate: { directory: "gallery" } }] },
        { label: "Specs", collapsed: true, items: [{ autogenerate: { directory: "reference/specs" } }] },
      ],
    }),
    // Every ```mermaid block renders to inline SVG at build time through the WASM build,
    // with an "Edit in playground" link beside its source.
    merlion({ stylesheet: "src/styles/diagrams.css", width: 720, playground: PLAYGROUND }),
  ],
  vite: {
    server: { allowedHosts: [".ts.net"] },
  },
});
