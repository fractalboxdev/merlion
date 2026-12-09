# Supply chain

Merlion ships no third-party code to users. Every published artifact has zero runtime dependencies, and every release can be traced to a tagged commit.

## Dependency policy

| Artifact | Runtime dependencies | Enforcement |
|---|---|---|
| `merlion-render` | 0 | `[dependencies]` must be empty; CI fails otherwise |
| `merlion-cli` | 0 besides the core | Same check; arguments are parsed with `std::env::args` |
| `merlion-wasm` | 0 besides the core | No `wasm-bindgen`, `js-sys` or `web-sys` |
| `@fractalboxdev/merlion-wasm`, `@fractalboxdev/merlion-rehype`, `@fractalboxdev/merlion-astro`, `@fractalboxdev/merlion-view` | 0 | `"dependencies": {}` is checked in CI; `peerDependencies` only where the host framework is already present (`astro` for `@fractalboxdev/merlion-astro`) |

Development dependencies (the test runner, fuzzer, benchmark harness, `wasm-opt`, and the release tooling) are allowed. They are pinned by lockfile, and none reach a published artifact.

**Adding any runtime dependency needs an ADR.** It must name the dependency, its licence, its full transitive tree, and why writing the code is worse.

## Controls

- **Rust:** `cargo-deny` checks licences (allow-list: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Unicode-3.0, Zlib), advisories, duplicate versions and sources (crates.io only, no git dependencies). `cargo-vet` records an audit for every development dependency.
- **npm:** the lockfile is committed and CI installs with `--ignore-scripts`. Every published package's `files` field is an allow-list.
- **No network in builds:** `build.rs` scripts don't exist in the published crates, and generated sources (the font tables) are committed. A build needs only `rustc` and the crate sources.
- **Font inputs:** the Inter source files are pinned by SHA-256 in `tools/fontgen`. The generator refuses a font whose hash differs.

## Releases

- **Tags.** Only maintainers can create `v*` tags (a repository tag ruleset). The release workflow (`.github/workflows/release.yml`) first verifies the tag's SSH signature against `.github/allowed_signers` as it stands on `main`, never the tagged commit's copy, and requires the tagged commit to be reachable from `main`; it stops if either check fails.
- **Release workflow.** One workflow, triggered only by a `v*` tag push, holds `id-token: write`. It runs in a protected `release` environment with required reviewers, uses no caches shared with other workflows, and pins every action by commit SHA. No workflow triggered by `pull_request_target` exists, and no workflow that runs third-party input (the benchmark, which renders external corpora in headless Chromium) has publish permissions.
- **Versions.** The five npm packages version in lockstep: every `packages/*/package.json` carries the tag's version, and every peer range on another `@fractalboxdev/merlion-*` package names exactly that version. `scripts/release-check.mjs` enforces both, against the tag in the release workflow and against the current version in `pnpm test`, and prints the publish order, which puts each package after the peers it names.
- **Registry.** The npm packages publish to the public npm registry (`https://registry.npmjs.org/`) under the `@fractalboxdev` scope. Every package's `publishConfig` names that registry, `"access": "public"` and `"provenance": true`, so no publish reaches another registry and none goes out without a provenance statement, which npm accepts only from a CI run of a public repository. The publish job authenticates through npm trusted publishing: each package's trusted publisher on npmjs.com names this repository, `release.yml` and the `release` environment, and npm trades the job's OIDC token for a short-lived token scoped to the one package being published (npm 11.5.1 or later, installed by the job). No registry token is stored. A package must exist on npm before a trusted publisher can name it, so each package's first version is a `0.0.0` placeholder published by hand. npm links each version to the workflow run and commit that built it (`npm audit signatures`), and the release also attests every packed tarball as it attests `merlion.wasm` (`gh attestation verify <tarball> --repo fractalboxdev/merlion`).
- **npm** packages are packed with `pnpm pack`, which rewrites `workspace:` ranges. A version with a prerelease suffix publishes under the `next` dist-tag. A package already on the registry at that version is skipped, so a release that failed partway re-runs cleanly.
- **Consumers.** The packages install from the default registry with no `.npmrc` entry or token: `npm install @fractalboxdev/merlion-rehype`. Versions up to 0.5.0 are on GitHub Packages as `@fractalboxdev/merlion-*`, which receives no further releases.
- **Cutting a release.** Bump every `packages/*/package.json` version and the internal peer ranges, merge to `main`, then from `main`: `git tag -s v<version> -m v<version>` and `git push origin v<version>`. The `release` environment's reviewers approve the publish job.
- **A new package.** Before the first release that includes it, an owner of the `@fractalboxdev` scope publishes a `0.0.0` placeholder of it by hand and names this workflow as its trusted publisher: `npm trust github <name> --file release.yml --repo fractalboxdev/merlion --env release --allow-publish` (npm 11.15 or later). Without that, the release publishes the packages before it in the publish order and then fails on the new one with `ENEEDAUTH`; re-running after the setup skips the published ones. npm drops a trusted publisher that has not published within two days of its creation.
- **crates.io** publishing uses trusted publishing (OIDC), with no stored token.
- **Reproducible artifacts.** Binaries and the `.wasm` file are built reproducibly (pinned toolchain via `rust-toolchain.toml`, `--remap-path-prefix`, `SOURCE_DATE_EPOCH`), and their SHA-256 values (`SHA256SUMS`, attached to the GitHub release with `merlion.wasm`) and build attestations (`gh attestation verify merlion.wasm --repo fractalboxdev/merlion`) are published with the release. A second job rebuilds from the tag on a different runner image and operating system family, and fails the release if any hash differs, so a single compromised image can't produce matching bad artifacts. The build recipe is documented so that anyone can reproduce the hashes.
- **Derived artifacts.** The npm `.wasm` and the binaries bundled in `merlion-vscode` are the attested release artifacts, checked by hash, never rebuilt ([integrations.md](integrations.md)).
- **`merlion.wasmSha256`.** `packages/merlion-wasm/scripts/build-wasm.sh` records the `.wasm` file's SHA-256 in `package.json`, so the committed value is empty until a build writes one. Its test suite holds the field to a hash or nothing, never a malformed value, and requires a hash under `MERLION_RELEASE=1`, which the release workflow sets. The value is meaningful only against the release attestation, so the comparison against the file on disk runs under that flag alone: a local build runs an unpinned toolchain without `SOURCE_DATE_EPOCH` and reproduces no attested hash, so the test skips with that reason instead of failing every working copy.
