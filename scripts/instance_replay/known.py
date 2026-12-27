"""The differences already known, exactly: a run passes when it finds these
and no other, so a new one of a known shape fails like any new one (#1670)."""

import json
from pathlib import Path


def found(cases: list[dict], diffs: list[list[tuple[str, str]]]) -> dict[str, list[str]]:
    return {f"{c['family']} {c['seed']}": sorted(f"{check}: {text}" for check, text in d)
            for c, d in zip(cases, diffs) if d}


def write(path: Path, about: str, now: dict[str, list[str]]) -> None:
    body = {"about": about, "differences": dict(sorted(now.items()))}
    path.write_text(json.dumps(body, indent=1) + "\n")


def read(path: Path) -> dict[str, list[str]]:
    return json.loads(path.read_text())["differences"]


def moved(known: dict[str, list[str]], now: dict[str, list[str]],
          ran: set[str]) -> list[str]:
    """What is new and what is gone, over the KBs that ran."""
    out = []
    for key in sorted(ran):
        was, is_ = known.get(key, []), now.get(key, [])
        out += [f"new: {key}: {text}" for text in is_ if text not in was]
        out += [f"gone: {key}: {text}" for text in was if text not in is_]
        if was != is_ and sorted(set(was)) == sorted(set(is_)):
            out.append(f"count: {key}: {len(was)} recorded, {len(is_)} found")
    return out
