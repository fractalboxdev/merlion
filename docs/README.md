# Merlion documentation site

Astro Starlight site for <https://merlion.fractalbox.dev/>. Every Mermaid diagram on the site — including the ones in [specs/](../specs/README.md) — is a ```` ```mermaid ```` block rendered at build time by `@fractalboxdev/merlion-astro`; JSON-spec charts, layer maps and architecture maps render through `docs/scripts/prepare.mjs` and `docs/src/lib/spec-figures.mjs`.

## Local development

```sh
sh packages/merlion-wasm/scripts/build-wasm.sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter docs dev          # http://localhost:4321/
pnpm --filter docs build        # docs/dist/
pnpm --filter docs run deploy   # build, then wrangler deploy to Cloudflare Workers
```

`docs/scripts/prepare.mjs` runs before every dev server and build: it copies `merlion.wasm` and its glue into `docs/public/` for the playground, generates the gallery pages from the test fixtures and the benchmark corpus, and renders the landing page tiles (`docs/src/gallery/landing.json`) and format-guide showcases (`docs/src/gallery/guides.json`).

## README visual assets

The standalone light and dark SVGs embedded in [../README.md](../README.md) live in `docs/assets/readme/` and are regenerated from `docs/src/gallery/landing.json` and `docs/src/lib/merlion-mesh.mjs`:

```sh
node scripts/render-readme-assets.mjs
```

## Workspace tests

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

sh packages/merlion-wasm/scripts/build-wasm.sh
pnpm install --ignore-scripts
pnpm test
```

## Cloudflare Workers Builds

Deploying by hand requires `pnpm --filter docs exec wrangler login` or `CLOUDFLARE_API_TOKEN` (Account → Workers Scripts:Edit) with `CLOUDFLARE_ACCOUNT_ID`.

For automatic deployment, connect this repository to the `merlion-docs` Worker in Settings → Builds with these [Workers Builds settings](https://developers.cloudflare.com/workers/ci-cd/builds/configuration/):

| Setting | Value |
|---|---|
| Production branch | `main` |
| Root directory | `docs` (contains `wrangler.jsonc`) |
| Build command | `sh ../scripts/cf-build.sh` |
| Deploy command | `pnpm exec wrangler deploy` |
| Preview command (enable non-production branch builds) | `pnpm exec wrangler versions upload` |
| Build variable `NODE_VERSION` | `22` (matches GitHub CI; Astro requires ≥22.12) |
| Build variable `PNPM_VERSION` | `10.14.0` (matches `packageManager`) |
| Build variable `SKIP_DEPENDENCY_INSTALL` | `true` |

`scripts/cf-build.sh` runs from the repository root, installs the Rust toolchain and WASM target pinned in `rust-toolchain.toml`, compiles `merlion.wasm`, installs the workspace with `--frozen-lockfile --ignore-scripts`, and builds `docs/dist`.
