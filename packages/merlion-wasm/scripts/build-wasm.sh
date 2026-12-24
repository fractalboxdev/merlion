#!/bin/sh
# Builds merlion.wasm and merlion-node.wasm from crates/merlion-wasm (specs/integrations.md#fractalboxdevmerlion-wasm).
#
#   scripts/build-wasm.sh              release build: writes merlion.wasm (browser, size
#                                      optimised) and merlion-node.wasm (Node, speed
#                                      optimised) and records their SHA-256 in package.json
#                                      under merlion.wasmSha256 and merlion.nodeWasmSha256
#   scripts/build-wasm.sh --test-trap  test build with the `trap` export: writes
#                                      test/merlion-test.wasm; package.json is untouched
#
# The build is reproducible: pinned toolchain (rust-toolchain.toml), locked lockfile, and
# the checkout path remapped so no absolute path lands in the binary
# (specs/supply-chain.md#releases).
set -eu

pkg_dir=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
root=$(CDPATH='' cd -- "$pkg_dir/../.." && pwd)

mode="release"
case "${1:-}" in
  "") ;;
  --test-trap) mode="test-trap" ;;
  *)
    echo "usage: $0 [--test-trap]" >&2
    exit 2
    ;;
esac

# Where cargo writes. A relative CARGO_TARGET_DIR is relative to the caller's directory,
# so it is made absolute before leaving it.
target_dir=${CARGO_TARGET_DIR:-$root/target}
case "$target_dir" in
  /*) ;;
  *) target_dir="$(pwd)/$target_dir" ;;
esac

cd "$root"
# One flag per variable entry, so a checkout path with spaces stays one argument.
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$root=."
export CARGO_ENCODED_RUSTFLAGS

if [ "$mode" = "release" ]; then
  CARGO_TARGET_DIR="$target_dir"
  export CARGO_TARGET_DIR
  for build in release-wasm:merlion.wasm release-wasm-node:merlion-node.wasm; do
    profile=${build%:*}
    cargo build --locked --profile "$profile" --target wasm32-unknown-unknown -p merlion-wasm
    cp "$target_dir/wasm32-unknown-unknown/$profile/merlion_wasm.wasm" "$pkg_dir/${build#*:}"
  done
  node "$pkg_dir/scripts/record-sha256.mjs" "$pkg_dir"
else
  # A separate target dir keeps the feature build from invalidating the release one.
  CARGO_TARGET_DIR="$target_dir/wasm-test-trap"
  export CARGO_TARGET_DIR
  cargo build --locked --profile release-wasm --target wasm32-unknown-unknown \
    -p merlion-wasm --features test-trap
  cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release-wasm/merlion_wasm.wasm" \
    "$pkg_dir/test/merlion-test.wasm"
fi
