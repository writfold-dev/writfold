#!/usr/bin/env python3
"""The name of a relationship file as its triple, and back (a design draft).

    <type>__<from>__<to>.json

A part is any text that is not empty: a namespaced type, the ID of a
service (`harbor-api`), of a ticket (`HBR-101`), of a decision
(`proposal/decision/x`), of an investigation (`inv:2026/x`). It is written
as it is, capitals too. `%XX` stands only for a byte that a path cannot
hold, and for an `_` that would make the name split in two ways:

    / \\ : * ? " < > |       no path holds them on every file system
    a control byte           the same
    a byte outside ASCII     a file system may rewrite it
    %                        it starts an escape
    _                        at an end of a part, or beside another _
    .                        as the first byte of the name

Two names that differ only in the case of a letter are one file where a
file system ignores case. That is ruled at the root, not in the name: two
IDs of one family that differ only in case are a defect. So the law on
distinct names is stated with case folded:

    the triple of a written name is the triple written;
    a name is read only if it is the written form of its triple;
    two names that are equal with case folded are of two triples that
    are equal with case folded.

`python3 names.py` checks the three on generated parts and that malformed
names are refused.
"""
import itertools
import random
import sys

ESCAPED = set('/\\:*?"<>|%')


def enc(part: str, first: bool = False) -> str:
    raw = part.encode("utf-8")
    out = []
    for i, b in enumerate(raw):
        c = chr(b)
        edge = i == 0 or i == len(raw) - 1
        beside = (i > 0 and raw[i - 1] == 0x5F) or (i + 1 < len(raw) and raw[i + 1] == 0x5F)
        if (b < 0x20 or b >= 0x7F or c in ESCAPED or (c == "_" and (edge or beside))
                or (c == "." and first and i == 0)):
            out.append(f"%{b:02X}")
        else:
            out.append(c)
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
    return "__".join((enc(kind, first=True), enc(src), enc(dst))) + ".json"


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


def folded(text: str) -> str:
    """Case folded for the letters a name holds as written: those of ASCII."""
    return "".join(chr(ord(c) + 32) if "A" <= c <= "Z" else c for c in text)


def case_defects(ids):
    """The IDs of one family that differ from another only in case."""
    groups = {}
    for i in set(ids):
        groups.setdefault(folded(i), []).append(i)
    return sorted(sorted(g) for g in groups.values() if len(g) > 1)


def selftest() -> int:
    rng = random.Random(1727)
    alphabet = "ab_/%.-25feA:Bé \\*F"
    small = ["".join(t) for k in (1, 2, 3) for t in itertools.product("a_/%.A", repeat=k)]
    triples = [(a, b, c) for a in small[:40] for b in small for c in small[:12]]
    for _ in range(200_000):
        triples.append(tuple("".join(rng.choice(alphabet) for _ in range(rng.randint(1, 7)))
                             for _ in range(3)))
    by_name, by_fold = {}, {}
    for t in triples:
        name = link_name(*t)
        assert names(name) == t, (t, name)
        assert name.isascii() and not name.startswith(".") and not (set(name) & (ESCAPED - {"%"})), name
        assert by_name.setdefault(name, t) == t, (t, by_name[name], name)
        other = by_fold.setdefault(folded(name), t)
        assert tuple(map(folded, other)) == tuple(map(folded, t)), (t, other, name)
    assert len(by_name) == len(set(triples))
    refused = ["a__b.json", "a__b__c__d.json", "a__b__c.txt", "a__%2f__c.json", "a__b_%5F__c.json",
               "a__b/c__d.json", "a____c.json", "_a__b__c.json", "a__b__c_.json", "a__%61__c.json",
               "a__%48BR-101__c.json", "a__b:c__d.json", "a__%C3__c.json", ".a__b__c.json", "a__b__é.json"]
    for name in refused:
        assert names(name) is None, name
    assert names("depends-on__harbor-api__harbor-db.json") == ("depends-on", "harbor-api", "harbor-db")
    assert link_name("concerns", "HBR-101", "harbor-api") == "concerns__HBR-101__harbor-api.json"
    assert link_name("concerns", "HBR-101", "inv:2026/x") == "concerns__HBR-101__inv%3A2026%2Fx.json"
    assert link_name("infra/uses", "proposal/decision/keep_it", "a__b") == \
        "infra%2Fuses__proposal%2Fdecision%2Fkeep_it__a%5F%5Fb.json"
    assert case_defects(["HBR-101", "hbr-101", "harbor-api", "Harbor-API", "db"]) == \
        [["HBR-101", "hbr-101"], ["Harbor-API", "harbor-api"]]
    assert case_defects(["HBR-101", "HBR-102", "harbor-api"]) == []
    print(f"NAMES ok: {len(by_name)} triples, each with a name of its own that gives it back; "
          f"names equal with case folded are of triples equal with case folded "
          f"({len(by_name) - len(by_fold)} such); {len(refused)} names refused")
    return 0


if __name__ == "__main__":
    sys.exit(selftest())
