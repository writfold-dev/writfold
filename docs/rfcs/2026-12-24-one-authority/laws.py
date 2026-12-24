# The same kernel as authority.rs, run over random cases (no C linker on this machine).
import random
ACTS = ["read","write","run","reach","fetch","send","commit","push","publish","deliver","gate","plan","spawn"]
# What a command with no sandbox can do and a sandbox prevents. Not here: fetch and send (the host's own acts),
# and the acts only the engine performs (kb, skill, spawn, mail, ask, report).
IMPLIED_ACTS = ["read","write","reach","commit","push","publish","deliver","gate","plan"]
# Never "reserved": a free command is the operator's own shell and git writes .git; reserved() speaks of
# Writfold's own writers. Were it implied, no command would ever run free.
IMPLIED_ATS = ["tree","beyond","guarded"]
ATS = ["tree","reserved","beyond","guarded"]
WITHIN, CHANGE, COMMIT, BEYOND, GUARDED, RESERVED = range(6)
CONFIRM, AUTO, FLOW, OPEN = range(4)
def far(act, at):
    if act == "read" and at in ("tree","reserved"): return WITHIN
    if act in ("write","run") and at == "reserved": return RESERVED
    if at == "guarded": return GUARDED
    if act in ("publish","push","reach","fetch","send","deliver"): return BEYOND
    if at == "beyond": return BEYOND
    if act == "commit": return COMMIT
    if act == "write": return CHANGE
    return WITHIN
# A scope: (act or None, lo, hi, name, call or None). `call` restricts it to one call.
def clip(s, most): a, lo, hi, n, c = s; return (a, lo, min(hi, most), n, c)
def own_file(word, s): return (word, ("own",), clip(s, BEYOND) if word == "hold" else s)
def project(word, s): return None if word == "hold" else (word, ("project",), s)
def reserved(): return ("no", ("reserved",), (None, RESERVED, RESERVED, ("any",), None))
def rule(rid, deny, call): return ("no" if deny else "ask", ("rule", rid), (None, WITHIN, RESERVED, ("any",), call))
def mode(m):
    hold = lambda hi: ("hold", ("mode", m), (None, WITHIN, hi, ("any",), None))
    # Confirm asks before every change: on the rungs Change and Commit, and before a write beyond the tree,
    # which a file's hold on folders would otherwise pass.
    asks = [("ask", ("mode", m), (None, CHANGE, COMMIT, ("any",), None)), ("ask", ("mode", m), ("write", BEYOND, BEYOND, ("any",), None))]
    return {CONFIRM: [hold(WITHIN)] + asks, AUTO: [hold(CHANGE)], FLOW: [hold(COMMIT)], OPEN: [hold(GUARDED)]}[m]
def answer(req, e, wide):
    # The operator's yes to a question about the effect e. It never covers another act or another rung.
    # wide None: this very call, and only what was asked (the effect's name and what lies under it).
    # wide n: for the session, the first n components of the name (0: any name); never for a Guarded effect.
    f = far(e[0], e[1])
    if wide is None: return ("hold", ("answer", req), (e[0], f, f, ("under", tuple(e[2])) if e[2] else ("any",), e[3]))
    if f > BEYOND: return None
    return ("hold", ("answer", req), (e[0], f, f, ("under", tuple(e[2][:wide])) if e[2][:wide] else ("any",), None))
def attenuate(lacks, askable, m):
    # A child's missing rights. One it may not ask for, and every one in open, is a No. Outside open, one it may
    # ask for is a question by its parent: a file's or a mode's hold does not pass it, an answer does. A free run
    # could do the act with no question, so a child that lacks an implied act has a No on the free run itself.
    out = []
    for a in lacks:
        if m != OPEN and a in askable:
            out.append(("ask", ("parent",), (a, WITHIN, RESERVED, ("any",), None)))
            if a in IMPLIED_ACTS: out.append(("no", ("parent",), ("run", GUARDED, GUARDED, ("any",), None)))
        else: out.append(("no", ("parent",), (a, WITHIN, RESERVED, ("any",), None)))
    return out
def under(p, n): return len(p) > 0 and tuple(n[:len(p)]) == tuple(p)
def covers(s, e):
    a, lo, hi, n, c = s; f = far(e[0], e[1])
    if a is not None and a != e[0]: return False
    if not (lo <= f <= hi): return False
    if c is not None and c != e[3]: return False
    if n[0] == "any": return True
    if n[0] == "under": return under(n[1], e[2])
    return not any(under(p, e[2]) for p in n[1])
def strength(s):
    w, by, _ = s
    if w == "no": return 4
    if w == "hold" and (by[0] == "answer" or by == ("mode", OPEN)): return 3
    if w == "ask": return 2
    return 1
def might(s, act, at, call):
    # Whether a scope could cover an effect of this act and place whose name is not known.
    a, lo, hi, n, c = s
    if a is not None and a != act: return False
    if not (lo <= far(act, at) <= hi): return False
    return c is None or c == call
def bars(said, call):
    # The first No that covers anything a free run of this call implies.
    for s in said:
        if s[0] == "no" and any(might(s[2], act, at, call) for act in IMPLIED_ACTS for at in IMPLIED_ATS): return s
    return None
def free(e): return e[0] == "run" and far(e[0], e[1]) == GUARDED
R, A, H = 0, 1, 2
def decide(said, e, present=True, may_ask=True):
    best = None
    for s in said:
        if covers(s[2], e) and (best is None or strength(s) > strength(best)): best = s
    word, by = (A, ("nobody",)) if best is None else ({"no": R, "ask": A, "hold": H}[best[0]], best[1])
    if word != R and free(e):
        # A No on anything a free run implies is a No on the free run: before any question, as any No.
        no = bars(said, e[3])
        if no is not None: return (R, no[1])
    if word == A and not may_ask: return (R, ("parent",))
    if word == A and not present: return (R, ("nooperator",))
    return (word, by)
def permit(said, must, would, present=True, may_ask=True):
    word, held, asks, refused, dropped = H, [], [], None, []
    for e in must:
        d = decide(said, e, present, may_ask)
        if d[0] == H: held.append((e, d[1]))
        elif d[0] == A: asks.append(e)
        elif refused is None: refused = (e, d[1])
        word = min(word, d[0])
    for e in would:
        d = decide(said, e, present, may_ask)
        if d[0] == H: held.append((e, d[1]))
        elif d[0] == R and (any(s[0] == "no" and covers(s[2], e) for s in said) or (free(e) and bars(said, e[3]))): dropped.append((e, d[1]))  # by a No, not for want of somebody to ask
    return word, held, asks, refused, dropped
rnd = random.Random(7)
def scope():
    a, b = rnd.randrange(6), rnd.randrange(6)
    n = [("any",), ("under", (rnd.randrange(2),)), ("but", ((rnd.randrange(2),),))][rnd.randrange(3)]
    return (None if rnd.randrange(3) == 0 else rnd.choice(ACTS), min(a, b), max(a, b), n, None if rnd.randrange(3) else rnd.randrange(2))
def effect(): return (rnd.choice(ACTS), rnd.choice(ATS), (rnd.randrange(2), rnd.randrange(2)), rnd.randrange(2))
def make(m, own, proj, ans, extra=()): return [reserved()] + mode(m) + list(own) + list(proj) + list(ans) + list(extra)
broken = set()
def law(name, ok):
    # Under a mutant the broken laws are collected; the kernel itself must break none.
    if not ok: broken.add(name)
def answered(a, e): return any(s[0] == "hold" and s[1][0] == "answer" and covers(s[2], e) for s in a)
def cases(count):
    for _ in range(count):
        own = [own_file(rnd.choice(["no","ask","hold"]), scope()) for _ in range(rnd.randrange(4))]
        proj = [p for p in (project(rnd.choice(["no","ask","hold"]), scope()) for _ in range(rnd.randrange(4))) if p]
        asked = [effect() for _ in range(rnd.randrange(3))]
        ans = [x for x in (answer(i, e0, rnd.choice([None, 0, 1, 2])) for i, e0 in enumerate(asked)) if x]
        rules = [rule(7, rnd.randrange(2) == 0, rnd.randrange(2))] if rnd.randrange(4) == 0 else []
        e = effect(); m = rnd.randrange(4)
        a = make(m, own, proj, ans, rules); d = decide(a, e); f = far(e[0], e[1])
        for i, e0 in enumerate(asked):
            once, kept = answer(i, e0, None), answer(i, e0, 1)
            law("answer_is_exact", covers(once[2], e0))
            for x in (once, kept):
                if x and covers(x[2], e): law("answer_is_exact", e[0] == e0[0] and f == far(e0[0], e0[1]))
            if covers(once[2], e): law("answer_is_exact", e[3] == e0[3] and tuple(e[2][:len(e0[2])]) == tuple(e0[2]))
            law("answer_is_exact", kept is None or far(e0[0], e0[1]) <= BEYOND)
        if any(s[0] == "no" and covers(s[2], e) for s in a): law("no_dominates", d[0] == R)
        if free(e) and d[0] != R: law("free_only_without_no", bars(a, e[3]) is None)
        if free(e) and m == OPEN and not any(s[0] == "no" and s[1] != ("reserved",) for s in a): law("reserved_never_contains", d == (H, ("mode", OPEN)))
        if m == OPEN:
            law("open_refuses_only_by_no", d[0] != A)
            if d[0] == R: law("open_refuses_only_by_no", any(s[0] == "no" and s[1] == d[1] and (covers(s[2], e) or (free(e) and bars([s], e[3]))) for s in a))
        # A child: what it lacks, what of that it may ask the operator for, and whether it may ask at all.
        lacks = [x for x in ACTS if rnd.randrange(3) == 0]
        askable = [x for x in ACTS if rnd.randrange(2) == 0]
        may = rnd.randrange(2) == 0
        kid = make(m, own, proj, ans, rules + attenuate(lacks, askable, m))
        c = decide(kid, e, True, may)
        law("attenuate_narrows", c[0] <= d[0])
        if e[0] in lacks and (e[0] not in askable or m == OPEN): law("lacking_is_denied", c[0] == R)
        if e[0] in lacks and c[0] == H: law("lent_only_by_answer", answered(a, e))
        quiet = not any(covers(s[2], e) and strength(s) >= 3 for s in a)   # no No and no answer about it
        if m != OPEN and e[0] in lacks and e[0] in askable and quiet and not free(e):
            law("lent_is_asked", decide(kid, e, True, True)[0] == A)
            law("lent_is_asked", decide(kid, e, True, False) == (R, ("parent",)) and decide(kid, e, False, True) == (R, ("nooperator",)))
        if free(e) and any(x in IMPLIED_ACTS for x in lacks): law("child_free_needs_all", c[0] == R)
        more = [x for x in ACTS if rnd.randrange(4) == 0]
        law("attenuate_trans", decide(kid + attenuate(more, askable, m), e, True, may)[0] <= c[0])
        # Open is the one mode that is stricter for a child: it asks nothing, so nothing is lent.
        for looser in range(m, 4):
            there = decide(make(looser, own, proj, ans, rules + attenuate(lacks, askable, looser)), e, True, may)
            law("only_open_is_stricter_for_a_child", there[0] >= c[0] or (looser == OPEN and e[0] in lacks and e[0] in askable and there == (R, ("parent",))))
        law("project_only_narrows", d[0] <= decide(make(m, own, [], ans, rules), e)[0])
        for looser in range(m, 4): law("mode_monotone", decide(make(looser, own, proj, ans, rules), e)[0] >= d[0])
        if d[0] == H: law("held_names_its_grant", any(s[0] == "hold" and s[1] == d[1] and covers(s[2], e) for s in a))
        if d[0] == H and f == GUARDED:
            law("guarded_needs_answer_or_open", d[1] == ("mode", OPEN) or (d[1][0] == "answer" and any(s[1] == d[1] and s[2][4] == e[3] and s[2][0] == e[0] and s[2][1] == s[2][2] == GUARDED and covers(s[2], e) for s in a)))
        if f == RESERVED: law("reserved_always_denied", d[0] == R)
        law("no_operator_never_asks", decide(a, e, False)[0] != A)
        for i in range(len(a)):
            less = a[:i] + a[i+1:]
            if decide(less, e)[0] < d[0]: law("only_operator_widens", a[i][0] == "hold" and a[i][1][0] in ("own", "answer", "mode"))
        if any(s[0] == "no" and s[1][0] == "rule" and s[2][4] == e[3] for s in a): law("rule_deny_stays", d[0] == R)
        # Confirm asks before every change, whatever a file holds: only an answer passes one.
        if m == CONFIRM and d[0] == H and (CHANGE <= f <= COMMIT or (e[0] == "write" and f == BEYOND)): law("confirm_asks_before_a_change", d[1][0] == "answer")
        w = effect(); p = permit(a, [e], [w]); q = permit(a, [e], [])
        law("would_never_asks", (p[0], p[2], p[3]) == (q[0], q[2], q[3]) and p[0] == d[0])
n = 300000
cases(n)
assert not broken, broken
# The bridge to today's approval::standing, for every mode, five classes and every word a file can say.
def standing(m, c, declared):
    if declared == "off": return R
    if m == OPEN: return H
    if declared == "ask": return A
    if declared == "held":
        if c == GUARDED: return A
        if c in (CHANGE, COMMIT) and m == CONFIRM: return A
        return H
    if c == WITHIN: return H
    if c == CHANGE and m in (AUTO, FLOW): return H
    if c == COMMIT and m == FLOW: return H
    return A
def bridges():
    for m in range(4):
        for act, at in [("read","tree"), ("write","tree"), ("commit","tree"), ("reach","beyond"), ("read","beyond"), ("run","guarded")]:
            for declared in [None, "held", "ask", "off"]:
                own = [own_file({"held": "hold", "ask": "ask", "off": "no"}[declared], (act, WITHIN, RESERVED, ("any",), None))] if declared else []
                law("decide_is_standing", decide(make(m, own, [], []), (act, at, (1,), 1))[0] == standing(m, far(act, at), declared))
        # A write beyond the tree is a reach and a change: the file's word about the folder, and what the mode
        # says of a change nobody spoke of. So confirm asks about it where a file holds folders, as before.
        for declared in [None, "held", "ask", "off"]:
            own = [own_file({"held": "hold", "ask": "ask", "off": "no"}[declared], ("write", BEYOND, BEYOND, ("any",), None))] if declared else []
            both = min(standing(m, BEYOND, declared), standing(m, CHANGE, None))
            law("write_beyond_is_reach_and_change", decide(make(m, own, [], []), ("write", "beyond", (1,), 1))[0] == both)
bridges()
assert not broken, broken
# The cases of the golden table that showed the gap: a file turns the network off.
off = own_file("no", ("reach", WITHIN, RESERVED, ("any",), None))
plain, freely = ("run", "tree", (5, 6), 2), ("run", "guarded", (5, 6), 2)
for m in range(4):
    a = make(m, [off], [], [])
    assert decide(a, plain) == (H, ("mode", m)), "the command itself is held, in the sandbox"
    assert decide(a, freely) == (R, ("own",)), "and never free: refused when the call says outside, dropped when it does not"
    assert decide(make(m, [], [], []), freely)[0] == (H if m == OPEN else A)
# A project's web list is about the web tool: it does not contain a command.
web_list = project("no", ("fetch", BEYOND, BEYOND, ("but", ((8,),)), None))
assert decide(make(OPEN, [], [web_list], []), freely) == (H, ("mode", OPEN))
assert decide(make(OPEN, [], [web_list], []), ("fetch", "beyond", (7,), 1)) == (R, ("project",))
# reserved() alone contains nothing; a child without write is never free.
assert decide(make(OPEN, [], [], [], attenuate(["write"], [], OPEN)), freely) == (R, ("parent",))
assert decide(make(OPEN, [], [], [], attenuate(["spawn"], [], OPEN)), freely) == (H, ("mode", OPEN))
# The permit: in open a plain command under the off runs in the sandbox, and the permit names who said no.
p = permit(make(OPEN, [off], [], []), [plain], [freely])
assert (p[0], len(p[1]), p[4]) == (H, 1, [(freely, ("own",))])
p = permit(make(OPEN, [], [], []), [plain], [freely]); assert (len(p[1]), p[4]) == (2, [])
p = permit(make(FLOW, [], [], []), [plain], [freely]); assert (p[0], len(p[1]), p[2], p[4]) == (H, 1, [], [])
# A child on another provider: the project's content goes to a company. provider::goes as statements.
def goes(to, session, allowed, operator): return H if to == session or to in allowed else (A if operator else R)
for m in (CONFIRM, AUTO, FLOW):
    for allowed in ([], [3], [3, 4]):
        for to in (3, 4, 5):
            for operator in (True, False):
                holds = [own_file("hold", ("send", BEYOND, BEYOND, ("under", (p,)), None)) for p in allowed]
                assert decide(make(m, holds, [], []), ("send", "beyond", (to,), 1), operator)[0] == goes(to, 9, allowed, operator)
assert decide(make(OPEN, [], [], []), ("send", "beyond", (5,), 1)) == (H, ("mode", OPEN))
assert decide(make(OPEN, [], [project("no", ("send", BEYOND, BEYOND, ("any",), None))], []), ("send", "beyond", (5,), 1)) == (R, ("project",))
assert decide(make(OPEN, [], [project("no", ("send", BEYOND, BEYOND, ("any",), None))], []), freely) == (H, ("mode", OPEN)), "a no to a provider contains no command"
# An answer is for what was asked and nothing else of that call.
fetch_o, fetch_p = ("fetch", "beyond", (7,), 4), ("fetch", "beyond", (8,), 4)
yes = answer(1, fetch_o, None); flow = make(FLOW, [], [], [yes])
assert decide(flow, fetch_o) == (H, ("answer", 1))
assert decide(flow, fetch_p)[0] == A, "a redirect to another origin in the same call is not covered"
assert decide(flow, ("fetch", "guarded", (7,), 4))[0] == A, "nor the same origin at a guarded address"
assert decide(flow, ("run", "guarded", (5, 6), 4))[0] == A, "nor a free run of the same call"
assert decide(flow, ("fetch", "beyond", (7,), 5))[0] == A, "nor the same origin in the next call"
kept = answer(2, ("read", "beyond", (1, 2, 3), 4), 2); flow = make(FLOW, [], [], [kept])
assert decide(flow, ("read", "beyond", (1, 2, 9), 6)) == (H, ("answer", 2)) and decide(flow, ("read", "guarded", (1, 2, 9), 6))[0] == A
assert decide(flow, ("write", "beyond", (1, 2, 9), 6))[0] == A, "a folder to read is never a folder to write"
assert answer(3, ("run", "guarded", (5, 6), 4), 1) is None, "no session answer for a guarded effect"
# A child that was not given the network. Its parent lets it ask: outside open the operator is asked, and the
# yes is for that call. In open nothing is asked and it does without. A no of a file still refuses.
curl, later = ("reach", "beyond", (5, 6), 2), ("reach", "beyond", (5, 6), 3)
held = own_file("hold", ("reach", BEYOND, BEYOND, ("any",), None))
for m in (CONFIRM, AUTO, FLOW):
    kid = lambda said, ans=(): make(m, said, [], ans, attenuate(["reach"], ["reach"], m))
    assert decide(kid([held]), curl) == (A, ("parent",)), "a file's hold does not give a child what its parent kept"
    assert decide(kid([held]), curl, True, False) == (R, ("parent",)) and decide(kid([held]), curl, False) == (R, ("nooperator",))
    yes = answer(9, curl, None)
    assert decide(kid([held], [yes]), curl) == (H, ("answer", 9)) and decide(kid([held], [yes]), later)[0] == A, "the yes is for that call"
    assert decide(kid([off], [yes]), curl) == (R, ("own",)), "a file's no beats the yes"
    assert decide(kid([held], [yes, answer(8, freely, None)]), freely) == (R, ("parent",)), "and no yes gives it a free run"
    assert decide(make(m, [held], [], [], attenuate(["reach"], [], m)), curl) == (R, ("parent",)), "one it may not ask for stays a no"
    p = permit(kid([held], [yes]), [plain, curl], [freely]); assert (p[0], len(p[1]), p[4]) == (H, 2, [(freely, ("parent",))])
assert decide(make(OPEN, [held], [], [], attenuate(["reach"], ["reach"], OPEN)), curl) == (R, ("parent",)), "open asks nothing and lends nothing"
assert decide(make(OPEN, [held], [], [answer(9, curl, None)], attenuate(["reach"], ["reach"], OPEN)), curl) == (R, ("parent",))
# Confirm asks before a write beyond the tree though the file holds folders; auto does not.
folder = ("write", "beyond", (1, 2), 4); folders = own_file("hold", ("write", BEYOND, BEYOND, ("any",), None))
assert decide(make(CONFIRM, [folders], [], []), folder) == (A, ("mode", CONFIRM)) and decide(make(AUTO, [folders], [], []), folder) == (H, ("own",))
reads = own_file("hold", ("read", BEYOND, BEYOND, ("any",), None))
assert decide(make(CONFIRM, [reads], [], []), ("read", "beyond", (1, 2), 4)) == (H, ("own",)), "a folder to read is no change"
# Mutants: each wrong kernel breaks the laws named for it, and no other.
real_attenuate, real_mode = attenuate, mode
def lack(a): return ("no", ("parent",), (a, WITHIN, RESERVED, ("any",), None))
unfree = ("no", ("parent",), ("run", GUARDED, GUARDED, ("any",), None))
def lends_in_open(lacks, askable, m): return real_attenuate(lacks, askable, AUTO)
def lends_any_act(lacks, askable, m): return real_attenuate(lacks, lacks, m)
def lend_unbarred(lacks, askable, m): return [s for s in real_attenuate(lacks, askable, m) if s != unfree]
def lend_unsaid(lacks, askable, m): return [s for s in real_attenuate(lacks, askable, m) if s[0] != "ask"]
def lend_never_asks(lacks, askable, m): return [lack(a) for a in lacks]
def lend_holds(lacks, askable, m): return [("hold", s[1], s[2]) if s[0] == "ask" else s for s in real_attenuate(lacks, askable, m)]
def confirm_skips_beyond(m): return [s for s in real_mode(m) if s[2][0] != "write"]
def confirm_asks_all_beyond(m): return [(s[0], s[1], (None,) + s[2][1:]) if s[2][0] == "write" else s for s in real_mode(m)]
MUTANTS = [
    ("lend-in-open", lends_in_open, None, ["lacking_is_denied", "lent_only_by_answer"]),
    ("lend-any-act", lends_any_act, None, ["lacking_is_denied", "only_open_is_stricter_for_a_child"]),
    ("lend-unbarred", lend_unbarred, None, ["child_free_needs_all", "only_open_is_stricter_for_a_child"]),
    ("lend-unsaid", lend_unsaid, None, ["lent_is_asked", "lent_only_by_answer"]),
    ("lend-never-asks", lend_never_asks, None, ["lent_is_asked"]),
    ("lend-holds", lend_holds, None, ["attenuate_narrows", "attenuate_trans", "lent_is_asked", "lent_only_by_answer"]),
    ("confirm-skips-beyond", None, confirm_skips_beyond, ["confirm_asks_before_a_change", "write_beyond_is_reach_and_change"]),
    ("confirm-asks-all-beyond", None, confirm_asks_all_beyond, ["decide_is_standing"]),
]
for name, att, md, expected in MUTANTS:
    attenuate, mode = att or real_attenuate, md or real_mode
    broken.clear(); cases(60000); bridges()
    assert sorted(broken) == expected, (name, sorted(broken))
    print("mutant", name, "breaks", ", ".join(expected))
attenuate, mode = real_attenuate, real_mode
print(n, "cases: every law held")
