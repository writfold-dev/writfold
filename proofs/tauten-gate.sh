#!/bin/sh
# `[gate] command` of proofs/claims.toml (docs/writfold/tauten-adoption.md):
# build the proofs gate image from this tree (as docs/writfold/aeneas.md does,
# without a Compose network) and run the unchanged gate through
# proofs/tauten_gate.py, which prints the TAUTEN-PROOFS result lines
# `cargo tauten proofs` reads. Progress goes to stderr; result lines to stdout.
# Run from the workspace root. WRITFOLD_PROOFS_IMAGE overrides the tag.
# Arguments pass through to proofs/mutants.py: `[gate] try` appends
# `--only a,b`, so `cargo tauten proofs --level ship` and `proofs try` run
# every stage but only the named mutants (#91). The site pre-flight runs
# first, on every mutant, either way (#92). WRITFOLD_CORE_MUTANTS (all,
# none or names, proofs/gate.sh) passes through to the container, and so do
# WRITFOLD_MUTANTS_FIRST (the mutants to run first, stopping on their first
# failure, #364) and the worker shape WRITFOLD_MUTANT_WIDTH, _JOBS, _PIN
# (#363) when set; none of them changes a verdict.
#
# The toolchain the gate runs on is identified by the ID of the image's
# `deps` stage (Lean, Lake, mathlib, Charon, Aeneas; not the tree, which the
# `gate` stage adds): proofs/tauten_gate.py prints it as the `proofs-image`
# tool line (#361), and a ship run reuses no result recorded under another.
# Both builds pass --provenance=false --sbom=false: BuildKit's provenance
# attestation carries build timestamps, so with it a fully cached rebuild of
# the same layers got a new image ID and every recorded result went stale.
# Without it the ID is the digest of the layers and config alone.
set -u
cd "$(dirname "$0")/.."
image=${WRITFOLD_PROOFS_IMAGE:-writfold-proofs:tauten}
missing() {
    printf 'TAUTEN-PROOFS {"detail": "%s", "stage": "tools", "status": "missing"}\n' "$1"
    exit 3
}
command -v docker >/dev/null 2>&1 || missing "docker is not installed"
docker info >/dev/null 2>&1 || missing "the docker daemon is not reachable"
docker build --provenance=false --sbom=false -f proofs/Dockerfile --target deps -t "$image-deps" . >&2 \
    || missing "building the proofs toolchain image failed (see stderr)"
toolchain=$(docker image inspect --format '{{.Id}}' "$image-deps") \
    || missing "the proofs toolchain image has no ID"
docker build --provenance=false --sbom=false -f proofs/Dockerfile --target gate -t "$image" . >&2 \
    || missing "building the proofs image failed (see stderr)"
exec docker run --rm --network none -e TAUTEN_PROOFS_IMAGE_ID="$toolchain" \
    -e TAUTEN_CALIBRATE="${TAUTEN_CALIBRATE:-lean}" \
    -e WRITFOLD_CORE_MUTANTS="${WRITFOLD_CORE_MUTANTS:-all}" \
    -e WRITFOLD_MUTANTS_FIRST="${WRITFOLD_MUTANTS_FIRST:-}" \
    -e WRITFOLD_MUTANT_WIDTH -e WRITFOLD_MUTANT_JOBS -e WRITFOLD_MUTANT_PIN \
    "$image" python3 proofs/tauten_gate.py "$@"
