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

Since #365 every kernel mutant is declared in proofs/claims.toml without
`direct`, so tauten does not bind the cone and a change to it alone re-runs
nothing at ship level. The cone still says which mutants' exactness a change
can have moved: the claims step runs the newly exposed ones first, and a full
run runs them all.

    python3 scripts/mutant_cones.py COMMIT    each Lean file changed since COMMIT,
                                              with the number of mutants whose cone holds it
                                              and what brought it there (#389)
    python3 scripts/mutant_cones.py --explain FILE
                                              why FILE (a path under proofs/) is in each cone
    python3 scripts/mutant_cones.py --stats   cone sizes, per translation module
    python3 scripts/mutant_cones.py --exposed [COMMIT]
                                              JSON {"existing": [...], "new": [...]}: the mutants
                                              under which a Lean file is elaborated now that was
                                              not at COMMIT (default: the record's), an existing
                                              file or only new ones (#401; scripts/release claims
                                              tries the first before the gate)
    python3 scripts/mutant_cones.py --self-test

A file is in a mutant's cone for one of two reasons (#389). It imports,
directly or not, a file the mutant changed: then the imports that lead there
brought it in (a new theorem file importing a hub joins the cone of every
mutant the hub reaches). Or an importer of the changed file imports it: then
the lowest such importers hold it (a calculus file is in the cone of every
mutant some theorem file importing it reaches).
"""
from __future__ import annotations

from collections import Counter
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

    def importers(self, changed: list[str]) -> set[str]:
        """The changed files and the built files that import one, directly or not."""
        built = self.closure(self.roots) if self.roots else set(self.imports)
        importers = set(changed)
        grew = True
        while grew:
            grew = False
            for path in built | set(changed):
                if path not in importers and any(i in importers for i in self.edges(path)):
                    importers.add(path)
                    grew = True
        return importers

    def starts(self, changed: list[str]) -> list[str]:
        """The importers the cone is the closure of: a file of nothing but
        imports cannot fail, so it holds nothing unless it was changed."""
        return [p for p in self.importers(changed) if p in changed or not self.only[p]]

    def cone(self, changed: list[str]) -> set[str] | None:
        """The files a mutant that changed `changed` is bound to; None when
        tauten binds it to every Lean file."""
        if not changed or any(p not in self.imports for p in changed):
            return None
        return self.closure(self.starts(changed))

    def why(self, path: str, changed: list[str]) -> list[str]:
        """Why `path` is in the cone of a mutant that changed `changed` (#389):
        `import M` for each import of `path` that leads to a changed file when
        `path` is itself an importer, else `via F` for each lowest importer F
        that imports it; [] when it is not in the cone."""
        if not changed or any(p not in self.imports for p in changed):
            return ["every file"]
        importers = self.importers(changed)
        if path in changed:
            return ["changed"]
        starts = self.starts(changed)
        if path in starts:
            return [f"import {m}" for m, f in zip(self.imports[path], self.files(path))
                    if f in importers]
        holding = [s for s in starts if path in self.closure([s])]
        return [f"via {s}" for s in sorted(holding)
                if not any(o != s and o in self.closure([s]) for o in holding)]

    def files(self, path: str) -> list[str | None]:
        """Each import of `path` as a project file (None outside the project)."""
        out = []
        for module in self.imports.get(path, []):
            file = module.replace(".", "/") + ".lean"
            out.append(file if file in self.imports else None)
        return out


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


def explain(g: Graph, changes: dict[str, list[str] | None], path: str, top: int = 0) -> list[str]:
    """What brought `path` into each cone that holds it (#389), most mutants
    first: `import M` (path imports what the mutant changed through M) or
    `via F` (an importer F of what it changed imports path). `top` keeps
    that many reasons (0: all)."""
    reasons: Counter[str] = Counter()
    for c in changes.values():
        for reason in (g.why(path, c) if c is not None else ["every file"]):
            reasons[reason] += 1
    ranked = reasons.most_common(top or None)
    rest = len(reasons) - len(ranked)
    return [f"  {reason}: {count}" for reason, count in ranked] + ([f"  ... {rest} more"] if rest else [])


def changed_since(commit: str) -> tuple[list[str], set[str]]:
    """The Lean files under proofs/ changed since `commit`, and those of them that are new."""
    out = subprocess.run(["git", "diff", "--name-status", commit, "--", "proofs"], cwd=ROOT,
                         capture_output=True, text=True, check=True).stdout.splitlines()
    files, new = [], set()
    for line in out:
        status, *paths = line.split("\t")
        path = paths[-1].removeprefix("proofs/")
        if path.endswith(".lean") and not status.startswith("D"):
            files.append(path)
            if status.startswith(("A", "R", "C")):
                new.add(path)
    return sorted(files), new


def report(commit: str | None = None) -> list[str]:
    proofs = ROOT / "proofs"
    changes, recorded = recorded_changes(proofs)
    commit = commit or recorded
    if commit is None:
        return ["the proof record names no commit: every mutant runs"]
    files, new = changed_since(commit)
    if not files:
        return [f"no Lean file under proofs/ changed since {commit[:12]}"]
    known = sum(1 for c in changes.values() if c is not None)
    lines = [f"{len(files)} Lean file(s) changed since {commit[:12]}; "
             f"{known} of {len(changes)} mutants have a recorded cone (the others hold every file)"]
    g = graph(proofs)
    for path, count in holders(g, changes, files).items():
        lines.append(f"{path}{' (new)' if path in new else ''}: in the cone of {count} of {len(changes)} mutants")
        if count:
            lines += explain(g, changes, path, top=4)
    return lines


# Which files Lake elaborates under a mutant (#401). A file whose build fails
# under the mutant (it declares a theorem the mutant breaks) stops its
# importers from being built, so their theorems are never checked under that
# mutant. A tree change can lift that shield: in v0.6.0-dev.70, #389 made
# Writfold/Conform/Referents.lean import Store's translation directly instead
# of through Writfold/Store.lean, and four store mutants then also broke its
# `claim_implements`, which the dev.69 build never elaborated.
THEOREM = re.compile(r"^[ \t]*(?:@\[[^\]\n]*\][ \t]*)?(?:(?:private|protected)[ \t]+)*(?:theorem|lemma)[ \t]+([^\s:({\[]+)", re.M)


def declaring(files: dict[str, str]) -> dict[str, set[str]]:
    """Theorem name (last component) -> the files declaring one so named."""
    out: dict[str, set[str]] = {}
    for path, text in files.items():
        for name in THEOREM.findall(code(text)):
            out.setdefault(name.rsplit(".", 1)[-1], set()).add(path)
    return out


def elaborated(g: Graph, changed: list[str], failing: set[str]) -> set[str]:
    """The built files that import a changed file, directly or not, through
    imports none of which fails under the mutant: those Lake elaborates
    against the mutated translation, `failing` included (holding nothing but
    imports, or translation, they cannot fail and are left out)."""
    built = g.closure(g.roots) if g.roots else set(g.imports)
    reached = set(changed)
    grew = True
    while grew:
        grew = False
        for path in built - reached:
            if any(i in reached and i not in failing for i in g.edges(path)):
                reached.add(path)
                grew = True
    return {p for p in reached if not p.startswith("Extracted/") and not g.only.get(p, True)}


def exposed(old: Graph, old_files: dict[str, str], new: Graph, new_files: dict[str, str],
            results: dict[str, tuple[list[str], list[str]]]) -> tuple[list[str], list[str]]:
    """The mutants under which a file that holds declarations is elaborated in
    `new` but was not in `old`: an existing file (its theorems were never
    checked under the mutant, though they may break) and, separately, only
    new files. `results`: mutant -> (changed, broken), as recorded. A mutant
    without a recorded `changed` is in neither: it holds every file and runs
    on every ship run anyway."""
    known_old, known_new = declaring(old_files), declaring(new_files)
    existing, fresh = [], []
    for mutant, (changed, broken) in sorted(results.items()):
        if not changed or any(p not in new.imports for p in changed):
            continue
        short = {b.rsplit(".", 1)[-1] for b in broken}
        before = elaborated(old, [p for p in changed if p in old.imports],
                            set().union(*(known_old.get(s, set()) for s in short)))
        now = elaborated(new, changed, set().union(*(known_new.get(s, set()) for s in short)))
        lifted = now - before
        if any(p in old_files for p in lifted):
            existing.append(mutant)
        elif lifted:
            fresh.append(mutant)
    return existing, fresh


def tree_at(commit: str) -> dict[str, str]:
    """The Lean files under proofs/ at `commit`, as `tree` reads the working tree."""
    names = subprocess.run(["git", "ls-tree", "-r", "-z", "--name-only", commit, "--", "proofs"], cwd=ROOT,
                           capture_output=True, check=True).stdout.decode().split("\0")
    paths = [n for n in names if n.endswith(".lean") and "/.lake/" not in n]
    batch = subprocess.run(["git", "cat-file", "--batch"], cwd=ROOT, check=True, capture_output=True,
                           input="".join(f"{commit}:{p}\n" for p in paths).encode()).stdout
    out, at = {}, 0
    for path in paths:
        header_end = batch.index(b"\n", at)
        size = int(batch[at:header_end].split()[2])
        out[path.removeprefix("proofs/")] = batch[header_end + 1:header_end + 1 + size].decode("utf-8", "replace")
        at = header_end + 1 + size + 1
    return out


def exposed_since(commit: str | None = None) -> tuple[list[str], list[str]]:
    """`exposed` between the record's commit (or `commit`) and the working tree."""
    proofs = ROOT / "proofs"
    record = json.loads((proofs / "claims.json").read_text())
    commit = commit or record.get("commit")
    if not commit:
        return [], []
    results = {r["mutant"]: (r.get("changed") or [], r.get("broken") or [])
               for c in record.get("claims", []) for r in c.get("mutant_results", [])}
    roots = list(tomllib.loads((proofs / "claims.toml").read_text()).get("gate", {}).get("mutant_roots", []))
    old_files, new_files = tree_at(commit), tree(proofs)
    return exposed(Graph(old_files, roots), old_files, Graph(new_files, roots), new_files, results)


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
    # #389: what brought a file into a cone
    changed = ["Extracted/WritfoldCore/A.lean"]
    assert g.why("Writfold/A.lean", changed) == ["import Extracted.WritfoldCore.A"], g.why("Writfold/A.lean", changed)
    assert g.why("Extracted/WritfoldCore/Types.lean", changed) == ["via Extracted/WritfoldCore/A.lean"]
    assert g.why("Extracted/WritfoldCore/A.lean", changed) == ["changed"]
    assert g.why("Writfold/B.lean", changed) == []
    hub = dict(files, **{"Writfold/C.lean": "import Writfold.A\nimport Writfold.B\ntheorem c : True := trivial\n",
                         "Writfold.lean": files["Writfold.lean"] + "import Writfold.C\n"})
    h = Graph(hub, ["Writfold.lean"])
    assert h.why("Writfold/C.lean", changed) == ["import Writfold.A"], h.why("Writfold/C.lean", changed)
    assert h.why("Writfold/B.lean", changed) == ["via Writfold/C.lean"], h.why("Writfold/B.lean", changed)
    lines = explain(h, {"m": changed, "n": None}, "Writfold/B.lean")
    assert lines == ["  via Writfold/C.lean: 1", "  every file: 1"], lines
    # #401: a theorem file shielded by a failing import is not elaborated;
    # importing the translation directly exposes it.
    shield = {
        "Writfold.lean": "import Writfold.S\nimport Writfold.R\n",
        "Extracted/WritfoldCore/S.lean": "def s := 1\n",
        "Writfold/S.lean": "import Extracted.WritfoldCore.S\ntheorem s_spec : True := trivial\n",
        "Writfold/R.lean": "import Writfold.S\ntheorem r_spec : True := trivial\n",
    }
    direct = dict(shield, **{"Writfold/R.lean": "import Extracted.WritfoldCore.S\ntheorem r_spec : True := trivial\n"})
    added = dict(shield, **{"Writfold.lean": shield["Writfold.lean"] + "import Writfold.N\n",
                            "Writfold/N.lean": "import Extracted.WritfoldCore.S\ntheorem n_spec : True := trivial\n"})
    results = {"m": (["Extracted/WritfoldCore/S.lean"], ["Writfold.Core.S.s_spec"]), "u": ([], [])}
    s0 = Graph(shield, ["Writfold.lean"])
    assert elaborated(s0, ["Extracted/WritfoldCore/S.lean"], {"Writfold/S.lean"}) == {"Writfold/S.lean"}
    assert exposed(s0, shield, s0, shield, results) == ([], [])
    assert exposed(s0, shield, Graph(direct, ["Writfold.lean"]), direct, results) == (["m"], [])
    assert exposed(s0, shield, Graph(added, ["Writfold.lean"]), added, results) == ([], ["m"])
    # A mutant that breaks nothing in Writfold/S.lean leaves Writfold/R.lean elaborated both times.
    assert exposed(s0, shield, Graph(direct, ["Writfold.lean"]), direct, {"m": (results["m"][0], ["x"])}) == ([], [])
    print("mutant_cones: self-test ok")


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        self_test()
    elif argv == ["--stats"]:
        print("\n".join(stats(graph(ROOT / "proofs"))))
    elif len(argv) == 2 and argv[0] == "--explain":
        changes, _ = recorded_changes(ROOT / "proofs")
        path = argv[1].removeprefix("proofs/")
        g = graph(ROOT / "proofs")
        count = holders(g, changes, [path])[path]
        print(f"{path}: in the cone of {count} of {len(changes)} mutants")
        print("\n".join(explain(g, changes, path)))
    elif argv[:1] == ["--exposed"] and len(argv) <= 2:
        existing, fresh = exposed_since(argv[1] if len(argv) == 2 else None)
        print(json.dumps({"existing": existing, "new": fresh}))
    elif len(argv) <= 1 and not (argv and argv[0].startswith("-")):
        print("\n".join(report(argv[0] if argv else None)))
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
