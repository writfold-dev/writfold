#!/usr/bin/env python3
"""The Rust sema agrees with Lean's `check` on shared cases (#302, #299).

Each case is a small vocabulary twice: files under
`fixtures/vocabulary-wf/<case>/` (read by the Rust readers and sema passes,
`crates/writfold-kb/tests/vocab_wf_cases.rs`) and a Lean literal in
`proofs/Calculus/OntologyCases.lean` that `Calculus.Ontology.check` judges
(`theorem judged_<case> : check case_<case> = [...] := by decide`).
Refused:

  - a case on one side only (names compared, `-` and `_` the same);
  - a `Fault` constructor with no row in `fixtures/vocabulary-wf/codes.toml`
    or a row for none, or one that no case holds;
  - a case whose Lean faults, through `codes.toml`, do not give exactly the
    codes of its `expected.codes` (a `lean-only:` case maps only to
    "lean-only");
  - the Rust test failing: it reads the fixtures with the shipped sema, so
    a sema pass removed fails here.

Tested parity of two judges, not a theorem about the Rust.

    python3 proofs/wf_cases.py            check, and run the Rust test
    python3 proofs/wf_cases.py --static   check the two sets only
    python3 proofs/wf_cases.py --self-test
"""
from __future__ import annotations

import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
LEAN_ONLY = "lean-only"
FAULT = re.compile(r"^inductive Fault where\n(?P<body>(?:\s+\|.*\n)+)", re.M)
CASE = re.compile(r"^theorem judged_(?P<name>\w+) : check case_\w+ = (?P<faults>\[.*?\]) := by decide", re.M | re.S)
CTOR = re.compile(r"\.(?P<ctor>[a-z]\w*)")
STRING = re.compile(r'"[^"]*"')


def constructors(lean: str) -> list[str]:
    body = FAULT.search(lean)
    if not body:
        raise SystemExit("wf_cases: no `inductive Fault` in Ontology.lean")
    return re.findall(r"^\s+\|\s+(\w+)", body.group("body"), re.M)


def lean_cases(text: str) -> dict[str, list[str]]:
    """Case name (dashes) to its faults' constructors, as written."""
    out = {}
    for m in CASE.finditer(text):
        faults = CTOR.findall(STRING.sub('""', m.group("faults")))
        out[m.group("name").replace("_", "-")] = faults
    return out


def expected(fixtures: Path) -> dict[str, list[str]]:
    out = {}
    for d in sorted(p for p in fixtures.iterdir() if p.is_dir()):
        out[d.name] = (d / "expected.codes").read_text().splitlines()
    return out


def check(root: Path) -> list[str]:
    fixtures = root / "fixtures/vocabulary-wf"
    codes = tomllib.loads((fixtures / "codes.toml").read_text())
    table, consequence = codes.get("fault", {}), codes.get("consequence", {})
    declared = constructors((root / "proofs/Calculus/Ontology.lean").read_text())
    lean = lean_cases((root / "proofs/Calculus/OntologyCases.lean").read_text())
    files = expected(fixtures)
    errors = []
    for c in sorted(set(declared) - set(table)):
        errors.append(f"Fault.{c} has no code in codes.toml")
    for c in sorted(set(table) - set(declared)):
        errors.append(f"codes.toml names Fault.{c}, which is no constructor")
    for n in sorted(set(lean) - set(files)):
        errors.append(f"case {n}: a Lean theorem and no fixture directory")
    for n in sorted(set(files) - set(lean)):
        errors.append(f"case {n}: a fixture directory and no Lean theorem")
    held = {f for fs in lean.values() for f in fs}
    for c in sorted(set(declared) - held):
        errors.append(f"Fault.{c} is in no case")
    for name in sorted(set(lean) & set(files)):
        faults, lines = lean[name], files[name]
        lean_only = bool(lines) and lines[0].startswith(LEAN_ONLY + ":")
        mapped = {table.get(f, "?") for f in faults if consequence.get(f) not in faults}
        if lean_only:
            if mapped != {LEAN_ONLY}:
                errors.append(f"case {name}: lean-only, but its faults map to {sorted(mapped)}")
        elif mapped != set(lines):
            errors.append(f"case {name}: Lean faults give {sorted(mapped)}, expected.codes has {sorted(lines)}")
    return errors


def main(argv: list[str]) -> int:
    errors = check(ROOT)
    for e in errors:
        print("wf_cases:", e)
    if errors:
        return 1
    if "--static" not in argv:
        done = subprocess.run(
            ["cargo", "test", "-p", "writfold-kb", "--test", "vocab_wf_cases", "--locked", "--offline"],
            cwd=ROOT, capture_output=True, text=True)
        if done.returncode != 0:
            print(done.stdout[-3000:], done.stderr[-3000:], sep="\n")
            print("wf_cases: the Rust sema disagrees with expected.codes")
            return 1
    lean = lean_cases((ROOT / "proofs/Calculus/OntologyCases.lean").read_text())
    print(f"wf_cases: {len(lean)} cases agree")
    return 0


# ---- self-test: each refusal on a small tree ----

FAULTS = "inductive Fault where\n  | a (x : Name)\n  | b (x : Name)\n  deriving Repr\n"
CODES = '[fault]\na = "ref.undefined"\nb = "lean-only"\n'


def tree(root: Path, lean: str, files: dict[str, str], codes: str) -> None:
    (root / "proofs/Calculus").mkdir(parents=True)
    (root / "proofs/Calculus/Ontology.lean").write_text(FAULTS)
    (root / "proofs/Calculus/OntologyCases.lean").write_text(lean)
    fx = root / "fixtures/vocabulary-wf"
    fx.mkdir(parents=True)
    (fx / "codes.toml").write_text(codes)
    for name, text in files.items():
        (fx / name).mkdir()
        (fx / name / "expected.codes").write_text(text)


def theorem(name: str, faults: str) -> str:
    n = name.replace("-", "_")
    return f"theorem judged_{n} : check case_{n} = {faults} := by decide\n"


def self_test() -> int:
    one = theorem("one", '[.a "x"]')
    good_lean = one + theorem("two-b", '[.b "y"]')
    good = {"one": "ref.undefined\n", "two-b": "lean-only: why\n"}
    cases = [
        ("agreement", good_lean, good, CODES, 0),
        ("a Lean case with no fixture", good_lean, {"one": good["one"]}, CODES, 1),
        ("a fixture with no Lean case", one, good, CODES, 1),
        ("different codes", good_lean, {**good, "one": "value.form\n"}, CODES, 1),
        ("a constructor without a code", good_lean, good, '[fault]\na = "ref.undefined"\n', 1),
        ("a lean-only case that maps to a code", good_lean, good, '[fault]\na = "ref.undefined"\nb = "key.range"\n', 1),
        ("a constructor in no case", one, {"one": good["one"]}, CODES, 1),
    ]
    failed = 0
    for what, lean, files, codes, want in cases:
        with tempfile.TemporaryDirectory() as tmp:
            tree(Path(tmp), lean, files, codes)
            got = 1 if check(Path(tmp)) else 0
        if got != want:
            print(f"wf_cases self-test: {what}: expected {'refusal' if want else 'agreement'}")
            failed += 1
    print("wf_cases self-test:", "ok" if not failed else f"{failed} failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(self_test() if "--self-test" in sys.argv else main(sys.argv[1:]))
