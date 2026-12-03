#!/usr/bin/env python3
"""The TOML subset of the definition files against a conforming TOML parser (#336).

Runs `crates/writfold-kb/tests/toml_subset.rs`, which reads the grammar
corpus, the well-formedness fixtures, random documents of the page's L0
grammar (with and without tables) and each of them cut short with the
shipped reader, and dumps what each means. Each document is then read with
Python's `tomllib` (TOML 1.0, the interpreter's own, pinned with it).
Refused:

  - a document the reader accepts that `tomllib` refuses (the subset
    would read something that is not TOML);
  - a document the reader accepts that means something else to `tomllib`;
  - a document the reader refuses with no diagnostic.

A document `tomllib` accepts and the reader refuses is outside the subset:
counted, and fine, since it keeps its diagnostic. Tested, not proved.

    python3 scripts/toml_subset.py            run the Rust test and compare
    python3 scripts/toml_subset.py --self-test
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def compare(rows: list[dict]) -> tuple[list[str], str]:
    errors = []
    accepted = same = refused = outside = 0
    for row in rows:
        text = row["text"]
        try:
            theirs = tomllib.loads(text)
            valid = True
        except tomllib.TOMLDecodeError:
            theirs, valid = None, False
        if row["accepted"]:
            accepted += 1
            if not valid:
                errors.append(f"the reader accepts what TOML refuses:\n{text}")
            elif theirs != row["value"]:
                errors.append(f"read differently: ours {row['value']!r}, TOML {theirs!r}:\n{text}")
            else:
                same += 1
        else:
            refused += 1
            outside += int(valid)
            if not row["codes"]:
                errors.append(f"refused without a diagnostic:\n{text}")
    line = (f"TOML_SUBSET accepted={accepted} same={same} refused={refused} "
            f"outside_subset={outside}")
    return errors, line


def rows_of(text: str) -> list[dict]:
    """One JSON object per `\\n`. Not `splitlines`: a document may hold U+2028
    or U+0085, which JSON leaves unescaped and `splitlines` would cut at."""
    return [json.loads(line) for line in text.split("\n") if line.strip()]


def self_test() -> int:
    line = json.dumps({"text": "a = \"x\u2028\\u0085\"\n"}, ensure_ascii=False)
    assert len(rows_of(line + "\n" + line + "\n")) == 2, "a row is not cut at U+2028"
    good = {"text": 'a = "x"\n[t]\nb = [1, 2]\n', "accepted": True, "codes": [],
            "value": {"a": "x", "t": {"b": [1, 2]}}}
    errors, _ = compare([good])
    assert not errors, errors
    wrong = dict(good, value={"a": "y", "t": {"b": [1, 2]}})
    assert compare([wrong])[0], "a different meaning is refused"
    invalid = {"text": "a = \"x\nb", "accepted": True, "codes": [], "value": {}}
    assert compare([invalid])[0], "accepting non-TOML is refused"
    silent = {"text": "a = 1.5\n", "accepted": False, "codes": [], "value": None}
    assert compare([silent])[0], "a refusal needs a diagnostic"
    outside = dict(silent, codes=["syntax.subset"])
    errors, line = compare([outside])
    assert not errors and "outside_subset=1" in line, line
    print("toml_subset self-test: ok")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        return self_test()
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "subset.jsonl"
        env = dict(os.environ, WRITFOLD_TOML_SUBSET_OUT=str(out))
        test = subprocess.run(["cargo", "test", "--quiet", "-p", "writfold-kb", "--test", "toml_subset"],
                              cwd=ROOT, env=env)
        if test.returncode != 0:
            print("toml_subset: the Rust test failed", file=sys.stderr)
            return 1
        rows = rows_of(out.read_text(encoding="utf-8"))
    errors, line = compare(rows)
    for error in errors[:20]:
        print(f"toml_subset: {error}", file=sys.stderr)
    print(line)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
