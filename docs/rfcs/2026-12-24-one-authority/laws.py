# The same kernel as authority.rs, run over random cases (no C linker on this machine).
import random
ACTS = ["read","write","run","reach","commit","push","publish","spawn"]
ATS = ["tree","reserved","beyond","guarded"]
WITHIN, CHANGE, COMMIT, BEYOND, GUARDED, RESERVED = range(6)
CONFIRM, AUTO, FLOW, OPEN = range(4)
def far(act, at):
    if act == "read" and at in ("tree","reserved"): return WITHIN
    if act in ("write","run") and at == "reserved": return RESERVED
    if at == "guarded": return GUARDED
    if act in ("publish","push","reach"): return BEYOND
    if at == "beyond": return BEYOND
    if act == "commit": return COMMIT
    if act == "write": return CHANGE
    return WITHIN
def clip(s, most): a, lo, hi, n = s; return (a, lo, min(hi, most), n)
def own_file(word, s): return (word, ("own",), clip(s, BEYOND) if word == "hold" else s)
def project(word, s): return None if word == "hold" else (word, ("project",), s)
def reserved(): return ("no", ("reserved",), (None, RESERVED, RESERVED, ("any",)))
def mode(m):
    hold = lambda hi: ("hold", ("mode", m), (None, WITHIN, hi, ("any",)))
    return {CONFIRM: [hold(WITHIN), ("ask", ("mode", m), (None, CHANGE, COMMIT, ("any",)))], AUTO: [hold(CHANGE)], FLOW: [hold(COMMIT)], OPEN: [hold(GUARDED)]}[m]
def answer(req, e, session): return ("hold", ("answer", req), clip(session, BEYOND) if session else (e[0], WITHIN, GUARDED, ("call", e[3])))
def attenuate(lacks):
    out = [("no", ("parent",), (a, WITHIN, RESERVED, ("any",))) for a in lacks]
    if "write" in lacks or "reach" in lacks: out.append(("no", ("parent",), ("run", GUARDED, RESERVED, ("any",))))
    return out
def under(p, n): return len(p) > 0 and tuple(n[:len(p)]) == tuple(p)
def covers(s, e):
    a, lo, hi, n = s; f = far(e[0], e[1])
    if a is not None and a != e[0]: return False
    if not (lo <= f <= hi): return False
    if n[0] == "any": return True
    if n[0] == "under": return under(n[1], e[2])
    if n[0] == "but": return not any(under(p, e[2]) for p in n[1])
    return n[1] == e[3]
def strength(s):
    w, by, _ = s
    if w == "no": return 4
    if w == "hold" and (by[0] == "answer" or by == ("mode", OPEN)): return 3
    if w == "ask": return 2
    return 1
R, A, H = 0, 1, 2
def decide(said, e, present=True, may_ask=True):
    best = None
    for s in said:
        if covers(s[2], e) and (best is None or strength(s) > strength(best)): best = s
    word, by = (A, ("nobody",)) if best is None else ({"no": R, "ask": A, "hold": H}[best[0]], best[1])
    if word == A and not may_ask: return (R, ("parent",))
    if word == A and not present: return (R, ("nooperator",))
    return (word, by)
rnd = random.Random(7)
def scope():
    a, b = rnd.randrange(6), rnd.randrange(6)
    n = [("any",), ("under", (rnd.randrange(2),)), ("but", ((rnd.randrange(2),),)), ("call", rnd.randrange(2))][rnd.randrange(4)]
    return (None if rnd.randrange(3) == 0 else rnd.choice(ACTS), min(a, b), max(a, b), n)
def effect(): return (rnd.choice(ACTS), rnd.choice(ATS), (rnd.randrange(2), rnd.randrange(2)), rnd.randrange(2))
def make(m, own, proj, ans, extra=()): return [reserved()] + mode(m) + list(own) + list(proj) + list(ans) + list(extra)
n = 0
for _ in range(300000):
    own = [own_file(rnd.choice(["no","ask","hold"]), scope()) for _ in range(rnd.randrange(4))]
    proj = [p for p in (project(rnd.choice(["no","ask","hold"]), scope()) for _ in range(rnd.randrange(4))) if p]
    e0 = effect()
    ans = [answer(i, e0, scope() if rnd.randrange(2) == 0 else None) for i in range(rnd.randrange(3))]
    e = effect(); m = rnd.randrange(4)
    a = make(m, own, proj, ans); d = decide(a, e)
    if any(s[0] == "no" and covers(s[2], e) for s in a): assert d[0] == R                                   # 1
    if m == OPEN:                                                                                           # 2
        assert d[0] != A
        if d[0] == R: assert any(s[0] == "no" and s[1] == d[1] and covers(s[2], e) for s in a)
    lacks = [x for x in ACTS if rnd.randrange(3) == 0]                                                     # 3
    c = decide(make(m, own, proj, ans, attenuate(lacks)), e, True, rnd.randrange(2) == 0)
    assert c[0] <= d[0]
    if e[0] in lacks: assert c[0] == R
    assert d[0] <= decide(make(m, own, [], ans), e)[0]                                                     # 4
    for looser in range(m, 4): assert decide(make(looser, own, proj, ans), e)[0] >= d[0], (m, looser, e, a) # 6
    if d[0] == H: assert any(s[0] == "hold" and s[1] == d[1] and covers(s[2], e) for s in a)               # 7
    if d[0] == H and far(e[0], e[1]) == GUARDED:                                                           # 8
        assert d[1] == ("mode", OPEN) or (d[1][0] == "answer" and any(s[1] == d[1] and s[2][3] == ("call", e[3]) for s in a))
    if far(e[0], e[1]) == RESERVED: assert d[0] == R
    assert decide(a, e, False)[0] != A
    for i in range(len(a)):                                                                                # 5
        less = a[:i] + a[i+1:]
        if decide(less, e)[0] < d[0]: assert a[i][0] == "hold" and a[i][1][0] in ("own", "answer", "mode"), a[i]
    # a switch of mode keeps every answer's hold
    n += 1
print(n, "cases: every law held")
