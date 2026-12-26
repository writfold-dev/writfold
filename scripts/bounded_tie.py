#!/usr/bin/env python3
"""What ties a model to its code (#1473): the functions it stands for, by
name, and a look at each one that changed.

A model in `bounded.toml` lists its functions as `code = ["file::name"]`
(`file::Type::name` for a method) and the tests that hold it to them as
`tests = ["file"]` or `["file::name"]`. `proofs/bounded.json` keeps, for
each function, the digest of its tokens at the last look. When the tokens
change, `scripts/bounded check` fails until someone has looked:

    scripts/bounded look KbRefresh --because "the recheck moved into the lock; the steps keep their order"

A look runs no tool. It records the function, both digests, the reason
and the day, so that a reviewer sees which change was judged and how. An
empty reason and one that repeats an earlier look's are refused. Comments
and formatting are no tokens and ask for nothing.

What a look does not see: a model that was wrong about its code from the
first day, a function that a named one calls, and a caller that changes
the order in which named functions run.
"""
from __future__ import annotations

import datetime
import hashlib
from pathlib import Path
import re
import tomllib

from bounded_checks import DECLARED, RECORD, Refused, read_record, write_record

TOKEN = re.compile(
    r"/\*.*?\*/|//[^\n]*"                       # comments, dropped
    r"|b?r(#*)\".*?\"\1"                        # raw strings
    r"|b?\"(?:\\.|[^\"\\])*\""                  # strings
    r"|b?'(?:\\.|[^'\\])'"                      # characters
    r"|[A-Za-z_0-9]+|\S", re.S)


def tokens(text: str) -> list[str]:
    """Rust as its tokens: no comment, no white space, and no comma that only
    a line break put before a closing bracket."""
    found = [m.group(0) for m in TOKEN.finditer(text)]
    found = [t for t in found if not t.startswith(("//", "/*"))]
    return [t for at, t in enumerate(found) if not (t == "," and at + 1 < len(found) and found[at + 1] in ")]}")]


def body(found: list[str], start: int) -> list[str]:
    """From the `fn` at `start` to the end of its body, or to its `;` when it has none."""
    depth, at = 0, start
    while at < len(found):
        word = found[at]
        if word == ";" and depth == 0:
            return found[start:at + 1]
        if word == "{":
            depth += 1
        elif word == "}":
            depth -= 1
            if depth == 0:
                return found[start:at + 1]
        at += 1
    return found[start:]


def function(text: str, name: str) -> list[str]:
    """The tokens of the one function of this name in a file; `Type::name` is a method of that type."""
    found = tokens(text)
    owner, _, plain = name.rpartition("::")
    places = [at for at in range(len(found) - 1) if found[at] == "fn" and found[at + 1] == plain]
    if owner:
        inside = []
        for at in range(len(found)):
            if found[at] in ("impl", "trait"):
                block = body(found, at)
                head = block[:block.index("{")] if "{" in block else block
                if owner in head:
                    inside += [p for p in places if at < p < at + len(block)]
        places = sorted(set(inside))
    if not places:
        raise Refused(f"no function {name}")
    if len(places) > 1:
        raise Refused(f"{len(places)} functions {name}: say which as Type::{plain}")
    return body(found, places[0])


def digest(found: list[str]) -> str:
    return "sha256:" + hashlib.sha256("\0".join(found).encode()).hexdigest()


def ties(root: Path) -> dict[str, dict]:
    """For each model, what `bounded.toml` says it stands for."""
    data = tomllib.loads((root / DECLARED).read_text())
    return {m["name"]: {"code": m.get("code"), "tests": m.get("tests", []), "none": m.get("no_code")}
            for m in data.get("model", [])}


def now(root: Path, model: str, tie: dict) -> tuple[dict[str, str], list[str]]:
    """Each named function's digest as the tree has it, and what could not be found."""
    digests, faults = {}, []
    for named in tie["code"] or []:
        file, _, name = named.partition("::")
        if not name or not (root / file).is_file():
            faults.append(f"{model}: {named} names no function of a file that is there (write it as file::name)")
            continue
        try:
            digests[named] = digest(function((root / file).read_text(), name))
        except Refused as refused:
            faults.append(f"{model}: {file} has {refused}. If it was renamed or split, name what took its place in "
                          f"`code` of {model} in {DECLARED}, and look")
    for named in tie["tests"]:
        file, _, name = named.partition("::")
        if not (root / file).is_file():
            faults.append(f"{model}: its test {file} is not there")
        elif name and not re.search(rf"\bfn\s+{re.escape(name)}\b", (root / file).read_text()):
            faults.append(f"{model}: {file} has no test {name}")
    return digests, faults


def looked(record: dict) -> dict[tuple[str, str], dict]:
    """The last look at each function of each model."""
    last = {}
    for look in record.get("looks", []):
        last[(look["model"], look["function"])] = look
    return last


def tie_faults(root: Path, record: dict) -> tuple[list[str], list[str]]:
    """A named function that changed since its last look or was never looked
    at; and, as notes, the models that name no code."""
    faults, without, none = [], [], []
    last = looked(record)
    for model, tie in sorted(ties(root).items()):
        if tie["code"] is None:
            (none if tie["none"] else without).append(model)
            if tie["none"] is not None and not tie["none"].strip():
                faults.append(f"{model}: `no_code` is empty; say why the model stands for no code")
            continue
        if tie["none"]:
            faults.append(f"{model}: names code and says `no_code`")
        if not tie["code"]:
            faults.append(f"{model}: `code` is empty; name its functions, or say `no_code = \"why\"`")
        if not tie["tests"]:
            faults.append(f"{model}: names code and no test that holds it to that code (`tests`)")
        digests, missing = now(root, model, tie)
        faults += missing
        ask = f'`scripts/bounded look {model} --because "what changed, and why the model still stands for it"`'
        for named, current in digests.items():
            look = last.get((model, named))
            if look is None:
                faults.append(f"{model}: {named} was never looked at: {ask}")
            elif look["after"] != current:
                faults.append(f"{model}: {named} changed since the look of {look['on']}. Read the change against "
                              f"spec/{model}.tla, change the model if its steps moved, then {ask}")
    notes = []
    if without:
        notes.append(f"{len(without)} models name no code yet, so a change of their code asks nobody: {', '.join(without)}")
    if none:
        notes.append(f"{len(none)} models stand for no code, as declared: {', '.join(none)}")
    return faults, notes


def look(root: Path, model: str, because: str) -> int:
    """Record that the changed functions of a model were read against it, and why it still stands."""
    all_ties = ties(root)
    if model not in all_ties or all_ties[model]["code"] is None:
        raise Refused(f"{model} is no model that names code in {DECLARED}")
    reason = " ".join(because.split())
    if not reason:
        raise Refused("a look needs a reason: what changed, and why the model still stands for it")
    record = read_record(root)
    said = {" ".join(look["because"].lower().split()) for look in record.get("looks", [])}
    if reason.lower() in said:
        raise Refused("that reason is the reason of an earlier look; say what this change is")
    digests, missing = now(root, model, all_ties[model])
    if missing:
        raise Refused(missing[0])
    last, today, count = looked(record), datetime.date.today().isoformat(), 0
    for named, current in digests.items():
        before = last.get((model, named))
        if before and before["after"] == current:
            continue
        record.setdefault("looks", []).append({"model": model, "function": named, "on": today, "because": reason,
                                                "before": before["after"] if before else None, "after": current})
        print(f"bounded: looked at {named} for {model}")
        count += 1
    if not count:
        print(f"bounded: no function of {model} changed since its last look; nothing recorded")
        return 0
    write_record(root, record)
    print(f"bounded: {count} looks recorded in {RECORD}; commit it with the change")
    return 0


def check(root: Path) -> int:
    """The part of `scripts/bounded check` about the tie."""
    faults, notes = tie_faults(root, read_record(root))
    for line in faults + notes:
        print(f"bounded: {line}")
    return 1 if faults else 0


if __name__ == "__main__":
    # Run as a program it would do nothing and exit 0, which reads as a pass (#1141).
    raise SystemExit("scripts/bounded_tie.py is a module: run scripts/bounded")
