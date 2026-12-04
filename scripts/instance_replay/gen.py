"""The base generator of #341: one small KB from a seed. Seeds 0..999 are the
recorded runs of v0.6.0-dev.60 and later; this module must keep giving the
same KB for each of them, so a change here is a new generator, not an edit."""

import hashlib
import random

# crates/writfold-kb/src/write/record.rs LINK_TYPES: always listed.
BUILTIN = ["alerts-on", "consumes", "defines-contract-for", "depends-on", "deploys",
           "documents", "implements", "monitors", "owned-by", "produces"]
KINDS = ["svc", "db", "job", "team"]
KEYS = ["owner", "tier", "port", "tags", "flag"]
VALUES = ["x", "low", "high", " ", "", 3, -1, 20, 1.5, True, False, None, [], ["x"], [1], {},
          {"k": "v"}]
LIFE = {"name": "life", "states": ["draft", "live", "gone"],
        "edges": [("draft", "live"), ("live", "gone")], "final": ["gone"]}
TIE = {"name": "tie", "states": ["explicit", "ended"], "edges": [("explicit", "ended")],
       "final": ["ended"]}
HELDOUT_TAG = b"writfold-replay-heldout/1"
HELDOUT_BASE = 1_000_000


def gen_kind(r: random.Random, name: str, before: list[str]) -> dict:
    fields = []
    for key in r.sample(KEYS, r.randint(0, 3)):
        shape = r.choice(["text", "oneOf", "int", "bool"])
        field = {"key": key, "shape": shape}
        if shape == "oneOf":
            field["words"] = ["low", "high"]
        if shape == "int":
            field["lo"] = r.choice([None, 0])
            field["hi"] = r.choice([None, 10])
        fields.append(field)
    return {"name": name, "parent": r.choice(before) if before and r.random() < 0.4 else None,
            "lifecycle": "life" if r.random() < 0.4 else None,
            "required": r.sample(KEYS, r.randint(0, 2)), "fields": fields}


def gen_vocabulary(r: random.Random) -> dict:
    names = KINDS[:r.randint(2, 4)]
    kinds = [gen_kind(r, n, names[:i]) for i, n in enumerate(names)]
    relations = []
    for name in ["run-by", "needs"][:r.randint(1, 2)]:
        relations.append({
            "name": name,
            "src": r.sample(names, r.randint(1, 2)) if r.random() < 0.8 else None,
            "dst": r.sample(names, r.randint(1, 2)) if r.random() < 0.8 else None,
            "each": r.choice([None, "one", "some", "at-most-one"]),
            "lifecycle": "tie" if r.random() < 0.4 else None,
        })
    return {"kinds": kinds, "relations": relations, "lifecycles": [LIFE, TIE]}


def gen_asset(r: random.Random, i: int, kinds: list[str]) -> dict:
    body = {"id": f"a{i}", "name": f"a{i}"}
    roll = r.random()
    if roll < 0.8:
        body["kind"] = r.choice(kinds)
    elif roll < 0.9:
        body["kind"] = "ghost"
    if r.random() < 0.5:
        body["lifecycle"] = r.choice(["draft", "live", "gone", "weird"])
    if r.random() < 0.3:
        body["aliases"] = [f"n-a{i}"]
    if r.random() < 0.1:
        body["locator"] = f"loc-a{i}"
    for key in KEYS:
        if r.random() < 0.5:
            body[key] = r.choice(VALUES)
    return body


def gen(seed: int) -> dict:
    """One small KB from a seed: the same seed gives the same KB."""
    r = random.Random(seed)
    vocab = gen_vocabulary(r)
    kinds = [k["name"] for k in vocab["kinds"]]
    assets = [gen_asset(r, i, kinds) for i in range(r.randint(2, 6))]
    if len(assets) >= 2 and r.random() < 0.5:
        # another name of two assets: ambiguous wherever it is written
        for a in r.sample(assets, 2):
            a.setdefault("aliases", []).append("both")
    if len(assets) >= 2 and r.random() < 0.3:
        # another name that is a different asset's ID: the ID decides
        a, b = r.sample(assets, 2)
        a.setdefault("aliases", []).append(b["id"])
    names = [n for a in assets for n in a.get("aliases", []) if n != "both"]
    types = [x["name"] for x in vocab["relations"]] + ["depends-on", "rogue"]
    links = []
    for i in range(r.randint(0, 6)):
        if r.random() < 0.05:
            links.append({"file": f"r{i}", "raw": "{ not json\n"})
            continue
        roll = r.random()
        src = (r.choice(assets)["id"] if roll < 0.5 else
               r.choice(names) if roll < 0.65 and names else
               "both" if roll < 0.85 else "nobody")
        roll = r.random()
        dst = (r.choice(assets)["id"] if roll < 0.75 else
               r.choice(names) if roll < 0.85 and names else "nowhere")
        body = {"type": r.choice(types), "from": src, "to": dst}
        if r.random() < 0.7:
            body["status"] = r.choice(["explicit", "closed", "retired", "ended", "live"])
        links.append({"file": f"r{i}", "body": body})
    return {"seed": seed, "vocab": vocab, "assets": assets, "links": links}


def heldout(n: int) -> list[int]:
    """`n` seeds drawn from SHA-256 of a fixed tag and a counter, all at or
    above HELDOUT_BASE: disjoint from 0..999 and never tuned on."""
    out = []
    for i in range(n):
        digest = hashlib.sha256(HELDOUT_TAG + i.to_bytes(8, "big")).digest()
        out.append(HELDOUT_BASE + int.from_bytes(digest[:7], "big"))
    return out
