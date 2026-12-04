"""Shrinking a differing case to a reproducer: remove one thing at a time
(an asset, a link, a declaration, a key, an alias, an atom) while the same
check still differs, and keep the smallest case."""

import copy
import json
import re
from pathlib import Path

VERDICT = re.compile(r"writfold (?:lists )?(\S+?),? (?:the model|Calculus\.\S+) (?:reads )?(\S+)")


def signature(diff: tuple[str, str]) -> str:
    """What a difference is, without the records it is about: its check and
    the two judgments (or, for a failure, that it failed)."""
    check, text = diff
    if "failed" in text:
        return f"{check} failed"
    m = VERDICT.search(text)
    if m:
        return f"{check} writfold {m.group(1)} / model {m.group(2)}"
    return f"{check} " + re.sub(r"[\w-]*\d[\w:-]*|'[^']*'|\[[^]]*\]", "#", text.split(": ", 1)[-1])[:80]


def drop_link(case: dict, j: int) -> None:
    del case["links"][j]
    if case.get("order"):
        perm = [p - (p > j) for p in case["order"]["link_perm"] if p != j]
        case["order"]["link_perm"] = perm


def drop_asset(case: dict, j: int) -> None:
    del case["assets"][j]
    if case.get("asset_files"):
        del case["asset_files"][j]
    if case.get("order"):
        del case["order"]["asset_files"][j]


def edits(case: dict, check: str):
    """Every one-step smaller case, most removing first."""
    def edit(fn):
        c = copy.deepcopy(case)
        fn(c)
        return c
    if len(case["atoms"]) > 1:
        for j in range(len(case["atoms"])):
            yield edit(lambda c, j=j: c["atoms"].pop(j))
    if case.get("proposal") and check != "link":
        yield edit(lambda c: c.update(proposal=None))
    if case.get("drift"):
        return
    for j in range(len(case["assets"])):
        if len(case["assets"]) > 1:
            yield edit(lambda c, j=j: drop_asset(c, j))
    for j in range(len(case["links"])):
        yield edit(lambda c, j=j: drop_link(c, j))
    for j in range(len(case.get("extra", []))):
        yield edit(lambda c, j=j: c["extra"].pop(j))
    for group in ("relations", "kinds", "lifecycles"):
        for j in range(len(case["vocab"][group])):
            yield edit(lambda c, g=group, j=j: c["vocab"][g].pop(j))
    for j, a in enumerate(case["assets"]):
        for key in [k for k in a if k != "id"]:
            yield edit(lambda c, j=j, key=key: c["assets"][j].pop(key))
        for n in range(len(a.get("aliases", []) if isinstance(a.get("aliases"), list) else [])):
            yield edit(lambda c, j=j, n=n: c["assets"][j]["aliases"].pop(n))
    for j, k in enumerate(case["vocab"]["kinds"]):
        for n in range(len(k["required"])):
            yield edit(lambda c, j=j, n=n: c["vocab"]["kinds"][j]["required"].pop(n))
        for n in range(len(k["fields"])):
            yield edit(lambda c, j=j, n=n: c["vocab"]["kinds"][j]["fields"].pop(n))
        for key in ("parent", "lifecycle"):
            if k[key]:
                yield edit(lambda c, j=j, key=key: c["vocab"]["kinds"][j].update({key: None}))
    for j, x in enumerate(case["vocab"]["relations"]):
        for key in ("src", "dst", "each", "lifecycle"):
            if x[key]:
                yield edit(lambda c, j=j, key=key: c["vocab"]["relations"][j].update({key: None}))
    for j, link in enumerate(case["links"]):
        if "status" in link.get("body", {}):
            yield edit(lambda c, j=j: c["links"][j]["body"].pop("status"))


def shrink(case: dict, sig: str, judge, log=print) -> tuple[dict, list[tuple[str, str]]]:
    """The smallest case found that still shows a difference of signature
    `sig`. `judge` takes a list of cases and returns each one's differences."""
    check = sig.split(" ")[0]
    best = case
    best_diffs = [d for d in judge([case])[0] if signature(d) == sig]
    if not best_diffs:
        return case, []
    while True:
        tries = list(edits(best, check))
        if not tries:
            break
        found = None
        for cand, diffs in zip(tries, judge(tries)):
            mine = [d for d in diffs if signature(d) == sig]
            if mine:
                found = (cand, mine)
                break
        if not found:
            break
        best, best_diffs = found
        log(f"  shrink {sig}: {len(best['assets'])} assets, {len(best['links'])} links, "
            f"{len(best['atoms'])} atoms")
    return best, best_diffs


def shown(path: Path, root: Path) -> Path:
    return path.relative_to(root) if path.is_relative_to(root) else path


def write(root: Path, dest: Path, name: str, case: dict, diffs: list[tuple[str, str]],
          head: str) -> Path:
    where = dest / name
    where.mkdir(parents=True, exist_ok=True)
    (where / "case.json").write_text(json.dumps(case, indent=1, sort_keys=True) + "\n")
    lines = [head, f"scripts/instance-replay show --case {shown(where, root)}/case.json",
             ""] + [f"{c}: {t}" for c, t in diffs]
    (where / "judgments.txt").write_text("\n".join(lines) + "\n")
    return where
