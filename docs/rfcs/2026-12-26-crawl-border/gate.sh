#!/bin/sh
# The recipe's gate, run for real: `sh check.sh gate` (the RFC's "The gate").
#
# Needs a released `writfold` on PATH (0.6.0-dev.91.4 was used), git and
# python3. The check verb does not exist yet, so a stand-in plays it: it
# reads committed bytes of the store at origin/HEAD and writes check.json.
# Three things are shown: the check alone is `satisfied` in one run; a
# command that crawls and commits while the gate runs is `unknown`; and a
# receipt goes stale when the store's files move. Everything is under a
# temporary folder; no network is opened.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
who="-c user.name=probe -c user.email=probe@example.invalid"
mkdir "$work/repos" && cd "$work/repos"
git init -q --bare origin-store.git
git clone -q origin-store.git crawl-store 2>/dev/null
cd crawl-store && git checkout -q -b main
printf '* -text -filter\n' > .gitattributes
mkdir -p crawl/snapshots/a crawl/reports
printf 'Limit: 40\n' > crawl/snapshots/a/body.txt
sha=$(sha256sum crawl/snapshots/a/body.txt | cut -d' ' -f1)
printf '{"schema":"writfold-snapshot/1","file":"body.txt","sha256":"%s","bytes":10,"source":"web","locator":"https://example.org/a","status":"ok","taken":"2026-12-26T09:00:00Z","by":"stand-in 0.1"}\n' "$sha" > crawl/snapshots/a/body.txt.snapshot.json
printf '{"schema":"writfold-crawl-report/2","by":"stand-in 0.1","started":"2026-12-26T09:00:00Z","ended":"2026-12-26T09:00:05Z","stop":"done","claimed":"whole","outcomes":[{"source":"web","locator":"https://example.org/a","outcome":"kept","file":"snapshots/a/body.txt","sha256":"%s","seen":"2026-12-26T09:00:00Z"}],"left":[],"findings":[]}\n' "$sha" > crawl/reports/20261226T090000Z-r1.json
git add -A && git $who commit -qm crawl && git push -q origin main && git remote set-head origin main
mkdir ../kb && cd ../kb && git init -q -b main . && writfold kb init . > /dev/null 2>&1
mkdir -p .writfold/stores .writfold/gates
cat > .writfold/stores/crawl-store.toml <<'E'
schema = "writfold-store/1"
name = "crawl-store"
url = "git@example.org:team/crawl-store.git"
role = "attached"
freshness = "pinned"
E
printf 'web https://example.org/a\n' > .writfold/gates/crawl.owed
cat > .writfold/gates/check-standin.sh <<'E'
#!/bin/sh
# $1 the gate's folder, $2 artifacts, $3 the store's clone.
set -eu
store=$3; rev=$(git -C "$store" rev-parse origin/HEAD)
report=$(git -C "$store" ls-tree -r --name-only "$rev" -- crawl/reports | sort | tail -1)
git -C "$store" show "$rev:$report" > "$2/report.tmp"
rsha=$(sha256sum "$2/report.tmp" | cut -d' ' -f1)
python3 - "$store" "$rev" "$2/report.tmp" "$1/crawl.owed" <<'PY' || { rc=$?; rm -f "$2/report.tmp"; exit $rc; }
import hashlib, json, subprocess, sys
store, rev, report, owed = sys.argv[1:]
show = lambda p: subprocess.run(["git", "-C", store, "show", f"{rev}:crawl/{p}"], capture_output=True, check=True).stdout
r = json.load(open(report))
rows = {(o["source"], o["locator"]): o for o in r["outcomes"]}
keys = [tuple(l.split(" ", 1)) for l in open(owed).read().splitlines() if l]
if not keys or r["stop"] != "done" or r["left"] or r["claimed"] != "whole": sys.exit(2)
for k in keys:
    o = rows.get(k)
    if o is None or o["outcome"] not in ("kept", "reused", "confirmed"): sys.exit(2)
    rec = json.loads(show(o["file"] + ".snapshot.json"))
    if rec["sha256"] != o["sha256"] or hashlib.sha256(show(o["file"])).hexdigest() != o["sha256"]: sys.exit(3)
PY
rm -f "$2/report.tmp"
printf '{"schema":"writfold-crawl-check/1","store":"crawl-store","rev":"%s","report":"%s","report_sha256":"%s","handin":"whole"}\n' "$rev" "$report" "$rsha" > "$2/check.json"
E
cat > .writfold/gates/crawl-then-check.sh <<'E'
#!/bin/sh
# What the gate must not be: a crawl and a commit while it runs.
set -eu
s=$3
sed 's/09:00:00Z/16:00:00Z/' "$s/crawl/snapshots/a/body.txt.snapshot.json" > "$s/crawl/snapshots/a/body.txt.20261226T160000Z.snapshot.json"
git -C "$s" add -A && git -C "$s" -c user.name=probe -c user.email=probe@example.invalid commit -qm confirm && git -C "$s" push -q origin main
exec sh "$1/check-standin.sh" "$@"
E
gate() {
  cat > ".writfold/gates/$1.toml" <<E
schema = "writfold-gate/1"
id = "$1"
version = 1
class = "mechanical"
argv = ["sh", "{gate}/$2", "{gate}", "{artifacts}", "../crawl-store"]
timeout_seconds = 120
scope = [".writfold/stores/crawl-store.toml", "repo:crawl-store/crawl/**"]
inputs = ["crawl.owed"]
unknown_exit = [2]
retain = ["check.json"]
E
}
gate sources-crawled check-standin.sh
gate crawl-inside crawl-then-check.sh
git add -A && git $who commit -qm init
WRITFOLD_KB_REPOS="$work/repos"; export WRITFOLD_KB_REPOS
writfold kb checkpoint --new-run --project demo --task crawl --note start --kb . > /dev/null 2>&1
word() { sed -n "s/^gate $1 \[\([a-z]*\)\] mechanical \([a-z]*\).*/\1 \2/p" | head -1; }
bad=0
want() { # what was asked, got, wanted
  if [ "$2" = "$3" ]; then echo "ok   $1: $2"; else echo "FAIL $1: wanted $3, got ${2:-nothing}"; bad=1; fi
}
want "the check alone, one run" "$(writfold kb gate run sources-crawled --kb . 2>&1 | word sources-crawled)" "satisfied pass"
ls runs/*/evidence/*/check.json > /dev/null 2>&1 && echo "ok   check.json is kept with the receipt" || { echo "FAIL check.json is not kept"; bad=1; }
want "a crawl and a commit inside the gate" "$(writfold kb gate run crawl-inside --kb . 2>&1 | word crawl-inside)" "stale unknown"
want "the first receipt, after the store moved" "$(writfold kb gate status --kb . 2>&1 | word sources-crawled)" "stale pass"
want "the check alone, again" "$(writfold kb gate run sources-crawled --kb . 2>&1 | word sources-crawled)" "satisfied pass"
[ "$bad" = 0 ] && echo "GATE ok" || { echo "GATE FAILED"; exit 1; }
