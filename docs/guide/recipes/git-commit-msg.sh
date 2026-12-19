#!/bin/sh
# Git's commit-msg hook, guarded by the KB's rules (#722). Install:
#
#   cp git-commit-msg.sh .git/hooks/commit-msg && chmod +x .git/hooks/commit-msg
#
# Asks as for the neutral event `git commit`, however the commit was
# spelled. Git passes the message file as $1; the message is not part of the
# event. What the hook can and cannot read is as in git-pre-push.sh.
set -u
command -v writfold >/dev/null 2>&1 || {
    echo "commit-msg: writfold is not on PATH; this commit is not guarded" >&2
    exit 0
}
if [ -n "${WRITFOLD_SESSION:-}" ]; then
    writfold kb guard check --kind shell --command "git commit" --session "$WRITFOLD_SESSION"
else
    writfold kb guard check --kind shell --command "git commit"
fi
case $? in
0) exit 0 ;;
*)
    echo "commit-msg: refused by the KB's guard rules (see the reason above)" >&2
    exit 1
    ;;
esac
