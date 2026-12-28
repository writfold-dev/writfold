"""The `tauten-check` quality step (#173, docs/rfcs/2026-11-27-tauten-adoption.md).

`cargo tauten check`, from the version pinned in `toolchains.lock.json` (#174)
and from `CARGO_TAUTEN` when that names the binary, as `scripts/tauten-check`
does, passes when no error-level finding lies outside `tauten-baseline.json` and no
baseline slot is stale (TAU-R001). A proof record older than the kernel is
named before tauten runs: tauten reports one only as ordinary TAU-N001 and
TAU-P003 errors in the kernel (tauten-dev/tauten#100). Under a stale record the
step and the calibrations that need a check to run say that message and nothing
else: they are not run. No step here writes
`tauten-baseline.json` or `proofs/claims.json`.

Four calibrations run on copies of the tracked tree: an application moved
inside its dependencies fails with TAU-T004; planted ambient IO
(`std::fs::read`) in `writfold-sources` (`core` tier) fails and names TAU-A001
and the file; a comment edit under `crates/writfold-core/src/` fails with the
stale-record message; the copy as committed passes.

One whole-workspace check takes 11 to 15 minutes on one core (#1199: tauten's
effects pass expands a declared type again at every mention). Running a
second whole-workspace check in `committed-passes` beside the other
calibrations still exhausts the 12 GiB container (#1874, #1890). Record the
whole-workspace result first, then run all calibrations side by side, each
with its own copy and build directory, scoped with `--package` to the crates
the negative calibrations mutate (`writfold`, which transitively covers
`writfold-sources` and Core, and `writfold-sources`), taking under a minute.
"""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

STALE = ("tauten-check: proofs/claims.json was recorded at {commit}; crates/writfold-core, "
         "proofs or laws/core_mutants.py changed since. Run scripts/release claims and commit the record.")
INPUTS = ["crates/writfold-core", "proofs", ":!proofs/claims.json", "laws/core_mutants.py"]
PLANTED = "crates/writfold-sources/src/lib.rs"
KERNEL_COMMENT = "crates/writfold-core/src/lib.rs"
APP = "apps/writfold/Cargo.toml"
# Seconds for one `cargo tauten check`: twice the slowest measured (15 min).
TIMEOUT = 1800


def pinned(root: Path) -> str | None:
    """The cargo-tauten version `toolchains.lock.json` pins."""
    lock = json.loads((root / "toolchains.lock.json").read_text())
    for tool in lock.get("artifacts", []):
        if tool.get("name") == "cargo-tauten":
            return tool.get("version")
    return None


def stale_record(tree: Path, git_dir: Path) -> str | None:
    """The stale-record message when the kernel or proofs in `tree` differ
    from the commit `proofs/claims.json` was recorded at; None when fresh."""
    try:
        commit = json.loads((tree / "proofs/claims.json").read_text()).get("commit")
    except (OSError, json.JSONDecodeError) as error:
        return f"tauten-check: proofs/claims.json cannot be read: {error}"
    if not commit:
        return "tauten-check: proofs/claims.json names no commit. Run scripts/release claims."
    argv = ["git", f"--git-dir={git_dir}", f"--work-tree={tree}", "diff", "--quiet", commit, "--", *INPUTS]
    code = subprocess.run(argv, cwd=tree, capture_output=True, check=False).returncode
    if code == 0:
        return None
    if code == 1:
        return STALE.format(commit=commit)
    return f"tauten-check: cannot compare the tree with {commit}, the record's commit (git exit {code})"


def tauten(env: dict) -> list[str]:
    """The command that runs tauten: `CARGO_TAUTEN`, else cargo's own search."""
    named = env.get("CARGO_TAUTEN")
    return [named, "tauten"] if named else ["cargo", "tauten"]


# Largest workspace crates scheduled first so parallel `--package` workers
# finish close together (#1890, RFC 2026-12-27-release-speed-3).
HEAVY_FIRST = (
    "writfold-kb",
    "writfold-agent",
    "writfold-harness-view",
    "writfold-core",
    "writfold-harness",
)
# Parallel `--package` workers for whole-workspace check inside the 12 GiB
# container (#1874, #1890).
PACKAGE_WORKERS = 3


def workspace_packages(tree: Path) -> list[str]:
    """Workspace member package names, heaviest crates first."""
    manifest = tree / "Cargo.toml"
    try:
        root = tomllib.loads(manifest.read_text())
    except (OSError, tomllib.TOMLDecodeError):
        return []
    members = (root.get("workspace") or {}).get("members") or []
    names: list[str] = []
    for member in members:
        try:
            pkg = tomllib.loads((tree / member / "Cargo.toml").read_text())
            name = (pkg.get("package") or {}).get("name")
            if name:
                names.append(name)
        except (OSError, tomllib.TOMLDecodeError):
            continue
    order = {name: i for i, name in enumerate(HEAVY_FIRST)}
    return sorted(names, key=lambda n: (order.get(n, len(HEAVY_FIRST)), n))


def run_one(tree: Path, env: dict, timeout: int, extra: list[str]) -> tuple[int, str]:
    try:
        done = subprocess.run(
            [*tauten(env), "check", "--manifest-path", str(tree / "Cargo.toml"),
             "--format", "json", *extra],
            cwd=tree, env=env, capture_output=True, text=True, timeout=timeout, check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        return 125, f"tauten-check: {error}\n"
    return done.returncode, done.stdout + done.stderr


def check(tree: Path, git_dir: Path, env: dict, timeout: int, package: str | None = None) -> tuple[int, str]:
    """The step on `tree`, or on one crate of it: exit status and what it printed.

    When `package` is None (whole-workspace check), run `--structure-only` for
    all workspace-scope rules (TAU-H001, TAU-T001, TAU-T002, TAU-P005) plus
    `--package <crate>` across all workspace members in parallel so single-core
    effects passes (#1199) run concurrently inside the 12 GiB container (#1890).
    """
    message = stale_record(tree, git_dir)
    if message:
        return 1, message + "\n"
    env = dict(env, CARGO_NET_OFFLINE="true")
    if package is not None:
        return run_one(tree, env, timeout, ["--package", package])
    packages = workspace_packages(tree)
    if not packages:
        return run_one(tree, env, timeout, [])
    struct_code, struct_out = run_one(tree, env, timeout, ["--structure-only"])
    with ThreadPoolExecutor(max_workers=PACKAGE_WORKERS) as pool:
        results = list(pool.map(lambda pkg: run_one(tree, env, timeout, ["--package", pkg]), packages))
    codes = [struct_code, *(code for code, _ in results)]
    worst = next((code for code in codes if code != 0), 0)
    combined = struct_out + "".join(out for _, out in results)
    return worst, combined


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


def stale_comment(tree: Path) -> None:
    append(tree / KERNEL_COMMENT, "// a comment edit stales the proof record\n")


def move_inward(tree: Path) -> None:
    # An edge-tier application already uses the presentation layer.
    # Move only its declaration inward: TAU-T004 must see the inversion.
    manifest = (tree / APP).read_text()
    (tree / APP).write_text(manifest.replace('layer = "application"', 'layer = "domain"'))


def ambient_io(tree: Path) -> None:
    append(
        tree / PLANTED,
        "\n#[doc(hidden)]\npub fn tauten_calibration() -> std::io::Result<Vec<u8>> {\n"
        "    std::fs::read(\"tauten-calibration\")\n}\n",
    )


def refused(*words: str):
    """The check failed and said every one of `words`."""
    return lambda code, out: code != 0 and all(word in out for word in words)


# Name, the edit that plants the cause, the one crate to check (None: the whole
# workspace), and what the check must then do. `committed-passes` checks
# `writfold` (transitively covering `writfold-sources` and Core, matching the
# negative calibrations) so the positive control fits the 12 GiB container
# beside them (#1874, #1890); `tauten-check` itself already checks the whole
# workspace immediately before `calibrations()` starts.
CALIBRATIONS = [
    ("committed-passes", None, "writfold", lambda code, out: code == 0),
    ("stale-record-named", stale_comment, "writfold-sources", refused("recorded at", "scripts/release claims")),
    ("outward-layer-named", move_inward, "writfold", refused("TAU-T004")),
    ("ambient-io-named", ambient_io, "writfold-sources", refused("TAU-A001", "writfold-sources")),
]


def calibrations(root: Path, env: dict, timeout: int, workers: int = 4,
                 named: list | None = None) -> list[tuple[str, bool, str]]:
    """Each calibration's name, whether it behaved as stated, and why not;
    `named` runs those only."""
    git_dir = root / ".git"
    with tempfile.TemporaryDirectory(prefix="tauten-calibration-") as scratch:
        def one(calibration) -> tuple[str, bool, str]:
            name, plant, package, held = calibration
            tree = copy(root, Path(scratch) / name)
            if plant:
                plant(tree)
            # A build directory each: side by side, one would wait on another.
            own = dict(env)
            if target := env.get("CARGO_TARGET_DIR"):
                own["CARGO_TARGET_DIR"] = str(Path(target) / "tauten-calibration" / name)
            code, out = check(tree, git_dir, own, timeout, package)
            return name, held(code, out), out[-400:]

        with ThreadPoolExecutor(max_workers=workers) as pool:
            return list(pool.map(one, [c for c in CALIBRATIONS if named is None or c[0] in named]))


def version(env: dict) -> str:
    try:
        return subprocess.run([*tauten(env), "--version"], env=env, capture_output=True,
                              text=True, check=False).stdout.strip()
    except OSError as error:
        return f"unavailable: {error}"


def run(producer) -> None:
    """Record the step and its calibrations on `producer` (writfold_quality.Producer)."""
    root, env = producer.root, producer.env
    found, want = version(env), pinned(root)
    if found != f"cargo-tauten {want}":
        producer.record("tauten-check", False, reason=f"tauten-check: {found!r} is not the pinned cargo-tauten {want}")
        return
    if stale := stale_record(root, root / ".git"):
        # Every check of this tree answers with that message: say it, and run
        # only the calibration that expects it.
        producer.record("tauten-check", False, reason=stale, tool=found)
        ran = {name: (held, why) for name, held, why
               in calibrations(root, env, TIMEOUT, named=["stale-record-named"])}
        for name, *_ in CALIBRATIONS:
            held, why = ran.get(name, (False, None))
            said = {} if held else {"output": why} if why is not None else {"reason": stale}
            producer.record(f"tauten-calibration-{name}", held, **said)
        return
    code, out = check(root, root / ".git", env, TIMEOUT)
    (producer.evidence / "tauten-check.stdout").write_text(out)
    producer.record("tauten-check", code == 0, exit_status=code, tool=found)
    for name, held, why in calibrations(root, env, TIMEOUT):
        producer.record(f"tauten-calibration-{name}", held, **({} if held else {"output": why}))


if __name__ == "__main__":
    import sys
    here = Path(__file__).resolve().parents[1]
    code, out = check(here, here / ".git", dict(os.environ), TIMEOUT)
    sys.stdout.write(out if code else "tauten-check: ok\n")
    if "--calibrate" in sys.argv:
        for name, held, why in calibrations(here, dict(os.environ), TIMEOUT):
            print(f"calibration {name}: {'ok' if held else 'FAIL ' + why}")
    raise SystemExit(code)
