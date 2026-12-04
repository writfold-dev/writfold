"""The generator families of #345 (RFC 2026-12-03, plan A step 3), the query
atoms put to each KB, and the proposed `record link`.

A family takes the base KB of a seed and changes it in one known way, with a
random stream of its own, so the base generator and its recorded seeds stay
as they are. Each case is plain data (JSON): what the files say is in
`vocab`, `assets`, `links` and `extra`; how the model reads them is in
`model.py`."""

import copy
import random

from .gen import KEYS, gen

FAMILIES = ("malformed", "partial", "alias", "drift", "order")
MIXED = ("base",) + FAMILIES
BAD_WORDS = (3, ["x"], None, True)  # a word that is not text
MISSING = "<missing>"


def rng(tag: str, seed: int) -> random.Random:
    return random.Random(f"{tag}/{seed}")


def body_links(case: dict) -> list[dict]:
    return [link for link in case["links"] if "body" in link]


def names_of(case: dict) -> list[str]:
    return [n for a in case["assets"] for n in a.get("aliases", []) if isinstance(n, str)]


# --- families -------------------------------------------------------------------

def malformed(case: dict, r: random.Random) -> None:
    """A word that is not text; an asset file that does not parse; one ID in
    two files; an asset kind that is not text."""
    for what in r.sample(["word", "unparsed", "dup", "kind"], r.randint(1, 2)):
        if what == "word":
            links = body_links(case)
            if not links:
                a = case["assets"][0]["id"]
                case["links"].append({"file": "rbad", "body": {"type": "depends-on", "from": a,
                                                               "to": a}})
                links = body_links(case)
            body = r.choice(links)["body"]
            key = r.choice(["type", "from", "to"])
            bad = r.choice(BAD_WORDS + (MISSING,))
            if bad == MISSING:
                body.pop(key, None)
            else:
                body[key] = bad
        elif what == "unparsed":
            case["extra"].append({"path": "inventory/assets/unparsed.json",
                                  "text": "{ not json\n", "reads": "asset"})
        elif what == "dup":
            twin = copy.deepcopy(r.choice(case["assets"]))
            twin["name"] = "twin"
            twin["kind"] = r.choice(["ghost", "svc", "db"])
            twin["aliases"] = ["twin-name"]
            case["assets"].append(twin)
            case["asset_files"] = case.get("asset_files") or [f"{a['id']}.json"
                                                              for a in case["assets"][:-1]]
            case["asset_files"].append(f"dup-{twin['id']}.json")
        else:
            r.choice(case["assets"])["kind"] = r.choice(BAD_WORDS)


def partial(case: dict, r: random.Random) -> None:
    """A kind, relation or lifecycle file that does not read; a stray file in
    a vocabulary directory."""
    v = case["vocab"]
    for what in r.sample(["kind", "relation", "lifecycle", "stray"], r.randint(1, 2)):
        if what == "stray":
            sub = r.choice(["kinds", "relations", "lifecycles"])
            case["extra"].append({"path": f".writfold/vocabulary/{sub}/README.md",
                                  "text": "Notes, not a declaration.\n", "reads": "stray"})
            continue
        group = {"kind": "kinds", "relation": "relations", "lifecycle": "lifecycles"}[what]
        if not v[group]:
            continue
        decl = r.choice(v[group])
        v[group] = [d for d in v[group] if d is not decl]
        case["extra"].append({"path": f".writfold/vocabulary/{group}/{decl['name']}.toml",
                              "text": "schema = \"writfold-\n", "reads": "vocab"})


def alias(case: dict, r: random.Random) -> None:
    """An alias equal to another asset's ID; an alias of two; an alias as
    `to` and as `from`; an alias as a query target (see `atoms_for`)."""
    assets = case["assets"]
    if len(assets) < 2:
        return
    a, b = r.sample(assets, 2)
    a.setdefault("aliases", []).append(b["id"])
    for x in r.sample(assets, 2):
        if "both" not in x.get("aliases", []):
            x.setdefault("aliases", []).append("both")
    c = r.choice(assets)
    c.setdefault("aliases", []).append(f"other-{c['id']}")
    rels = [x["name"] for x in case["vocab"]["relations"]] or ["depends-on"]
    n = len(case["links"])
    case["links"].append({"file": f"r{n}", "body": {
        "type": r.choice(rels), "from": f"other-{c['id']}", "to": r.choice(assets)["id"]}})
    case["links"].append({"file": f"r{n + 1}", "body": {
        "type": r.choice(rels), "from": r.choice(assets)["id"], "to": f"other-{c['id']}",
        "status": r.choice(["explicit", "live"])}})


def drift(case: dict, r: random.Random) -> None:
    """A second state of the same KB, one record changed: the lane commits
    the first, asks, commits the second, and asks again."""
    after = copy.deepcopy({k: case[k] for k in ("vocab", "assets", "links", "extra")})
    links = body_links(after)
    moves = ["status", "retarget", "alias", "kind", "delete", "add", "key"]
    move = r.choice(moves if links else ["alias", "kind", "add", "key"])
    if move == "status":
        r.choice(links)["body"]["status"] = r.choice(["closed", "explicit", "ended"])
    elif move == "retarget":
        r.choice(links)["body"]["to"] = r.choice(after["assets"])["id"]
    elif move == "alias":
        r.choice(after["assets"]).setdefault("aliases", []).append("both")
    elif move == "kind":
        kinds = [k["name"] for k in after["vocab"]["kinds"]] or ["ghost"]
        r.choice(after["assets"])["kind"] = r.choice(kinds)
    elif move == "delete":
        after["links"].remove(r.choice(after["links"]))
    elif move == "add":
        rels = [x["name"] for x in after["vocab"]["relations"]] or ["depends-on"]
        after["links"].append({"file": "rdrift", "body": {
            "type": r.choice(rels), "from": r.choice(after["assets"])["id"],
            "to": r.choice(after["assets"])["id"]}})
    else:
        r.choice(after["assets"])[r.choice(KEYS)] = r.choice(["low", 3, None, []])
    case["drift"] = {"move": move, "after": after}


def order(case: dict, r: random.Random) -> None:
    """The same KB written in another file and alias order."""
    files = [f"q{i}.json" for i in range(len(case["assets"]))]
    r.shuffle(files)
    perm = list(range(len(case["links"])))
    r.shuffle(perm)
    case["order"] = {"asset_files": files, "link_perm": perm}


APPLY = {"malformed": malformed, "partial": partial, "alias": alias, "drift": drift,
         "order": order}


# --- what is asked of each KB ---------------------------------------------------------

def atoms_for(case: dict, r: random.Random) -> list[str]:
    """The `--where` atoms put to a KB: every relation's `out:`, one `in:`,
    a written target for each, `has:`, three `fit:` words and one `is:`."""
    v = case["vocab"]
    rels = [x["name"] for x in v["relations"]] + ["depends-on"]
    targets = [a["id"] for a in case["assets"] if isinstance(a.get("id"), str)]
    targets += names_of(case) + ["nowhere"]
    if case.get("family") == "alias":
        targets = ["both"] + [n for n in names_of(case) if n != "both"]
    atoms = [f"out:{x}" for x in rels]
    atoms.append(f"in:{r.choice(rels)}")
    atoms.append(f"out:{r.choice(rels)}={r.choice(targets)}")
    atoms.append(f"in:{r.choice(rels)}={r.choice(targets)}")
    # `find --where` refuses a key no declaration names before it runs (Q11).
    keys = sorted({key for k in v["kinds"] for key in k["required"]}
                  | {f["key"] for k in v["kinds"] for f in k["fields"]})
    atoms.append(f"has:{r.choice(keys or KEYS)}")
    atoms += ["fit:misfit", "fit:untyped", "fit:fits"]
    kinds = [k["name"] for k in v["kinds"]] or ["svc"]
    atoms.append(f"is:{r.choice(kinds)}")
    return atoms


def proposal_for(case: dict, r: random.Random) -> list[str] | None:
    """A `record link` to propose last: a relation that asks at most one end
    when there is one, from an asset that already has an end when there is
    one, to an asset ID."""
    ids = [a["id"] for a in case["assets"] if isinstance(a.get("id"), str)]
    if not ids:
        return None
    rels = case["vocab"]["relations"]
    counted = [x["name"] for x in rels if x["each"] in ("at-most-one", "one")]
    rel = r.choice(counted or [x["name"] for x in rels] or ["depends-on"])
    froms = [link["body"].get("from") for link in body_links(case)
             if link["body"].get("type") == rel and link["body"].get("from") in ids]
    return [rel, r.choice(froms or ids), r.choice(ids)]


def build(seed: int, family: str = "base") -> dict:
    """The case for a seed under a family; `base` is #341's KB unchanged."""
    case = gen(seed)
    case["family"] = family
    case["extra"] = []
    if family != "base":
        APPLY[family](case, rng(family, seed))
    case["atoms"] = atoms_for(case, rng("atoms", seed))
    case["proposal"] = proposal_for(case, rng("proposal", seed))
    return case


def mixed(seed: int) -> str:
    """The family a held-out seed is run under, so every family is in the
    default run."""
    return MIXED[seed % len(MIXED)]
