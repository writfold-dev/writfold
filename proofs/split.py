#!/usr/bin/env python3
"""Split Aeneas's single-file translation into one Lean module per kernel
module (#95, docs/rfcs/2026-11-22-split-translation.md).

    python3 proofs/split.py DIR        # DIR/WritfoldCore.lean, as Aeneas wrote it
    python3 proofs/split.py --self-test
    python3 proofs/split.py --imports proofs/Extracted proofs/Writfold/*.lean
                                       # narrow `import Extracted.WritfoldCore` to the modules named

Aeneas writes every declaration of the kernel into one file, so a mutant
anywhere re-elaborates every theorem. This rewrites DIR/WritfoldCore.lean
into DIR/WritfoldCore/<Module>.lean, one per top-level kernel module (a
group of modules if they import each other), each importing only the
modules its declarations name, and leaves DIR/WritfoldCore.lean importing
them all so existing imports keep working.

Discriminant enums go to types files (#362): `WritfoldCore/Types.lean` for
those whose last component another enum shares, `WritfoldCore/<Module>/Types.lean`
for the others, so a new kernel module with fresh names adds files and
changes none but DIR/WritfoldCore.lean.

Obligation 1 of the RFC is checked on every run, before anything is
written: every declaration is kept byte for byte, each module keeps its
declarations in Aeneas's order, no module needs one written after it, and
every discriminant instance gets the name it has in the single file.
Lean's elaboration in the gate's `lake build` is the final check that each
declaration only names what its imports provide. A parser of Aeneas output:
tested here, not proved.
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

DECL = re.compile(r"^/-- \[writfold_core::(\w+)", re.M)
NAME = re.compile(r"^(?:@\[[^\]]*\]\s*)?(?:def|inductive|structure|abbrev|theorem|opaque|axiom)\s+([\w.]+)", re.M)
WORD = re.compile(r"[A-Za-z_][\w.]*")
FOOTER = "end writfold_core\n"
# Where an `@[discriminant]` enum that names only other such enums goes.
# The attribute names its instance after the type's last component
# (`gate.State` and `decision.State` both give `instDiscriminantStateIsize`);
# Lean picks a fresh name for a repeat only when it sees the first. So an
# enum whose last component another enum of the crate shares goes to one
# module, `Types`, in Aeneas's order, which keeps the names of the single
# file; any other goes to its own kernel module's types file,
# `<Module>/Types.lean` (#362), so a new kernel module with fresh names adds
# files and edits none but the module importing them all. Mutants change
# function bodies, so neither kind of types file is rebuilt by them.
# `check` compares every instance name with the single file's.
TYPES = "types"
OWN = "::types"
IMPORT = "public import Aeneas\n"


class Refused(Exception):
    pass


def parse(text: str) -> tuple[str, list[tuple[str, str]]]:
    """The header and each declaration as (module, text), in file order."""
    starts = [m.start() for m in DECL.finditer(text)]
    if not starts or not text.endswith("\n" + FOOTER) or text.count(IMPORT) != 1:
        raise Refused("not a single-file Aeneas translation of writfold_core")
    end = len(text) - len(FOOTER)
    decls = [text[a:b] for a, b in zip(starts, starts[1:] + [end])]
    if any(DECL.match(d).group(1) == TYPES for d in decls):
        raise Refused(f"a kernel module is named `{TYPES}`, which the split reserves")
    return text[:starts[0]], [(DECL.match(d).group(1), d) for d in decls]


def references(decls: list[tuple[str, str]]) -> list[set[int]]:
    """For each declaration, the other declarations it names."""
    owner = {}
    for i, (_, text) in enumerate(decls):
        for name in NAME.findall(text):
            owner[name] = i
    out = []
    for i, (_, text) in enumerate(decls):
        found = set()
        for word in set(WORD.findall(text.split("-/", 1)[1])):
            parts = word.split(".")
            for k in range(len(parts), 0, -1):
                j = owner.get(".".join(parts[:k]))
                if j is not None:
                    if j != i:
                        found.add(j)
                    break
        out.append(found)
    return out


def last(text: str) -> str:
    """The last component of a discriminant enum's name: what its instance is named after."""
    return DISCRIMINANT.search(text).group(1).rsplit(".", 1)[-1]


def classify(decls: list[tuple[str, str]]) -> list[tuple[str, str]]:
    """Move every discriminant enum that names only other such enums to a
    types file: `Types` when another discriminant enum of the crate shares
    its last component, else its own module's (`<module>::types`). One that
    carries another module's type stays in its module."""
    refs = references(decls)
    enums = {i for i, (_, text) in enumerate(decls) if DISCRIMINANT.search(text)}
    chosen = set(enums)
    while True:
        keep = {i for i in chosen if refs[i] <= chosen}
        if keep == chosen:
            break
        chosen = keep
    uses: dict[str, int] = {}
    for i in enums:
        uses[last(decls[i][1])] = uses.get(last(decls[i][1]), 0) + 1

    def place(i: int, module: str) -> str:
        if i not in chosen:
            return module
        return TYPES if uses[last(decls[i][1])] > 1 else module + OWN
    return [(place(i, module), text) for i, (module, text) in enumerate(decls)]


def dependencies(decls: list[tuple[str, str]]) -> dict[str, set[str]]:
    """Module to the other modules its declarations name."""
    needs: dict[str, set[str]] = {module: set() for module, _ in decls}
    for (module, _), refs in zip(decls, references(decls)):
        needs[module] |= {decls[j][0] for j in refs} - {module}
    return needs


def groups(needs: dict[str, set[str]], order: list[str]) -> list[list[str]]:
    """Strongly connected groups of modules, dependencies first; ties keep file order."""
    index: dict[str, int] = {}
    low: dict[str, int] = {}
    stack: list[str] = []
    found: list[list[str]] = []

    def visit(v: str) -> None:
        index[v] = low[v] = len(index)
        stack.append(v)
        for w in sorted(needs[v], key=order.index):
            if w not in index:
                visit(w)
                low[v] = min(low[v], low[w])
            elif w in stack:
                low[v] = min(low[v], index[w])
        if low[v] == index[v]:
            group = []
            while True:
                w = stack.pop()
                group.append(w)
                if w == v:
                    break
            found.append(sorted(group, key=order.index))

    for v in order:
        if v not in index:
            visit(v)
    return found


def camel(group: list[str]) -> str:
    """A group's Lean module name under `Extracted.WritfoldCore`: the shared
    `Types`, a module's own `<Module>.Types`, or its modules' names."""
    if TYPES in group:
        return "Types"
    own = all(m.endswith(OWN) for m in group)
    words = "".join(part.capitalize() for module in group for part in module.removesuffix(OWN).split("_"))
    return words + ".Types" if own else words


def path_of(group: str) -> str:
    return f"WritfoldCore/{group.replace('.', '/')}.lean"


DISCRIMINANT = re.compile(r"^@\[discriminant \w+\]\s*\ninductive ([\w.]+)", re.M)
SCALAR = re.compile(r"^@\[discriminant (?P<ty>\w+)\]\s*\ninductive (?P<name>[\w.]+)", re.M)


def shared_names(decls: list[tuple[str, str]], name: dict[str, str], order: list[str]) -> dict[str, set[str]]:
    """Extra imports so that generated names stay unique: a module that
    reuses a discriminant's last component imports the previous module that
    used it (an edge to an earlier module, so no cycle). With every
    discriminant in `Types` this adds nothing; it is the safety net."""
    users: dict[str, list[str]] = {}
    for module, text in decls:
        for full in DISCRIMINANT.findall(text):
            group = name[module]
            seen = users.setdefault(full.rsplit(".", 1)[-1], [])
            if group not in seen:
                seen.append(group)
    extra: dict[str, set[str]] = {group: set() for group in order}
    for groups_ in users.values():
        ordered = sorted(groups_, key=order.index)
        for earlier, later in zip(ordered, ordered[1:]):
            extra[later].add(earlier)
    return extra


def split(text: str) -> dict[str, str]:
    """Relative path to contents of every file the split writes."""
    header, decls = parse(text)
    decls = classify(decls)
    order = list(dict.fromkeys(module for module, _ in decls))
    needs = dependencies(decls)
    found = groups(needs, order)
    name = {module: camel(group) for group in found for module in group}
    shared = shared_names(decls, name, [camel(g) for g in found])
    files = {}
    for group in found:
        deps = sorted(({name[d] for m in group for d in needs[m]} | shared[camel(group)]) - {camel(group)},
                      key=lambda n: [camel(g) for g in found].index(n))
        imports = IMPORT + "".join(f"public import Extracted.WritfoldCore.{d}\n" for d in deps)
        body = "".join(d for module, d in decls if module in group)
        files[path_of(camel(group))] = header.replace(IMPORT, imports) + body + FOOTER
    umbrella = ("-- THIS FILE WAS AUTOMATICALLY GENERATED BY proofs/split.py FROM AENEAS'S OUTPUT\n"
                "-- [writfold_core]: every module of the translation\nmodule\n"
                + "".join(f"public import Extracted.WritfoldCore.{camel(g)}\n" for g in found))
    files["WritfoldCore.lean"] = umbrella
    check(text, files, [camel(g) for g in found], name)
    return files


def instances(enums: list[str], taken: set[str]) -> dict[str, str]:
    """The instance name Lean gives each discriminant enum's (`@[discriminant
    isize] inductive gate.State` → `instDiscriminantStateIsize`), in order,
    given the names already in the environment: a repeat gets `_1`, `_2`, ...
    (Lean's `mkUnusedBaseName`)."""
    out = {}
    for text in enums:
        match = SCALAR.search(text)
        base = f"instDiscriminant{match.group('name').rsplit('.', 1)[-1]}{match.group('ty').capitalize()}"
        name, index = base, 1
        while name in taken:
            name, index = f"{base}_{index}", index + 1
        taken.add(name)
        out[match.group("name")] = name
    return out


def split_instances(files: dict[str, str], order: list[str]) -> dict[str, str]:
    """The instance names of the split: each file sees the names of what it
    imports, directly or not, and its own earlier ones."""
    seen: dict[str, set[str]] = {}
    out: dict[str, str] = {}
    for group in order:
        text = files[path_of(group)]
        visible: set[str] = set()
        todo = re.findall(r"^public import Extracted\.WritfoldCore\.([\w.]+)$", text, re.M)
        done: set[str] = set()
        while todo:
            imported = todo.pop()
            if imported in done:
                continue
            done.add(imported)
            visible |= seen.get(imported, set())
            todo += re.findall(r"^public import Extracted\.WritfoldCore\.([\w.]+)$", files[path_of(imported)], re.M)
        own = instances(enum_texts(text), set(visible))
        seen[group] = set(own.values())
        out.update(own)
    return out


def enum_texts(text: str) -> list[str]:
    return [m.group(0) for m in SCALAR.finditer(text)]


def check(text: str, files: dict[str, str], order: list[str], name: dict[str, str]) -> None:
    """Obligation 1: the same declarations, byte for byte, in a valid order."""
    header, decls = parse(text)
    decls = classify(decls)
    group_of = {d: name[m] for m, d in decls}
    seen: list[tuple[str, str]] = []
    for position, group in enumerate(order):
        own_header, own = parse(files[path_of(group)])
        imported = re.findall(r"^public import Extracted\.WritfoldCore\.([\w.]+)$", own_header, re.M)
        if set(imported) & set(order[position:]):
            raise Refused(f"{group} imports itself or a module written after it")
        if re.sub(r"public import Extracted\.WritfoldCore\.[\w.]+\n", "", own_header) != header:
            raise Refused(f"{group} has a header other than Aeneas's")
        if any(group_of.get(d) != group for _, d in own):
            raise Refused(f"{group} holds another module's declaration")
        if [d for _, d in own] != [d for m, d in decls if name[m] == group]:
            raise Refused(f"{group} does not keep its declarations, in Aeneas's order")
        seen.extend(own)
    if sorted(d for _, d in seen) != sorted(d for _, d in decls):
        raise Refused("the split does not keep every declaration byte for byte")
    # The instance names (#362): Lean names each discriminant enum's instance
    # after its last component, so a split that let two such enums see each
    # other in another order than Aeneas's would rename one.
    single = instances(enum_texts(text), set())
    split_ = split_instances(files, order)
    if single != split_:
        moved = sorted(f"{e}: {single.get(e)} in the single file, {split_.get(e)} split"
                       for e in set(single) | set(split_) if single.get(e) != split_.get(e))
        raise Refused(f"the split renames discriminant instances: {moved}")


def write(directory: Path) -> None:
    source = directory / "WritfoldCore.lean"
    files = split(source.read_text())
    # `split` has checked that every declaration was kept, byte for byte, so
    # Aeneas's single file goes (its path is reused by the module importing
    # the split ones): tauten (0.2.1 and later, tauten#79) follows a claim's
    # reach across every file under proofs/Extracted/ (#101).
    source.unlink()
    (directory / "WritfoldCore").mkdir(exist_ok=False)
    for path, content in files.items():
        (directory / path).parent.mkdir(parents=True, exist_ok=True)
        (directory / path).write_text(content)
    print(f"split: {len(files) - 1} modules")


SAMPLE = """-- THIS FILE WAS AUTOMATICALLY GENERATED BY AENEAS
module
public import Aeneas
@[expose] public section
namespace writfold_core

/-- [writfold_core::b::B]
    Visibility: public -/
inductive b.B where
| X : b.B

/-- [writfold_core::a::f]
    Visibility: public -/
def a.f (x : b.B) : Result Bool := ok true

/-- [writfold_core::b::g]
    Visibility: public -/
@[reducible] def b.g (x : b.B) : Result Bool := a.f x

/-- [writfold_core::c::h]
    Visibility: public -/
def c.h : Result Bool := ok false

end writfold_core
"""


def self_test() -> None:
    files = split(SAMPLE)
    assert sorted(files) == ["WritfoldCore.lean", "WritfoldCore/BA.lean", "WritfoldCore/C.lean"], sorted(files)
    ab = files["WritfoldCore/BA.lean"]
    assert ab.index("inductive b.B") < ab.index("def a.f") < ab.index("def b.g"), ab
    assert "public import Extracted" not in files["WritfoldCore/C.lean"]
    acyclic = SAMPLE.replace("a.f x", "ok true")
    files = split(acyclic)
    assert sorted(files) == ["WritfoldCore.lean", "WritfoldCore/A.lean",
                             "WritfoldCore/B.lean", "WritfoldCore/C.lean"], sorted(files)
    assert "public import Extracted.WritfoldCore.B\n" in files["WritfoldCore/A.lean"]
    umbrella = files["WritfoldCore.lean"]
    assert umbrella.index(".B\n") < umbrella.index(".A\n") < umbrella.index(".C\n"), umbrella
    for bad in (SAMPLE.replace(FOOTER, ""), SAMPLE.replace(IMPORT, IMPORT * 2), "module\n"):
        try:
            split(bad)
        except Refused:
            continue
        raise AssertionError("a malformed translation was accepted")
    twins = SAMPLE.replace("a.f x", "ok true").replace(
        "/-- [writfold_core::c::h]", "/-- [writfold_core::c::B]\n    Visibility: public -/\n"
        "@[discriminant isize]\ninductive c.B where\n| Y : c.B\n\n/-- [writfold_core::c::h]").replace(
        "inductive b.B where", "@[discriminant isize]\ninductive b.B where")
    files = split(twins)
    types = files["WritfoldCore/Types.lean"]
    assert types.index("inductive b.B") < types.index("inductive c.B"), types
    assert all("@[discriminant" not in v for k, v in files.items() if k != "WritfoldCore/Types.lean")
    assert "public import Extracted.WritfoldCore.Types\n" in files["WritfoldCore/B.lean"]
    try:
        split(SAMPLE.replace("writfold_core::c::h", "writfold_core::types::h"))
        raise AssertionError("a kernel module named types was accepted")
    except Refused:
        pass
    # An enum no other enum shares a last component with goes to its own
    # module's types file (#362), and the modules no longer meet in `Types`.
    own = SAMPLE.replace("inductive b.B where", "@[discriminant isize]\ninductive b.B where")
    files = split(own)
    assert sorted(files) == ["WritfoldCore.lean", "WritfoldCore/A.lean", "WritfoldCore/B.lean",
                             "WritfoldCore/B/Types.lean", "WritfoldCore/C.lean"], sorted(files)
    assert "inductive b.B" in files["WritfoldCore/B/Types.lean"]
    assert "public import Extracted.WritfoldCore.B.Types\n" in files["WritfoldCore/A.lean"]
    # A new kernel module with a fresh enum and a function, wherever Aeneas
    # puts it, adds its files and changes none but the umbrella.
    fresh = own.replace("/-- [writfold_core::a::f]",
                        "/-- [writfold_core::d::D]\n    Visibility: public -/\n@[discriminant isize]\n"
                        "inductive d.D where\n| Z : d.D\n\n/-- [writfold_core::d::k]\n    Visibility: public -/\n"
                        "def d.k (x : d.D) : Result Bool := ok true\n\n/-- [writfold_core::a::f]")
    grown = split(fresh)
    assert sorted(set(grown) - set(files)) == ["WritfoldCore/D.lean", "WritfoldCore/D/Types.lean"], sorted(grown)
    assert all(grown[k] == v for k, v in files.items() if k != "WritfoldCore.lean")
    # Two enums named alike, one of which carries another type and so stays
    # in its module, whose functions need `Types`: the split would let it see
    # the other first, against Aeneas's order, so it is refused by name.
    clash = SAMPLE.replace("a.f x", "ok true").replace(
        "/-- [writfold_core::b::B]", "/-- [writfold_core::c::Cur]\n    Visibility: public -/\n"
        "inductive c.Cur where\n| W : c.Cur\n\n/-- [writfold_core::c::B]\n    Visibility: public -/\n"
        "@[discriminant isize]\ninductive c.B where\n| Y : c.Cur → c.B\n\n/-- [writfold_core::b::B]").replace(
        "inductive b.B where", "@[discriminant isize]\ninductive b.B where").replace(
        "def c.h : Result Bool := ok false", "def c.h (x : b.B) : Result Bool := ok false")
    try:
        split(clash)
        raise AssertionError("a split that renames an instance was accepted")
    except Refused as refusal:
        assert "renames discriminant instances" in str(refusal) and "c.B" in str(refusal), refusal
    assert instances(enum_texts(twins), set()) == {"b.B": "instDiscriminantBIsize", "c.B": "instDiscriminantBIsize_1"}
    owner = {"b.B": "BA", "a.f": "BA", "c.h": "C"}
    assert named("theorem t : writfold_core.c.h = ok false ∧ a.f x = y", owner) == ["BA", "C"]
    assert named("theorem t : b.B.X = b.B.X", owner) == ["BA"]
    print("split: self-test ok")


def named(text: str, owner: dict[str, str]) -> list[str]:
    """The split modules whose declarations a theorem file names, sorted."""
    found = set()
    for word in set(WORD.findall(text)):
        parts = word.removeprefix("writfold_core.").split(".")
        for k in range(len(parts), 0, -1):
            if ".".join(parts[:k]) in owner:
                found.add(owner[".".join(parts[:k])])
                break
    return sorted(found)


def narrow(extracted: Path, theorems: list[Path]) -> None:
    """Give each theorem file the split modules it names, in place of any
    `import Extracted.WritfoldCore…` it had. A file that names none and
    imported the translation imports Aeneas, which came with it."""
    owner = {}
    for module in sorted((extracted / "WritfoldCore").rglob("*.lean")):
        dotted = module.relative_to(extracted / "WritfoldCore").with_suffix("").as_posix().replace("/", ".")
        for name in NAME.findall(module.read_text()):
            owner[name] = dotted
    pattern = re.compile(r"^import Extracted\.WritfoldCore(?:\.[\w.]+)?\n", re.M)
    for path in theorems:
        text = path.read_text()
        modules = named(text, owner)
        had = pattern.search(text)
        if not modules and not had:
            continue
        lines = "".join(f"import Extracted.WritfoldCore.{m}\n" for m in modules)
        if had:
            lines = lines or "import Aeneas\n"
            text = text[:had.start()] + lines + pattern.sub("", text[had.start():])
        else:
            first = re.search(r"^import ", text, re.M)
            at = first.start() if first else 0
            text = text[:at] + lines + text[at:]
        path.write_text(text)
        print(f"split: {path.name} imports {len(modules)} module(s)")


def main(argv: list[str]) -> int:
    try:
        if argv == ["--self-test"]:
            self_test()
        elif argv[:1] == ["--imports"] and len(argv) > 2:
            narrow(Path(argv[1]), [Path(a) for a in argv[2:]])
        elif len(argv) == 1:
            write(Path(argv[0]))
        else:
            print(__doc__, file=sys.stderr)
            return 2
    except Refused as refusal:
        print(f"split: FAIL: {refusal}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
