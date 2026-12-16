#!/bin/sh
set -eu

for corpus in compat compat-sequence compat-state compat-gantt compat-quadrant sequence state gantt quadrant rings; do
  for font in link embed system; do
    pnpm bench determinism --corpus "$corpus" --font "$font"
  done
done
