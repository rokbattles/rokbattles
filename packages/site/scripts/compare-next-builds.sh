#!/bin/sh
# Compare two completed 'next build --analyze' outputs with the site's report tools.
set -eu

if [ "$#" -ne 2 ]; then
  echo "Usage: sh packages/site/scripts/compare-next-builds.sh BASE_BUILD HEAD_BUILD" >&2
  exit 1
fi

scripts=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
summary=diagnostics/analyze/data/route-summaries.json
for build in "$@"; do
  for file in "$summary" prerender-manifest.json; do
    if [ ! -f "$build/$file" ]; then
      echo "Missing $build/$file. Run pnpm -F @rokbattles/site build --analyze in each checkout." >&2
      exit 1
    fi
  done
done

scratch=$(mktemp -d "${TMPDIR:-/tmp}/next-bundles.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 1' HUP INT TERM

python3 "$scripts/measure-next-gzip.py" -- "$1" > "$scratch/base.json"
python3 "$scripts/measure-next-gzip.py" -- "$2" > "$scratch/head.json"
node "$scripts/compare-next-bundles.mjs" \
  "$1/$summary" "$2/$summary" "$scratch/base.json" "$scratch/head.json" > "$scratch/report.md"

if [ -s "$scratch/report.md" ]; then
  cat "$scratch/report.md"
else
  echo "No route additions, removals or comparable size changes of at least 1 KiB." >&2
fi
