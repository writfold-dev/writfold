#!/usr/bin/env python3
"""Count `.vocab` edits followed by lint/vocab refusals, grouped by error code (#1762).

Reads one or more session JSONL files (each line a JSON event with `tool`/`kind`
and optional `path`, `command`, `exit`, `stderr`/`output`), tracks writes to
`*.vocab` files, and attributes subsequent `error[<code>]` diagnostics from
`writfold kb lint` or `writfold kb vocab check` until the next clean pass or
non-vocab edit.

Usage:
  python3 scripts/vocab_refusals.py SESSION.jsonl [SESSION2.jsonl ...]
  python3 scripts/vocab_refusals.py --json SESSION.jsonl ...
  python3 scripts/vocab_refusals.py --self-test
"""

from __future__ import annotations

import argparse
import collections
import json
import pathlib
import re
import sys
import tempfile

ERROR_CODE_RE = re.compile(r"error\[([a-z0-9._-]+)\]")


def is_vocab_write(event: dict) -> bool:
    tool = str(event.get("tool") or event.get("name") or "").lower()
    if tool in ("write", "edit", "write_file", "edit_file", "create_file"):
        path = str(event.get("path") or event.get("file") or "")
        return path.endswith(".vocab")
    if event.get("kind") == "vocab_write":
        return True
    return False


def is_vocab_check(event: dict) -> bool:
    cmd = str(event.get("command") or event.get("cmd") or "")
    if "kb lint" in cmd or "kb vocab" in cmd:
        return True
    return event.get("kind") == "vocab_check"


def extract_error_codes(event: dict) -> list[str]:
    text = "\n".join(
        str(event.get(k) or "") for k in ("stderr", "stdout", "output", "error")
    )
    return ERROR_CODE_RE.findall(text)


def count_events(events: list[dict]) -> dict:
    """Count `.vocab` writes, refused checks after a write, and counts per error code."""
    writes = 0
    refused_checks = 0
    pending_write = False
    by_code: collections.Counter[str] = collections.Counter()

    for ev in events:
        if is_vocab_write(ev):
            writes += 1
            pending_write = True
            continue
        if is_vocab_check(ev):
            exit_code = ev.get("exit", ev.get("code", 0))
            codes = extract_error_codes(ev)
            if pending_write and (exit_code not in (0, None) or codes):
                refused_checks += 1
                if codes:
                    for code in codes:
                        by_code[code] += 1
                else:
                    by_code["unknown"] += 1
            elif exit_code == 0 and not codes:
                pending_write = False

    return {
        "vocab_writes": writes,
        "refused_checks": refused_checks,
        "by_code": dict(sorted(by_code.items(), key=lambda kv: (-kv[1], kv[0]))),
    }


def load_jsonl(paths: list[pathlib.Path]) -> list[dict]:
    events: list[dict] = []
    for path in paths:
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            obj = json.loads(line)
            if isinstance(obj, dict):
                events.append(obj)
    return events


def self_test() -> int:
    sample = [
        {"tool": "write_file", "path": ".writfold/vocabulary/harbor.vocab"},
        {
            "tool": "shell",
            "command": "writfold kb lint",
            "exit": 2,
            "stderr": (
                "error[value.bare]: `retired` is no variable, kind or relation\n"
                "error[word.equals]: one `=` compares\n"
            ),
        },
        {"tool": "edit_file", "path": ".writfold/vocabulary/harbor.vocab"},
        {
            "tool": "shell",
            "command": "writfold kb vocab check",
            "exit": 3,
            "stderr": "error[value.bare]: `active` is no variable, kind or relation\n",
        },
        {"tool": "edit_file", "path": ".writfold/vocabulary/harbor.vocab"},
        {
            "tool": "shell",
            "command": "writfold kb lint",
            "exit": 0,
            "stdout": "# definitions=1 errors=0\n",
        },
        # A refusal with no preceding vocab write is not counted against a write.
        {
            "tool": "shell",
            "command": "writfold kb lint",
            "exit": 2,
            "stderr": "error[policy.cost]: plan cost above limit\n",
        },
    ]
    with tempfile.TemporaryDirectory() as tmp:
        p = pathlib.Path(tmp) / "session.jsonl"
        p.write_text("\n".join(json.dumps(e) for e in sample) + "\n", encoding="utf-8")
        got = count_events(load_jsonl([p]))
    expected = {
        "vocab_writes": 3,
        "refused_checks": 2,
        "by_code": {"value.bare": 2, "word.equals": 1},
    }
    if got != expected:
        sys.stderr.write(f"self-test failed:\n got:      {got}\n expected: {expected}\n")
        return 1
    print("vocab_refusals.py self-test ok")
    return 0


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description="Count .vocab write refusals by error code.")
    ap.add_argument("files", nargs="*", help="Session JSONL file(s)")
    ap.add_argument("--json", action="store_true", help="Emit JSON summary")
    ap.add_argument("--self-test", action="store_true", help="Run built-in unit test")
    args = ap.parse_args(argv)
    if args.self_test:
        return self_test()
    if not args.files:
        ap.error("pass one or more session JSONL files, or --self-test")
    events = load_jsonl([pathlib.Path(f) for f in args.files])
    summary = count_events(events)
    if args.json:
        print(json.dumps(summary, indent=2))
    else:
        print(
            f"vocab_writes={summary['vocab_writes']} refused_checks={summary['refused_checks']}"
        )
        for code, count in summary["by_code"].items():
            print(f"  {code}: {count}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
