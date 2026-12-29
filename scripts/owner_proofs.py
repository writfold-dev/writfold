#!/usr/bin/env python3
"""Digest record and runner for the standalone `owner` Lean proofs (#1795).

`scripts/owner_proofs.py check` reads `owner-proofs.json` and checks that its
recorded SHA-256 matches the current `crates/writfold-harness-view/src/owner/**`,
`proofs/owner/**`, and the pinned `tauten-lean` image in `compose.proofs.yaml`.
It starts no container and runs in milliseconds.

`scripts/owner_proofs.py run` runs `proofs/owner/gate.sh` inside the pinned
`tauten-lean` container and writes `owner-proofs.json`.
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
RECORD = ROOT / "owner-proofs.json"
COMPOSE = ROOT / "compose.proofs.yaml"
INPUT_DIRS = (ROOT / "crates/writfold-harness-view/src/owner", ROOT / "proofs/owner")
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
        print(
            f"FAIL: missing {RECORD.relative_to(ROOT)}; run 'python3 scripts/owner_proofs.py run'",
            file=sys.stderr,
        )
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
            "run 'python3 scripts/owner_proofs.py run'",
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
    if rec.get("mutants", 0) < 34 or rec.get("theorems", 0) < 59:
        print(f"FAIL: {RECORD.relative_to(ROOT)} did not record a passing owner gate", file=sys.stderr)
        return 1
    print(
        f"OWNER_PROOFS_RECORD ok: {rec['theorems']} theorems, "
        f"{rec['required_claims']} required claims, {rec['mutants']} mutants, "
        f"{count} inputs ({digest[:12]})"
    )
    return 0


def cmd_run() -> int:
    digest, image, count = compute_digest()
    started = time.monotonic()
    cmd = [
        "docker", "run", "--rm",
        "-v", f"{ROOT}:/workspace:ro",
        image,
        "bash", "/workspace/proofs/owner/gate.sh",
    ]
    proc = subprocess.run(cmd, text=True, capture_output=True)
    elapsed = round(time.monotonic() - started, 2)
    sys.stdout.write(proc.stdout)
    sys.stderr.write(proc.stderr)
    if proc.returncode != 0:
        return proc.returncode

    combined = proc.stdout + proc.stderr
    audit_m = re.search(r"AXIOM_AUDIT ok:\s*(\d+)\s+theorems,\s*(\d+)\s+required claims", combined)
    mut_m = re.search(r"MUTANTS ok:\s*(\d+)\s+mutants", combined)
    if not audit_m or not mut_m:
        print("FAIL: could not parse audit/mutant summary from gate output", file=sys.stderr)
        return 1

    rec = {
        "schema_version": 1,
        "image": image,
        "inputs_sha256": digest,
        "input_files": count,
        "theorems": int(audit_m.group(1)),
        "required_claims": int(audit_m.group(2)),
        "mutants": int(mut_m.group(1)),
        "elapsed_seconds": elapsed,
        "recorded_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }
    RECORD.write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(
        f"Wrote {RECORD.relative_to(ROOT)} ({elapsed}s, "
        f"{rec['theorems']} theorems, {rec['mutants']} mutants)"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("check", "run"))
    args = parser.parse_args()
    return cmd_check() if args.action == "check" else cmd_run()


if __name__ == "__main__":
    raise SystemExit(main())
