#!/bin/sh
# A gate command that asks an evaluator (a model on this machine or a
# service) to judge files against a rubric (#266). Writfold runs it as it
# runs any command gate and reads only its exit status and the file it
# keeps:
#
#   0    the evaluator judged the rubric met
#   1    it judged a violation
#   2    it abstained, or its answer was unusable   (list 2 in unknown_exit)
#   127  the evaluator is not installed             (list 127 in unknown_exit)
#
# An unexpected failure must not exit 1: a failure is a judgment.
#
#   ask-model.sh ARTIFACTS_DIR RUBRIC FILE...
#
# `evaluate RUBRIC FILE...` stands for the team's own evaluator; replace it.
ARTIFACTS=$1
RUBRIC=$2
shift 2
command -v evaluate >/dev/null 2>&1 || exit 127
answer=$(evaluate "$RUBRIC" "$@")
status=$?
case $status in
  0|1) printf '%s\n' "$answer" > "$ARTIFACTS/result.json"; exit "$status" ;;
  *) exit 2 ;;
esac
