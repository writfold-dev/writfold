#!/usr/bin/env python3
"""tauten adapter for the `proofs` gate (docs/writfold/tauten-adoption.md).

Runs inside the gate image (proofs/tauten-gate.sh starts it). It runs the
unchanged gate, `sh proofs/gate.sh`, passes its output through to stderr and
prints what it established as `TAUTEN-PROOFS <json>` lines on stdout, the
result lines `cargo tauten proofs` reads (tauten's docs/proofs/README.md, P5):

  extract  ok once gate.sh starts its drift check
  drift    ok once gate.sh starts `lake build`
  build    ok once gate.sh starts the axiom audit
  audit    ok once gate.sh starts the core mutants and Audit.lean printed
           AXIOM_AUDIT ok; one theorem line per `AXIOMS` line it printed
  mutants  ok once gate.sh printed `proofs gate: OK`; one mutant line per
           `calibration:` (killed, with the theorems that broke) or `FAIL`
           line of proofs/mutants.py, with the translation files the mutant
           `changed` and the Lean files Lake `rebuilt` under it (its
           `MUTANT-FILES` line, #361); a `NOT-RUN` mutant (not started
           after a new or changed mutant failed first, #364) gets no line,
           and the stage is `fail`

Before the `tools` stage it prints what the gate runs on, as `tool` lines
(#361): the ID of the proofs image's toolchain stage (TAUTEN_PROOFS_IMAGE_ID,
set by proofs/tauten-gate.sh) and the versions of Lean, Charon and Aeneas. A
ship run reuses no result recorded under other tools. After the audit it
passes on Audit.lean's `USES` lines (what each theorem's checked proof uses
of the translation), which tauten checks against what it bound.

After a passing build it also runs proofs/Total.lean, which lists the
theorems of tauten's total shape (`∀ args, f args ⦃ _ ⦄`, no hypotheses), as
`total` lines. Nothing here decides an outcome, and a stage that gate.sh did
not reach is reported `fail`, never `ok`. The exit status is gate.sh's.

A failed core mutant (laws/core_mutants.py) is reported as a `survived`
mutant line, but no claim lists a core mutant and tauten records claims whose
own mutants were killed, so the line alone would not stop a record. When the
core mutant stage fails, a failed `preflight` stage is reported too: tauten
then writes nothing and exits 1, and the record does not move past a core
mutant that was not rejected.
"""
from pathlib import Path
import json
import os
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
ALLOWED = {"propext", "Classical.choice", "Quot.sound"}
AXIOMS = re.compile(r"AXIOMS (?P<name>\S+): \[(?P<axioms>[^\]]*)\]", re.S)
TOTAL = re.compile(r"TOTAL (?P<theorem>\S+) (?P<function>\S+)")
USES = re.compile(r"USES (?P<name>\S+): \[(?P<names>[^\]]*)\]", re.S)
FILES = re.compile(r"^MUTANT-FILES (?P<name>\S+) (?P<json>\{.*\})$", re.M)
KILLED = re.compile(r"^calibration: (?P<name>\S+) rejected by (?P<broken>.+)$", re.M)
FAILED = re.compile(r"^FAIL (?P<name>[\w-]+): (?P<detail>.+)$", re.M)
NOT_RUN = re.compile(r"^NOT-RUN ", re.M)
TAUTEN_LINE = re.compile(r"^TAUTEN-PROOFS\s+(?P<json>\{.*\})$", re.M)
CORE_FAILED = re.compile(r"^FAIL core (?P<name>[\w-]+): (?P<detail>.+)$", re.M)
# The stamps gate.sh prints when the core mutant stage starts and when the
# kernel mutants, which follow it, do.
CORE_STAGE = "] core mutants"
KERNEL_STAGE = "] mutant calibration"
# The stamp gate.sh prints when a stage starts, which means the one before passed.
REACHED = {
    "extract": "drift check against proofs/Extracted",
    "drift": "] lake build",
    "build": "] axiom audit",
    "audit": CORE_STAGE,
    "mutants": "] proofs gate: OK",
}


def emit(**fields) -> None:
    print("TAUTEN-PROOFS " + json.dumps(fields, sort_keys=True), flush=True)


def tools_report() -> None:
    """The `tool` lines, before the `tools` stage (#361): what a recorded
    result was made with."""
    image = os.environ.get("TAUTEN_PROOFS_IMAGE_ID")
    if image:
        emit(tool="proofs-image", identity=image)
    for name, command in (("lean", ["lean", "--version"]), ("charon", ["charon", "version"]),
                          ("aeneas", ["aeneas", "-version"])):
        try:
            text = subprocess.run(command, capture_output=True, text=True, check=False).stdout
        except OSError:
            continue
        text = " ".join(text.split())
        if text:
            emit(tool=name, identity=text)


def core_failure(output: str, status: int) -> None:
    """Report a failed core mutant stage, so that tauten records nothing."""
    if status == 0 or CORE_STAGE not in output or KERNEL_STAGE in output:
        return
    names = []
    for match in CORE_FAILED.finditer(output):
        names.append(match.group("name"))
        emit(mutant=match.group("name"), status="survived", detail=match.group("detail"))
    what = ", ".join(names) or "see the gate's output"
    emit(stage="preflight", status="fail", detail=f"the core mutant stage failed: {what}")


def main() -> int:
    tools_report()
    missing = [tool for tool in ("charon", "aeneas", "lake", "python3") if shutil.which(tool) is None]
    if missing:
        emit(stage="tools", status="missing", detail=f"not on PATH: {', '.join(missing)}")
        return 3
    emit(stage="tools", status="ok")

    # Arguments (`--only a,b` from `[gate] try`) select the mutants (#91).
    gate = subprocess.Popen(["sh", "proofs/gate.sh", *sys.argv[1:]], cwd=ROOT, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True)
    lines = []
    assert gate.stdout is not None
    for line in gate.stdout:
        sys.stderr.write(line)
        sys.stderr.flush()
        lines.append(line)
    status = gate.wait()
    output = "".join(lines)
    core_failure(output, status)

    for stage, stamp in REACHED.items():
        reached = stamp in output
        if stage == "audit":
            reached = reached and "AXIOM_AUDIT ok" in output
        if stage == "mutants":
            # A mutant not started after a new or changed one failed (#364)
            # gets no result line, and the stage fails whatever the status.
            reached = reached and status == 0 and not NOT_RUN.search(output)
        if stage == "build" and reached:
            # the audit's per-theorem results, printed before AXIOM_AUDIT
            # Lake replays a module's messages (`info: Audit.lean:…: AXIOMS …`)
            # beside the audit's own lines: each theorem is reported once,
            # failing if any of its lines names another axiom.
            audited: dict[str, tuple[bool, set[str]]] = {}
            for match in AXIOMS.finditer(output):
                axioms = {a.strip() for a in match.group("axioms").split(",") if a.strip()}
                name = match.group("name")
                prev_ok, prev_axioms = audited.get(name, (True, set()))
                audited[name] = (prev_ok and axioms <= ALLOWED, prev_axioms | axioms)
            for name, (ok, axioms) in audited.items():
                emit(theorem=name, status="ok" if ok else "fail", axioms=sorted(axioms))
            # What each theorem's proof uses of the translation (#94, #361),
            # once per theorem (Lake replays the audit's messages).
            used: dict[str, list[str]] = {}
            for match in USES.finditer(output):
                used.setdefault(match.group("name"),
                                [n.strip() for n in match.group("names").split(",") if n.strip()])
            for name, names in used.items():
                emit(theorem=name, uses=names)
        if stage == "build" and reached:
            total = subprocess.run(["lake", "env", "lean", "Total.lean"], cwd=ROOT / "proofs",
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            sys.stderr.write(total.stdout)
            if total.returncode == 0:
                for match in TOTAL.finditer(total.stdout):
                    emit(total=match.group("theorem"), function=match.group("function"))
        if stage == "audit" and reached:
            files = {m.group("name"): json.loads(m.group("json")) for m in FILES.finditer(output)}
            emitted_mutants: set[str] = set()
            for match in TAUTEN_LINE.finditer(output):
                record = json.loads(match.group("json"))
                if "mutant" in record:
                    emitted_mutants.add(record["mutant"])
                    emit(**record)
            for match in KILLED.finditer(output):
                if match.group("name") not in emitted_mutants:
                    broken = sorted(t.strip() for t in match.group("broken").split(","))
                    emit(mutant=match.group("name"), status="killed", broken=broken,
                         **files.get(match.group("name"), {}))
            for match in FAILED.finditer(output):
                if match.group("name") not in emitted_mutants:
                    emit(mutant=match.group("name"), status="survived", detail=match.group("detail"),
                         **files.get(match.group("name"), {}))
        emit(stage=stage, status="ok" if reached else "fail")
        if not reached:
            break
    return status


if __name__ == "__main__":
    sys.exit(main())
