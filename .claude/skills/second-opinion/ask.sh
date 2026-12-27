#!/usr/bin/env bash
# ask.sh NAME CHECKOUT PROMPT.md [FILE.md ...]
# One question about the design NAME to a model of another maker, through `pi`, with reading tools only.
# At most two questions a design; the second goes on in the session of the first.
# SECOND_OPINION_MODEL and SECOND_OPINION_THINKING choose the model.
set -euo pipefail

model=${SECOND_OPINION_MODEL:-gemini-4-carbon}
thinking=${SECOND_OPINION_THINKING:-max}
state=${XDG_STATE_HOME:-$HOME/.local/state}/writfold-second-opinion

[ $# -ge 3 ] || { sed -n '2,6s/^# //p' "$0" >&2; exit 2; }
name=$1 tree=$(realpath -e "$2") prompt=$(realpath -e "$3")
shift 3
[[ $name =~ ^[a-z0-9][a-z0-9-]*$ ]] || { echo "a name is lower-case letters, digits and -" >&2; exit 2; }
[ -f "$tree/.git" ] || { echo "$tree is no linked work tree: git worktree add --detach DIR HEAD" >&2; exit 2; }
command -v pi > /dev/null || { echo "pi is not installed" >&2; exit 2; }

mkdir -p "$state/$name"
cd "$state/$name"
exec 9> lock
flock -n 9 || { echo "a question on $name is still open" >&2; exit 3; }
round=1
[ -s 1.md ] && round=2
[ -s 2.md ] && { echo "both rounds on $name are used; settle the rest by a run, a proof or the owner" >&2; exit 3; }

files=("@$prompt")
for f in "$@"; do files+=("@$(realpath -e "$f")"); done
out=$state/$name/$round.md
status=0
(cd "$tree" && timeout 3000 pi -p --model "$model" --thinking "$thinking" \
    --session-dir "$state/$name/session" --session-id "$name" \
    --tools read,grep,find,ls --no-mcp --no-extensions --no-skills --no-context-files --no-approve \
    "${files[@]}" < /dev/null > "$out.part" 2> "$state/$name/$round.err") || status=$?
if [ "$status" -ne 0 ] || [ ! -s "$out.part" ]; then
    echo "no answer (exit $status); this round is not used up:" >&2
    tail -n 5 "$state/$name/$round.err" >&2
    exit 1
fi
mv "$out.part" "$out"
echo "round $round of 2: $out"
