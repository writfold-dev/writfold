---
rfc: "2026-12-02-ontology-citations"
title: "Citations of the vocabulary: a pinned reference to a kind, a field, a state or an edge"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-02
updated: 2026-12-02
issue: "https://github.com/writfold-dev/writfold/issues/305"
milestone: "v0.6.0-dev.48"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Citations of the vocabulary

Part of rung 3 of the [ontology ladder](2026-12-02-ontology-ladder.md). A
decision can cite a record today and read `changed` when that record
moves. It cannot cite the vocabulary: "we retire this service along the
`deprecated -> retired` edge, which needs the decommission gate" is prose,
and nothing notices when the edge loses its gate. This RFC adds one
reference string for a declaration or a part of one, and one citation kind
that pins it. It extends
[vocabulary expressiveness](2026-12-01-vocabulary-expressiveness.md) and
changes none of its keys.

## Proof obligations (calculus first)

The Lean is a sketch, not compiled.

- **Calculus** (`proofs/Calculus/Referent.lean`,
  [#305](https://github.com/writfold-dev/writfold/issues/305)):

  ```lean
  inductive Pinned | same | differs | unread
  def cited (res : Resolution ρ) (whole : Bool) (pin : ρ → Pinned) (elsewhere : Bool) : Verdict :=
    match res with
    | .one r => match pin r with | .same => .fresh | .differs => .changed | .unread => .unverifiable
    | .ambiguous => .unverifiable
    | .none => if !whole then .unverifiable else if elsewhere then .renamed else .gone
  ```

  `res` is law R's resolution of the cited name. `whole` is whether the
  vocabulary directory of that sort was read whole. `elsewhere` is whether
  exactly one declaration of the same sort has the cited body under
  another name. For a part (a field, a state, an edge, an end), `res` is
  the part inside its declaration and `whole` is whether that declaration
  read, so a part missing from a declaration that read is `gone`.
- **Theorems:**
  - `cited_gone_needs_whole`: `cited res w p e = .gone → w = true ∧ res = .none`.
  - `cited_ambiguous_unverifiable`: `cited .ambiguous w p e = .unverifiable`.
  - `cited_fresh_iff`: `cited res w p e = .fresh ↔ ∃ r, res = .one r ∧ p r = .same`.
  - `cited_told_names_one`: `cited res w p e = .changed → ∃ r, res = .one r ∧ p r = .differs`.
- **Kernel:** `verdict::declared(found: Found, whole: bool, pinned: Pinned,
  elsewhere: bool) -> Verdict` in `crates/writfold-core/src/verdict.rs`,
  reached through a new `Observed::Declared`. `Found` is one, ambiguous or
  none; `pinned` is the pin of the one found. Link theorem
  `declared_implements`, in `proofs/laws.toml` in the same commit.
- **Mutants:** `partial-is-gone` breaks `cited_gone_needs_whole`;
  `ambiguous-takes-first` breaks `cited_ambiguous_unverifiable`;
  `unread-is-changed` breaks `cited_told_names_one`.
- **Laws it is subject to:** law R (the name is resolved, never guessed),
  law U (`gone` is an absence, so it needs the whole), and law P unchanged:
  a vocabulary citation that is not fresh does not ground a checklist row
  (`answers_needs_ground`).
- **Tested and unproved:** the `def` digest and its canonical JSON; reading
  and writing the token; the cite edge in the index; the rows of `stale`,
  `uses` and `context`; the `kb lint --records` diagnostics. A test fails
  when the call to `verdict::declared` is removed from `stale`.
- **Referent:** the declaration (or its part) that `id=` resolves to in
  the KB at the pin the trailer names, chosen by `resolve::scoped`.
- **Universe:** the vocabulary directory of the cited sort. A file there
  that did not read is the remainder; with a remainder the word is never
  `gone`.
- **Site:** `kb stale` and every read that shows a citation's verdict.
  What it cannot decide reads `unverifiable`, which no checklist takes as
  ground.

No new printed word: `fresh`, `changed`, `renamed`, `gone` and
`unverifiable` are the shipped `Verdict` words (`verdict.rs`). `renamed`
keeps its meaning, the same content under another name. The design report
used `moved` for that case; `moved` already means the same content at
other lines of the same file, so it is not reused.

## Motivation

What exists, at `main` `0e069a97`:

- **The token.** `⟦cite key=value …⟧`, with bare or double-quoted values
  (`crates/writfold-sources/src/citations.rs`, `citation_fields.rs`).
- **Four kinds judged against Git or the index:** `code`, `gate`, `record`
  and `proposal` (`BUILT_IN`, `stale/kinds.rs`). Any other kind is judged
  by its declaration under `.writfold/sources/` (a lifetime, immutable, or
  an external checker), or by `seen + ttl` when it has none.
- **An instance is citable.** `⟦cite kind=record
  path=inventory/assets/harbor-api.json state=active⟧` reads `changed` when
  the state differs, `gone` when the record is, and `unverifiable` when the
  record has no status (`stale/mod.rs`, `other`).
- **Mentions** are ID-shaped runs with eight typed prefixes (`ev:`, `rel:`
  and the rest; `parse/mention.rs`). A purely alphabetic word is never a
  mention, so `service` in prose is not a reference to the kind.
- **Edges may end outside the records**: `code:<repo>:<path>` is a node
  (`parse/cite.rs`, `target`).
- **`cite make --kind K key=value…`** prints a token for a checked kind
  through its checker.

What is missing is a way to name a declaration at all, and a verdict for
it. The fifth motivating case of the expressiveness RFC (a plan that
notices the vocabulary moving under it) needs both.

## Behaviour

**Planned; none of this is built.** Outputs below are illustrative shapes.

### One reference string

`VRef` and `VocabCite` are on the
[reference page](../writfold/vocabulary-grammar.md#citations).

| What is cited | Reference |
|---|---|
| a kind, a relation, a lifecycle | `kind:org/team`, `relation:owned-by`, `lifecycle:service` |
| a field of a kind | `kind:service#field:latency_budget_ms` |
| a state, an edge of a lifecycle | `lifecycle:service#state:deprecated`, `lifecycle:service#edge:deprecated->retired` |
| an end of a relation | `relation:owned-by#end:to` |
| an asset | its ID, or `kind=record path=… state=…` (shipped) |
| a relationship | `rel:<stem>`, or `kind=record path=inventory/relationships/<stem>.json` (shipped) |

- The sort word is the TOML name key. `relation:` is a declaration; the
  shipped `rel:` is one relationship record.
- The same string is the target of `kb uses` and `kb context`.

### The citation

```text
$ writfold kb cite make --kind vocab id='lifecycle:service#edge:deprecated->retired'
⟦cite kind=vocab id=lifecycle:service#edge:deprecated->retired def=9a41c0e2b7d35f10 seen=2026-12-02T10:00Z⟧
```

- `id=` is the key that `ticket`, `ev` and `proposal` citations already
  use for a thing in the KB.
- `def=` is the pin: 16 hexadecimal digits of SHA-256 over the canonical
  JSON of the cited entity in the normal form of
  [#296](https://github.com/writfold-dev/writfold/issues/296). A whole
  declaration includes its description and what it inherits; a part
  includes only that part, so editing a kind's description does not move a
  citation of one of its fields.
- It is written only by `cite make`; nobody computes a digest by hand.

### What `kb stale` says

Judged at the KB pin the trailer names, with no Git spawn and nothing
stored.

| The vocabulary now | Verdict |
|---|---|
| the name resolves to one declaration with the same `def` | `fresh` |
| it resolves and the `def` differs | `changed`, with what differs |
| the declaration is there and the cited part is not | `gone` |
| no such name; exactly one declaration of that sort has the cited body | `renamed→<new name>` |
| no such name, and the directory was read whole | `gone` |
| no such name, and a file of that sort did not read | `unverifiable` |
| two candidates | `unverifiable` |

```text
$ writfold kb stale
cite vocab:lifecycle:service#edge:deprecated->retired [changed] at kb@4ba5227faf95 needs gate:decommission → none @proposals/decision/2026-12-02-retire-harbor-api/proposal.md:14 !changed
```

### What `kb lint --records` reports

`lint` reports what never resolved; `stale` reports what resolved once and
has since changed. In the shipped diagnostic form:

```text
error[ref.undefined]: kind "sevice" is not declared
 --> harbor/STATUS.md:12:24
   |
12 | See ⟦cite kind=vocab id=kind:sevice def=3f9c1a2b77e01c22⟧.
   |                        ^^^^^^^^^^^ no .writfold/vocabulary/kinds/sevice.toml
   = help: did you mean `kind:service`?

error[ref.undefined]: lifecycle service has no edge "active -> retire"
 --> proposals/decision/2026-12-02-retire-harbor-api/proposal.md:14:31
   = note: its edges are planned -> active, active -> deprecated, deprecated -> retired; on the record: active -> retired

error[value.form]: `id` is not a vocabulary reference
   = help: write id=<kind|relation|lifecycle>:<name>[#field:KEY|#state:WORD|#edge:A->B|#end:from|#end:to]
```

### What an existing setup can notice

- `vocab` becomes a built-in citation kind. A KB that declares
  `.writfold/sources/vocab.toml` today may do so (only the four built-in
  kinds are refused there); once `vocab` is built in, `kb lint` refuses
  that file. No such KB is known.
- The index's extractor version moves, so the index is rebuilt once.

## Design

- **The graph.** `parse/cite.rs::target` gains a `vocab` arm that returns
  `<sort>:<name>`, so the citation is an edge to a vocabulary node, and
  `kb uses kind:service` answers from the `edges` table like any other
  target.
- **The pin.** The digest is over the normal form, not the file's bytes: a
  reordered key or a comment does not move it, and a change in an ancestor
  that reaches the cited kind does.
- **The verdict.** `stale` resolves the name with `resolve::scoped`,
  computes the pin and `elsewhere`, and asks `verdict::declared`. The
  cached-verdict path is unchanged.
- **Typed mentions** (`kind:service` in prose) are the unpinned, inferred
  form. They are not in this RFC and stay in Later.

## Compatibility and reversibility

The token grammar is unchanged. An older binary reads `kind=vocab` as a
time-based kind and never ages it without `ttl=`, so it fails open on
staleness: roll the binary first. A newer binary reading a KB with no such
token does nothing new. Reverting leaves the tokens in the text as
undeclared-kind tokens, which is what they are to an older binary.

## Alternatives

- **Cite the file** (`kind=record path=.writfold/vocabulary/…`). Records
  are indexed documents; a definition file is not one, and a file pin
  moves on a comment and does not move when an ancestor changes.
- **A code citation into the KB repository.** Line-based: adding a state
  above the cited edge reads `moved`, and removing a `[needs]` line
  elsewhere in the file reads `fresh`.
- **No pin, a mention only.** Then nothing says the declaration changed
  since it was relied on, which is the case to be caught.
- **A checked kind with an external checker.** The checker protocol is a
  process per kind; the vocabulary is already loaded in the same process,
  and the decision belongs in a proved kernel.

## Evidence and tests

`scripts/release claims` for #305. For
[#306](https://github.com/writfold-dev/writfold/issues/306): a citation of
an edge read as each of the seven rows above, including `gone` never
printed when a file failed to read. For
[#307](https://github.com/writfold-dev/writfold/issues/307): a golden
diagnostic per message. An older binary reading a new token (fixture).

## Rollout

| Milestone | Issue | Ships |
|---|---|---|
| dev.47 | #296 | the normal form the pin is taken over |
| dev.48 | [#305](https://github.com/writfold-dev/writfold/issues/305) | `Calculus.cited`, `verdict::declared`, one claims run |
| dev.48 | [#306](https://github.com/writfold-dev/writfold/issues/306) | `cite make --kind vocab`, the graph target, `stale` |
| dev.48 | [#307](https://github.com/writfold-dev/writfold/issues/307) | `lint --records`, `uses` and `context` over references |
| dev.48 | [#308](https://github.com/writfold-dev/writfold/issues/308) | docs and `changes.md` |

## Unresolved questions

None before acceptance. For the owner to amend: question 5 in
[#320](https://github.com/writfold-dev/writfold/issues/320) (a fifth
judged kind `vocab` with `id=` and `def=`; default: yes).

## Decision log

- 2026-12-02: drafted at the owner's request to write the ontology ladder
  into RFCs and formal reference documents. Accepted under the standing
  acceptance of 21 November 2026. Against the design report: the
  rename case reads `renamed`, the shipped word, not `moved`; typed
  mentions are left out of #307; and the collision with a declared
  `.writfold/sources/vocab.toml` is recorded.
- 2026-12-02 (#333): implementation marked `complete`, checked against
  `main` at `0877962c` (v0.6.0-dev.52). #305 to #308 shipped in dev.48,
  with #323 and #325 as follow-ups in dev.50 and dev.51. Exercised by
  `crates/writfold-kb/tests/vocab_cite.rs` and the drift stage of
  `docs/guide/recipes/ontology-journey.sh`. Typed mentions stay out of
  scope (Later), as decided above.
