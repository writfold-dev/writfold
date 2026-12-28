#!/usr/bin/env python3
"""Every translated function is linked to the calculus or declared out
with a reason (#206, #213, docs/rfcs/2026-11-27-calculus-in-lean.md).

The universe is every function of the translation (proofs/Extracted), loop
bodies and trait instances excluded. `laws/laws.toml` registers:

  [[word]]  type, core, abstraction, onto   a Rust word type and its core word
  [[local]] type, why                       a type with no core word
  [[link]]  function, implements, theorem, laws
  [[out]]   function, why                   a function the calculus is not about
  [[out]]   law, scope, why                 an audited law with no Rust link yet

There is no backlog since #213: `remainder` is always 0 on a passing run.
Refused: a function neither linked nor out, or both; a registered function
that no longer exists; an `[[out]]` without a reason; a link whose theorem
is not a required claim, is not stated over its function or does not name
its `implements` constant; a law that is not a calculus theorem naming
that constant; a function whose result is a registered word declared out;
an enum neither a word nor local; a word whose abstraction or `_onto`
theorem is missing; a `proofs/unlinked.txt` (the closed backlog).

Rule 8 (#269): a `[[word]]` with `life` names a `def Life.<name>` under
proofs/Calculus, and some `[[sort]]` row has the same `life`.

Rule 7 (#268): every `"writfold-<name>/<n>"` string literal under
`crates/` and every KB kind in `writfold-kb`'s layout is in exactly one
`[[sort]]` row: judged (`sort` names a constructor of `Calculus.Thing`)
or declared out (`out` with a `why`). A schema in a row that no source
holds is refused. It prints SORT_COVERAGE, in the quality gate only (the
proofs image holds `writfold-core` alone). It reads text files only:
tested, not proved.

    python3 laws/law_coverage.py [PROOFS_DIR]

The register is `laws.toml` in the `laws/` directory beside PROOFS_DIR (#361).
"""
from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

DEF = re.compile(r"^def\s+(?P<name>[\w.']+)", re.M)
INDUCTIVE = re.compile(r"^inductive\s+(?P<name>[\w.']+)\s+where", re.M)
NAMESPACE = re.compile(r"^namespace\s+(?P<name>\S+)", re.M)


def functions(extracted: Path) -> dict[str, str]:
    """Each translated function and the head of its result type, from every
    module's file (a Rust submodule's in a directory of its parent's, #402)."""
    out = {}
    for path in sorted((extracted / "WritfoldCore").rglob("*.lean")):
        if path.name == "Types.lean":
            continue
        text = path.read_text()
        for match in DEF.finditer(text):
            name = match.group("name")
            if ".Insts." in name or "_loop" in name or name.endswith(".body"):
                continue
            signature = text[match.end():text.find(":=", match.end())]
            result = re.findall(r"Result\s+\(?([\w.]+)", signature)
            out[name] = result[-1] if result else ""
    return out


def enums(extracted: Path) -> set[str]:
    return {m.group("name") for m in INDUCTIVE.finditer((extracted / "WritfoldCore" / "Types.lean").read_text())}


def statement_of(lines: list[str], index: int) -> str:
    """Keep named arguments such as `(σ := StoreSig κ ν)` in a statement."""
    text = "\n".join(lines[index:index + 40])
    for match in re.finditer(r"\(\s*\w+\s*:=|:=", text):
        if match.group() == ":=":
            return text[len("theorem "):match.start()]
    raise ValueError(f"no theorem body found: {lines[index]}")


def theorems(directory: Path) -> dict[str, str]:
    """Fully qualified theorem name to its statement (up to `:=`), from
    Lean sources, following nested `namespace`/`end`."""
    out = {}
    for path in sorted(directory.rglob("*.lean")):
        stack: list[str] = []
        lines = path.read_text().splitlines()
        for index, line in enumerate(lines):
            if match := NAMESPACE.match(line):
                stack.append(match.group("name"))
            elif line.startswith("end ") and stack:
                stack.pop()
            elif line.startswith("theorem "):
                name = line.split()[1]
                statement = statement_of(lines, index)[len(name):]
                out[".".join([*stack, name])] = statement
    return out


def required(audit: Path) -> set[str]:
    text = audit.read_text()
    start = text.index("def claims : List Name := [")
    return set(re.findall(r"``([\w.']+)", text[start:text.index("\n]", start)]))




def register_of(proofs: Path) -> Path:
    """The register of a proof tree: `laws/laws.toml` beside `proofs/` (#361)."""
    return proofs.parent / "laws" / "laws.toml"


def check(proofs: Path) -> tuple[list[str], str]:
    errors: list[str] = []
    extracted = proofs / "Extracted"
    universe = functions(extracted)
    types = enums(extracted)
    register = tomllib.loads(register_of(proofs).read_text())
    words = {w["type"]: w for w in register.get("word", [])}
    local = {t["type"] for t in register.get("local", [])}
    links = {l["function"]: l for l in register.get("link", [])}
    outs = {o["function"]: o for o in register.get("out", []) if "function" in o}
    if (proofs / "unlinked.txt").exists():
        errors.append("unlinked.txt: the backlog is closed (#213); link the function or declare it out")
    claims = required(proofs / "Audit.lean")
    stated = theorems(proofs / "Writfold")
    laws = theorems(proofs / "Calculus")
    conform_defs = "\n".join(p.read_text() for p in (proofs / "Writfold" / "Conform").glob("*.lean"))

    for name in sorted(universe):
        places = [k for k, s in (("linked", links), ("out", outs)) if name in s]
        if not places:
            errors.append(f"{name}: translated, but neither linked nor declared out")
        elif len(places) > 1:
            errors.append(f"{name}: in more than one of {places}")
    for name in sorted((set(links) | set(outs)) - set(universe)):
        errors.append(f"{name}: registered, but not a translated function")
    for name, link in sorted(links.items()):
        theorem, implements = link.get("theorem", ""), link.get("implements", "")
        if theorem not in claims:
            errors.append(f"{name}: link theorem {theorem} is not a required claim")
        statement = stated.get(theorem)
        if statement is None:
            errors.append(f"{name}: link theorem {theorem} not found under proofs/Writfold")
        else:
            if not re.search(rf"(^|[\s(]){re.escape(name)}(\s|$)", statement):
                errors.append(f"{name}: link theorem {theorem} is not stated over {name}")
            if implements not in statement:
                errors.append(f"{name}: link theorem {theorem} does not name {implements}")
        # A kernel that no program calls yet says so, with the issue that
        # decides it (#1692); `runs = true` is the default and is not written.
        if "runs" in link and link["runs"] is not False:
            errors.append(f"{name}: `runs` is written only as `runs = false`")
        if link.get("runs") is False and not isinstance(link.get("issue"), int):
            errors.append(f"{name}: `runs = false` needs the number of its issue")
        if "issue" in link and link.get("runs") is not False:
            errors.append(f"{name}: an `issue` belongs to a link with `runs = false`")
        short = implements.rsplit(".", 1)[-1]
        for law in link.get("laws", []):
            if law not in laws:
                errors.append(f"{name}: law {law} is not a theorem under proofs/Calculus")
            elif short not in laws[law]:
                errors.append(f"{name}: law {law} does not mention {implements}")
    # A law without a kernel (#1735) never counts as an exemption for a
    # translated function. Remove its row when the first link is made.
    linked = {law for link in links.values() for law in link.get("laws", [])}
    unlinked = set()
    for row in register.get("out", []):
        if ("function" in row) == ("law" in row):
            errors.append("[[out]] needs exactly one of function or law")
        elif "law" in row:
            law = row["law"]
            if law not in laws or law not in claims:
                errors.append(f"{law}: not a required calculus theorem")
            if law in linked or law in unlinked:
                errors.append(f"{law}: already linked or declared out")
            if not all(str(row.get(key, "")).strip() for key in ("scope", "why")):
                errors.append(f"{law}: an unlinked law needs a scope and a reason")
            unlinked.add(law)
    for name, out in sorted(outs.items()):
        if not str(out.get("why", "")).strip():
            errors.append(f"{name}: declared out without a reason")
        if universe.get(name) in words:
            errors.append(f"{name}: returns the word {universe[name]}, so it may not be declared out")
    for name in sorted(types):
        if name not in words and name not in local:
            errors.append(f"type {name}: neither a [[word]] nor a [[local]]")
    for name, word in sorted(words.items()):
        abstraction = word.get("abstraction", "")
        if not re.search(rf"^def {re.escape(abstraction)}\b", conform_defs, re.M):
            errors.append(f"word {name}: abstraction {abstraction} is not defined in proofs/Writfold/Conform")
        if f"Writfold.Core.Conform.{word.get('onto', '')}" not in stated:
            errors.append(f"word {name}: no onto theorem {word.get('onto')}")
    errors += lives_check(proofs, words, register)
    remainder = len(set(universe) - set(links) - set(outs))
    line = (f"LAW_COVERAGE judged={len(links)} declared_out={len(outs)} "
            f"remainder={remainder} of {len(universe)}")
    return errors, line


def lives_check(proofs: Path, words: dict, register: dict) -> list[str]:
    """Rule 8 (#269): a `[[word]]` with `life` names a lifecycle defined
    under proofs/Calculus (`def Life.<name>`), and a `[[sort]]` row
    carries that lifecycle."""
    calculus = "\n".join(p.read_text() for p in sorted((proofs / "Calculus").rglob("*.lean")))
    carried = {row.get("life") for row in register.get("sort", [])}
    errors = []
    for name, word in sorted(words.items()):
        life = word.get("life")
        if life is None:
            continue
        short = str(life).removeprefix("Calculus.")
        if not re.search(rf"^def {re.escape(short)}\b", calculus, re.M):
            errors.append(f"word {name}: life {life} is not defined under proofs/Calculus")
        if life not in carried:
            errors.append(f"word {name}: life {life} is carried by no [[sort]] row")
    return errors


DEFAULT_KEYS = ("key", "where", "open", "soak", "passes", "theorems")


def defaults_check(proofs: Path) -> tuple[list[str], str]:
    """Rule 9 (#394): every theorem whose name ends in `_unchanged` (an
    absent key changes nothing) is named by a `[[default]]` row, which says
    what passes while the key is absent, or set aside by a `[[default_out]]`
    row with a reason. A row's theorems exist, its keys are all written, and
    no key has two rows."""
    register = tomllib.loads(register_of(proofs).read_text())
    known = {**theorems(proofs / "Writfold"), **theorems(proofs / "Calculus")}
    rows, outs = register.get("default", []), register.get("default_out", [])
    errors: list[str] = []
    named: set[str] = set()
    keys: set[str] = set()
    for row in rows:
        key = row.get("key", "?")
        for field in DEFAULT_KEYS:
            if field not in row:
                errors.append(f"default {key}: no {field}")
        if key in keys:
            errors.append(f"default {key}: two rows")
        keys.add(key)
        if not row.get("open") and not row.get("soak"):
            errors.append(f"default {key}: neither open nor soak values")
        if not str(row.get("passes", "")).strip():
            errors.append(f"default {key}: no sentence in passes")
        for theorem in row.get("theorems", []):
            if theorem not in known:
                errors.append(f"default {key}: theorem {theorem} is not under proofs/Writfold or proofs/Calculus")
            named.add(theorem)
    set_aside: set[str] = set()
    for out in outs:
        theorem = out.get("theorem", "")
        if not str(out.get("why", "")).strip():
            errors.append(f"default_out {theorem}: no reason")
        if theorem not in known:
            errors.append(f"default_out {theorem}: not a theorem under proofs/Writfold or proofs/Calculus")
        if theorem in named:
            errors.append(f"default_out {theorem}: also named by a [[default]] row")
        set_aside.add(theorem)
    absent_key = sorted(n for n in known if n.rsplit(".", 1)[-1].endswith("_unchanged"))
    for name in absent_key:
        if name not in named and name not in set_aside:
            errors.append(f"{name}: an absent-key theorem in no [[default]] row and no [[default_out]] row")
    covered = len([n for n in absent_key if n in named])
    remainder = len([n for n in absent_key if n not in named and n not in set_aside])
    line = (f"DEFAULT_COVERAGE rows={len(rows)} judged={covered} declared_out={len(set_aside)} "
            f"remainder={remainder} of {len(absent_key)}")
    return errors, line


SCHEMA = re.compile(r'"(writfold-[a-z0-9-]+/[0-9]+)"')
KB_KIND = re.compile(r'\(Kind::\w+,\s*"([a-z-]+)"\)')
THING = re.compile(r"^inductive Thing where\n(?P<body>(?:  .*\n|\n)*)", re.M)


def sorts_check(proofs: Path, root: Path) -> tuple[list[str], str]:
    """Rule 7: the schema names and KB kinds against the `[[sort]]` rows."""
    errors: list[str] = []
    found: set[str] = set()
    sources = (path for tree in ("apps", "crates", "tools") for path in (root / tree).rglob("*.rs"))
    for path in sorted(sources):
        if "target" in path.parts:
            continue
        text = path.read_text()
        found |= set(SCHEMA.findall(text))
        if path.name == "layout.rs":
            found |= set(KB_KIND.findall(text))
    entity = proofs / "Calculus" / "Entity.lean"
    match = THING.search(entity.read_text()) if entity.is_file() else None
    constructors = set(re.findall(r"^  \| (\w+(?: \| \w+)*)", match.group("body"), re.M)) if match else set()
    constructors = {c for group in constructors for c in group.split(" | ")}
    if not constructors:
        errors.append("Calculus/Entity.lean: no inductive Thing")
    rows = tomllib.loads(register_of(proofs).read_text()).get("sort", [])
    placed: dict[str, int] = {}
    judged = declared = 0
    for row in rows:
        names = row.get("schema", []) if "sort" in row else row.get("out", [])
        if "sort" in row:
            sort = str(row["sort"])
            if not sort.startswith("Calculus.Thing.") or sort.removeprefix("Calculus.Thing.") not in constructors:
                errors.append(f"sort row {sort}: not a constructor of Calculus.Thing")
            judged += len(names)
        elif not str(row.get("why", "")).strip():
            errors.append(f"sort row {names}: declared out without a reason")
        else:
            declared += len(names)
        for name in names:
            placed[name] = placed.get(name, 0) + 1
            if name not in found:
                errors.append(f"sort row: {name} is held by no source under apps/, crates/ or tools/")
    for name in sorted(found):
        if placed.get(name, 0) == 0:
            errors.append(f"{name}: a schema or KB kind in no [[sort]] row")
        elif placed[name] > 1:
            errors.append(f"{name}: in more than one [[sort]] row")
    remainder = len([n for n in found if n not in placed])
    line = f"SORT_COVERAGE judged={judged} declared_out={declared} remainder={remainder} of {len(found)}"
    return errors, line


def main() -> int:
    proofs = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "proofs"
    errors, line = check(proofs)
    default_errors, default_line = defaults_check(proofs)
    errors += default_errors
    crates = proofs.parent / "crates"
    # The proofs image holds crates/writfold-core only; rule 7 runs where the
    # whole tree is, in the quality gate.
    whole = (crates / "writfold-kb" / "src" / "layout.rs").is_file()
    sort_errors, sort_line = sorts_check(proofs, proofs.parent) if whole else ([], "")
    for error in errors + sort_errors:
        print(f"law_coverage: {error}")
    print(line)
    print(default_line)
    if sort_line:
        print(sort_line)
    return 1 if errors or sort_errors else 0


if __name__ == "__main__":
    sys.exit(main())
