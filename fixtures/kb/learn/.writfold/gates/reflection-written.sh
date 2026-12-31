#!/bin/sh
# Starter gate: pass when this run holds a checkpoint starting with
# `reflection:` AND either a proposal for this run (record or flow change)
# or a checkpoint line starting with `no proposal`.
set -eu

KB="${WRITFOLD_KB:-}"
RUN="${WRITFOLD_RUN:-}"
if [ -z "$KB" ] || [ -z "$RUN" ]; then
  echo "reflection-written: WRITFOLD_KB and WRITFOLD_RUN must be set" >&2
  exit 1
fi

RUN_DIR=""
for d in "$KB/runs/$RUN" "$KB"/runs/*/"$RUN"; do
  if [ -d "$d" ]; then
    RUN_DIR="$d"
    break
  fi
done
if [ -z "$RUN_DIR" ]; then
  echo "reflection-written: run directory for $RUN not found" >&2
  exit 1
fi

TMP_CP=$(mktemp)
trap 'rm -f "$TMP_CP"' EXIT
if [ -f "$RUN_DIR/checkpoint.md" ]; then
  cat "$RUN_DIR/checkpoint.md" >> "$TMP_CP"
  printf '\n' >> "$TMP_CP"
fi
for f in "$RUN_DIR"/checkpoints/*.md; do
  if [ -f "$f" ]; then
    cat "$f" >> "$TMP_CP"
    printf '\n' >> "$TMP_CP"
  fi
done

if ! grep -Eiq '^[[:space:]]*reflection:' "$TMP_CP"; then
  echo 'reflection-written: no checkpoint entry starts with "reflection:"' >&2
  exit 1
fi

if grep -Eiq '^[[:space:]]*no proposal([[:space:]:]|$)' "$TMP_CP"; then
  exit 0
fi

GIT_DIR=$(git -C "$KB" rev-parse --git-dir 2>/dev/null || echo "$KB/.git")
case "$GIT_DIR" in
  /*) ;;
  *) GIT_DIR="$KB/$GIT_DIR" ;;
esac
for dir in "$KB/.writfold/proposals" "$GIT_DIR/writfold/proposals"; do
  if [ -d "$dir" ]; then
    for f in "$dir"/*.json; do
      if [ -f "$f" ] && grep -Fq "\"$RUN\"" "$f"; then
        exit 0
      fi
    done
  fi
done

echo 'reflection-written: no proposal for this run, and no line starting "no proposal"' >&2
exit 1
