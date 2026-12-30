#!/usr/bin/env python3
"""Speed gate for the byte matcher (#1688): counts K1–K6 fail the gate,
times T1–T3 are reported when past their marks and refuse nothing (as
`scripts/kb_timing.py` does).

    python3 scripts/words_timing.py BINARY [--paths FILE] [--json OUT]
    python3 scripts/words_timing.py --self-test
"""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys

# Marks in milliseconds (warn only, never fail).
MARKS_MS = {
    "t1_median_ms": ("T1 (100k paths key median)", 16.0),
    "t2_worst_ms": ("T2 (500 names key)", 1.0),
    "t3_ingest_ms": ("T3 (100k paths ingest)", 50.0),
}

SLICE_LIMIT = 8192
INPUT_LIMIT = 1024
PASSES_LIMIT = 5


def judge_counts(counts: dict) -> list[str]:
    """Return one failure line for each violated K1–K6 budget; empty on pass."""
    bad: list[str] = []
    if not counts.get("k1_narrowing_ok", False):
        bad.append("K1: extending key read candidates outside the prior match set")
    allocs = counts.get("k2_max_key_allocations", 1)
    if allocs > 0:
        bad.append(f"K2: key allocated {allocs} times (budget 0)")
    zzq = counts.get("k3_zzq_read", 1)
    if zzq > 0:
        bad.append(f"K3: read {zzq} candidates lacking a typed letter (budget 0)")
    passes = counts.get("k4_max_passes", PASSES_LIMIT + 1)
    if passes > PASSES_LIMIT:
        bad.append(f"K4: candidate scanned {passes} times (budget {PASSES_LIMIT})")
    slice_size = counts.get("k5_slice_size", SLICE_LIMIT + 1)
    if slice_size > SLICE_LIMIT or slice_size <= 0:
        bad.append(f"K5: names thread slice size {slice_size} (budget <= {SLICE_LIMIT})")
    inp = counts.get("k6_input_examined", INPUT_LIMIT + 1)
    if inp > INPUT_LIMIT:
        bad.append(f"K6: input thread examined {inp} candidates (budget {INPUT_LIMIT})")
    pubs = counts.get("k6_publishes_in_one_frame", 1)
    if pubs > 1:
        bad.append(f"K6: published {pubs} times in one frame (budget 1)")
    return bad


def judge_times(times: dict) -> list[str]:
    """Return one warning line for each T1–T3 mark exceeded; never fails."""
    slow: list[str] = []
    for key, (label, limit) in MARKS_MS.items():
        value = times.get(key)
        if value is not None and value > limit:
            slow.append(f"{label}: {value:.2f} ms is past mark {limit:g} ms")
    return slow


def verdict(slow: list[str], bad: list[str]) -> int:
    for line in slow:
        print(f"words_timing: note, not a failure: {line}", file=sys.stderr)
    for line in bad:
        print(f"words_timing: FAIL: {line}", file=sys.stderr)
    return 1 if bad else 0


def run(binary: str, paths: str | None, out: str | None) -> int:
    argv = [binary, "--json"]
    if paths:
        argv += ["--paths", paths]
    done = subprocess.run(argv, text=True, capture_output=True, check=False)
    if done.returncode != 0:
        raise SystemExit(f"words_timing: {binary} exited {done.returncode}: {done.stderr.strip()}")
    data = json.loads(done.stdout)
    if out:
        Path(out).write_text(json.dumps(data, indent=2) + "\n")
    counts = data["counts"]
    times = data["times_ms"]
    print(f"K1 narrowing_ok={counts['k1_narrowing_ok']}  "
          f"K2 allocs={counts['k2_max_key_allocations']}  "
          f"K3 zzq_read={counts['k3_zzq_read']}  "
          f"K4 max_passes={counts['k4_max_passes']}  "
          f"K5 slice={counts['k5_slice_size']}  "
          f"K6 input={counts['k6_input_examined']}")
    print(f"T1 median={times['t1_median_ms']} ms (mark 16)  "
          f"T2 worst={times['t2_worst_ms']} ms (mark 1)  "
          f"T3 ingest={times['t3_ingest_ms']} ms (mark 50)")
    return verdict(judge_times(times), judge_counts(counts))


def self_test() -> int:
    """Verify every one of K1–K6 fails on a planted violation, while late
    T1–T3 warn and exit 0."""
    good_counts = {
        "k1_narrowing_ok": True,
        "k2_max_key_allocations": 0,
        "k3_zzq_read": 0,
        "k4_max_passes": 4,
        "k5_slice_size": 8192,
        "k6_input_examined": 1024,
        "k6_publishes_in_one_frame": 1,
    }
    if judge_counts(good_counts):
        print(f"words_timing self-test: clean counts rejected: {judge_counts(good_counts)}", file=sys.stderr)
        return 1
    planted = [
        ("K1:", {"k1_narrowing_ok": False}),
        ("K2:", {"k2_max_key_allocations": 1}),
        ("K3:", {"k3_zzq_read": 17}),
        ("K4:", {"k4_max_passes": 6}),
        ("K5:", {"k5_slice_size": 16384}),
        ("K6:", {"k6_input_examined": 1025}),
        ("K6:", {"k6_publishes_in_one_frame": 2}),
    ]
    for prefix, override in planted:
        case = dict(good_counts, **override)
        bad = judge_counts(case)
        if not any(line.startswith(prefix) for line in bad):
            print(f"words_timing self-test: planted {override} did not fail {prefix}: {bad}", file=sys.stderr)
            return 1
        if verdict([], bad) != 1:
            print(f"words_timing self-test: planted {override} exited 0", file=sys.stderr)
            return 1
    fast = {"t1_median_ms": 3.0, "t2_worst_ms": 0.05, "t3_ingest_ms": 8.0}
    slow = {"t1_median_ms": 22.0, "t2_worst_ms": 2.0, "t3_ingest_ms": 80.0}
    if judge_times(fast):
        print(f"words_timing self-test: fast times warned: {judge_times(fast)}", file=sys.stderr)
        return 1
    warnings = judge_times(slow)
    if len(warnings) != 3 or verdict(warnings, []) != 0:
        print(f"words_timing self-test: slow times failed or missed a mark: {warnings}", file=sys.stderr)
        return 1
    print("words_timing self-test: K1–K6 each fail on planted mistakes; late T1–T3 warn and exit 0")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--self-test"]:
        return self_test()
    if not argv or argv[0].startswith("-"):
        raise SystemExit(__doc__)
    binary, paths, out = argv[0], None, None
    rest = argv[1:]
    while rest:
        flag, value, rest = rest[0], rest[1] if len(rest) > 1 else None, rest[2:]
        if value is None:
            raise SystemExit(__doc__)
        if flag == "--paths":
            paths = value
        elif flag == "--json":
            out = value
        else:
            raise SystemExit(__doc__)
    return run(binary, paths, out)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
