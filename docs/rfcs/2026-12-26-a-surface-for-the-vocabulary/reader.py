#!/usr/bin/env python3
"""A prototype reader for the vocabulary language (a design draft, not the product).

It shows on text what the RFC claims:

1. the grammar is read by recursive descent with three tokens of lookahead
   and no backtracking (`Parser`);
2. reading is forgiving and still checked: the tree keeps what the author
   wrote (brackets, the order of members, `&&` for `and`); a file is read
   only when that tree is a tree of the grammar (`shaped`) and prints the
   file's own tokens (`unparse`); `meaning` then drops the spelling. The
   parser is believed for nothing: it only proposes the tree;
3. the lexer is believed for nothing either: each token is a token by a
   rule of its own, and what is dropped cannot hold a declaration (`tiles`);
4. the formatter writes one form, and what it writes reads back with the
   same meaning (`fmt`);
5. the words the reader reserves and the words an editor colours come from
   one table (`WORDS`, `tmlanguage`).

    python3 reader.py                 # the self-test
    python3 reader.py FILE.vocab      # read one file; prints its declarations
    python3 reader.py --fmt FILE      # the file in the one form (comments are not kept here)
    python3 reader.py --tmlanguage    # the TextMate grammar, from the table
"""
from __future__ import annotations

import json
import random
import re
import sys
from pathlib import Path

NAME = r"[A-Za-z_][A-Za-z0-9_]*(?:-[A-Za-z0-9_]+)*"
# Not in a comment or a text: a line end, or a character an editor may show
# as one or not at all. A carriage return counts only before a line feed.
CTL = r"\x00-\x08\x0a-\x1f\x7f\x85\u2028\u2029"
TOKEN = re.compile(rf"""
    (?P<ws>(?:[ \t\n]|\r\n)+)
  | (?P<comment>(--|//)[^{CTL}]*)
  | (?P<text>"(?:[^"\\{CTL}]|\\[^{CTL}])*")
  | (?P<int>-?[0-9]+)
  | (?P<name>{NAME}(?:/{NAME})*)
  | (?P<quoted>`[A-Za-z0-9_./-]+`)
  | (?P<sym><=>|\|\||&&|->|\.\.|<=|=<|>=|=>|!=|[{{}}():,|.+&^~=<>!?])
""", re.X)

# One table of words. `formula` words stand between names in a rule and are
# never a bare name; they are Alloy's own. The others are words only where
# they stand. A name the bare form cannot write stands in backticks.
WORDS = {
    "formula": ["all", "some", "no", "lone", "one", "and", "or", "not", "implies", "iff", "in", "disj"],
    "declaration": ["abstract", "kind", "extend", "is", "relation", "lifecycle", "rule"],
    "inside": ["via", "list", "of", "acyclic", "source", "target", "per", "at", "most", "state",
               "final", "never", "through", "reach", "from", "on", "record", "needs", "gate"],
    "type": ["text", "int", "bool", "null", "any", "ref"],
    "value": ["true", "false"],
}
RESERVED = set(WORDS["formula"]) | set(WORDS["value"])
QUANT = {"all", "some", "no", "lone", "one"}
SAME = {"&&": "and", "||": "or", "!": "not", "=>": "implies", "<=>": "iff", "=<": "<="}


class Refused(Exception):
    pass


def lex(src: str):
    """Tokens with their spans. Raises on a byte that starts no token."""
    out, pos = [], 0
    while pos < len(src):
        m = TOKEN.match(src, pos)
        if not m:
            raise Refused(f"line {src.count(chr(10), 0, pos) + 1}: no token starts with {src[pos]!r}")
        out.append(("name" if m.lastgroup == "quoted" else m.lastgroup, m.group(), pos, m.end()))
        pos = m.end()
    return out


SYMS = ["<=>", "||", "&&", "->", "..", "<=", "=<", ">=", "=>", "!=",
        "{", "}", "(", ")", ":", ",", "|", ".", "+", "&", "^", "~", "=", "<", ">", "!", "?"]
NAME_FULL = re.compile(rf"{NAME}(?:/{NAME})*\Z")
QUOTED_FULL = re.compile(r"`[A-Za-z0-9_./-]+`\Z")


def bare(s) -> bool:
    """A name the bare form can write."""
    return bool(NAME_FULL.match(s)) and s not in RESERVED


def is_name(s) -> bool:
    return isinstance(s, str) and (bare(s) or bool(QUOTED_FULL.match(s)))


def plain(s: str) -> str:
    """A name without its backticks: what it names."""
    return s[1:-1] if s.startswith("`") else s


def kind_name(s) -> bool:
    return is_name(s) and plain(s) not in WORDS["type"]


def clean(text: str) -> bool:
    """No line end and no character an editor may show as one."""
    return all((ord(c) >= 32 or c == "\t") and c not in "\x7f\x85\u2028\u2029" for c in text)


def is_text(s) -> bool:
    if not (isinstance(s, str) and len(s) >= 2 and s[0] == '"' and s[-1] == '"') or not clean(s):
        return False
    i, inner = 0, s[1:-1]
    while i < len(inner):
        if inner[i] == '"':
            return False
        i += 2 if inner[i] == "\\" else 1
    return i == len(inner)


def is_int(s) -> bool:
    return isinstance(s, str) and s.isascii() and s[s.startswith("-"):].isdigit()


def tiles(src: str, toks) -> None:
    """Shares no code with `lex`. The spans cover the file; each token is a
    token of its sort by a rule of its own, and the longest one that starts
    there; what is dropped is blank, or a comment that is the rest of one
    line. So nothing dropped holds a declaration and no token holds two."""
    pos, word = 0, False
    for kind, text, a, b in toks:
        if a != pos or src[a:b] != text or a == b:
            raise Refused("the tokens do not cover the file")
        if kind == "ws":
            good = not text.replace("\r\n", "\n").strip(" \t\n")
        elif kind == "comment":
            good = (text[:2] in ("--", "//") and clean(text)
                    and (b == len(src) or src[b] == "\n" or src[b:b + 2] == "\r\n"))
        elif kind == "text":
            good = is_text(text)
        elif kind == "name":
            more = (src[b:b + 1] == "-" and re.match(r"[A-Za-z0-9_]", src[b + 1:b + 2] or " ")) or \
                   (src[b:b + 1] == "/" and re.match(r"[A-Za-z_]", src[b + 1:b + 2] or " "))
            good = (bool(NAME_FULL.match(text)) and not word and not more) or bool(QUOTED_FULL.match(text))
        elif kind == "int":
            good = is_int(text) and not word
        elif kind == "sym":
            good = text == next((x for x in SYMS if src.startswith(x, a)), None)
        else:
            good = False
        if not good:
            raise Refused(f"line {src.count(chr(10), 0, a) + 1}: {text!r} is no {kind} token")
        word = kind in ("name", "int")
        pos = b
    if pos != len(src):
        raise Refused("the tokens do not cover the file")


class Parser:
    def __init__(self, toks):
        self.t = [(k, s) for k, s, _, _ in toks if k not in ("ws", "comment")]
        self.i = 0

    def peek(self, n=0):
        return self.t[self.i + n][1] if self.i + n < len(self.t) else None

    def kind(self, n=0):
        return self.t[self.i + n][0] if self.i + n < len(self.t) else None

    def take(self, want=None):
        if self.i >= len(self.t):
            raise Refused(f"the file ends where {want or 'more'} is expected")
        s = self.t[self.i][1]
        if want is not None and s != want:
            raise Refused(f"token {self.i + 1}: {s!r} where {want!r} is expected")
        self.i += 1
        return s

    def name(self, what="a name"):
        k, s = self.t[self.i] if self.i < len(self.t) else (None, None)
        if k != "name" or s in RESERVED:
            raise Refused(f"token {self.i + 1}: {s!r} where {what} is expected")
        self.i += 1
        return s

    def kind_name(self):
        n = self.name("a kind")
        if plain(n) in WORDS["type"]:
            raise Refused(f"token {self.i}: {n!r} is a type, so no kind can have the name")
        return n

    def names(self, sep, what):
        out = [self.name(what)]
        while self.peek() == sep:
            out += [self.take(), self.name(what)]
        return out

    # --- declarations -------------------------------------------------
    def module(self):
        out = []
        while self.peek() is not None:
            out.append(self.decl())
        return ("module", out)

    def desc(self):
        return [self.take()] if self.kind() == "text" else []

    def decl(self):
        w = self.peek()
        if w in ("abstract", "kind"):
            head = [self.take()] if w == "abstract" else []
            head.append(self.take("kind"))
            n = self.kind_name()
            par = [self.take()] + self.names(",", "a kind") if self.peek() == "is" else []
            return ("kind", head, n, par, self.desc(), self.members())
        if w == "extend":
            self.take(); self.take("kind")
            return ("extend", self.kind_name(), self.members())
        if w == "relation":
            self.take(); n = self.name("a relation"); self.take(":")
            pairs = [self.pair()]
            while self.peek() == ",":
                self.take(); pairs.append(self.pair())
            d = self.desc()
            props = None
            if self.peek() == "{":
                self.take(); props = []
                while self.peek() != "}":
                    props.append(self.rel_prop())
                self.take("}")
            return ("relation", n, pairs, d, props)
        if w == "lifecycle":
            self.take(); n = self.name("a lifecycle"); self.take("{")
            lines = []
            while self.peek() != "}":
                lines.append(self.life_line())
            self.take("}")
            return ("lifecycle", n, lines)
        if w == "rule":
            self.take(); n = self.name("a rule"); d = self.desc(); self.take("{")
            f = self.formula(); self.take("}")
            return ("rule", n, d, f)
        raise Refused(f"token {self.i + 1}: {w!r} where a declaration is expected "
                      "(kind, abstract kind, extend kind, relation, lifecycle, rule)")

    def members(self):
        self.take("{"); out = []
        while self.peek() != "}":
            if self.peek() == "lifecycle" and self.peek(1) not in (":", "?"):
                self.take(); out.append(("uses", self.name("a lifecycle")))
            else:
                key = self.name("a field")
                opt = [self.take()] if self.peek() == "?" else []
                self.take(":")
                lst = ([self.take(), self.take("of")]
                       if self.peek() == "list" and self.peek(1) == "of" and self.peek(2) not in (":", "?")
                       else [])
                alts = self.alt()
                while self.peek() == "|":
                    alts += [self.take()] + self.alt()
                via = ([self.take(), self.name("a relation")]
                       if self.peek() == "via" and self.peek(1) not in (":", "?") else [])
                out.append(("field", key, opt, lst, alts, via))
        self.take("}")
        return out

    def alt(self):
        if self.kind() in ("text", "int"):
            return [self.take()]
        w = self.name("a type")
        if w == "int" and (self.peek() == ".." or (self.kind() == "int" and self.peek(1) == "..")):
            out = [w] + ([self.take()] if self.kind() == "int" else []) + [self.take("..")]
            if self.kind() == "int":
                out.append(self.take())
            elif len(out) == 2:
                raise Refused(f"token {self.i + 1}: {self.peek()!r} where a whole number is expected "
                              "(int 0..9, int 1.., int ..9)")
            return out
        if w == "text" and self.peek() == "(":
            return [w, self.take(), self.name("a format"), self.take(")")]
        return [w]

    def pair(self):
        a = self.names("|", "a kind"); self.take("->")
        return ("pair", a, self.names("|", "a kind"))

    def rel_prop(self):
        w = self.peek()
        if w == "acyclic":
            return [self.take()]
        if w == "lifecycle":
            return [self.take(), self.name("a lifecycle")]
        if w == "at":
            n = [self.take(), self.take("most"), self.take("one")]
        elif w in ("one", "some"):
            n = [self.take()]
        else:
            raise Refused(f"token {self.i + 1}: {w!r} where acyclic, lifecycle, or a count "
                          "(one, some, at most one) is expected")
        if self.peek() == "source":
            return n + [self.take(), self.take("per"), self.take("target")]
        return n + [self.take("target"), self.take("per"), self.take("source")]

    def life_line(self):
        w, nxt = self.peek(), self.peek(1)
        if w == "final" and nxt != "->":
            return [self.take()] + self.names(",", "a state")
        if w == "never" and nxt != "->":
            return [self.take(), self.name("a state"), self.take("->"), self.name("a state")]
        if w == "through" and nxt != "->":
            return [self.take(), self.name("a state"), self.take(":"),
                    self.name("a state"), self.take("->"), self.name("a state")]
        if w == "all" and nxt == "reach":
            return [self.take(), self.take(), self.take("final")]
        if w == "reach" and nxt == "final":
            return [self.take(), self.take(), self.take("from")] + self.names(",", "a state")
        if w == "state" and nxt != "->":
            return [self.take()] + self.names(",", "a state")
        if self.kind() != "name" or self.kind(2) != "name":
            raise Refused(f"token {self.i + 1}: {w!r} where a change (a -> b) or a mark "
                          "(state, final, never, through, all reach final, reach final from) is expected")
        out = [self.name("a state"), self.take("->"), self.name("a state")]
        if self.peek() == "on" and self.peek(1) == "record":
            out += [self.take(), self.take()]
        if self.peek() == "needs" and self.peek(1) == "gate":
            out += [self.take(), self.take()] + self.names(",", "a gate")
        return out

    # --- formulas, loosest first, as in Alloy --------------------------
    def chain(self, sub, ops):
        left = sub()
        while self.peek() in ops:
            op = self.take(); left = ("bin", op, left, sub())
        return left

    def formula(self):
        return self.chain(self.iff, ("or", "||"))

    def iff(self):
        return self.chain(self.implies, ("iff", "<=>"))

    def implies(self):
        left = self.conj()
        if self.peek() in ("implies", "=>"):
            op = self.take(); return ("bin", op, left, self.implies())
        return left

    def conj(self):
        return self.chain(self.neg, ("and", "&&"))

    def neg(self):
        w = self.peek()
        if w in ("not", "!"):
            return ("not", self.take(), self.neg())
        if w in QUANT and (self.peek(1) == "disj" or
                           (self.kind(1) == "name" and self.peek(2) in (":", ","))):
            return self.quant()
        return self.atom()

    def quant(self):
        q = self.take()
        decls = [self.vdecl()]
        while self.peek() == ",":
            self.take(); decls.append(self.vdecl())
        self.take("|")
        return ("quant", q, decls, self.formula())

    def vdecl(self):
        disj = [self.take()] if self.peek() == "disj" else []
        vs = self.names(",", "a variable"); self.take(":")
        return (disj, vs, self.set())

    def atom(self):
        w = self.peek()
        if w == "(":
            self.take(); f = self.formula(); self.take(")"); return ("paren", f)
        if w in ("some", "no", "lone", "one"):
            return ("count", self.take(), self.set())
        left = self.operand()
        op = self.peek()
        if op == "in":
            self.take(); return ("in", [op], left, self.set())
        if op in ("not", "!") and self.peek(1) == "in":
            return ("in", [self.take(), self.take()], left, self.set())
        if op in ("=", "!=", "<", "<=", "=<", ">", ">="):
            self.take(); return ("cmp", op, left, self.operand())
        raise Refused(f"token {self.i + 1}: {op!r} where in, =, !=, <, <=, > or >= is expected")

    def operand(self):
        if self.kind() == "int" or self.peek() in ("true", "false"):
            return ("lit", self.take())
        return self.set()

    def set(self):
        left = self.inter()
        while self.peek() == "+":
            self.take(); left = ("union", left, self.inter())
        return left

    def inter(self):
        left = self.join()
        while self.peek() == "&":
            self.take(); left = ("inter", left, self.join())
        return left

    def join(self):
        left = ("prim", self.take() if self.kind() == "text"
                else self.name("a record, a kind or a variable"))
        while self.peek() == ".":
            self.take()
            pre = [self.take()] if self.peek() == "^" else []
            pre += [self.take()] if self.peek() == "~" else []
            n = self.name("a relation or a field")
            avoid = []
            if self.peek() == "not" and self.peek(1) == "through":
                if pre[:1] != ["^"]:
                    raise Refused(f"token {self.i + 1}: `not through` follows a path: .^{n} not through KIND")
                avoid = [self.take(), self.take(), self.name("a kind")]
            left = ("step", left, pre, n, avoid)
        return left


# --- the grammar as a test of a tree --------------------------------------
# No search and no lookahead: each node is tested where it stands. With
# `unparse`, this is what a read is believed for; the parser is not.

FLEVEL = {"or": 1, "||": 1, "iff": 2, "<=>": 2, "implies": 3, "=>": 3, "and": 4, "&&": 4}
CMP = ("=", "!=", "<", "<=", "=<", ">", ">=")


def listed(xs, sep, ok) -> bool:
    """x (sep x)* with every x passing `ok`."""
    return (len(xs) % 2 == 1 and all(ok(x) for x in xs[0::2])
            and all(x == sep for x in xs[1::2]))


def flevel(f) -> int:
    return FLEVEL.get(f[1], -1) if f[0] == "bin" else 5 if f[0] == "not" else 0 if f[0] == "quant" else 6


def ends_open(f) -> bool:
    if f[0] == "quant":
        return True
    return (f[0] == "bin" and ends_open(f[3])) or (f[0] == "not" and ends_open(f[2]))


def set_ok(t, rank=0) -> bool:
    """rank 0: a union may stand here; 1: an intersection; 2: a join only."""
    if not isinstance(t, tuple) or not t:
        return False
    if t[0] == "union" and len(t) == 3:
        return rank == 0 and set_ok(t[1], 0) and set_ok(t[2], 1)
    if t[0] == "inter" and len(t) == 3:
        return rank <= 1 and set_ok(t[1], 1) and set_ok(t[2], 2)
    if t[0] == "prim" and len(t) == 2:
        return is_name(t[1]) or is_text(t[1])
    if t[0] == "step" and len(t) == 5:
        return (set_ok(t[1], 2) and t[2] in ([], ["^"], ["~"], ["^", "~"]) and is_name(t[3])
                and (t[4] == [] or (t[2][:1] == ["^"] and t[4][:2] == ["not", "through"]
                                    and len(t[4]) == 3 and is_name(t[4][2]))))
    return False


def operand_ok(t) -> bool:
    if isinstance(t, tuple) and len(t) == 2 and t[0] == "lit":
        return is_int(t[1]) or t[1] in ("true", "false")
    return set_ok(t)


def formula_ok(f) -> bool:
    if not isinstance(f, tuple) or not f:
        return False
    k = f[0]
    if k == "bin" and len(f) == 4:
        lv = FLEVEL.get(f[1])
        if lv is None or not formula_ok(f[2]) or not formula_ok(f[3]) or ends_open(f[2]):
            return False
        right = f[1] in ("implies", "=>")
        left_ok = flevel(f[2]) > lv if right else flevel(f[2]) >= lv
        right_ok = f[3][0] == "quant" or (flevel(f[3]) >= lv if right else flevel(f[3]) > lv)
        return left_ok and right_ok
    if k == "not" and len(f) == 3:
        return f[1] in ("not", "!") and formula_ok(f[2]) and flevel(f[2]) in (0, 5, 6)
    if k == "quant" and len(f) == 4:
        return (f[1] in QUANT and len(f[2]) >= 1 and formula_ok(f[3])
                and all(len(d) == 3 and d[0] in ([], ["disj"]) and listed(d[1], ",", is_name)
                        and set_ok(d[2]) for d in f[2]))
    if k == "paren" and len(f) == 2:
        return formula_ok(f[1])
    if k == "count" and len(f) == 3:
        return f[1] in ("some", "no", "lone", "one") and set_ok(f[2])
    if k == "in" and len(f) == 4:
        return f[1] in (["in"], ["not", "in"], ["!", "in"]) and operand_ok(f[2]) and set_ok(f[3])
    if k == "cmp" and len(f) == 4:
        return f[1] in CMP and operand_ok(f[2]) and operand_ok(f[3])
    return False


def alt_ok(xs) -> bool:
    return (len(xs) == 1 and (is_text(xs[0]) or is_int(xs[0]) or is_name(xs[0]))) \
        or (len(xs) == 4 and xs[0] == "int" and is_int(xs[1]) and xs[2] == ".." and is_int(xs[3])) \
        or (len(xs) == 3 and xs[0] == "int" and is_int(xs[1]) and xs[2] == "..") \
        or (len(xs) == 3 and xs[0] == "int" and xs[1] == ".." and is_int(xs[2])) \
        or (len(xs) == 4 and xs[0] == "text" and xs[1] == "(" and is_name(xs[2]) and xs[3] == ")")


def member_ok(m) -> bool:
    if m[0] == "uses":
        return len(m) == 2 and is_name(m[1])
    if m[0] != "field" or len(m) != 6:
        return False
    alts, cur = [], []
    for x in m[4]:
        if x == "|":
            alts.append(cur); cur = []
        else:
            cur.append(x)
    alts.append(cur)
    return (is_name(m[1]) and m[2] in ([], ["?"]) and m[3] in ([], ["list", "of"])
            and all(alt_ok(a) for a in alts)
            and (m[5] == [] or (len(m[5]) == 2 and m[5][0] == "via" and is_name(m[5][1]))))


def line_ok(xs) -> bool:
    if xs[:1] == ["final"] and xs[1:2] != ["->"]:
        return listed(xs[1:], ",", is_name)
    if xs[:1] == ["never"] and xs[1:2] != ["->"]:
        return len(xs) == 4 and is_name(xs[1]) and xs[2] == "->" and is_name(xs[3])
    if xs[:1] == ["through"] and xs[1:2] != ["->"]:
        return (len(xs) == 6 and is_name(xs[1]) and xs[2] == ":" and is_name(xs[3])
                and xs[4] == "->" and is_name(xs[5]))
    if xs == ["all", "reach", "final"]:
        return True
    if xs[:3] == ["reach", "final", "from"]:
        return listed(xs[3:], ",", is_name)
    if xs[:1] == ["state"] and xs[1:2] != ["->"]:
        return listed(xs[1:], ",", is_name)
    if not (len(xs) >= 3 and is_name(xs[0]) and xs[1] == "->" and is_name(xs[2])):
        return False
    rest = xs[3:]
    if rest[:2] == ["on", "record"]:
        rest = rest[2:]
    return rest == [] or (rest[:2] == ["needs", "gate"] and listed(rest[2:], ",", is_name))


def prop_ok(xs) -> bool:
    counts = (["one"], ["some"], ["at", "most", "one"])
    ends = (["source", "per", "target"], ["target", "per", "source"])
    return (xs == ["acyclic"] or (len(xs) == 2 and xs[0] == "lifecycle" and is_name(xs[1]))
            or any(xs == c + e for c in counts for e in ends))


def decl_ok(d) -> bool:
    k = d[0]
    desc_ok = lambda x: x == [] or (len(x) == 1 and is_text(x[0]))
    if any(isinstance(x, tuple) for x in d[1:]) and k != "rule":
        return False
    if k == "kind" and len(d) == 6:
        return (d[1] in (["kind"], ["abstract", "kind"]) and kind_name(d[2]) and desc_ok(d[4])
                and (d[3] == [] or (d[3][0] == "is" and listed(d[3][1:], ",", is_name)))
                and all(member_ok(m) for m in d[5]))
    if k == "extend" and len(d) == 3:
        return kind_name(d[1]) and all(member_ok(m) for m in d[2])
    if k == "relation" and len(d) == 5:
        return (is_name(d[1]) and len(d[2]) >= 1 and desc_ok(d[3])
                and all(len(p) == 3 and p[0] == "pair" and listed(p[1], "|", is_name)
                        and listed(p[2], "|", is_name) for p in d[2])
                and (d[4] is None or all(prop_ok(x) for x in d[4])))
    if k == "lifecycle" and len(d) == 3:
        return is_name(d[1]) and all(line_ok(x) for x in d[2])
    if k == "rule" and len(d) == 4:
        return is_name(d[1]) and desc_ok(d[2]) and formula_ok(d[3])
    return False


def shaped(tree) -> bool:
    return (isinstance(tree, tuple) and len(tree) == 2 and tree[0] == "module"
            and isinstance(tree[1], list)
            and all(isinstance(d, tuple) and len(d) >= 2 and decl_ok(d) for d in tree[1]))


def unparse(t) -> list[str]:
    """The tokens of a tree, in order: only what the tree holds."""
    if isinstance(t, list):
        return [x for part in t for x in (unparse(part) if isinstance(part, (tuple, list)) else [part])]
    k = t[0]
    if k == "module":
        return unparse(t[1])
    if k == "kind":
        return t[1] + [t[2]] + t[3] + t[4] + ["{"] + unparse(t[5]) + ["}"]
    if k == "extend":
        return ["extend", "kind", t[1], "{"] + unparse(t[2]) + ["}"]
    if k == "uses":
        return ["lifecycle", t[1]]
    if k == "field":
        return [t[1]] + t[2] + [":"] + t[3] + t[4] + t[5]
    if k == "relation":
        out = ["relation", t[1], ":"]
        for i, p in enumerate(t[2]):
            out += ([","] if i else []) + p[1] + ["->"] + p[2]
        return out + t[3] + ((["{"] + unparse(t[4]) + ["}"]) if t[4] is not None else [])
    if k == "lifecycle":
        return ["lifecycle", t[1], "{"] + unparse(t[2]) + ["}"]
    if k == "rule":
        return ["rule", t[1]] + t[2] + ["{"] + unparse(t[3]) + ["}"]
    if k == "bin":
        return unparse(t[2]) + [t[1]] + unparse(t[3])
    if k == "not":
        return [t[1]] + unparse(t[2])
    if k == "quant":
        out = [t[1]]
        for i, (disj, vs, s) in enumerate(t[2]):
            out += ([","] if i else []) + disj + vs + [":"] + unparse(s)
        return out + ["|"] + unparse(t[3])
    if k == "paren":
        return ["("] + unparse(t[1]) + [")"]
    if k == "count":
        return [t[1]] + unparse(t[2])
    if k == "in":
        return unparse(t[2]) + t[1] + unparse(t[3])
    if k == "cmp":
        return unparse(t[2]) + [t[1]] + unparse(t[3])
    if k in ("lit", "prim"):
        return [t[1]]
    if k == "union":
        return unparse(t[1]) + ["+"] + unparse(t[2])
    if k == "inter":
        return unparse(t[1]) + ["&"] + unparse(t[2])
    if k == "step":
        return unparse(t[1]) + ["."] + t[2] + [t[3]] + t[4]
    raise AssertionError(k)


def meaning(t):
    """The tree with the author's spelling taken out: brackets dropped, a
    symbol for its word, a name without its backticks, and one order for
    what is a set: declarations, members, parents, the ends and properties
    of a relation, the lines of a lifecycle. A formula keeps its order.
    Two files with one meaning are one vocabulary."""
    if isinstance(t, list):
        return [meaning(x) for x in t]
    if not isinstance(t, tuple):
        return plain(SAME.get(t, t)) if isinstance(t, str) else t
    if t[0] == "paren":
        return meaning(t[1])
    if t[0] == "module":
        return ("module", sorted((meaning(d) for d in t[1]), key=repr))
    if t[0] == "kind":
        parents = sorted(plain(x) for x in t[3][1::2])
        return ("kind", t[1], plain(t[2]), parents, t[4], sorted((meaning(m) for m in t[5]), key=repr))
    if t[0] == "extend":
        return ("extend", plain(t[1]), sorted((meaning(m) for m in t[2]), key=repr))
    if t[0] == "relation":
        ends = sorted({(plain(a), plain(b)) for p in t[2] for a in p[1][0::2] for b in p[2][0::2]})
        return ("relation", plain(t[1]), ends, t[3],
                None if t[4] is None else sorted([plain(x) for x in p] for p in t[4]))
    if t[0] == "lifecycle":
        changes, states, final, reach, marks = [], set(), set(), set(), []
        for line in t[2]:
            names = [plain(x) for x in line]
            if line[0] in ("final", "state") and line[1:2] != ["->"]:
                (final if line[0] == "final" else set()).update(names[1::2])
                states |= set(names[1::2])
            elif line[:3] == ["reach", "final", "from"]:
                reach |= set(names[3::2]); states |= reach
            elif line[:2] == ["all", "reach"]:
                marks.append(line)
            elif line[0] in ("never", "through") and line[1:2] != ["->"]:
                marks.append([line[0]] + names[1:]); states |= {names[1], names[-3], names[-1]}
            else:
                i = line.index("gate", 3) + 1 if "gate" in line[3:] else len(line)
                changes.append(names[:i] + sorted(x for x in names[i:] if x != ","))
                states |= {names[0], names[2]}
        return ("lifecycle", plain(t[1]), sorted(states), sorted(changes), sorted(final),
                sorted(reach), sorted(marks))
    return tuple(meaning(x) for x in t)


def read(src: str):
    """A file is read only when the tree printed back is the file's tokens."""
    toks = lex(src)
    tiles(src, toks)
    tree = Parser(toks).module()
    if not shaped(tree):
        raise Refused("the reader built a tree that is no tree of the grammar: a bug of the reader")
    want = [s for k, s, _, _ in toks if k not in ("ws", "comment")]
    got = unparse(tree)
    if got != want:
        n = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
        raise Refused(f"token {n + 1}: read as {got[n:n + 1]} where the file has {want[n:n + 1]}")
    return tree


# --- the one form ---------------------------------------------------------
# Spelling and layout are normalised; the order of declarations and of
# members is the author's. The product's formatter also keeps comments.

WIDTH = 100
LEVEL = {"or": 1, "iff": 2, "implies": 3, "and": 4}


def strip(t):
    """The tree without brackets and with a word for each symbol, order kept."""
    if isinstance(t, list):
        return [strip(x) for x in t]
    if not isinstance(t, tuple):
        if isinstance(t, str) and t.startswith("`") and bare(plain(t)):
            return plain(t)
        return SAME.get(t, t)
    if t[0] == "paren":
        return strip(t[1])
    return tuple(strip(x) for x in t)


def open_end(f) -> bool:
    """Does the formula end in a quantifier, which would take what follows?"""
    if f[0] == "quant":
        return True
    if f[0] == "bin":
        return open_end(f[3])
    return f[0] == "not" and open_end(f[2])


def level(f) -> int:
    return LEVEL[f[1]] if f[0] == "bin" else 6 if f[0] == "quant" else 5


def show_set(t) -> str:
    if t[0] == "prim":
        return t[1]
    if t[0] == "union":
        return f"{show_set(t[1])} + {show_set(t[2])}"
    if t[0] == "inter":
        return f"{show_set(t[1])} & {show_set(t[2])}"
    avoid = f" not through {t[4][2]}" if t[4] else ""
    return f"{show_set(t[1])}.{''.join(t[2])}{t[3]}{avoid}"


def show(f, top=False) -> str:
    k = f[0]
    if k == "bin":
        lv = LEVEL[f[1]]
        right_assoc = f[1] == "implies"
        left, right = show(f[2]), show(f[3])
        if level(f[2]) < lv or (right_assoc and level(f[2]) == lv) or open_end(f[2]):
            left = f"({left})"
        if f[3][0] == "bin" and (level(f[3]) < lv or (not right_assoc and level(f[3]) == lv)):
            right = f"({right})"
        return f"{left} {f[1]} {right}"
    if k == "not":
        inner = show(f[2])
        return f"not ({inner})" if f[2][0] == "bin" else f"not {inner}"
    if k == "quant":
        decls = ", ".join(f"{'disj ' if d else ''}{spaced(vs)}: {show_set(s)}" for d, vs, s in f[2])
        head = f"{f[1]} {decls} |"
        body = show(f[3])
        if top and len(head) + len(body) + 3 > WIDTH:
            return f"{head}\n    {body}"
        return f"{head} {body}"
    if k == "count":
        return f"{f[1]} {show_set(f[2])}"
    if k == "in":
        return f"{show_operand(f[2])} {' '.join(f[1])} {show_set(f[3])}"
    if k == "cmp":
        return f"{show_operand(f[2])} {f[1]} {show_operand(f[3])}"
    raise AssertionError(k)


def show_operand(t) -> str:
    return t[1] if t[0] == "lit" else show_set(t)


def spaced(tokens) -> str:
    out = ""
    for tok in tokens:
        tight = tok in (",", ")", "?", ":", "..") or out.endswith(("(", ".."))
        out += tok if not out or tight else " " + tok
    return out


def show_decl(d) -> str:
    k = d[0]
    if k in ("kind", "extend"):
        if k == "kind":
            head = spaced(d[1] + [d[2]] + d[3] + d[4])
            members = d[5]
        else:
            head, members = f"extend kind {d[1]}", d[2]
        if not members:
            return head + " { }"
        lines = [f"  lifecycle {m[1]}" if m[0] == "uses" else
                 "  " + spaced([m[1]] + m[2] + [":"] + m[3] + m[4] + m[5]) for m in members]
        return "\n".join([head + " {"] + lines + ["}"])
    if k == "relation":
        pairs = ", ".join(f"{' | '.join(x for x in p[1] if x != '|')} -> "
                          f"{' | '.join(x for x in p[2] if x != '|')}" for p in d[2])
        head = f"relation {d[1]}: {pairs}" + "".join(f" {x}" for x in d[3])
        if d[4] is None:
            return head
        if not d[4]:
            return head + " { }"
        return "\n".join([head + " {"] + ["  " + " ".join(p) for p in d[4]] + ["}"])
    if k == "lifecycle":
        return "\n".join([f"lifecycle {d[1]} {{"] + ["  " + spaced(line) for line in d[2]] + ["}"])
    head = f"rule {d[1]}" + "".join(f" {x}" for x in d[2])
    return f"{head} {{\n  {show(d[3], top=True)}\n}}"


def fmt(src: str) -> str:
    """The file in the one form. Refuses to give a text that reads otherwise."""
    tree = read(src)
    out = "\n\n".join(show_decl(d) for d in strip(tree)[1]) + "\n"
    if meaning(read(out)) != meaning(tree):
        raise AssertionError("the one form reads with another meaning: a bug of the formatter")
    return out


def without_comments(src: str) -> str:
    """The file's text with its comments taken out, for comparing layouts."""
    lines, cur, only_comment = [], "", False
    for kind, text, _, _ in lex(src):
        if kind == "comment":
            only_comment = not cur.strip()
            continue
        for ch in text:
            if ch == "\n":
                if not (only_comment and not cur.strip()):
                    lines.append(cur.rstrip())
                cur, only_comment = "", False
            else:
                cur += ch
    if cur.strip():
        lines.append(cur.rstrip())
    while lines and not lines[0]:
        lines.pop(0)
    return "\n".join(lines).rstrip("\n") + "\n"


def tmlanguage() -> str:
    """The TextMate grammar, from the table of words and the token rules."""
    def words(*groups):
        ws = sorted(w for g in groups for w in WORDS[g])
        return r"\b(" + "|".join(ws) + r")\b(?![-/])"
    return json.dumps({
        "$schema": "https://raw.githubusercontent.com/martinring/tmlanguage/master/tmlanguage.json",
        "name": "Writfold vocabulary",
        "scopeName": "source.writfold-vocab",
        "fileTypes": ["vocab"],
        "patterns": [
            {"name": "comment.line.double-dash.writfold-vocab", "match": r"(--|//).*$"},
            {"name": "string.quoted.double.writfold-vocab", "match": r'"(?:[^"\\]|\\.)*"'},
            {"name": "keyword.control.writfold-vocab", "match": words("declaration")},
            {"name": "keyword.operator.word.writfold-vocab", "match": words("formula")},
            {"name": "keyword.other.writfold-vocab", "match": words("inside")},
            {"name": "support.type.writfold-vocab", "match": words("type")},
            {"name": "constant.language.writfold-vocab", "match": words("value")},
            {"name": "constant.numeric.writfold-vocab", "match": r"\b[0-9]+\b"},
            {"name": "keyword.operator.writfold-vocab",
             "match": r"<=>|\|\||&&|->|\.\.|<=|=<|>=|=>|!=|[|.+&^~=<>!?]"},
        ],
    }, indent=2) + "\n"


TESTS = [
    # the places the review found two readings, each now with one
    ("record equality", 'rule r { no disj a, b: service | a.name = b.name and a != b }', True),
    ("or is looser than and", 'rule r { all a: k | a.x = 1 and a.y = 2 or a.z = 3 }', True),
    ("implies is right associative", 'rule r { all a: k | some a.x implies some a.y implies some a.z }', True),
    ("final takes a list, then a change follows", 'lifecycle l { a -> b final b, c  b -> c }', True),
    ("a mark begins with its word", 'lifecycle l { a -> b  b -> c  through b: a -> c }', True),
    ("a state named like a mark word", 'lifecycle l { final -> never  never -> final  final never }', True),
    ("a field named lifecycle", 'kind k { lifecycle: text  lifecycle l }', True),
    ("a list of a union", 'kind k { owners: list of team | person  note: text | null }', True),
    ("several parents", 'kind k is a, b "two parents" { }', True),
    ("a relation named like a formula word", 'relation in: a -> b', False),
    ("a quantifier as the last operand", 'rule r { all a: k | some a.x and no b: a.r | b.state = "retired" }', True),
    ("some of a set, and some as a quantifier", 'rule r { all a: k | some a.runbook or some b: a.r | b in k }', True),
    ("a kind named like a declaration word", 'kind rule { }  relation relation: rule -> rule  kind kind is rule { }', True),
    ("a field named via after a reference", 'kind k { owner: team  via: text  by: team via owned-by }', True),
    ("a kind named list, a field named of", 'kind k { a: list  of: text  b: list of text }', True),
    ("disj belongs to its declaration, as in Alloy", 'rule r { all disj a, b: k, c: j | a != b and c in j }', True),
    ("a comment straight after a name", 'kind k { }//x\nkind j { }--y', True),
    ("a state named like a formula word", 'lifecycle l { some -> all }', False),
    ("the same states in backticks, and odd names of today", 'lifecycle l { `some` -> `all`  `a.b` -> `c/d`  state `2fa`, `a--b` }', True),
    ("a field of each sort", 'kind `2fa` { `1st`: int -5..  `in`?: 1 | 2 | 3  r: ref  u: any  n: int ..10 | null }', True),
    ("a relation with any kind at an end", 'relation r: any -> service | any "between anything"', True),
    ("states with no change, and some that must reach an end", 'lifecycle l { state a, b  a -> c  final c  reach final from a }', True),
    ("Alloy's !in", 'rule r { all x: service | x !in gateway }', True),
    ("a line feed after a carriage return", 'kind k { }\r\nkind j { } -- note\r\n', True),
    ("a carriage return that hides a rule", 'kind k { } -- note\rrule r { no a: k | a = a }\n', False),
    ("a line separator in a text", 'kind k "a\u2028kind j { }" { }', False),
    ("a bound that is no number", 'kind k { x: int 0..max }', False),
    ("an exception with no path", 'rule r { no s: service, v: s.env not through gateway | s = v }', False),
    ("a kind named like a type", 'kind int { }', False),
    ("subtraction", 'rule r { all a: k | a.x = 5-3 }', False),
    # spellings with one meaning
    ("Alloy's symbols", 'rule r { all a: k | !(a.x = 1 && a.y =< 2) => a.z != 3 }', True),
    ("spare brackets", 'rule r { all a: k | ((a.x = 1)) and (a.y = 2) }', True),
    # what must be refused
    ("a rule cut short", 'rule r { all a: k | a.x = 1', False),
    ("a word where a declaration starts", 'kind k { } rules r { }', False),
    ("a text over two lines", 'kind k "one\ntwo" { }', False),
    ("a block comment", 'kind k { } /* kind j { } */', False),
    ("brackets round a set", 'rule r { all a: k | (a.r + a.s) in k }', False),
]

SAME_MEANING = [
    ('rule r { all a: k | a.x = 1 and a.y = 2 or a.z = 3 }', 'rule r { all a: k | ((a.x = 1 && a.y = 2)) || a.z = 3 }', True),
    ('rule r { all a: k | a.x = 1 and a.y = 2 or a.z = 3 }', 'rule r { all a: k | a.x = 1 and (a.y = 2 or a.z = 3) }', False),
    ('kind k { a: text  b?: int }', 'kind k {\n  b?: int -- second\n  a: text\n}', True),
    ('kind k { a: text }  kind j { }', 'kind j { }  kind k { a: text }', True),
    ('kind k is a, b { }', 'kind k is b, a { }', True),
    ('rule r { all a: k | some a.x implies some a.y implies some a.z }', 'rule r { all a: k | some a.x => (some a.y => some a.z) }', True),
    ('rule r { all a: k | some a.x implies some a.y implies some a.z }', 'rule r { all a: k | (some a.x => some a.y) => some a.z }', False),
    ('lifecycle l { a -> b  b -> c needs gate g, h  final c, d  never c -> a }',
     'lifecycle l { never c -> a  final d  b -> c needs gate h, g  final c  a -> b }', True),
    ('lifecycle l { a -> b  b -> c }', 'lifecycle l { a -> b  b -> c on record }', False),
    ('relation r: a | b -> c { acyclic  one target per source }',
     'relation r: b -> c, a -> c { one target per source  acyclic }', True),
    ('relation r: a -> b', 'relation r: b -> a', False),
    ('kind is { a: text }  kind k is is { }', 'kind is { a: text }  kind k { }', False),
    ('kind k is a, is { }', 'kind k is a { }', False),
    ('kind `service` { `owner`: `team` }', 'kind service { owner: team }', True),
    ('rule r { all x: service | x !in gateway }', 'rule r { all x: service | x not in gateway }', True),
    ('lifecycle l { a -> b  state a, c }', 'lifecycle l { state c  a -> b }', True),
    ('lifecycle l { a -> b }', 'lifecycle l { a -> b  state c }', False),
]


def bracket(f, rng):
    """A formula without brackets, given the brackets its shape needs and a
    few it does not; `&&` for `and` now and then."""
    k = f[0]
    if k == "bin":
        word = f[1]
        lv, right = FLEVEL[word], word == "implies"
        a, b = bracket(f[2], rng), bracket(f[3], rng)
        if flevel(a) < lv or (right and flevel(a) == lv) or ends_open(a):
            a = ("paren", a)
        if b[0] != "quant" and (flevel(b) < lv or (not right and flevel(b) == lv)):
            b = ("paren", b)
        sym = {"and": "&&", "or": "||", "implies": "=>", "iff": "<=>"}[word]
        out = ("bin", sym if rng.random() < 0.3 else word, a, b)
    elif k == "not":
        a = bracket(f[2], rng)
        out = ("not", "!" if rng.random() < 0.3 else "not", ("paren", a) if a[0] == "bin" else a)
    elif k == "quant":
        out = ("quant", f[1], f[2], bracket(f[3], rng))
    else:
        out = f
    return ("paren", out) if rng.random() < 0.1 else out


def some_set(rng, depth=2):
    r = rng.random()
    if depth and r < 0.15:
        return ("union", some_set(rng, depth - 1), some_inter(rng, depth - 1))
    return some_inter(rng, depth)


def some_inter(rng, depth):
    if depth and rng.random() < 0.15:
        return ("inter", some_inter(rng, depth - 1), some_join(rng))
    return some_join(rng)


def some_join(rng):
    t = ("prim", rng.choice(["a", "b", "service", '"harbor-api"', "depends-on"]))
    for _ in range(rng.randint(0, 2)):
        pre = rng.choice([[], [], ["^"], ["~"], ["^", "~"]])
        avoid = ["not", "through", "gateway"] if pre[:1] == ["^"] and rng.random() < 0.3 else []
        t = ("step", t, pre, rng.choice(["depends-on", "env", "owner", "infra/uses"]), avoid)
    return t


def some_formula(rng, depth):
    r = rng.random()
    if depth and r < 0.45:
        op = rng.choice(["and", "or", "implies", "iff"])
        return ("bin", op, some_formula(rng, depth - 1), some_formula(rng, depth - 1))
    if depth and r < 0.55:
        return ("not", "not", some_formula(rng, depth - 1))
    if depth and r < 0.75:
        decls = [(["disj"] if rng.random() < 0.2 else [], rng.choice([["x"], ["x", ",", "y"]]), some_set(rng))
                 for _ in range(rng.randint(1, 2))]
        return ("quant", rng.choice(sorted(QUANT)), decls, some_formula(rng, depth - 1))
    if r < 0.82:
        return ("count", rng.choice(["some", "no", "lone", "one"]), some_set(rng))
    if r < 0.9:
        return ("in", rng.choice([["in"], ["not", "in"]]), some_set(rng), some_set(rng))
    right = rng.choice([("lit", "3"), ("lit", "true"), ("prim", '"prod"'), some_set(rng)])
    return ("cmp", rng.choice(CMP), some_set(rng), right)


def generated(n=3000) -> int:
    """On generated formulas: the bracketed tree is a tree of the grammar,
    the reader gives exactly that tree back from its tokens, and the one
    form of the text reads with the same meaning."""
    rng, bad = random.Random(1766), 0
    for _ in range(n):
        tree = ("module", [("rule", "r", [], bracket(some_formula(rng, 4), rng))])
        text = " ".join(unparse(tree))
        try:
            got = read(text)
            good = shaped(tree) and got == tree and meaning(read(fmt(text))) == meaning(tree)
        except (Refused, AssertionError) as e:
            good = False
        if not good:
            bad += 1
            if bad <= 3:
                print(f"WRONG: generated: {text}")
    print(f"{'ok' if not bad else 'WRONG'}: {n} generated formulas: the tree with its brackets is a tree "
          "of the grammar, the reader gives it back from its tokens, the one form keeps its meaning")
    return bad


# Trees with the right tokens and the wrong shape: what a parser with a
# mistake would hand over. `unparse` cannot tell; `shaped` must.
A, B, C = (("cmp", "=", ("step", ("prim", "a"), [], x, []), ("lit", "1")) for x in "xyz")
MISREAD = [
    ("`and` read looser than `or`", ("rule", "r", [], ("bin", "and", A, ("bin", "or", B, C)))),
    ("a chain of `and` read to the right", ("rule", "r", [], ("bin", "and", A, ("bin", "and", B, C)))),
    ("a quantifier that ends before the formula does",
     ("rule", "r", [], ("bin", "and", ("quant", "all", [([], ["a"], ("prim", "k"))], A), B))),
    ("a field that took the next field", ("kind", ["kind"], "k", [], [], [("field", "a", [], [], ["text", "b", ":", "int"], [])])),
    ("a change that took the next change", ("lifecycle", "l", [["a", "->", "b", "c", "->", "d"]])),
    ("a union read to the right", ("rule", "r", [], ("count", "some", ("union", ("prim", "a"), ("union", ("prim", "b"), ("prim", "c")))))),
]


def selftest() -> int:
    bad = 0
    for label, d in MISREAD:
        good = not shaped(("module", [d])) and read(" ".join(unparse(d))) != ("module", [d])
        bad += not good
        print(f"{'ok' if good else 'WRONG'}: not believed: {label}")
    good = (not is_text('"a" kind x { } "b"') and is_text('"a \\" b"') and not is_text('"a\\"')
            and not shaped(("module", ())) and not shaped(("module", [], "x")) and shaped(("module", [])))
    bad += not good
    print(f"{'ok' if good else 'WRONG'}: not believed: a text that holds a declaration between two quotes")
    bad += generated()
    here = Path(__file__).resolve().parent
    for f in sorted(here.glob("*.vocab")):
        tree = read(f.read_text())
        kinds = {}
        for d in tree[1]:
            kinds[d[0]] = kinds.get(d[0], 0) + 1
        print(f"ok: {f.name}: " + " ".join(f"{k}={v}" for k, v in sorted(kinds.items())))
        if fmt(f.read_text()) != without_comments(f.read_text()):
            bad += 1; print(f"WRONG: {f.name} is not in the one form")
        short = ("module", tree[1][:-1])
        want = [s for k, s, _, _ in lex(f.read_text()) if k not in ("ws", "comment")]
        if unparse(short) == want:
            bad += 1; print(f"WRONG: {f.name}: a tree without its last declaration prints the file")
    for label, src, ok in TESTS:
        try:
            read(src); got = True; why = ""
        except Refused as e:
            got = False; why = f" ({e})"
        bad += got != ok
        print(f"{'ok' if got == ok else 'WRONG'}: {label}: {'read' if got else 'refused'}{why}")
    for a, b, eq in SAME_MEANING:
        got = meaning(read(a)) == meaning(read(b))
        bad += got != eq
        print(f"{'ok' if got == eq else 'WRONG'}: {'one' if got else 'another'} meaning: {b!r}")
    texts = [src for _, src, ok in TESTS if ok] + [x for a, b, _ in SAME_MEANING for x in (a, b)]
    texts += [f.read_text() for f in sorted(here.glob("*.vocab"))]
    for src in texts:
        once = fmt(src)
        if fmt(once) != once or meaning(read(once)) != meaning(read(src)):
            bad += 1; print(f"WRONG: the one form of {src[:50]!r} is not stable")
    print(f"ok: {len(texts)} texts: the one form reads with the same meaning, and is its own one form")
    pages = [here / "reference.md", here.parent / "2026-12-26-rules-over-records.md"]
    for page in pages:
        if not page.exists():
            continue
        block = re.search(r"```text\n(.*?)```", page.read_text(), re.S).group(1)
        good = fmt(block) == without_comments(block)
        bad += not good
        print(f"{'ok' if good else 'WRONG'}: the first example of {page.name} reads and is in the one form")
    tm = here / "vocab.tmLanguage.json"
    if tm.exists() and tm.read_text() != tmlanguage():
        bad += 1; print("WRONG: vocab.tmLanguage.json is not what the table of words gives")
    else:
        print("ok: vocab.tmLanguage.json is what the table of words gives")
    print("READER ok" if not bad else f"READER: {bad} wrong")
    return 1 if bad else 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--tmlanguage"]:
        sys.stdout.write(tmlanguage())
    elif len(sys.argv) == 3 and sys.argv[1] == "--fmt":
        sys.stdout.write(fmt(open(sys.argv[2]).read()))
    elif len(sys.argv) == 2:
        try:
            for d in read(open(sys.argv[1]).read())[1]:
                print(d[0], d[2] if d[0] == "kind" else d[1])
        except Refused as e:
            print(f"refused: {e}"); sys.exit(1)
    else:
        sys.exit(selftest())
