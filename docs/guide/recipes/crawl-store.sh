#!/bin/sh
# Rehearse the crawl border gate and the pair rule (#1621) with a foreign second writer.
#   sh docs/guide/recipes/crawl-store.sh DIR    DIR must not exist
# Needs writfold, Git, awk (to copy the guide's examples), grep, sed and sha256sum.
set -eu
GUIDE=$(cd "$(dirname "$0")/.." && pwd)
STANDIN=$GUIDE/../../fixtures/crawl/bin
[ -x "$STANDIN/crawl" ] || { echo 'missing crawl stand-in' >&2; exit 1; }
mkdir "$1"
DIR=$(cd "$1" && pwd)
export PATH="$STANDIN:$PATH" WRITFOLD_KB_REPOS="$DIR"
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" || [ "$?" = 2 ]; }
store() { git -C "$DIR/crawl-store" "$@"; }
# Use the guide's actual definitions, not a second copy.
example() {
    awk -v path="$1" '$0 == "# " path {copy=1; next} copy && /^```/ {exit} copy' \
        "$GUIDE/stores.md" > "$1"
    test -s "$1"
}

say 'a store with one branch for the crawl, and a KB with a run'
git init -q -b main "$DIR/crawl-store"
store remote add origin git@example.org:team/crawl-store.git
printf '* -text -filter\n' > "$DIR/crawl-store/.gitattributes"
store add .gitattributes
store commit -qm 'Keep the original bytes'
store checkout -qb captures
git init -q -b main "$DIR/kb"
cd "$DIR/kb"
writfold kb init >/dev/null
mkdir -p .writfold/stores .writfold/sources .writfold/gates notes
example .writfold/stores/crawl-store.toml
example .writfold/sources/web.toml
example .writfold/gates/sources-crawled.toml
printf 'web https://example.invalid/limits\n' > .writfold/gates/crawl.owed
writfold kb checkpoint --new-run --project kb --task 'Crawl rehearsal' --note 'started' >/dev/null
git add -A && git commit -qm 'Declare a store, a source lifetime and a crawl gate'

# Crawl (foreign writer) -> commit in store -> gate runs the check alone.
for pair in "1:finding" "2:incomplete" "3:unsound" "0:ok"; do
    code=${pair%%:*}
    mode=${pair#*:}
    say "hand-in exit $code ($mode)"
    CRAWL_STANDIN_MODE=$mode crawl run --owed .writfold/gates/crawl.owed --store "$DIR/crawl-store/crawl"
    store add crawl && store commit -qm "Crawl ($mode)"
    show writfold kb gate run sources-crawled
done

say 'checks kept with the receipts'
cat runs/*/evidence/sources-crawled-*/check.json runs/*/*/evidence/sources-crawled-*/check.json 2>/dev/null || true

say 'only the owed list changed'
printf 'ticket TCK-99\n' >> .writfold/gates/crawl.owed
show writfold kb gate status
git restore .writfold/gates/crawl.owed

say 'cite both the source and the committed copy'
path=$(store ls-files crawl/blobs | grep -v '\.snapshot\.json$')
pair=$(writfold kb cite make crawl-store "$path" 1-1 | grep -o '⟦cite .*')
test "$(printf '%s\n' "$pair" | wc -l)" = 2
claim() {
    printf '# Export limits\n\nThe page allows ten exports per day.\n' > notes/limits.md
    if [ "$#" = 0 ]; then
        printf '%s\n' "$pair" >> notes/limits.md
    else
        printf '%s\n' "$pair" | sed "/kind=web/s/seen=[^ ⟧]*/seen=$1/" >> notes/limits.md
    fi
    cat notes/limits.md
}
claim
git add -A && git commit -qm 'Keep the gate evidence and cite the pair'
store mv crawl archive && store commit -qm 'Reorganise the store'
say 'after reorganising, both citations are fresh'
show writfold kb stale notes/limits.md

say 'an expired source and a fresh copy'
claim 2000-01-01T00:00Z
show writfold kb stale notes/limits.md

say 'delete the only branch reaching the pin (never do this in a real store)'
store checkout -q main
store branch -qD captures
show writfold kb stale notes/limits.md
