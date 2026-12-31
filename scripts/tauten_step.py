"""The `tauten-check` quality step (tauten 2.11 / v2.11.1, #1898, #1903, #1905, #1926).

Runs compiler-backed MIR/HIR analysis (`cargo-tauten check` + `tauten-driver`
on pinned `nightly-2026-09-17`) offline against `tauten.v2.toml`,
`tauten-modules-ratchet.toml`, and `tauten-persisted.lock`. Passes when
`error_count == 0` and `budget_clean == true`.

Three synthetic calibrations verify the analyzer refuses planted defects
without recompiling the whole repository (#1903):
- `pure-effect-named`: planted `std::fs::read` in a zero-effect crate
  fails naming `TAU-E001` and `tauten_planted`.
- `join-handle-drop-named`: planted detached `std::thread::spawn` with
  `deny_join_handle_drop = true` fails naming `TAU-A020` and `tauten_planted`.
- `persisted-drift-named`: added field on locked persisted struct
  `tauten_planted::Persisted` fails naming `TAU-P001`.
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
# Seconds for one `cargo-tauten check` (typically ~20-30s cold).
TIMEOUT = 600

PLANTED_CARGO = '[workspace]\nresolver = "3"\nmembers = ["planted"]\n'
PLANTED_CRATE_CARGO = '[package]\nname = "tauten_planted"\nversion = "0.0.0"\nedition = "2024"\n'
PLANTED_LOCK = json.dumps(
    {
        "format_version": 1,
        "shapes": {
            "tauten_planted::Persisted": {
                "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                "covered_adts": {
                    "tauten_planted::Persisted": {
                        "kind": "struct",
                        "variants": [
                            {
                                "name": "Persisted",
                                "fields": [{"name": "version", "ty": "u32"}],
                            }
                        ],
                    }
                },
            }
        },
    },
    indent=2,
)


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


def synthetic_workspace(into: Path, source: str, config: str, lock: str | None = None) -> Path:
    """Create a minimal zero-dependency synthetic workspace for calibration."""
    (into / "planted/src").mkdir(parents=True, exist_ok=True)
    (into / "Cargo.toml").write_text(PLANTED_CARGO)
    (into / "planted/Cargo.toml").write_text(PLANTED_CRATE_CARGO)
    (into / "planted/src/lib.rs").write_text(source)
    (into / "tauten.v2.toml").write_text(config)
    if lock is not None:
        (into / "tauten-persisted.lock").write_text(lock)
    return into


def plant_pure_effect(tree: Path) -> None:
    config = (
        '[components.tauten_planted]\n'
        'match = ["tauten_planted"]\n'
        'effects = []\n'
        'allowed_deps = []\n'
    )
    source = (
        'pub fn tauten_calibration() -> std::io::Result<Vec<u8>> {\n'
        '    std::fs::read("tauten-calibration")\n'
        '}\n'
    )
    synthetic_workspace(tree, source, config)


def plant_join_handle_drop(tree: Path) -> None:
    config = (
        '[components.tauten_planted]\n'
        'match = ["tauten_planted"]\n'
        'effects = []\n'
        'allowed_deps = []\n\n'
        '[protocol]\n'
        'deny_join_handle_drop = true\n'
    )
    source = (
        'pub fn tauten_calibration() {\n'
        '    std::thread::spawn(|| {});\n'
        '}\n'
    )
    synthetic_workspace(tree, source, config)


def plant_persisted_drift(tree: Path) -> None:
    config = (
        '[components.tauten_planted]\n'
        'match = ["tauten_planted"]\n'
        'effects = []\n'
        'allowed_deps = []\n\n'
        '[persisted]\n'
        'lock_file = "tauten-persisted.lock"\n'
        'types = ["tauten_planted::Persisted"]\n'
    )
    source = (
        'pub struct Persisted {\n'
        '    pub version: u32,\n'
        '    pub tauten_calibration_field: u8,\n'
        '}\n'
    )
    synthetic_workspace(tree, source, config, lock=PLANTED_LOCK)


def refused(*words: str):
    return lambda code, out: code != 0 and all(word in out for word in words)


CALIBRATIONS = [
    ("pure-effect-named", plant_pure_effect, refused("TAU-E001", "tauten_planted")),
    ("join-handle-drop-named", plant_join_handle_drop, refused("TAU-A020", "tauten_planted")),
    ("persisted-drift-named", plant_persisted_drift, refused("TAU-P001", "tauten_planted::Persisted")),
]


def calibrations(
    root: Path,
    env: dict,
    timeout: int,
    workers: int = 3,
    named: list[str] | None = None,
) -> list[tuple[str, bool, str]]:
    """Run each calibration on a self-contained synthetic workspace (#1903)."""
    del root  # Synthetic workspaces need no repository copy.
    with tempfile.TemporaryDirectory(prefix="tauten-calibration-") as scratch:
        def one(calibration) -> tuple[str, bool, str]:
            name, plant, held = calibration
            tree = Path(scratch) / name
            plant(tree)
            target = Path(scratch) / f"target-{name}"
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
