#!/usr/bin/env python3
"""Every required theorem is in a calibrated claim, or on a list that only shrinks (#124, #1898).

`proofs/Audit.lean`'s `claims` list names the required theorems (each kernel's
headline statements). Each non-`Calculus.*` theorem must appear in some
`ClaimSpec` of `proofs/Calibrate.lean`, or be listed in `laws/unclaimed.txt`,
the committed backlog of #102. The check fails on a required theorem in
neither, and on a backlog line that is now claimed or no longer required, so
the backlog can only shrink. It reads three text files and needs neither
Docker nor Lean.

    python3 laws/claims_coverage.py            check
    python3 laws/claims_coverage.py --write    rewrite unclaimed.txt (only to shrink it)
"""
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROOFS = HERE.parent / "proofs"
BACKLOG = HERE / "unclaimed.txt"


def required() -> list[str]:
    text = (PROOFS / "Audit.lean").read_text()
    start = text.index("def claims : List Name := [")
    end = text.index("\n]", start)
    # The calculus (proofs/Calculus, #205) is about no Rust function, so it is
    # calibrated by laws/core_mutants.py rather than Calibrate.lean's kernel claims.
    found = re.findall(r"``([\w.']+)", text[start:end])
    return [name for name in found if not name.startswith("Calculus.")]


def claimed() -> set[str]:
    text = (PROOFS / "Calibrate.lean").read_text()
    out: set[str] = set()
    for match in re.finditer(r"theorems\s*:=\s*\[([^\]]*)\]", text):
        out.update(re.findall(r"`([\w.']+)", match.group(1)))
    if m := re.search(r"def pureMathHelpers : List Name := \[([^\]]*)\]", text):
        out.update(re.findall(r"`([\w.']+)", m.group(1)))
    return out


def backlog() -> list[str]:
    if not BACKLOG.exists():
        return []
    lines = (l.strip() for l in BACKLOG.read_text().splitlines())
    return [l for l in lines if l and not l.startswith("#")]


def main() -> int:
    need, have, listed = required(), claimed(), backlog()
    missing = sorted({t for t in need if t not in have} - set(listed))
    spent = sorted(t for t in listed if t in have)
    gone = sorted(t for t in listed if t not in need)
    if "--write" in sys.argv:
        if missing:
            print("claims_coverage: refusing to grow the backlog:", *missing, sep="\n  ")
            return 1
        keep = [t for t in listed if t not in have and t in need]
        head = "# Required theorems (proofs/Audit.lean) not yet in a tauten claim (#102).\n# This list only shrinks: laws/claims_coverage.py fails on a new entry or a spent one.\n"
        BACKLOG.write_text(head + "".join(f"{t}\n" for t in keep))
        print(f"claims_coverage: wrote {len(keep)} entries")
        return 0
    faults = [f"required theorem in no claim and not in unclaimed.txt: {t}" for t in missing]
    faults += [f"unclaimed.txt lists a claimed theorem (remove the line): {t}" for t in spent]
    faults += [f"unclaimed.txt lists a theorem Audit.lean no longer requires: {t}" for t in gone]
    for f in faults:
        print(f"claims_coverage: {f}")
    if faults:
        return 1
    print(f"CLAIMS_COVERAGE ok: {len(need)} required, {len(need) - len(listed)} claimed, {len(listed)} in the backlog")
    return 0


if __name__ == "__main__":
    sys.exit(main())
