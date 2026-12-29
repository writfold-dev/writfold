#!/usr/bin/env python3
"""Digest record and runner for the separate `writfold-cells` Lean proofs (#1400).

`scripts/cells_proofs.py check` reads `cells-proofs.json` and checks that its
recorded SHA-256 matches the current `crates/writfold-cells/**`, `proofs/cells/**`,
and the pinned `tauten-lean` image in `compose.proofs.yaml`. It starts no
container and runs in milliseconds inside the quality gate and release preflight.

`scripts/cells_proofs.py run` runs `proofs/cells/gate.sh` inside the pinned
`tauten-lean` container and writes `cells-proofs.json`.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RECORD = ROOT / "cells-proofs.json"
COMPOSE = ROOT / "compose.proofs.yaml"
INPUT_DIRS = (ROOT / "crates/writfold-cells", ROOT / "proofs/cells")
SKIP_NAMES = {".lake", "target", "__pycache__"}


def pinned_image() -> str:
    text = COMPOSE.read_text(encoding="utf-8")
    match = re.search(r"^\s*image:\s*(\S+)\s*$", text, re.MULTILINE)
    if not match:
        raise RuntimeError(f"could not find image in {COMPOSE}")
    return match.group(1)


def input_files() -> list[Path]:
    files: list[Path] = []
    for base in INPUT_DIRS:
        if not base.exists():
            continue
        for path in sorted(base.rglob("*")):
            if any(part in SKIP_NAMES for part in path.parts):
                continue
            if path.is_file():
                files.append(path)
    return sorted(files, key=lambda p: p.relative_to(ROOT).as_posix())


def compute_digest() -> tuple[str, str, int]:
    image = pinned_image()
    h = hashlib.sha256()
    h.update(f"image:{image}\n".encode("utf-8"))
    files = input_files()
    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        data = path.read_bytes()
        h.update(f"file:{rel}:{len(data)}\n".encode("utf-8"))
        h.update(data)
        h.update(b"\n")
    return h.hexdigest(), image, len(files)


def cmd_check() -> int:
    if not RECORD.exists():
        print(f"FAIL: missing {RECORD.relative_to(ROOT)}; run 'python3 scripts/cells_proofs.py run'", file=sys.stderr)
        return 1
    try:
        rec = json.loads(RECORD.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        print(f"FAIL: invalid JSON in {RECORD.relative_to(ROOT)}: {exc}", file=sys.stderr)
        return 1
    digest, image, count = compute_digest()
    if rec.get("inputs_sha256") != digest:
        print(
            f"FAIL: {RECORD.relative_to(ROOT)} is stale "
            f"(recorded {rec.get('inputs_sha256')}, current {digest}); "
            "run 'python3 scripts/cells_proofs.py run'",
            file=sys.stderr,
        )
        return 1
    if rec.get("image") != image:
        print(
            f"FAIL: {RECORD.relative_to(ROOT)} image mismatch "
            f"(recorded {rec.get('image')}, pinned {image})",
            file=sys.stderr,
        )
        return 1
    if rec.get("failures") != 0 or rec.get("claims", 0) < 15:
        print(f"FAIL: {RECORD.relative_to(ROOT)} did not record a passing calibration", file=sys.stderr)
        return 1
    print(
        f"CELLS_PROOFS_RECORD ok: {rec['claims']} claims, "
        f"{rec['perturbations']} perturbations, {rec['theorems']} theorems, "
        f"{count} inputs ({digest[:12]})"
    )
    return 0


def cmd_run() -> int:
    digest, image, count = compute_digest()
    started = time.monotonic()
    cmd = [
        "docker", "run", "--rm",
        "-v", f"{ROOT}:/workspace:ro",
        "-v", "writfold-proofs-cells-lake:/cache/cells-lake",
        "-e", "WRITFOLD_CELLS_LAKE_CACHE=/cache/cells-lake",
        image,
        "bash", "/workspace/proofs/cells/gate.sh",
    ]
    proc = subprocess.run(cmd, text=True, capture_output=True)
    elapsed = round(time.monotonic() - started, 2)
    sys.stdout.write(proc.stdout)
    sys.stderr.write(proc.stderr)
    if proc.returncode != 0:
        return proc.returncode

    audit_m = re.search(r"AXIOM_AUDIT ok:\s*(\d+)\s+theorems,\s*(\d+)\s+required claims", proc.stdout + proc.stderr)
    cal_m = re.search(
        r"CALIBRATE_SUMMARY\s+claims=(\d+)\s+perturbations=(\d+)\s+failures=(\d+)",
        proc.stdout,
    )
    if not cal_m:
        print("FAIL: could not parse CALIBRATE_SUMMARY from gate output", file=sys.stderr)
        return 1
    claims = int(cal_m.group(1))
    perturbations = int(cal_m.group(2))
    failures = int(cal_m.group(3))
    if failures != 0:
        print(f"FAIL: calibration reported {failures} failures", file=sys.stderr)
        return 1

    rec = {
        "schema_version": 1,
        "image": image,
        "inputs_sha256": digest,
        "input_files": count,
        "claims": claims,
        "perturbations": perturbations,
        "failures": failures,
        "theorems": int(audit_m.group(1)) if audit_m else 0,
        "required_claims": int(audit_m.group(2)) if audit_m else 0,
        "elapsed_seconds": elapsed,
        "recorded_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }
    RECORD.write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {RECORD.relative_to(ROOT)} ({elapsed}s, {claims} claims, {perturbations} perturbations)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("check", "run"))
    args = parser.parse_args()
    return cmd_check() if args.action == "check" else cmd_run()


if __name__ == "__main__":
    raise SystemExit(main())
