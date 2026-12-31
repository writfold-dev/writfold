#!/bin/sh
set -eu
KB="${WRITFOLD_KB:-}"
RUN="${WRITFOLD_RUN:-}"
[ -n "$KB" ] && [ -n "$RUN" ] || { echo "reflected: WRITFOLD_KB and WRITFOLD_RUN required" >&2; exit 1; }
RUN_DIR=""
for d in "$KB/runs/$RUN" "$KB"/runs/*/"$RUN"; do
  [ -d "$d" ] && { RUN_DIR="$d"; break; }
done
[ -n "$RUN_DIR" ] || { echo "reflected: run dir not found" >&2; exit 1; }
TMP=$(mktemp)
trap 'rm -f "$TMP"' EXIT
[ -f "$RUN_DIR/checkpoint.md" ] && { cat "$RUN_DIR/checkpoint.md" >> "$TMP"; printf '\n' >> "$TMP"; }
for f in "$RUN_DIR"/checkpoints/*.md; do
  [ -f "$f" ] && { cat "$f" >> "$TMP"; printf '\n' >> "$TMP"; }
done
grep -Eiq '^[[:space:]]*reflection:' "$TMP" || { echo 'reflected: no checkpoint entry starts with "reflection:"' >&2; exit 1; }
if grep -Eiq '^[[:space:]]*no proposal([[:space:]:]|$)' "$TMP"; then
  exit 0
fi
GIT_DIR=$(git -C "$KB" rev-parse --git-dir 2>/dev/null || echo "$KB/.git")
case "$GIT_DIR" in /*) ;; *) GIT_DIR="$KB/$GIT_DIR" ;; esac
for dir in "$KB/.writfold/proposals" "$GIT_DIR/writfold/proposals"; do
  if [ -d "$dir" ]; then
    for f in "$dir"/*.json; do
      [ -f "$f" ] && grep -Fq "\"$RUN\"" "$f" && exit 0
    done
  fi
done
echo 'reflected: no proposal for this run, and no line starting "no proposal"' >&2
exit 1
