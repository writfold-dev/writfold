set -u
writfold kb checkpoint --new-run --project fixture --task "retire api" --note started >/dev/null
RUN=$(ls runs | head -1)
writfold kb vocab check
writfold kb gate run decommission --record billing --run "$RUN" --repo .
writfold kb status api --set retired
