"""Where the binary and the model differ, and where the binary differs from
itself. Each difference is `(check, text)`; the check names the comparison,
so shrinking keeps a case that still shows the same one."""

from .model import gather, names_of

WORDS = ("fits", "misfit", "untyped", "free")


def fits(state: dict, rust: dict, model: dict, plant: str) -> list[tuple[str, str]]:
    """`vocab check` against `fit` and `linkFit`, record by record, and the
    totals; a remainder member is untyped (rule 2) and counted as such."""
    diffs = [("selfcheck", f"{rid}: the plant's scaffold differs from Instance.fit")
             for rid in model["selfcheck"]]
    listed, mine = rust.get("fits", {}), model["fits"]
    for rid, fit in sorted(mine.items()):
        said = listed.get(rid) or "fits|free"
        want = fit if fit in ("misfit", "untyped") else "fits|free"
        if said != want:
            diffs.append(("fit", f"{rid}: writfold {said}, Calculus.Instance {fit}"))
    g = gather(state, plant)
    for rid in sorted(set(listed) - set(mine)):
        want = g["rem_links"].get(rid)
        if want is None or (listed[rid] != want and want != "free"):
            diffs.append(("fit", f"{rid}: writfold lists {listed[rid]}, the model reads "
                                 f"{'a remainder member' if want else 'no such record'}"))
    want = {k: 0 for k in WORDS}
    for fit in mine.values():
        want[fit] += 1
    want["untyped"] += g["remainder"]
    if plant == "invalid-is-free":
        want["untyped"] -= len(g["rem_links"])
        want["free"] += len(g["rem_links"])
    for k, v in rust.get("totals", {}).items():
        if v is not None and want.get(k) != v:
            diffs.append(("totals", f"writfold {k}={v}, the model {k}={want.get(k)}"))
    return diffs


def tri(answer: dict, rid: str) -> str:
    if rid in answer["yes"]:
        return "yes"
    return "no" if rid in answer["no"] else "unknown"


def declared_keys(state: dict) -> set[str]:
    """The keys a kind of the vocabulary requires or types: what the query
    check lets `has:` name."""
    kinds = state.get("vocab", {}).get("kinds", [])
    return {key for k in kinds for key in k.get("required") or []} | {
        f["key"] for k in kinds for f in k.get("fields") or []}


def refused(atom: str, err: str, declared: set[str]) -> bool:
    """Whether `writfold` refused the query as it should: `has:` of a key
    no kind declares (Calculus has no query check, #1670)."""
    key = atom.removeprefix("has:")
    return (atom.startswith("has:") and key not in declared
            and f'field "{key}" is not declared' in err)


def atoms(atoms_: list[str], rust: dict, model: dict,
          declared: set[str]) -> list[tuple[str, str]]:
    """Each atom of each asset against `outAtom`, `inAtom`, `hasAtom`,
    `fitAtom` or `isA`; `--expect none` against `Calculus.expect`; and the
    binary's own count of what it could not decide."""
    diffs = []
    for i, atom in enumerate(atoms_):
        got = rust["atoms"][i] if i < len(rust.get("atoms", [])) else {"err": "not run"}
        head = "where:" + atom.split(":")[0] + ("=" if "=" in atom else "")
        if got.get("err"):
            if not refused(atom, got["err"], declared):
                diffs.append((head, f"{atom}: writfold failed: {got['err']}"))
            continue
        mine = model["atoms"].get(i, {})
        for rid, want in sorted(mine.items()):
            said = tri(got, rid)
            if said != want:
                diffs.append((head, f"{atom} of {rid}: writfold {said}, the model {want}"))
        unknown = sum(tri(got, rid) == "unknown" for rid in mine)
        if got["undecided"] is not None and got["undecided"] != unknown:
            diffs.append(("binary:undecided", f"{atom}: writfold says {got['undecided']} "
                                              f"undecided and shows {unknown} in neither answer"))
        want = model["expect"].get(i)
        if want and got["expect"] != want:
            diffs.append(("expect", f"{atom} --expect none: writfold {got['expect']}, "
                                    f"Calculus.expect {want}"))
    return diffs


def inside(state: dict, atoms_: list[str], rust: dict) -> list[tuple[str, str]]:
    """The binary against itself: `fit:` against `vocab check`
    (`consume_same_facts`), `out:R` against the counted place of R when R
    asks `some` (`out_agrees_with_count`), and the plain `find` row flag
    against `vocab check` (seam 4)."""
    diffs = []
    listed = rust.get("fits", {})
    answers = dict(zip(atoms_, rust.get("atoms", [])))
    for word in ("misfit", "untyped"):
        got = answers.get(f"fit:{word}")
        if got and not got.get("err"):
            check = sorted(rid for rid, f in listed.items() if f == word and not rid.startswith("rel:"))
            if sorted(got["yes"]) != check:
                diffs.append(("binary:fit-vs-check", f"fit:{word} holds of {got['yes']}; "
                                                     f"vocab check lists {check}"))
    some = {x["name"] for x in state["vocab"]["relations"] if x["each"] == "some"}
    for rel in sorted(some):
        got = answers.get(f"out:{rel}")
        if not got or got.get("err"):
            continue
        for rid, places in rust.get("places", {}).items():
            for place, word, fit in places:
                if place != "counted" or word != rel:
                    continue
                said = tri(got, rid)
                want = {"misfit": "no", "untyped": "unknown"}.get(fit)
                if want and said != want:
                    diffs.append(("binary:out-vs-count", f"{rid}: the count of {rel} is {fit}, "
                                                         f"out:{rel} says {said}"))
    diffs += alias_end(state, rust)
    for rid, flag in sorted(rust.get("rows", {}).items()):
        check = listed.get(rid) or "fits|free"
        if flag != check:
            diffs.append(("binary:row-vs-check", f"{rid}: find row flag {flag}, "
                                                 f"vocab check {check}"))
    return diffs


def alias_end(state: dict, rust: dict) -> list[tuple[str, str]]:
    """Seam 1: a live link written from another name of one asset counts for
    that asset (R1), so its `from` end is that asset's; the end's kind is
    looked up by ID only (R5). A `from` place told unknown for such a link is
    the two resolvers disagreeing. (The model shares R5: `endPlace` reads
    `KB.endKind` of the written text.)"""
    g = gather(state)
    if not g["vocab_whole"]:
        return []  # a declaration that did not read leaves the place untold anyway
    ids = {a["id"] for a in g["assets"]}
    declared = {k["name"] for k in state["vocab"]["kinds"]}
    kinds = {a["id"]: a.get("kind") for a in g["assets"]}
    # R1 over every asset (an alias or a locator of any of them), as the
    # binary resolves a `from`; only an end that names one asset whose kind
    # is declared has a kind to read (v0.6.0-dev.67: an alias of two assets
    # is told untyped, and the check counted only assets of a declared kind).
    owners: dict[str, set] = {}
    for n, i in names_of(g["assets"]):
        owners.setdefault(n, set()).add(i)
    out = []
    for link in g["links"]:
        src, rid = link["body"]["from"], f"rel:{link['file']}"
        if src in ids or len(owners.get(src, ())) != 1:
            continue
        owner = next(iter(owners[src]))
        if not isinstance(kinds.get(owner), str) or kinds[owner] not in declared:
            continue  # its kind could not be told by ID either
        for place, word, fit in rust.get("places", {}).get(rid, []):
            if place == "from" and fit == "untyped":
                out.append(("binary:alias-end-kind", f"{rid}: from {src!r} names "
                            f"{sorted(owners[src])[0]} for the count, and its from place is "
                            f"untyped (no asset has the ID {word!r})"))
    return out


def link(proposal, rust: str | None, model: str | None) -> list[tuple[str, str]]:
    if not proposal or rust == model:
        return []
    return [("link", f"record link {' '.join(proposal)}: writfold {rust}, the model {model}")]


def same(a: dict, b: dict, atoms_: list[str], back: dict | None = None) -> list[str]:
    """Two runs of the binary on two writings or two indexes of one KB:
    every judgment equal (record IDs mapped back for the order family)."""
    back = back or {}
    out = []
    fa = a.get("fits", {})
    fb = {back.get(k, k): v for k, v in b.get("fits", {}).items()}
    if fa != fb:
        out.append(f"vocab check rows {sorted(fa.items())} / {sorted(fb.items())}")
    if a.get("totals") != b.get("totals"):
        out.append(f"totals {a.get('totals')} / {b.get('totals')}")
    for atom, x, y in zip(atoms_, a.get("atoms", []), b.get("atoms", [])):
        for key in ("yes", "no", "undecided", "expect"):
            if x.get(key) != y.get(key):
                out.append(f"{atom} {key}: {x.get(key)} / {y.get(key)}")
    if a.get("rows") != b.get("rows"):
        out.append(f"find rows {a.get('rows')} / {b.get('rows')}")
    return out
