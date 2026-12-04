"""The named binary's judgments of a KB: `vocab check`, `find --where` with
`--expect`, the plain `find` row flags, `index verify` and `record link`.
Judgments are read (yes, no, unknown; a fit; an exit code), never text."""

import json
import subprocess
from pathlib import Path

BUDGET = ["--budget-tokens", "1000000"]


def call(binary: Path, kb: Path, env: dict, args: list[str]) -> tuple[int, dict | None, str]:
    proc = subprocess.run([str(binary), "kb", *args], cwd=kb, env=env, capture_output=True,
                          text=True, timeout=300)
    try:
        body = json.loads(proc.stdout) if "--json" in args else None
    except json.JSONDecodeError:
        body = None
    return proc.returncode, body, proc.stderr.strip()[:300]


def cut(body: dict) -> bool:
    trailer = body.get("trailer", {})
    return bool(trailer.get("cursor") or trailer.get("omitted"))


def vocab_check(binary: Path, kb: Path, env: dict) -> dict:
    code, body, err = call(binary, kb, env, ["vocab", "check", "--json", *BUDGET])
    if body is None:
        return {"err": f"vocab check: exit={code} {err}"}
    fits, places = {}, {}
    for row in body.get("rows", []):
        if row.get("kind") not in ("asset", "relationship"):
            continue  # a declaration file that did not read
        # `vocab=unknown` is the built-in state list's flag, not a fit.
        flags = [f for f in row.get("flags", []) if f in ("vocab=misfit", "vocab=untyped")]
        fits[row.get("id")] = flags[0].split("=", 1)[1] if flags else "?"
        places[row.get("id")] = [(p.get("place"), p.get("word"), p.get("fit"))
                                 for p in row.get("vocab", [])]
    trailer = body.get("trailer", {})
    totals = {k: trailer.get(k) for k in ("fits", "misfit", "untyped", "free") if k in trailer}
    return {"fits": fits, "places": places, "totals": totals, "pin": trailer.get("kb"),
            "err": "the answer was cut" if cut(body) else ""}


def ids_of(body: dict) -> list[str]:
    return sorted(r.get("id") for r in body.get("rows", []) if r.get("kind") == "asset")


def where(binary: Path, kb: Path, env: dict, atom: str) -> dict:
    """One atom: the records it holds of (with `--expect none`), and those
    its negation holds of; a record in neither could not be told."""
    code, body, err = call(binary, kb, env, ["find", "--where", atom, "--expect", "none",
                                             "--json", *BUDGET])
    ncode, nbody, nerr = call(binary, kb, env, ["find", "--where", f"!{atom}", "--json", *BUDGET])
    if body is None or nbody is None:
        return {"err": f"find --where {atom}: exit={code}/{ncode} {err or nerr}"}
    trailer = body.get("trailer", {})
    return {"yes": ids_of(body), "no": ids_of(nbody),
            "undecided": (trailer.get("counts") or {}).get("undecided"),
            "expect": trailer.get("expect"), "exit": code,
            "err": "the answer was cut" if cut(body) or cut(nbody) else ""}


def row_flags(binary: Path, kb: Path, env: dict) -> dict:
    """Every asset row of a plain `find --kind asset`, with its `vocab=`
    flag (judged without counts, site V3)."""
    code, body, err = call(binary, kb, env, ["find", "--kind", "asset", "--limit", "50",
                                             "--json", *BUDGET])
    if body is None:
        return {"rows": {}, "rows_err": f"find --kind asset: exit={code} {err}"}
    out = {}
    for row in body.get("rows", []):
        flags = [f for f in row.get("flags", []) if f in ("vocab=misfit", "vocab=untyped")]
        out[row.get("id")] = flags[0].split("=", 1)[1] if flags else "fits|free"
    return {"rows": out}


def verify(binary: Path, kb: Path, env: dict) -> list[str]:
    """`kb index verify`: the tables that differ from a rebuild."""
    proc = subprocess.run([str(binary), "kb", "index", "verify"], cwd=kb, env=env,
                          capture_output=True, text=True, timeout=300)
    lines = proc.stdout.splitlines()
    bad = [line for line in lines if line.startswith(("table ", "check "))
           and "[equal]" not in line and "[ok]" not in line]
    if not any(line.startswith("table ") for line in lines):
        bad.append(f"no table compared: exit={proc.returncode} {proc.stderr.strip()[:200]}")
    return bad


def judge(binary: Path, kb: Path, env: dict, atoms: list[str]) -> dict:
    out = vocab_check(binary, kb, env)
    out["atoms"] = [where(binary, kb, env, a) for a in atoms]
    out.update(row_flags(binary, kb, env))
    return out


def record_link(binary: Path, kb: Path, env: dict, proposal: list[str]) -> str:
    """`record link REL FROM TO`: admitted (a relationship file is written;
    exit 0, or 2 when the KB is partial) or refused (exit 3)."""
    rels = kb / "inventory" / "relationships"
    before = set(rels.iterdir()) if rels.exists() else set()
    code, _, err = call(binary, kb, env, ["record", "link", *proposal])
    written = rels.exists() and set(rels.iterdir()) - before
    if code in (0, 2) and written:
        return "admitted"
    if code == 3 and "refused" in err:
        return "refused"
    return f"exit={code} {err}"
