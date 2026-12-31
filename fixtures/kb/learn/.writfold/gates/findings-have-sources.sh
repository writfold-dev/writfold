#!/bin/sh
# Starter gate: pass when this run recorded either:
# - an explicit `no findings` line in a checkpoint, or
# - a tracked claim/citation whose cited source files exist in this repo.
set -eu

KB="${WRITFOLD_KB:-}"
RUN="${WRITFOLD_RUN:-}"
if [ -z "$KB" ] || [ -z "$RUN" ]; then
  echo "findings-have-sources: WRITFOLD_KB and WRITFOLD_RUN must be set" >&2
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
  echo "findings-have-sources: run directory for $RUN not found" >&2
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

if grep -Eiq '^[[:space:]]*no findings([[:space:]:]|$)' "$TMP_CP"; then
  exit 0
fi

HAS_CLAIM=0
if grep -Fq '⟦cite ' "$TMP_CP"; then
  HAS_CLAIM=1
  for path in $(sed -n 's/.*⟦cite [^⟧]*path=\([^ ⟧]*\).*/\1/p' "$TMP_CP"); do
    if [ ! -e "$path" ] && [ ! -e "$KB/$path" ]; then
      echo "findings-have-sources: cited path $path does not exist" >&2
      exit 1
    fi
  done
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
        HAS_CLAIM=1
      fi
    done
  fi
done

if [ "$HAS_CLAIM" -eq 1 ]; then
  exit 0
fi

echo 'findings-have-sources: no sourced claim found for this run, and no line starting "no findings"' >&2
exit 1
