#!/usr/bin/env python3
"""The control for what a ship-level run carries (#365): no Lean, no container.

It copies the tree into a scratch repository, puts a gate that only says
"everything passed" in place of the real one, and lets the pinned cargo-tauten
record. That record holds the real inputs of the real tree. Then one input of
each kind is changed, one at a time, and `cargo tauten proofs --level ship
--plan` must run the mutant again; an unrelated Lean file must not.

    CARGO_TAUTEN=... python3 scripts/ship_control.py [--keep]

Run it when the Tauten pin moves and when proofs/tauten_gate.py's lines
change. It takes a few minutes, almost all of it tauten reading the tree.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MUTANT = "read-no-invocation"
THEOREM = "Writfold.Core.Conform.contract_implements"

GATE = '''#!/usr/bin/env python3
import json, os, sys, tomllib
def emit(**fields): print("TAUTEN-PROOFS " + json.dumps(fields), flush=True)
claims = tomllib.load(open("proofs/claims.toml", "rb"))["claim"]
only = sys.argv[sys.argv.index("--only") + 1].split(",") if "--only" in sys.argv else None
emit(tool="proofs-image", identity=os.environ.get("CONTROL_IMAGE", "one"))
for stage in ("tools", "extract", "drift", "build"):
    emit(stage=stage, status="ok")
for name in sorted({t for c in claims for t in c["theorems"]}):
    emit(theorem=name, status="ok")
for c in claims:
    if "total" in c:
        emit(total=c["total"], function=c["lean"])
emit(stage="audit", status="ok")
for name in sorted({m for c in claims for m in c.get("mutants", [])}):
    if only is None or name in only:
        theorem = next(c["theorems"][0] for c in claims if name in c.get("mutants", []))
        emit(mutant=name, status="killed", broken=[theorem])
emit(stage="mutants", status="ok")
'''

# (what, file, text to replace or None to append, its replacement, runs again)
CASES = [
    ("an unrelated Lean file", "proofs/Writfold.lean", None, "\n-- control\n", False),
    ("its theorem's proof file", "proofs/Writfold/Conform/Read.lean", None, "\n-- control\n", True),
    ("a file that one imports", "proofs/Writfold/Conform/Query.lean", None, "\n-- control\n", True),
    ("the statement's own definitions", "proofs/Calculus/Read.lean", None, "\n-- control\n", True),
    ("the translation its function reaches", "proofs/Extracted/WritfoldCore/Native/Read.lean",
     "c.request, c.reply, c.input_shape", "c.reply, c.request, c.input_shape", True),
    ("its definition", "proofs/mutants.py", '"c.invocation,", "Fact::Met,"', '"c.invocation,", "Fact::Unmet,"', True),
    ("mutants.py's own logic", "proofs/mutants.py", "the mutated kernel did not translate",
     "the mutated kernel did not build", True),
    ("the Lean toolchain", "proofs/lean-toolchain", None, "\n", True),
    ("the extraction image's file", "proofs/Dockerfile", None, "\n# control\n", True),
    ("a gate script", "proofs/gate.sh", None, "\n# control\n", True),
]


def run(tree: Path, *args: str, env: dict | None = None, may_fail: bool = False) -> str:
    done = subprocess.run(list(args), cwd=tree, capture_output=True, text=True, check=False,
                          env=dict(os.environ, **(env or {})))
    if done.returncode != 0 and not may_fail:
        raise SystemExit(f"ship_control: {' '.join(args)} exited {done.returncode}\n{done.stdout[-4000:]}"
                         f"{done.stderr[-4000:]}")
    return done.stdout


def commit(tree: Path, what: str) -> None:
    run(tree, "git", "add", "-A")
    run(tree, "git", "-c", "user.name=control", "-c", "user.email=control@invalid", "commit", "-qm", what)


def planned(tree: Path, tauten: str) -> set[str]:
    out = run(tree, tauten, "tauten", "proofs", "--level", "ship", "--plan")
    return set(re.findall(r"^  run +(\S+?):?(?= |$)", out, re.M))


def copy(into: Path) -> None:
    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=ROOT,
                            capture_output=True, check=True).stdout.decode().split("\0")
    for name in filter(None, listed):
        source = ROOT / name
        if source.is_file() and not source.is_symlink():
            (into / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, into / name)


def main(argv: list[str]) -> int:
    tauten = os.environ.get("CARGO_TAUTEN") or shutil.which("cargo-tauten")
    if not tauten or argv not in ([], ["--keep"]):
        raise SystemExit(__doc__)
    tree = Path(tempfile.mkdtemp(prefix="ship-control-"))
    try:
        copy(tree)
        plan = tree / "proofs" / "claims.toml"
        text = plan.read_text()
        for key, last in (("command", "]"), ("try", ', "--only"]')):
            text, count = re.subn(rf"(?m)^{key} = .*$", f'{key} = ["python3", "proofs/control_gate.py"{last}', text,
                                  count=1)
            if count != 1:
                raise SystemExit(f"ship_control: [gate] {key} was not found")
        plan.write_text(text)
        (tree / "proofs" / "control_gate.py").write_text(GATE)
        (tree / "proofs" / "claims.json").unlink(missing_ok=True)
        run(tree, "git", "init", "-q")
        commit(tree, "control")
        # It exits 1: a claim under a named assumption is not proved by this gate.
        run(tree, tauten, "tauten", "proofs", may_fail=True)
        if not (tree / "proofs" / "claims.json").is_file():
            raise SystemExit("ship_control: the gate that passes everything left no record")
        commit(tree, "record")
        record = run(tree, "git", "rev-parse", "HEAD~1").strip()
        failed = []

        def check(what: str, ran: bool, want: bool) -> None:
            print(f"{'ok  ' if ran == want else 'FAIL'} {what}: {MUTANT} {'runs' if ran else 'is carried'}",
                  flush=True)
            if ran != want:
                failed.append(what)

        check("nothing changed", MUTANT in planned(tree, tauten), False)
        for what, name, old, new, want in CASES:
            path = tree / name
            kept = path.read_text()
            if old is not None and kept.count(old) != 1:
                raise SystemExit(f"ship_control: {what}: {old!r} is not once in {name}")
            path.write_text(kept + new if old is None else kept.replace(old, new))
            if name == "proofs/mutants.py":
                run(tree, sys.executable, "-B", "scripts/claims_mutants.py", "--write")
            check(what, MUTANT in planned(tree, tauten), want)
            run(tree, "git", "checkout", "-q", "--", ".")

        # A real ship run: the record says the result was carried, and from where.
        path = tree / "proofs" / "Writfold.lean"
        path.write_text(path.read_text() + "\n-- control\n")
        commit(tree, "unrelated edit")
        for what, image, want in (("an unrelated edit, recorded", "one", "carried"),
                                  ("another extraction image", "two", "observed")):
            run(tree, tauten, "tauten", "proofs", "--level", "ship", env={"CONTROL_IMAGE": image}, may_fail=True)
            results = {r["mutant"]: r for c in json.loads((tree / "proofs" / "claims.json").read_text())["claims"]
                       for r in c.get("mutant_results", [])}
            got = results[MUTANT]
            said = got.get("source")
            good = said == want and (want != "carried" or got.get("observed_at") == record)
            print(f"{'ok  ' if good else 'FAIL'} {what}: {MUTANT} is {said}, observed at "
                  f"{str(got.get('observed_at'))[:12]}", flush=True)
            if not good:
                failed.append(what)
            run(tree, "git", "checkout", "-q", "--", "proofs/claims.json")
        if failed:
            print(f"ship_control: {len(failed)} case(s) failed: {', '.join(failed)}")
            return 1
        print("SHIP_CONTROL ok")
        return 0
    finally:
        if "--keep" in argv:
            print(f"kept {tree}")
        else:
            shutil.rmtree(tree, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
