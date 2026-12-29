#!/usr/bin/env python3
"""Wiring test inventory, static checker, and planted-miswire runner (#1396).

Checks `laws/wiring.toml` against claimed kernels in `proofs/Calibrate.lean`
and non-test callers outside `crates/writfold-core/`:

    python3 laws/wiring.py              # static check + ratchet (quality gate)
    python3 laws/wiring.py --inventory  # print externally-called claimed kernels
    python3 laws/wiring.py --run        # run planted miswires (each must fail its test)
    python3 laws/wiring.py --self-test  # verify refusals on bad sites / grown ratchet
"""
from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
CALIBRATE = ROOT / "proofs" / "Calibrate.lean"
WIRING_TOML = HERE / "wiring.toml"
CORE_SRC = ROOT / "crates" / "writfold-core" / "src"

FN_RE = re.compile(r"fn\s*:=\s*`(writfold_core\.[\w.]+)")
TEST_FN_RE = re.compile(r"#\[(?:[\w:]+::)?test\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)")


def claimed_kernels(calibrate_path: Path = CALIBRATE) -> set[str]:
    """Every `writfold_core.*` function claimed in `proofs/Calibrate.lean`."""
    return set(FN_RE.findall(calibrate_path.read_text(encoding="utf-8")))


def strip_comments_and_tests(text: str) -> str:
    """Drop `#[cfg(test)]` tail and line comments so test-only calls are ignored."""
    m = re.search(r"^\s*#\[cfg\((?:any\()?\s*test\b", text, re.MULTILINE)
    if m:
        text = text[: m.start()]
    lines = []
    for line in text.splitlines():
        code = line.split("//", 1)[0]
        lines.append(code)
    return "\n".join(lines)


def expand_use_tree(prefix: str, body: str) -> list[tuple[str, str]]:
    """Expand a Rust `use` path (possibly with `{...}` and `as`) into `(local, full_path)`."""
    body = body.strip().rstrip(";")
    out: list[tuple[str, str]] = []
    if "{" not in body:
        if " as " in body:
            src, alias = [p.strip() for p in body.split(" as ", 1)]
        else:
            src = body.strip()
            alias = src.split("::")[-1]
        if src == "self":
            full = prefix
            local = alias if " as " in body else prefix.split("::")[-1]
        elif prefix:
            full = f"{prefix}::{src}"
            local = alias
        else:
            full = src
            local = alias
        if local and local != "*":
            out.append((local, full))
        return out

    idx = body.index("{")
    head = body[:idx].strip().rstrip(":")
    inner = body[idx + 1 : body.rindex("}")]
    new_prefix = f"{prefix}::{head}" if (prefix and head) else (head or prefix)
    # Split inner on top-level commas.
    depth = 0
    start = 0
    parts: list[str] = []
    for i, ch in enumerate(inner):
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        elif ch == "," and depth == 0:
            parts.append(inner[start:i])
            start = i + 1
    parts.append(inner[start:])
    for part in parts:
        part = part.strip()
        if part:
            out.extend(expand_use_tree(new_prefix, part))
    return out


def core_reexports() -> dict[str, str]:
    """Map re-exported `writfold_core::mod::item` paths to canonical `writfold_core.*` paths."""
    aliases: dict[str, str] = {}
    if not CORE_SRC.exists():
        return aliases
    for rs in CORE_SRC.rglob("*.rs"):
        rel = rs.relative_to(CORE_SRC)
        parts = list(rel.with_suffix("").parts)
        if parts[-1] in ("mod", "lib"):
            parts = parts[:-1]
        mod_path = ".".join(["writfold_core", *parts])
        text = strip_comments_and_tests(rs.read_text(encoding="utf-8"))
        for m in re.finditer(r"pub\s+use\s+([^;]+);", text):
            raw = " ".join(m.group(1).split())
            for local, target in expand_use_tree("", raw):
                target_norm = target.replace("::", ".")
                if target_norm.startswith("self."):
                    canon = f"{mod_path}.{target_norm.removeprefix('self.')}"
                elif target_norm.startswith("crate."):
                    canon = f"writfold_core.{target_norm.removeprefix('crate.')}"
                elif target_norm.startswith("super."):
                    parent = ".".join(["writfold_core", *parts[:-1]])
                    canon = f"{parent}.{target_norm.removeprefix('super.')}"
                else:
                    canon = f"{mod_path}.{target_norm}"
                lhs = f"{mod_path}.{local}"
                if canon != lhs and not canon.startswith(lhs + "."):
                    aliases[lhs] = canon
    return aliases


def resolve_kernel(candidate: str, claimed: set[str], reexports: dict[str, str]) -> str | None:
    """Resolve a dotted `writfold_core.*` path to a claimed kernel name."""
    seen: set[str] = set()
    cur = candidate
    while cur not in seen and len(seen) < 8:
        seen.add(cur)
        if cur in claimed:
            return cur
        # Inherent methods in Calibrate.lean sometimes carry `.impl.` before the method.
        parts = cur.split(".")
        if len(parts) >= 3:
            with_impl = ".".join(parts[:-1] + ["impl", parts[-1]])
            if with_impl in claimed:
                return with_impl
        # Try direct reexport or prefix reexport.
        if cur in reexports:
            cur = reexports[cur]
            continue
        rewrote = False
        for k, v in reexports.items():
            if cur.startswith(k + "."):
                cur = v + cur[len(k) :]
                rewrote = True
                break
        if not rewrote:
            break
    return None


def external_rs_files(root: Path = ROOT) -> list[Path]:
    """All non-test Rust source files outside `crates/writfold-core`."""
    files: list[Path] = []
    for base_name in ("crates", "apps"):
        base = root / base_name
        if not base.exists():
            continue
        for member in sorted(base.iterdir()):
            if member.name == "writfold-core" or not member.is_dir():
                continue
            src = member / "src"
            if not src.exists():
                continue
            for rs in sorted(src.rglob("*.rs")):
                # Skip dedicated test helper modules under src/.
                if rs.name == "tests.rs" or rs.name.endswith("_tests.rs") or "tests" in rs.relative_to(src).parts:
                    continue
                files.append(rs)
    return files


def scan_external_calls(claimed: set[str], root: Path = ROOT) -> dict[str, list[str]]:
    """Return `{kernel: [repo-relative caller files]}` for claimed kernels called outside core."""
    reexports = core_reexports()
    # Pre-index method names on claimed types (e.g., `Standing.met` -> `met`).
    method_by_type: dict[str, list[tuple[str, str]]] = defaultdict(list)
    for fn in claimed:
        parts = fn.split(".")
        if len(parts) >= 3 and parts[-2] == "impl":
            method_by_type[parts[-3]].append((parts[-1], fn))
        elif len(parts) >= 2 and parts[-2][:1].isupper():
            method_by_type[parts[-2]].append((parts[-1], fn))

    calls: dict[str, set[str]] = defaultdict(set)
    # Capture `use writfold_core::...;` statements (possibly multi-line).
    use_re = re.compile(r"\buse\s+writfold_core::([^;]+);")
    direct_re = re.compile(r"\bwritfold_core::([a-zA-Z0-9_:]+)\s*(?:\(|::)")
    for rs in external_rs_files(root):
        rel = rs.relative_to(root).as_posix()
        text = strip_comments_and_tests(rs.read_text(encoding="utf-8"))
        if "writfold_core" not in text and "timely::decision" not in text:
            continue

        # Special known module-level re-export in writfold-kb (`guard/timely.rs`).
        if "timely::decision(" in text:
            k = resolve_kernel("writfold_core.site.timely", claimed, reexports)
            if k:
                calls[k].add(rel)

        # 1. Direct `writfold_core::...(` calls.
        for m in direct_re.finditer(text):
            cand = "writfold_core." + m.group(1).replace("::", ".")
            k = resolve_kernel(cand, claimed, reexports)
            if k:
                calls[k].add(rel)

        # 2. Imported symbols via `use writfold_core::...;`.
        imports: list[tuple[str, str]] = []
        for m in use_re.finditer(text):
            raw = " ".join(m.group(1).split())
            imports.extend(expand_use_tree("writfold_core", raw))

        for local, full in imports:
            dotted = full.replace("::", ".")
            # Direct function import: check `local(`.
            k = resolve_kernel(dotted, claimed, reexports)
            if k and re.search(rf"(?<![\w.]){re.escape(local)}\s*\(", text):
                calls[k].add(rel)
            # Module import: check `local::sub...(`.
            for sub_m in re.finditer(rf"(?<![\w:]){re.escape(local)}::([a-zA-Z0-9_:]+)\s*\(", text):
                cand = dotted + "." + sub_m.group(1).replace("::", ".")
                sk = resolve_kernel(cand, claimed, reexports)
                if sk:
                    calls[sk].add(rel)
            # Type import with inherent methods (e.g., `Standing` -> `.met(`).
            type_name = dotted.split(".")[-1]
            if type_name in method_by_type:
                for meth, mfn in method_by_type[type_name]:
                    if re.search(rf"\.{re.escape(meth)}\s*\(", text):
                        calls[mfn].add(rel)

    return {k: sorted(v) for k, v in sorted(calls.items())}


def load_wiring(path: Path = WIRING_TOML) -> dict:
    if not path.exists():
        return {"ratchet": {}, "site": []}
    return tomllib.loads(path.read_text(encoding="utf-8"))


def find_test_exists(root: Path, package: str, target: str, test_name: str) -> bool:
    """Check that `#[test] fn <test_name>` exists in the declared package/target."""
    pkg_dir = None
    for base in ("crates", "apps", "tools"):
        cand = root / base / package
        if cand.is_dir():
            pkg_dir = cand
            break
    if pkg_dir is None:
        return False
    # Look in tests/<target>.rs, tests/<target>/**/*.rs, or src/ if target == "lib".
    search_files: list[Path] = []
    if target == "lib" or target.startswith("bin:"):
        search_files.extend(pkg_dir.joinpath("src").rglob("*.rs"))
    else:
        tf = pkg_dir / "tests" / f"{target}.rs"
        if tf.is_file():
            search_files.append(tf)
        td = pkg_dir / "tests" / target
        if td.is_dir():
            search_files.extend(td.rglob("*.rs"))
    # Strip module prefix from test_name if given as `mod::fn_name`.
    leaf = test_name.split("::")[-1]
    for path in search_files:
        text = path.read_text(encoding="utf-8")
        if leaf in TEST_FN_RE.findall(text):
            return True
    return False


def check_wiring(
    root: Path = ROOT,
    wiring_path: Path = WIRING_TOML,
    calibrate_path: Path = CALIBRATE,
) -> tuple[list[str], dict]:
    claimed = claimed_kernels(calibrate_path)
    external = scan_external_calls(claimed, root)
    data = load_wiring(wiring_path)
    sites = data.get("site", [])
    ratchet = data.get("ratchet", {})
    faults: list[str] = []

    witnessed_kernels: set[str] = set()
    boundaries: set[str] = set()
    seen_ids: set[str] = set()

    for idx, site in enumerate(sites, 1):
        sid = site.get("id", f"site#{idx}")
        if sid in seen_ids:
            faults.append(f"duplicate site id `{sid}`")
        seen_ids.add(sid)
        kernel = site.get("kernel", "")
        rel_file = site.get("file", "")
        find = site.get("find", "")
        replace = site.get("replace", "")
        package = site.get("package", "")
        target = site.get("target", "")
        test_name = site.get("test", "")
        boundary = site.get("boundary", "")
        if boundary:
            boundaries.add(boundary)

        if kernel not in claimed:
            faults.append(f"{sid}: kernel `{kernel}` is not in {calibrate_path.relative_to(root)}")
        else:
            witnessed_kernels.add(kernel)

        fpath = root / rel_file
        if not rel_file or not fpath.is_file():
            faults.append(f"{sid}: file `{rel_file}` does not exist")
        else:
            text = fpath.read_text(encoding="utf-8")
            count = text.count(find) if find else 0
            if count != 1:
                faults.append(f"{sid}: `find` matched {count} times in `{rel_file}` (must match once)")
            if replace == find:
                faults.append(f"{sid}: `replace` equals `find`")

        if not find_test_exists(root, package, target, test_name):
            faults.append(f"{sid}: test `{package}::{target}::{test_name}` does not exist")

    ext_set = set(external)
    witnessed = sorted(ext_set & witnessed_kernels)
    unwitnessed = sorted(ext_set - witnessed_kernels)

    max_unwitnessed = ratchet.get("max_unwitnessed")
    if max_unwitnessed is not None and len(unwitnessed) > max_unwitnessed:
        faults.append(
            f"unwitnessed kernel count {len(unwitnessed)} exceeds ratchet max_unwitnessed={max_unwitnessed}"
        )

    summary = {
        "claimed": len(claimed),
        "external": len(ext_set),
        "witnessed": witnessed,
        "unwitnessed": unwitnessed,
        "external_map": external,
        "sites": len(sites),
        "boundaries": sorted(boundaries),
        "done_boundaries": ratchet.get("done", []),
    }
    return faults, summary


def witnessed_set(root: Path = ROOT, wiring_path: Path = WIRING_TOML) -> set[str]:
    """Set of `writfold_core.*` kernels witnessed by at least one `[[site]]`."""
    data = load_wiring(wiring_path)
    return {s["kernel"] for s in data.get("site", []) if "kernel" in s}


def markdown_section(root: Path = ROOT) -> str:
    """Generated `<!-- wiring:begin --> ... <!-- wiring:end -->` section for `docs/guide/assurance.md`."""
    faults, info = check_wiring(root)
    if faults:
        raise RuntimeError("wiring check failed: " + "; ".join(faults))
    data = load_wiring(WIRING_TOML)
    by_kernel: dict[str, list[dict]] = defaultdict(list)
    for s in data.get("site", []):
        by_kernel[s["kernel"]].append(s)

    out = [
        "<!-- wiring:begin -->",
        "Generated by `laws/laws_page.py` from `proofs/Calibrate.lean`, non-test callers outside `crates/writfold-core/`, and `laws/wiring.toml` (#1396); do not edit by hand.",
        "",
        f"**Inventory:** {info['external']} claimed kernels called outside `writfold-core` "
        f"({len(info['witnessed'])} witnessed across {info['sites']} planted-miswire sites "
        f"in {', '.join(f'`{b}`' for b in info['boundaries']) or 'no boundary yet'}; "
        f"{len(info['unwitnessed'])} unwitnessed).",
        "",
        "### Witnessed call sites",
        "",
        "| Kernel | Boundary | Caller | Planted miswire test |",
        "|---|---|---|---|",
    ]
    for kernel in info["witnessed"]:
        for s in by_kernel[kernel]:
            out.append(
                f"| `{kernel}` | `{s['boundary']}` | `{s['file']}` | `{s['target']}::{s['test']}` |"
            )
    out += [
        "",
        "### Unwitnessed externally-called kernels",
        "",
        "Every claimed kernel called outside `crates/writfold-core/` without a planted-miswire entry yet (ratchet: count may only fall):",
        "",
        "| Kernel | Callers |",
        "|---|---|",
    ]
    for kernel in info["unwitnessed"]:
        callers = ", ".join(f"`{f}`" for f in info["external_map"][kernel][:4])
        extra = len(info["external_map"][kernel]) - 4
        if extra > 0:
            callers += f" (+{extra} more)"
        out.append(f"| `{kernel}` | {callers} |")
    out.append("<!-- wiring:end -->")
    return "\n".join(out)


def run_miswires(only_boundary: str | None = None, only_ids: list[str] | None = None) -> int:
    """Apply each planted miswire on a scratch workspace copy and verify its test fails."""
    faults, _ = check_wiring()
    if faults:
        for f in faults:
            print(f"wiring: {f}", file=sys.stderr)
        return 1
    data = load_wiring()
    sites = data.get("site", [])
    if only_boundary:
        sites = [s for s in sites if s.get("boundary") == only_boundary]
    if only_ids:
        wanted = set(only_ids)
        sites = [s for s in sites if s.get("id") in wanted]
    if not sites:
        print("wiring: no matching sites to run", file=sys.stderr)
        return 1

    started = time.monotonic()
    target_dir = ROOT / "target" / "wiring-miswires"
    target_dir.mkdir(parents=True, exist_ok=True)
    # Build a scratch workspace symlinking everything except mutated crates.
    mutated_crates = sorted({Path(s["file"]).parts[1] for s in sites if Path(s["file"]).parts[0] == "crates"})
    mutated_apps = sorted({Path(s["file"]).parts[1] for s in sites if Path(s["file"]).parts[0] == "apps"})
    ws = target_dir / "ws"
    if ws.exists() or ws.is_symlink():
        shutil.rmtree(ws)
    ws.mkdir(parents=True)
    try:
        for entry in ROOT.iterdir():
            if entry.name in ("target", ".git", "crates", "apps"):
                continue
            os.symlink(entry, ws / entry.name)
        (ws / "crates").mkdir()
        for crate in (ROOT / "crates").iterdir():
            if crate.name in mutated_crates:
                shutil.copytree(crate, ws / "crates" / crate.name)
            else:
                os.symlink(crate, ws / "crates" / crate.name)
        (ws / "apps").mkdir()
        for app in (ROOT / "apps").iterdir():
            if app.name in mutated_apps:
                shutil.copytree(app, ws / "apps" / app.name)
            else:
                os.symlink(app, ws / "apps" / app.name)

        env = os.environ.copy()
        env["CARGO_TARGET_DIR"] = str(target_dir)
        env["CARGO_NET_OFFLINE"] = "true"

        # Warm the test binaries cleanly on the unmutated scratch copy first.
        targets_by_pkg: dict[str, set[str]] = defaultdict(set)
        for s in sites:
            targets_by_pkg[s["package"]].add(s["target"])
        for pkg, tgts in sorted(targets_by_pkg.items()):
            cmd = ["cargo", "test", "-p", pkg, "--no-run", "--offline"]
            for t in sorted(tgts):
                if t == "lib":
                    cmd.append("--lib")
                elif t.startswith("bin:"):
                    cmd.extend(["--bin", t.removeprefix("bin:")])
                else:
                    cmd.extend(["--test", t])
            warm = subprocess.run(cmd, cwd=ws, env=env, text=True, capture_output=True)
            if warm.returncode != 0:
                print(f"wiring: baseline compile failed for {pkg}:\n{warm.stderr}", file=sys.stderr)
                return 1

        failures = 0
        for s in sites:
            sid = s["id"]
            fpath = ws / s["file"]
            orig = fpath.read_text(encoding="utf-8")
            mutated = orig.replace(s["find"], s["replace"], 1)
            if mutated == orig:
                print(f"FAIL {sid}: replacement had no effect", file=sys.stderr)
                failures += 1
                continue
            t0 = time.monotonic()
            try:
                fpath.write_text(mutated, encoding="utf-8")
                cmd = ["cargo", "test", "-p", s["package"], "--offline"]
                if s["target"] == "lib":
                    cmd.append("--lib")
                elif s["target"].startswith("bin:"):
                    cmd.extend(["--bin", s["target"].removeprefix("bin:")])
                else:
                    cmd.extend(["--test", s["target"]])
                cmd.extend([s["test"], "--", "--exact"])
                proc = subprocess.run(cmd, cwd=ws, env=env, text=True, capture_output=True)
            finally:
                fpath.write_text(orig, encoding="utf-8")
            dt = time.monotonic() - t0
            out = proc.stdout + proc.stderr
            if proc.returncode == 0:
                print(f"SURVIVED {sid} ({s['kernel']} @ {s['file']}): test {s['target']}::{s['test']} STILL PASSED ({dt:.1f}s)")
                failures += 1
            elif "FAILED" not in out and "test result: FAILED" not in out:
                print(f"COMPILE_ERR {sid} ({s['kernel']} @ {s['file']}): miswire did not compile ({dt:.1f}s)\n{proc.stderr[-500:]}")
                failures += 1
            else:
                print(f"KILLED {sid} ({s['kernel']}): {s['target']}::{s['test']} failed as required ({dt:.1f}s)")

        elapsed = time.monotonic() - started
        if failures:
            print(f"WIRING_RUN FAILED: {failures} of {len(sites)} planted miswires were not killed ({elapsed:.1f}s)", file=sys.stderr)
            return 1
        print(f"WIRING_RUN ok: {len(sites)}/{len(sites)} planted miswires killed ({elapsed:.1f}s)")
        return 0
    finally:
        if ws.exists():
            shutil.rmtree(ws, ignore_errors=True)


def self_test() -> int:
    """Verify check_wiring refuses missing tests, non-unique finds, and grown ratchet."""
    with tempfile.TemporaryDirectory(prefix="wiring-selftest-") as tmp:
        bad = Path(tmp) / "wiring.toml"
        bad.write_text(
            '[ratchet]\nmax_unwitnessed = 0\n\n'
            '[[site]]\n'
            'id = "bad"\n'
            'kernel = "writfold_core.guard.combine"\n'
            'boundary = "guard"\n'
            'file = "crates/writfold-kb/src/guard/site.rs"\n'
            'find = "definitely_not_in_file"\n'
            'replace = "other"\n'
            'package = "writfold-kb"\n'
            'target = "guard_posture"\n'
            'test = "no_such_test_fn"\n',
            encoding="utf-8",
        )
        faults, _ = check_wiring(wiring_path=bad)
        joined = "\n".join(faults)
        for expected in ("matched 0 times", "does not exist", "exceeds ratchet"):
            if expected not in joined:
                print(f"wiring self-test failed: missing `{expected}` in:\n{joined}", file=sys.stderr)
                return 1
    print("WIRING_SELF_TEST ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory", action="store_true")
    parser.add_argument("--run", action="store_true")
    parser.add_argument("--boundary", default=None)
    parser.add_argument("--id", action="append", default=None)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        return self_test()
    if args.inventory:
        claimed = claimed_kernels()
        ext = scan_external_calls(claimed)
        print(f"Claimed kernels in Calibrate.lean: {len(claimed)}")
        print(f"Externally called outside writfold-core: {len(ext)}")
        for k, files in ext.items():
            print(f"  {k}: {', '.join(files)}")
        return 0
    if args.run:
        return run_miswires(only_boundary=args.boundary, only_ids=args.id)

    faults, info = check_wiring()
    for f in faults:
        print(f"wiring: {f}", file=sys.stderr)
    if faults:
        return 1
    print(
        f"WIRING ok: {len(info['witnessed'])} witnessed, {len(info['unwitnessed'])} unwitnessed "
        f"({info['sites']} sites across {len(info['boundaries'])} boundaries; {info['external']} external of {info['claimed']} claimed)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
