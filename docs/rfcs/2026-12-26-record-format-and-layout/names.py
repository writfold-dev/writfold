#!/usr/bin/env python3
"""The name of a relationship file as its triple, and back (a design draft).

    <type>__<from>__<to>.json

A part may hold `/` (a namespaced type, the ID of a decision) and `_`. It is
written so that the name splits at `__` in one way only:

    %  -> %25      /  -> %2F      a leading .  -> %2E
    _  -> %5F  where it stands at an end of the part or beside another _

`python3 names.py` checks on generated parts that the triple of a written
name is the triple written, that two triples never share a name, and that a
name which is not the written form of its triple is refused.
"""
import itertools
import random
import re
import sys

OK = re.compile(r"[a-z0-9_./%-]+\Z")


def enc(part: str) -> str:
    out = []
    for i, c in enumerate(part):
        edge = i == 0 or i == len(part) - 1
        beside = (i > 0 and part[i - 1] == "_") or (i + 1 < len(part) and part[i + 1] == "_")
        if c == "%":
            out.append("%25")
        elif c == "/":
            out.append("%2F")
        elif c == "." and i == 0:
            out.append("%2E")
        elif c == "_" and (edge or beside):
            out.append("%5F")
        else:
            out.append(c)
    return "".join(out)


def dec(text: str):
    out, i = [], 0
    while i < len(text):
        if text[i] == "%":
            code = text[i + 1:i + 3]
            if code not in ("25", "2F", "2E", "5F"):
                return None
            out.append({"25": "%", "2F": "/", "2E": ".", "5F": "_"}[code])
            i += 3
        else:
            out.append(text[i])
            i += 1
    return "".join(out)


def link_name(kind: str, src: str, dst: str) -> str:
    assert all(p and OK.match(p) for p in (kind, src, dst))
    return "__".join(enc(p) for p in (kind, src, dst)) + ".json"


def names(name: str):
    """The triple a name says, or None when it is not the written form of one."""
    if not name.endswith(".json"):
        return None
    parts = name[:-5].split("__")
    if len(parts) != 3:
        return None
    triple = tuple(dec(p) for p in parts)
    if any(not p or not OK.match(p) for p in triple):
        return None
    return triple if link_name(*triple) == name else None


def selftest() -> int:
    rng = random.Random(1727)
    alphabet = "ab_/%.-25fe"
    seen, n = {}, 0
    small = ["".join(t) for k in (1, 2, 3) for t in itertools.product("a_/%.", repeat=k)]
    triples = [(a, b, c) for a in small[:40] for b in small for c in small[:12]]
    for _ in range(200_000):
        triples.append(tuple("".join(rng.choice(alphabet) for _ in range(rng.randint(1, 7)))
                             for _ in range(3)))
    for t in triples:
        name = link_name(*t)
        assert names(name) == t, (t, name)
        assert "/" not in name and not name.startswith("."), name
        assert seen.setdefault(name, t) == t, (t, seen[name], name)
        n += 1
    refused = ["a__b.json", "a__b__c__d.json", "a__b__c.txt", "a__%2f__c.json", "a__b_%5F__c.json",
               "a__b/c__d.json", "a____c.json", "_a__b__c.json", "a__b__c_.json", "a__%41__c.json"]
    for name in refused:
        assert names(name) is None, name
    assert names("depends-on__api__db.json") == ("depends-on", "api", "db")
    assert link_name("infra/uses", "proposal/decision/keep_it", "a__b") == \
        "infra%2Fuses__proposal%2Fdecision%2Fkeep_it__a%5F%5Fb.json"
    assert len(seen) == len(set(triples))
    print(f"NAMES ok: {len(seen)} triples, each with a name of its own that gives it back; "
          f"{len(refused)} names refused")
    return 0


if __name__ == "__main__":
    sys.exit(selftest())
