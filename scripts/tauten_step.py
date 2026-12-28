"""The `tauten-check` quality step (tauten 2.0 / v2.0.3, #1898).

Runs compiler-backed MIR/HIR analysis (`cargo-tauten check` + `tauten-driver`
on pinned `nightly-2026-09-17`) offline against `tauten.v2.toml`,
`tauten-modules-ratchet.toml`, and `tauten-persisted.lock`. Passes when
`error_count == 0` and `budget_clean == true`.

Four calibrations run on tracked copies of the tree:
- `committed-passes`: clean tracked copy passes with 0 errors.
- `pure-effect-named`: planted `std::fs::read` in pure `writfold-domain`
  fails naming `TAU-E001` and `writfold_domain`.
- `join-handle-drop-named`: planted detached `std::thread::spawn` in
  `writfold-runtime` fails naming `TAU-A020` and `writfold_runtime`.
- `persisted-drift-named`: added field on persisted `writfold_records::model::Record`
  fails naming `TAU-P001`.
"""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

TOOLCHAIN = "nightly-2026-09-17"
DOMAIN_LIB = "crates/writfold-domain/src/lib.rs"
RUNTIME_LIB = "crates/writfold-runtime/src/lib.rs"
RECORD_MODEL = "crates/writfold-records/src/model.rs"
# Seconds for one `cargo-tauten check` (typically ~20-30s cold).
TIMEOUT = 600


def pinned(root: Path) -> str | None:
    """The cargo-tauten version `toolchains.lock.json` pins."""
    lock = json.loads((root / "toolchains.lock.json").read_text())
    for tool in lock.get("artifacts", []):
        if tool.get("name") == "cargo-tauten":
            return tool.get("version")
    return None


def pinned_sha256(root: Path) -> str | None:
    """The cargo-tauten executable SHA-256 `toolchains.lock.json` pins."""
    lock = json.loads((root / "toolchains.lock.json").read_text())
    for tool in lock.get("artifacts", []):
        if tool.get("name") == "cargo-tauten":
            return tool.get("executable_sha256")
    return None


def tauten_bin(env: dict) -> str:
    return env.get("CARGO_TAUTEN") or shutil.which("cargo-tauten") or "cargo-tauten"


def binary_sha256(path: str) -> str | None:
    resolved = shutil.which(path) or path
    p = Path(resolved)
    if not p.is_file():
        return None
    digest = hashlib.sha256()
    with p.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def version(env: dict) -> str:
    binary = tauten_bin(env)
    try:
        help_run = subprocess.run([binary, "--help"], env=env, capture_output=True, text=True, check=False)
        if help_run.returncode == 0 and "tauten-v2" in (help_run.stdout + help_run.stderr):
            return "tauten-v2"
        return f"unexpected: {(help_run.stdout + help_run.stderr).strip()[:80]}"
    except OSError as error:
        return f"unavailable: {error}"


def check(tree: Path, env: dict, timeout: int, target_dir: Path | None = None) -> tuple[int, str]:
    """Run `cargo-tauten check --json` offline on `tree`."""
    own = dict(env)
    own["CARGO_NET_OFFLINE"] = "true"
    own["RUSTUP_TOOLCHAIN"] = own.get("TAUTEN_DRIVER_TOOLCHAIN", TOOLCHAIN)
    target = target_dir or (
        Path(own["CARGO_TARGET_DIR"]) / "tauten-v2"
        if own.get("CARGO_TARGET_DIR")
        else tree / "target/tauten-v2"
    )
    facts = target / "facts"
    argv = [
        tauten_bin(own),
        "check",
        "--manifest-path",
        str(tree / "Cargo.toml"),
        "--target-dir",
        str(target),
        "--facts-dir",
        str(facts),
        "--json",
        "--",
        "--offline",
    ]
    try:
        done = subprocess.run(
            argv,
            cwd=tree,
            env=own,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        return 125, f"tauten-check: {error}\n"
    return done.returncode, done.stdout + done.stderr


def copy(root: Path, into: Path) -> Path:
    """A copy of the tracked files of `root` (no target, no .git)."""
    listed = subprocess.run(["git", "ls-files", "-z"], cwd=root, capture_output=True, check=True).stdout
    for name in filter(None, listed.decode().split("\0")):
        source = root / name
        if source.is_file() and not source.is_symlink():
            (into / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, into / name)
    return into


def append(path: Path, text: str) -> None:
    with path.open("a") as out:
        out.write(text)


def plant_pure_effect(tree: Path) -> None:
    append(
        tree / DOMAIN_LIB,
        '\n#[doc(hidden)]\npub fn tauten_calibration() -> std::io::Result<Vec<u8>> {\n'
        '    std::fs::read("tauten-calibration")\n}\n',
    )


def plant_join_handle_drop(tree: Path) -> None:
    append(
        tree / RUNTIME_LIB,
        "\n#[doc(hidden)]\npub fn tauten_calibration() {\n    std::thread::spawn(|| {});\n}\n",
    )


def plant_persisted_drift(tree: Path) -> None:
    path = tree / RECORD_MODEL
    text = path.read_text()
    updated = text.replace(
        "pub struct Facts {\n",
        "pub struct Facts {\n    pub tauten_calibration_field: u8,\n",
        1,
    )
    path.write_text(updated)


def refused(*words: str):
    return lambda code, out: code != 0 and all(word in out for word in words)


CALIBRATIONS = [
    ("committed-passes", None, lambda code, out: code == 0),
    ("pure-effect-named", plant_pure_effect, refused("TAU-E001", "writfold_domain")),
    ("join-handle-drop-named", plant_join_handle_drop, refused("TAU-A020", "writfold_runtime")),
    ("persisted-drift-named", plant_persisted_drift, refused("TAU-P001", "writfold_records::model::Record")),
]


def calibrations(
    root: Path,
    env: dict,
    timeout: int,
    workers: int = 2,
    named: list[str] | None = None,
) -> list[tuple[str, bool, str]]:
    """Run each calibration on an isolated copy of the tracked tree."""
    with tempfile.TemporaryDirectory(prefix="tauten-calibration-") as scratch:
        def one(calibration) -> tuple[str, bool, str]:
            name, plant, held = calibration
            tree = copy(root, Path(scratch) / name)
            if plant:
                plant(tree)
            target = (
                Path(env["CARGO_TARGET_DIR"]) / "tauten-calibration" / name
                if env.get("CARGO_TARGET_DIR")
                else Path(scratch) / f"target-{name}"
            )
            code, out = check(tree, env, timeout, target_dir=target)
            return name, held(code, out), out[-400:]

        with ThreadPoolExecutor(max_workers=workers) as pool:
            selected = [c for c in CALIBRATIONS if named is None or c[0] in named]
            return list(pool.map(one, selected))


def run(producer) -> None:
    """Record the step and its calibrations on `producer` (writfold_quality.Producer)."""
    root, env = producer.root, producer.env
    found = version(env)
    want = pinned(root)
    want_sha = pinned_sha256(root)
    got_sha = binary_sha256(tauten_bin(env))
    if found != "tauten-v2" or (want_sha and got_sha != want_sha):
        producer.record(
            "tauten-check",
            False,
            reason=f"tauten-check: {found!r} (sha256={got_sha}) is not the pinned cargo-tauten {want} (sha256={want_sha})",
        )
        return
    code, out = check(root, env, TIMEOUT)
    (producer.evidence / "tauten-check.stdout").write_text(out)
    producer.record("tauten-check", code == 0, exit_status=code, tool=f"cargo-tauten {want}")
    for name, held, why in calibrations(root, env, TIMEOUT):
        producer.record(f"tauten-calibration-{name}", held, **({} if held else {"output": why}))


if __name__ == "__main__":
    import sys

    here = Path(__file__).resolve().parents[1]
    code, out = check(here, dict(os.environ), TIMEOUT)
    sys.stdout.write(out if code else "tauten-check: ok\n")
    if "--calibrate" in sys.argv:
        for name, held, why in calibrations(here, dict(os.environ), TIMEOUT):
            print(f"calibration {name}: {'ok' if held else 'FAIL ' + why}")
    raise SystemExit(code)
