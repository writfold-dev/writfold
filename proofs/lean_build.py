"""What a calibration reads from a Lean build (#361): the declarations of a
theorem file, the theorems a failed `lake build` attributes errors to, and
the runner's job and thread settings. Shared by proofs/mutants.py (kernel
mutants) and laws/core_mutants.py (the calculus's core mutants); a non-Lean
file under proofs/, so tauten binds every claim to it, and
scripts/release claims re-runs the core mutants when it changes.
"""
from pathlib import Path
import os
import re
import subprocess

# lake reports `error: <path>.lean:<line>:<col>: <message>`
ERROR = re.compile(r"^error:\s*(?P<file>[^\s:]+\.lean):(?P<line>\d+):(?P<col>\d+):", re.M)
DECLARATION = re.compile(r"^(?:@\[[^\]]*\]\s*)?(?:private\s+|protected\s+)?(?:theorem|lemma|def|abbrev|instance)\s+(?P<name>[^\s:(]+)", re.M)
NAMESPACE = re.compile(r"^namespace\s+(?P<name>\S+)", re.M)


def declarations(path: Path) -> list[tuple[int, str]]:
    """(line, fully qualified name) of every declaration in a theorem file."""
    stack: list[str] = []
    found = []
    # Lean reports a declaration's error at the start of its doc comment.
    doc: int | None = None
    for number, line in enumerate(path.read_text().splitlines(), start=1):
        if match := NAMESPACE.match(line):
            stack.append(match.group("name"))
            doc = None
            continue
        if line.startswith("end ") and stack:
            stack.pop()
            doc = None
            continue
        if line.startswith("/--") and doc is None:
            doc = number
        if match := DECLARATION.match(line):
            prefix = "".join(f"{n}." for n in stack)
            found.append((doc or number, prefix + match.group("name")))
            doc = None
        elif not line.strip():
            doc = None
    return found


def attribute(file: Path, line: int) -> str | None:
    enclosing = None
    for start, name in declarations(file):
        if start <= line:
            enclosing = name
    return enclosing


def failing_theorems(output: str, project: Path) -> tuple[set[str], list[str]]:
    failures: set[str] = set()
    unattributed: list[str] = []
    for match in ERROR.finditer(output):
        file = (project / match.group("file")).resolve()
        try:
            relative = file.relative_to(project)
        except ValueError:
            unattributed.append(match.group(0))
            continue
        if relative.parts[0] not in ("Writfold", "Calculus") or not file.exists():
            unattributed.append(str(relative))
            continue
        name = attribute(file, int(match.group("line")))
        if name is None:
            unattributed.append(str(relative))
        else:
            failures.add(name)
    return failures, unattributed


def failing_files(output: str, project: Path) -> set[str]:
    """The Lean files (relative to the project) a build reported errors in."""
    found = set()
    for match in ERROR.finditer(output):
        try:
            found.add((project / match.group("file")).resolve().relative_to(project).as_posix())
        except ValueError:
            continue
    return found


def run(command: list[str], cwd: Path) -> subprocess.CompletedProcess:
    return subprocess.run(command, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          text=True, timeout=1800, env=dict(os.environ, **THREADS))


# Mutants run side by side; each build's Lean threads share the cores (#95).
JOBS = max(1, int(os.environ.get("WRITFOLD_MUTANT_JOBS", "6") or "6"))
THREADS = {} if "LEAN_NUM_THREADS" in os.environ else \
    {"LEAN_NUM_THREADS": str(max(1, (os.cpu_count() or 1) // JOBS))}


def selection(argv: list[str]) -> tuple[bool, set[str] | None]:
    """`--check-sites` (only the pre-flight), `--only a,b` (those mutants;
    empty means none, as `cargo tauten proofs --level ship` asks when every
    claim's inputs are unchanged), or names as arguments; nothing selects all.
    """
    if argv == ["--check-sites"]:
        return True, set()
    if argv[:1] == ["--only"]:
        if len(argv) != 2:
            raise SystemExit("usage: --only NAME[,NAME...]")
        return False, {n for n in argv[1].split(",") if n}
    return False, set(argv) or None
