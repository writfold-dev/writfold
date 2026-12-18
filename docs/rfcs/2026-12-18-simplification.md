---
rfc: "2026-12-18-simplification"
title: "Simplification: Core without a viewer, one export, and nothing kept for compatibility"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-18
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/486"
milestone: "Simplification"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Simplification: Core without a viewer, one export, and nothing kept for compatibility

The [harness](2026-12-18-harness-direction.md) is now where anything
interactive lives. Writfold has no users, so no compatibility is owed. This
RFC records what that makes unnecessary, what replaces it, and the order in
which it goes. It removes; it adds one verb. Removals are costly to reverse,
which is why they are an RFC and not only issues.

## Summary

- `writfold watch` and `crates/writfold-tui` are removed. Core carries no
  terminal library.
- The three standards exports (`kb export --shapes`, `--graph`,
  `--manifest`: RDFS, SHACL Core, N-Triples) and their interop harness are
  removed. **One** export replaces every view: `writfold kb export` prints
  one JSON document that an agent renders however its user likes.
- A second wave removes what the audit found to be a second copy of
  something that stays: the execution view (`kb agent view`), the read-only
  inspector console in `writfold-agent`, `kb match`, readers of shapes that
  only an earlier development release wrote, and the upkeep of as-built
  history pages.
- Everything else in Core stays: the KB verbs, gates, policy and guard,
  receipts, plans, deliveries, handoff, the Claude Code hooks, the proofs
  and models.

## Proof obligations

No new decision logic. The single export composes answers that are already
judged and prints no new word, so it has no kernel and is tested, not
proved. What this RFC obliges is the reverse of the usual list:

1. **A removed kernel leaves no registry entry.** It goes with its
   `[[link]]`, `[[out]]`, `[[local]]`, `[[word]]` and `[[sort]]` rows in
   `laws/laws.toml`, its mutants in `laws/core_mutants.py`, its rows in
   `proofs/claims.toml`, its `proofs/Calculus` and `proofs/Writfold` files
   and their imports, in one commit that also regenerates
   `docs/writfold/laws.md` and `entities.md`. Law coverage `remainder=0`,
   `SORT_COVERAGE`, the claims coverage check and the axiom audit pass, the
   proofs gate passes, and `proofs/claims.json` is refreshed.
2. **A changed kernel is proved before its caller changes** (the
   earlier-format readers, [#496](https://github.com/writfold-dev/writfold/issues/496)).
3. **An old receipt is never relabelled.** A filing that a removed reader
   no longer reads is shown as unread or invalid, with the field it lacks,
   and is counted. It is never dropped and never read as satisfied.

Kernels and laws affected, as measured on `main` at `b73f1713`:

| Cut | Kernels that become dead | Registry rows |
|---|---|---|
| `watch`, `writfold-tui` | none (the viewer formatted the verbs' JSON) | none |
| standards exports | none (`account::whole` keeps its other callers) | `writfold-export/1` leaves the `Calculus.Thing.index` sort row; the `writfold-shacl-core/1` out row goes |
| single export | none | `writfold-export/2` joins the `Calculus.Thing.index` sort row |
| execution view | the link theorems `execution_ask_implements`, `execution_ask_to_implements`; `proofs/Calculus/Execution.lean` (490 lines) and its six or more mutants | `writfold-execution-view/1`, `writfold-execution-answer/1` leave the sort row; their claims rows go |
| inspector console, `kb match` | none | none |
| earlier-format readers | `readings::binding` changes; others per the inventory | per reader |

## The audit

Sizes are lines in tracked files on `main` at `b73f1713`. "Tests" are the
files under `tests/` and `*_tests.rs`.

### Crates, applications and tools

| Component | Size | Decision | Why |
|---|---|---|---|
| `crates/writfold-core` | 20,878 (3,813 tests) | keep | The proved kernels. It is Core |
| `crates/writfold-domain` | 271 | keep | Checked values three crates share. Folding it is [#104](https://github.com/writfold-dev/writfold/issues/104), not this RFC |
| `crates/writfold-sources` | 2,947 | keep | Citation, front matter and Markdown codecs; the read payload grammar the harness's `read` tool uses |
| `crates/writfold-runtime` | 5,305 | keep | Git reads, contained file reads, owned processes. It gains the terminal-width call |
| `crates/writfold-kb` | 145,123 (57,717 tests) | keep, minus `watch.rs` (140), `export/` (1,282), `execution/` (1,576) | The KB and its verbs |
| `crates/writfold-app` | 4,929 | keep | The verbs' argument handling as a library. The harness's `kb` tool calls it in process, so it cannot fold into the application |
| `crates/writfold-tui` | 19,816 (11,935 source, 7,881 tests), 176 files | **delete** ([#487](https://github.com/writfold-dev/writfold/issues/487)) | Its only use is `watch`. Two helpers `kb` borrows move out |
| `crates/writfold-harness` | 2,244 | keep | The engine |
| `crates/writfold-harness-view` | 849 | keep | The presentation model |
| `apps/writfold` | 10,096 source and 12,412 tests | keep, minus `watch` (about 45 lines and 446 of tests) | The Core binary. `kb` becomes its only command |
| `apps/writfold-agent` | 978 | keep; **delete** the inspector console (288 lines) after #453 ([#494](https://github.com/writfold-dev/writfold/issues/494)) | The harness's edge. A full-screen inspector is a second terminal surface |
| `tools/writfold-xtask` | 1,942 | keep; drop the `writfold-tui` rows | Ring map, budgets, dependency review |
| `tools/crawl-conformance` | 5 files, 903 lines with its fixture, test and recipe | owner question ([#498](https://github.com/writfold-dev/writfold/issues/498)) | An outside request, never part of the binary |
| `plugins/writfold` | 505 | keep | Core under Claude Code |

### Verb groups (36 verbs and `hook` today)

| Verbs | Decision | Why |
|---|---|---|
| `brief`, `context`, `why`, `status`, `find`, `impact`, `path`, `uses`, `timeline` | keep | The mission's four questions |
| `match` | **fold** into `find --signatures` ([#495](https://github.com/writfold-dev/writfold/issues/495)) | The same search under a second name |
| `stale`, `repos`, `index`, `check`, `lint`, `init`, `cite`, `checker` | keep | Sources, freshness and the rebuildable index |
| `checkpoint`, `record`, `status --set`, `observe`, `propose`, `proposals`, `delta`, `runs`, `resume` | keep | Writes, runs and the handover packet the session-start site injects |
| `gate`, `plan`, `deliver`, `handoff` | keep | What the sites evaluate; `gate verify` and `handoff check` are the backstops that do not trust a harness |
| `policy`, `guard`, `hook` | keep | The policy the harness enforces and Claude Code guards |
| `agent inspect`, `agent prepare` | keep | Profiles, skills and invocations: `skill-load` and `subagent-start` |
| `agent view` | **delete** ([#492](https://github.com/writfold-dev/writfold/issues/492)) | A second derived view of a run; the export covers the picture and the engine holds the facts in process |
| `vocab`, `vocab check`, `vocab next`, `find --where` | keep | A team's kinds and lifecycles; guardrail gates |
| `catalog diff`, `catalog check` | keep; owner question ([#498](https://github.com/writfold-dev/writfold/issues/498)) | Brings an inventory in; not a view |
| `export --shapes`, `--graph`, `--manifest` | **delete** ([#488](https://github.com/writfold-dev/writfold/issues/488)) | No consumer; one export is enough |
| `export` | **rewrite simpler** ([#489](https://github.com/writfold-dev/writfold/issues/489)) | One JSON document |
| `writfold watch` | **delete** ([#487](https://github.com/writfold-dev/writfold/issues/487)) | The harness is the interactive surface |

### Scripts, fixtures, models, proofs

| Component | Size | Decision | Why |
|---|---|---|---|
| `scripts/gate`, `release*`, `writfold_*.py`, `tauten*`, `lean_bindings.py`, `mutant_cones.py`, `rfc_frontmatter.py`, `toml_subset.py`, `unit_tests.py`, `kb_timing.py` | 5,300 | keep | The gates and the release |
| `scripts/vocabulary-interop` | 365 | **delete** (#488) | Compares the removed exports with pySHACL |
| `scripts/instance-replay`, `scripts/instance_replay/` | 1,568 | keep | Differential test of the binary against `proofs/Calculus` for the vocabulary, which stays |
| `scripts/kb_shape.py` | 22 | **delete** (#495) | No caller |
| `fixtures/vocabulary-interop` | 202 files, 2,286 | **delete** (#488) | As the script |
| `fixtures/kb`, `guard-conformance`, `vocabulary-grammar`, `vocabulary-wf`, `instance-replay`, `harness`, `vale`, `model-gate`, `receipt-validity` | 578 files | keep | Each has a test that reads it, or a milestone in flight |
| `fixtures/plyrune`, `fixtures/crawl` | 5 files | owner question (#498) | |
| `spec/` (KbWrite, KbWriteGated, KbRepair, RunGraph, RunGraphRevision, Loop, Invocation, ExitBinding, NativeRead, NativePacket, and the harness models arriving) | 112 files, 4,091 | keep | One model per real protocol. No cut removes a protocol |
| `proofs/Calculus` | 46 files, 9,184 | keep, minus `Execution.lean` (490) | |
| `proofs/Writfold` | 144 files, 32,645 | keep, minus `Conform/Execution.lean` (150) | |
| `laws/laws.toml` | 676 rows (239 links, 232 outs, 108 locals, 38 words, 24 sorts) | keep; rows change only as the table above says | |
| `qualification/`, `docker/`, `compose*.yaml`, `toolchains.lock.json`, `tauten-baseline.json` | | keep | The gate's inputs |

### Documents

| Component | Size | Decision | Why |
|---|---|---|---|
| `docs/guide/watch.md` | 622 | **delete** (#487) | |
| `docs/guide/export.md` | 90 | **rewrite** for the single export (#489) | |
| `docs/guide/agents.md`, "The execution view" | a section | **delete** (#492) | |
| the other guides | 13,300 | keep; references to removed things go with each cut | |
| `docs/rfcs/` | 123 files, 40,364 | keep every text | An RFC whose feature is removed reads `implementation: removed` with a dated line: the five watch RFCs, the vocabulary standards profile, the execution vocabulary view |
| `docs/writfold/kb-v1-design.md`, `docs/guide/changes.md`, `decision-sites.md`, `cleanup-2026-12.md` | 4,282, 594, 523, 58 | **freeze** as history; one short current `design.md` ([#497](https://github.com/writfold-dev/writfold/issues/497)) | As-built upkeep on every change, for readers who do not exist yet |
| `mission.md`, `status.md`, `AGENTS.md`, `aeneas.md`, `quality-gate.md`, `laws.md`, `entities.md` | | keep; dated lines for the cuts | |
| the website | four pages name `watch` | change the copy ([#491](https://github.com/writfold-dev/writfold/issues/491)) | |

## The target shape

### Crate map

```text
kernel        writfold-core
domain        writfold-domain
adapter       writfold-sources   writfold-runtime
composition   writfold-kb        writfold-harness
presentation  writfold-app       writfold-harness-view
application   writfold           writfold-agent
tool          writfold-xtask
```

Eleven members, down from twelve. `writfold` imports `writfold-app` only,
and its dependency graph holds no terminal library. `ratatui` leaves the
workspace when the inspector console goes (#494), if #453 has not chosen to
keep a widget.

### Core verb surface

`writfold kb <verb>`, 35 verbs and `hook`:

```text
read      brief context why status find impact path uses timeline
sources   stale repos index check lint init cite checker
runs      runs resume delta checkpoint record observe propose proposals
work      plan gate deliver handoff
policy    policy guard hook
agents    agent inspect|prepare
kinds     vocab catalog
out       export
```

### The single export

```text
writfold kb export [--run ID] [--project P] [--repo DIR]
```

One JSON document, schema `writfold-export/2`, with a `parts` list. Each
part is the unchanged `--json` answer of one verb, with its argument list
and exit code: `runs --plan`, `plan status --gates`, `gate status`,
`timeline`, `resume`, `guard status`, `stale --cached`, `brief`. These are
the eight answers the viewer read, so anything it could draw, an agent can
draw. A refused part stays in its place with its refusal. The process exit
is the worst part's, by the order `kb check` already uses. Read-only; it
starts no checker. JSON only: every verb already speaks it, and a TOML
writer would be new code for the same facts. No polling mode: a renderer
runs the verb again.

Any verb's own `--json` remains the way to ask one question. The export is
the way to ask for the picture.

## Order and collisions

Milestone [Simplification](https://github.com/writfold-dev/writfold/milestone/87)
runs beside Harness 1 and closes before Harness 2 starts, so the provider,
`edit` and `run` are built on the smaller tree.

1. **#487** `watch` and `writfold-tui`. No kernel, no `laws/`, `proofs/`,
   `spec/` or harness crate. Starts now. Tag `main` as
   `pre-simplification-2026-12-18` first.
2. **#488** the standards exports. Code, tests, fixtures and guides now;
   its two sort-row edits after the formalization branches.
3. **#489** the single export, after 1 and 2.
4. **#491** the website copy, with 1.
5. **#492** the execution view, after the formalization branches.
6. **#494** the inspector console, after #453.
7. **#495** verb trims.
8. **#496** earlier-format readers, after the formalization branches and
   the Receipt validity milestone (#432, #433).
9. **#497** history pages.

Work in flight on 18 December that these must not cross:

| Branch | Touches | Rule |
|---|---|---|
| `harness/tla-models` | `spec/`, the direction RFC | No cut edits `spec/` |
| `harness/lean-policy` (merged as #493), `harness/lean-effects` | `laws/laws.toml`, `laws/laws_page.py`, `proofs/Calculus.lean`, `proofs/claims.toml`, `proofs/Extracted`, `crates/writfold-core/src/native` | Edits to `laws/`, `proofs/` and `laws/core_mutants.py` (#488's two rows, #489's one, #492, #496) wait until both are on `main` |
| `agent/witness-controls` (#452) | `native::effect`, the witnessed-turn RFC | No cut touches `native` |

`docs/rfcs/README.md` (one registry row per RFC) and `AGENTS.md` are edited
by several branches; conflicts there are one line and are resolved by
keeping both.

## Parked

Closed by this decision, not on their merits. Each returns only as a new
RFC that names a consumer.

- PROV export, `kb export --prov` ([#273](https://github.com/writfold-dev/writfold/issues/273)).
- Vocabulary import and further derived targets: JSON Schema, LinkML,
  JSON-LD ([#337](https://github.com/writfold-dev/writfold/issues/337)).
- A source-pinned OKF 0.3 reading edition ([#425](https://github.com/writfold-dev/writfold/issues/425)).
- A disposable file view of context ([#426](https://github.com/writfold-dev/writfold/issues/426)).
- The RDFS and SHACL Core projection itself (#330), with its comparison
  harness: the last tree with it is the tag
  `pre-simplification-2026-12-18`.
- `writfold watch`: the same tag.

The milestone "Portable knowledge views" is closed;
[#424](https://github.com/writfold-dev/writfold/issues/424) (mapping existing
ADRs in) moved to Later unchanged.

## Compatibility and reversibility

None is owed (owner, 18 December 2026). What a setup could notice:
`writfold watch` and three `kb export` flags are gone; `kb export` prints a
different document; `kb agent view` and `kb match` are gone; filings in
shapes that only an earlier development release wrote read as invalid.
Record formats, citation tokens and schema names of everything that stays
are unchanged, and the prototype's KB layout is still read.

Reversal is a checkout of the tag. Nothing removed here holds state: the
viewer and the exports were derived from the records, which do not change.

## Alternatives

- **Keep `watch` for people who use Core alone.** They are served by one
  export and an agent that draws it, at a cost of one small module instead
  of twenty thousand lines and a terminal library in the Core binary.
- **Keep the SHACL export as the one export.** It carries the vocabulary
  and the asset graph, not runs, plans, gates or receipts, which is what a
  person wants to see. Rejected.
- **Make the execution view the export.** It answers edge questions over
  one run under its own laws. A bundle of the verbs' answers needs no laws
  and shows more. Rejected.
- **Remove the user vocabulary, catalogs, proposals, checkers, stores or
  the receiver.** Each is a KB verb the mission's Core keeps, and several
  are what the sites evaluate. Not removed; the vocabulary and catalogs are
  put to the owner in #498 with their sizes.
- **Rename `writfold kb <verb>` to `writfold <verb>`.** Every guide, the
  plugin and the harness's `kb` tool say `kb`. Not now; put to the owner.

## Decision log

- 2026-12-18: Owner decision: treat this as a rewrite toward the vision.
  Writfold has no users, so no backward compatibility is guaranteed. The
  terminal view of run progress is no longer needed because the harness is
  the interactive surface; one export that hands an agent JSON to render is
  enough for people who use Core alone; the many standards exports are
  excess; remove the clutter accumulated along the way.
- 2026-12-18: Audit taken on `main` at `b73f1713`; the tables above are its
  result. Accepted under the owner's accept-by-default rule and the blanket
  approval given the same day. The owner reviews, amends or rejects
  afterwards. The second-wave removal of the execution view (#492) is the
  one cut the owner did not name that deletes proved laws; it is sequenced
  late so that it can be struck first.
- 2026-12-18: Closed as parked: #273, #337, #425, #426. Milestone
  "Portable knowledge views" closed; #424 moved to Later.
- 2026-12-18: The single export landed (#489). Each part runs its verb as
  `writfold kb <verb> --json` would, inside the process, and keeps its
  stdout byte for byte; a part that printed no JSON carries `answer: null`
  and its words as `refusal`. The worst exit uses `check::severity`. The
  issue's sketch had a top-level `kb` object; it is left out, because every
  answer's own trailer already carries its `kb` pin and the path would make
  the document machine-specific.
