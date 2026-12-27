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


def spent(plan: dict, recorded: list[dict]) -> list[str]:
    """`[[amend]]` entries that excuse nothing against the committed record
    (#99): retired in the claims commit that follows the one they excused."""
    old = {(c["file"], c["function"]): c for c in recorded}
    now = {(c["file"], c["function"]): c for c in plan.get("claim", [])}
    left = []
    for a in plan.get("amend", []):
        key, field = (a["file"], a["function"]), a["kind"] + "s"
        if not (a["name"] in old.get(key, {}).get(field, []) and a["name"] not in now.get(key, {}).get(field, [])):
            left.append(f"{key[0]}: `{key[1]}` {a['kind']} `{a['name']}`")
    return left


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


# The obligations a claim's total theorem discharges when the claim says so.
SUBSUMABLE = ("TAU-N001", "TAU-P003")
FUNCTION = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:unsafe\s+)?fn\s+(\w+)")
IMPL = re.compile(r"^impl(?:<[^>]*>)?\s+(?:[\w:<>, ]+\s+for\s+)?(\w+)")


def function_at(lines: list[str], line: int) -> str:
    """The function around the 1-based `line`, as a claim names it:
    `name`, or `Type::name` inside `impl Type`; empty outside any."""
    for at in range(min(line, len(lines)) - 1, -1, -1):
        found = FUNCTION.match(lines[at])
        if not found:
            continue
        if found.group(1):
            for above in reversed(lines[:at]):
                if above[:1] not in ("", " ", "#", "/", "}"):
                    holder = IMPL.match(above)
                    return f"{holder.group(1)}::{found.group(2)}" if holder else found.group(2)
        return found.group(2)
    return ""


def unsubsumed(findings: list[dict], claims: list[dict], source) -> list[str]:
    """For each function of a kernel crate with a TAU-N001 or TAU-P003
    finding its claim does not subsume: the file, the function and the line
    to add. A finding open only because the record is stale is in a claim
    that subsumes it, and is not named. `source(file)` gives the file's text."""
    held = {(c["file"], c["function"]): c for c in claims}
    missing: dict[tuple[str, str], set[str]] = {}
    lines: dict[str, list[str]] = {}
    for finding in findings:
        if finding.get("tier") != "kernel" or finding.get("id") not in SUBSUMABLE:
            continue
        file = finding["file"]
        if file not in lines:
            lines[file] = source(file).splitlines()
        name = function_at(lines[file], finding["line"])
        claim = held.get((file, name))
        if claim is None or finding["id"] not in claim.get("subsumes", []):
            missing.setdefault((file, name), set()).add(finding["id"])
    said = []
    for (file, name), rules in sorted(missing.items()):
        claim = held.get((file, name))
        rules |= set((claim or {}).get("subsumes", []))
        line = "subsumes = [" + ", ".join(f'"{rule}"' for rule in sorted(rules)) + "]"
        where = f"{file}: `{name}`"
        if claim is None:
            said.append(f"{where} has no [[claim]] in proofs/claims.toml: add one with a total theorem and {line}")
        elif "total" not in claim:
            said.append(f"{where}: its claim names no total theorem: add `total` and {line}")
        else:
            said.append(f"{where}: add to its claim in proofs/claims.toml: {line}")
    return said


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
    """`scripts/tauten-check --format json`, run once for the checks that read it.
    It took over ten minutes for dev.90; the limit is there for a check that hangs."""
    with c.tauten_lock:
        if c.tauten is None:
            c.tauten = run([str(c.root / "scripts/tauten-check"), "--format", "json"], c.root, 3600)
        return c.tauten


def findings(report: str) -> list[dict]:
    """The findings in tauten's JSON output, one object to a line."""
    return [json.loads(line) for line in report.splitlines() if line.startswith("{")]


def check_subsumes(c: Context) -> Check:
    """Every kernel arithmetic or indexing finding is subsumed by its
    function's claim: otherwise the check after the claims run refuses it,
    hours later. Read from claims.toml, so a stale record changes nothing."""
    code, out = tauten_report(c)
    if code not in (0, 1):
        return Check("claim-subsumes", False, f"no tauten report, exit {code}: {tail(out)}")
    claims = tomllib.loads((c.root / "proofs/claims.toml").read_text()).get("claim", [])
    left = unsubsumed(findings(out), claims, lambda file: (c.root / file).read_text())
    return Check("claim-subsumes", not left, "every kernel finding is subsumed by a claim" if not left
                 else "; ".join(left))


# What a `total` theorem is about, read from its source (dev.88: two claims
# named a loop's theorem, and tauten found that after 30 minutes).
DECLARES = re.compile(r"^(?:@\[[^\]]*\]\s*)?(?:(?:private|protected|noncomputable)\s+)*(?:theorem|lemma)\s+([\w.']+)")


def lean_statements(source: str) -> dict[str, str]:
    """Each theorem of a Lean source by its full name, with the text after
    the name: namespaces are followed, comments are not read."""
    source = re.sub(r"/-.*?-/", "", source, flags=re.S)
    lines = [line.split("--")[0] for line in source.splitlines()]
    scopes: list[tuple[str, str]] = []  # (kind, name)
    found: dict[str, str] = {}
    for at, line in enumerate(lines):
        word = line.split()
        if word[:1] in (["namespace"], ["section"]):
            scopes.append((word[0], word[1] if len(word) > 1 else ""))
        elif word[:1] == ["end"] and scopes:
            scopes.pop()
        elif named := DECLARES.match(line):
            spaces = [name for kind, name in scopes if kind == "namespace"]
            found[".".join([*spaces, named[1]])] = "\n".join([line[named.end():], *lines[at + 1:at + 60]])
    return found


def triple_words(statement: str) -> list[str]:
    """The words of the conclusion's triple, `head args ⦃ … ⦄`: the head and
    what it is applied to; empty when the text does not show one."""
    depth, start = 0, None
    for at, char in enumerate(statement):
        if statement.startswith(":=", at) and depth == 0:
            return []
        if char == "⦃" and depth == 0 and start is not None:
            word = statement[start:at].split()
            return word if word and re.fullmatch(r"[\w.']+", word[0]) else []
        if char in "([{⦃⟨":
            depth += 1
        elif char in ")]}⦄⟩":
            depth -= 1
        elif depth == 0 and (char == "→" or (char == ":" and start is None) or (char == "," and start is not None)):
            start = at + 1
    return []


def quantified(statement: str) -> list[str] | None:
    """The variables a theorem quantifies, in order; None unless the text
    shows all of them: explicit `(names : type)` binders before the colon and
    no `∀` after it."""
    names: list[str] = []
    at = 0
    while True:
        while at < len(statement) and statement[at].isspace():
            at += 1
        if statement.startswith(":", at):
            conclusion = statement[at + 1:].split("⦃")[0]
            return None if "∀" in conclusion else names
        if not statement.startswith("(", at):
            return None
        depth, end = 0, None
        for here in range(at, len(statement)):
            depth += {"(": 1, ")": -1}.get(statement[here], 0)
            if depth == 0:
                end = here
                break
        if end is None or ":" not in statement[at:end]:
            return None
        names += statement[at + 1:end].split(":", 1)[0].split()
        at = end + 1


def total_subjects(claims: list[dict], statements: dict[str, str]) -> tuple[list[str], list[str]]:
    """For each claim with a `total` theorem: those whose triple is about
    another function than the claim's `lean` or does not apply it to the
    theorem's variables in their order, and those the text does not
    decide."""
    wrong, undecided = [], []
    for claim in claims:
        total, lean = claim.get("total"), claim.get("lean", "")
        if not total:
            continue
        words = triple_words(statements[total]) if total in statements else []
        head, args = (words[0], words[1:]) if words else (None, [])
        name = lean.rsplit(".", 1)[-1]
        if head is not None and (lean == head or lean.endswith("." + head)):
            # A claim with `assumes` has hypotheses, which are not applied.
            names = None if claim.get("assumes") else quantified(statements[total])
            if names is not None and args != names and all(arg in names for arg in args):
                wrong.append(f"{total} applies `{head}` to `{' '.join(args)}` and quantifies "
                             f"`{' '.join(names)}`: a total theorem applies the function to all its "
                             "variables, in order, with no hypothesis")
            continue
        if head is not None and ("." in head or re.fullmatch(re.escape(name) + r"_loop\d*", head)):
            wrong.append(f"{total} is about `{head}`, not `{lean}`: `total` names a triple about the claim's "
                         "function, not about its loop")
        else:
            undecided.append(total)
    return wrong, undecided


def check_totals(c: Context) -> Check:
    """Each claim's `total` theorem states a triple about its own function,
    applied to the theorem's variables in order."""
    claims = tomllib.loads((c.root / "proofs/claims.toml").read_text()).get("claim", [])
    statements: dict[str, str] = {}
    for file in sorted((c.root / "proofs").rglob("*.lean")):
        if not {"Extracted", ".lake"} & set(file.relative_to(c.root).parts):
            statements.update(lean_statements(file.read_text()))
    wrong, undecided = total_subjects(claims, statements)
    if wrong:
        return Check("claim-total", False, "; ".join(wrong))
    if undecided:
        return Check("claim-total", True, f"the text does not decide {len(undecided)} claim(s), tauten will: "
                     + ", ".join(undecided[:5]) + (" …" if len(undecided) > 5 else ""), warn=True)
    return Check("claim-total", True, "every total theorem states a triple about its claim's function")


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


def check_amends(c: Context) -> Check:
    plan = tomllib.loads((c.root / "proofs/claims.toml").read_text())
    try:
        recorded = json.loads((c.root / "proofs/claims.json").read_text()).get("claims", [])
    except (OSError, json.JSONDecodeError):
        recorded = []
    left = spent(plan, recorded)
    return Check("amends", not left, "no spent [[amend]]" if not left else "spent, remove: " + "; ".join(left))


def errors(report: str) -> str:
    """The error-level findings of a report in a line; its tail when it has none."""
    found = [f"{d.get('id')} {d.get('file')}:{d.get('line')}" for d in findings(report)
             if d.get("severity") == "error"]
    if not found:
        return tail(report)
    return f"{len(found)} error(s), first: " + ", ".join(found[:3])


def check_tauten_version(c: Context) -> Check:
    tauten = os.environ.get("CARGO_TAUTEN") or shutil.which("cargo-tauten") or "cargo-tauten"
    want = pinned_tauten(c.root)
    found = run([tauten, "tauten", "--version"], c.root, 30)[1]
    ok = found == f"cargo-tauten {want}"
    return Check("tauten-version", ok, f"{tauten}: {found}" + ("" if ok else f"; toolchains.lock.json pins {want}"))


def owed_to_claims(finding: dict) -> bool:
    """Whether a claims run can clear this error: the stale record itself,
    or a kernel obligation its claim discharges (every claim is about the
    kernel crate). No proof run clears anything else."""
    return finding.get("id") == "TAU-R003" or finding.get("tier") == "kernel"


def check_tauten(c: Context) -> Check:
    """`scripts/tauten-check`. When the record is older than the kernel, or
    the version moved since it (tauten's record hashes Cargo.toml), the
    errors the claims step clears are only reported, and `cut` runs the
    check again after it. Any other error refuses here, in minutes and not
    after the claims (dev.88 stopped there on 67 of them, six hours in)."""
    import tauten_step
    stale = tauten_step.stale_record(c.root, c.root / ".git")
    commit = None
    recorded_by = None
    try:
        record = json.loads((c.root / "proofs/claims.json").read_text())
        commit = record.get("commit")
        recorded_by = (record.get("tool") or {}).get("version")
    except (OSError, json.JSONDecodeError):
        pass
    # A record made by another cargo-tauten than the pinned one is re-keyed by
    # the claims step (a pin move), so its owed errors are expected too.
    moved = stale is not None or not commit or recorded_by != pinned_tauten(c.root) or run(
        ["git", "diff", "--quiet", commit, "HEAD", "--", "Cargo.toml"], c.root)[0] != 0
    code, out = tauten_report(c)
    if code == 0:
        return Check("tauten-check", True, "no new error-level finding")
    found = [d for d in findings(out) if d.get("severity") == "error"]
    left = [d for d in found if not owed_to_claims(d)]
    if moved and code == 1 and found and not left:
        return Check("tauten-check", True, f"exit {code} with a record the claims step refreshes; checked again after it: {errors(out)}", warn=True)
    said = "\n".join(json.dumps(d) for d in left) if left else out
    return Check("tauten-check", False, f"exit {code}: {errors(said)}")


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
    """The proofs toolchain image proofs/tauten-gate.sh builds (its `deps`
    stage). Its ID is a tool identity of the record (#361): when it is gone,
    BuildKit rebuilds it from its cache (the base image need not be in the
    image store), and a different ID makes a ship run ask for a full one.
    Reported, never refused."""
    image = os.environ.get("WRITFOLD_PROOFS_IMAGE", "writfold-proofs:tauten") + "-deps"
    code, out = run(["docker", "image", "inspect", "--format", "{{.Id}}", image], c.root, 60)
    if code == 0:
        return Check("proofs-image", True, f"{image} is {out[:19]}")
    return Check("proofs-image", True, f"{image} is not in the Docker store: the claims step rebuilds it; "
                 "if its ID changes, a ship run asks for --full", warn=True)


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
    ("mutant-sites", command_check("mutant-sites", [sys.executable, "proofs/mutants.py", "--check-sites"],
                                   "every kernel mutant site matches once")),
    ("claims-mutants", command_check("claims-mutants", [sys.executable, "scripts/claims_mutants.py", "--check"],
                                     "claims.toml declares every mutant")),
    ("core-mutant-sites", command_check("core-mutant-sites", [sys.executable, "laws/core_mutants.py", "--check-sites"],
                                        "every core mutant site matches once")),
    ("amends", check_amends),
    ("laws-page", command_check("laws-page", [sys.executable, "laws/laws_page.py"],
                                "laws page, entities page and assurance table current")),
    ("bounded-check", command_check("bounded-check", [sys.executable, "scripts/bounded", "check"],
                                    "bounded records and planned-model citations current")),
    ("claims-coverage", command_check("claims-coverage", [sys.executable, "laws/claims_coverage.py"],
                                      "every required theorem claimed")),
    ("tauten-version", check_tauten_version), ("tauten-check", check_tauten), ("claim-subsumes", check_subsumes),
    ("claim-total", check_totals),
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
