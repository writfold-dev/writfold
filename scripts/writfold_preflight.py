#!/usr/bin/env python3
"""Admit the existing operator binding before any expensive Docker work."""
from __future__ import annotations

import argparse
import importlib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
NEXT = ("next: free room (`docker system df`, then `docker builder prune`; "
        "old worktrees' target/), then run again")


def amount(nbytes: int) -> str:
    return f"{nbytes / 2**30:.0f} GiB"


def room_line(free: dict, floors: dict) -> str:
    """What is free on each volume the gate needs, with the floor it refuses below."""
    said = [f"{name} {amount(free[name])} (floor {amount(floors[name])})"
            for name in sorted(floors) if name in free]
    return "room free: " + ", ".join(said)


def refusal(why: str, free: dict, floors: dict) -> str:
    """A refused admission with what is free now and the step; `why` alone when
    no volume measured here is under its floor."""
    if any(free[name] < floor for name, floor in floors.items() if name in free):
        return f"{why}; {room_line(free, floors)}\n{NEXT}"
    return why


def observed_free(state: Path) -> dict:
    """Free bytes of the gate's volumes, read without the admission."""
    usage = os.statvfs(state if state.exists() else Path.home())
    free = {"state": usage.f_bavail * usage.f_frsize}
    binding = json.loads((state / "storage.json").read_text())
    for volume, drive in (("external", binding.get("drive_letter", "B")), ("system", "C")):
        done = subprocess.run(["powershell.exe", "-NoProfile", "-Command", f"(Get-PSDrive {drive}).Free"],
                              cwd="/", capture_output=True, text=True, timeout=30, check=False)
        if done.returncode == 0 and done.stdout.strip().isdigit():
            free[volume] = int(done.stdout.strip())
    return free



def infrastructure_of(root: Path) -> Path:
    """The operator's ci-infra: `WRITFOLD_CI_INFRA`, else the folder beside
    `root`, else the one beside the main checkout that `root` is a worktree of
    (a cut runs its claims step in a detached worktree elsewhere, #1326)."""
    if named := os.environ.get("WRITFOLD_CI_INFRA"):
        return Path(named).resolve()
    beside = root.parent / "ci-infra"
    if not (beside / "ci_infra/storage.py").is_file():
        done = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                              cwd=root, capture_output=True, text=True, check=False)
        if done.returncode == 0:
            return (Path(done.stdout.strip()).parent.parent / "ci-infra").resolve()
    return beside.resolve()


def check() -> dict:
    infrastructure = infrastructure_of(ROOT)
    state = Path(os.environ.get("WRITFOLD_CI_STATE", str(Path.home() / ".local/share/buildbot-ci"))).resolve()
    if not (infrastructure / "ci_infra/storage.py").is_file():
        raise ValueError("Existing ci_infra storage admission is unavailable; set WRITFOLD_CI_INFRA")
    if not (state / "storage.json").is_file():
        raise ValueError("No operator storage binding; refusing an unadmitted Docker store")
    sys.path.insert(0, str(infrastructure))
    storage = importlib.import_module("ci_infra.storage")
    floors = json.loads((state / "storage.json").read_text()).get("minimum_free_bytes", {})
    try:
        admitted = storage.check(state)
    except ValueError as error:
        try:
            free = observed_free(state)
        except (OSError, subprocess.SubprocessError, ValueError):
            raise error
        raise ValueError(refusal(str(error), free, floors)) from error
    if admitted is None:
        raise ValueError("Storage admission returned no binding")
    info = subprocess.run(
        ["docker", "info", "--format", '{"cpus":{{.NCPU}},"memory_bytes":{{.MemTotal}}}'],
        capture_output=True, text=True, check=True, timeout=30,
    )
    available = json.loads(info.stdout)
    resources = json.loads((ROOT / "qualification/resources.json").read_text())["allocation"]
    if available["cpus"] < resources["cpus"] or available["memory_bytes"] < resources["memory_bytes"]:
        raise ValueError("Configured qualification allocation exceeds available Docker resources")
    return {"schema_version": 1, "storage": admitted, "resources": resources,
            # The drive's floor is judged on what is left once WSL's disk is full.
            "room": room_line(dict(admitted["free_bytes"], external=admitted["external_uncommitted_bytes"]), floors),
            "available": available, "binding": str(state / "storage.json"),
            "admission_source": str(infrastructure / "ci_infra/storage.py")}


def main() -> int:
    argparse.ArgumentParser(description=__doc__).parse_args()
    try:
        admitted = check()
        print(json.dumps(admitted, indent=2, sort_keys=True))
        print(admitted["room"], file=sys.stderr)
        return 0
    except (ValueError, OSError, ImportError, subprocess.SubprocessError) as error:
        print(f"Writfold preflight refused: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
