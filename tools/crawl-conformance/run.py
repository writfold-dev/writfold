"""Compare a trusted local executable with a directory of offline cases."""

import argparse
import re
import stat
import subprocess
import sys
import tempfile
from pathlib import Path


def entries(directory: Path) -> list[Path]:
    if not stat.S_ISDIR(directory.lstat().st_mode):
        raise ValueError(f"expected a directory, not a link or file: {directory}")
    return sorted(directory.iterdir())


def read_file(path: Path) -> bytes:
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError(f"expected a regular file: {path}")
    return path.read_bytes()


def files(root: Path) -> dict[Path, bytes]:
    result = {}
    pending = [root]
    while pending:
        for path in entries(pending.pop()):
            if stat.S_ISDIR(path.lstat().st_mode):
                pending.append(path)
            else:
                result[path.relative_to(root)] = read_file(path)
    return result


def layout(directory: Path, allowed: set[str]) -> set[str]:
    names = {path.name for path in entries(directory)}
    if extra := names - allowed:
        raise ValueError(f"unexpected entries in {directory}: {sorted(extra)}")
    return names


def differences(label: str, expected: dict[Path, bytes], actual: dict[Path, bytes]):
    for path in sorted(expected.keys() | actual.keys()):
        if path not in actual:
            yield f"missing {label}/{path}"
        elif path not in expected:
            yield f"unexpected {label}/{path}"
        elif actual[path] != expected[path]:
            yield f"different bytes: {label}/{path}"


def check(case: Path, impl: Path, timeout: int) -> list[str]:
    inputs = layout(case, {"config.toml", "world.json", "store.before", "expected"})
    expected = case / "expected"
    outputs = layout(expected, {"exit.txt", "out", "store"})
    raw = read_file(expected / "exit.txt")
    if not re.fullmatch(rb"[0-9]{1,3}\n?", raw) or int(raw) > 255:
        raise ValueError("expected/exit.txt must contain a decimal exit code (0-255)")
    code = int(raw)
    out = files(expected / "out")
    if not any(out.values()):
        raise ValueError("expected/out must contain at least one nonempty file")
    store = files(expected / "store") if "store" in outputs else {}
    before = files(case / "store.before") if "store.before" in inputs else {}

    with tempfile.TemporaryDirectory(prefix="crawl-case-") as tmp:
        work = Path(tmp)
        for name in ("config.toml", "world.json"):
            (work / name).write_bytes(read_file(case / name))
        (work / "out").mkdir()
        (work / "store").mkdir()
        for path, data in before.items():
            dest = work / "store" / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)

        result = subprocess.run(
            [
                impl,
                "run",
                "--config",
                "config.toml",
                "--world",
                "world.json",
                "--store",
                "store",
                "--out",
                "out",
            ],
            cwd=work,
            timeout=timeout,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )
        errors = []
        if result.returncode != code:
            errors.append(f"exit: expected {code}, got {result.returncode}")
        errors.extend(differences("out", out, files(work / "out")))
        errors.extend(differences("store", store, files(work / "store")))
        return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--impl", required=True, type=Path, help="local executable path"
    )
    parser.add_argument(
        "--fixtures", required=True, type=Path, help="directory of cases"
    )
    parser.add_argument(
        "--timeout", type=int, default=30, help="seconds per case (default: 30)"
    )
    args = parser.parse_args()
    if not 1 <= args.timeout <= 86400:
        parser.error("--timeout must be between 1 and 86400 seconds")
    try:
        cases = entries(args.fixtures)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    if not cases:
        parser.error(f"no cases in {args.fixtures}")

    failed = 0
    for case in cases:
        try:
            errors = check(case, args.impl.absolute(), args.timeout)
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            errors = [str(error)]
        if errors:
            failed += 1
            for error in errors:
                print(f"FAIL {case.name!r}: {error}", file=sys.stderr)
    print(f"{len(cases)} cases checked, {failed} failed")
    return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main())
