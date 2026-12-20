#!/bin/sh
# The `permissions.ask` block for Claude Code's `.claude/settings.json`
# that makes the harness ask before a person-only way past a guard runs
# (#249). It reads `writfold kb guard status --ways --json` and prints
# one `Bash(...)` entry for each command and one `Edit(...)` entry for
# each edited path of a way whose actor is `person`. The guard and the
# permission rule then say the same thing about one policy; neither is
# enforcement.
#
#   claude-permissions.sh [KB]
#
#   KB  the KB directory, when it is not found from here
#
# A `Bash(writfold kb status:*)` entry asks for every `status` write: a
# permission rule matches the words of a command, not its flags. Needs
# python3.
command -v python3 >/dev/null 2>&1 || { echo "needs python3" >&2; exit 2; }
if [ $# -ge 1 ]; then
  WAYS=$(writfold kb guard status --ways --json --kb "$1") || exit 1
else
  WAYS=$(writfold kb guard status --ways --json) || exit 1
fi
printf '%s' "$WAYS" | exec python3 -I -c '
import json, re, sys
ask = []
def add(entry):
    if entry not in ask:
        ask.append(entry)
for way in json.load(sys.stdin)["ways"]:
    if way["actor"] != "person":
        continue
    # Starting a session is a person act and no command; the checkpoint in
    # its row is the ordinary verb of an agent.
    if way["kind"] == "new-session":
        continue
    words = []
    for w in way["command"].split():
        if w.startswith(("-", "<", "(")) or w.isupper() or w.endswith("..."):
            break
        words.append(w)
    if words[:2] == ["writfold", "kb"]:
        add("Bash(%s:*)" % " ".join(words))
    elif way["kind"] == "edit":
        path = re.sub(r"<[a-z]+>", "*", way["record"])
        if "*" in path:
            path = path.rsplit("/", 1)[0] + "/**"
        add("Edit(**/%s)" % path)
print(json.dumps({"permissions": {"ask": ask}}, indent=2))
'
