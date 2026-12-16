#!/bin/sh
set -eu

deps() { awk '/^\[dependencies\]/{f=1;next} /^\[/{f=0} f && NF && !/^[[:space:]]*#/' "$1"; }
fail=0
if [ -n "$(deps crates/merlion-render/Cargo.toml)" ]; then
  echo "::error file=crates/merlion-render/Cargo.toml::[dependencies] must be empty"; fail=1
fi
for c in crates/merlion-cli/Cargo.toml crates/merlion-wasm/Cargo.toml; do
  if deps "$c" | grep -v '^merlion-render[[:space:]]*='; then
    echo "::error file=$c::only merlion-render is allowed in [dependencies]"; fail=1
  fi
done
for p in packages/*/package.json; do
  # shellcheck disable=SC2016 # the backticks are JavaScript, not shell
  node -e 'const p=require("./"+process.argv[1]); const d=p.dependencies; if (!d || Object.keys(d).length) { console.log(`::error file=${process.argv[1]}::"dependencies" must be {}`); process.exit(1) }' "$p" || fail=1
done
exit "$fail"
