#!/usr/bin/env python3
"""Which extracted declarations each claim's recorded result is bound to (#400).

cargo-tauten binds every claim to `lean:<decl>` inputs: the extracted
declarations reachable from its function and from every name its bound proof
files mention (the files declaring its theorems and the local files they
import). A name written after a `.` whose left side is not a namespace of the
translation (`row.outcome`, `Calculus.whole`, `.outcome`) is read as field
notation. Up to 0.6.0 (the broad rule) it binds every declaration it is a
dotted suffix of; from 0.9.0 (tauten#124, the narrowed rule below, the
default here) only those `N.f` where `N` is itself a declaration. When any of
those inputs differs from the record, the claim's mutants re-run on a ship
run. This replays that rule (tauten's `proofs/inputs.rs` and
`proofs/mention.rs`, read, not run), to say before a claims run which claims
will re-run for their `lean:` inputs and what bound each moved declaration to
them. Tauten decides; this only reports. On the dev.72 tree and record the
narrowed replay names the same 358 of 390 claims stale as cargo-tauten 0.9.1's
ship plan, and the broad replay none, as 0.6.0 did.

    python3 scripts/lean_bindings.py                each declaration whose binding moved since the
                                                    record, the claims that hold it, and why
    python3 scripts/lean_bindings.py --brief        the same, the 8 declarations in most claims
                                                    (scripts/release claims prints it before the gate)
    python3 scripts/lean_bindings.py --explain DECL which claims bind DECL (e.g. gate.input.whole), and why
    python3 scripts/lean_bindings.py --broad [--brief | --explain DECL]
                                                    the same under cargo-tauten 0.6.0's broad field rule
                                                    (the default is 0.9.x's narrowed rule, #400: field
                                                    notation reaches `N.f` only when `N` is itself a
                                                    declaration, a type)
    python3 scripts/lean_bindings.py --check-uses LOG
                                                    the `uses` control replayed on a gate log: every
                                                    extracted declaration a claim's proofs use is bound,
                                                    under both rules
    python3 scripts/lean_bindings.py --self-test

The narrowed rule: Lean resolves `e.f` (and `.f` against an expected type)
to `T.f`, where `T` is the head constant of a type, so it can reach a
translation declaration `N.f` only when `N` is a declaration of the
translation's namespace: a name such as `gate.input.whole`, whose prefix
`gate.input` is a Rust module path and no declaration, is not reachable by
field notation. Measured on the dev.66 and dev.70 trees with their gates'
`uses` reports: no used declaration left unbound (docs/rfcs/2026-12-04-release-speed-2.md,
decision 17).
"""
from __future__ import annotations

from collections import Counter, defaultdict
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parent.parent

DECLARATION = {"def", "structure", "inductive", "abbrev", "instance", "theorem", "lemma", "opaque",
               "axiom", "class"}
MODIFIERS = {"private", "protected", "noncomputable", "partial", "unsafe", "nonrec"}
SECTION = {"namespace", "end", "open", "section", "import", "set_option"}
BROADENING = {"export", "renaming", "notation", "notation3", "macro", "macro_rules", "syntax", "elab",
              "elab_rules", "infix", "infixl", "infixr", "prefix", "postfix", "declare_syntax_cat"}


def lines_of(text: str) -> list[str]:
    """Rust's `str::lines`: no final empty line, `\\r\\n` taken as one break."""
    out = text.split("\n")
    if out and out[-1] == "":
        out.pop()
    return [line[:-1] if line.endswith("\r") else line for line in out]


def opens(line: str, number: int) -> str | None:
    """The declaration a line opens, if any (`instance` without a name is
    keyed by its line)."""
    words = line.split()
    i = 0
    while i < len(words):
        if words[i].startswith("@["):
            while i < len(words) and not words[i].endswith("]"):
                i += 1
            i += 1
        elif words[i] in MODIFIERS:
            i += 1
        else:
            break
    if i >= len(words) or words[i] not in DECLARATION:
        return None
    keyword = words[i]
    raw = words[i + 1] if i + 1 < len(words) else ""
    name = re.match(r"[^:({\[ ]*", raw).group(0)
    if not name or keyword == "instance" and name.startswith(":"):
        return f"instance@{number}"
    return name


def declarations(text: str) -> dict[str, str]:
    """name -> text, without comments and attribute-only lines."""
    out: dict[str, str] = {}
    current: list[str] | None = None
    depth = 0
    for number, raw in enumerate(lines_of(text)):
        line = raw
        if depth > 0 or line.lstrip().startswith("/-"):
            depth = max(0, depth + line.count("/-") - line.count("-/"))
            continue
        if "--" in line:
            line = line[:line.index("--")]
        trimmed = line.lstrip()
        if not trimmed:
            continue
        first = trimmed.split()[0]
        name = opens(trimmed, number)
        if name is not None:
            if current:
                out[current[0]] = current[1]
            current = [name, line.rstrip() + "\n"]
        elif first in SECTION:
            if current:
                out[current[0]] = current[1]
            current = None
        elif not (trimmed.startswith("@[") and trimmed.endswith("]")) and current:
            current[1] += line.rstrip() + "\n"
    if current:
        out[current[0]] = current[1]
    return out


def references(text: str) -> set[str]:
    """Identifiers in `text`, with every dotted prefix."""
    out = set()
    for token in re.split(r"[^\w.']", text):
        token = token.strip(".")
        while token:
            out.add(token)
            token = token.rsplit(".", 1)[0] if "." in token else ""
    return out


def char_literal(c: str, i: int) -> int | None:
    def at(k: int) -> str | None:
        return c[i + k] if i + k < len(c) else None
    if at(1) is None or at(2) is None:
        return None
    if at(1) == "\\":
        return 4 if at(3) == "'" else None
    if at(2) == "'" and at(1) != "'":
        return 3
    return None


def strip(text: str) -> tuple[str, bool] | None:
    """Code without comments and plain strings; None when one is left open;
    the flag says an interpolated or raw string was met."""
    out: list[str] = []
    odd = False
    i, n = 0, len(text)
    while i < n:
        ch, nxt = text[i], text[i + 1] if i + 1 < n else None
        if ch == "-" and nxt == "-":
            end = text.find("\n", i)
            i = n if end < 0 else max(end, i + 1)
            out.append(" ")
        elif ch == "/" and nxt == "-":
            depth, i = 1, i + 2
            while depth > 0:
                if i >= n:
                    return None
                x, y = text[i], text[i + 1] if i + 1 < n else None
                if x == "/" and y == "-":
                    depth, i = depth + 1, i + 2
                elif x == "-" and y == "/":
                    depth, i = depth - 1, i + 2
                else:
                    out.append("\n" if x == "\n" else "")
                    i += 1
            out.append(" ")
        elif ch == '"':
            odd = odd or (i > 0 and text[i - 1] in "!#r")
            i += 1
            while True:
                if i >= n:
                    return None
                if text[i] == "\\":
                    i += 2
                elif text[i] == '"':
                    i += 1
                    break
                else:
                    out.append("\n" if text[i] == "\n" else "")
                    i += 1
            out.append(" ")
        elif ch == "'" and not (i > 0 and (text[i - 1].isalnum() or text[i - 1] in "_'")) \
                and char_literal(text, i):
            i += max(char_literal(text, i) or 1, 1)
            out.append(" ")
        else:
            out.append(ch)
            i += 1
    return "".join(out), odd


def is_name(ch: str) -> bool:
    return ch.isalnum() or ch in "_'."


def scan(text: str) -> tuple[list[tuple[str, bool]], set[str], bool]:
    """A proof file's tokens (name, after a bare `.`), the namespaces in
    scope, and whether the file defeats the narrowed reading."""
    stripped = strip(text)
    if stripped is None:
        return [], set(), True
    code, broad = stripped
    lexemes: list[tuple] = []
    lines = lines_of(code)
    for k, line in enumerate(lines):
        i = 0
        while i < len(line):
            if is_name(line[i]):
                start = i
                while i < len(line) and is_name(line[i]):
                    i += 1
                word = line[start:i]
                if word.strip("."):
                    lexemes.append(("name", word.strip("."), word.startswith(".")))
            else:
                if not line[i].isspace():
                    lexemes.append(("sym", line[i]))
                i += 1
        nxt = lines[k + 1] if k + 1 < len(lines) else None
        lexemes.append(("nl", nxt is not None and nxt[:1] in (" ", "\t") and nxt.strip() != ""))
    scope: set[str] = set()
    tokens = []
    for i, lexeme in enumerate(lexemes):
        if lexeme[0] != "name":
            continue
        _, name, field = lexeme
        if name in BROADENING and not (name == "syntax" and declares_attribute(lexemes, i + 1)):
            broad = True
        if not field and name in ("open", "namespace"):
            for nxt in lexemes[i + 1:]:
                if nxt[0] == "name" and nxt[1] in ("in", "hiding", "renaming"):
                    break
                if nxt[0] == "name" and nxt[1] != "scoped":
                    part = nxt[1]
                    while part:
                        scope.add(part)
                        part = part.rsplit(".", 1)[0] if "." in part else ""
                elif nxt[0] == "sym":
                    break
                elif nxt[0] == "nl":
                    broad = broad or (nxt[1] and name == "open")
                    break
        tokens.append((name, field))
    return tokens, scope, broad


def declares_attribute(lexemes: list[tuple], start: int) -> bool:
    line = []
    for lexeme in lexemes[start:]:
        if lexeme[0] == "nl":
            break
        line.append(lexeme)
    return len(line) >= 2 and line[-2] == ("sym", ":") and line[-1] == ("name", "attr", False)


def in_scope(scope: set[str], prefix: str) -> bool:
    return any(n == prefix or n.endswith("." + prefix) for n in scope)


def import_modules(text: str) -> list[str]:
    out = []
    for line in lines_of(text):
        words = line.split()
        k = 0
        while k < len(words) and words[k] in ("public", "private", "meta"):
            k += 1
        if k < len(words) and words[k] == "import":
            out += [m for m in words[k + 1:] if m != "all"]
    return out


def local_imports(text: str) -> list[str]:
    return [m.replace(".", "/") + ".lean" for m in import_modules(text) if not m.startswith("Extracted")]


def fingerprint(files: list[tuple[str, bytes]]) -> str:
    """tauten's `fingerprint`: FNV-1a 64 over (path, NUL, length, bytes), by path."""
    value = 0xcbf29ce484222325
    for path, contents in sorted(files, key=lambda f: f[0].encode()):
        for byte in path.encode() + b"\0" + len(contents).to_bytes(8, "little") + contents:
            value = ((value ^ byte) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return f"fnv1a64:{value:016x}"


class Tree:
    """The translation (`Extracted/`, path below it -> text) and the other
    Lean files of proofs/ (path -> text)."""

    def __init__(self, extracted: dict[str, str], lean: dict[str, str]):
        self.extracted, self.lean = extracted, lean
        self.decls: dict[str, set[str]] = defaultdict(set)
        self.namespaces: set[str] = set()
        for text in extracted.values():
            for line in lines_of(text):
                if line.startswith("namespace "):
                    first = line[len("namespace "):].split(".")[0].strip()
                    if first:
                        self.namespaces.add(first)
            for name, body in declarations(text).items():
                self.decls[name].add(body)
        self.suffixes: dict[str, set[str]] = defaultdict(set)
        for name in self.decls:
            if "." in name:
                self.namespaces.add(name.split(".", 1)[0])
            rest = name
            while rest:
                self.suffixes[rest].add(name)
                rest = rest.split(".", 1)[1] if "." in rest else ""
        self.proof_decls = {p: set(declarations(t)) for p, t in lean.items()}
        self.scans: dict[str, tuple] = {}

    @classmethod
    def at(cls, proofs: Path) -> "Tree":
        extracted, lean = {}, {}
        for path in sorted(proofs.rglob("*.lean")):
            rel = path.relative_to(proofs).as_posix()
            if rel.startswith(".lake/"):
                continue
            text = path.read_bytes().decode("utf-8", "replace")
            if rel.startswith("Extracted/"):
                extracted[rel[len("Extracted/"):]] = text
            else:
                lean[rel] = text
        return cls(extracted, lean)

    def scanned(self, path: str) -> tuple:
        if path not in self.scans:
            self.scans[path] = scan(self.lean[path])
        return self.scans[path]

    def broad_import(self, path: str) -> bool:
        seen, todo = set(), [path]
        while todo:
            nxt = todo.pop()
            if nxt in seen or nxt not in self.lean:
                continue
            seen.add(nxt)
            if self.scanned(nxt)[2] and nxt != path:
                return True
            todo += local_imports(self.lean[nxt])
        return False

    def meant(self, reference: str) -> list[str]:
        out, rest = [], reference
        while rest:
            if rest in self.decls:
                out.append(rest)
            rest = rest.split(".", 1)[1] if "." in rest else ""
        return out

    def mentioned_in(self, name: str, field: bool, scope: set[str], narrowed: bool) -> list[tuple[str, str]]:
        """(declaration, rule) for one token of a narrowly read proof file."""
        out = [(m, "names") for m in self.meant(name)]
        for full in self.suffixes.get(name, ()):
            head = full[:-len(name)]
            if head.endswith(".") and in_scope(scope, head[:-1]):
                out.append((full, "in scope"))
        if not (not field and name.split(".")[0] in self.namespaces):
            rest = name if field else (name.split(".", 1)[1] if "." in name else "")
            while rest:
                for full in self.suffixes.get(rest, ()):
                    if not narrowed or full == rest or full[:-len(rest) - 1] in self.decls:
                        out.append((full, "field notation"))
                rest = rest.split(".", 1)[1] if "." in rest else ""
        return out

    def bound_files(self, theorems: list[str]) -> set[str]:
        short = {t.rsplit(".", 1)[-1] for t in theorems}
        todo = [p for p, names in self.proof_decls.items() if any(n.rsplit(".", 1)[-1] in short for n in names)]
        bound: set[str] = set()
        while todo:
            path = todo.pop()
            if path not in bound and path in self.lean:
                bound.add(path)
                todo += [q for q in local_imports(self.lean[path]) if q in self.lean]
        return bound

    def roots(self, claim: dict, narrowed: bool) -> dict[str, list[tuple[str, str, str]]]:
        """Each root declaration -> what bound it: (file, token, rule)."""
        why: dict[str, list[tuple[str, str, str]]] = defaultdict(list)
        lean = claim["lean"]
        fits = [n for n in self.decls if lean == n or lean.endswith("." + n)]
        if fits:
            function = max(fits, key=len)
            why[function].append(("", function, "the claim's function"))
        for name in self.decls:
            if name.startswith("instance@"):
                why[name].append(("", name, "an unnamed instance"))
        theorems = claim.get("theorems", []) + claim.get("witness", []) + claim.get("necessity", [])
        for path in sorted(self.bound_files(theorems)):
            tokens, scope, broad = self.scanned(path)
            if broad or self.broad_import(path):
                for token in references(self.lean[path]):
                    for m in self.meant(token):
                        why[m].append((path, token, "broad file"))
                    for m in self.suffixes.get(token, ()):
                        why[m].append((path, token, "broad file"))
            else:
                for name, field in tokens:
                    for m, rule in self.mentioned_in(name, field, scope, narrowed):
                        why[m].append((path, ("." if field else "") + name, rule))
        return why

    def binding(self, claim: dict, narrowed: bool = False) -> tuple[dict[str, str], dict, dict]:
        """`lean:` key -> fingerprint, the roots with their reasons, and for
        each declaration reached through another's text, that declaration."""
        why = self.roots(claim, narrowed)
        seen: set[str] = set()
        parent: dict[str, str] = {}
        todo = list(why)
        while todo:
            name = todo.pop()
            if name in seen:
                continue
            seen.add(name)
            for text in self.decls.get(name, ()):
                for reference in references(text):
                    for m in self.meant(reference):
                        if m not in seen:
                            parent.setdefault(m, name)
                            todo.append(m)
        prints = {f"lean:{n}": fingerprint([(n, t.encode()) for t in sorted(self.decls.get(n, ()))]) for n in seen}
        return prints, why, parent


def reason(name: str, why: dict, parent: dict) -> list[str]:
    """What bound `name` to a claim: the tokens that root it, else the chain
    of declarations whose text reaches it."""
    if name in why:
        return sorted({f"{rule} `{token}` in {path}" if path else rule for path, token, rule in why[name]})
    chain, at = [], name
    while at in parent and at not in why and len(chain) < 6:
        at = parent[at]
        chain.append(at)
    return [f"reached from {' <- '.join(chain)}" + (f" ({reason(at, why, parent)[0]})" if at in why else "")]


def claims(proofs: Path) -> list[dict]:
    return tomllib.loads((proofs / "claims.toml").read_text()).get("claim", [])


def record(proofs: Path) -> dict:
    try:
        return json.loads((proofs / "claims.json").read_text())
    except (OSError, json.JSONDecodeError):
        return {}


def moved(tree: Tree, plan: list[dict], recorded: dict, narrowed: bool = True):
    """Each claim of the plan whose `lean:` inputs differ from the record's:
    (claim, the keys that differ, recorded and current prints, reasons,
    parents)."""
    old = {c["lean"]: c for c in recorded.get("claims", [])}
    for claim in plan:
        prints, why, parent = tree.binding(claim, narrowed)
        before = {k: v for k, v in old.get(claim["lean"], {}).get("inputs", {}).items() if k.startswith("lean:")}
        keys = sorted(k for k in set(prints) | set(before) if prints.get(k) != before.get(k))
        if keys:
            yield claim, keys, before, prints, why, parent


def report(top: int = 3, declared: int = 0, narrowed: bool = True) -> list[str]:
    """`declared` keeps that many declarations, most claims first (0: all)."""
    proofs = ROOT / "proofs"
    tree, plan, recorded = Tree.at(proofs), claims(proofs), record(proofs)
    if not recorded.get("claims"):
        return ["lean bindings: no committed record: every claim runs"]
    by_key: dict[str, Counter] = defaultdict(Counter)
    held: Counter = Counter()
    state: dict[str, str] = {}
    stale, mutants = 0, set()
    for claim, keys, before, prints, why, parent in moved(tree, plan, recorded, narrowed):
        stale += 1
        mutants |= set(claim.get("mutants", []))
        for key in keys:
            name = key[len("lean:"):]
            held[key] += 1
            state[key] = "bound now" if key not in before else "no longer bound" if key not in prints else "changed"
            for r in (reason(name, why, parent) if key in prints else ["not reached"]):
                by_key[key][r] += 1
    if not stale:
        return ["lean bindings: no claim's `lean:` inputs differ from the record"]
    lines = [f"lean bindings: {stale} of {len(plan)} claims ({len(mutants)} mutants) have `lean:` "
             "inputs that differ from the record"]
    shown = held.most_common(declared or None)
    for key, count in shown:
        lines.append(f"{key[len('lean:'):]} ({state[key]}): in {count} claim(s)")
        ranked = by_key[key].most_common(top or None)
        lines += [f"  {r}: {n}" for r, n in ranked]
        if len(by_key[key]) > len(ranked):
            lines.append(f"  ... {len(by_key[key]) - len(ranked)} more")
    if len(held) > len(shown):
        lines.append(f"... {len(held) - len(shown)} more declaration(s): python3 scripts/lean_bindings.py")
    return lines


def explain(name: str, narrowed: bool) -> list[str]:
    proofs = ROOT / "proofs"
    tree = Tree.at(proofs)
    reasons: Counter = Counter()
    holders = 0
    plan = claims(proofs)
    for claim in plan:
        prints, why, parent = tree.binding(claim, narrowed)
        if f"lean:{name}" in prints:
            holders += 1
            for r in reason(name, why, parent):
                reasons[r] += 1
    return [f"{name}: bound to {holders} of {len(plan)} claims"] + [f"  {r}: {n}" for r, n in reasons.most_common()]


def declaration_of(tree: Tree, used: str) -> str | None:
    """The extracted declaration an audited constant belongs to (tauten's
    `declaration_of`): the name without the crate namespace, or its owner."""
    whole = used
    while whole:
        rest = whole
        while rest:
            if rest in tree.decls:
                return rest
            rest = rest.split(".", 1)[1] if "." in rest else ""
        whole = whole.rsplit(".", 1)[0] if "." in whole else ""
    return None


def check_uses(log: Path) -> list[str]:
    """The `uses` control on a gate log's `TAUTEN-PROOFS {"theorem", "uses"}`
    lines, under both rules, over the working tree's claims."""
    uses: dict[str, list[str]] = {}
    for line in log.read_text(errors="replace").splitlines():
        if line.startswith("TAUTEN-PROOFS {") and '"uses"' in line:
            fact = json.loads(line[len("TAUTEN-PROOFS "):])
            uses[fact["theorem"]] = fact["uses"]
    proofs = ROOT / "proofs"
    tree, plan = Tree.at(proofs), claims(proofs)
    lines = [f"uses: {len(uses)} theorems reported"]
    for narrowed in (False, True):
        misses: Counter = Counter()
        sizes = []
        for claim in plan:
            prints, _, _ = tree.binding(claim, narrowed)
            sizes.append(len(prints))
            used = {declaration_of(tree, u) for t in claim.get("theorems", []) for u in uses.get(t, [])}
            misses.update(f"{claim['lean']}: {d}" for d in used - {None} if f"lean:{d}" not in prints)
        sizes.sort()
        lines.append(f"{'narrowed (0.9.x)' if narrowed else 'broad (0.6.0)'}: {sum(misses.values())} used declaration(s) unbound; "
                     f"`lean:` inputs per claim mean {sum(sizes) / max(len(sizes), 1):.1f}, "
                     f"median {sizes[len(sizes) // 2] if sizes else 0}")
        lines += [f"  {m}" for m in sorted(misses)]
    return lines


def self_test() -> None:
    extracted = {
        "WritfoldCore/Gate.lean": "namespace writfold_core\n"
        "structure gate.Row where\n  outcome : Bool\n"
        "def gate.Row.outcome_of (r : gate.Row) : Bool := r.outcome\n"
        "def gate.input.whole (b : Bool) : Bool := gate.input.every b\n"
        "def gate.input.every (b : Bool) : Bool := b\n"
        "def gate.input.outcome (b : Bool) : Bool := b\n"
        "def account.whole (b : Bool) : Bool := b\n"
        "def gate.met (r : gate.Row) : Bool := r.outcome\nend writfold_core\n",
    }
    lean = {
        "Calculus/Whole.lean": "namespace Calculus\ndef whole (b : Bool) : Bool := b\nend Calculus\n",
        "Writfold/Gate.lean": "import Extracted.WritfoldCore.Gate\nimport Calculus.Whole\nopen writfold_core\n"
        "namespace Writfold.Core.Gate\n"
        "-- gate.input.outcome in a comment binds nothing\n"
        "theorem met_spec (r : gate.Row) : gate.met r = r.outcome := by\n"
        "  unfold gate.met; simp [Calculus.whole, gate.Row.outcome_of]\n"
        "end Writfold.Core.Gate\n",
    }
    tree = Tree(extracted, lean)
    claim = {"lean": "writfold_core.gate.met", "theorems": ["Writfold.Core.Gate.met_spec"]}
    wide, why, parent = tree.binding(claim)
    names = {k[len("lean:"):] for k in wide}
    # `r.outcome` and `Calculus.whole` are field notation under 0.6.0: every
    # declaration ending in `outcome` or `whole`, and what those reach.
    assert {"gate.input.outcome", "gate.input.whole", "gate.input.every", "account.whole"} <= names, names
    assert "field notation `Calculus.whole` in Writfold/Gate.lean" in reason("gate.input.whole", why, parent)
    assert reason("gate.input.every", why, parent)[0].startswith("reached from gate.input.whole"), \
        reason("gate.input.every", why, parent)
    narrow, _, _ = tree.binding(claim, narrowed=True)
    kept = {k[len("lean:"):] for k in narrow}
    # Narrowed: `N.f` only when `N` is a declaration; the function, the type
    # and its method stay bound.
    assert kept == {"gate.met", "gate.Row", "gate.Row.outcome_of"}, kept
    assert set(narrow) < set(wide) and all(narrow[k] == wide[k] for k in narrow)
    assert declarations("theorem a : True := trivial\n-- c\n@[simp]\ntheorem b : True := trivial\n") == \
        {"a": "theorem a : True := trivial\n", "b": "theorem b : True := trivial\n"}
    # tauten's fingerprint (fnv1a64 over path, NUL, little-endian length, bytes)
    assert fingerprint([]) == "fnv1a64:cbf29ce484222325"
    assert fingerprint([("b", b"x"), ("a", b"")]) == fingerprint([("a", b""), ("b", b"x")])
    # A file with notation keeps the broad rule.
    broad = Tree(extracted, dict(lean, **{"Writfold/Gate.lean": lean["Writfold/Gate.lean"] + "notation \"x\" => whole\n"}))
    assert "lean:account.whole" in broad.binding(claim, narrowed=True)[0]
    print("lean_bindings: self-test ok")


def main(argv: list[str]) -> int:
    narrowed = "--broad" not in argv
    args = [a for a in argv if a != "--broad"]
    if args == ["--self-test"]:
        self_test()
    elif len(args) == 2 and args[0] == "--explain":
        print("\n".join(explain(args[1], narrowed)))
    elif len(args) == 2 and args[0] == "--check-uses":
        print("\n".join(check_uses(Path(args[1]))))
    elif not args:
        print("\n".join(report(narrowed=narrowed)))
    elif args == ["--brief"]:
        print("\n".join(report(top=2, declared=8, narrowed=narrowed)))
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
