#!/usr/bin/env python3
"""Every `total` theorem of proofs/claims.toml is one tauten will accept:
proofs/Total.lean lists it as `TOTAL <theorem> <function>` with the function
its claim names.

    python3 proofs/total_check.py                 # after `lake build`
    python3 proofs/total_check.py --said FILE     # over a kept Total.lean output

proofs/gate.sh runs it directly after the build and the audit. tauten makes
the same comparison only when the gate has ended, after every mutant: a
theorem that quantified its variables in another order than the function
takes them stopped dev.91.1 there.
"""
from pathlib import Path
import re
import subprocess
import sys
import tomllib

PROOFS = Path(__file__).resolve().parent
TOTAL = re.compile(r"TOTAL (?P<theorem>\S+) (?P<function>\S+)")


def refused(claims: list[dict], said: str) -> list[str]:
    """Each claim whose `total` theorem is not a TOTAL line naming its
    function. A claim with `assumes` is left to tauten, which credits it
    from the audit's TOTAL-UNDER lines."""
    listed = {m.group("theorem"): m.group("function") for m in TOTAL.finditer(said)}
    wrong = []
    for claim in claims:
        total, lean = claim.get("total"), claim.get("lean", "")
        if not total or claim.get("assumes") or listed.get(total) == lean:
            continue
        if total in listed:
            wrong.append(f"{total} is total over `{listed[total]}`, not `{lean}`")
        else:
            wrong.append(f"{total} does not state that `{lean}` never fails: no hypotheses, and the function "
                         "applied to exactly the quantified variables, in order")
    return wrong


def main() -> int:
    if sys.argv[1:2] == ["--said"] and len(sys.argv) == 3:
        said = Path(sys.argv[2]).read_text()
    else:
        run = subprocess.run(["lake", "env", "lean", "Total.lean"], cwd=PROOFS, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=True, check=False)
        if run.returncode != 0:
            print(run.stdout)
            print("FAIL total theorems: proofs/Total.lean did not run", flush=True)
            return 1
        said = run.stdout
    claims = tomllib.loads((PROOFS / "claims.toml").read_text()).get("claim", [])
    wrong = refused(claims, said)
    for line in wrong:
        print(f"FAIL total {line}", flush=True)
    if wrong:
        print(f"FAIL: {len(wrong)} claim(s) name a total theorem tauten would refuse", flush=True)
        return 1
    print(f"TOTAL_CLAIMS ok ({sum(1 for c in claims if c.get('total'))})", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
