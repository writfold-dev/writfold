# Writfold RFCs

An RFC is the durable record of a decision that is costly to reverse or that
touches more than one part of Writfold, together with its evidence. Work is
tracked in [GitHub issues](https://github.com/writfold-dev/writfold/issues)
and [milestones](https://github.com/writfold-dev/writfold/milestones). An RFC
is the design behind an issue labelled `needs-rfc`. It never replaces the
issue.

The standing authorities sit above every RFC: the
[mission](../writfold/mission.md), the current
[design](../writfold/design.md) (the page an RFC updates) and the rules in
[AGENTS.md](../../AGENTS.md). Those rules are:
- Git text is the source of truth.
- The index can always be rebuilt.
- No server on the product path.
- Formats and citation tokens are preserved.
- Lean proofs come first.
- The size budgets apply.

An RFC explains why a design is worth what it will cost to maintain. It cannot
waive any of those rules.

## When an RFC is required

Write an RFC before implementing:

- a new verb, flag, exit code, output line or JSON key, or a change to one
  that a setup could notice (anything the release notes would have to say);
- a new or changed file format under the KB, a store or a run (a schema name,
  a record kind or a citation token);
- new or changed decision logic: what counts as met, stale, ready, skipped,
  complete, refused or allowed. Its proof obligations come first (below);
- a new dependency, runtime component or protocol that limits future design;
- an exception to a rule in [AGENTS.md](../../AGENTS.md).

Bug fixes, refactors that keep behaviour, dependency upkeep, documentation
corrections and gate or release plumbing do not need one. Use an issue and a
commit that names it.

## File and heading format

- Filename: `YYYY-MM-DD-kebab-title.md`. The date is the day drafting started
  and equals `created`. No number is allocated.
- Heading: `# RFC: Title`. The RFC id is the filename without `.md`.
- `0000-template.md` is reserved and is not an RFC.
- A retitled RFC keeps its filename. Revise the one file and record material
  changes in its decision log. Do not make `v2` or `final` copies.

## Frontmatter

```yaml
---
rfc: "2026-11-20-short-descriptive-title"
title: "Short descriptive title"
status: draft
implementation: not-started
authors:
  - handle
created: 2026-11-20
updated: 2026-11-20
issue: null
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---
```

Field rules:
- `status` is `draft`, `accepted`, `rejected` or `superseded`.
- `implementation` is `not-started`, `in-progress`, `partial`, `complete`,
  `removed` or `n/a`.
- `issue` is the tracking issue URL.
- `milestone` is the milestone title the work is planned for, or `null`.
- `blocked_on` names concrete dependencies, such as other RFC ids, issue URLs
  or an owner question. An RFC waiting on research is a `draft` whose
  `blocked_on` is not empty.
- `status` and `implementation` are recorded only in the frontmatter. The body
  may add a dated note when it says more.

## Lifecycle

```text
draft ──owner decision──▶ accepted ──accepted replacement──▶ superseded
  └───owner decision──▶ rejected
```

- **Draft:** under design. A draft may be merged to `main` so that review has
  one home, but merging it does not accept it, and nothing may be built on
  its authority.
- **Accepted:** the owner approved the decision and its boundaries.
  `implementation` then advances as work lands, with each commit naming the
  issue.
- **Rejected:** keep the file with a short rationale.
- **Superseded:** a later accepted RFC owns the decision. Link both ways and
  keep the old text.

Agents may draft RFCs and propose changes to them. The owner accepts or
rejects one ([GOVERNANCE.md](../../GOVERNANCE.md)). Since 21 November 2026
the owner accepts RFCs by default: an agent sets `status: accepted` with a
decision-log line saying so, implements it, and the owner reviews and
amends or rejects afterwards. Work is not held waiting for acceptance.

## Proof obligations come first

An RFC that changes decision logic lists, before its design:

1. The kernel in `crates/writfold-core`, with its inputs and outputs.
2. The theorems to be proved in Lean (`proofs/`) and the mutants that must
   break them.
3. What stays tested and unproved: parsers, file and Git IO, rendering. Say
   how each part is tested.
4. The calculus operation each kernel function implements and the laws of
   [`laws.md`](../writfold/laws.md) it is subject to, or why none applies
   (#206): its link theorem, or its `[[out]]` reason in `laws/laws.toml`.
5. The referent of each word it prints and the resolver that chooses it,
   the universe and where its remainder is printed, and the site and its
   posture (#190): a row in the
   [claims register](../guide/assurance.md#claims-register).

The proofs gate (drift, `lake build`, axiom audit, mutants) must pass before
the kernel is wired into a verb ([aeneas.md](../writfold/aeneas.md)).

## Process

1. Open or find the issue. The owner labels it `needs-rfc`.
2. Copy [the template](0000-template.md) to `YYYY-MM-DD-kebab-title.md`, fill
   in every frontmatter field, and add a row to the registry below.
3. Review the problem, behaviour, proof obligations, compatibility and
   rollout. Record material outcomes in the decision log.
4. The owner sets `status: accepted` or `rejected`. The tracking issue then
   becomes `accepted`.
5. Implementation commits name the issue (`Refs #N`, or `Closes #N` on the
   last one). They update `implementation` and, where the spec deviated, the
   RFC's as-built notes.
6. A later decision that is incompatible gets a new RFC that supersedes the
   old one.

## Specs written before this process

Before 20 November 2026, designs were written as specs under `docs/writfold/`.
They moved here on that day with frontmatter added. Their bodies are
unchanged, including their own status lines, which are historical. The
frontmatter is current. Two documents stay where they are and remain the
standing authority: the [mission](../writfold/mission.md) and the
[design](../writfold/design.md). The older [v1 design](../writfold/kb-v1-design.md),
whose numbered sections are the as-built record of every release until 18
December 2026, is frozen history.

## Registry

Rows are in creation order.

| RFC | Decision | Status | Implementation | Issues |
|---|---|---|---|---|
| [2026-11-13](2026-11-13-watch-run-progress.md) | T2: run progress in `writfold watch` | accepted | removed | — |
| [2026-11-14](2026-11-14-watch-plan-map.md) | T3: the plan map and node inspector in `writfold watch` | accepted | removed | — |
| [2026-11-15](2026-11-15-delivery-modes-as-step-gates.md) | Delivery modes as a step's gates | accepted | complete | — |
| [2026-11-15](2026-11-15-v050-dev10.md) | v0.5.0-dev.10 | accepted | complete | [#36](https://github.com/writfold-dev/writfold/issues/36) |
| [2026-11-15](2026-11-15-v050-dev9.md) | v0.5.0-dev.9 | accepted | complete | [#32](https://github.com/writfold-dev/writfold/issues/32), [#35](https://github.com/writfold-dev/writfold/issues/35) |
| [2026-11-15](2026-11-15-watch-calm-defaults.md) | `writfold watch` T4: calm defaults and progressive disclosure | accepted | removed | — |
| [2026-11-15](2026-11-15-watch-knowledge-base.md) | `writfold watch` T5: the knowledge base in the same frame | accepted | removed | — |
| [2026-11-15](2026-11-15-watch-plain-language.md) | `writfold watch` T6: a plain-language surface | accepted | removed | — |
| [2026-11-16](2026-11-16-diagnostics.md) | Diagnostics for the files a user writes | accepted | complete | — |
| [2026-11-16](2026-11-16-proof-backfill.md) | Proof backfill: what is proved, what is not, and the order to close it | accepted | partial | [#14](https://github.com/writfold-dev/writfold/issues/14), [#16](https://github.com/writfold-dev/writfold/issues/16), [#17](https://github.com/writfold-dev/writfold/issues/17) |
| [2026-11-16](2026-11-16-semantic-search-spike.md) | Semantic search spike | draft | not-started | [#27](https://github.com/writfold-dev/writfold/issues/27) |
| [2026-11-16](2026-11-16-user-defined-policy.md) | User-defined policy: accepted outcomes, unskippable steps, pins and the first-use path | accepted | partial | [#10](https://github.com/writfold-dev/writfold/issues/10) |
| [2026-11-17](2026-11-17-delivery-modes-second-round.md) | Delivery modes, second round | accepted | partial | [#12](https://github.com/writfold-dev/writfold/issues/12), [#13](https://github.com/writfold-dev/writfold/issues/13) |
| [2026-11-17](2026-11-17-find-next.md) | `find`: what to build next (measured) | accepted | partial | [#18](https://github.com/writfold-dev/writfold/issues/18), [#19](https://github.com/writfold-dev/writfold/issues/19), [#20](https://github.com/writfold-dev/writfold/issues/20), [#21](https://github.com/writfold-dev/writfold/issues/21), [#22](https://github.com/writfold-dev/writfold/issues/22), [#23](https://github.com/writfold-dev/writfold/issues/23), [#24](https://github.com/writfold-dev/writfold/issues/24), [#25](https://github.com/writfold-dev/writfold/issues/25), [#26](https://github.com/writfold-dev/writfold/issues/26) |
| [2026-11-17](2026-11-17-v060-dev6-and-attached-stores.md) | v0.6.0-dev.6 and attached stores | accepted | partial | [#38](https://github.com/writfold-dev/writfold/issues/38) |
| [2026-11-18](2026-11-18-attached-stores-next.md) | Attached stores, next: backlinks, snapshots and the deferred items | accepted | partial | [#2](https://github.com/writfold-dev/writfold/issues/2), [#3](https://github.com/writfold-dev/writfold/issues/3), [#4](https://github.com/writfold-dev/writfold/issues/4), [#5](https://github.com/writfold-dev/writfold/issues/5), [#6](https://github.com/writfold-dev/writfold/issues/6), [#39](https://github.com/writfold-dev/writfold/issues/39), [#11](https://github.com/writfold-dev/writfold/issues/11) |
| [2026-11-18](2026-11-18-gate-evidence-binding-and-pins.md) | Gate evidence: binding and pins | accepted | partial | [#8](https://github.com/writfold-dev/writfold/issues/8), [#9](https://github.com/writfold-dev/writfold/issues/9) |
| [2026-11-20](2026-11-20-citations-as-links.md) | Citations rendered as links in posted text | draft | not-started | [#5](https://github.com/writfold-dev/writfold/issues/5) |
| [2026-11-20](2026-11-20-gates-owed-by-diff.md) | Gates owed by what a change touches (applies_when) | draft | not-started | [#9](https://github.com/writfold-dev/writfold/issues/9) |
| [2026-11-20](2026-11-20-links-from-trailers-and-at-commit.md) | Links from commit trailers and tracker references, and answers as of a commit (M4b) | accepted | complete | [#31](https://github.com/writfold-dev/writfold/issues/31) |
| [2026-11-20](2026-11-20-recorded-pinned-verdicts.md) | Recorded verdicts for pinned store citations | accepted | complete | [#4](https://github.com/writfold-dev/writfold/issues/4) |
| [2026-11-20](2026-11-20-statement-order-without-clock.md) | Order statements without a clock | accepted | complete | [#15](https://github.com/writfold-dev/writfold/issues/15) |
| [2026-11-21](2026-11-21-reader-verdict-parity.md) | Show the usable checked-citation verdict on a cold read | accepted | complete | [#35](https://github.com/writfold-dev/writfold/issues/35) |
| [2026-11-21](2026-11-21-reviewed-lookup-misses.md) | Turn a reported lookup miss into a reviewable alias | accepted | complete | [#22](https://github.com/writfold-dev/writfold/issues/22) |
| [2026-11-21](2026-11-21-complete-gate-inventory.md) | A gate inventory that could not be listed is not a complete answer | accepted | complete | [#56](https://github.com/writfold-dev/writfold/issues/56) |
| [2026-11-21](2026-11-21-strict-handoff-check.md) | Judge a handoff against an operator's required gates, not the agent's plan | accepted | complete | [#57](https://github.com/writfold-dev/writfold/issues/57) |
| [2026-11-21](2026-11-21-streamed-verify-same-pin-repair.md) | Stream index rebuild and verification; repair only the generation compared, at a still-current pin | accepted | in-progress | [#58](https://github.com/writfold-dev/writfold/issues/58) |
| [2026-11-21](2026-11-21-refresh-affected-graph-facts.md) | Refresh only the graph facts an edit affects | accepted | complete | [#59](https://github.com/writfold-dev/writfold/issues/59) |
| [2026-11-21](2026-11-21-keyed-graph-refresh.md) | Refresh the graph by token when a record is added, removed or renamed | accepted | complete | [#65](https://github.com/writfold-dev/writfold/issues/65) |
| [2026-11-21](2026-11-21-session-start-deadline.md) | Session start: a deadline below the hook timeout | accepted | complete | [#69](https://github.com/writfold-dev/writfold/issues/69) |
| [2026-11-21](2026-11-21-bounded-graph-reads.md) | Bound the edges a graph answer reads; a work limit never certifies completeness | accepted | complete | [#60](https://github.com/writfold-dev/writfold/issues/60) |
| [2026-11-21](2026-11-21-loops.md) | Loops: a plan step that repeats a template until its gates are met | accepted | complete | [#74](https://github.com/writfold-dev/writfold/issues/74) |
| [2026-11-21](2026-11-21-project-asset-catalogs.md) | Project asset catalogs as reviewable Git projections | accepted | complete | [#84](https://github.com/writfold-dev/writfold/issues/84), [#86](https://github.com/writfold-dev/writfold/issues/86) |
| [2026-11-21](2026-11-21-record-option-ownership.md) | Record options belong to the kind that consumes them | accepted | complete | [#85](https://github.com/writfold-dev/writfold/issues/85) |
| [2026-11-22](2026-11-22-release-speed.md) | Release speed: incremental claims, an early site check, a parallel unit gate, one release command | accepted | complete | [#91](https://github.com/writfold-dev/writfold/issues/91), [#92](https://github.com/writfold-dev/writfold/issues/92), [#93](https://github.com/writfold-dev/writfold/issues/93), [#94](https://github.com/writfold-dev/writfold/issues/94) |
| [2026-11-22](2026-11-22-split-translation.md) | Split translation: a mutant rebuilds only the proofs it can reach | accepted | complete | [#95](https://github.com/writfold-dev/writfold/issues/95) |
| [2026-11-22](2026-11-22-missing-history.md) | Missing history is not evidence of change | accepted | complete | [#90](https://github.com/writfold-dev/writfold/issues/90) |
| [2026-11-23](2026-11-23-run-list-gaps.md) | The run list names what it cannot list | accepted | complete | [#98](https://github.com/writfold-dev/writfold/issues/98) |
| [2026-11-24](2026-11-24-resume-context.md) | The handover packet: a bounded resume whose required rows cannot be silently dropped | accepted | complete | [#109](https://github.com/writfold-dev/writfold/issues/109) |
| [2026-11-25](2026-11-25-prose-rules-and-advice.md) | Prose rules for delivery drafts: rules as data, advice separate from blocking | accepted | complete | [#127](https://github.com/writfold-dev/writfold/issues/127), [#115](https://github.com/writfold-dev/writfold/issues/115) |
| [2026-11-25](2026-11-25-vale-for-documents.md) | Vale for documents: a built-in check with a pinned, bound profile | accepted | complete | [#117](https://github.com/writfold-dev/writfold/issues/117), [#131](https://github.com/writfold-dev/writfold/issues/131)–[#134](https://github.com/writfold-dev/writfold/issues/134) |
| [2026-11-24](2026-11-24-retained-gate-evidence.md) | Retained gate evidence: a gate keeps the files its checker wrote | accepted | complete | [#121](https://github.com/writfold-dev/writfold/issues/121) |
| [2026-11-25](2026-11-25-agent-vocabulary.md) | Composable tools, gates, skills and agent profiles: definitions, invocations and a report bound to one | accepted | partial | [#143](https://github.com/writfold-dev/writfold/issues/143)–[#149](https://github.com/writfold-dev/writfold/issues/149), [#151](https://github.com/writfold-dev/writfold/issues/151) |
| [2026-11-25](2026-11-25-evidence-governed-execution.md) | Evidence at each use site: what is already judged, and requirements at prepare | accepted | complete | [#153](https://github.com/writfold-dev/writfold/issues/153), [#154](https://github.com/writfold-dev/writfold/issues/154) |
| [2026-11-25](2026-11-25-kb-research-contracts.md) | KB research contracts: a scope gate, generated review units and finding disposition | accepted | partial | [#155](https://github.com/writfold-dev/writfold/issues/155), [#156](https://github.com/writfold-dev/writfold/issues/156), [#157](https://github.com/writfold-dev/writfold/issues/157) |
| [2026-11-26](2026-11-26-research-contracts-second-slice.md) | Research contracts, second slice: live reports, a binding that survives its step, a judged universe, unit-local staleness | accepted | complete | [#163](https://github.com/writfold-dev/writfold/issues/163)–[#168](https://github.com/writfold-dev/writfold/issues/168) |
| [2026-11-26](2026-11-26-pinned-agent-closures.md) | Pinned agent closures: an edited profile reads policy moved | accepted | complete | [#161](https://github.com/writfold-dev/writfold/issues/161) |
| [2026-11-27](2026-11-27-tauten-adoption.md) | tauten adoption: from a pilot to a gated step, and what stays Writfold's own | accepted | partial | [#171](https://github.com/writfold-dev/writfold/issues/171)–[#177](https://github.com/writfold-dev/writfold/issues/177), [#99](https://github.com/writfold-dev/writfold/issues/99)–[#103](https://github.com/writfold-dev/writfold/issues/103) |
| [2026-11-27](2026-11-27-referents-remainders-sites.md) | Three laws the calculus lacks: a resolved referent, an accounted universe, a site with a neutral event and a posture | accepted | complete | [#178](https://github.com/writfold-dev/writfold/issues/178), [#190](https://github.com/writfold-dev/writfold/issues/190), [#191](https://github.com/writfold-dev/writfold/issues/191) |
| [2026-11-27](2026-11-27-citation-target.md) | The commit a citation is judged against is a decision: the remote that names the cited repository, never one behind the cited commit | accepted | complete | [#179](https://github.com/writfold-dev/writfold/issues/179), [#180](https://github.com/writfold-dev/writfold/issues/180) |
| [2026-11-27](2026-11-27-run-directory-accounting.md) | A handover accounts for every file in the run directory | accepted | complete | [#181](https://github.com/writfold-dev/writfold/issues/181) |
| [2026-11-27](2026-11-27-partial-clone-identity-first.md) | Partial clones: decide by blob identity first, name the blobs a verdict still needs, fetch them only when asked | accepted | partial | [#182](https://github.com/writfold-dev/writfold/issues/182), [#192](https://github.com/writfold-dev/writfold/issues/192) |
| [2026-11-27](2026-11-27-guard-check-and-posture.md) | The guard site without a harness: `guard check`, a neutral event, harness bindings and a declared posture | accepted | complete | [#183](https://github.com/writfold-dev/writfold/issues/183), [#184](https://github.com/writfold-dev/writfold/issues/184) |
| [2026-11-27](2026-11-27-session-ledger.md) | A session ledger: what the harness reported, `saw:` requirements over it, and actors on rules | accepted | complete | [#186](https://github.com/writfold-dev/writfold/issues/186), [#229](https://github.com/writfold-dev/writfold/issues/229) |
| [2026-11-27](2026-11-27-outbound-remainder.md) | Outbound completeness: an unclassified call is counted, a positional file is a body, a deliverable may have parts | accepted | partial | [#187](https://github.com/writfold-dev/writfold/issues/187), [#188](https://github.com/writfold-dev/writfold/issues/188) |
| [2026-11-27](2026-11-27-claims-in-text.md) | Claims inside text: a minimum number of citations, and every block of a draft accounted for | accepted | complete | [#189](https://github.com/writfold-dev/writfold/issues/189) |
| [2026-11-27](2026-11-27-asset-boundary.md) | Assets and how they are validated: identity, a declared line, facts from a provider; Git is the first provider, not the model | accepted | partial | [#195](https://github.com/writfold-dev/writfold/issues/195), [#196](https://github.com/writfold-dev/writfold/issues/196), [#199](https://github.com/writfold-dev/writfold/issues/199), [#203](https://github.com/writfold-dev/writfold/issues/203) |
| [2026-11-27](2026-11-27-declared-repositories.md) | A cited repository can be declared: its URL and its line are Git text, read before the resolver infers | accepted | complete | [#197](https://github.com/writfold-dev/writfold/issues/197), [#198](https://github.com/writfold-dev/writfold/issues/198) |
| [2026-11-27](2026-11-27-providers-report-facts.md) | Providers report facts and the kernel judges: tagged digests, an `observe` operation, a directory provider | draft | not-started | [#200](https://github.com/writfold-dev/writfold/issues/200)–[#202](https://github.com/writfold-dev/writfold/issues/202) |
| [2026-11-27](2026-11-27-calculus-in-lean.md) | The calculus in Lean: a formal core, every kernel shown to implement it, and a law-coverage check | accepted | complete | [#204](https://github.com/writfold-dev/writfold/issues/204)–[#214](https://github.com/writfold-dev/writfold/issues/214) |
| [2026-11-29](2026-11-29-evidence-provenance.md) | Law P, provenance: a cited reference answers an obligation only by an issuer it takes and a binding it has | accepted | partial | [#231](https://github.com/writfold-dev/writfold/issues/231), [#232](https://github.com/writfold-dev/writfold/issues/232), [#233](https://github.com/writfold-dev/writfold/issues/233), [#234](https://github.com/writfold-dev/writfold/issues/234), [#235](https://github.com/writfold-dev/writfold/issues/235) |
| [2026-11-29](2026-11-29-run-records.md) | Law L, passage, and two instances of laws R and U: a run opened once per key, closed on the record, and published | accepted | partial | [#241](https://github.com/writfold-dev/writfold/issues/241), [#242](https://github.com/writfold-dev/writfold/issues/242), [#243](https://github.com/writfold-dev/writfold/issues/243), [#244](https://github.com/writfold-dev/writfold/issues/244), [#245](https://github.com/writfold-dev/writfold/issues/245), [#246](https://github.com/writfold-dev/writfold/issues/246) |
| [2026-11-29](2026-11-29-guard-second-round.md) | Law S, extended: which rules judge an event, existential words at the guard, and a requirement that never holds | accepted | partial | [#229](https://github.com/writfold-dev/writfold/issues/229), [#247](https://github.com/writfold-dev/writfold/issues/247), [#248](https://github.com/writfold-dev/writfold/issues/248), [#249](https://github.com/writfold-dev/writfold/issues/249), [#250](https://github.com/writfold-dev/writfold/issues/250), [#186](https://github.com/writfold-dev/writfold/issues/186) |
| [2026-11-29](2026-11-29-unresolved-is-not-no.md) | An unresolved referent is not a `no`: a gate command that is not a program, an exit status that means the check did not run, a cited file that is not here | accepted | partial | [#228](https://github.com/writfold-dev/writfold/issues/228), [#236](https://github.com/writfold-dev/writfold/issues/236), [#238](https://github.com/writfold-dev/writfold/issues/238), [#239](https://github.com/writfold-dev/writfold/issues/239) |
| [2026-11-29](2026-11-29-set-aside-on-the-record.md) | A filing a newer rule rejects: set aside on the record, never relabelled, and only when it does not read | accepted | partial | [#237](https://github.com/writfold-dev/writfold/issues/237), [#240](https://github.com/writfold-dev/writfold/issues/240), [#252](https://github.com/writfold-dev/writfold/issues/252) |
| [2026-11-30](2026-11-30-entity-specification-and-lifecycles.md) | The sorts and law T, transitions: what Writfold's records are, how their states change, and a register that keeps Lean, Rust and the files together | accepted | partial | [#259](https://github.com/writfold-dev/writfold/issues/259), [#268](https://github.com/writfold-dev/writfold/issues/268), [#269](https://github.com/writfold-dev/writfold/issues/269), [#270](https://github.com/writfold-dev/writfold/issues/270), [#271](https://github.com/writfold-dev/writfold/issues/271), [#272](https://github.com/writfold-dev/writfold/issues/272) |
| [2026-11-30](2026-11-30-user-vocabulary.md) | Law V, vocabulary, and law T said of a user's table: kinds, relations and lifecycles a team declares in TOML, and what Writfold then flags and refuses | accepted | complete | [#259](https://github.com/writfold-dev/writfold/issues/259), [#275](https://github.com/writfold-dev/writfold/issues/275)–[#279](https://github.com/writfold-dev/writfold/issues/279) |
| [2026-12-01](2026-12-01-vocabulary-expressiveness.md) | Vocabulary expressiveness: subkinds, typed fields, counted relations, gates on an edge and namespaces, in structural TOML | accepted | complete | [#289](https://github.com/writfold-dev/writfold/issues/289), [#282](https://github.com/writfold-dev/writfold/issues/282), [#283](https://github.com/writfold-dev/writfold/issues/283)–[#285](https://github.com/writfold-dev/writfold/issues/285), [#290](https://github.com/writfold-dev/writfold/issues/290)–[#295](https://github.com/writfold-dev/writfold/issues/295), [#298](https://github.com/writfold-dev/writfold/issues/298) |
| [2026-12-02](2026-12-02-ontology-ladder.md) | The ontology ladder: taxonomy, ontology, knowledge base and guardrails as one formal model, with a reference grammar | accepted | partial | [#299](https://github.com/writfold-dev/writfold/issues/299), [#300](https://github.com/writfold-dev/writfold/issues/300)–[#319](https://github.com/writfold-dev/writfold/issues/319), [#296](https://github.com/writfold-dev/writfold/issues/296), [#297](https://github.com/writfold-dev/writfold/issues/297), [#286](https://github.com/writfold-dev/writfold/issues/286), [#320](https://github.com/writfold-dev/writfold/issues/320) |
| [2026-12-02](2026-12-02-vocabulary-grammar-and-well-formedness.md) | The vocabulary's grammar, a core model with `WF` and a checker proved sound and complete, and what a record means against it | accepted | complete | [#300](https://github.com/writfold-dev/writfold/issues/300)–[#304](https://github.com/writfold-dev/writfold/issues/304), [#296](https://github.com/writfold-dev/writfold/issues/296) |
| [2026-12-02](2026-12-02-ontology-citations.md) | Citations of the vocabulary: a pinned reference to a kind, a field, a state or an edge, judged by `verdict::declared` | accepted | complete | [#305](https://github.com/writfold-dev/writfold/issues/305)–[#308](https://github.com/writfold-dev/writfold/issues/308) |
| [2026-12-02](2026-12-02-kb-queries-in-ontology-terms.md) | The KB speaks the ontology: `find --where`, paths and next steps, where a shown row is a witness and "none" needs the whole | accepted | complete | [#309](https://github.com/writfold-dev/writfold/issues/309)–[#315](https://github.com/writfold-dev/writfold/issues/315), [#296](https://github.com/writfold-dev/writfold/issues/296) |
| [2026-12-02](2026-12-02-ontology-guardrails.md) | Guardrails over the ontology: a query with an expectation, run as a gate bound to a record | accepted | partial | [#316](https://github.com/writfold-dev/writfold/issues/316)–[#319](https://github.com/writfold-dev/writfold/issues/319), [#297](https://github.com/writfold-dev/writfold/issues/297), [#286](https://github.com/writfold-dev/writfold/issues/286) |
| [2026-12-02](2026-12-02-premise-pins.md) | Premise pins: a plan step pins the KB record revisions it relies on, judged as one more pin | accepted | complete | [#257](https://github.com/writfold-dev/writfold/issues/257) |
| [2026-12-02](2026-12-02-vocabulary-standards-profile.md) | Vocabulary standards profile: the replayable comparison and the derived `kb export` projection | accepted | removed | [#329](https://github.com/writfold-dev/writfold/issues/329), [#330](https://github.com/writfold-dev/writfold/issues/330) |
| [2026-12-02](2026-12-02-vocabulary-assurance-boundary.md) | Vocabulary assurance: executable well-formedness refinement and tested boundaries | accepted | complete | [#331](https://github.com/writfold-dev/writfold/issues/331), [#336](https://github.com/writfold-dev/writfold/issues/336) |
| [2026-12-02](2026-12-02-execution-vocabulary-view.md) | Execution vocabulary: sourced definitions, instances and tool contracts | accepted | removed | [#332](https://github.com/writfold-dev/writfold/issues/332), [#146](https://github.com/writfold-dev/writfold/issues/146) |
| [2026-12-02](2026-12-02-knowledge-journey-completion.md) | Complete the knowledge journey: gate premises, explicit rebinding and exercised claims | accepted | partial | [#286](https://github.com/writfold-dev/writfold/issues/286), [#326](https://github.com/writfold-dev/writfold/issues/326), [#327](https://github.com/writfold-dev/writfold/issues/327), [#333](https://github.com/writfold-dev/writfold/issues/333), [#335](https://github.com/writfold-dev/writfold/issues/335) |
| [2026-12-02](2026-12-02-ontology-standards-decision.md) | Ontology standards: native TOML stays the source, RDFS and SHACL Core are a derived projection, and the language stops growing | accepted | partial | [#280](https://github.com/writfold-dev/writfold/issues/280), [#329](https://github.com/writfold-dev/writfold/issues/329), [#330](https://github.com/writfold-dev/writfold/issues/330), [#337](https://github.com/writfold-dev/writfold/issues/337) |
| [2026-12-02](2026-12-02-brief-home-and-run-artifacts.md) | A repository that is its own KB is home; `stale` judges run artifacts | accepted | complete | [#328](https://github.com/writfold-dev/writfold/issues/328) |
| [2026-12-02](2026-12-02-semantic-core.md) | One core, many surfaces: how far the Lean calculus reaches today, and whether any surface beats the TOML (a learning report) | draft | n/a | [#280](https://github.com/writfold-dev/writfold/issues/280), [#340](https://github.com/writfold-dev/writfold/issues/340), [#341](https://github.com/writfold-dev/writfold/issues/341) |
| [2026-12-03](2026-12-03-shared-record-semantics.md) | One typed record interpretation: extend the semantic core beyond individual decisions | accepted | in-progress | [#345](https://github.com/writfold-dev/writfold/issues/345), [#104](https://github.com/writfold-dev/writfold/issues/104) |
| [2026-12-03](2026-12-03-compact-public-website.md) | A smaller public website: one journey, four pages, measured size budgets | accepted | complete | [#346](https://github.com/writfold-dev/writfold/issues/346), [#347](https://github.com/writfold-dev/writfold/issues/347), [#113](https://github.com/writfold-dev/writfold/issues/113) |
| [2026-12-03](2026-12-03-record-revisions.md) | Record revisions and replacement: a citation of a record at the revision it read, and a replaced record's successor | accepted | partial | [#256](https://github.com/writfold-dev/writfold/issues/256) |
| [2026-12-04](2026-12-04-release-speed-2.md) | Release speed 2: bind each mutant to its import cone, keep a new kernel out of the shared types file | accepted | in-progress | [#361](https://github.com/writfold-dev/writfold/issues/361), [#362](https://github.com/writfold-dev/writfold/issues/362), [#363](https://github.com/writfold-dev/writfold/issues/363), [#364](https://github.com/writfold-dev/writfold/issues/364) |
| [2026-12-04](2026-12-04-read-extent.md) | What a reported read covers: `saw:file.read.whole` from the line counts a harness reports | accepted | in-progress | [#371](https://github.com/writfold-dev/writfold/issues/371), [#370](https://github.com/writfold-dev/writfold/issues/370) |
| [2026-12-04](2026-12-04-units-per-member.md) | One unit per member: `units = "each"`, and a change's files as a scope | accepted | in-progress | [#375](https://github.com/writfold-dev/writfold/issues/375), [#162](https://github.com/writfold-dev/writfold/issues/162), [#370](https://github.com/writfold-dev/writfold/issues/370) |
| [2026-12-04](2026-12-04-gate-inputs.md) | Gate `inputs`: declared checker files and directory membership in the definition digest | accepted | complete | [#116](https://github.com/writfold-dev/writfold/issues/116) |
| [2026-12-04](2026-12-04-refusal-accounts-for-its-call.md) | A refusal accounts for its call: the command that decided it, the commands refused with it, and the run that was read | accepted | complete | [#392](https://github.com/writfold-dev/writfold/issues/392), [#393](https://github.com/writfold-dev/writfold/issues/393), [#391](https://github.com/writfold-dev/writfold/issues/391) |
| [2026-12-04](2026-12-04-defaults-in-view.md) | Defaults in view: `kb policy` lists what a policy leaves open, and `kb init --example strict` leaves nothing open | accepted | complete | [#394](https://github.com/writfold-dev/writfold/issues/394), [#391](https://github.com/writfold-dev/writfold/issues/391) |
| [2026-12-04](2026-12-04-rule-scope-words-and-patterns.md) | A rule's scope, told or doubted: `command_has`, `command_lacks`, and tool-name patterns | accepted | complete | [#397](https://github.com/writfold-dev/writfold/issues/397), [#391](https://github.com/writfold-dev/writfold/issues/391) |
| [2026-12-05](2026-12-05-plan-fresh.md) | Law U at the guard: `plan.fresh` over the run's done steps | accepted | complete | [#377](https://github.com/writfold-dev/writfold/issues/377) |
| [2026-12-05](2026-12-05-receiver-origins.md) | Law P at the receiver: whose inputs decided a handoff? | accepted | complete | [#376](https://github.com/writfold-dev/writfold/issues/376) |
| [2026-12-10](2026-12-10-fetching-outside-the-binary.md) | A sibling crawler, not a networked KB | superseded | partial | [#409](https://github.com/writfold-dev/writfold/issues/409) |
| [2026-12-13](2026-12-13-toolchain-monorepo.md) | One toolchain, separate applications, shared libraries and proofs | accepted | complete | [#415](https://github.com/writfold-dev/writfold/issues/415) |
| [2026-12-14](2026-12-14-run-bound-commands.md) | Keep the displayed run in the next command | accepted | complete | [#420](https://github.com/writfold-dev/writfold/issues/420) |
| [2026-12-14](2026-12-14-whole-checkpoint.md) | Cost the whole checkpoint and carry the gate judgment into resume | accepted | complete | [#418](https://github.com/writfold-dev/writfold/issues/418) |
| [2026-12-14](2026-12-14-execution-replay.md) | Read one execution trail in two clean clones | accepted | complete | [#421](https://github.com/writfold-dev/writfold/issues/421) |
| [2026-12-14](2026-12-14-recorded-exits.md) | Compare adjacent recorded loop exits, not attempts at progress | accepted | complete | [#111](https://github.com/writfold-dev/writfold/issues/111) |
| [2026-12-14](2026-12-14-decision-drift.md) | What was accepted and what the citations say, even past the fifth | accepted | complete | [#422](https://github.com/writfold-dev/writfold/issues/422) |
| [2026-12-14](2026-12-14-adr-adoption.md) | Review one ADR mapping without moving the source | accepted | partial | [#424](https://github.com/writfold-dev/writfold/issues/424) |
| [2026-12-14](2026-12-14-typed-asset-fields.md) | Write a declared asset field through the ordinary record writer | accepted | complete | [#419](https://github.com/writfold-dev/writfold/issues/419) |
| [2026-12-14](2026-12-14-declared-disputes.md) | A declared dispute stays with the decision, not the neighbour page | accepted | complete | [#139](https://github.com/writfold-dev/writfold/issues/139) |
| [2026-12-15](2026-12-15-plan-revision.md) | Revise the remaining order without replacing the work | accepted | complete | [#110](https://github.com/writfold-dev/writfold/issues/110) |
| [2026-12-15](2026-12-15-receipt-validity.md) | A time pin belongs to the receipt, not to the gate name | accepted | complete | [#432](https://github.com/writfold-dev/writfold/issues/432) |
| [2026-12-15](2026-12-15-evidence-reuse.md) | What still holds for this subject, across runs? | accepted | not-started | [#434](https://github.com/writfold-dev/writfold/issues/434) |
| [2026-12-15](2026-12-15-evidence-credit.md) | Credit a prior check without claiming another execution | draft | not-started | [#440](https://github.com/writfold-dev/writfold/issues/440) |
| [2026-12-16](2026-12-16-native-agent.md) | Writfold in the terminal, Writfold Core on its own | accepted | in-progress | [#450](https://github.com/writfold-dev/writfold/issues/450), [#453](https://github.com/writfold-dev/writfold/issues/453) |
| [2026-12-16](2026-12-16-witnessed-turn.md) | From a pinned read to the next model request | accepted | in-progress | [#451](https://github.com/writfold-dev/writfold/issues/451), [#452](https://github.com/writfold-dev/writfold/issues/452), [#454](https://github.com/writfold-dev/writfold/issues/454) |
| [2026-12-16](2026-12-16-candidate-effects.md) | One effect at a time: exact edits, named checks and recovery | accepted | partial | [#455](https://github.com/writfold-dev/writfold/issues/455), [#456](https://github.com/writfold-dev/writfold/issues/456) |
| [2026-12-16](2026-12-16-session-authority.md) | Resume a conversation without inheriting permission to act | accepted | partial | [#457](https://github.com/writfold-dev/writfold/issues/457), [#458](https://github.com/writfold-dev/writfold/issues/458), [#460](https://github.com/writfold-dev/writfold/issues/460) |
| [2026-12-16](2026-12-16-code-mode.md) | Direct tools first; defer Code Mode | accepted | n/a | [#459](https://github.com/writfold-dev/writfold/issues/459) |
| [2026-12-18](2026-12-18-harness-direction.md) | A harness where a guard becomes enforcement | accepted | in-progress | [#450](https://github.com/writfold-dev/writfold/issues/450), [#464](https://github.com/writfold-dev/writfold/issues/464), [#483](https://github.com/writfold-dev/writfold/issues/483) |
| [2026-12-18](2026-12-18-harness-machinery.md) | Harness machinery: one engine, events in, commands out | accepted | in-progress | [#463](https://github.com/writfold-dev/writfold/issues/463), [#453](https://github.com/writfold-dev/writfold/issues/453) |
| [2026-12-18](2026-12-18-harness-effect-kernels.md) | The harness's effect kernels: one exact edit, grants, a supervised command, what a result may claim | accepted | partial | [#455](https://github.com/writfold-dev/writfold/issues/455), [#456](https://github.com/writfold-dev/writfold/issues/456), [#468](https://github.com/writfold-dev/writfold/issues/468), [#478](https://github.com/writfold-dev/writfold/issues/478) |
| [2026-12-18](2026-12-18-script-runtime.md) | If scripts return: one small guest, behind the same sites | superseded | not-started | [#459](https://github.com/writfold-dev/writfold/issues/459) |
| [2026-12-18](2026-12-18-simplification.md) | Simplification: Core without a viewer, one export, and nothing kept for compatibility | accepted | partial | [#486](https://github.com/writfold-dev/writfold/issues/486) |
| [2026-12-18](2026-12-18-gate-change-base.md) | A gate's change base: a declared base, handed over as one commit and pinned in the receipt | accepted | complete | [#507](https://github.com/writfold-dev/writfold/issues/507), [#506](https://github.com/writfold-dev/writfold/issues/506) |
| [2026-12-18](2026-12-18-audit-stop-rules.md) | Audit mode on stop rules | accepted | complete | [#508](https://github.com/writfold-dev/writfold/issues/508), [#506](https://github.com/writfold-dev/writfold/issues/506) |
| [2026-12-18](2026-12-18-subagents-and-tools.md) | Subagents and tools: structured spawn, a deterministic join, the agent picker, and the tools honed | accepted | in-progress | [#478](https://github.com/writfold-dev/writfold/issues/478), [#523](https://github.com/writfold-dev/writfold/issues/523)–[#536](https://github.com/writfold-dev/writfold/issues/536) |
| [2026-12-18](2026-12-18-operator-decisions.md) | Operator decisions: the ask tool, permission requests, auto mode and tool roots | accepted | partial | [#543](https://github.com/writfold-dev/writfold/issues/543)–[#552](https://github.com/writfold-dev/writfold/issues/552) |
| [2026-12-18](2026-12-18-harness-final-design.md) | The harness's final design: one look and one set of keys for every screen | accepted | in-progress | [#556](https://github.com/writfold-dev/writfold/issues/556)–[#561](https://github.com/writfold-dev/writfold/issues/561), [#917](https://github.com/writfold-dev/writfold/issues/917) |
| [2026-12-19](2026-12-19-crawl-in-the-monorepo.md) | The crawler in the monorepo: one snapshot format, one citation, shared laws | accepted | complete | [#408](https://github.com/writfold-dev/writfold/issues/408) |
| [2026-12-19](2026-12-19-provider-openai.md) | The model provider: OpenAI's Responses API, its dialect, bounds and data policy | accepted | in-progress | [#454](https://github.com/writfold-dev/writfold/issues/454) |
| [2026-12-19](2026-12-19-harness-login.md) | Signing in to OpenAI from the harness: /login, a stored credential, /logout and /status | accepted | complete | [#741](https://github.com/writfold-dev/writfold/issues/741) |
| [2026-12-19](2026-12-19-skill-load-witness.md) | A skill load is witnessed by its bytes: a stale or name-only load does not count, and a whole read of the skill's file does | accepted | complete | [#705](https://github.com/writfold-dev/writfold/issues/705), [#712](https://github.com/writfold-dev/writfold/issues/712), [#723](https://github.com/writfold-dev/writfold/issues/723), [#724](https://github.com/writfold-dev/writfold/issues/724) |
| [2026-12-19](2026-12-19-site-census.md) | The census of sites, a self-test, and a rule's first match: a guard that did not run is not a guard that passed | accepted | complete | [#708](https://github.com/writfold-dev/writfold/issues/708), [#716](https://github.com/writfold-dev/writfold/issues/716)–[#719](https://github.com/writfold-dev/writfold/issues/719) |
| [2026-12-19](2026-12-19-audit-ends.md) | An audit rule states its end: `audit_until`, read at the site, after which the rule enforces | accepted | complete | [#706](https://github.com/writfold-dev/writfold/issues/706), [#713](https://github.com/writfold-dev/writfold/issues/713), [#725](https://github.com/writfold-dev/writfold/issues/725) |
| [2026-12-19](2026-12-19-opaque-members-and-valued-words.md) | Members nobody read, and words with a value: read through literal `-c` and `eval`; a doubt keeps the rule; undecided under a closed posture | accepted | complete | [#707](https://github.com/writfold-dev/writfold/issues/707), [#714](https://github.com/writfold-dev/writfold/issues/714), [#715](https://github.com/writfold-dev/writfold/issues/715), [#725](https://github.com/writfold-dev/writfold/issues/725) |
| [2026-12-19](2026-12-19-flows.md) | Flows: a way of working in one file, compiled to rules, with its text generated | accepted | partial | [#472](https://github.com/writfold-dev/writfold/issues/472), [#710](https://github.com/writfold-dev/writfold/issues/710), [#721](https://github.com/writfold-dev/writfold/issues/721) |
| [2026-12-19](2026-12-19-child-start-and-stop.md) | A child's start and stop: the subagent sites under Claude Code, and stop rules that name actors | accepted | complete | [#709](https://github.com/writfold-dev/writfold/issues/709), [#720](https://github.com/writfold-dev/writfold/issues/720), [#725](https://github.com/writfold-dev/writfold/issues/725) |
| [2026-12-20](2026-12-20-closed-when-done.md) | run.closed-when-done: a stop requirement on the session's own finished run | accepted | complete | [#399](https://github.com/writfold-dev/writfold/issues/399) |
| [2026-12-19](2026-12-19-stop-scope.md) | A stop rule scoped by what was done: the scope keys of a call on a stop rule, read at the call and written when the site lets it through | accepted | partial | [#754](https://github.com/writfold-dev/writfold/issues/754), [#764](https://github.com/writfold-dev/writfold/issues/764), [#767](https://github.com/writfold-dev/writfold/issues/767), [#916](https://github.com/writfold-dev/writfold/issues/916) |
| [2026-12-19](2026-12-19-shell-written-files.md) | A file a shell call wrote where a write rule applies: found by comparing the tree, judged after the call, never refused | accepted | partial | [#748](https://github.com/writfold-dev/writfold/issues/748), [#765](https://github.com/writfold-dev/writfold/issues/765), [#767](https://github.com/writfold-dev/writfold/issues/767) |
| [2026-12-19](2026-12-19-sites-whole.md) | The census as a requirement: `sites.whole`, read at stop and from Git's hooks; a hole is not repaired within a session | accepted | complete | [#745](https://github.com/writfold-dev/writfold/issues/745), [#765](https://github.com/writfold-dev/writfold/issues/765), [#767](https://github.com/writfold-dev/writfold/issues/767) |
| [2026-12-19](2026-12-19-wired-and-used.md) | Wired and used: `def.unreferenced` for a declared thing nothing names, and `kb policy --use` for one no record names | accepted | complete | [#747](https://github.com/writfold-dev/writfold/issues/747), [#727](https://github.com/writfold-dev/writfold/issues/727), [#766](https://github.com/writfold-dev/writfold/issues/766) |
| [2026-12-19](2026-12-19-instruction-references.md) | References in instruction text: seven closed forms, `text.ref-undefined` and `text.path-missing` | accepted | complete | [#749](https://github.com/writfold-dev/writfold/issues/749), [#766](https://github.com/writfold-dev/writfold/issues/766) |
| [2026-12-22](2026-12-22-daily-commands.md) | The composer's commands for daily work: one list, and what each command shows | accepted | partial | [#847](https://github.com/writfold-dev/writfold/issues/847), [#848](https://github.com/writfold-dev/writfold/issues/848), [#850](https://github.com/writfold-dev/writfold/issues/850), [#851](https://github.com/writfold-dev/writfold/issues/851), [#856](https://github.com/writfold-dev/writfold/issues/856), [#857](https://github.com/writfold-dev/writfold/issues/857) |
| [2026-12-22](2026-12-22-sessions-in-daily-use.md) | Sessions in daily use: the list, /resume, /new, /tree, and a cut that keeps a summary | accepted | partial | [#457](https://github.com/writfold-dev/writfold/issues/457), [#849](https://github.com/writfold-dev/writfold/issues/849), [#854](https://github.com/writfold-dev/writfold/issues/854), [#855](https://github.com/writfold-dev/writfold/issues/855) |
| [2026-12-22](2026-12-22-commit-from-the-session.md) | Committing from a session: the host makes the commit, and .git stays read-only | accepted | in-progress | [#845](https://github.com/writfold-dev/writfold/issues/845), [#852](https://github.com/writfold-dev/writfold/issues/852), [#853](https://github.com/writfold-dev/writfold/issues/853), [#858](https://github.com/writfold-dev/writfold/issues/858) |
| [2026-12-22](2026-12-22-talk-while-it-works.md) | Talking to the agent while it works: queued messages, a working line, and a stop that is heard | accepted | partial | [#871](https://github.com/writfold-dev/writfold/issues/871), [#872](https://github.com/writfold-dev/writfold/issues/872), [#874](https://github.com/writfold-dev/writfold/issues/874) |
| [2026-12-22](2026-12-22-project-instructions.md) | Project instructions: AGENTS.md and CLAUDE.md in the model's context, as the project's words and nothing more | accepted | complete | [#846](https://github.com/writfold-dev/writfold/issues/846) |
| [2026-12-22](2026-12-22-usage-limits-and-activity.md) | /usage: the limits a provider stated, and a record of use by day | accepted | partial | [#877](https://github.com/writfold-dev/writfold/issues/877) |
| [2026-12-22](2026-12-22-agent-reports.md) | Reports about the tool: an agent drafts one, the operator reads it and sends it | accepted | partial | [#878](https://github.com/writfold-dev/writfold/issues/878) |
| [2026-12-22](2026-12-22-receipts-that-say-what-happened.md) | Receipts that say what happened: an exit, an edit, a stop, and a call that waits | accepted | partial | [#908](https://github.com/writfold-dev/writfold/issues/908), [#906](https://github.com/writfold-dev/writfold/issues/906), [#907](https://github.com/writfold-dev/writfold/issues/907) |
| [2026-12-22](2026-12-22-markdown-in-the-transcript.md) | Markdown in the transcript: what of the model's markdown is laid out, and how | accepted | complete | [#910](https://github.com/writfold-dev/writfold/issues/910) |
| [2026-12-22](2026-12-22-prompt-caching.md) | Prompt caching with the provider: measure first, then keep the start of a request stable | accepted | in-progress | [#911](https://github.com/writfold-dev/writfold/issues/911), [#912](https://github.com/writfold-dev/writfold/issues/912) |
| [2026-12-22](2026-12-22-vocabulary-from-adoption.md) | Vocabulary from adoption: a value that may be null, text of a known form, lists, a field that names an asset, and end pairs | accepted | not-started | [#934](https://github.com/writfold-dev/writfold/issues/934) |
| [2026-12-22](2026-12-22-child-models.md) | A model and an effort for each child: who may name one, and the operator's list | accepted | complete | [#977](https://github.com/writfold-dev/writfold/issues/977), [#973](https://github.com/writfold-dev/writfold/issues/973), [#974](https://github.com/writfold-dev/writfold/issues/974), [#975](https://github.com/writfold-dev/writfold/issues/975), [#976](https://github.com/writfold-dev/writfold/issues/976) |
| [2026-12-22](2026-12-22-approvals-by-reach.md) | Approvals by reach: a session answer for folders and hosts, and a box that says why it asks | accepted | partial | [#937](https://github.com/writfold-dev/writfold/issues/937) |
| [2026-12-23](2026-12-23-paths-in-the-prompt.md) | Paths in the prompt: `@` lists files, a pick makes a path, and the harness reads it as a call | accepted | not-started | [#1042](https://github.com/writfold-dev/writfold/issues/1042), [#1043](https://github.com/writfold-dev/writfold/issues/1043), [#1044](https://github.com/writfold-dev/writfold/issues/1044), [#1045](https://github.com/writfold-dev/writfold/issues/1045), [#1046](https://github.com/writfold-dev/writfold/issues/1046), [#1047](https://github.com/writfold-dev/writfold/issues/1047), [#1048](https://github.com/writfold-dev/writfold/issues/1048), [#1049](https://github.com/writfold-dev/writfold/issues/1049), [#1050](https://github.com/writfold-dev/writfold/issues/1050), [#1051](https://github.com/writfold-dev/writfold/issues/1051), [#1052](https://github.com/writfold-dev/writfold/issues/1052) |
| [2026-12-23](2026-12-23-what-is-left-on-a-plan.md) | What is left on a ChatGPT plan: asked of OpenAI's Codex CLI, and shown first | accepted | partial | [#1114](https://github.com/writfold-dev/writfold/issues/1114), [#1115](https://github.com/writfold-dev/writfold/issues/1115), [#1116](https://github.com/writfold-dev/writfold/issues/1116) |
| [2026-12-23](2026-12-23-models-from-several-providers.md) | Models from several providers: one name for a model, one table of what a provider can do, and /login, /model, /usage and children across them | accepted | not-started | [#1117](https://github.com/writfold-dev/writfold/issues/1117), [#1118](https://github.com/writfold-dev/writfold/issues/1118), [#1119](https://github.com/writfold-dev/writfold/issues/1119), [#1120](https://github.com/writfold-dev/writfold/issues/1120), [#1121](https://github.com/writfold-dev/writfold/issues/1121), [#1122](https://github.com/writfold-dev/writfold/issues/1122), [#1123](https://github.com/writfold-dev/writfold/issues/1123), [#1124](https://github.com/writfold-dev/writfold/issues/1124), [#1125](https://github.com/writfold-dev/writfold/issues/1125), [#1126](https://github.com/writfold-dev/writfold/issues/1126) |
| [2026-12-23](2026-12-23-background-tasks.md) | Background tasks: a command an agent leaves running, what it may touch, what the model is told, and when it ends | accepted | not-started | [#951](https://github.com/writfold-dev/writfold/issues/951), [#989](https://github.com/writfold-dev/writfold/issues/989), [#950](https://github.com/writfold-dev/writfold/issues/950) |
| [2026-12-23](2026-12-23-driven-by-a-program.md) | Driven by another program: what a sitting with no operator may do, how it asks, and what it gives back | accepted | not-started | [#1070](https://github.com/writfold-dev/writfold/issues/1070), [#1071](https://github.com/writfold-dev/writfold/issues/1071), [#1072](https://github.com/writfold-dev/writfold/issues/1072), [#1073](https://github.com/writfold-dev/writfold/issues/1073), [#1074](https://github.com/writfold-dev/writfold/issues/1074), [#1075](https://github.com/writfold-dev/writfold/issues/1075), [#1076](https://github.com/writfold-dev/writfold/issues/1076), [#1077](https://github.com/writfold-dev/writfold/issues/1077), [#1078](https://github.com/writfold-dev/writfold/issues/1078) |
| [2026-12-23](2026-12-23-sitting-mail.md) | A sitting a program drives: mail while it works, and the operator's answer from elsewhere | accepted | not-started | [#1070](https://github.com/writfold-dev/writfold/issues/1070), [#1077](https://github.com/writfold-dev/writfold/issues/1077), [#1078](https://github.com/writfold-dev/writfold/issues/1078), [#1081](https://github.com/writfold-dev/writfold/issues/1081), [#1082](https://github.com/writfold-dev/writfold/issues/1082), [#1083](https://github.com/writfold-dev/writfold/issues/1083), [#1084](https://github.com/writfold-dev/writfold/issues/1084), [#1085](https://github.com/writfold-dev/writfold/issues/1085), [#1086](https://github.com/writfold-dev/writfold/issues/1086), [#1087](https://github.com/writfold-dev/writfold/issues/1087), [#1088](https://github.com/writfold-dev/writfold/issues/1088) |
| [2026-12-23](2026-12-23-checked-claims.md) | Checked claims: what exists, two recipes, and controls for a command gate (the key is held behind a calibration) | accepted | not-started | [#1054](https://github.com/writfold-dev/writfold/issues/1054), [#1055](https://github.com/writfold-dev/writfold/issues/1055), [#1056](https://github.com/writfold-dev/writfold/issues/1056), [#1057](https://github.com/writfold-dev/writfold/issues/1057), [#1058](https://github.com/writfold-dev/writfold/issues/1058), [#1059](https://github.com/writfold-dev/writfold/issues/1059) |
| [2026-12-23](2026-12-23-first-start-in-a-project.md) | The first start in a project: one question for the tools it needs, and a home in the KB | accepted | partial | [#1061](https://github.com/writfold-dev/writfold/issues/1061), [#1062](https://github.com/writfold-dev/writfold/issues/1062), [#1063](https://github.com/writfold-dev/writfold/issues/1063) |
| [2026-12-23](2026-12-23-one-install.md) | One install: a command with no flags, a plan in one glance, one list of optional things, one next step | accepted | not-started | [#1150](https://github.com/writfold-dev/writfold/issues/1150) |
| [2026-12-24](2026-12-24-gate-about.md) | What a gate run is about: a value the caller names, handed to the command and bound in the receipt | accepted | not-started | [#1215](https://github.com/writfold-dev/writfold/issues/1215), [#1214](https://github.com/writfold-dev/writfold/issues/1214) |
| [2026-12-24](2026-12-24-index-file-per-rebuild.md) | A file of its own for each rebuild of the index, found through a pointer: no database file is ever renamed over | accepted | complete | [#1226](https://github.com/writfold-dev/writfold/issues/1226) |
| [2026-12-24](2026-12-24-trigrams-once.md) | The substring index holds each file's trigrams once: our own trigrams, no second copy of the text, and a table of names | accepted | complete | [#1235](https://github.com/writfold-dev/writfold/issues/1235) |
| [2026-12-24](2026-12-24-approval-modes.md) | Asked only to leave the sandbox: work folders, Git by the host, and four modes | accepted | not-started | [#1291](https://github.com/writfold-dev/writfold/issues/1291) |
| [2026-12-24](2026-12-24-layout-kernel.md) | Cells: one proved layout kernel under every screen of the harness | accepted | partial | [#1397](https://github.com/writfold-dev/writfold/issues/1397) |
| [2026-12-24](2026-12-24-session-friction.md) | After the modes: answers that are not given by mistake, a command that folds, and what is still asked | accepted | not-started | [#1307](https://github.com/writfold-dev/writfold/issues/1307) |
| [2026-12-24](2026-12-24-one-authority.md) | One authority: every call is decided by one proved function, and a tool reads only its permit | accepted | not-started | [#1345](https://github.com/writfold-dev/writfold/issues/1345) |
| [2026-12-24](2026-12-24-readers-do-not-write.md) | A reader does not write: it answers from the stored index and the changed files' own rows | accepted | not-started | [#1285](https://github.com/writfold-dev/writfold/issues/1285), [#1361](https://github.com/writfold-dev/writfold/issues/1361), [#1362](https://github.com/writfold-dev/writfold/issues/1362) |
| [2026-12-24](2026-12-24-mentions-that-name-nothing.md) | Mention candidates in one compact table: a token that names nothing is not a row of refs | accepted | complete | [#1364](https://github.com/writfold-dev/writfold/issues/1364) |
| [2026-12-24](2026-12-24-clean-slate.md) | Clean slate: what would be built the same way again, what would not, and the path from here | draft | not-started | [#1360](https://github.com/writfold-dev/writfold/issues/1360) |
| [2026-12-24](2026-12-24-component-boundaries.md) | Component boundaries: seven components in one direction, with named evidence at each boundary | accepted | in-progress | [#1384](https://github.com/writfold-dev/writfold/issues/1384), [#104](https://github.com/writfold-dev/writfold/issues/104) |
| [2026-12-25](2026-12-25-pastes-in-the-prompt.md) | Pastes in the prompt: a long paste is one word of the sentence, and the model gets every byte of it | accepted | partial | [#1460](https://github.com/writfold-dev/writfold/issues/1460) |
| [2026-12-26](2026-12-26-crawl-border.md) | The crawl border: Writfold checks what any crawler hands in, and its own crawler stays small | accepted | in-progress | [#1615](https://github.com/writfold-dev/writfold/issues/1615) |
| [2026-12-26](2026-12-26-a-goal-holds-the-session.md) | A goal holds the session: the operator's stated end, one allowance for all its turns, and a session that works, waits, asks or says why it stands | accepted | in-progress | [#460](https://github.com/writfold-dev/writfold/issues/460) |
| [2026-12-26](2026-12-26-pictures-as-content.md) | Pictures as content: a picture is one more kind of what a read returns, and a look witnesses nothing | accepted | not-started | [#1575](https://github.com/writfold-dev/writfold/issues/1575) |
| [2026-12-26](2026-12-26-the-plan-on-a-screen.md) | The plan on a screen: `/show-plan` draws what `plan status` says, read only, and follows the plan while a turn runs | accepted | not-started | [#1653](https://github.com/writfold-dev/writfold/issues/1653) |
| [2026-12-26](2026-12-26-one-machinery-for-words-that-act.md) | One machinery for words that act: `/` and `@` share one tokenizer, one matcher, one order, one list and one rule for Enter | accepted | in-progress | [#1684](https://github.com/writfold-dev/writfold/issues/1684) |
| [2026-12-26](2026-12-26-one-owner-per-concept.md) | One owner per concept: a table of owners that the quality gate holds, and what a second implementation must show | accepted | not-started | [#1672](https://github.com/writfold-dev/writfold/issues/1672) |
| [2026-12-26](2026-12-26-one-vocabulary-one-graph.md) | One vocabulary, one graph: `find --where` over every record kind, and a `ref` field as an edge | accepted | not-started | [#1725](https://github.com/writfold-dev/writfold/issues/1725) |
| [2026-12-26](2026-12-26-a-run-without-a-plan.md) | A run without a plan: one requirement word, `plan.set`, and the stated relation of rules, plans, profiles and goals | accepted | not-started | [#1721](https://github.com/writfold-dev/writfold/issues/1721) |
| [2026-12-26](2026-12-26-who-said-it.md) | Who said it: the author of a statement, waiver, skip or adoption is a fact, and no witness is never the operator | accepted | not-started | [#1715](https://github.com/writfold-dev/writfold/issues/1715) |
| [2026-12-27](2026-12-27-one-owner-of-the-screen.md) | One owner of the screen: one queue, one pure step, and a loop that sleeps until something is due | accepted | complete | [#1792](https://github.com/writfold-dev/writfold/issues/1792) |
| [2026-12-27](2026-12-27-a-place-in-the-transcript.md) | A place in the transcript: a block and an offset that survive a resize, a copy that takes text, and a painter that cuts rows and keeps no grid | accepted | not-started | [#1792](https://github.com/writfold-dev/writfold/issues/1792) |
| [2026-12-27](2026-12-27-reading-a-long-session.md) | Reading a long session: search in the pager, shift+enter, a message of several lines, links; and what is not taken | accepted | not-started | [#1792](https://github.com/writfold-dev/writfold/issues/1792) |
| [2026-12-26](2026-12-26-harness-calculus.md) | The harness calculus: two sorts, four acts, one driver, and every tool a definition | accepted | not-started | [#1734](https://github.com/writfold-dev/writfold/issues/1734) |
| [2026-12-27](2026-12-27-agents-and-messages.md) | Agents and messages: a tree of lifetimes, one queue for each agent, and an event loop in place of rounds | accepted | not-started | [#1826](https://github.com/writfold-dev/writfold/issues/1826) |
| [2026-12-26](2026-12-26-one-change-three-stores.md) | One change over three stores: files, refs and records under one law; `edit` deletes, moves and writes whole; `merge`; undo | accepted | not-started | [#1737](https://github.com/writfold-dev/writfold/issues/1737) |
| [2026-12-26](2026-12-26-terms-before-a-guest.md) | Terms before a guest: a bound shown beforehand, a tree of its own, and what a command did; scripts stay parked | accepted | not-started | [#1746](https://github.com/writfold-dev/writfold/issues/1746) |
| [2026-12-27](2026-12-27-followed-flows.md) | Flows that were followed: skill, gate and flow, and three calculi with one bridge | accepted | not-started | [#1880](https://github.com/writfold-dev/writfold/issues/1880) |
| [2026-12-27](2026-12-27-a-script-looks-and-proposes.md) | A script looks and proposes: `compose`, the coding mode | accepted | in-progress | [#459](https://github.com/writfold-dev/writfold/issues/459) |
| [2026-12-26](2026-12-26-the-surface-a-model-sees.md) | The surface a model sees: known names over four acts, one table of definitions, and a gate that refuses a tool without a line in it | accepted | not-started | [#1742](https://github.com/writfold-dev/writfold/issues/1742) |
| [2026-12-26](2026-12-26-rules-over-records.md) | Rules over records: one proved core for the ontology, its reader proved with it, keywords first and rules in the vocabulary language | accepted | not-started | [#1733](https://github.com/writfold-dev/writfold/issues/1733) |
| [2026-12-26](2026-12-26-record-format-and-layout.md) | The record format and the layout: one model for every record, the files kept as they are, and what a clean slate would cost in evidence | accepted | not-started | [#1733](https://github.com/writfold-dev/writfold/issues/1733) |
| [2026-12-26](2026-12-26-a-surface-for-the-vocabulary.md) | The vocabulary language: declarations as typed records, rules as Alloy's formulas, read forgivingly and checked at every read | accepted | not-started | [#1733](https://github.com/writfold-dev/writfold/issues/1733) |
| [2026-12-26](2026-12-26-many-writers-one-kb.md) | Many writers, one knowledge base: Writfold commits what it wrote, a run's records are written once, and two machines can hold one run | accepted | not-started | [#1732](https://github.com/writfold-dev/writfold/issues/1732) |
| [2026-12-27](2026-12-27-release-speed-3.md) | Release speed 3: cut non-kernel release time from ~80 minutes to ~10–15 minutes without weakening assurance | accepted | in-progress | [#1890](https://github.com/writfold-dev/writfold/issues/1890) |
| [2026-12-28](2026-12-28-harness-swiss-grid.md) | Harness visual design: Crisp Swiss Grid palette, native light fills, danger approvals and compact micro-labels | accepted | complete | [#1900](https://github.com/writfold-dev/writfold/issues/1900) |
| [2026-12-29](2026-12-29-sticky-prompt.md) | Sticky prompt bar for full-screen and pager transcript scrolling | accepted | complete | [#1907](https://github.com/writfold-dev/writfold/issues/1907), [#1908](https://github.com/writfold-dev/writfold/issues/1908) |
| [2026-12-30](2026-12-30-journal-contract.md) | The journal as a contract: versioned lines, wall-clock times, single-stored output, result classes, and one streaming reader | accepted | complete | [#1406](https://github.com/writfold-dev/writfold/issues/1406), [#920](https://github.com/writfold-dev/writfold/issues/920), [#1514](https://github.com/writfold-dev/writfold/issues/1514) |
| [2026-12-30](2026-12-30-why-path-line.md) | `kb why PATH:LINE`: commit-seal provenance, rewritten history, and decision/gate join | accepted | complete | [#1405](https://github.com/writfold-dev/writfold/issues/1405) |
| [2026-12-30](2026-12-30-withhold-refused-text.md) | Withholding refused text so a session goes on: 400/413/422 refusal filter, single automatic retry, durable journal line, and `saw:` / edit-view revocation | accepted | complete | [#1598](https://github.com/writfold-dev/writfold/issues/1598) |
| [2026-12-30](2026-12-30-tokio-agent-shell.md) | Tokio async I/O shell for `writfold-agent`: structured `JoinSet` runtime, native rustls SSE streaming, and elimination of ad-hoc thread spawns | accepted | complete | [#1895](https://github.com/writfold-dev/writfold/issues/1895) |
| [2026-12-31](2026-12-31-harness-self-update.md) | Harness background self-update: channel-gated discovery, pair SHA-256 verification, atomic swap with rollback, and quiet notice | accepted | complete | [#1381](https://github.com/writfold-dev/writfold/issues/1381) |
