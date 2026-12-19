#!/bin/sh
# Git's pre-push hook, guarded by the KB's rules (#722). Install:
#
#   cp git-pre-push.sh .git/hooks/pre-push && chmod +x .git/hooks/pre-push
#
# However a push is spelled in a shell (plain, inside `sh -c` with a
# variable, from a script, from an alias), Git runs this hook, so the
# guard does not depend on how the command was typed. The hook asks as for
# the neutral event `git push <remote>` and refuses on any answer but allow:
# exit 0 allow, 2 ask, 3 deny; a hook has no one to ask, so ask refuses.
# It reads what the repository can say (gates, delivery, publication, the
# run). It cannot read a `saw:` fact of an actor: Git does not say which
# agent called it. With `WRITFOLD_SESSION` exported, a rule with
# `saw_by = "session"` is judged against that session's ledger.
set -u
command -v writfold >/dev/null 2>&1 || {
    echo "pre-push: writfold is not on PATH; this push is not guarded" >&2
    exit 0
}
remote=${1:-origin}
if [ -n "${WRITFOLD_SESSION:-}" ]; then
    writfold kb guard check --kind shell --command "git push $remote" --session "$WRITFOLD_SESSION"
else
    writfold kb guard check --kind shell --command "git push $remote"
fi
case $? in
0) exit 0 ;;
*)
    echo "pre-push: refused by the KB's guard rules (see the reason above)" >&2
    exit 1
    ;;
esac
