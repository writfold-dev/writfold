"""What a passing run of a model never reached (#1530), from TLC's coverage.

A configuration that must end with no error says something only of the part
of its model that it reaches. `scripts/bounded run` asks TLC for its coverage
and records these lists beside the result:

    actions    the actions the configuration's next-state relation names
    idle       those of them that generated no state, and those TLC made no
               instance of and printed no row for (an action of each
               operator, in a configuration that has no operator)
    unreached  the parts of the other actions that were never evaluated,
               each as `Action: the text of the expression`
    shown      the implications its invariants read, of whose consequent a
               part was evaluated under an invariant: the premise held once
    unshown    those of whose consequent none was: the premise held always
               or never, and TLC's numbers do not tell which; each as
               `Definition: the text of the implication`

`bounded.toml` says of each why it may be so:

    [model.idle]       a configuration, the actions it never takes, because
    [model.unreached]  a reason, and the parts NO passing configuration evaluates
    [model.premise]    an implication no passing configuration shows, and how
                       its premise is shown otherwise, or "no probe yet"

`check` (bounded_checks.py calls nothing here; bounded_run.py does) fails for
one that is recorded and not declared, and for one that is declared and no
longer so. It starts no tool.

What this cannot see is in docs/guide/assurance.md: TLC prints a part of an
expression only where its count differs from the whole, a part is counted
once however it was reached, and no count of parts finds a combination of
events that no run had. The actions are read from the module's text: a
definition that changes a variable itself and is no list of disjuncts is taken
as one action, so actions named only inside such a definition are not told
apart from it.
"""
from __future__ import annotations

import re
import tomllib
from pathlib import Path

from bounded_checks import DECLARED, NO_ERROR, RECORD, Refused, Run, declared, read_record

FIELDS = ("actions", "idle", "unreached", "shown", "unshown")
BLOCK = "The coverage statistics at"
HEAD = re.compile(r"^<(\w+) line (\d+), col (\d+) to line (\d+), col (\d+) of module (\w+)(?: \(([\d ]+)\))?>(?:: (\d+):(\d+))?$")
PART = re.compile(r"^\s+(\|*)line (\d+), col (\d+) to line (\d+), col (\d+) of module (\w+): (\d+)(?::\d+)?$")
DEFINED = re.compile(r"^([A-Za-z_][A-Za-z0-9_]*)(\([^)]*\))?\s*==", re.M)
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
FORMULA = re.compile(r"^[ \t]*SPECIFICATION[ \t]+(\w+)", re.M)
NEXT = re.compile(r"^[ \t]*NEXT[ \t]+(\w+)", re.M)
BOX = re.compile(r"\[\]\s*\[\s*(\w+)\s*\]_")
WIDTH = 110
OWED = "why it cannot be reached, or that it is not covered"
OWED_IDLE = "why this configuration cannot take them"
NO_PROBE = "no probe yet"


class Unread(Exception):
    """A run's coverage cannot be read; the message is what the run is recorded to say."""


def wants(run: Run) -> bool:
    """A run whose coverage is taken: a model's configuration that must pass."""
    return run.tool == "tlc" and run.expect == NO_ERROR


def source(lines: list[str], span: tuple[int, int, int, int]) -> str:
    """The text of the module from line a, column b to line c, column d."""
    a, b, c, d = span
    if a < 1 or c > len(lines):
        return f"line {a}, column {b}"
    if a == c:
        return lines[a - 1][b - 1:d]
    return "\n".join([lines[a - 1][b - 1:]] + lines[a:c - 1] + [lines[c - 1][:d]])


def short(text: str) -> str:
    one = " ".join(text.split())
    return one if len(one) <= WIDTH else one[:WIDTH - 3] + "..."


def arrow(text: str) -> int:
    """Where the first `=>` outside every bracket stands, or -1."""
    depth = 0
    for at, sign in enumerate(text):
        if sign in "([{" or text.startswith("<<", at):
            depth += 1
        elif sign in ")]}" or text.startswith(">>", at):
            depth -= 1
        elif depth == 0 and text.startswith("=>", at) and not text.startswith("<=>", at - 1):
            return at
    return -1


def blanked(text: str) -> str:
    """The module with every comment turned to spaces, so that a place in it is a place in the module."""
    def spaces(found: re.Match) -> str:
        return re.sub(r"[^\n]", " ", found.group(0))
    return re.sub(r"\\\*[^\n]*", spaces, re.sub(r"\(\*.*?\*\)", spaces, text, flags=re.S))


def premises(text: str, names: list[str]) -> dict[tuple[int, int], str]:
    """Where each `=>` stands that one of these definitions reads, itself or through
    an operator it names, with the name of the definition it stands in."""
    plain = blanked(text)
    found = list(DEFINED.finditer(plain))
    bodies = {one.group(1): (one.end(), found[at + 1].start() if at + 1 < len(found) else len(plain))
              for at, one in enumerate(found)}
    seen: set[str] = set()
    todo = list(names)
    places: dict[tuple[int, int], str] = {}
    while todo:
        one = todo.pop()
        if one in seen or one not in bodies:
            continue
        seen.add(one)
        start, end = bodies[one]
        for arrow_at in re.finditer(r"(?<!<)=>", plain[start:end]):
            at = start + arrow_at.start()
            places[(plain.count("\n", 0, at) + 1, at - plain.rfind("\n", 0, at))] = one
        todo += WORD.findall(plain[start:end])
    return places


def definitions(module: str) -> dict[str, str]:
    """Each definition that starts a line of the module, with its text, comments left out."""
    plain = blanked(module)
    found = list(DEFINED.finditer(plain))
    return {one.group(1): plain[one.end():found[at + 1].start() if at + 1 < len(found) else len(plain)]
            for at, one in enumerate(found)}


def named(module: str, config: str) -> list[str] | None:
    """The actions the configuration's next-state relation names, or None when the relation is not found.

    The relation is `NEXT`'s, or the `[][Next]_vars` of the formula `SPECIFICATION` names, itself or in a
    definition it names. From there every definition is followed that is a list of disjuncts or changes no
    variable itself; one that changes a variable itself is an action.
    """
    texts = definitions(module)
    top = (NEXT.findall(config) or [None])[-1]
    todo, seen = FORMULA.findall(config), set()
    while todo and top is None:
        one = todo.pop(0)
        if one not in seen and one in texts:
            seen.add(one)
            box = BOX.search(texts[one])
            top = box.group(1) if box else None
            todo += WORD.findall(texts[one])
    if top not in texts:
        return None
    out, seen, todo = set(), set(), [top]
    while todo:
        one = todo.pop()
        if one in seen:
            continue
        seen.add(one)
        text = texts[one]
        if ("'" in text or "UNCHANGED" in text) and not text.lstrip().startswith("\\/"):
            out.add(one)
        else:
            todo += [word for word in WORD.findall(text) if word in texts]
    return sorted(out)


def trees(output: str) -> tuple[dict[str, int], dict[str, list], dict[str, list], list] | None:
    """The last coverage TLC printed: what each action generated, the rows under each action and each
    invariant, and of each action's row its name, its module and the place of its text where TLC gives one."""
    if BLOCK not in output:
        return None
    generated: dict[str, int] = {}
    actions: dict[str, list] = {}
    invariants: dict[str, list] = {}
    places: list = []
    rows: list | None = None
    for line in output.rsplit(BLOCK, 1)[1].splitlines():
        head = HEAD.match(line)
        if head:
            name = head.group(1)
            if head.group(9) is None:
                rows = invariants.setdefault(name, [])
            else:
                generated[name] = generated.get(name, 0) + int(head.group(9))
                rows = actions.setdefault(name, [])
                span = tuple(int(n) for n in (head.group(7) or "").split())
                places.append((name, head.group(6), span if len(span) == 4 else None))
            rows.append(None)  # a new tree under the same name
            continue
        part = PART.match(line)
        if part and rows is not None:
            span = tuple(int(part.group(at)) for at in (2, 3, 4, 5))
            rows.append((len(part.group(1)), part.group(6), span, int(part.group(7))))
    return generated, actions, invariants, places


def below(rows: list, at: int) -> list:
    """The rows under the row at `at`."""
    depth, under = rows[at][0], []
    for row in rows[at + 1:]:
        if row is None or row[0] <= depth:
            break
        under.append(row)
    return under


JOINS = re.compile(r"=>|\\/|:|\b(?:IF|THEN|ELSE|CASE|LET|IN)\b")


def conjuncts(text: str) -> list[str]:
    """What a conjunction joins: `a /\\ b /\\ c` gives a, b and c. Text that joins anything else outside its brackets gives nothing."""
    depth, at, last, found = 0, 0, 0, []
    while at < len(text):
        if text[at] in "([{" or text.startswith("<<", at):
            depth += 1
        elif text[at] in ")]}" or text.startswith(">>", at):
            depth -= 1
        elif depth == 0 and text.startswith("/\\", at):
            found.append(text[last:at])
            last = at + 2
        at += 2 if text.startswith(("<<", ">>", "/\\"), at) else 1
    found.append(text[last:])
    outside = re.sub(r"\([^()]*\)|\[[^\[\]]*\]|\{[^{}]*\}|<<.*?>>", "", text)
    for _ in range(8):
        outside = re.sub(r"\([^()]*\)|\[[^\[\]]*\]|\{[^{}]*\}", "", outside)
    parts = [part.strip() for part in found if part.strip()]
    return parts if len(parts) > 1 and not JOINS.search(outside) else []


def dark_parts(rows: list, text_of) -> set[str]:
    """The largest parts that were never evaluated, nor any part of them, wherever the same text stands under this action."""
    lit: set[str] = set()
    dark: set[str] = set()
    covered = None  # the depth of a dark row whose parts are being passed over
    for at, row in enumerate(rows):
        if row is None:
            covered = None
            continue
        depth, module, span, count = row
        if covered is not None and depth > covered:
            continue
        covered = None
        whole = text_of(module, span)
        name = short(whole)
        under = below(rows, at)
        # TLC counts an assignment under ENABLED as 0 while it evaluates its parts.
        if count == 0 and not any(one[3] for one in under):
            dark.add(name)
            covered = depth
        else:
            lit.add(name)
            # TLC prints a conjunction as one row where each of its parts was evaluated as often as it.
            if not under:
                lit.update(short(part) for part in conjuncts(" ".join(whole.split())))
    return dark - lit


def printed(rows: list, text_of, model: str) -> tuple[dict[tuple[int, int], str], set[tuple[int, int]], set[tuple[int, int]]]:
    """The implications of the model that TLC printed under an invariant: where the `=>` of each
    stands with its text, those of whose consequent a part was evaluated, and those TLC printed
    only a quantifier's row around, which is wider than the implication and no name for it."""
    texts: dict[tuple[int, int], str] = {}
    shown: set[tuple[int, int]] = set()
    around: set[tuple[int, int]] = set()
    for at, row in enumerate(rows):
        if row is None or row[1] != model:
            continue
        depth, module, span, _ = row
        whole = text_of(module, span)
        where = arrow(whole)
        if where < 0:
            continue
        under = below(rows, at)
        if whole.lstrip().startswith(("/\\", "\\/")) and under:
            continue  # a list: its items are rows of their own
        before = whole[:where].split("\n")
        place = (span[0] + len(before) - 1, (span[1] if len(before) == 1 else 1) + len(before[-1]))
        if re.match(r"\\[AE]\b", whole.lstrip()):
            around.add(place)
        else:
            texts[place] = short(whole)
        start = (place[0], place[1] + 2)
        if any(one[3] and one[1] == module and (one[2][0], one[2][1]) >= start
               and (one[2][2], one[2][3]) <= (span[2], span[3]) for one in under):
            shown.add(place)
    return texts, shown, around


def own_text(lines: list[str], line: int) -> str:
    """The item of a list, or the definition's text, that starts on this line of the module: up to the
    next line that is not indented deeper than it. It is the name of an implication of which TLC
    printed no row of its own. Where the implication is not the whole item (a quantifier before it
    on its line), this name is wider than the one TLC's own row gives it in another run, and both
    names are then listed: one implication asks for a word twice, it is never dropped."""
    first = re.sub(r"^(\s*)(?:[A-Za-z_][A-Za-z0-9_]*(?:\([^)]*\))?\s*==|/\\|\\/)?", lambda found: " " * len(found.group(0)), lines[line - 1])
    bullet = len(lines[line - 1]) - len(lines[line - 1].lstrip())
    taken = [first]
    for more in lines[line:]:
        if not more.strip() or len(more) - len(more.lstrip()) <= bullet:
            break
        taken.append(more)
    return short("\n".join(taken))


def read(output: str, modules: dict[str, str], model: str, config: str) -> dict | None:
    """The lists of a run that ended with no error, or None when TLC printed no coverage."""
    found = trees(output)
    if found is None:
        return None
    generated, actions, invariants, places = found
    lines = {name: text.splitlines() for name, text in modules.items()}
    all_actions = named(modules.get(model, ""), config)
    if all_actions is None:
        raise Unread("incomplete: the next-state relation of the configuration was not found in the model, "
                     "so an action TLC made no instance of cannot be told")

    def text_of(module: str, span: tuple) -> str:
        return source(lines[module], span) if module in lines else f"{module}, line {span[0]}, column {span[1]}"

    # A row is of the action it names. A row under another name (a part of `Next` that TLC could not
    # take apart) is of the actions its own text names.
    there = {name for name, _, _ in places}
    for name, module, span in places:
        if name not in all_actions and span and module in lines:
            there |= set(WORD.findall(source(lines[module], span)))
    idle = sorted({name for name, count in generated.items() if count == 0} | (set(all_actions) - there))
    unreached = sorted(f"{name}: {part}" for name, rows in actions.items() if name not in idle
                       for part in dark_parts(rows, text_of))
    texts: dict[tuple[int, int], str] = {}
    shown: set[tuple[int, int]] = set()
    around: set[tuple[int, int]] = set()
    for rows in invariants.values():
        more, held, wide = printed(rows, text_of, model)
        texts.update(more)
        shown |= held
        around |= wide
    names: dict[bool, set[str]] = {True: set(), False: set()}
    for place, definition in premises(modules.get(model, ""), list(invariants)).items():
        own = own_text(lines[model], place[0])
        names[place in shown].add(f"{definition}: {texts[place]}" if place in texts
                                  else f"{definition}: {own}" + ("" if place in around else " (TLC printed no part of it)"))
    return {"actions": all_actions, "idle": idle, "unreached": unreached,
            "shown": sorted(names[True]), "unshown": sorted(names[False] - names[True])}


def reasons(root: Path) -> dict[str, dict]:
    """What `bounded.toml` says of each model's idle actions, unreached parts and unshown premises."""
    data = tomllib.loads((root / DECLARED).read_text())
    out: dict[str, dict] = {}
    for model in data.get("model", []):
        name, passing = model["name"], set(model.get("pass", []))
        idle = model.get("idle", {})
        for config, said in idle.items():
            if config not in passing:
                raise Refused(f"{DECLARED}: idle of {name} names {config}, which is no configuration of it that must pass")
            if set(said) != {"actions", "because"} or not said["actions"]:
                raise Refused(f"{DECLARED}: idle of {config} takes `actions` and `because`")
        parts: dict[str, str] = {}
        for why, listed in model.get("unreached", {}).items():
            for part in listed:
                if part in parts:
                    raise Refused(f"{DECLARED}: {name} gives two reasons for the part {part}")
                parts[part] = why
        configs = set(passing) | set(model.get("violates", {}))
        for implication, how in model.get("premise", {}).items():
            for config in re.findall(rf"\b{re.escape(name)}(?:\.[A-Za-z0-9-]+)*\.cfg\b", str(how)):
                if config not in configs:
                    raise Refused(f"{DECLARED}: the premise of {implication} is said to be shown by {config}, which is no run of {name}")
        out[name] = {"idle": idle, "parts": parts, "premise": model.get("premise", {})}
    return out


def quoted(text: str) -> str:
    """As a TOML string."""
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def model_faults(name: str, passes: dict[str, dict], said: dict) -> list[str]:
    """What the record of a model's passing runs has that the declaration does not, and the other way."""
    faults = []
    for config, entry in sorted(passes.items()):
        mine = said["idle"].get(config, {"actions": [], "because": "x"})
        if not str(mine["because"]).strip() or str(mine["because"]).strip() == OWED_IDLE:
            faults.append(f"{config}: its idle actions have no reason")
        more = sorted(set(entry["idle"]) - set(mine["actions"]))
        if more:
            faults.append(f"{config} never takes {', '.join(more)}, and {DECLARED} does not say why. Under [model.idle] of {name}:\n"
                          f"  {quoted(config)} = {{ actions = [{', '.join(quoted(one) for one in sorted(entry['idle']))}], "
                          f"because = {quoted(OWED_IDLE)} }}}}")
        for action in sorted(set(mine["actions"]) - set(entry["idle"])):
            faults.append(f"{config} is declared never to take {action}, and it takes it: take it out of [model.idle]")
    dark: set[str] = set()
    for part in {part for entry in passes.values() for part in entry["unreached"]}:
        action = part.split(": ", 1)[0]
        takers = [entry for entry in passes.values() if action not in entry["idle"]]
        if takers and all(part in entry["unreached"] for entry in takers):
            dark.add(part)
    owed = sorted(dark - set(said["parts"]))
    if owed:
        faults.append(f"{name}: no configuration that must pass evaluates these parts, and {DECLARED} does not say why. "
                      f"Under [model.unreached] of {name}, each under its reason:\n  {quoted(OWED)} = [\n"
                      + "".join(f"    {quoted(part)},\n" for part in owed) + "  ]")
    for part in sorted(set(said["parts"]) - dark):
        faults.append(f"{name}: the part {part} has a reason, and a configuration that must pass evaluates it "
                      f"or the model has it no more: take it out of [model.unreached]")
    for why in sorted({why for why in said["parts"].values() if not why.strip() or why.strip() == OWED}):
        faults.append(f"{name}: parts are declared unreached with no reason of their own")
    flat = {one for entry in passes.values() for one in entry["unshown"]} - {one for entry in passes.values() for one in entry["shown"]}
    for implication in sorted(flat - set(said["premise"])):
        faults.append(f"{name}: no configuration that must pass shows the premise of this implication to hold at least once. "
                      f"Under [model.premise] of {name}, with the run that shows it, why it always holds, or {NO_PROBE!r}:\n"
                      f"  {quoted(implication)} = {quoted(NO_PROBE)}")
    for implication in sorted(set(said["premise"]) - flat):
        faults.append(f"{name}: the premise of {implication} is declared, and a configuration that must pass shows it "
                      f"or the model has it no more: take it out of [model.premise]")
    for implication, how in sorted(said["premise"].items()):
        if not str(how).strip():
            faults.append(f"{name}: the premise of {implication} has no word on how it is shown")
    return faults


def gathered(root: Path) -> tuple[dict[str, dict[str, dict]], list[str]]:
    """Per model the recorded coverage of its passing runs, and the runs recorded without it."""
    record = read_record(root)["runs"]
    models: dict[str, dict[str, dict]] = {}
    lacking = []
    for run in declared(root):
        if not wants(run):
            continue
        entry = record.get(run.key)
        passes = models.setdefault(run.more["model"], {})
        if entry is None:
            passes[run.name] = {}
        elif not all(field in entry for field in FIELDS):
            passes[run.name] = {}
            lacking.append(f"{run.key}: recorded without its coverage (#1530): `scripts/bounded run"
                           f"{' --slow' if run.slow else ''}` makes it again")
        else:
            passes[run.name] = entry
    return models, lacking


def check(root: Path) -> int:
    said = reasons(root)
    models, faults = gathered(root)
    counts = {"idle": 0, "parts": 0, "premise": 0}
    waiting = []
    for name, passes in sorted(models.items()):
        if not all(passes.values()):
            waiting.append(name)
            continue
        faults += model_faults(name, passes, said[name])
        counts["idle"] += sum(len(one["actions"]) for one in said[name]["idle"].values())
        counts["parts"] += len(said[name]["parts"])
        counts["premise"] += len(said[name]["premise"])
    for fault in faults:
        print(f"bounded: {fault}")
    if waiting:
        print(f"bounded: {len(waiting)} models have a passing run without a record of its coverage, "
              f"so what they never reach is not looked at: {', '.join(waiting)}")
    open_premises = sorted(f"{name}: {implication.split(': ', 1)[0]}" for name in models
                           for implication, how in said[name]["premise"].items() if NO_PROBE in str(how))
    if open_premises:
        print(f"bounded: {len(open_premises)} implications have a premise that no run shows to hold ({NO_PROBE}): "
              + ", ".join(open_premises))
    if faults:
        return 1
    print(f"bounded: what the passing runs never reach is declared: {counts['idle']} idle actions, "
          f"{counts['parts']} parts of actions, {counts['premise']} premises")
    return 0


def reach(root: Path, model: str) -> int:
    """Each action and each part of a model against each configuration that must pass."""
    models, _ = gathered(root)
    if model not in models:
        raise Refused(f"{DECLARED} declares no model {model}")
    passes = {config: entry for config, entry in sorted(models[model].items()) if entry}
    for config in sorted(set(models[model]) - set(passes)):
        print(f"bounded: {config} has no record of its coverage")
    if not passes:
        return 1
    said = reasons(root)[model]
    names = {config: config[len(model) + 1:-4] or "base" for config in passes}
    print(f"bounded: {model}: " + ", ".join(f"{at + 1} = {names[config]}" for at, config in enumerate(passes)))
    rows = {(action, "") for entry in passes.values() for action in entry["idle"]}
    rows |= {tuple(part.split(": ", 1)) for entry in passes.values() for part in entry["unreached"]}
    for action, part in sorted(rows):
        marks = []
        for entry in passes.values():
            if action in entry["idle"]:
                marks.append("idle")
            elif not part or f"{action}: {part}" in entry["unreached"]:
                marks.append("no" if part else "taken")
            else:
                marks.append("yes")
        why = said["parts"].get(f"{action}: {part}", "")
        print(f"  {' '.join(f'{mark:5}' for mark in marks)}  {action}{': ' + part if part else ''}{'   [' + why + ']' if why else ''}")
    for implication in sorted({one for entry in passes.values() for one in entry["unshown"]}):
        marks = ["flat" if implication in entry["unshown"] else "shown" if implication in entry["shown"] else "-"
                 for entry in passes.values()]
        how = said["premise"].get(implication, "")
        print(f"  {' '.join(f'{mark:5}' for mark in marks)}  premise of {implication}{'   [' + how + ']' if how else ''}")
    print(f"bounded: {RECORD} holds these lists; a line with no `taken`, `yes` or `shown` needs a word in {DECLARED}")
    return 0


if __name__ == "__main__":
    # Run as a program it would do nothing and exit 0, which reads as a pass (#1141).
    raise SystemExit("scripts/bounded_reach.py is a module: run scripts/bounded")
