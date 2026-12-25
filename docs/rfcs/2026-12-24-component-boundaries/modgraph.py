#!/usr/bin/env python3
"""Module dependency graph of one crate, from source text (no compiler).

Nodes are the top-level modules of the crate (src/<name>.rs or src/<name>/).
An edge a -> b is one or more paths in non-test code of a that name crate::b
(or reach it through super::). Test code is cut: files named tests.rs,
*_tests.rs, test_*.rs, anything under a tests/ directory, modules declared
under #[cfg(test)], and inline #[cfg(test)] mod blocks.

Usage: modgraph.py <crate-src-dir> [--json out.json]
"""
import json
import os
import re
import sys
from collections import defaultdict


def strip(text):
    """Blank out comments, string and char literals; keep offsets and newlines."""
    out = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        two = text[i:i + 2]
        if two == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif two == "/*":
            depth, j = 1, i + 2
            while j < n and depth:
                if text[j:j + 2] == "/*":
                    depth += 1
                    j += 2
                elif text[j:j + 2] == "*/":
                    depth -= 1
                    j += 2
                else:
                    j += 1
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
        elif c == '"' or (c == "r" and re.match(r'r#*"', text[i:])) or (c == "b" and re.match(r'b(r#*)?"', text[i:])):
            m = re.match(r'b?r(#*)"', text[i:])
            if m:
                end = '"' + m.group(1)
                j = text.find(end, i + m.end())
                j = n if j < 0 else j + len(end)
            else:
                j = i + (2 if c == "b" else 1)
                while j < n and text[j] != '"':
                    j += 2 if text[j] == "\\" else 1
                j += 1
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
        elif c == "'":
            m = re.match(r"'(\\.[^']*|[^'\\])'", text[i:])
            if m:
                out.append(" " * m.end())
                i += m.end()
            else:
                out.append(c)
                i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def block_end(text, open_brace):
    depth = 0
    for j in range(open_brace, len(text)):
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                return j + 1
    return len(text)


CFG_TEST = r"#\[cfg\((?:test|all\([^\]]*\btest\b[^\]]*\)|any\([^\]]*\btest\b[^\]]*\))\)\]"
TEST_ITEM = re.compile(CFG_TEST + r"\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*([;{])")
TEST_OTHER = re.compile(CFG_TEST + r"\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:use\b[^;]*;|(?:const|static)\b[^;]*;|(?:async\s+)?fn\b[^{;]*\{|impl\b[^{;]*\{|struct\b[^{;]*[{;]|enum\b[^{]*\{)")


def cut_tests(text):
    """Return (text without cfg(test) items, names of cfg(test) `mod x;`)."""
    declared = set()
    while True:
        m = TEST_ITEM.search(text)
        if not m:
            break
        if m.group(2) == ";":
            declared.add(m.group(1))
            end = m.end()
        else:
            end = block_end(text, m.end() - 1)
        text = text[:m.start()] + "".join(ch if ch == "\n" else " " for ch in text[m.start():end]) + text[end:]
    while True:
        m = TEST_OTHER.search(text)
        if not m:
            break
        end = block_end(text, m.end() - 1) if text[m.end() - 1] == "{" else m.end()
        text = text[:m.start()] + "".join(ch if ch == "\n" else " " for ch in text[m.start():end]) + text[end:]
    return text, declared


def is_test_name(rel):
    parts = rel.split("/")
    stem = parts[-1][:-3]
    return ("tests" in parts[:-1] or stem in ("tests", "test", "bounded") or stem.endswith("_tests")
            or stem.endswith("_test") or stem.startswith("test_"))


def expand(path_text):
    """Expand `a::{b, c::{d, e}}` after `crate::` into flat paths."""
    path_text = path_text.strip()
    if "{" not in path_text:
        return [path_text]
    head, _, rest = path_text.partition("{")
    body = rest[:rest.rfind("}")] if "}" in rest else rest
    parts, depth, cur = [], 0, ""
    for ch in body:
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append(cur)
            cur = ""
        else:
            cur += ch
    if cur.strip():
        parts.append(cur)
    out = []
    for part in parts:
        for sub in expand(part):
            out.append(head + sub)
    return out


PATH = re.compile(r"(?<![\w:])(\$?crate|super)\s*::")
INLINE_MOD = re.compile(r"\bmod\s+(\w+)\s*\{")


def read_path(text, i):
    """Read the path text starting at i (after `crate::`), with brace groups."""
    j, depth, n = i, 0, len(text)
    while j < n:
        ch = text[j]
        if ch == "{":
            depth += 1
        elif ch == "}":
            if depth == 0:
                break
            depth -= 1
            if depth == 0:
                j += 1
                break
        elif depth == 0 and not (ch.isalnum() or ch in "_: \n\t*"):
            break
        elif depth == 0 and ch in " \n\t" and not text[j:].lstrip().startswith("::") and not text[:j].rstrip().endswith("::"):
            break
        j += 1
    return re.sub(r"\s+", "", text[i:j]), j


def main():
    src = sys.argv[1].rstrip("/")
    files = {}
    for root, _dirs, names in os.walk(src):
        for name in names:
            if name.endswith(".rs"):
                full = os.path.join(root, name)
                files[os.path.relpath(full, src)] = open(full, encoding="utf-8").read()

    # module path of each file
    def module_of(rel):
        parts = rel[:-3].split("/")
        if parts[-1] in ("mod", "lib", "main"):
            parts = parts[:-1]
        return parts

    cleaned, test_mods = {}, set()
    for rel, text in files.items():
        body, declared = cut_tests(strip(text))
        cleaned[rel] = body
        base = module_of(rel)
        for name in declared:
            test_mods.add("/".join(base + [name]))

    def is_test(rel):
        if is_test_name(rel):
            return True
        mod = "/".join(module_of(rel))
        return any(mod == t or mod.startswith(t + "/") for t in test_mods)

    root_file = "lib.rs" if "lib.rs" in files else "main.rs"
    tops = set()
    for rel in files:
        if rel == root_file or is_test(rel):
            continue
        tops.add(module_of(rel)[0])
    # root re-exports: `pub use request::{Request, Verb};` map item -> module
    reexport = {}
    for m in re.finditer(r"\buse\s+(?:crate::)?(\w+)::([^;]+);", cleaned[root_file]):
        if m.group(1) in tops:
            for flat in expand(m.group(2)):
                item = flat.split("::")[-1]
                item = re.sub(r".*\bas", "", item)
                reexport[item] = m.group(1)

    lines = defaultdict(int)
    for rel, text in files.items():
        if rel == root_file or is_test(rel):
            continue
        lines[module_of(rel)[0]] += text.count("\n")
    root_lines = files[root_file].count("\n")

    edges = defaultdict(lambda: defaultdict(list))  # a -> b -> [(file, line, path)]
    for rel, text in cleaned.items():
        if is_test(rel):
            continue
        mod = module_of(rel)
        here = mod[0] if mod else "(root)"
        spans = []
        for m in INLINE_MOD.finditer(text):
            spans.append((m.end() - 1, block_end(text, m.end() - 1)))
        for m in PATH.finditer(text):
            kind = m.group(1).lstrip("$")
            pos = m.end()
            depth_inline = sum(1 for a, b in spans if a < m.start() < b)
            if kind == "super":
                ups = 1
                while True:
                    m2 = re.match(r"\s*super\s*::", text[pos:])
                    if not m2:
                        break
                    ups += 1
                    pos += m2.end()
                level = len(mod) + depth_inline - ups
                if level != 0:
                    continue  # stays inside a top module (or is invalid)
            path, _ = read_path(text, pos)
            for flat in expand(path):
                first = flat.split("::")[0]
                if first in ("", "*", "self"):
                    continue
                target = first if first in tops else reexport.get(first)
                if target is None:
                    target = "(root)" if rel != root_file else None
                if target is None or target == here:
                    continue
                line = text.count("\n", 0, m.start()) + 1
                edges[here][target].append((rel, line, flat))

    graph = {a: sorted(b) for a, b in edges.items()}
    nodes = sorted(tops | {"(root)"})
    result = {
        "src": src,
        "nodes": {n: (lines[n] if n != "(root)" else root_lines) for n in nodes},
        "edges": {a: {b: len(v) for b, v in t.items()} for a, t in edges.items()},
        "sites": {a: {b: [f"{f}:{ln} {p}" for f, ln, p in v] for b, v in t.items()} for a, t in edges.items()},
        "test_modules": sorted(test_mods),
    }
    if "--json" in sys.argv:
        with open(sys.argv[sys.argv.index("--json") + 1], "w") as out:
            json.dump(result, out, indent=1, sort_keys=True)
    comps = scc(nodes, graph)
    big = [c for c in comps if len(c) > 1]
    n_edges = sum(len(t) for t in result["edges"].values())
    print(f"{src}: {len(nodes)} nodes (with root), {n_edges} edges, {sum(result['nodes'].values())} lines without tests")
    for comp in big:
        print(f"  cycle of {len(comp)}: {sum(result['nodes'][n] for n in comp)} lines: {' '.join(sorted(comp))}")
    print("  outside any cycle:", " ".join(sorted(n for c in comps if len(c) == 1 for n in c)))


def scc(nodes, graph):
    index, low, on, stack, out = {}, {}, set(), [], []
    counter = [0]
    sys.setrecursionlimit(10000)

    def visit(v):
        index[v] = low[v] = counter[0]
        counter[0] += 1
        stack.append(v)
        on.add(v)
        for w in graph.get(v, ()):
            if w not in index:
                visit(w)
                low[v] = min(low[v], low[w])
            elif w in on:
                low[v] = min(low[v], index[w])
        if low[v] == index[v]:
            comp = []
            while True:
                w = stack.pop()
                on.discard(w)
                comp.append(w)
                if w == v:
                    break
            out.append(comp)

    for v in nodes:
        if v not in index:
            visit(v)
    return out


if __name__ == "__main__":
    main()
