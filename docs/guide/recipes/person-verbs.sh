#!/bin/sh
# Guard rules that keep the person-only ways past a guard for people
# (#249). It reads the table `writfold kb guard status --ways --json` and
# prints one guard rule file per command (and one per edited path) for
# every way whose actor is `person`, each with `require = ["never"]`, so a
# matched call always takes the action.
#
#   person-verbs.sh [ACTION [KB]]
#
#   ACTION  ask (default) or deny
#   KB      the KB directory, when it is not found from here
#
# Each rule starts at a `# file: .writfold/guards/ID.toml` line; put the
# text below it in that file. A guard is not enforcement: it reads what
# the harness shows it, as a permission rule does ([hooks guide]). A rule
# on `writfold kb status` asks for every `status` write, because a rule
# matches the words of a command, not its flags. Needs python3.
command -v python3 >/dev/null 2>&1 || { echo "needs python3" >&2; exit 2; }
ACTION=${1:-ask}
case $ACTION in ask | deny) ;; *) echo "ACTION is ask or deny" >&2; exit 2 ;; esac
if [ $# -ge 2 ]; then
  WAYS=$(writfold kb guard status --ways --json --kb "$2") || exit 1
else
  WAYS=$(writfold kb guard status --ways --json) || exit 1
fi
printf '%s' "$WAYS" | exec python3 -I -c '
import json, re, sys
action = sys.argv[1]
seen = set()
def prefix(command):
    words = []
    for w in command.split():
        if w.startswith(("-", "<", "(")) or w.isupper() or w.endswith("..."):
            break
        words.append(w)
    return words
def emit(ident, body, why):
    if ident in seen:
        return
    seen.add(ident)
    print("# file: .writfold/guards/%s.toml" % ident)
    print("schema = \"writfold-guard-rule/1\"")
    print("id = \"%s\"" % ident)
    print("description = \"%s\"" % why)
    print("event = \"pre-tool-use\"")
    print(body)
    print("require = [\"never\"]")
    print("action = \"%s\"" % action)
    print()
for way in json.load(sys.stdin)["ways"]:
    if way["actor"] != "person":
        continue
    # Starting a session is a person act and no command; the checkpoint in
    # its row is the ordinary verb of an agent.
    if way["kind"] == "new-session":
        continue
    words = prefix(way["command"])
    if words[:2] == ["writfold", "kb"]:
        ident = "person-" + "-".join(words[2:])
        why = "a person decides: " + " ".join(words)
        emit(ident, "commands = [\"%s\"]" % " ".join(words), why)
    elif words[:1] == ["edit"] or way["kind"] == "edit":
        path = re.sub(r"<[a-z]+>", "*", way["record"])
        ident = "person-edit-" + re.sub(r"[^a-z]+", "-", path.strip(".")).strip("-")
        emit(ident, "tools = [\"Edit\", \"Write\", \"MultiEdit\", \"NotebookEdit\"]\npaths = [\"%s\"]" % path,
             "a person decides an edit of " + path)
' "$ACTION"
