#!/usr/bin/env python3
"""Which Lean files each mutant's recorded verdict is bound to (#361, #362).

cargo-tauten 0.6.0 binds a mutant whose kill needs that nothing else fails
(all of Writfold's) to the import cone of the translation files it changed:
the files the mutant stage builds (`[gate] mutant_roots`, proofs/claims.toml)
that import a changed file, the changed files, and everything they import.
A change to any file of a cone re-runs that mutant. This replays the rule
over the tree, to say before a claims run what will re-run and why. It is
tauten's rule as documented (tauten's proofs README, "What a ship-level run
binds"), read, not tauten's code: tauten decides, this only reports.

    python3 scripts/mutant_cones.py COMMIT    each Lean file changed since COMMIT,
                                              with the number of mutants whose cone holds it
    python3 scripts/mutant_cones.py --stats   cone sizes, per translation module
    python3 scripts/mutant_cones.py --self-test
"""
from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parent.parent
IMPORT = re.compile(r"^(?:(?:public|private|meta)\s+)*import\s+(?:all\s+)?([\w.]+)", re.M)
HEADER = {"import", "module", "prelude"}


def code(text: str) -> str:
    """The text without comments."""
    return re.sub(r"--.*", "", re.sub(r"/-.*?-/", "", text, flags=re.S))


def only_imports(text: str) -> bool:
    """A file of nothing but imports cannot fail on its own."""
    for line in code(text).splitlines():
        words = line.split()
        if not words:
            continue
        if words[0] in HEADER or (words[0] in ("public", "private", "meta") and words[1:2] == ["import"]):
            continue
        return False
    return True


class Graph:
    """The project's Lean files (paths relative to proofs/) and their imports."""

    def __init__(self, files: dict[str, str], roots: list[str]):
        self.imports = {p: IMPORT.findall(code(t)) for p, t in files.items()}
        self.only = {p: only_imports(t) for p, t in files.items()}
        self.roots = roots

    def edges(self, path: str) -> list[str]:
        out = []
        for module in self.imports.get(path, []):
            file = module.replace(".", "/") + ".lean"
            if file in self.imports:
                out.append(file)
        return out

    def closure(self, start: list[str]) -> set[str]:
        seen: set[str] = set()
        todo = list(start)
        while todo:
            path = todo.pop()
            if path not in seen:
                seen.add(path)
                todo.extend(self.edges(path))
        return seen

    def cone(self, changed: list[str]) -> set[str] | None:
        """The files a mutant that changed `changed` is bound to; None when
        tauten binds it to every Lean file."""
        if not changed or any(p not in self.imports for p in changed):
            return None
        built = self.closure(self.roots) if self.roots else set(self.imports)
        importers = set(changed)
        grew = True
        while grew:
            grew = False
            for path in built | set(changed):
                if path not in importers and any(i in importers for i in self.edges(path)):
                    importers.add(path)
                    grew = True
        return self.closure([p for p in importers if p in changed or not self.only[p]])


def tree(proofs: Path) -> dict[str, str]:
    return {p.relative_to(proofs).as_posix(): p.read_text() for p in proofs.rglob("*.lean")
            if ".lake" not in p.parts}


def graph(proofs: Path) -> Graph:
    gate = tomllib.loads((proofs / "claims.toml").read_text()).get("gate", {})
    return Graph(tree(proofs), list(gate.get("mutant_roots", [])))


def recorded_changes(proofs: Path) -> tuple[dict[str, list[str] | None], str | None]:
    """Mutant -> the translation files its recorded result changed (None:
    not recorded), and the record's commit."""
    record = json.loads((proofs / "claims.json").read_text())
    out: dict[str, list[str] | None] = {}
    for claim in record.get("claims", []):
        for name in claim.get("mutants", []):
            out.setdefault(name, None)
        for result in claim.get("mutant_results", []):
            out[result["mutant"]] = result.get("changed")
    return out, record.get("commit")


def holders(g: Graph, changes: dict[str, list[str] | None], files: list[str]) -> dict[str, int]:
    """For each file, how many mutants are bound to it (every-file mutants count everywhere)."""
    cones = {m: (g.cone(c) if c is not None else None) for m, c in changes.items()}
    return {f: sum(1 for cone in cones.values() if cone is None or f in cone) for f in files}


def changed_since(commit: str) -> list[str]:
    out = subprocess.run(["git", "diff", "--name-only", commit, "--", "proofs"], cwd=ROOT,
                         capture_output=True, text=True, check=True).stdout.split()
    return sorted(p.removeprefix("proofs/") for p in out if p.endswith(".lean"))


def report(commit: str | None = None) -> list[str]:
    proofs = ROOT / "proofs"
    changes, recorded = recorded_changes(proofs)
    commit = commit or recorded
    if commit is None:
        return ["the proof record names no commit: every mutant runs"]
    files = changed_since(commit)
    if not files:
        return [f"no Lean file under proofs/ changed since {commit[:12]}"]
    known = sum(1 for c in changes.values() if c is not None)
    lines = [f"{len(files)} Lean file(s) changed since {commit[:12]}; "
             f"{known} of {len(changes)} mutants have a recorded cone (the others hold every file)"]
    for path, count in holders(graph(proofs), changes, files).items():
        lines.append(f"{path}: in the cone of {count} of {len(changes)} mutants")
    return lines


def stats(g: Graph) -> list[str]:
    """Each translation module as if one mutant changed it alone."""
    modules = sorted(p for p in g.imports if p.startswith("Extracted/WritfoldCore/"))
    sizes = {}
    shared = 0
    for module in modules:
        cone = g.cone([module]) or set()
        sizes[module] = len(cone)
        shared += "Extracted/WritfoldCore/Types.lean" in cone
    ordered = sorted(sizes.values())
    return [f"{len(g.imports)} Lean files, {len(modules)} translation modules; cone size "
            f"median {ordered[len(ordered) // 2]}, min {ordered[0]}, max {ordered[-1]}; "
            f"{shared} of {len(modules)} cones hold Types.lean"]


def self_test() -> None:
    files = {
        "Writfold.lean": "import Writfold.A\nimport Writfold.B\n",
        "Writfold/A.lean": "import Extracted.WritfoldCore.A\ntheorem a : True := trivial\n",
        "Writfold/B.lean": "import Extracted.WritfoldCore.B\ntheorem b : True := trivial\n",
        "Extracted/WritfoldCore/Types.lean": "inductive T where | x\n",
        "Extracted/WritfoldCore/A.lean": "import Extracted.WritfoldCore.Types\ndef f := 1\n",
        "Extracted/WritfoldCore/B.lean": "-- import Extracted.WritfoldCore.Types\ndef g := 2\n",
        "Extracted/WritfoldCore.lean": "module\nimport Extracted.WritfoldCore.A\nimport Extracted.WritfoldCore.B\n",
        "Audit.lean": "import Writfold\n#eval 1\n",
    }
    g = Graph(files, ["Writfold.lean"])
    a = g.cone(["Extracted/WritfoldCore/A.lean"])
    assert a == {"Extracted/WritfoldCore/A.lean", "Extracted/WritfoldCore/Types.lean", "Writfold/A.lean"}, a
    b = g.cone(["Extracted/WritfoldCore/B.lean"])
    assert b == {"Extracted/WritfoldCore/B.lean", "Writfold/B.lean"}, b
    assert g.cone([]) is None and g.cone(["Extracted/Gone.lean"]) is None
    every = Graph(files, []).cone(["Extracted/WritfoldCore/A.lean"])
    assert "Audit.lean" in every, every
    counts = holders(g, {"m": ["Extracted/WritfoldCore/A.lean"], "n": None},
                     ["Extracted/WritfoldCore/Types.lean", "Writfold/B.lean"])
    assert counts == {"Extracted/WritfoldCore/Types.lean": 2, "Writfold/B.lean": 1}, counts
    print("mutant_cones: self-test ok")


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        self_test()
    elif argv == ["--stats"]:
        print("\n".join(stats(graph(ROOT / "proofs"))))
    elif len(argv) <= 1 and not (argv and argv[0].startswith("-")):
        print("\n".join(report(argv[0] if argv else None)))
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
