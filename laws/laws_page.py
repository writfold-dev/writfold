#!/usr/bin/env python3
"""docs/writfold/laws.md: the laws of the calculus, generated (#206).

One page a reviewer reads to see every law, its Lean statement, the
kernels shown to implement it and what would catch a broken definition,
with the coverage of the translation. Generated from proofs/Calculus,
laws/laws.toml and laws/core_mutants.py; the quality gate refuses a page
that differs from a fresh one, a calculus file with no section here, and a
calculus theorem without a doc comment (the proofs gate's image holds no docs/, so it runs
law_coverage.py only).

It also writes the "Laws" table of docs/guide/assurance.md, between the
`<!-- laws:begin -->` and `<!-- laws:end -->` markers, from the same data
and the coverage line law_coverage.py prints in the gates (#213).

    python3 laws/laws_page.py           check the committed page and table
    python3 laws/laws_page.py --write   regenerate both
"""
from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROOFS = HERE.parent / "proofs"
PAGE = HERE.parent / "docs" / "writfold" / "laws.md"
ENTITIES = HERE.parent / "docs" / "writfold" / "entities.md"
GUIDE = HERE.parent / "docs" / "guide" / "assurance.md"
BEGIN, END = "<!-- laws:begin -->", "<!-- laws:end -->"
WIRING_BEGIN, WIRING_END = "<!-- wiring:begin -->", "<!-- wiring:end -->"
NAMESPACE = re.compile(r"^namespace\s+(?P<name>\S+)")

SECTIONS = {
    "Word.lean": "Words, decisions and admission",
    "Account.lean": "The accounted universe (law U)",
    "Evidence.lean": "Evidence: classes, policy, one record decides",
    "Union.lean": "Folds over the union of several machines' records (#1818)",
    "PlanPart.lean": "Plan parts: a pin missing a covered splice is never whole or complete (#1812)",
    "Author.lean": "Who said it: the author of a statement (law W, #1717)",
    "Receipt.lean": "Receipt validity: the clock of the individual filing",
    "Site.lean": "Sites and postures (law S)",
    "Scope.lean": "Gate subject scope: run records are never a gate's subject",
    "Read.lean": "Direct read: contract and exact range (laws R and U)",
    "Turn.lean": "One agent's turn: dispatch needs a pass, release needs a record, a bounded stop (law S)",
    "Compact.lean": "Where a conversation may be cut: between turns, results with their calls, never when the owed rows do not fit",
    "Session.lean": "Whether a session opens from its journal: never one another process holds or a damaged one, and a cut last line is said",
    "Instructions.lean": "Which instruction files a session loads: whole or not at all, the nearest first, nothing another user can write",
    "Budget.lean": "Budgets for children: narrowed fuel, reserved and refunded once, shared between the spawns of one response, bounded depth and fan-out",
    "Batch.lean": "Several calls in one model step: each judged alone, released in call order, a bounded step",
    "SitePolicy.lean": "Core's policy at the harness's sites: closed and pinned, escalation never passes, a prerequisite satisfied once, a flow only adds (law S)",
    "Checkpoint.lean": "checkpoint.fresh: no effect after the last checkpoint; doubt never passes (law 3.5)",
    "KindScope.lean": "A rule's kinds key: one rule file for every host; a host that cannot say keeps the rule (law 3.5)",
    "Splice.lean": "One exact edit: a unique occurrence names every removed byte, nothing else moves, a held view must be current, a lost view or missing digest refuses, and no view is as current (#1584)",
    "Change.lean": "Multi-file change admission, recovery report, and observed view renewal (#1736, #1740): whole-file writes need a whole view, moves name two distinct cells (target first), unknown never admits, startup recovery writes nothing, and observed command digests renew named views only",
    "ClosedDone.lean": "Closed when done: a finished plan on a run that is still open is asked to close",
    "Census.lean": "Census: the marks a session left imply others, and an implied mark nobody left is a hole",
    "After.lean": "A file a shell call wrote where a write rule applies: reported after the call when no judged write covers it, never refused, and clean only from two states that were taken",
    "StopActor.lean": "Stop by actor: a stop rule judges the main agent's stop unless it names actors, and each actor spends its own blocks",
    "Flow.lean": "Flow: a flow row compiles to a rule that copies its scope and requirements, only refuses, and names no actor",
    "StopScope.lean": "Stop scope: a stop rule with scope keys is judged only when the stopping actor's subtree made a call they take; a doubt keeps the rule",
    "Crawl.lean": "Crawl: reuse by the citation rule, create-new writes, a reused copy keeps its time, robots, redirects and the size cap, exit 0 only when whole",
    "Load.lean": "Load: a skill load counts by the bytes it declares now, by this actor, since the cut, and by nothing else",
    "LeftMember.lean": "A member nobody read: undecided under a closed posture where rules name commands, a refusal kept, reading through only narrows",
    "Attempt.lean": "Attempt: a filing named only at exactly one new receipt, an attempt closed by the operator, continuation blocked by an open attempt or a gap",
    "AuditEnd.lean": "Audit end: an audit rule enforces after the day it names, and on a day nobody can tell; a bound only narrows",
    "Fleet.lean": "Fleet: one writer to a tree, fresh trees, a child's commit adopted once onto an unmoved base",
    "Grants.lean": "Grants: a subagent never holds what its parent lacks",
    "Model.lean": "Which model a child runs on: the most specific name the operator's list allows; a project only narrows; a refusal names the set",
    "Provider.lean": "Several providers: a credential goes to its own origins only, and the name shown is read back as what it was made from",
    "Absent.lean": "A sitting with no operator: it goes on only with a session no sitting of which ran at a terminal, no program's yes is ever kept, a question is handed on or left unanswered, an inbox line is taken only when own, inside, unseen and fit (#1081), and an absent wait is unset or 1..=3,600 s (#1084)",
    "Relay.lean": "Passing an approval answer on from outside a session's terminal (#1084): refusals are always taken, `session` is refused with no operator and through `approvals`, `approvals` takes once/refuse, and `through the calling program` (recording the path, not a person) is closed to listed `change`, `network` or `web`",
    "Mail.lean": "Mail: an address names one live agent, the two-step box delivers or returns each accepted message once in order, and closing drains both held and waiting",
    "Names.lean": "Agent address slugs and unique suffix assignment: slugs forbid separators and nextSuffix preserves session-wide uniqueness",
    "Wait.lean": "Waiting on a set of owned handles, stopping an owned handle, and continuing a resting child only after its last result was told (#1839)",
    "Task.lean": "A command left running: it reaches no more than its run, takes one end, is told once and wakes the model within a bound",
    "Run.lean": "One supervised command: attribution of observed changes",
    "Approval.lean": "What proceeds, what asks, what an operator's answer can do: a mode only adds questions, a rule's deny stays, an owed step allowed once stays owed",
    "Mode.lean": "Which mode a session may be in, and who may change it",
    "Work.lean": "Work folders: only the operator makes one, never of the home folder, a sign-in place or a tool root, and it covers only what lies in it",
    "Kept.lean": "Kept folders: stored only by the operator, active only in their tree, never a sign-in, home, tree holder or tool root, covering exactly what a session answer covers (#1314)",
    "Asked.lean": "The operator queue: an answer takes only the request in front, a raise never displaces the front, answers come in queue order, a request is taken once, an agent's end withdraws only its own",
    "Stopped.lean": "A call stopped while it ran: bound read-only, it is never uncertain about the tree",
    "ToolRoot.lean": "A folder under home shown to commands: bound only after the operator's yes for that folder, a refused one never, and never home, the work tree's holder or a sign-in",
    "Retry.lean": "Retrying a failed model request: only before the response, three attempts, only where the provider did not start the work",
    "Cover.lean": "What a read's result may claim: a gap stays a gap, a range is never the whole file",
    "Authority.lean": "One authority: everything said about a session is one list and one decision: a no beats all, open refuses only by a no, a project and a child only take away",
    "Web.lean": "What a web fetch may do: the operator's list met with the project's only narrows",
    "Report.lean": "When a report about the tool may be posted: never under off, never a fault that is not Writfold's or a text with a deny-list hit, once, and only on an answer where the standing asks",
    "Commit.lean": "What a commit made by the host may do: only with both grants, only paths of the work tree, only a new branch, and only held or answered for that very commit; it says nothing of a push",
    "Referent.lean": "Referents and the asset boundary (laws R and A)",
    "Knowledge.lean": "Knowledge: knowing more only refines",
    "Entity.lean": "The sorts: what Writfold's records are",
    "Life.lean": "Transitions (law T): lifecycles and manners",
    "Invariant.lean": "Invariants of a lifecycle (law T): a team declares them, a search over Along decides them",
    "Vocabulary.lean": "Vocabulary (law V): what a team declares",
    "Gated.lean": "Gated edges and gates on a KB record (law T over law L; law L over a record)",
    "Adopted.lean": "An adopted premise (law T, law R): a statement beside a completion, never in its place",
    "Counted.lean": "Counted relations (law V over a count)",
    "Cited.lean": "A cited declaration (law R, law U)",
    "Query.lean": "A query in the vocabulary's words (law U, law V, law T)",
    "Kinds.lean": "Vocabulary over a chain and a typed value (law V)",
    "Namespaces.lean": "Namespaces (law R): short and qualified names",
    "Ontology.lean": "A whole vocabulary: when it is well formed, and a checker",
    "Instance.lean": "A record against a vocabulary: places, fit and what WF buys",
    "Where.lean": "What a `--where` atom reads of a record: the readers agree",
    "Hiding.lean": "Hiding declarations never flips a judgment: faults, fits and query atoms under partial reads",
    "History.lean": "Links from history (law U): a derived edge is beside the records; \"none\" needs the whole walk",
    "Inputs.lean": "A gate's declared inputs (law I over law U): membership and bytes are what the definition means",
    "Call.lean": "A refusal accounts for its call (law S at a call, with law U): the member that decided it, the members refused with it, the members nobody judged",
    "Extent.lean": "What a remembered event covered of its subject (law U at an event): a read's extent, reads in order, a cut shell line",
    "Listing.lean": "The account of a listing (law U over law R): every listed member is owed until covered",
    "RuleScope.lean": "A rule's scope, told or doubted (law S with law U): the words of a command; a word that did not read keeps the rule",
    "Received.lean": "Law P at the receiver (with law U): the origins of a verdict's inputs; a candidate input refuses, a given one is never received",
    "Defaults.lean": "Defaults in view (law U over the places a default can be closed): an open place is left over; \"none open\" needs every file read",
    "PlanFresh.lean": "The plan's standing at a guard (law U over the run's done steps): a stale step is a witness; a step that did not read is left over",
    "Exits.lean": "Adjacent recorded loop exits: receipt reuse and equality in each named dimension",
    "Reroute.lean": "Revising a plan: one exact parent and no winner on a fork",
    "ExitHistory.lean": "Recorded loop exits: sibling positions, unambiguous histories and complete comparisons",
    "ExitCapture.lean": "A mechanical exit at judgment: declared repository and selected receipt",
    "ExitInputs.lean": "Recorded exit premises: one receipt row per key, in declaration order",
    "ExitBinding.lean": "Recorded exits: one requested boundary and its own pinned receipt (laws R and P)",
    "Drift.lean": "Currency of a decision’s citations (law U): a cut or an inconclusive check leaves a remainder",
    "Conflict.lean": "Declared decision disputes: applicability, provenance and delivery of every warning (law U)",
    "AssetFields.lean": "Extra asset keys (laws R, U and V): permission to merge, not to write",
    "Route.lean": "Plan revision: a permutation within root instances, with fixed history",
    "Goal.lean": "A goal holds the session: one allowance, counted claims, fresh receipt to reach, never idle while open",
    "GoalPlan.lean": "A goal over the run's plan: offer, verdict via policy::summary, bare-step approval, claims, told place, and gate checks (#1651)",
    "PlanSet.lean": "Plan set: a run has a plan only by a readable project template splice whose snapshot matches (#1722)",
    "Which.lean": "Which KB: first KB in order wins, named non-KB or unreadable refuses, only last unnamed absent candidate may be created (#1694)",
    "GateAbout.lean": "Gate about: a receipt counts only for its subject, files are state, and an unnamed reader needs every non-withdrawn subject met (#1214)",
    "Rule.lean": "Rules over records (law Q): three-valued relational logic with closure, reachability, hoisting, witnesses, cost and the file reader (#1758)",
    "Records.lean": "Path identity and canonical relationship file names: round-trip, uniqueness, case-folded distinctness, lowest-path holder, and case defects (#1757)",
    "KindGraph.lean": "Multi-parent kind graphs, field meet, single lifecycle, built-in kind extension narrowing, abstract kind fit, and relation acyclicity (#1814, #1763, #1756, #1755)",
    "Term.lean": "The harness calculus: terms, the driver, cells, compare-and-swap, rules, knowledge, tools, and runs beside others (#1735)",
    "Picture.lean": "Pictures as content: carry, admit, failure blame, resume, shedding, and token weight (#1576)",
    "FollowedFlow.lean": "Followed flows: ways into a flow, flow: none, monotonic tightening, derived pipeline marks, similar-places verification, and guideline applies_to coverage (#1883, #1884, #1885)",
    "SealedGate.lean": "Sealed gates: check integrity voiding modified passes, honest local caught-share weak-gate floor, retry disclosure, and held-out verdict hiding (#1889)",
    "Provenance.lean": "Line provenance join (`kb why PATH:LINE`): hunk bounds, rewritten-history attribution, stale-index dominance, and unrecorded-never-claims-person (#1405)",
    "Saw.lean": "Passing-command witness (`saw:shell.ok:<words>`): zero exit required, legacy unrecorded exit refused, and implication into `saw:shell:` (#1635)",
    "Update.lean": "Harness background self-update: strict release ordering, dev-channel gating, writable/unmanaged apply gate, and check cooldown (#1381)",
    "Withhold.lean": "Withholding refused text: 400/413/422 refusal filter, unaccepted results/attachments/notes only, single automatic retry, and withheld reads never witnessing (#1598)",
    "Verdict.lean": "Verdict stamp re-check before performer start: read-cell identity comparison, start-only-while-unchanged, rejudge on movement, and operator approval validity (#1741)",
    "OnPool.lean": "Agents and messages on the pool: rely-guarantee, tree narrowing, frame, locality, licensed births, fuel cell conservation, lifted independent swap, and one-way tell verdicts (#1842)",
    "FlowCalculus.lean": "Calculus of flows: three-valued semantics over world and trace, stratification, durable standing, KB loop anti-self-justification, four bridges, and three out-of-reach flows (#1887)",
}

# Files of `proofs/Calculus` that state no law: test cases that `decide` runs
# (#302), held to the Rust by `laws/wf_cases.py`, not claimed.
NOT_LAWS = {"OntologyCases.lean"}

# Calculus files whose laws hold of a kernel-linked driver (`writfold agent`,
# which links `writfold-core`'s native kernels and owes the performer frame,
# compare-and-swap per store, journal soundness `sound`, and `nothing_beyond`),
# rather than of Core's hook decision alone (#1749).
DRIVER_FILES = {
    "Read.lean",
    "Turn.lean",
    "Compact.lean",
    "Session.lean",
    "Instructions.lean",
    "Budget.lean",
    "Batch.lean",
    "Splice.lean",
    "Change.lean",
    "Fleet.lean",
    "Grants.lean",
    "Model.lean",
    "Provider.lean",
    "Absent.lean",
    "Relay.lean",
    "Mail.lean",
    "Names.lean",
    "Wait.lean",
    "Task.lean",
    "Run.lean",
    "Approval.lean",
    "Mode.lean",
    "Work.lean",
    "Kept.lean",
    "Asked.lean",
    "Stopped.lean",
    "ToolRoot.lean",
    "Retry.lean",
    "Cover.lean",
    "Authority.lean",
    "Web.lean",
    "Report.lean",
    "Commit.lean",
    "Goal.lean",
    "GoalPlan.lean",
    "Term.lean",
    "Picture.lean",
    "Update.lean",
    "Withhold.lean",
    "Verdict.lean",
    "OnPool.lean",
}


def laws(path: Path) -> tuple[list[tuple[str, str, str]], list[str]]:
    """(name, doc, statement) of each theorem in a calculus file, and the
    names of theorems with no doc comment."""
    out, undocumented = [], []
    stack: list[str] = []
    lines = path.read_text().splitlines()
    for index, line in enumerate(lines):
        if match := NAMESPACE.match(line):
            stack.append(match.group("name"))
        elif line.startswith("end ") and stack and line[4:].strip() == stack[-1]:
            stack.pop()
        elif line.startswith("theorem "):
            name = ".".join([*stack, line.split()[1]])
            doc = doc_before(lines, index)
            if doc is None:
                undocumented.append(name)
                continue
            text = " ".join(l.strip() for l in lines[index:index + 12])
            statement = text[len("theorem "):text.find(":=")].strip()
            out.append((name, doc, " ".join(statement.split())))
    return out, undocumented


def doc_before(lines: list[str], index: int) -> str | None:
    end = index - 1
    if end < 0 or not lines[end].rstrip().endswith("-/"):
        return None
    start = end
    while start >= 0 and "/--" not in lines[start]:
        start -= 1
    if start < 0:
        return None
    text = " ".join(l.strip() for l in lines[start:end + 1])
    return " ".join(text.replace("/--", "").replace("-/", "").split())


def kernels_of(links: list[dict], law: str) -> tuple[list[str], list[tuple[str, int]]]:
    """The kernels a law is cited for: those that run, and those that no
    program calls yet, each with its issue (#1692)."""
    cited = [l for l in links if law in l.get("laws", [])]
    # In the order the page always had: by the name as it is printed.
    printed = lambda function: f"`{function}`"
    return (sorted((l["function"] for l in cited if l.get("runs", True)), key=printed),
            sorted(((l["function"], l["issue"]) for l in cited if not l.get("runs", True)),
                   key=lambda pair: printed(pair[0])))


def not_run(links: list[dict]) -> list[tuple[str, int, list[str], list[str]]]:
    """Each kernel that no program calls yet: its issue, the laws that only
    such kernels carry, and its laws that a running kernel carries too."""
    held = {law for l in links if l.get("runs", True) for law in l.get("laws", [])}
    return [(l["function"], l["issue"],
             [law for law in l.get("laws", []) if law not in held],
             [law for law in l.get("laws", []) if law in held])
            for l in sorted(links, key=lambda l: l["function"]) if not l.get("runs", True)]


def page() -> tuple[str, list[str]]:
    sys.path.insert(0, str(HERE))
    import law_coverage  # noqa: E402 (the same directory)
    import core_mutants  # noqa: E402 (the same directory)
    register = tomllib.loads((HERE / "laws.toml").read_text())
    links = register.get("link", [])
    law_outs = {row["law"]: row for row in register.get("law_out", []) if "law" in row}
    breakers: dict[str, list[str]] = {}
    for m in core_mutants.CORE_MUTANTS:
        for name in m.fails:
            breakers.setdefault(name, []).append(m.name)
    errors, coverage = law_coverage.check(PROOFS)
    unrun = not_run(links)
    unrun_line = (f"NOT_RUN kernels={len(unrun)} "
                  f"laws_only_of_them={len({law for _, _, only, _ in unrun for law in only})}")
    out = [
        "# The laws of the calculus",
        "",
        "Generated by `laws/laws_page.py` from `proofs/Calculus/`, `laws/laws.toml`,",
        "and `laws/core_mutants.py`; do not edit by hand. The quality",
        "gate refuses this page when it differs from a fresh one.",
        "",
        "Each law is a theorem in plain Lean ([RFC](../rfcs/2026-11-27-calculus-in-lean.md)),",
        "independent of the Rust. A kernel is *linked* when a theorem shows the shipped",
        "Rust, through its Aeneas translation, implements the operation a law is about;",
        "every law of that operation then holds of the kernel. A law is *caught* by the",
        "core mutants that break it, or *derived* from the laws it follows from.",
        "",
        "A linked kernel is not always a kernel that runs. One that no program calls yet",
        "is shown as *proved, not yet run*: the proof is about a function that is not",
        "executed, and a law that only such kernels carry says nothing yet of the code",
        "that runs in their place. [They are listed below](#proved-not-yet-run).",
        "",
        "**Rule** (AGENTS.md): new or changed decision logic states the law it obeys in",
        "`proofs/Calculus` with a doc comment, links its kernel in `laws/laws.toml`, and",
        "regenerates this page in the same commit.",
        "",
        "## Coverage",
        "",
        f"`{coverage}`",
        "",
        "*judged*: translated functions linked to a law; *declared_out*: functions the",
        "calculus is not about, with a reason; *remainder*: functions in neither, which",
        "both gates refuse (#213).",
        "",
        f"`{unrun_line}`",
        "",
        "*kernels*: linked functions that no program calls yet; *laws_only_of_them*: laws",
        "that no kernel that runs carries.",
        "",
    ]
    problems = list(errors)
    problems += [f"Calculus/{p.name}: no section in laws_page.SECTIONS"
                 for p in sorted((PROOFS / "Calculus").glob("*.lean"))
                 if p.name not in SECTIONS and p.name not in NOT_LAWS]
    sys.path.insert(0, str(HERE))
    import wiring as wiring_mod
    _, wiring_info = wiring_mod.check_wiring(HERE.parent)
    witnessed_short = {k.removeprefix("writfold_core.") for k in wiring_info["witnessed"]}
    external_short = {k.removeprefix("writfold_core.") for k in wiring_info["external_map"]}
    rows: list[str] = []
    for file, title in SECTIONS.items():
        found, undocumented = laws(PROOFS / "Calculus" / file)
        problems += [f"{name}: a calculus theorem without a doc comment" for name in undocumented]
        out += [f"## {title}", "", f"From `proofs/Calculus/{file}`.", ""]
        for name, doc, statement in found:
            running, waiting = kernels_of(links, name)
            implemented = [f"`{f}`" for f in running]
            cells = implemented + [f"`{f}` (not yet run)" for f, _ in waiting]
            caught = breakers.get(name)
            derived = core_mutants.DERIVED.get(name)
            ext_k = [f for f in running if f in external_short]
            wit_k = [f for f in ext_k if f in witnessed_short]
            if not ext_k:
                wired = "—"
            elif len(wit_k) == len(ext_k):
                wired = "witnessed"
            elif wit_k:
                wired = f"witnessed ({len(wit_k)}/{len(ext_k)})"
            else:
                wired = "unwitnessed"
            driver_scope = "kernel-linked driver" if file in DRIVER_FILES else "Core"
            out += [f"### `{name}`", "", doc, "", "```lean", statement, "```", ""]
            anchor = name.lower().replace(".", "")
            first = doc.split(". ")[0].rstrip(".")
            rows.append(f"| [`{name}`](../writfold/laws.md#{anchor}) | {first} | "
                        f"{driver_scope} | "
                        f"{', '.join(cells) or '—'} | "
                        f"{', '.join(f'`{m}`' for m in caught) if caught else (derived and 'derived') or '—'} | "
                        f"{wired} |")
            if implemented:
                out.append(f"- Implemented by: {', '.join(implemented)}")
            if waiting:
                issues = ", ".join(f"#{n}" for n in sorted({n for _, n in waiting}))
                out.append(f"- Proved, not yet run ({issues}): {', '.join(f'`{f}`' for f, _ in waiting)}")
            if name in law_outs:
                row = law_outs[name]
                out.append(f"- Not linked yet: {row['why']} — {row['promises']}")
            if caught:
                out.append(f"- Caught by: {', '.join(f'`{m}`' for m in caught)}")
            elif derived:
                out.append(f"- Derived: {derived}")
            out.append("")
    out += ["## Proved, not yet run", "",
            "Linked kernels that no library and no binary of the workspace calls outside test",
            "code. Each is decided in its issue: a program calls it, its laws are stated of the",
            "kernel that runs, or it goes.", "",
            "| Function | Issue | Laws only such kernels carry | Laws a running kernel carries too |",
            "|---|---|---|---|"]
    cell = lambda laws: ", ".join(f"`{law}`" for law in laws) or "—"
    for function, issue, only, also in unrun:
        out.append(f"| `{function}` | #{issue} | {cell(only)} | {cell(also)} |")
    out += ["", "## Links", "", "| Function | Implements | Theorem |", "|---|---|---|"]
    for l in sorted(links, key=lambda l: l["function"]):
        out.append(f"| `{l['function']}` | `{l['implements']}` | `{l['theorem']}` |")
    out += ["", "## Words", "", "| Rust type | Calculus word | Abstraction |", "|---|---|---|"]
    for w in sorted(register.get("word", []), key=lambda w: w["type"]):
        out.append(f"| `{w['type']}` | `{w['core']}` | `{w['abstraction']}` (onto: `{w['onto']}`) |")
    default_errors, default_line = law_coverage.defaults_check(PROOFS)
    problems += default_errors
    out += ["", "## Defaults in view", "",
            "Each permissive default a policy can leave open (#394, rule 9): the values that",
            "stand open or soak, what passes while it is open (the sentence `kb policy` prints),",
            "and the theorem that says what the absent key does.", "", f"`{default_line}`", "",
            "| Key | Where | Stands open | Soaks | What passes | Theorems |", "|---|---|---|---|---|---|"]
    for d in register.get("default", []):
        cell = lambda xs: ", ".join(f"`{x}`" for x in xs) or "—"
        out.append(f"| `{d['key']}` | {d['where']} | {cell(d['open'])} | {cell(d['soak'])} | "
                   f"{d['passes']} | {cell(d['theorems'])} |")
    if register.get("out"):
        out += ["", "## Declared out", "", "| Function | Why |", "|---|---|"]
        for o in sorted(register["out"], key=lambda o: o["function"]):
            out.append(f"| `{o['function']}` | {o['why']} |")
    table = [BEGIN, "", f"`{coverage}`", "", f"`{unrun_line}`", "",
             "| Law (`proofs/Calculus`) | Says | Driver | Kernels linked | Core mutants | Wiring |",
             "|---|---|---|---|---|---|", *rows, "", END]
    return "\n".join(out) + "\n", problems, "\n".join(table)


def arms(text: str, name: str) -> dict[str, str]:
    """The arms of a `def <name> : Thing → …` in Entity.lean, by constructor
    (`_` for the default arm); an arm may run over two lines."""
    start = text.index(f"def {name} : Thing")
    block = text[start:text.index("\n\n", start)]
    out: dict[str, str] = {}
    pending: list[str] = []
    for line in block.splitlines()[1:]:
        s = line.strip()
        if not s.startswith("|"):
            continue
        lhs, _, rhs = s.partition("=>")
        pending += [c.strip() for c in lhs.strip("| ").split("|") if c.strip()]
        if rhs:
            for c in pending:
                out[c] = rhs.strip()
            pending = []
    return out


def entities_page() -> str:
    """docs/writfold/entities.md: the sorts, from Entity.lean and the
    `[[sort]]` rows of the register (#268)."""
    text = (PROOFS / "Calculus" / "Entity.lean").read_text()
    body = text[text.index("inductive Thing where"):text.index("deriving", text.index("inductive Thing where"))]
    docs: dict[str, str] = {}
    pending = ""
    order: list[str] = []
    for line in body.splitlines()[1:]:
        stripped = line.strip()
        if stripped.startswith("/--"):
            pending = stripped.removeprefix("/--").removesuffix("-/").strip()
        elif pending and not stripped.startswith("|"):
            pending += " " + stripped.removesuffix("-/").strip()
        elif stripped.startswith("|"):
            names = [c.strip() for c in stripped.strip("| ").split("|")]
            for c in names:
                docs[c] = pending if len(names) == 1 else ""
                order.append(c)
            pending = ""
    role, keeping, names = arms(text, "role"), arms(text, "keeping"), arms(text, "names")
    rows = tomllib.loads((HERE / "laws.toml").read_text()).get("sort", [])
    by_sort = {r["sort"].removeprefix("Calculus.Thing."): r for r in rows if "sort" in r}
    out = [
        "# The sorts",
        "",
        "Generated by `laws/laws_page.py` from `proofs/Calculus/Entity.lean` and the",
        "`[[sort]]` rows of `laws/laws.toml`; do not edit by hand. The quality gate",
        "refuses this page when it differs from a fresh one.",
        "",
        "What Writfold's records are ([RFC](../rfcs/2026-11-30-entity-specification-and-lifecycles.md)):",
        "each sort's role in a history of work (PROV-DM's entity, activity, agent and",
        "plan), how it is kept, which other sorts a record of it may name, and the",
        "schema names and KB kinds it covers. Every `writfold-<name>/<n>` literal in",
        "the crates and every KB kind is in exactly one row (`SORT_COVERAGE`). The",
        "PROV reading is a mapping only: no verb reads it.",
        "",
        "| Sort | Role | Kept | May name | Schemas and kinds | PROV reading |",
        "|---|---|---|---|---|---|",
    ]
    def get(table: dict[str, str], c: str) -> str:
        return table.get(c, table.get("_", "")).lstrip(".")
    for c in order:
        row = by_sort.get(c, {})
        named = get(names, c).strip("[]")
        schemas = ", ".join(f"`{s}`" for s in row.get("schema", [])) or "—"
        out.append(f"| `{c}` | {get(role, c)} | {get(keeping, c)} | {named or '—'} | {schemas} | {row.get('prov', '—')} |")
    out += ["", "## Notes", ""]
    for c in order:
        parts = [p[:1].upper() + p[1:] for p in (docs.get(c, ""), by_sort.get(c, {}).get("note", "")) if p]
        if parts:
            out.append(f"- **`{c}`**: {' '.join(p if p.endswith('.') else p + '.' for p in parts)}")
    out += ["", "## Declared out", "", "| Names | Why |", "|---|---|"]
    for r in rows:
        if "out" in r:
            out.append(f"| {', '.join(f'`{s}`' for s in r['out'])} | {r['why']} |")
    terms = tomllib.loads((HERE / "glossary.toml").read_text()).get("term", [])
    out += [
        "", "## Glossary", "",
        "One line per meaning of a word Writfold uses for more than one thing, from",
        "`laws/glossary.toml` (#272). Rust names are `module::Type` in `writfold-core`.",
        "`decision::State`, `policy::Close` and `delivery::Place` carry a lifecycle",
        "(`life` in `laws/laws.toml`).",
        "", "| Word | Meaning | Where |", "|---|---|---|",
    ]
    for t in terms:
        where = ", ".join(f"`{w}`" for w in t["where"])
        out.append(f"| `{t['term']}` | {t['meaning']} | {where} |")
    return "\n".join(out) + "\n"


DEFAULTS_RS = HERE.parent / "crates" / "writfold-kb" / "src" / "views" / "policy_defaults.rs"


def defaults_rs() -> str:
    """The `[[default]]` rows as the table `kb policy` reads (#394), so the
    listing cannot fall behind the register."""
    register = tomllib.loads((HERE / "laws.toml").read_text())
    rust = lambda s: '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'
    many = lambda xs: "&[" + ", ".join(rust(x) for x in xs) + "]"
    out = ["//! Generated by `laws/laws_page.py --write` from the `[[default]]` rows of",
           "//! `laws/laws.toml` (#394); do not edit by hand. The quality gate refuses a",
           "//! table that differs from a fresh one.", "",
           "/// One permissive default: where it is written, the values that stand open",
           "/// and that soak, and what passes while it is open.",
           "pub struct Permissive {", "    pub key: &'static str,", "    pub place: &'static str,",
           "    pub open: &'static [&'static str],", "    pub soak: &'static [&'static str],",
           "    pub passes: &'static str,", "}", "",
           "/// Every `[[default]]` row, in the register's order.",
           "pub const DEFAULTS: &[Permissive] = &["]
    for d in register.get("default", []):
        out += ["    Permissive {", f"        key: {rust(d['key'])},", f"        place: {rust(d['where'])},",
                f"        open: {many(d['open'])},", f"        soak: {many(d['soak'])},",
                f"        passes: {rust(d['passes'])},", "    },"]
    out.append("];")
    return "\n".join(out) + "\n"


def guide(table: str) -> str | None:
    text = GUIDE.read_text()
    if BEGIN not in text or END not in text:
        return None
    text = text[:text.index(BEGIN)] + table + text[text.index(END) + len(END):]
    if WIRING_BEGIN not in text or WIRING_END not in text:
        return None
    sys.path.insert(0, str(HERE))
    import wiring as wiring_mod
    wsec = wiring_mod.markdown_section(HERE.parent)
    return text[:text.index(WIRING_BEGIN)] + wsec + text[text.index(WIRING_END) + len(WIRING_END):]


def main() -> int:
    text, problems, table = page()
    fresh = guide(table)
    if fresh is None:
        problems.append(f"{GUIDE.name}: no {BEGIN} … {END} block")
    for problem in problems:
        print(f"laws_page: {problem}")
    entities = entities_page()
    if "--write" in sys.argv[1:]:
        PAGE.write_text(text)
        ENTITIES.write_text(entities)
        if fresh is not None:
            GUIDE.write_text(fresh)
        DEFAULTS_RS.write_text(defaults_rs())
        print(f"laws_page: wrote {PAGE.relative_to(HERE.parent)}, {ENTITIES.name} and the table in {GUIDE.name}")
    elif not PAGE.is_file() or PAGE.read_text() != text:
        print("laws_page: docs/writfold/laws.md differs from a fresh page; run python3 laws/laws_page.py --write")
        return 1
    elif not ENTITIES.is_file() or ENTITIES.read_text() != entities:
        print("laws_page: docs/writfold/entities.md differs from a fresh page; run python3 laws/laws_page.py --write")
        return 1
    elif not DEFAULTS_RS.is_file() or DEFAULTS_RS.read_text() != defaults_rs():
        print("laws_page: crates/writfold-kb/src/views/policy_defaults.rs differs from a fresh table; run python3 laws/laws_page.py --write")
        return 1
    elif fresh is not None and GUIDE.read_text() != fresh:
        print("laws_page: the Laws table in docs/guide/assurance.md differs from the gate's output; run python3 laws/laws_page.py --write")
        return 1
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
