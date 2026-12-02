set -u
writfold kb checkpoint --new-run --project fixture --task "retire api" --note started >/dev/null
RUN=$(ls runs | head -1)
writfold kb vocab check
writfold kb gate run decommission --record api --run "$RUN" --repo .
writfold kb record asset auditors --kind org/team --name "Auditors" >/dev/null
writfold kb status api --set retired
