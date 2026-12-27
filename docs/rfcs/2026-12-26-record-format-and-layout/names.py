#!/usr/bin/env python3
"""The name of a relationship file as its triple, and back (a design draft).

    <type>__<from>__<to>.json

A part is any text that is not empty: a namespaced type, the ID of a
decision (`proposal/decision/x`), of a ticket (`HBR-101`), of an
investigation (`inv:2026/x`). It is written so that the name splits at `__`
in one way only, is one file name on every file system, and does not
change for the names there are today (lower-case letters, digits, `-`):

    a-z 0-9 -         as they are
    .                 as it is, except at the start of a part
    _                 as it is, except at an end of a part or beside another _
    every other byte  %XX: capitals (two IDs that differ by case are two
                      files also where case does not count), / : % and the rest

`python3 names.py` checks on generated parts that the triple of a written
name is the triple written, that two triples never share a name, also when
case is ignored, and that a name which is not the written form of its
triple is refused.
"""
import itertools
import random
import sys

PLAIN = set("abcdefghijklmnopqrstuvwxyz0123456789-")


def enc(part: str) -> str:
    raw = part.encode("utf-8")
    out = []
    for i, b in enumerate(raw):
        c = chr(b)
        edge = i == 0 or i == len(raw) - 1
        beside = (i > 0 and raw[i - 1] == 0x5F) or (i + 1 < len(raw) and raw[i + 1] == 0x5F)
        if c in PLAIN or (c == "." and i > 0) or (c == "_" and not edge and not beside):
            out.append(c)
        else:
            out.append(f"%{b:02X}")
    return "".join(out)


def dec(text: str):
    out, i = bytearray(), 0
    while i < len(text):
        if text[i] == "%":
            code = text[i + 1:i + 3]
            if len(code) != 2 or any(c not in "0123456789ABCDEF" for c in code):
                return None
            out.append(int(code, 16))
            i += 3
        else:
            out.append(ord(text[i]))
            i += 1
    try:
        return out.decode("utf-8")
    except UnicodeDecodeError:
        return None


def link_name(kind: str, src: str, dst: str) -> str:
    assert kind and src and dst
    return "__".join(enc(p) for p in (kind, src, dst)) + ".json"


def names(name: str):
    """The triple a name says, or None when it is not the written form of one."""
    if not name.endswith(".json") or not name.isascii():
        return None
    parts = name[:-5].split("__")
    if len(parts) != 3:
        return None
    triple = tuple(dec(p) for p in parts)
    if any(not p for p in triple):
        return None
    return triple if link_name(*triple) == name else None


def selftest() -> int:
    rng = random.Random(1727)
    alphabet = "ab_/%.-25feA:Bé "
    seen = {}
    small = ["".join(t) for k in (1, 2, 3) for t in itertools.product("a_/%.A", repeat=k)]
    triples = [(a, b, c) for a in small[:40] for b in small for c in small[:12]]
    for _ in range(200_000):
        triples.append(tuple("".join(rng.choice(alphabet) for _ in range(rng.randint(1, 7)))
                             for _ in range(3)))
    for t in triples:
        name = link_name(*t)
        assert names(name) == t, (t, name)
        assert "/" not in name and ":" not in name and not name.startswith("."), name
        assert name == name.lower() or "%" in name, name
        assert seen.setdefault(name.lower(), t) == t, (t, seen[name.lower()], name)
    assert len(seen) == len(set(triples))
    refused = ["a__b.json", "a__b__c__d.json", "a__b__c.txt", "a__%2f__c.json", "a__b_%5F__c.json",
               "a__b/c__d.json", "a____c.json", "_a__b__c.json", "a__b__c_.json", "a__%61__c.json",
               "A__b__c.json", "a__b:c__d.json", "a__%C3__c.json"]
    for name in refused:
        assert names(name) is None, name
    assert names("depends-on__api__db.json") == ("depends-on", "api", "db")
    assert link_name("infra/uses", "proposal/decision/keep_it", "a__b") == \
        "infra%2Fuses__proposal%2Fdecision%2Fkeep_it__a%5F%5Fb.json"
    assert link_name("concerns", "HBR-101", "inv:2026/x") == "concerns__%48%42%52-101__inv%3A2026%2Fx.json"
    print(f"NAMES ok: {len(seen)} triples, each with a name of its own that gives it back, "
          f"also when case is ignored; {len(refused)} names refused")
    return 0


if __name__ == "__main__":
    sys.exit(selftest())
