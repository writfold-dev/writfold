#!/bin/sh
# Check the drafts beside the RFC (docs/rfcs/2026-12-26-crawl-border.md).
#
#   sh check.sh lean          # Border.lean, then every mutant of mutants.py
#   sh check.sh probe BIN     # what a released writfold-crawl does when a page is unchanged
#   sh check.sh gate          # the recipe's gate, run for real with a stand-in for the check verb
#
# `lean` needs Lean 4.35 (core only): it is in the project's proof image. Set
# LEAN to name it elsewhere. `probe` needs a `writfold-crawl` binary and
# python3; it opens no network (the pages come from a world file) and writes
# only under a temporary folder. `gate` needs a released `writfold` on PATH
# (see gate.sh). Run in no gate: these are drafts.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
lean)
  ${LEAN:-lean} "$here/Border.lean"
  echo "LEAN ok: Border.lean"
  python3 "$here/mutants.py"
  ;;
probe)
  bin=${2:?usage: sh check.sh probe /path/to/writfold-crawl}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  cd "$work"
  cat > crawl.toml <<'EOF'
schema = "writfold-crawl/1"
source = "web"
default_ttl = "1h"
allow = ["https://example.org"]

[seed.a]
url = "https://example.org/a"
EOF
  # One run: the clock, the status the page answers with, the word wanted.
  step() {
    printf '{ "now": "%s", "responses": { "https://example.org/a": { "status": %s, "body": "same bytes\\n", "media_type": "text/plain", "etag": "\\"e1\\"" } } }\n' "$1" "$2" > world.json
    "$bin" run --config crawl.toml --store store --out out --world world.json || true
    python3 - "$1" "$3" <<'EOF'
import json, sys
o = json.load(open("out/report.json"))["outcomes"][0]
print(f"  asked {sys.argv[1]}: {o['outcome']}, the report says seen={o['seen']}")
sys.exit(0 if o["outcome"] == sys.argv[2] else 1)
EOF
  }
  echo "a page with a lifetime of one hour, whose bytes never change:"
  step 2026-12-26T09:00:00Z 200 kept
  step 2026-12-26T15:00:00Z 200 kept
  step 2026-12-26T15:30:00Z 200 kept
  step 2026-12-26T16:00:00Z 304 reused
  records=$(find store -name '*.snapshot.json' | wc -l)
  taken=$(sed -n 's/.*"taken": "\(.*\)".*/\1/p' store/snapshots/*/*.snapshot.json)
  echo "  the store holds $records record, taken=$taken"
  if [ "$records" = 1 ] && [ "$taken" = 2026-12-26T09:00:00Z ]; then
    echo "PROBE as the RFC says: the looks of 15:00, 15:30 and 16:00 are in no record;"
    echo "  the page was fetched again at 15:30, half an hour after a fetch, and the"
    echo "  304 of 16:00 reports a time seven hours old against a lifetime of one."
  else
    echo "PROBE differs from the RFC: read its Motivation again"
    exit 1
  fi
  ;;
gate)
  sh "$here/gate.sh"
  ;;
*)
  echo "usage: sh check.sh lean | probe BIN | gate" >&2
  exit 2
  ;;
esac
