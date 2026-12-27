#!/usr/bin/env python3
"""Planted mistakes for Rule.lean: one changed line of a definition a time.

Each mutant replaces one piece of text in a definition of Rule.lean (the
evaluation, the quantifier's word, the closure's word, a lowering, the
reader) and Lean must then refuse the file: a proof that stood on the line
no longer checks. A mutant Lean accepts is a law nobody stated.

    python3 mutants.py --check 'CMD'     # CMD FILE exits 0 when Lean accepts FILE

CMD is how this machine checks one Lean file against the calculus, for
example `sh -c 'cd proofs && lake env lean "$1"' sh`. Prints one line a
mutant and `MUTANTS ok: N killed` or the survivors, and exits 1 on one.
"""
from __future__ import annotations

import argparse
import shlex
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent

# name, the text as it stands (once in the file), the mistake, the law it breaks
MUTANTS = [
    ("not-reads-doubt-as-yes",
     "| .not f, e => (eval v f e).not",
     "| .not f, e => (match eval v f e with | .yes => .no | _ => .yes)",
     "eval_sound"),
    ("and-is-left-operand",
     "| .and f g, e => (eval v f e).and (eval v g e)",
     "| .and f g, e => (eval v f e).and (eval v f e)",
     "eval_sound"),
    ("none-of-a-list-not-whole",
     "if .yes ∈ ts then .yes else if whole && ts.all (· == .no) then .no else .unknown",
     "if .yes ∈ ts then .yes else if ts.all (· == .no) then .no else .unknown",
     "someT_no"),
    ("doubt-among-records-is-no",
     "if .yes ∈ ts then .yes else if whole && ts.all (· == .no) then .no else .unknown",
     "if .yes ∈ ts then .yes else if whole then .no else .unknown",
     "someT_no"),
    ("quantifier-ignores-its-list",
     "| .some d f, e => someT (v.whole d) ((v.recs d).map fun a => eval v f (a :: e))",
     "| .some d f, e => someT true ((v.recs d).map fun a => eval v f (a :: e))",
     "eval_sound"),
    ("no-path-from-certain-links",
     "else if whole = true ∧ ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y then .no",
     "else if whole = true ∧ ¬ Path (fun a b => r a b = .yes) (· ∈ N) x y then .no",
     "reachT_no"),
    ("no-path-of-a-list-not-whole",
     "else if whole = true ∧ ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y then .no",
     "else if ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y then .no",
     "reachT_no"),
    ("closure-walks-links-backwards",
     "reachT (v.recs d) (v.whole d) (fun a b => eval v f (b :: a :: e)) (e.getD x 0) (e.getD y 0)",
     "reachT (v.recs d) (v.whole d) (fun a b => eval v f (a :: b :: e)) (e.getD x 0) (e.getD y 0)",
     "eval_sound"),
    ("quantifier-without-its-guard",
     "def F.someR (d : Nat) (f : F) : F := .some d (.and (.un isRecord 0) f)",
     "def F.someR (d : Nat) (f : F) : F := .some d f",
     "someR_sat"),
    ("avoid-loses-the-first-hop",
     ".reach d (.and E (F.or (.not (.un g 1)) (.same 1 (x + 2)))) x y",
     ".reach d (.and E (.not (.un g 1))) x y",
     "avoid_sat"),
    ("alias-told-while-a-file-is-unread",
     "if f.settled then ofBool (al f.slot t a) else .unknown",
     "ofBool (al f.slot t a)",
     "aliasT_le"),
    ("unread-name-is-no-record",
     "  | .unread => .unknown\n  | .absent => aliasT al f t a",
     "  | .unread => .no\n  | .absent => aliasT al f t a",
     "resT_le"),
    ("unread-link-is-no-link",
     "  | .unread => .unknown\n  | .absent => if f.linksWhole then .no else .unknown",
     "  | .unread => .no\n  | .absent => if f.linksWhole then .no else .unknown",
     "liveT_le"),
    ("no-link-of-a-listing-not-whole",
     "  | .absent => if f.linksWhole then .no else .unknown",
     "  | .absent => .no",
     "liveT_le"),
    ("no-file-link-of-a-listing-not-whole",
     "someT f.linksWhole (f.links.map fun l =>",
     "someT true (f.links.map fun l =>",
     "fileBinT_le"),
    ("unread-record-makes-no-link",
     "      else .no\n  | .unread => .unknown\n  | .absent => if f.settled then .no else .unknown",
     "      else .no\n  | .unread => .no\n  | .absent => if f.settled then .no else .unknown",
     "fieldBinT_le"),
    ("unread-record-has-no-atom",
     "  | .read b => ofBool (b.valid && (p == isRecord || b.un p))\n  | .unread => .unknown",
     "  | .read b => ofBool (b.valid && (p == isRecord || b.un p))\n  | .unread => .no",
     "unT_le"),
    ("unlisted-name-is-no-record",
     "  | .unread => .unknown\n  | .absent => if f.settled then .no else .unknown\n\n/-- The view",
     "  | .unread => .unknown\n  | .absent => .no\n\n/-- The view",
     "unT_le"),
]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", required=True, help="command that checks one Lean file")
    ap.add_argument("--only", default="", help="run the mutants whose name contains this")
    args = ap.parse_args()
    check = shlex.split(args.check)
    text = (HERE / "Rule.lean").read_text()

    def accepts(body: str) -> tuple[bool, str]:
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "Rule.lean"
            f.write_text(body)
            r = subprocess.run(check + [str(f)], capture_output=True, text=True)
            return r.returncode == 0, r.stdout + r.stderr

    ok, out = accepts(text)
    if not ok:
        print("MUTANTS: the file itself is refused\n" + out[-2000:])
        return 1
    survivors = []
    ran = 0
    for name, old, new, law in MUTANTS:
        if args.only not in name:
            continue
        if text.count(old) != 1:
            print(f"{name}: the text to change is found {text.count(old)} times")
            survivors.append(name)
            continue
        ran += 1
        ok, out = accepts(text.replace(old, new))
        named = law in out
        print(f"{name}: {'SURVIVES' if ok else 'killed'} (law {law}{'' if ok or named else ', refused elsewhere'})")
        if ok:
            survivors.append(name)
    if survivors:
        print("MUTANTS: " + ", ".join(survivors))
        return 1
    print(f"MUTANTS ok: {ran} killed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
