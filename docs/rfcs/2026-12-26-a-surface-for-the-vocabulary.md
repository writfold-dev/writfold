---
rfc: "2026-12-26-a-surface-for-the-vocabulary"
title: "A surface for the vocabulary: the schema languages studied, the candidate, and the experiment that decides between it and the TOML"
status: draft
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-26
issue: https://github.com/writfold-dev/writfold/issues/1733
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-rules-over-records"
  - "owner: the experiment of this RFC is run, or the question is left at the TOML"
---

# RFC: A surface for the vocabulary

Beside [rules over records](2026-12-26-rules-over-records.md), whose first
page shows eight cases in today's TOML, a fuller TOML, Alloy 6 and the
candidate of this RFC. That page is the reading test for a person. This RFC
is the rest: what each language studied does well, what a surface of our
own would be and cost, and how to find out with models and not by taste
whether it should replace the TOML. Neither side carries the burden of
proof alone, and a rewrite is not counted against a side.

## Summary

- **Three things are kept apart.** The *abstract syntax and its meaning*:
  the normal form of a vocabulary and the formula of a rule, proved, one,
  and the same under every surface. The *surface*: a reader, a printer,
  diagnostics, a formatter and colouring. And *where it applies*: the
  vocabulary and its rules, and nothing else under `.writfold/`.
- **A candidate is specified**: declarations in the shape of a typed record
  (as TypeScript, Prisma and EdgeDB's schema write them), rules in the shape
  of Alloy's quantified formulas, with words where Alloy has symbols. One
  way to write each thing.
- **The reader need not be trusted.** Each file that is read is printed
  back from what was understood and compared, token by token, with what was
  written; a file that does not come back the same is not read. What is
  proved is the printer and the comparison, not the parser.
- **The experiment decides.** Three tasks (write, repair, read), three
  notations, at least four models of two sizes, answers scored by running
  them. The rule for the decision is fixed before it is run. It needs a
  provider and a prototype reader, about two days and about 2,900 short
  calls.
- **The first step is useful whichever way it goes**: `kb vocab print`
  prints any vocabulary in the candidate notation, on one page. It is also
  the translator.

## What is judged

1. **What a model does with it**: writes a declaration or a rule from a
   sentence, repairs one from the tool's error, reads one and says what it
   forbids. Counted, not judged by eye.
2. **What a person reads**: the page in the other RFC.
3. **Diffs and merges**: what two writers adding two things do to each
   other.
4. **What it costs to own**: reader, printer, formatter, colouring,
   diagnostics with a place, and the proofs that go with them.
5. **What it can say** that the other cannot.

## The languages studied

Read from their documentation and papers. *Fetched* where a page was read
on 26 December 2026; the rest is from memory and is marked.

| Language | Read at first sight | Says what we cannot | Its cost here | What is taken |
|---|---|---|---|---|
| **Alloy 6** (*fetched*: the Alloy 6 page) | A signature is a set, a field is a relation, `one`, `lone`, `some`, `set` are how many. A fact is a sentence with `all`, `some`, `no`. Very little syntax | A join `.`, a closure `^`, a quantifier over any set; `var` and `always`, `eventually` over traces | It is a model finder: it searches for instances within a scope, by SAT. Integers have a bit width, strings are atoms, and `check` is "no counterexample up to N" | The logic (first-order with closure) as the core; multiplicity words on a relation; quantifiers over a set. Not the search, the scopes, the integers, `var` (a lifecycle is decided on its table, exactly) |
| **Forge** (*memory*: Brown University's teaching language, on Racket) | Alloy with sharper errors and levels: a restricted first language, then relations, then time | The idea that a language can be staged, the first stage with no joins | An academic tool, not embeddable | Staging: properties first, then one rule shape, then formulas |
| **Soufflé** (*memory*) | `.decl edge(a: Node, b: Node)`, then rules `path(a, b) :- edge(a, c), path(c, b).` Typed, so a misspelled relation is an error | General recursion, aggregates, compiled joins | A compiler to C++; two-valued; a rule is read right to left through its variables | Declared, typed relations (the read's point on typos is right: a typed rule language does fail loudly). Not general recursion: no rule found needs it |
| **Cedar** (*fetched*: arXiv 2407.01688) | `permit(principal, action, resource) when { … }`: one sentence shape, no loops, no recursion | Policies analysed by a solver | Small on purpose | The method: a Lean model, the Rust tested against it at random; a parser tested by round trip. Writfold goes one step further for kernels (the Rust is extracted and proved) and can take Cedar's method for the reader |
| **CUE** (*memory*) | A value and its constraint are the same thing; structs are closed | Unification of constraints from several files | Implemented in Go; the Rust crates bind to it | Nothing new: "a declaration only withholds" is the same idea, and it is a law here |
| **Dhall** (*memory*) | A typed, total configuration language: no recursion, always ends | Functions and imports | A Haskell implementation and a slow Rust one; it is about values, not about records and links | Total by construction, which the core is |
| **TypeQL** (TypeDB 3, *memory*) | `entity service, owns locator, plays dependency:dependent;` and `relation dependency, relates dependent, relates dependency;` with `@card(0..1)` | Relations with named roles and more than two ends | A server; no embedding | Cardinality on a role, in words |
| **Prisma schema** (*memory*) | `model Service { id String @id  owner Team @relation(...)  tags String[]  note String? }`. A field is a line; `?` is optional, `[]` is a list | Nothing we lack | Tied to its generator | `?` and one line per field: the most widely seen schema notation there is |
| **EdgeDB (Gel) SDL** (*memory*) | `abstract type Workload { required owner: Team; multi depends_on: Workload; }`, `type Service extending Workload`, `constraint exclusive` | Links as fields with `multi` and `required`; several parents; computed links | A database | `abstract`, `extending`, a link as a typed field; several parents are possible and declined here for want of a case |

**What of Alloy's meaning carries over.** Alloy asks "is there an instance,
within this bound, in which the facts hold and the assertion fails?" and
answers by search. Writfold has the instance already: the KB. Evaluating a
formula on a given instance is what Alloy's own evaluator does on an
instance it found, and it is polynomial for a fixed formula. So the logic
carries over whole and the analysis does not: no scopes, no `run` and
`check`, and no "within a bound of 5", since the answer is about all the
records there are. One thing carries over that is easy to miss: Kodkod, the
engine under Alloy, takes a *partial instance*, a lower and an upper bound
for each relation. A KB with unread files is exactly that, and it is where
the third value comes from.

## The candidate

### Abstract syntax (proved, one)

Nothing new: the [normal form](../writfold/vocabulary-grammar.md#the-normal-form)
(`writfold-vocabulary/1`: kinds with their fields, relations with their
ends and counts, lifecycles) and the formula of
[rules over records](2026-12-26-rules-over-records.md#law-q-what-can-be-asked-and-what-an-answer-means).
Every proof is about these. A surface is a reader into them and a printer
out of them.

### Surface

```ebnf
Module    ::= Decl*
Decl      ::= "abstract"? "kind" Name ( "is" Name )? Text? "{" Member* "}"
            | "extend" "kind" Name "{" Member* "}"
            | "relation" Name ":" Ends Text? ( "{" Prop* "}" )?
            | "lifecycle" Name "{" Change* Mark* "}"
            | "rule" Name Text? ":" Formula
Member    ::= "lifecycle" Name
            | Key "?"? ":" Type ( "via" Name )?        /* via: the relation this ref makes (#1725) */
Type      ::= Base ( "|" "null" )?
Base      ::= "text" | "bool" | "date" | "datetime" | "duration"
            | "int" ( Int ".." Int )?
            | Text ( "|" Text )*                       /* one of these words */
            | Name ( "|" Name )*                       /* a record of one of these kinds */
            | "list" "of" Base
Ends      ::= Pair ( "," Pair )*
Pair      ::= Name ( "|" Name )* "->" Name ( "|" Name )*
Prop      ::= "acyclic" | "lifecycle" Name
            | ( "one" | "some" | "at most one" ) ( "source" "per" "target" | "target" "per" "source" )
Change    ::= State "->" State ( "on" "record" )? ( "needs" "gate" Name )?
Mark      ::= "final" State+ | "never" State "->" State
            | State "->" State "through" State | "all" "reach" "final"
Formula   ::= ( "all" | "some" | "no" ) Binder ( "," Binder )* "|" Formula
            | Formula ( "and" | "or" | "implies" ) Formula | "not" Formula | "(" Formula ")"
            | Term ( "=" | "!=" | "<" | "<=" | ">" | ">=" ) Term
            | Var "is" Name | Var "has" Key
            | Var Name Var                             /* a live link: s depends-on d */
            | Var "reaches" Var "over" Name ( "not" "through" Name )?
Binder    ::= Var ":" ( Name | Var "." Name )          /* a kind, or the far ends of a link */
Term      ::= Var "." Key | Text | Int | Word
```

Rules of the notation, each there for a reason found in the study:

- **One way to write each thing.** No optional commas, no second spelling,
  one order of members. The printer's output is the only form, so a
  formatter is the printer, a diff is about meaning, and the check of the
  reader below is exact.
- **Words, not symbols, in rules**: `and`, `implies`, `reaches … over`,
  `at most one source per target`. Alloy's `^`, `.` between relations and
  `lone` are the part of it a person without logic training does not read.
- **A name may hold a hyphen** (`depends-on`), since the names that exist
  do; there is no subtraction.
- **Every quantifier names a kind** or the far ends of a link from a record
  already named. A rule with no universe cannot be written.
- **Nothing computes.** No functions, no variables beyond the quantifiers,
  no imports, no arithmetic. It is a notation for the normal form.
- A file is a module; a folder of files is the vocabulary. One declaration
  per file remains possible, and is what a team with many writers should
  do for the reason in *Diffs and merges*.

### What a surface needs, and who has it today

| Need | TOML today | The candidate |
|---|---|---|
| A reader with a place for every fault | `defs/` and `vocab/decl*`, about 4,500 lines with the semantic passes | a recursive descent reader, estimated 600 to 800 lines; the semantic passes stay (they work on the declarations, not the text) |
| "Did you mean" | has it, on names | the same pass |
| A printer | `kb vocab --json` only | new, about 250 lines; it is `kb vocab print`, the formatter and half of the reader's check |
| Colouring in the harness | the TOML table of `writfold-syntax` | one more table there |
| An editor | every editor colours TOML | none: a plain-text file until someone writes a grammar file |
| Citations of the vocabulary | `kind=vocab id=kind:service#field:env`, by the normal form | unchanged: the token names a declaration, not a line |
| The grammar page held to the reader by a test | has it | the same test, on the new grammar |

### Where it applies, and where not

**The vocabulary and its rules only.** Records stay data (JSON and front
matter). Gates, flows, plans, guard rules, delivery modes, tools, agent
profiles and harness settings stay TOML.

The reason is what each says. The vocabulary says *what things are and
what must hold of them*: nested, typed, with names that refer to each
other, and formulas. The others say *what to run and when*: a command line,
a timeout, a list of paths. For the second kind a key and a value is the
natural form and a language buys nothing. The line is the one between a
database's schema and a server's settings file, which nobody finds odd.

Would one notation for everything end the split? It would trade it for a
larger one: every definition schema rewritten, for files that are
flat, and the harness's guard rules, which name operations and must keep
doing so, drawn into a grammar about records. The split that hurts today is
not between two files; it is inside one file, where a string holds a small
language.

**The string grammars inside the TOML**, which the read counts against it.
Checked: of its six examples, four are in definition files (a plan step
`"converge: unit review loop=attempt max=5"`, a tool line `"gh pr comment:
mode=pr-comment body=--body,-b"`, a lifecycle edge `"deprecated ->
retired"`, a relation pair `"repo -> repo"`), one is a command-line argument
(`--field pg_version:integer=15`) and one is `find --where`'s expression
inside a gate's `argv`. The claim is true, and its cause is half the one
given: the reader refuses inline tables and nested arrays, so an edge
cannot be `["deprecated", "retired"]` inside a list; but `"a -> b"` was
also chosen because it reads better than a table, and a formula has no TOML
form under any reader. The two in the vocabulary go with the candidate. The
plan step and the tool line are the worst of them and are outside this RFC:
they are named in the tracker as a follow-up of their own.

## The reader: trusted, proved, or checked each time

A reader that misreads a file in silence is the fault that matters: it
would hand the proved kernels a vocabulary nobody wrote. Three ways to be
safe from it:

1. **Trust and test**, as the TOML reader is today and as Cedar's parser
   is: tested against the grammar page, round trips on generated input,
   fuzzing for crashes.
2. **Prove the parser** through Aeneas. Possible for a small recursive
   descent parser over bytes; the statement worth having, "it accepts
   exactly the grammar and returns the tree the grammar gives", is a long
   proof, and every change to the grammar reopens it.
3. **Check each reading.** After a file is parsed, print the tree in the one
   canonical form and compare the tokens of the print with the tokens of
   the file (comments and layout apart). Equal: the file says what the tree
   says. Not equal: the file is not read, with the first token that
   differs. The parser is then outside what is trusted. What is trusted is
   the lexer, and what is proved is small and stable:
   - `print_total`: every tree has a print;
   - `print_injective`: two trees with one print are one tree, so the
     tokens of a file that was accepted name exactly one tree;
   - `read_is_printed`: a module is accepted only if its tokens are the
     tokens of the print of its tree.

This RFC takes the third, with the first's tests kept. "One way to write
each thing" is what makes it possible.

**No silent reading of a broken file** is not the reader's law but the
loader's, and it holds as it does today: a module that is not accepted is
unread, the directory's flag goes down, and everything it could have
decided is `unknown` (law U; the per-directory flags and `Hides` of
[#1660](https://github.com/writfold-dev/writfold/issues/1660)). One cost
grows with any notation that holds several declarations in a file, the
fuller TOML as much as the candidate: a fault anywhere in the file hides
every declaration in it, where today it hides one. The reader does not
recover and guess the rest.

## Diffs and merges

Measured for the many-writers design with `git merge-tree` (Git 2.53): two
writers who each add a file never conflict; two who each append to the end
of one file always do. So two agents adding two kinds conflict in a module
file, in either notation, and do not with one file per name. A vocabulary
changes rarely and under review, so a conflict there is a small cost, and
the one-file-per-name layout stays allowed. This criterion does not
separate the candidate from the fuller TOML; it separates both from today.

## The experiment

Not a benchmark pilot of the product: a test of three notations, small
enough to run in a day. The risk is taken as the thing to test: a
notation of our own is one no model has seen, and it competes with one
every model has (TOML). The candidate is built near notations models have
seen a great deal of (typed records; Alloy's quantifiers); whether that is
enough is the question.

**Arms.** T: today's files and query gates. F: the fuller TOML with the
rule shape. C: the candidate. A fourth arm, C with Alloy's own symbols for
the rules, tests whether the words help or hurt.

**Material.** For each arm one reference page of the same length (about 80
lines) with one worked example from another domain, and nothing else. Two
domains: the harbor estate of the guides, and one the reference does not
show (the crates of a workspace and the decisions that govern them).

**Tasks**, each scored by running the answer, not by reading it:

| Task | Items | Scored by |
|---|---|---|
| Write: a sentence, write the declaration or the rule | 12 a domain: 4 kinds with fields, 4 properties or shapes, 4 rules across a link | the answer is loaded and run on six small KBs whose verdicts are known |
| Repair: a file with one planted fault and the tool's own message; fix it | 8 a domain: a misspelled name, a wrong multiplicity, a missing quantifier's kind, a field of the wrong type, … | loads, and runs right, in one try; in two |
| Read: a rule and five small KBs; say which break it and which record breaks it | 10 a domain | the verdicts against the evaluator's |

A rule that an arm cannot say at all (T on a rule across a link) is scored
as such, in its own column, and not as a model's failure.

**Models.** At least four, two small and two large, from two providers,
each in a fresh context, each item five times.

**Counted.** First-try success; success in two tries; output tokens; for
the read task, wrong verdicts and wrong witnesses.

**The rule for the decision, fixed now.** The candidate replaces the TOML
for the vocabulary if, on every model: its first-try success on write and
on repair is within three points of the better TOML arm or above it; its
read accuracy is not lower; and its output tokens on write are not higher.
If it fails on the small models only, the answer is the fuller TOML. If the
arm with Alloy's symbols beats the arm with words, the symbols are taken.

**What running it needs.** A prototype reader and evaluator for F and C
(Python, about 400 lines, outside the repository; T runs on the released
binary), the two reference pages, the items, and a provider: 3 arms × 60
items × 4 models × 5 runs is 3,600 calls for the main arms less the items T
cannot say, about 2,900, each under 2,000 tokens. About two days of work
and a small bill. The items and the references are written by one agent and
checked by another that has not seen the candidate's design, so that the
sentences do not lean towards one notation.

## Translation

`writfold kb vocab print [--to DIR]` prints the vocabulary from its normal
form in the candidate notation: to the terminal as one page, or as module
files. It reads the TOML as today and decides nothing, so it can ship
before anything else in this RFC and is useful at once as the page a person
reads. When and if the reader lands, the same command is the migration:
print to files, check that the vocabulary read from them has the same
`identity=` as the one read from the TOML (the normal form's digest, so
the check is exact), remove the TOML. `kind=vocab` citations name
declarations and carry the normal form's digest, so every one of them stays
`fresh` across the translation.

## Recommendation, and the strongest argument against it

**Build the printer now, run the experiment, and adopt the candidate for
the vocabulary and its rules if it passes; stay at the fuller TOML's shapes
if it does not.** Until then everything that is built (the properties, the
core, the rule shape) is under both.

The case for the candidate: a vocabulary is a model of a domain, and it is
read far more often than it is written; a formula needs a grammar in any
case; one page reads better than six files, and the owner, who is the
acceptance test of this product, reads it better.

**The strongest argument against:** the shapes in TOML say eighteen of the
nineteen rules anyone has written down, with no grammar to own, and a
notation of our own is a reader, a printer, a formatter and a colouring
table to keep for good, in a project that has twice built a language of
its own (Weft, Splicery) and then removed it from the product (#54). If
the experiment shows the candidate merely equal, the gain is a person's reading comfort on a file that changes a few
times a year. That is a real gain and a small one, and it is why the
decision rule asks for "no worse on every model" and not for "better".

## Proof obligations

None for decision logic: a surface decides nothing. For the reader:
`print_total`, `print_injective`, `read_is_printed`, with the mutants *a
print that drops a member's `?`* (breaks `print_injective`) and *a
comparison that skips a token kind* (breaks `read_is_printed`). Tested and
unproved: the lexer, the parser, the messages.

## Compatibility and reversibility

Nothing is owed to an older binary. During the change both notations are
read, never mixed in one vocabulary (a folder holds one or the other; both
is `policy.two-notations`). Going back is the printer's inverse: `kb vocab
print --toml`.

## Alternatives

- **Rules in a language and declarations in TOML.** The cost of a language
  and the split of two notations for one model. Declined.
- **Alloy itself.** Its reader is not ours, its integers and strings are
  those of a model finder, and it has no place for a description, a gated
  change or a field that may be absent. A profile of it would be a dialect
  under a borrowed name, which the standards decision already weighed.
- **TypeScript types as the notation.** Familiar for declarations; nothing
  for relations with counts, lifecycles or rules.
- **A general configuration language** (CUE, Dhall, Nickel). An evaluator
  to own and no record model.

## Unresolved questions

For the owner.

1. **Who runs the experiment, and on which models?** Default: the
   coordinator, on two providers already subscribed to, two sizes each.
2. **Words or Alloy's symbols in rules?** Default: words, unless the fourth
   arm says otherwise.
3. **May `kb vocab print` ship before the decision?** Default: yes; it
   decides nothing and reads only what is read today.

## Decision log

- 2026-12-26: Drafted beside rules over records. Left a draft.
