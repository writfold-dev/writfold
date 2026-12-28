#!/bin/sh
# The `proofs` gate (docs/writfold/aeneas.md), run at container start in the image
# proofs/Dockerfile builds: regenerate the translation and refuse drift
# against the committed proofs/Extracted/, build the proofs, audit every
# theorem's axioms, refuse a claim whose `total` theorem tauten would not
# accept (proofs/total_check.py), then calibrate with mutants that must fail: the calculus's
# core mutants, which take seconds each, then the kernel's. Arguments go
# to proofs/mutants.py: none runs every mutant; `--only a,b` runs those
# (the `[gate] try` form `cargo tauten proofs --level ship` uses, #91).
# WRITFOLD_MUTANTS_FIRST (set by scripts/release claims) names the mutants
# new or changed since the record: they run first, and if one fails the
# others are not started and the stage fails (#364). Each mutant worker runs
# on its own CPU set (proofs/lean_build.py, #363).
# The calculus's core mutants (laws/core_mutants.py, #361) are their own
# stage: WRITFOLD_CORE_MUTANTS=all runs every one, =none only their static
# checks, =a,b those (#390); unset means all. scripts/release claims sets it
# to the core mutants whose entry or calculus import cone changed since the
# proof record's commit (laws/core_mutants.py --stale). It runs before the
# kernel mutants: a core mutant that breaks more than it names stops the gate
# in seconds, not after hours of kernel mutants.
set -eu
cd "$(dirname "$0")/.."
started="$(date +%s)"
stamp() { echo "[$(( $(date +%s) - started ))s] $*"; }

stamp "extract: charon $(charon version) / aeneas $(aeneas -version)"
rm -rf /tmp/gate-extract
sh proofs/extract.sh crates/writfold-core /tmp/gate-extract

stamp "drift check against proofs/Extracted"
if ! diff -ru proofs/Extracted /tmp/gate-extract; then
    echo "FAIL: proofs/Extracted differs from a fresh translation of crates/writfold-core;" >&2
    echo "      run 'sh proofs/refresh.sh' and commit the result" >&2
    exit 1
fi

stamp "lake build"
cd proofs
lake build
stamp "axiom audit"
lake env lean Audit.lean
cd ..

stamp "total theorems"
python3 proofs/total_check.py

stamp "law coverage"
python3 laws/law_coverage.py

case "${WRITFOLD_CORE_MUTANTS:-all}" in
    none)
        stamp "core mutants: static checks only (no entry or calculus cone changed since the record)"
        python3 laws/core_mutants.py --check-sites
        ;;
    all)
        stamp "core mutants"
        python3 laws/core_mutants.py
        ;;
    *[!A-Za-z0-9,_-]*)
        echo "FAIL: WRITFOLD_CORE_MUTANTS must be all, none or core mutant names, comma-separated" >&2
        exit 1
        ;;
    *)
        stamp "core mutants: those whose entry or calculus cone changed since the record"
        python3 laws/core_mutants.py --only "$WRITFOLD_CORE_MUTANTS"
        ;;
esac

cal_mode="${TAUTEN_CALIBRATE:-lean}"
if [ "$cal_mode" = "lean" ]; then
    stamp "mutant calibration (in-Lean)"
    python3 proofs/calibrate.py \
        --proofs-dir proofs \
        --proof-lib Writfold \
        --cal-mod TautenMachine.Calibrate \
        --extracted-lib Extracted "$@"
else
    stamp "mutant calibration"
    python3 proofs/mutants.py "$@"
fi

stamp "proofs gate: OK"
