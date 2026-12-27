#!/bin/sh
# Run from the receiver's checkout of the workflow commit, never the PR.
# Arguments: absolute binary, public upstream (local path in tests), PR
# number, event base and event head. The upstream and main are receiver choices.
set -eu
umask 077
refuse() { echo "handoff-status: $*" >&2; exit 3; }
[ "$#" -eq 5 ] || refuse 'expected BINARY UPSTREAM PR BASE HEAD'
binary=$1 upstream=$2 pr=$3 base=$4 candidate=$5
case "$binary" in /*) ;; *) refuse 'expected an absolute receiver binary path' ;; esac
case "$pr" in ''|*[!0-9]*) refuse 'expected a pull request number' ;; esac
[ "$(git rev-parse --verify HEAD)" = "$base" ] || refuse 'procedure checkout differs from event base'

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
trap 'exit 1' HUP INT TERM
repo=$scratch/subject.git
kb=$scratch/kb
# Acquire the *base repository's* two refs together. No PR-supplied URL,
# checkout of a candidate script, reuse of a prior KB or push credential.
export GIT_TERMINAL_PROMPT=0 GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
git init -q --bare --template= "$repo"
git -C "$repo" fetch -q --no-tags --no-recurse-submodules -- "$upstream" \
    refs/heads/main:refs/heads/main "refs/pull/$pr/head:refs/heads/review"
[ "$(git -C "$repo" rev-parse --verify refs/heads/review)" = "$candidate" ] ||
    refuse 'pull request head changed since the event'

# Do not pass Actions environment variables or ambient KB pointers to the
# receiver. This is environment hygiene, NOT a sandbox for executing PR code.
wf() { env -i PATH=/usr/bin:/bin HOME="$scratch" TMPDIR="$scratch" "$binary" "$@"; }
git init -q -b main --template= "$kb"
(
    cd "$kb"
    wf kb init >/dev/null
    git add -A
    git diff --cached --quiet ||
        git -c user.name=receiver -c user.email=receiver@example.invalid commit -qm 'receiver KB'
)
printf 'PR #%s policy=%s candidate=%s\n' "$pr" "$base" "$candidate"
wf kb handoff receive --kb "$kb" --repo "$repo" --project service \
    --protected refs/heads/main --old "$base" --candidate "$candidate"
