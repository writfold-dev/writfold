"""`scripts/release preflight [VERSION]`: every cheap refusal before the
long step (#366, docs/rfcs/2026-12-04-release-speed-2.md).

Every check is read-only and fixes nothing. Where the gate or a release step
has its own code for a rule, the check calls it (`scripts/writfold_preflight.py`
for the storage floors, `scripts/tauten_step.py` for a stale proof record,
`proofs/mutants.py --check-sites`, `laws/laws_page.py`, `scripts/tauten-check`)
instead of restating it. It prints one line per check and exits non-zero
naming every failed one.
"""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import threading
import tomllib

REPO = "writfold-dev/writfold"
REGISTRY = "writfold-rust-1.98.0-registry"
GIT_VOLUME = "writfold-rust-1.98.0-git"
STATE = Path(os.environ.get("WRITFOLD_CI_STATE", str(Path.home() / ".local/share/buildbot-ci")))
PYTHONS = ["/usr/bin/python3", "python3"]
# Where a release keeps what it built, and the binary its speed check counts.
OUT = Path(os.environ.get("WRITFOLD_RELEASE_OUT", str(Path.home() / ".cache" / "writfold-release")))
ASSET = "writfold-x86_64-linux-musl"


@dataclass
class Check:
    name: str
    ok: bool
    detail: str
    warn: bool = False  # reported, never refuses


def run(argv: list[str], cwd: Path, timeout: int = 120, only_stdout: bool = False) -> tuple[int, str]:
    """Exit status and combined output; 127 when it cannot start. With
    `only_stdout`, a command that succeeds answers with its stdout alone:
    cargo writes "Blocking waiting for file lock" to stderr, which is no JSON."""
    try:
        done = subprocess.run(argv, cwd=cwd, capture_output=True, text=True, timeout=timeout, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        return 127, str(error)
    if only_stdout and done.returncode == 0:
        return 0, done.stdout.strip()
    return done.returncode, (done.stdout + done.stderr).strip()


def tail(text: str, lines: int = 3) -> str:
    return " | ".join(text.strip().splitlines()[-lines:]) or "(no output)"


# Pure rules, each tested in scripts/test_release.py.

def closed_by(log: str) -> set[int]:
    """Issues the commit messages in `log` close once pushed: as GitHub reads
    them, a closing keyword anywhere in a message, followed by `#N` or a list
    of them (`Closes #1 #2`, `(Fixes: #3, Refs #4)` closes 1, 2 and 3, not 4)."""
    found: set[int] = set()
    keyword = r"\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):?\s+"
    listed = r"#\d+(?:(?:\s*,\s*|\s+)(?:and\s+)?#\d+)*"
    for m in re.finditer(keyword + "(" + listed + ")", log, re.I):
        found.update(int(n) for n in re.findall(r"#(\d+)", m.group(1)))
    return found


def unclosed(issues: list[dict], log: str) -> list[int]:
    """Open issues of the milestone that no commit about to be pushed closes:
    `release close` would refuse the milestone after the release."""
    closing = closed_by(log)
    return sorted(i["number"] for i in issues if i["state"].upper() == "OPEN" and i["number"] not in closing)


def admitted(inspected: list, reference: str, image_id: str) -> str | None:
    """Why the local image is not the admitted one, or None (the rule of
    scripts/writfold_gate.py's admit_image, which needs a gate attempt)."""
    if len(inspected) != 1:
        return f"{reference} is not in the Docker store"
    if reference not in inspected[0].get("RepoDigests", []):
        return f"the local image does not carry the digest {reference}"
    if inspected[0].get("Id") != image_id:
        return f"the local image ID {inspected[0].get('Id')} is not the lock's {image_id}"
    return None


def short(nbytes: int) -> str:
    return f"{nbytes / 2**30:.1f} GiB"


def headroom(free: dict, floors: dict) -> list[str]:
    """`<volume>: free X, floor Y, Z missing` for each volume under its floor."""
    return [f"{v}: free {short(free[v])}, floor {short(floor)}, {short(floor - free[v])} ({floor - free[v]} bytes) missing"
            for v, floor in sorted(floors.items()) if v in free and free[v] < floor]


def ignored_tests(root: Path) -> list[str]:
    """Files with an `#[ignore` attribute: the unit gate counts a skipped test as unpassed."""
    hits = []
    sources = (path for tree in ("apps", "crates", "tools") for path in (root / tree).rglob("*.rs"))
    for path in sorted(sources):
        if "target" in path.relative_to(root).parts:
            continue
        if re.search(r"^\s*#\[ignore", path.read_text(errors="replace"), re.M):
            hits.append(str(path.relative_to(root)))
    return hits


def xtask_errors(report: dict) -> list[str]:
    """Error-level findings of an xtask quality report (the gate's own reading)."""
    return [f"{d.get('rule')} {d.get('path', '')}:{d.get('line', '')}".strip()
            for d in report.get("diagnostics", []) if d.get("severity") == "error"]


def pinned_tauten(root: Path) -> str | None:
    lock = json.loads((root / "toolchains.lock.json").read_text())
    return next((t["version"] for t in lock.get("artifacts", []) if t.get("name") == "cargo-tauten"), None)


def pil_python(candidates: list[str], imports_pil) -> str | None:
    """The first interpreter that imports PIL (`release site` redraws the og-image with it)."""
    for candidate in candidates:
        found = candidate if os.path.isabs(candidate) else shutil.which(candidate)
        if found and os.access(found, os.X_OK) and imports_pil(found):
            return found
    return None


def imports_pil(python: str) -> bool:
    return run([python, "-c", "import PIL.Image, PIL.ImageDraw, PIL.ImageFont"], Path("/"), 30)[0] == 0


# Checks. Each takes the context and returns a Check.

@dataclass
class Context:
    root: Path
    version: str
    site: Path
    tauten: tuple[int, str] | None = None
    tauten_lock: threading.Lock = field(default_factory=threading.Lock)


def tauten_report(c: Context) -> tuple[int, str]:
    """`scripts/tauten-check --json`, run once for preflight (~20s under tauten 2.0)."""
    with c.tauten_lock:
        if c.tauten is None:
            c.tauten = run([str(c.root / "scripts/tauten-check"), "--json"], c.root, 600)
        return c.tauten


def findings(report: str) -> list[dict]:
    """The error/warning diagnostics in tauten 2.0's JSON output."""
    try:
        start = report.find("{")
        if start >= 0:
            data = json.loads(report[start:])
            if isinstance(data, dict) and "diagnostics" in data:
                return data["diagnostics"]
    except ValueError:
        pass
    return []


def cargo_version(root: Path) -> str:
    found = re.search(r'^version = "([^"]+)"', (root / "Cargo.toml").read_text(), re.M)
    return found.group(1) if found else ""


def check_tree(c: Context) -> Check:
    code, out = run(["git", "status", "--porcelain"], c.root)
    branch = run(["git", "symbolic-ref", "--short", "-q", "HEAD"], c.root)[1]
    problems = []
    if code != 0 or out:
        problems.append(f"not clean: {tail(out)}")
    if branch != "main":
        problems.append(f"on {branch or 'a detached HEAD'}, not main")
    return Check("tree", not problems, "; ".join(problems) or "clean, on main")


def check_version(c: Context) -> Check:
    now = cargo_version(c.root)
    notes = f"## v{c.version}" in (c.root / "docs/guide/changes.md").read_text().splitlines()
    state = "prepared" if now == c.version else f"Cargo.toml is {now}; `prepare` bumps it"
    if not notes:
        return Check("version", False, f"docs/guide/changes.md has no '## v{c.version}' section (the release notes); {state}")
    return Check("version", True, f"v{c.version}: {state}; release notes present")


def check_milestone(c: Context) -> Check:
    code, out = run(["gh", "issue", "list", "-R", REPO, "--milestone", f"v{c.version}", "--state", "all",
                     "--limit", "200", "--json", "number,state"], c.root, 60)
    if code != 0:
        return Check("milestone", False, f"no milestone v{c.version}, or gh failed: {tail(out)}")
    issues = json.loads(out or "[]")
    if not issues:
        return Check("milestone", False, f"milestone v{c.version} has no issue (or does not exist)")
    log = run(["git", "log", "--format=%B", "origin/main..HEAD"], c.root)[1]
    left = unclosed(issues, log)
    if left:
        return Check("milestone", False, "open, and closed by no commit about to be pushed (`close` would refuse): "
                     + " ".join(f"#{n}" for n in left))
    return Check("milestone", True, f"{len(issues)} issue(s); every open one is closed by a commit to push")


def check_gh(c: Context) -> Check:
    code, out = run(["gh", "auth", "status"], c.root, 30)
    return Check("gh-auth", code == 0, "authenticated" if code == 0 else tail(out))


def command_check(name: str, argv: list[str], ok_text: str, timeout: int = 300):
    def check(c: Context) -> Check:
        code, out = run(argv, c.root, timeout)
        return Check(name, code == 0, ok_text if code == 0 else f"exit {code}: {tail(out)}")
    return check


def errors(report: str) -> str:
    """The error-level findings of a tauten 2.0 report in a line; its tail when it has none."""
    found = [
        f"{d.get('rule')} {(d.get('span') or {}).get('file', d.get('item', ''))}:{(d.get('span') or {}).get('line', '')}"
        for d in findings(report)
        if str(d.get("severity", "")).lower() == "error"
    ]
    if not found:
        return tail(report)
    return f"{len(found)} error(s), first: " + ", ".join(found[:3])


def check_tauten_version(c: Context) -> Check:
    want = pinned_tauten(c.root)
    tauten = os.environ.get("CARGO_TAUTEN") or shutil.which("cargo-tauten")
    if tauten:
        code, out = run([tauten, "--help"], c.root, 30)
        if code == 0 and "tauten-v2" in out:
            return Check("tauten-version", True, f"{tauten}: tauten-v2 (lock pins {want})")
    image = os.environ.get("WRITFOLD_TAUTEN_CLI_IMAGE", f"ghcr.io/tauten-dev/tauten-cli:v{want}")
    code, out = run(["docker", "image", "inspect", "--format", "{{.Id}}", image], c.root, 30)
    ok = code == 0
    return Check("tauten-version", ok, f"{image} {out[:19]}" if ok else f"missing {image} (lock pins {want})")


def check_tauten(c: Context) -> Check:
    """`scripts/tauten-check --json` (tauten 2.0 MIR/HIR check)."""
    code, out = tauten_report(c)
    if code == 0:
        return Check("tauten-check", True, "0 errors across workspace")
    return Check("tauten-check", False, f"exit {code}: {errors(out)}")


def check_ignored(c: Context) -> Check:
    hits = ignored_tests(c.root)
    return Check("no-ignored-test", not hits, "none" if not hits else "the unit gate counts these as unpassed: " + ", ".join(hits))


def check_xtask(c: Context) -> Check:
    """The xtask quality report, isolated under this worktree's ignored target."""
    target = c.root / "target/release-preflight"
    code, out = run(["cargo", "build", "-j4", "-q", "-p", "writfold-xtask", "--locked", "--offline",
                     "--target-dir", str(target)], c.root, 600)
    if code != 0:
        return Check("xtask-quality", False, f"xtask build exit {code}: {tail(out)}")
    code, meta = run(["cargo", "metadata", "--format-version", "1", "--all-features", "--offline", "--locked"], c.root,
                     only_stdout=True)
    if code != 0:
        return Check("xtask-quality", False, f"cargo metadata exit {code}: {tail(meta)}")
    metadata, report = target / "metadata.json", target / "report.json"
    metadata.write_text(meta)
    report.unlink(missing_ok=True)
    _, said = run([str(target / "debug/writfold-xtask"), "quality", "--root", str(c.root), "--metadata", str(metadata),
         "--report", str(report)], c.root)
    try:
        errors = xtask_errors(json.loads(report.read_text()))
    except (OSError, ValueError) as error:
        return Check("xtask-quality", False, f"no report: {error}; {tail(said)}")
    return Check("xtask-quality", not errors, "no error-level finding" if not errors else "; ".join(errors[:5]))


def check_images(c: Context) -> Check:
    """The admitted tools image by its lock digest, and the registry volume:
    the gates and the release build refuse without them."""
    lock = json.loads((c.root / "toolchains.lock.json").read_text())["image"]
    code, out = run(["docker", "image", "inspect", lock["reference"]], c.root, 60)
    why = admitted(json.loads(out) if code == 0 else [], lock["reference"], lock["id"])
    problems = [why] if why else []
    if run(["docker", "volume", "inspect", REGISTRY], c.root, 60)[0] != 0:
        problems.append(f"no registry volume {REGISTRY}")
    return Check("images", not problems, "; ".join(problems) or "tools image admitted by digest; registry volume present")


def check_proofs_image(c: Context) -> Check:
    """The shared tauten 2.11 Lean image (`ghcr.io/tauten-dev/tauten-lean:v2.11.1`)."""
    image = os.environ.get("WRITFOLD_LEAN_IMAGE", "ghcr.io/tauten-dev/tauten-lean:v2.11.1")
    code, out = run(["docker", "image", "inspect", "--format", "{{.Id}}", image], c.root, 60)
    if code == 0:
        return Check("proofs-image", True, f"{image} is {out[:19]}")
    return Check("proofs-image", False, f"{image} is not in the Docker store: pull it before running proofs")


def check_storage(c: Context) -> Check:
    """The gate's own admission (scripts/writfold_preflight.py); the numbers only explain a refusal."""
    import writfold_preflight
    root_free = short(shutil.disk_usage("/").free)
    try:
        admitted_now = writfold_preflight.check()
        free = admitted_now["storage"]["free_bytes"]
        return Check("storage", True, "admitted; free: " + ", ".join(f"{k} {short(v)}" for k, v in sorted(free.items()))
                     + f"; / {root_free}")
    except Exception as error:  # the gate's own refusal, reported as is
        detail = str(error)
        try:
            floors = json.loads((STATE / "storage.json").read_text())["minimum_free_bytes"]
            missing = headroom(writfold_preflight.observed_free(STATE), floors)
            if missing:
                detail += "; " + "; ".join(missing)
        except (OSError, ValueError, KeyError):
            pass
        return Check("storage", False, f"{detail}; / {root_free}")


def site_default(site: Path) -> str:
    named = run(["git", "symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"], site)[1]
    return named.removeprefix("origin/") or "main"


def site_standing(site: Path) -> tuple[str, int, int]:
    """The site's default branch, and how many commits HEAD is behind and
    ahead of it on origin, fetched now: a merge on GitHub that was not pulled
    fails the site step's push, after the programs are published. The fetch
    moves only the remote-tracking branch."""
    default = site_default(site)
    code, said = run(["git", "fetch", "-q", "origin", default], site)
    if code != 0:
        raise ValueError(f"git -C {site} fetch origin {default} failed: {tail(said)}")
    code, said = run(["git", "rev-list", "--left-right", "--count", f"origin/{default}...HEAD"], site,
                     only_stdout=True)
    if code != 0:
        raise ValueError(f"git -C {site} cannot compare HEAD with origin/{default}: {tail(said)}")
    behind, ahead = (int(word) for word in said.split())
    return default, behind, ahead


def site_stale(site: Path, default: str, behind: int, ahead: int) -> str | None:
    """Why the site's push would be refused, with the command that fixes it."""
    if not behind:
        return None
    if ahead:
        return (f"{default} has diverged from origin/{default} ({ahead} ahead, {behind} behind): "
                f"git -C {site} rebase origin/{default}")
    return f"{default} is {behind} behind origin/{default}: git -C {site} merge --ff-only origin/{default}"


def check_site(c: Context) -> Check:
    if not (c.site / ".git").exists():
        return Check("site", False, f"no site checkout at {c.site}")
    problems = []
    if run(["git", "status", "--porcelain"], c.site)[1]:
        problems.append("not clean")
    branch = run(["git", "symbolic-ref", "--short", "-q", "HEAD"], c.site)[1]
    default = site_default(c.site)
    if branch != default:
        problems.append(f"on {branch or 'a detached HEAD'}, not {default}")
    else:
        try:
            if stale := site_stale(c.site, *site_standing(c.site)):
                problems.append(stale)
        except ValueError as error:
            problems.append(str(error))
    python = pil_python([sys.executable, *PYTHONS], imports_pil)
    if not python:
        problems.append("no python3 that imports PIL (the og-image redraw)")
    return Check("site", not problems, "; ".join(problems) or f"{c.site} clean on {default}, level with origin; site runs with {python}")


def check_speed(c: Context) -> Check:
    """The timing step counts under `strace` (scripts/kb_counts.py, #1373). One
    that is missing or cannot trace is refused here, not after the build; a
    release binary of this commit that is already there is counted now."""
    if not shutil.which("strace"):
        return Check("speed-check", False, "no strace: the timing step counts with it (strace 5.3 or later)")
    # What the counts ask of it: `--seccomp-bpf` is new in 5.3, and a host may forbid tracing.
    code, out = run(["strace", "-f", "--seccomp-bpf", "-qq", "-o", os.devnull, "true"], c.root, 60)
    if code != 0:
        return Check("speed-check", False, f"this strace cannot count (5.3 or later is needed): {tail(out)}")
    commit = run(["git", "rev-parse", "HEAD"], c.root, only_stdout=True)[1].strip()
    binary = OUT / commit[:12] / ASSET
    if not commit or not binary.is_file():
        return Check("speed-check", True, "strace traces; no release binary of this commit yet, so the timing step counts")
    code, out = run([sys.executable, "scripts/kb_counts.py", str(binary)], c.root, 600)
    if code != 0:
        past = [line for line in out.splitlines() if line.startswith("kb_counts:")]
        return Check("speed-check", False, "; ".join(past) or f"exit {code}: {tail(out)}")
    return Check("speed-check", True, f"the counts of {binary.parent.name}'s binary are within scripts/kb_budget.json")


CHECKS = [
    ("tree", check_tree), ("version", check_version), ("milestone", check_milestone), ("gh-auth", check_gh),
    ("rustfmt", command_check("rustfmt", ["cargo", "fmt", "--all", "--check"], "formatted")),
    ("core-mutant-sites", command_check("core-mutant-sites", [sys.executable, "laws/core_mutants.py", "--check-sites"],
                                        "every core mutant site matches once")),
    ("laws-page", command_check("laws-page", [sys.executable, "laws/laws_page.py"],
                                "laws page, entities page and assurance table current")),
    ("bounded-check", command_check("bounded-check", [sys.executable, "scripts/bounded", "check"],
                                    "bounded records and planned-model citations current")),
    ("cells-proofs-record", command_check("cells-proofs-record", [sys.executable, "scripts/cells_proofs.py", "check"],
                                          "writfold-cells Lean proofs digest record current")),
    ("owner-proofs-record", command_check("owner-proofs-record", [sys.executable, "scripts/owner_proofs.py", "check"],
                                          "screen-owner Lean proofs digest record current")),
    ("wiring-inventory", command_check("wiring-inventory", [sys.executable, "laws/wiring.py"],
                                       "wiring inventory and ratchet current")),
    ("claims-coverage", command_check("claims-coverage", [sys.executable, "laws/claims_coverage.py"],
                                      "every required theorem claimed")),
    ("tauten-version", check_tauten_version), ("tauten-check", check_tauten),
    ("no-ignored-test", check_ignored),
    ("xtask-quality", check_xtask), ("images", check_images), ("proofs-image", check_proofs_image),
    ("storage", check_storage), ("site", check_site),
    ("speed-check", check_speed),
]
NAMES = [name for name, _ in CHECKS]


def preflight(root: Path, version: str, site: Path, skip: set[str] = frozenset()) -> list[Check]:
    context = Context(root, version, site)

    def guarded(named) -> Check:
        name, check = named
        try:
            return check(context)
        except Exception as error:  # a check that cannot run is a failed check
            return Check(name, False, f"could not run: {error}")

    unknown = set(skip) - set(NAMES)
    if unknown:
        raise SystemExit(f"release: preflight has no check {', '.join(sorted(unknown))} (checks: {', '.join(NAMES)})")
    with ThreadPoolExecutor(max_workers=6) as pool:
        return list(pool.map(guarded, [c for c in CHECKS if c[0] not in skip]))


def report(results: list[Check]) -> list[str]:
    """The lines to print, and the failed names last."""
    lines = []
    for r in results:
        mark = "ok  " if r.ok and not r.warn else ("warn" if r.ok else "FAIL")
        lines.append(f"preflight: {mark} {r.name}: {r.detail}")
    failed = [r.name for r in results if not r.ok]
    lines.append(f"preflight: refused: {', '.join(failed)}" if failed else f"preflight: {len(results)} checks passed")
    return lines


if __name__ == "__main__":
    # Run as a program it would do nothing and exit 0, which reads as a pass (#1141).
    raise SystemExit("scripts/release_preflight.py is a module: run scripts/release")
