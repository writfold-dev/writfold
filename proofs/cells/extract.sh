#!/bin/sh
# Translate `crates/writfold-cells` to Lean 4 via Charon + Aeneas (#1400).
#   sh proofs/cells/extract.sh <cells-crate-dir> <dest-dir>
set -eu
crate="$(cd "$1" && pwd)"
mkdir -p "$2"
dest="$(cd "$2" && pwd)"
root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

python3 - "$root/Cargo.toml" "$crate/Cargo.toml" "$work/Cargo.toml" <<'PY'
import sys, tomllib
root, kernel, out = sys.argv[1], sys.argv[2], sys.argv[3]
with open(root, "rb") as handle:
    package = tomllib.load(handle)["workspace"]["package"]
with open(kernel, "rb") as handle:
    inherited = [key for key, value in tomllib.load(handle)["package"].items()
                 if isinstance(value, dict) and value.get("workspace")]
lines = ['[workspace]', 'members = ["crates/writfold-cells"]', 'resolver = "2"', '', '[workspace.package]']
lines += [f'{key} = "{package[key]}"' for key in inherited]
open(out, "w").write("\n".join(lines) + "\n")
PY
mkdir -p "$work/crates"
cp -R "$crate" "$work/crates/writfold-cells"
rm -rf "$work/crates/writfold-cells/target"

cd "$work/crates/writfold-cells"
charon cargo --preset=aeneas --dest-file "$work/writfold_cells.llbc" -- --lib

rm -rf "$dest"
mkdir -p "$dest"
aeneas -backend lean -no-progress-bar -abort-on-error -dest "$dest" "$work/writfold_cells.llbc"
echo "extracted: $(cd "$dest" && find . -name '*.lean' | wc -l) Lean file(s)"
