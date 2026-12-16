#!/bin/sh
set -eu

test -d docs/dist
if grep -rEl --include='*.html' 'data-language="mermaid"|class="language-mermaid"' docs/dist; then
  echo "::error::unrendered mermaid blocks in the pages above"
  exit 1
else
  status=$?
  [ "$status" -eq 1 ] || exit "$status"
fi
echo "$(grep -ro --include='*.html' '<svg[^>]*class="merlion ' docs/dist | wc -l) diagrams rendered"
