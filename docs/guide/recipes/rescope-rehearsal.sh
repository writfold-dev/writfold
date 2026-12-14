#!/bin/sh
# Rehearse a scope change mid-run (#374, run-graph guide: "A scope change
# mid-run"): a task record the design step relies on, an edit of that
# record, a restructure of the code, a spliced `rescope` template, and a
# guard on `git push` that requires `gates.met` and `plan.fresh`. Each case
# prints a "## " section with what `plan status`, `gate status` and
# `guard check` said.
#
# Run by apps/writfold/tests/kb_rescope_recipe.rs on the binary the test
# suite builds.
#
# What it is meant to show, case by case:
#   1. the design step done on the task record; the push allowed
#   2. the record edited and nothing else: the step reads `[done] !stale`
#      naming the premise, and `plan.fresh` denies the push (#377)
#   3. the code restructured: the design gate whose scope covers it is
#      stale and the push is denied; a design gate scoped over a document
#      that did not change stays satisfied (the case a scope does not hold)
#   4. `plan use rescope`: the spliced steps are current, the push denied
#   5. the spliced steps closed: the original design step still relies on
#      the record as it was, so the push is still denied
#   6. a person adopts the record as it is now for that step
#      (`plan repin --premise`): the push allowed again
#   7. the record edited again: a mechanical gate that declares it under
#      `premises` is stale, and so is every step that relies on it
#
#   rescope-rehearsal.sh DIR     DIR must not exist
#
# Needs `writfold` and `git` on PATH. Nothing outside DIR is written.
set -eu
DIR=$1
[ ! -e "$DIR" ] || { echo "refusing: $DIR exists" >&2; exit 1; }
mkdir -p "$DIR" && DIR=$(cd "$DIR" && pwd)
export GIT_AUTHOR_NAME=rehearsal GIT_AUTHOR_EMAIL=rehearsal@example.invalid
export GIT_COMMITTER_NAME=rehearsal GIT_COMMITTER_EMAIL=rehearsal@example.invalid
unset WRITFOLD_KB WRITFOLD_SESSION WRITFOLD_KB_WORK
say() { printf '\n## %s\n' "$*"; }
show() { printf '$ %s\n' "$*"; "$@" || true; }
gate() { # id, shell check, scope pattern
    printf 'schema = "writfold-gate/1"\nid = "%s"\nversion = 1\nclass = "mechanical"\nargv = ["sh", "-c", "%s"]\ntimeout_seconds = 30\nscope = ["%s"]\n' "$1" "$2" "$3"
}
push() { show writfold kb guard check --kind shell --command 'git push' --cwd "$DIR/service"; }
ticket() { sed -i "s/^summary: .*/summary: $1/" "$DIR"/kb/ktlo/*/task-1-*.md; }

say "setup: a service with its design gates and a push guard, a KB with the task record and two templates"
git init -q -b main "$DIR/service"
cd "$DIR/service"
mkdir -p src docs .writfold/gates .writfold/guards
echo "layout: one module" > src/app.txt
echo "# Design: one module" > docs/design.md
gate design-review 'grep -q ^layout: src/app.txt' 'src/**' > .writfold/gates/design-review.toml
gate design-doc 'test -f docs/design.md' 'docs/design.md' > .writfold/gates/design-doc.toml
gate unit 'test -f src/app.txt' 'src/**' > .writfold/gates/unit.toml
gate brief-current 'test -f docs/design.md' 'docs/design.md' > .writfold/gates/brief-current.toml
printf 'premises = ["TASK-1"]\n' >> .writfold/gates/brief-current.toml
cat > .writfold/guards/push-needs-gates.toml <<'TOML'
schema = "writfold-guard-rule/1"
id = "push-needs-gates"
event = "pre-tool-use"
commands = ["git push"]
require = ["run.current", "gates.met", "plan.fresh"]
action = "deny"
description = "push only when every gate the plan names is met and every done step still holds"
TOML
git add -A && git commit -qm "service, its gates and the push guard"
git init -q -b main "$DIR/kb"
cd "$DIR/kb"
writfold kb init >/dev/null
mkdir -p .writfold/plans .git/writfold
printf '# local repository map\nservice %s\n' "$DIR/service" > .git/writfold/repos
cat > .writfold/plans/change.toml <<'TOML'
schema = "writfold-plan/1"
name = "change"
description = "design on the task record, implement, deliver"
steps = ["design: design-review design-doc premise=TASK-1", "implement: unit", "deliver:"]
TOML
cat > .writfold/plans/rescope.toml <<'TOML'
schema = "writfold-plan/1"
name = "rescope"
description = "the scope changed: update the brief, check the design again, review the new code"
steps = ["brief: brief-current", "design: design-review premise=TASK-1", "review: unit"]
TOML
writfold kb record ticket TASK-1 --title "Report status" --status todo \
    --summary "report status from one module" >/dev/null
git add -A && git commit -qm "KB with the task record and the templates"
export WRITFOLD_KB="$DIR/kb"
cd "$DIR/service"
writfold kb checkpoint --new-run --project service --task "report status" --note "started" >/dev/null
show writfold kb plan set change

say "1. the design step is done on the task record; the push is allowed"
writfold kb gate run design-review >/dev/null
writfold kb gate run design-doc >/dev/null
show writfold kb plan advance
writfold kb gate run unit >/dev/null
push

say "2. the task record is edited, and nothing else: the done step is stale, and plan.fresh denies the push"
ticket "report status from two modules: the user asked for a split"
show writfold kb plan status
push

say "3. the restructure: code in the design gate's scope changes"
echo "layout: two modules" > src/app.txt
show writfold kb gate status
push

say "4. the rescope template is spliced before the current step"
show writfold kb plan use rescope
show writfold kb plan status
push

say "5. the spliced steps are closed: brief, design on the record as it is now, review; the original design step still stands on the old record"
writfold kb gate run brief-current >/dev/null
show writfold kb plan advance
writfold kb gate run design-review >/dev/null
show writfold kb plan advance
writfold kb gate run unit >/dev/null
show writfold kb plan advance
show writfold kb plan status
push

say "6. a person reviews the record as it is now and adopts it for the original design step"
rev=$(git -C "$DIR/kb" hash-object "$DIR"/kb/ktlo/*/task-1-*.md)
show writfold kb plan repin --step change#1/design --premise TASK-1 --revision "$rev" \
    --reason "the split is what the design step now stands on" --by owner
push

say "7. the task record is edited again: the gate that declares it as a premise is stale"
ticket "report status from two modules and a queue"
show writfold kb gate status
push
