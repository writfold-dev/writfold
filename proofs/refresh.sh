#!/bin/sh
# Regenerate proofs/Extracted/ (Charon+Aeneas) and proofs/Domain/WritfoldDomain.lean
# (cargo-tauten emit-lean) inside ghcr.io/tauten-dev/tauten-lean:v2.11.1 and copy
# them out as host-owned files. Commit the result; proofs/gate.sh refuses drift.
set -eu
cd "$(dirname "$0")/.."
IMAGE="${WRITFOLD_LEAN_IMAGE:-ghcr.io/tauten-dev/tauten-lean:v2.11.1}"
fresh="$(mktemp)"
trap 'rm -f "$fresh"' EXIT
docker run --rm -i \
    -v "$PWD:/workspace:ro" \
    -v "${HOME}/.cargo/registry:/opt/cargo/registry:ro" \
    -v "${HOME}/.cargo/git:/opt/cargo/git:ro" \
    -w /workspace \
    "$IMAGE" \
    sh -c '
        set -eu
        sh proofs/extract.sh crates/writfold-core /tmp/fresh/Extracted >&2
        mkdir -p /tmp/fresh/Domain
        cargo-tauten emit-lean --manifest-path /workspace/Cargo.toml \
            --target-dir /tmp/emit-target --out-dir /tmp/fresh/Domain \
            -- -p writfold-domain --offline >&2
        tar -C /tmp/fresh -cf - Extracted Domain
    ' > "$fresh"
rm -rf proofs/Extracted proofs/Domain
tar -C proofs -xf "$fresh"
echo "refreshed: proofs/Extracted ($(find proofs/Extracted -name '*.lean' | wc -l) files) and proofs/Domain/WritfoldDomain.lean"
