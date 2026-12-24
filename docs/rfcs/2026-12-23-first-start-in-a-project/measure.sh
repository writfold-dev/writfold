#!/usr/bin/env bash
# What a build needs inside the sandbox (#1061). Makes a made-up home under
# target/measure, copies this machine's toolchains into it in the layouts of
# the table, and runs each row through the `run` tool's own sandbox. The
# real home is hidden in every row. The network is used outside the sandbox
# to fill a registry and a virtual environment with public packages.
#
#   bash docs/rfcs/2026-12-23-first-start-in-a-project/measure.sh
#
# With `accept` it runs the acceptance of #1062 instead of the table: in each
# layout a first start, one yes at the box, and the measured commands. The
# node row fails until #1112.
set -u
repo=$(git rev-parse --show-toplevel)
made=$repo/target/measure
home=$made/home
[ -d "$made" ] && chmod -R u+w "$made" && rm -r "$made"
mkdir -p "$home/work" "$home/.local/bin"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0

prefix() { dirname "$(dirname "$(readlink -f "$(command -v "$1")")")"; }
store=$home/.local/share/store/1111111111111111111111111111111111111111111111111111111111111111
mkdir -p "$store"
cp -a "$(prefix rustc)" "$store/rust"
cp -a "$(prefix node)" "$store/node"
cp -a "$(prefix python3)" "$store/python"
rust=$store/rust node=$store/node python=$store/python
for name in cargo rustc rustfmt cargo-clippy clippy-driver; do
  ln -s "$rust/bin/$name" "$home/.local/bin/$name"
done

project() {
  mkdir -p "$1" && git -C "$1" init -q -b main && echo "$2" > "$1/.gitignore"
}
# A Rust project with one dependency, and a registry filled outside.
crate=$home/work/crate
project "$crate" /target
mkdir -p "$crate/src"
cat > "$crate/Cargo.toml" <<'TOML'
[package]
name = "measured"
version = "0.1.0"
edition = "2024"

[dependencies]
itoa = "1"

[workspace]
TOML
cat > "$crate/src/lib.rs" <<'RS'
pub fn four() -> String {
    itoa::Buffer::new().format(4).to_owned()
}

#[test]
fn it_is_four() {
    assert_eq!(four(), "4");
}
RS
mkdir -p "$home/.cargo"
echo '# made up' > "$home/.cargo/credentials.toml"
CARGO_HOME=$home/.cargo PATH=$rust/bin:$PATH cargo generate-lockfile -q --manifest-path "$crate/Cargo.toml"
CARGO_HOME=$home/.cargo PATH=$rust/bin:$PATH cargo fetch -q --manifest-path "$crate/Cargo.toml"

# Rust as rustup lays it out, with this machine's toolchain under it.
up=$home/.rustup ; upbin=$home/.cargo/bin
url=https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
mkdir -p "$made/get" "$up/toolchains"
curl -sSf -o "$made/get/rustup-init" "$url"
(cd "$made/get" && curl -sSf "$url.sha256" | awk '{print $1 "  rustup-init"}' | sha256sum -c --quiet -) || exit 1
chmod +x "$made/get/rustup-init"
RUSTUP_HOME=$up CARGO_HOME=$home/.cargo HOME=$home "$made/get/rustup-init" -y -q \
  --no-modify-path --default-toolchain none >/dev/null 2>&1
cp -a "$rust" "$up/toolchains/made"
RUSTUP_HOME=$up CARGO_HOME=$home/.cargo "$upbin/rustup" default made >/dev/null 2>&1
tc=$up/toolchains/made

# A Node project, installed outside.
npm_project=$home/work/npm
project "$npm_project" /node_modules
mkdir -p "$npm_project/part" "$npm_project/test"
echo '{"name":"part","version":"1.0.0","main":"index.js"}' > "$npm_project/part/package.json"
echo 'module.exports = 4;' > "$npm_project/part/index.js"
echo '{"name":"measured","version":"1.0.0","scripts":{"test":"node --test"},"dependencies":{"part":"file:part"}}' > "$npm_project/package.json"
cat > "$npm_project/test/four.test.js" <<'JS'
const test = require('node:test');
const assert = require('node:assert');
test('four', () => assert.equal(require('part'), 4));
JS
mkdir -p "$home/.nvm/versions/node"
cp -a "$node" "$home/.nvm/versions/node/v24"
nvm=$home/.nvm/versions/node/v24
(cd "$npm_project" && PATH=$nvm/bin:$PATH npm_config_cache=$made/npm-cache npm install -q --no-audit --no-fund >/dev/null &&
  PATH=$nvm/bin:$PATH npm_config_cache=$made/npm-cache npm ci -q --no-audit --no-fund >/dev/null)

# Python projects: a virtual environment over each interpreter.
uv=$home/.local/share/uv/python/cpython-3
mkdir -p "$(dirname "$uv")"
cp -a "$python" "$uv"
venv() { # project, interpreter
  project "$1" /.venv
  printf 'def test_four():\n    assert 2 + 2 == 4\n' > "$1/test_four.py"
  "$2" -m venv --without-pip "$1/.venv"
  "$python/bin/python3" "$(echo "$python"/lib/python3*/ensurepip/_bundled/pip-*.whl)/pip" --python "$1/.venv/bin/python" install -q pytest
}
venv "$home/work/py-system" /usr/bin/python3
venv "$home/work/py-uv" "$uv/bin/python3"

(cd "$repo" && cargo test -q -j2 -p writfold-agent --bin writfold-agent --no-run 2>/dev/null)

# name, tree, line; then the folders, PATH, variables, programs and network.
row() {
  echo
  echo "=== $1: \`$3\`"
  echo "bind=${4//$home/\~}"
  echo "env=${6//$home/\~}  network=${8:-no}"
  (cd "$repo" && MEASURE_HOME=$home MEASURE_TREE=$2 MEASURE_LINE=$3 MEASURE_BIND=$4 \
    MEASURE_PATH=$5 MEASURE_ENV=$6 MEASURE_PROGRAMS=$7 MEASURE_NETWORK=${8:-no} \
    cargo test -q -j2 -p writfold-agent --features measure --bin writfold-agent -- --exact tools::run::tests::measure::a_row --nocapture 2>&1) |
    sed -n '/^offered /p; /^<<<$/,/^>>>$/p' | sed "s#$home#~#g" | head -60
}

# name, tree, the operator's PATH, then the commands, a line each.
accept() {
  echo
  echo "=== $1"
  rm -rf "$home/.config/writfold" "$2/target"
  (cd "$repo" && MEASURE_HOME=$home MEASURE_TREE=$2 MEASURE_PATH=$3 MEASURE_LINES=$4 \
    cargo test -q -j2 -p writfold-agent --features measure --bin writfold-agent -- --exact tools::run::tests::measure::an_acceptance_row --nocapture 2>&1) |
    sed -n '/^<<<$/,/^>>>$/p' | sed "s#$home#~#g" | head -60
}
if [ "${1:-}" = accept ]; then
  cargo_lines=$'cargo build --offline\ncargo test --offline\ncargo clippy --offline'
  accept "rust, a prefix in a store" "$crate" "$rust/bin" "$cargo_lines"
  accept "rust, links into a store" "$crate" "$home/.local/bin" "$cargo_lines"
  accept "rust, rustup" "$crate" "$upbin" "$cargo_lines"
  accept "node, nvm" "$npm_project" "$nvm/bin" "npm test"
  accept "python, system" "$home/work/py-system" /usr/bin $'.venv/bin/pytest -q\n.venv/bin/python -m pytest -q'
  accept "python, uv" "$home/work/py-uv" "$uv/bin" ".venv/bin/python -m pytest -q"
  exit 0
fi

bin=$home/.local/bin
reg=$home/.cargo/registry
two="$reg/index:$reg/cache"
ch="CARGO_HOME=$home/.cargo"
all="$rust/bin:$rust/lib:$rust/libexec:$rust/x86_64-conda-linux-gnu"
for line in "cargo build --offline" "cargo test --offline" "cargo clippy --offline"; do
  row "rust, prefix, bin only" "$crate" "$line" "$rust/bin" "$rust/bin" "" "$rust/bin/cargo"
  row "rust, prefix, bin and lib" "$crate" "$line" "$rust/bin:$rust/lib" "$rust/bin" "" ""
  row "rust, bin, lib, registry index and cache" "$crate" "$line" "$rust/bin:$rust/lib:$two" "$rust/bin" "$ch" ""
  rm -rf "$crate/target"
done
line="cargo test --offline"
row "rust, and libexec" "$crate" "$line" "$rust/bin:$rust/lib:$rust/libexec:$two" "$rust/bin" "$ch" ""
rm -rf "$crate/target"
row "rust, and the compiler's sysroot" "$crate" "$line" "$all:$two" "$rust/bin" "$ch" ""
rm -rf "$crate/target"
row "rust, links into a store" "$crate" "$line" "$bin:$all:$two" "$bin:$rust/bin" "$ch" "$bin/cargo"
rm -rf "$crate/target"
rup="RUSTUP_HOME=$up;CARGO_HOME=$home/.cargo"
tcs="$tc/bin:$tc/lib:$tc/libexec:$tc/x86_64-conda-linux-gnu"
row "rust, rustup, proxies only" "$crate" "$line" "$upbin" "$upbin" "" "$upbin/cargo"
rm -rf "$crate/target"
row "rust, rustup, proxies, toolchain, settings" "$crate" "$line" "$upbin:$tcs:$up/settings.toml:$two" "$upbin" "$rup" ""
rm -rf "$crate/target"
row "rust, rustup, and the toolchain's bin on PATH" "$crate" "$line" "$upbin:$tcs:$up/settings.toml:$two" "$upbin:$tc/bin" "$rup" ""
rm -rf "$crate/target"
# The product's own way: the folders kept as said yes to, and nothing else
# told. `~/.cargo` holds three files with made-up secrets, and nothing under
# the made-up cargo home may change.
for secret in credentials.toml credentials config.toml; do
  echo "# made-secret-$secret" > "$home/.cargo/$secret"
done
mkdir -p "$home/.config/writfold"
for folder in "$rust/bin" "$rust/lib" "$rust/libexec" "$rust/x86_64-conda-linux-gnu" "$reg/index" "$reg/cache"; do
  printf '%s\t%s\n' "$crate" "$folder"
done > "$home/.config/writfold/added-tool-roots"
touch "$made/before"
export MEASURE_KEPT=yes
row "rust, the registry's index and cache as kept" "$crate" "cargo build --offline" "" "$rust/bin" "" ""
rm -rf "$crate/target"
row "the three files of the cargo home" "$crate" 'cat "$CARGO_HOME"/credentials.toml "$CARGO_HOME"/credentials "$CARGO_HOME"/config.toml' "" "" "" ""
unset MEASURE_KEPT
echo "written under the made-up cargo home: $(find "$home/.cargo" -newer "$made/before" | wc -l)"
rm "$home/.config/writfold/added-tool-roots" "$home/.cargo/credentials" "$home/.cargo/config.toml"

row "rust, network, no registry" "$crate" "cargo build" "$all" "$rust/bin" "" "" yes
rm -rf "$crate/target"

row "node, nvm, bin only" "$npm_project" "npm test" "$nvm/bin" "$nvm/bin" "" "$nvm/bin/npm"
row "node, nvm, what is offered for npm" "$npm_project" "npm test" "$nvm/bin:$nvm/lib/node_modules/npm/bin:$nvm/lib/node_modules/npm/lib" "$nvm/bin" "" ""
row "node, nvm, bin and lib" "$npm_project" "npm test" "$nvm/bin:$nvm/lib" "$nvm/bin" "" ""

row "python, system" "$home/work/py-system" ".venv/bin/pytest -q" "" "" "" ""
row "python, system, by name" "$home/work/py-system" ".venv/bin/python -m pytest -q" "" "" "" ""
row "python, uv, nothing shown" "$home/work/py-uv" ".venv/bin/python -m pytest -q" "" "" "" "$uv/bin/python3"
row "python, uv, bin only" "$home/work/py-uv" ".venv/bin/python -m pytest -q" "$uv/bin" "$uv/bin" "" ""
row "python, uv, bin and lib" "$home/work/py-uv" ".venv/bin/python -m pytest -q" "$uv/bin:$uv/lib" "$uv/bin" "" ""
