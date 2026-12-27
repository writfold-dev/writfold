"""One pass of the lane over a list of cases: the binary's side (in
parallel), the model's side (one batch), and the differences."""

import shutil
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from . import binary as rs
from . import compare
from .kbfiles import clone, commit, files_of, ordered


def state_of(case: dict) -> dict:
    """The KB state the judgments are about: after the change, for drift."""
    return case["drift"]["after"] if case.get("drift") else case


def rust_side(bin_: Path, case: dict, work: Path, env: dict) -> dict:
    kb = Path(tempfile.mkdtemp(prefix="kb", dir=work))
    try:
        return rust_case(bin_, case, kb, env)
    finally:
        shutil.rmtree(kb, ignore_errors=True)


def rust_case(bin_: Path, case: dict, kb: Path, env: dict) -> dict:
    atoms = case["atoms"]
    out: dict = {"drift": [], "order": []}
    if case.get("drift"):
        commit(kb / "kb", env, files_of(case), "before")
        before = rs.vocab_check(bin_, kb / "kb", env)
        commit(kb / "kb", env, files_of(state_of(case)), "after")
        out["main"] = rs.judge(bin_, kb / "kb", env, atoms)
        clone(kb / "kb", kb / "fresh", env)
        fresh = rs.judge(bin_, kb / "fresh", env, atoms)
        out["drift"] += [f"incremental/rebuilt: {d}"
                         for d in compare.same(out["main"], fresh, atoms)]
        out["drift"] += [f"index verify: {d}" for d in rs.verify(bin_, kb / "kb", env)]
        moved = files_of(case) != files_of(state_of(case))
        if moved and before.get("pin") and before.get("pin") == out["main"].get("pin"):
            out["drift"].append(f"the pin did not move: {before.get('pin')}")
    else:
        commit(kb / "kb", env, files_of(case), "replay")
        out["main"] = rs.judge(bin_, kb / "kb", env, atoms)
    if case.get("order"):
        second, back = ordered(case)
        commit(kb / "second", env, files_of(second), "replay")
        other = rs.judge(bin_, kb / "second", env, atoms)
        out["order"] = compare.same(out["main"], other, atoms, back)
    out["link"] = (rs.record_link(bin_, kb / "kb", env, case["proposal"])
                   if case.get("proposal") else None)
    return out


def diffs_of(case: dict, rust: dict, model: dict, plant: str) -> list[tuple[str, str]]:
    main, state = rust["main"], state_of(case)
    if main.get("err"):
        return [("binary:failed", main["err"])]
    out = compare.fits(state, main, model, plant)
    out += compare.atoms(case["atoms"], main, model, compare.declared_keys(state))
    out += compare.inside(state, case["atoms"], main)
    out += compare.link(case.get("proposal"), rust.get("link"), model.get("link"))
    out += [("drift", d) for d in rust["drift"]]
    out += [("order", d) for d in rust["order"]]
    return out


def run(cases: list[dict], bin_: Path, lean, work: Path, env: dict, jobs: int,
        plant: str = "none", clock=None) -> tuple[list[list[tuple[str, str]]], dict]:
    """Every case's differences, and the seconds each stage took."""
    times = {}
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        rust = list(pool.map(lambda c: rust_side(bin_, c, work, env), cases))
    times["rust"] = clock() if clock else 0.0
    model = lean.judge([(state_of(c), c["atoms"], c.get("proposal")) for c in cases], plant)
    times["lean"] = clock() if clock else 0.0
    out = [diffs_of(c, r, m, plant) for c, r, m in zip(cases, rust, model)]
    times["compare"] = clock() if clock else 0.0
    return out, times
