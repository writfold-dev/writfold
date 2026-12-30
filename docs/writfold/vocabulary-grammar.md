# The vocabulary grammar

> **Status:** a reference for the vocabulary files, the records they judge, and the strings that name them. Written on 2 December 2026 from the source at `main` `0e069a97` (v0.6.0-dev.43) for the [ontology ladder](../rfcs/2026-12-02-ontology-ladder.md) ([#299](https://github.com/writfold-dev/writfold/issues/299)), and reconciled with v0.6.0-dev.52 (`0877962c`) on the same day ([#333](https://github.com/writfold-dev/writfold/issues/333)): every rung of the table below is shipped, and the files and `find --where` are closed at what dev.52 reads ([the growth rule](#the-growth-rule)). Every block is marked **shipped** (the binary does it today) or **planned** (an accepted RFC, not built; the issue is named). The grammar is checked against the reader by `crates/writfold-kb/tests/vocab_grammar.rs` ([#303](https://github.com/writfold-dev/writfold/issues/303), [below](#how-this-page-is-kept-true)). Where this page and the reader disagree, the reader is right and the page has a bug.

The [vocabulary guide](../guide/vocabulary.md) says how to use a vocabulary. This page says exactly what may be written. The decisions made over these files are proved in Lean ([laws](laws.md), law V and law T); reading them is tested, and this page is the specification those tests are held to.

## How to read this page

- **Notation.** W3C EBNF, as in the XML specification: `[a-z]` is a character class, `[^…]` its complement, `#xN` a code point, `* + ?` repetition, `/* … */` a comment. `EOF` is the end of the file. W3C EBNF has character classes, so each lexical rule here is the byte test in the code.
- **`S(X)`** in a file grammar is a string value (any of the four string forms of L0) whose decoded text matches `X`. **`K(X)`** is a quoted key whose decoded text matches `X`.
- **Layers.** L0 is the TOML subset every definition file uses. L1 is the names. L2 is the three vocabulary files. Then come the records a vocabulary judges, the citation and query strings, and the normal form (shipped in dev.47).
- **Marks.** A block under a plain **Shipped** line describes v0.6.0-dev.43; a block under **Shipped in v0.6.0-dev.N** describes that release and replaces the earlier block of the same name. A block under a **planned** line is preceded by `<!-- planned -->` and is refused or ignored by the v0.6.0-dev.52 binary.
- **What is proved.** The decisions over these files are proved in Lean (law V, law T, law U; [assurance](../guide/assurance.md)). The reader, the semantic passes and this page are tested, not proved: the test below holds the page to the reader, and the semantic passes agree with Lean's `check` on shared cases.

| Rung | What it adds | Shipped | Planned |
|---|---|---|---|
| 1 Taxonomy | kinds, required keys | `kind`, `description`, `required`, `lifecycle` | `is_a`, `[field.*]`, namespaces: shipped in dev.44 ([#283](https://github.com/writfold-dev/writfold/issues/283), [#298](https://github.com/writfold-dev/writfold/issues/298)) |
| 2 Ontology | relations and lifecycles | `from`, `to`, `states`, `edges`, `past`, `final` | `each_from`: shipped in dev.45 ([#284](https://github.com/writfold-dev/writfold/issues/284)); `[needs]`: shipped in dev.46, gating `status --set` ([#285](https://github.com/writfold-dev/writfold/issues/285), [#295](https://github.com/writfold-dev/writfold/issues/295)); `[invariants]`: shipped in dev.50 ([#297](https://github.com/writfold-dev/writfold/issues/297)) |
| 3 Knowledge base | records as instances | places and fits, `kb vocab`, `kb vocab check [--since]`, record citations, `is_a` chains and typed fields (dev.44), counted relations (dev.45) | `kind=vocab` citations: shipped in dev.48; `find --where` and `delta --where`: shipped in dev.49 ([#311](https://github.com/writfold-dev/writfold/issues/311), [#314](https://github.com/writfold-dev/writfold/issues/314)) |
| 4 Guardrails | rules in ontology terms | a gate over `kb vocab check`; guard `require = ["gate:<id>"]` | gates on an edge: shipped in dev.46; `find --where --expect none\|some`, `@record` and the lint of gates named in `[needs]` and of query gates: shipped in dev.50 ([#317](https://github.com/writfold-dev/writfold/issues/317), [#318](https://github.com/writfold-dev/writfold/issues/318)); `[invariants]` on a lifecycle: shipped in dev.50 ([#297](https://github.com/writfold-dev/writfold/issues/297)) |

## L0: the TOML subset

**Shipped** (`crates/writfold-kb/src/defs/toml.rs`, `lex.rs`, `array.rs`). Every definition file under `.writfold/` is read by this one reader.

```ebnf
Doc          ::= Gap ( Entry Gap )*
Entry        ::= Key WS* "=" WS* Value Trail ( NL | EOF )
Key          ::= BareKey | "checks." BareKey      /* the one dotted key, in delivery modes */
BareKey      ::= [A-Za-z0-9_-]+
Value        ::= String | Integer | Array

WS           ::= #x20 | #x9
NL           ::= #xA | #xD #xA
Comment      ::= "#" [^#x0-#x8#xA-#x1F#x7F]*
Gap          ::= ( WS | Comment | NL )*
Trail        ::= WS* Comment?

String       ::= BasicLine | LiteralLine | BasicBlock | LiteralBlock
BasicLine    ::= #x22 ( BasicChar | Escape )* #x22
LiteralLine  ::= "'" LiteralChar* "'"
BasicChar    ::= [^#x22#x5C#x0-#x8#xA-#x1F#x7F-#x9F]
LiteralChar  ::= [^'#x0-#x8#xA-#x1F#x7F-#x9F]
Escape       ::= #x5C ( [#x22#x5Cntrbf] | "u" Hex4 | "U" Hex4 Hex4 )
Hex4         ::= Hex Hex Hex Hex
Hex          ::= [0-9A-Fa-f]
BasicBlock   ::= #x22 #x22 #x22 NL? ( BasicBody | #x22 BasicBody | #x22 #x22 BasicBody )* #x22 #x22 #x22
BasicBody    ::= BasicChar | NL | Escape
LiteralBlock ::= "'''" NL? ( LitBody | "'" LitBody | "''" LitBody )* "'''"
LitBody      ::= LiteralChar | NL

Integer      ::= [+-]? ( "0" | [1-9] ( "_"? [0-9] )* )
Array        ::= "[" Gap ( Item Gap ( "," Gap Item Gap )* ( "," Gap )? )? "]"
Item         ::= String | Integer
```

Side conditions, each a refusal with a diagnostic at its line and column:

- **A key is given once** (`key.twice`).
- **An escape names a Unicode scalar value** (`syntax.escape`): `\uD800` is refused.
- **A block string closes at the first three quotes.** A fourth quote there is refused (`syntax.subset`), so one or two quotes may appear inside a block but never directly before its close. In a basic block, a backslash before a space, a tab or a line end is refused (`syntax.subset`).
- **An integer fits in 64 bits, signed** (`key.range`).
- **An array holds strings or integers, never both** (`syntax.subset`), and a string item may be any of the four forms.
- **A tab is the only control character in a string on one line**; a block also takes line breaks. Others are written as escapes (`syntax.escape`).

### Where the subset and TOML 1.0 differ

Refused though TOML 1.0 allows it (`syntax.subset`, unless another code is given):

| Refused | Note |
|---|---|
| arrays of tables (`[[a]]`), inline tables (`{…}`) | |
| tables (`[a]`) outside a kind and a lifecycle file | a kind takes `[field.<key>]` and a lifecycle `[needs]`, [below](#tables-and-quoted-keys) |
| quoted keys outside a table; dotted keys | one dotted key is read, `checks.<part>` |
| booleans, floats, `inf`, `nan`, dates | |
| hexadecimal, octal and binary integers | `syntax.expected` or `syntax.subset`, by spelling |
| arrays of mixed kinds, nested arrays | |
| a line-ending backslash in a basic block | |
| four or five quotes at the close of a block | TOML reads the extra quotes as text |
| code points U+0080 to U+009F in a string | `syntax.escape`; write the escape |

Refused since v0.6.0-dev.44 ([#290](https://github.com/writfold-dev/writfold/issues/290), owner question 9 in [#320](https://github.com/writfold-dev/writfold/issues/320)), each `syntax.escape` at its byte; earlier releases accepted them though TOML 1.0 refuses them. `crates/writfold-kb/tests/defs_strict.rs` holds one case each:

| Refused | Where |
|---|---|
| a carriage return with no line feed, between entries or inside a block string | `Cursor::space`, `multi_body` in `lex.rs` |
| a control character in a comment | `Cursor::blank` in `lex.rs` |
| a `+` (any non-hex character) in a unicode escape: `"\u+041"` | `escape` in `lex.rs` |
| a block string closed by one or two quotes when the file ends there: `a = """abc"` | `multi_body` in `lex.rs` |

### Tables and quoted keys

**Shipped in v0.6.0-dev.44** ([#290](https://github.com/writfold-dev/writfold/issues/290); `defs/table.rs`). A schema reader names the tables it allows (`[field.<key>]` in a kind, `[needs]` and `[invariants]` in a lifecycle); a header it does not name is `key.unknown`, and in a schema that names no table (a relation) a line that starts with `[` is `syntax.subset`. These productions replace `Doc` above:

```ebnf
Doc          ::= Gap ( Entry Gap )* ( Table Gap )*
Table        ::= "[" WS* TableKey ( WS* "." WS* TableKey )* WS* "]" Trail ( NL | EOF ) ( Gap TableEntry )*
TableEntry   ::= TableKey WS* "=" WS* Value Trail ( NL | EOF )
TableKey     ::= BareKey | BasicLine | LiteralLine      /* a quoted key, inside a table only */
```

A table or a key given twice is `key.twice`. Until v0.6.0-dev.90 no key takes a boolean; from then a field's `nullable` does ([#939](https://github.com/writfold-dev/writfold/issues/939)).

## L0b: Markdown front matter

**Shipped in v0.7.0-dev.2** ([#1765](https://github.com/writfold-dev/writfold/issues/1765); `crates/writfold-sources/src/frontmatter.rs`, `documents.rs`, `crates/writfold-kb/src/defs/records.rs`). Markdown records (decisions, tickets, investigations, signatures, corrections, runbooks) carry a `---` front matter block before the Markdown body. One strict reader parses it for both indexing and `kb lint --records`.

```ebnf
FrontMatter  ::= FmFence NL FmLine* FmFence ( NL | EOF )
FmFence      ::= WS* "---" WS*
FmLine       ::= ( FmBlank | FmComment | FmEntry ) NL
FmBlank      ::= WS*
FmComment    ::= WS* "#" FmChar*
FmEntry      ::= FmKey WS* ":" WS* FmValue? WS*
FmKey        ::= [A-Za-z0-9_] [A-Za-z0-9_-]*
FmValue      ::= FmList | FmScalar
FmList       ::= "[" FmListChar* "]"
FmScalar     ::= [^#x5B#xA#xD#x20#x9] FmChar*
FmChar       ::= [^#xA#xD]
FmListChar   ::= [^#x5D#xA#xD]
```

Side conditions, each reported with a code, line, column, span, and single-change help:

- **A key is given once** (`key.twice`), with a note naming the first line.
- **An opening `---` must close with `---`** (`syntax.expected` at `1:1`).
- **Every non-blank, non-comment line inside the block carries `key: value`** (`syntax.expected` at the line's column when `:` is absent or the key fails `FmKey`).
- **A value starting with `[` closes with `]` on the same line** (`syntax.expected` at `[` when unclosed).

## L1: names

**Shipped.**

```ebnf
Slug      ::= [a-z0-9] ( [a-z0-9-]* [a-z0-9] )?       /* write::is_slug */
FieldKey  ::= [A-Za-z0-9_-]+                            /* a key of a record: vocab/decl.rs, is_key */
State     ::= [A-Za-z0-9_./-]+                          /* vocab/decl_life.rs, is_state */
Edge      ::= Sp* State Sp* "->" Sp* State Sp*          /* Sp: Unicode white space */
DeclPath  ::= ".writfold/vocabulary/" ( "kinds" | "relations" | "lifecycles" ) "/" Slug ".toml"
```

- A kind, a relation and a lifecycle are each named by a `Slug`, and the name is the file's stem.
- An `Edge` splits at its first `->`. No state word holds `>`, so the split is never in doubt. The usual spelling is `a -> b`.
- A file whose name starts with `.` or does not end in `.toml` is not read.

**Shipped in v0.6.0-dev.44** ([#298](https://github.com/writfold-dev/writfold/issues/298); `vocab/names.rs`, `vocab/walk.rs`). These replace the shipped `DeclPath` above:

```ebnf
QName       ::= Slug ( "/" Slug )*                      /* no "/" is a short name */
DeclPath    ::= ".writfold/vocabulary/" ( "kinds" | "relations" | "lifecycles" ) "/" ( Slug "/" )* Slug ".toml"
```

**Planned.**

<!-- planned -->
```ebnf
Requirement ::= "gate:" Slug                            /* #285: the reader takes any string in [needs] today; only gate:<id> is acted on (owner question 4 of #320), so this narrower form stays planned */
NeedsTable  ::= "[" "needs" "]" ( K(Edge) "=" "[" S(Requirement)+ "]" )*
```

A subdirectory is a namespace ([#298](https://github.com/writfold-dev/writfold/issues/298), shipped); a record's short `kind` or `type` resolves in the root namespace only (owner question 1 of [#320](https://github.com/writfold-dev/writfold/issues/320)), and a namespaced relationship type is written in its file stem with `.` for `/`. A subdirectory whose name is not a `Slug` is not read. A short name resolves in the namespace of the file that wrote it, then in the root namespace, and in no other; another namespace's name is written qualified. `gate:<id>` is one of the requirement names guard rules take today (`Require::parse` in `guard/rules.rs`); `[needs]` takes `gate:<id>` only (owner default for question 4 of [#320](https://github.com/writfold-dev/writfold/issues/320)), and a key is matched to an edge by its parsed pair (question 2), so `"a->b"` matches `"a -> b"`.

## L2: the three files

**Shipped** (`vocab/decl.rs`, `vocab/decl_life.rs`). Keys come in any order, each at most once. A key outside the set is `key.unknown`.

```ebnf
KindFile      ::= KindKey*
KindKey       ::= "schema" "=" S("writfold-asset-kind/1")
                | "kind" "=" S(Slug)                       /* = the file's stem */
                | "description" "=" S(Line)
                | "lifecycle" "=" S(Slug)
                | "required" "=" "[" S(FieldKey)* "]"      /* may be empty */

RelationFile  ::= RelationKey*
RelationKey   ::= "schema" "=" S("writfold-relation/1")
                | "relation" "=" S(Slug)                   /* = the file's stem */
                | "description" "=" S(Line)
                | "from" "=" "[" S(Slug)+ "]"              /* no key: any kind */
                | "to" "=" "[" S(Slug)+ "]"
                | "lifecycle" "=" S(Slug)

LifecycleFile ::= LifeKey*
LifeKey       ::= "schema" "=" S("writfold-lifecycle/1")
                | "lifecycle" "=" S(Slug)                  /* = the file's stem */
                | "states" "=" "[" S(State)+ "]"
                | "edges" "=" "[" S(Edge)* "]"             /* the key is required; the list may be empty */
                | "past" "=" "[" S(Edge)* "]"
                | "final" "=" "[" S(State)* "]"

Line          ::= [^#xA#xD]+                               /* and not white space alone */
```

Required keys: `schema`, the name key, and `description` in a kind and a relation; `schema`, `lifecycle`, `states` and `edges` in a lifecycle. What each file must also satisfy, with the diagnostic a fault gets:

| File | Condition | Code |
|---|---|---|
| all | `schema` is this file's schema | `value.unknown` |
| all | the name is a slug | `value.form` |
| all | the name equals the file's stem | `file.name` |
| all | a required key is present; a value has its key's type | `key.missing`; `key.type` |
| kind, relation | `description` is one non-empty line | `value.form` |
| kind, relation | `lifecycle` is a slug | `value.form` |
| kind | each `required` item is a key word; none twice | `value.form`; `value.twice` |
| relation | `from`, `to`: not empty; each a slug; none twice | `key.range`; `value.form`; `value.twice` |
| kind, relation | `lifecycle` names a lifecycle file | `ref.undefined` |
| relation | each kind in `from` and `to` has a file | `ref.undefined` |
| lifecycle | `states` is not empty; each a state word; none twice | `key.range`; `value.form`; `value.twice` |
| lifecycle | each edge is `a -> b` | `value.form` |
| lifecycle | both ends of an edge are in `states` | `ref.undefined` |
| lifecycle | an edge joins two different states | `value.form` |
| lifecycle | no edge leaves a final state | `value.conflict` |
| lifecycle | no edge twice in one list | `value.twice` |
| lifecycle | each `final` word is in `states`; none twice | `ref.undefined`; `value.twice` |

An edge may be in both `edges` and `past`; it is then taken either way. A state twice in `final` is `value.twice`, as in `states`.

**Shipped in v0.6.0-dev.44 to dev.46** ([RFC](../rfcs/2026-12-01-vocabulary-expressiveness.md)). The three files as they are now. These productions replace the ones above of the same name; `LifeKey` and `Line` do not change. What is new: `is_a` and `[field.*]` ([#283](https://github.com/writfold-dev/writfold/issues/283), the readers in dev.44 and the judgments with them), `each_from` ([#284](https://github.com/writfold-dev/writfold/issues/284), judging records from dev.45), `[needs]` ([#285](https://github.com/writfold-dev/writfold/issues/285), read from dev.44 and gating `status --set` from dev.46), and a `QName` wherever a file names another declaration ([#298](https://github.com/writfold-dev/writfold/issues/298), shipped in dev.44 with `is_a`, `[field.*]`, `from`, `to` and `lifecycle`).

```ebnf
KindFile      ::= KindKey* FieldTable*
KindKey       ::= "schema" "=" S("writfold-asset-kind/1")
                | "kind" "=" S(Slug)                       /* the short name, = the file's stem */
                | "description" "=" S(Line)
                | "is_a" "=" ( S(QName) | "[" S(QName)+ "]" )
                | "lifecycle" "=" S(QName)
                | "required" "=" "[" S(FieldKey)* "]"
FieldTable    ::= "[" "field" "." FieldKey "]" FieldLine+
FieldLine     ::= "type" "=" S("string" | "integer" | "boolean" | "list" | "ref")
                | "items" "=" S("string" | "integer" | "boolean" | "ref") /* from v0.6.0-dev.90; a list has it */
                | "to" "=" "[" S(QName)+ "]"                       /* from v0.6.0-dev.90; of a ref, none twice */
                | "minimum" "=" Integer
                | "maximum" "=" Integer
                | "enum" "=" "[" ( String+ | Integer+ ) "]" /* none twice */
                | "format" "=" S("date" | "datetime" | "duration") /* from v0.6.0-dev.90 */
                | "nullable" "=" Boolean                             /* from v0.6.0-dev.90 */
Value         ::= String | Integer | Boolean | Array
Boolean       ::= "true" | "false"                 /* tables dialect only */

RelationFile  ::= RelationKey*
RelationKey   ::= "schema" "=" S("writfold-relation/1")
                | "relation" "=" S(Slug)
                | "description" "=" S(Line)
                | "from" "=" "[" S(QName)+ "]"
                | "to" "=" "[" S(QName)+ "]"
                | "pairs" "=" "[" S(KindPair)+ "]"         /* from v0.6.0-dev.90; instead of from and to, none twice */
                | "lifecycle" "=" S(QName)
                | "each_from" "=" S("one" | "some" | "at-most-one")
KindPair      ::= Sp* QName Sp* "->" Sp* QName Sp*

LifecycleFile ::= LifeKey* NeedsTable? InvariantsTable?
NeedsTable    ::= "[" "needs" "]" ( K(Edge) "=" "[" String+ "]" )*
```

**Shipped in v0.6.0-dev.50** ([#297](https://github.com/writfold-dev/writfold/issues/297); `vocab/decl_invariants.rs`, `vocab/sema_invariant.rs`). A lifecycle file may end with an `[invariants]` table: what must hold of the changes the lifecycle writes (`edges` and `past` together), judged by `kb lint` and `kb vocab check`. These productions replace `LifecycleFile` above:

```ebnf
LifecycleFile    ::= LifeKey* NeedsTable? InvariantsTable?
InvariantsTable  ::= "[" "invariants" "]" InvariantLine*
InvariantLine    ::= "never" "=" "[" S(Edge)+ "]"             /* no sequence of changes leads from a to b */
                   | "reaches_final" "=" "[" S(Reach)+ "]"    /* a final state can be reached from the state */
                   | "through" "=" "[" S(Via)+ "]"            /* every sequence from a to b visits z */
Reach            ::= Sp* ( State | "*" ) Sp*                  /* "*": every state */
Via              ::= Sp* State Sp* "->" Sp* State Sp+ "via" Sp+ State Sp*
```

An invariant's two ends are two different states (`value.form`), and none is written twice (`value.twice`). That every state is one of the lifecycle's is `ref.undefined`, at the invariant, and an invariant that names a state the lifecycle lacks is not judged. A broken invariant is an error, `value.conflict`, at its line, with a path of the written changes as witness; a lifecycle that did not read is not judged at all. `through` holds trivially when `z` is one of the two ends.

A `[field.k]` needs `type`. `minimum` and `maximum` are inclusive and go with `integer` only. `format` goes with `string` only and every `enum` word has it; `nullable` goes with any type ([#939](https://github.com/writfold-dev/writfold/issues/939)). A list without `items` is `key.missing`; `items` goes with `list` only, and there `enum`, `format`, `minimum`, `maximum` and `to` speak of each item; `to` goes with a `ref` value or item, and names declared kinds ([#940](https://github.com/writfold-dev/writfold/issues/940)). A `[needs]` value is read as any strings today; the planned form of a requirement is below. The well-formedness rules over a whole vocabulary (a declared parent, no cycle, bounds in order, a `[needs]` key that is an edge) are stated in Lean as `WF` and decided by `Calculus.Ontology.check`, proved sound and complete (dev.47, the [grammar RFC](../rfcs/2026-12-02-vocabulary-grammar-and-well-formedness.md)).

**Shipped in v0.6.0-dev.56** ([#331](https://github.com/writfold-dev/writfold/issues/331), [#336](https://github.com/writfold-dev/writfold/issues/336), [assurance RFC](../rfcs/2026-12-02-vocabulary-assurance-boundary.md#as-built-331-336-v060-dev56)). Every clause of `WF` is decided by the checker `writfold_core::ontology::check`, extracted from the shipped Rust and proved to return `check`'s faults (`wf_check_implements`): an empty answer is `WF` and every fault it returns holds. *Proved*, then, for the declarations that read: names declared once, a declared parent, a chain that ends at a root (no loop), a declared lifecycle and declared ends, field keys once, bounds in order, an `enum` not empty and without a word twice, one lifecycle along a chain, and a lifecycle's states, edges, `final` and `[needs]` keys. *Tested*: reading the files into the checker's input (the readers, which refuse a file for the per-file clauses before the checker sees it, and the resolution of a name in its namespace), the place and wording of each diagnostic, and the errors `WF` does not state (an `enum` value of another type than the field's, a bound on a field that is not an integer, a subkind's field of another type than its parent's or with a value its parent's `enum` does not allow); `crates/writfold-kb/tests/vocab_wf_parity.rs` holds them to the checker on generated vocabularies. The warnings are outside `WF` (an unreachable state, a dead end, an edge in both lists, `required` naming no field, `each_from` with no `from`, bounds a parent's leave empty). A lifecycle conflict is now said for each kind against the nearest kind above that names another lifecycle, not only against the nearest that names one (`fixtures/vocabulary-wf/life-conflict-far`).

## Records as the vocabulary sees them

**Shipped** (`parse/json.rs`, `index/query.rs`, `vocab/places.rs`, `vocab/places_rel.rs`). A vocabulary judges two kinds of record. Each word it looks at sits in a *place*.

| File | Key | Shape | Place |
|---|---|---|---|
| `inventory/assets/<id>.json` | `id` | a string; required | none |
| | `kind` | a string | `kind`. With no `kind` key the place is untyped when any kind is declared, and free otherwise |
| | `lifecycle` | a string | `state`, when the kind names a lifecycle |
| | each key in the kind's `required` | see "present" below | `required`, one per key |
| | `writfold_change` | `{from, to, at, note, by?}` | none; read by `kb vocab check --since` |
| `inventory/relationships/<stem>.json` | `type` | a string; required | `type` |
| | `from`, `to` | asset IDs; required | `from`, `to`: the kind of the asset at that end |
| | `status` | a string; `explicit` when absent | `state`, when the relation names a lifecycle |
| | `evidence` | strings; `<repo>@<commit>:<path>[:a-b]` is read as a code citation | none |

- A relationship's ID is `rel:<stem>`; `record link` writes the stem `<type>__<from>__<to>`.
- **Present**, for a required key, means a non-empty string, any number, or an array with at least one string in it; a boolean only for a key a field of the kind's chain declares. `null`, blank text, an object, an empty array and an array of other things read as absent. From v0.6.0-dev.55 `has:K` in `find --where` reads the same rule ([#340](https://github.com/writfold-dev/writfold/issues/340); `vocab::present`, proved as `Calculus.Instance.Held.present`).
- An end that is not an asset in this KB, or an asset with no `kind`, is untyped: its kind cannot be told.
- A relationship whose type is one of the ten built-in types is always listed, with any kind at either end until a file speaks of that type.
- An inventory file that does not parse counts as one untyped record in `kb vocab check`.

Each place is judged `free`, `fits`, `misfit` or `untyped` (law V, `placed`); a record is its worst place (`Fit.all`); the KB conforms only when something was judged and nothing is a misfit or untyped (`conforms`).

**The whole meaning** (stated in Lean, `proofs/Calculus/Instance.lean`, [#301](https://github.com/writfold-dev/writfold/issues/301)). A record **fits** iff no place of it is a misfit, none is untyped, and at least one place was judged and fits (`Fit.fits_iff`). Under a well-formed vocabulary read whole (`WF`, [#300](https://github.com/writfold-dev/writfold/issues/300)), a *closed* record is never untyped (`wf_decides`): an asset has a `kind` word, its raw JSON parsed, every relationship file was read and every link from it resolved; a relationship has an asset with a kind at each end. A link to something that is not an asset is untyped whatever the vocabulary says. A kind listed in a relation's `from` or `to` accepts every kind below it (`subkind_accepted`), and a key an ancestor requires is a place of the record, so a subkind cannot drop it (`ancestor_speaks`).

**Shipped in v0.6.0-dev.44** (`vocab/places_kind.rs`, `vocab/chain.rs`, [#283](https://github.com/writfold-dev/writfold/issues/283)). A `[field.k]` adds a `field` place for each asset that has the key; a kind's `is_a` chain adds the `required` and field places of every ancestor, and a `kind` place that is untyped when the chain does not read to a root. A relation's `from` and `to` list a kind and every kind below it (`is_a`). For a key a field declares, `false` counts as present. The raw JSON value is classified, with no coercion (`typed`):

| JSON value | Read as |
|---|---|
| a string | `text` |
| an integer within 64 bits, signed | `int` |
| `true`, `false` | `bool` |
| `null` | `null` |
| anything else (a float, a larger integer, an array, an object) | `other` |
| the file did not parse | `unread` |
| no such key | no place |

**Shipped in v0.6.0-dev.45** (`vocab/counted.rs`, [#284](https://github.com/writfold-dev/writfold/issues/284)). An `each_from` adds a `counted` place to each asset whose kind the relation's `from` takes through `is_a` (any asset when `from` is absent): `placed(Met, counted(ask, whole, ends))`, with `ends` the distinct resolved targets of the asset's live relationship records of that type, and `whole` true only when every relationship file parsed, every link's liveness was told and every live end resolved. A link is **live** (`vocab::live`, proved as `Calculus.Instance.live`) when its status is not `closed` or `retired` and, its relation's lifecycle having read, not a final state of it; with the lifecycle unread a link that is not closed is not told. `out:` and `in:` read the same liveness from v0.6.0-dev.55 ([#340](https://github.com/writfold-dev/writfold/issues/340)). The place cites the `each_from` line. It is added by `kb vocab check`, `kb context` and, from v0.6.0-dev.55, a `find --where` expression with a `fit:` clause (never on other `find` rows), and `record link` refuses a link for which `counted` is `Unmet` without `whole`.

## Citations

**Shipped** (`crates/writfold-sources/src/citations.rs`; [kb-layout](../guide/kb-layout.md#a-citation-token)). As `cite make` writes a token:

```ebnf
Cite      ::= "⟦cite" ( " " "illus" )? ( " " CiteField )* "⟧"
CiteField ::= CiteKey "=" ( Bare | #x22 [^#x22]* #x22 )
CiteKey   ::= [A-Za-z0-9_]+                  /* and any other Unicode letter or digit */
Bare      ::= ( BareChar - #x22 ) BareChar*
BareChar  ::= [^⟧] - Sp                      /* Sp: Unicode white space */
```

A key is given once. A value that is empty, holds white space or starts with a quote is written quoted. The reader is more lenient than the writer: it takes every `key=value` it finds in the body and passes over the rest. A record is already citable: `⟦cite kind=record path=inventory/assets/harbor-api.json state=active⟧` reads `changed` when the record's state differs and `gone` when the record is.

**Shipped in v0.6.0-dev.48** ([citations RFC](../rfcs/2026-12-02-ontology-citations.md); [#305](https://github.com/writfold-dev/writfold/issues/305), [#306](https://github.com/writfold-dev/writfold/issues/306), [#307](https://github.com/writfold-dev/writfold/issues/307); `parse/vref.rs`, `vocab/cited.rs`, `stale/vocab_cite.rs`). A reference to a declaration, and the citation kind that pins one:

```ebnf
VRef      ::= Sort ":" QName ( "#" Part )?
Sort      ::= "kind" | "relation" | "lifecycle"
Part      ::= "field:" FieldKey                           /* of a kind */
            | "state:" State | "edge:" State "->" State   /* of a lifecycle */
            | "end:from" | "end:to"                       /* of a relation */
VocabCite ::= "⟦cite" " kind=vocab" " id=" VRef " def=" Hex16 ( " seen=" Stamp )? ( " " CiteField )* "⟧"
Hex16     ::= Hex4 Hex4 Hex4 Hex4
Stamp     ::= [0-9]+ "-" [0-9]+ "-" [0-9]+ "T" [0-9]+ ":" [0-9]+ "Z"   /* as `seen=2026-12-02T10:00Z` */
```

`relation:` names a declaration; the shipped `rel:` names one relationship record. `def` is 16 hexadecimal digits of SHA-256 over the cited entity in the normal form below.

## Queries

**Shipped in v0.6.0-dev.49** ([queries RFC](../rfcs/2026-12-02-kb-queries-in-ontology-terms.md); [#311](https://github.com/writfold-dev/writfold/issues/311), [#314](https://github.com/writfold-dev/writfold/issues/314); `crates/writfold-kb/src/matching/`). The argument of `kb find --where` and of `kb delta --since REV --where`: the asset records every clause holds of, in ID order. The reader is tested (`matching/expr_tests.rs`), and every fault carries a column. Beyond the grammar, three refusals are made before any query runs: a name nothing declares (a kind, a relation, a field key; with the nearest declared names), a comparison other than `=` with a text value (an order needs integers), and, in dev.49, `@record`, which was built in dev.50 ([#317](https://github.com/writfold-dev/writfold/issues/317), below) and is a usage error only outside a record gate run. A quoted literal is always text; a bare literal is an integer when it is `-?[0-9]+` and text otherwise; nothing converts between them, so `"250"` is not `250`. `is:` takes subkinds (`is_a`), `kind:` only the authored kind. Clauses may be separated by any white space.

**Shipped in v0.6.0-dev.55** ([#340](https://github.com/writfold-dev/writfold/issues/340); [amendment](../rfcs/2026-12-02-kb-queries-in-ontology-terms.md#amendment-340-what-out-in-has-and-fit-read)). Four atoms read a record as the vocabulary does, each word said once in Lean (`proofs/Calculus/Where.lean`) and proved to agree: `out:R` and `in:R` count **live** links only, as a counted relation does (a status of `closed`, `retired` or a final state of the relation's lifecycle is no link; with that lifecycle unread, a link that is not closed is undecided), so `!out:R` holds exactly when `each_from` finds no end (`out_agrees_with_count`); `has:K` holds exactly when a `required` `K` would be present (`has_iff_present`); and `fit:` is the fit `kb vocab check` prints, counted relations included (`fit_atom_eq_fit`), so an expression with `fit:` reads the relationship records once, and its rows show the counted places. Other rows are as cheap as before.

**Shipped in v0.6.0-dev.50** ([guardrails RFC](../rfcs/2026-12-02-ontology-guardrails.md); [#317](https://github.com/writfold-dev/writfold/issues/317)). `kb find --where EXPR` takes one more flag, `--expect none|some`, which turns the listing into a verdict (`expect=holds|violated|unknown` in the trailer; exit 0 only for `holds`), and the target `@record` stands for the record of a `gate run NAME --record ID`, handed to the command as the environment variable `WRITFOLD_RECORD`. The grammar of the expression below is the same; only `Target` gains its last alternative as built. [A query as a gate](../guide/gates.md#a-query-as-a-gate-built-in-v060-dev50) shows it.


```ebnf
Where     ::= Clause ( " "+ Clause )*                 /* every clause must hold */
Clause    ::= "!"? Atom
Atom      ::= "is:" QName                             /* the kind or a subkind */
            | "kind:" QName                           /* the authored kind exactly */
            | "state:" State ( "," State )*
            | "out:" QName ( "=" Target )?            /* a record with a live link out over the relation */
            | "in:" QName ( "=" Target )?             /* a record with a live link in */
            | "has:" FieldKey                         /* present, as `required` reads it */
            | FieldKey Op Literal
            | "fit:" ( "fits" | "misfit" | "untyped" | "free" )
Op        ::= "=" | "<=" | ">=" | "<" | ">"
Literal   ::= Integer | Word | #x22 [^#x22]* #x22
Word      ::= [A-Za-z0-9_./-]+
Target    ::= Word | "rel:" Word | "@record"          /* @record: the record of the gate run, shipped in dev.50 (#317); outside one, a usage error */
```

## The normal form

**Shipped in v0.6.0-dev.47** ([#296](https://github.com/writfold-dev/writfold/issues/296); `crates/writfold-kb/src/vocab/normal.rs`). `writfold kb vocab --json` prints the vocabulary as one derived document under the envelope key `vocabulary`, never read back as a source. Its schema name is `writfold-vocabulary/1`.

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "required": ["schema", "identity", "whole", "namespaces", "kinds", "relations", "lifecycles", "unread"],
  "properties": {
    "schema": {"const": "writfold-vocabulary/1"},
    "identity": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
    "whole": {"type": "boolean"},
    "namespaces": {"type": "array", "items": {"type": "string"}},
    "kinds": {"type": "array", "items": {
      "type": "object",
      "required": ["name", "short", "namespace", "description", "is_a", "chain", "ancestors", "lifecycle", "required", "fields", "def", "at"],
      "properties": {
        "name": {"type": "string"},
        "short": {"type": "string"},
        "namespace": {"type": "string"},
        "builtin": {"type": "boolean"},
        "description": {"type": "string"},
        "is_a": {"type": ["string", "array", "null"], "items": {"type": "string"}},
        "chain": {"enum": ["whole", "cycle", "unread"]},
        "ancestors": {"type": ["array", "null"], "items": {"type": "string"}},
        "lifecycle": {"type": ["object", "null"], "properties": {"name": {"type": "string"}, "from": {"type": "string"}, "stated_by": {"type": "array", "items": {"type": "string"}}}},
        "states": {"type": "array", "items": {"type": "string"}},
        "relations": {"type": "array", "items": {"type": "string"}},
        "required": {"type": "array", "items": {"type": "object", "properties": {"key": {"type": "string"}, "from": {"type": "string"}}}},
        "fields": {"type": "array", "items": {"type": "object", "properties": {
          "key": {"type": "string"},
          "type": {"enum": ["string", "integer", "boolean", "list", "ref"]},
          "items": {"enum": ["string", "integer", "boolean", "ref"]},
          "to": {"type": "array", "items": {"type": "string"}},
          "minimum": {"type": ["integer", "null"]},
          "maximum": {"type": ["integer", "null"]},
          "enum": {"type": ["array", "null"], "items": {"type": ["string", "integer"]}},
          "format": {"enum": ["date", "datetime", "duration"]},
          "nullable": {"type": "boolean"},
          "from": {"type": "string"}}}},
        "def": {"type": "string", "pattern": "^[0-9a-f]{16}$"},
        "at": {"type": "object", "properties": {"path": {"type": "string"}, "line": {"type": "integer"}}}}}},
    "relations": {"type": "array", "items": {
      "type": "object",
      "required": ["name", "builtin", "each_from", "lifecycle", "def"],
      "properties": {
        "name": {"type": "string"},
        "builtin": {"type": "boolean"},
        "from": {"type": ["array", "null"], "items": {"type": "string"}},
        "to": {"type": ["array", "null"], "items": {"type": "string"}},
        "pairs": {"type": "array", "items": {"type": "object", "properties": {"from": {"type": "string"}, "to": {"type": "string"}}}},
        "each_from": {"enum": ["one", "some", "at-most-one", null]},
        "lifecycle": {"type": ["string", "null"]},
        "def": {"type": "string"}}}},
    "lifecycles": {"type": "array", "items": {
      "type": "object",
      "required": ["name", "states", "edges", "invariants", "def"],
      "properties": {
        "name": {"type": "string"},
        "states": {"type": "array", "items": {"type": "object", "properties": {"state": {"type": "string"}, "final": {"type": "boolean"}}}},
        "edges": {"type": "array", "items": {"type": "object", "properties": {
          "from": {"type": "string"},
          "to": {"type": "string"},
          "way": {"enum": ["clean", "past", "either"]},
          "needs": {"type": "array", "items": {"type": "string"}}}}},
        "invariants": {"type": "array", "items": {
          "type": "object",
          "required": ["form", "from", "to", "via"],
          "properties": {
            "form": {"enum": ["never", "reaches_final", "through"]},
            "from": {"type": "string"},
            "to": {"type": ["string", "null"]},
            "via": {"type": ["string", "null"]}}}},
        "def": {"type": "string"}}}},
    "unread": {"type": "array", "items": {"type": "object", "properties": {"path": {"type": "string"}, "code": {"type": "string"}}}}
  }
}
```

- Every name is qualified, and each list is sorted by name.
- `null` in a relation's `from` or `to` means any kind. `ancestors` is `null` when the chain is not whole.
- `from` on an inherited `required` key, field or lifecycle names the kind that declares it.
- `def` is the pin a `kind=vocab` citation carries: 16 hexadecimal digits of SHA-256 over the entry's canonical JSON (keys sorted, no spaces) without `def` and `at`, so it moves when the declaration or a kind above it moves, and not when the file moves. A lifecycle's `invariants` is left out of it while empty, so a lifecycle with no `[invariants]` keeps the pin it had before the list was printed ([#325](https://github.com/writfold-dev/writfold/issues/325)).
- `lifecycle` on a kind is the nearest one in its chain, qualified; `from` names the kind that wrote it. A relation's `lifecycle` is qualified the same way. A name that finds no declaration, or more than one, is printed as written.
- `ancestors` lists the kinds above, nearest first. `chain` is `cycle` when the parents lead back to a kind already passed, and `unread` when a parent is missing, ambiguous or did not read.
- A lifecycle's `states` keep the order of the file; its `edges` are the changes of `edges` and `past` together, sorted, with `way` `clean` (listed in `edges`), `past` or `either`, and `needs` the words of its `[needs]` entry. Its `invariants` are the entries of its `[invariants]` table, sorted, one per string: `form` is the key it is written under, `from` and `to` its two ends (`to` null for `reaches_final`, and `from` `"*"` for `reaches_final = ["*"]`), `via` the state of a `through` (null otherwise). The built-in relations are listed with `builtin` true and no ends.
- An `enum` lists strings or integers as the file does. `unread` lists each file that did not read, with the code of its first error; `whole` is false while any is there or a directory could not be listed.
- In the JSON of the verb, `rows` and `trailer` are those of `kb vocab`; with no vocabulary there is no `vocabulary` key and the trailer says `answer` `unknown`, `reason` `no-vocabulary`.
- Instance counts stay on the rows of `kb vocab`, so this document depends on the vocabulary alone.

For a [worked entry worksheet](../guide/ontology-journey.md#a-worksheet-from-the-declarations), select one exact `kinds[].name`, keeping all the `required` and `fields` entries per key. `whole` is about reading the files, `chain` about reaching a root, and neither implies zero semantic errors. For example, an integer bound on a boolean is outside `WF` but still a `value.conflict`. See [the diagnostics](../guide/vocabulary.md#mistakes-writfold-catches).

## The standards map

**Added in v0.6.0-dev.53** ([#329](https://github.com/writfold-dev/writfold/issues/329); [standards decision](../rfcs/2026-12-02-ontology-standards-decision.md)). Native structural TOML is the only source. This table says, for each production of the three file grammars and each `--where` atom, which term of RDFS, SHACL Core or JSON Schema it is the checked reading of, or that it is Writfold only and why. A "checked reading" means the two agree on a complete, declared, non-empty input; where they differ on other input, the cases are named in the last column (the standards fixture that replayed them was removed on 18 December 2026, #488; last tree at tag `pre-simplification-2026-12-18`). The RDFS and SHACL Core export built in v0.6.0-dev.54 (#330) was removed on 18 December 2026 (#488); native TOML is the only form.

Sources: [SHACL](https://www.w3.org/TR/shacl/) (W3C Recommendation, 2017), [RDFS 1.1](https://www.w3.org/TR/rdf-schema/) (2014), [JSON Schema 2020-12](https://json-schema.org/draft/2020-12/json-schema-validation) (validation vocabulary).

| Production | Construct | Checked reading of, or Writfold only | Fixture cases |
|---|---|---|---|
| `KindKey`, `RelationKey`, `LifeKey` | `schema` | **Writfold only**: names the file's format and its version; a graph carries its vocabulary by IRI and has no file schema tag | (every case) |
| `KindKey` | `kind`, the file's stem and directory (`QName`) | `rdfs:Class`, and a `sh:NodeShape` with an implicit class target (SHACL 2.1.3.3). The name being a file path is **Writfold only**: one file per name is what lets two agents add two kinds without a merge conflict | `c01`, `m10` |
| `KindKey`, `RelationKey` | `description` | carried as `rdfs:comment`; it decides nothing on either side | (none) |
| `KindKey` | `is_a` | `rdfs:subClassOf`; a SHACL class target and `sh:class` take instances of a subclass (SHACL 1.1, "SHACL subclass") | `c06`, `m01`, `m02` |
| `KindKey` | `lifecycle` | **Writfold only**: names the lifecycle whose states the record's `lifecycle` key takes; see `LifecycleFile` | `m15`, `m16` |
| `KindKey` | `required` | `sh:minCount 1` on the key; JSON Schema `required`. Presence is Writfold's: a non-blank string, a number or a non-empty array of strings (a boolean too when a field types the key). The export writes `sh:minCount 1` and `sh:minLength 1`; a key no field types is written only when present; a typed key is always written, a `null` or a list as `rdf:JSON`, which fails its datatype as the native reading does; a blank string for a required typed key is left over | `c06`, `m03` |
| `FieldTable` | `[field.<key>]` | a `sh:property` with `sh:path` the key and `sh:maxCount 1`; JSON Schema `properties` | `c07`, `m04` |
| `FieldLine` | `type = "string" \| "integer" \| "boolean"` | `sh:datatype` `xsd:string`, `xsd:integer`, `xsd:boolean`; JSON Schema `type`. No coercion on either side: `"14"` is not `14` | `c07`, `m04` |
| `FieldLine` | `minimum`, `maximum` | `sh:minInclusive`, `sh:maxInclusive`; JSON Schema `minimum`, `maximum`. A bound a subkind adds is conjoined with its parent's on both sides | `c08`, `m02`, `m05`, `m09` |
| `FieldLine` | `enum` | `sh:in`; JSON Schema `enum` | `c11` |
| `RelationKey` | `pairs` | `sh:or` over shapes that put `sh:class` on both ends (from v0.6.0-dev.90) | (none) |
| `FieldLine` | `type = "list"`, `items` | JSON Schema `type: array` with `items` (from v0.6.0-dev.90) | (none) |
| `FieldLine` | `type = "ref"`, `to` | `sh:class` on a property's value (from v0.6.0-dev.90); the resolution through IDs and other names is **Writfold only** | (none) |
| `FieldLine` | `nullable` | JSON Schema `type: [T, "null"]` (from v0.6.0-dev.90) | (none) |
| `FieldLine` | `format = "date" \| "datetime"` | JSON Schema `format: date`, `date-time`, narrowed to UTC with `Z` (from v0.6.0-dev.90) | (none) |
| `FieldLine` | `format = "duration"` | **Writfold only**: `<N>d` and `<N>h` are the lifetimes of a citation, not ISO 8601 durations | (none) |
| `RelationKey` | `relation`, the file's stem | carried as an `rdf:Property`. A relationship *record* (with `status` and `evidence`) is **Writfold only**: a node of its own, which a direct triple flattens | `l1`, `l2` |
| `RelationKey` | `from`, `to` | `sh:class` at each end (`sh:or` of several when the list has more than one kind); not `rdfs:domain` and `rdfs:range`, which infer a type and check none | `c10`, `m01`, `m07`, `m10` |
| `RelationKey` | `each_from = "one" \| "some" \| "at-most-one"` | `one`: `sh:minCount 1` and `sh:maxCount 1`; `some`: `sh:minCount 1`; `at-most-one`: `sh:maxCount 1`; each over a direct edge to each distinct live target. Over relationship records SHACL Core counts records, not targets (`l2`); the derived edge closes that (`l2d`) | `c01`, `c02`, `c03`, `l1`, `l2`, `l2d` |
| `RelationKey` | `lifecycle` | **Writfold only**: the lifecycle of a relationship's `status`; the reading carries only its effect, that a `closed`, `retired` or final link does not count | `l1` |
| `LifeKey` | `lifecycle`, `states` | the set of states is `sh:in` over an asset's `lifecycle` key, or a relationship record's status; the lifecycle itself is **Writfold only**. The export puts it on the kind that names the lifecycle, and leaves over a subkind that names another (SHACL conjoins a parent's shapes) | (none) |
| `LifeKey` | `edges`, `past`, `final` | **Writfold only**: a change between two states needs a before and an after, and a SHACL graph is one state. (SCXML describes state machines and has no RDF or TOML form.) | (none) |
| `NeedsTable` | `[needs]` | **Writfold only**: a change that needs a current receipt of a gate about the record; admission, not structure | `m15`, `m16` |
| `InvariantsTable` | `never`, `reaches_final`, `through` | **Writfold only**: properties of the lifecycle's graph of changes, not of a record | (none) |
| `Atom` | `is:Q` | being a SHACL instance of `Q` (SHACL 1.1: `rdf:type` then `rdfs:subClassOf*`), as `sh:class` tests it | `m01` |
| `Atom` | `kind:Q` | `rdf:type Q` exactly, with no subclass | (none) |
| `Atom` | `state:S,…` | `sh:in (S …)` on the `lifecycle` key | (none) |
| `Atom` | `out:R`, `out:R=T` | `sh:minCount 1` on `sh:path R`, over the live links `each_from` counts; with a target, `sh:hasValue T` | (none) |
| `Atom` | `in:R`, `in:R=T` | the same over `sh:inversePath R` | (none) |
| `Atom` | `has:K` | `sh:minCount 1` on `K`, with Writfold's presence (see `required`) | (none) |
| `Atom` | `K = L`, `K < L`, `K <= L`, `K > L`, `K >= L` | `sh:hasValue L`; `sh:maxExclusive`, `sh:maxInclusive`, `sh:minExclusive`, `sh:minInclusive`. No coercion between text and integer | (none) |
| `Atom` | `fit:fits \| misfit \| untyped \| free` | **Writfold only**: law V's four answers, counted relations included; no standard has `untyped` or `free` | (none) |
| `Clause`, `Where` | `!`, and clauses side by side | `sh:not`; the conjunction of a shape's constraints (`sh:and`) | (none) |
| `Target` | `rel:<stem>` | **Writfold only**: names a relationship record, which the standards have no node for | (none) |
| `Target` | `@record` | **Writfold only**: the record of a gate run | `m15`, `m16` |
| (verb) | `find --where … --expect none \| some` | **Writfold only**: a verdict with a third answer, `unknown`, when a record did not read; a SHACL report has two | (none) |
| (verdict) | `unknown` when a file did not read, or when nothing was judged | **Writfold only**: SHACL judges the graph it is given | `c04`, `c05`, `m06`, `m07`, `m08` |
| (verdict) | `misfit` for a kind nothing declares | **Writfold only**: an untargeted node conforms in SHACL | `c09` |

A query clause reads as a node shape: `find --where` lists the assets that conform to it. A question the expression cannot state (a path, a join, an aggregate) is asked of an exported graph with SPARQL tooling outside Writfold, and that answer is not a Writfold verdict.

## The growth rule

**Applied from v0.6.0-dev.53** ([standards decision](../rfcs/2026-12-02-ontology-standards-decision.md#the-growth-rule)), word for word:

- The three vocabulary files and the `find --where` expression are closed
  at what v0.6.0-dev.52 reads. A release that adds a key, a table, a value
  form or a query atom does it through an RFC that carries one of two
  lines: **"the checked reading of"** a named term of RDFS, SHACL Core or
  JSON Schema, with its row in the standards map and its triple in the
  projection; or **"Writfold only"**, with the reason no standard has it,
  as lifecycles, gated edges, remainders and citations are today.
- `find --where` gains no path expressions, joins or aggregates. A question
  it cannot state is asked of the exported graph with SPARQL tooling
  outside Writfold, and that answer is not a Writfold verdict.
- **The trip-wire.** The third "checked reading of" addition after dev.52
  reopens option D for kinds and fields. Three such keys would mean the
  structural part is converging on SHACL, and then reading SHACL is cheaper
  than imitating it.

This does not freeze the product: gates, plans, premises and the proofs are
outside it.

Additions counted against the trip-wire since dev.52: none. [Typed asset entry](../guide/vocabulary.md#writing-a-declared-asset-field) ([#419](../rfcs/2026-12-14-typed-asset-fields.md#standards-decision-revisited)) adds zero: `KEY:TYPE=VALUE` is an argument to `record asset`, not a vocabulary production, a structural constraint or a `--where` atom. It writes the existing JSON scalars judged by `FieldTable`.

## How this page is kept true

**Shipped** ([#303](https://github.com/writfold-dev/writfold/issues/303); `crates/writfold-kb/tests/vocab_grammar.rs`). The reader is written by hand, with recovery, so the grammar is checked against it and not generated from it:

1. a corpus of accepted and refused files, `fixtures/vocabulary-grammar/{accept,reject}/`, each refusal with its code and `line:col`;
2. a small recogniser, built from the `ebnf` blocks of this page, compared with the reader file by file: it accepts a file exactly when the reader reports no `syntax.*`, `key.*`, `value.form` or `value.unknown` fault. The conditions this page states in prose (a key given once, an integer in 64 bits, an array of one kind, an escape that is a scalar value, an edge between two different states, the required keys, a description that is not blank, a `type` in every field) are checked by the test next to the rules;
3. every `toml` block on this page read by the reader of its schema, and every block after `<!-- planned -->` refused;
4. the key names in the grammar compared with the readers' constants (`KIND_KEYS`, `RELATION_KEYS`, `decl_life::KEYS`, `decl_field::KEYS`);
5. random files of the grammar read without such a fault;
6. a planned block of the three file rules reads differently from the shipped one (a sentence only the plan takes is refused today, one only the shipped rules take is read), so a mark cannot outlive what it labels. The normal form's schema is held by `crates/writfold-kb/tests/vocab_normal.rs`, which checks the output of every `ok-*` case and of the example against it, key by key. The shipped blocks of citations are held by the unit tests of `parse/vref.rs` (every form of a reference is read and written back, and a form outside the grammar is refused) and `crates/writfold-kb/tests/vocab_cite.rs`; the shipped block of queries is held by `matching/expr_tests.rs` (every atom and operator is read, a fault names its column) and `crates/writfold-kb/tests/find_where.rs` (what each atom says of a record).

A key the readers know and this page lacks, or a production this page states that the reader does not read, fails the test.
