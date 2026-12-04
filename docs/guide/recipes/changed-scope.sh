#!/bin/sh
# The files a change touches, as a writfold-manifest/1 (#375): a scope
# gate's command for a generated checklist with units = "each".
#
#   changed-scope.sh --base REF --out FILE [-- PATHSPEC...]
#
# Lists every file that differs between the merge base of REF and HEAD and
# the work tree, untracked files included (ignored ones are not), limited
# to the pathspecs after `--` (keep them inside the gate's `scope`). Each
# member's `id` and `path` are the path; its `digest` is the SHA-256 of the
# file's bytes, or the word `absent` for a deleted file. It writes
# `coverage` `complete` only when REF resolves and every Git command
# answered; otherwise it writes `partial` with no members and exits 2, so
# the gate fails. Uses Git, sha256sum and sed only.
#
# .writfold/gates/changed.toml:
#   argv = ["sh", "{gate}/changed-scope.sh", "--base", "origin/main",
#           "--out", "{artifacts}/manifest.json", "--", "src"]
#   scope = ["src/**"]
#   retain = ["manifest.json"]
set -u
base=""
out=""
while [ $# -gt 0 ]; do
    case $1 in
        --base) base=${2:-}; shift 2 || exit 1 ;;
        --out) out=${2:-}; shift 2 || exit 1 ;;
        --) shift; break ;;
        *) echo "changed-scope.sh: unknown argument $1" >&2; exit 1 ;;
    esac
done
[ -n "$base" ] && [ -n "$out" ] || { echo "usage: changed-scope.sh --base REF --out FILE [-- PATHSPEC...]" >&2; exit 1; }

partial() {
    printf '{"schema": "writfold-manifest/1", "coverage": "partial", "members": []}\n' > "$out"
    echo "changed-scope.sh: $1; coverage partial" >&2
    exit 2
}

# A JSON string's body: backslash and quote escaped.
quote() { printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'; }

top=$(git rev-parse --show-toplevel 2>/dev/null) || partial "not in a Git work tree"
cd "$top" || partial "cannot enter $top"
merge=$(git merge-base "$base" HEAD 2>/dev/null) || partial "the base $base does not resolve"
list=$(mktemp) || partial "no temporary file"
trap 'rm -f "$list"' EXIT
git diff --name-only --no-renames -z "$merge" -- "$@" > "$list" || partial "git diff failed"
git ls-files --others --exclude-standard -z -- "$@" >> "$list" || partial "git ls-files failed"

{
    printf '{"schema": "writfold-manifest/1", "coverage": "complete", "base": "%s", "members": [' "$(quote "$base")"
    first=1
    tr '\0' '\n' < "$list" | LC_ALL=C sort -u | while IFS= read -r path; do
        [ -n "$path" ] || continue
        if [ -f "$path" ]; then
            digest="sha256:$(sha256sum < "$path" | cut -c1-64)"
        else
            digest=absent
        fi
        [ $first = 1 ] || printf ', '
        first=0
        p=$(quote "$path")
        printf '{"id": "%s", "path": "%s", "digest": "%s"}' "$p" "$p" "$digest"
    done
    printf ']}\n'
} > "$out" || partial "cannot write $out"
