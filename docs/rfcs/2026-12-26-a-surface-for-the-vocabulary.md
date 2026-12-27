---
rfc: "2026-12-26-a-surface-for-the-vocabulary"
title: "The vocabulary language: declarations as typed records, rules as Alloy's formulas, read forgivingly and checked at every read"
status: accepted
implementation: not-started
authors:
  - fable
created: 2026-12-26
updated: 2026-12-27
issue: https://github.com/writfold-dev/writfold/issues/1733
milestone: "v0.6.0-dev.91.7.7"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-12-26-rules-over-records"
---

# RFC: The vocabulary language

Beside [rules over records](2026-12-26-rules-over-records.md), whose first
page shows eight cases in it. On 27 December 2026 the owner ruled: the
language is adopted for the vocabulary and its rules, and the experiment
this RFC proposed is not run. So this is no longer a candidate with a test;
it is the design: the grammar, the reader, the errors, the editors, and what
watches the one risk that was not measured.

Beside this file, and read by a test:
[the reference page](2026-12-26-a-surface-for-the-vocabulary/reference.md)
(80 lines, for a person and an agent),
[the harbor estate](2026-12-26-a-surface-for-the-vocabulary/harbor.vocab),
[this repository's own house rules](2026-12-26-a-surface-for-the-vocabulary/writfold.vocab),
[a prototype reader](2026-12-26-a-surface-for-the-vocabulary/reader.py) and
the [TextMate grammar](2026-12-26-a-surface-for-the-vocabulary/vocab.tmLanguage.json)
it writes from its table of words.

## Summary

- **Two halves, each near something known.** Declarations are typed
  records, as TypeScript, Prisma and EdgeDB write them: a field is a line,
  `?` is optional, `|` is "one of". Rules are Alloy's formulas, with Alloy's
  words, precedence and operators.
- **A bare word is a name; a value is in quotes.** `a.state != "retired"`,
  `a != b`. Any name can be written: one the bare form cannot say stands
  in backticks.
- **Several parents**: `kind database is workload, audited`. A trait is an
  abstract kind, not a new word.
- **Reading is forgiving and still checked.** Spare brackets, any order of
  members, Alloy's `&&` for `and` are all read. The tree keeps what the
  author wrote, so printing it gives the file's own tokens, and a file is
  read only when it does: the parser stays outside what is trusted.
  `kb vocab fmt` writes the one form.
- **Editors**: the files are `.vocab`. A small TextMate grammar and a Vim
  syntax file come from the same table of words the reader and the harness
  use; one line of `.gitattributes` makes a Git forge colour them as Alloy.
- **The risk that was not measured** is that models have not seen this
  language. What watches it: the reference page, errors that give the
  corrected line, and a count of refused writes in the sessions there are.
- **Order**: the three keywords and several parents land in today's files;
  the core is proved; then the language arrives with rules in it, and one
  command moves a vocabulary from TOML. There is never a second notation
  for rules.

## The language

The description is a page. `kb vocab help` prints
[the guide's](../guide/vocabulary-language.md), which covers the
declarations; [the drafted reference page](2026-12-26-a-surface-for-the-vocabulary/reference.md)
adds the rules, and the two example vocabularies are the long form. This
section is what the pages leave out: the grammar and the reasons.

**Amended on 27 December 2026, when the printer was built**
([#1761](https://github.com/writfold-dev/writfold/issues/1761)). The grammar
and the text below are the current word. The prototype reader, its grammar
file, the drafted reference page and the two examples are kept as drafted:
they write `on record`, have no `starts`, and take `list of a | b`.

### What is Alloy's, and what is not

Where Alloy has a form, the language takes it, so that what people and
models know of Alloy carries over. Each difference has its reason.

| | Alloy | Here | Why |
|---|---|---|---|
| A rule's quantifiers | `all`, `some`, `no`, `lone`, `one`, `disj` before the variables it holds apart, `x: S \| F` | the same | |
| Connectives | `and`, `or`, `not`, `implies`, `iff`; also `&&` `\|\|` `!` `=>` `<=>` | the same; the symbols are read and printed as the words | one form on the page |
| Precedence | tightest first: `not`, `and`, `implies` (to the right), `iff`, `or`; a quantifier reaches as far right as it can | the same | |
| Navigation | `a.r`, `a.~r`, `a.^r`, `+`, `&`, `in`, `not in` | the same | |
| A field | a relation | the same idea: `s.env` is a value, `s.owner` (a reference) the record | |
| Comparison | `=`, `!=`, `<`, `>`, `=<`, `>=` | `<=`; `=<` is read | everybody writes `<=`, and there is no arrow it could be taken for |
| Set difference, minus | `-` | none | names here have hyphens (`depends-on`); no rule found needs it |
| Reflexive closure, `let`, `fun`, `pred`, comprehensions | yes | not yet | nothing found needs them; each is a form of the core and can come |
| Brackets round a set | `(a.r + b.r).s` | brackets group formulas only | the reader looks three tokens ahead and never backtracks |
| Comments | `--`, `//`, `/* */` | `--`, `//` | a block comment is how a declaration vanishes unseen |
| Reserved words | some forty | the fourteen words of a formula | a vocabulary's own words (`set`, `none`, `sum`) stay free; any name can stand in backticks |
| A path with an exception | `s.^(r - (G <: r))` | `s.^r not through G` | the Alloy form needs two operators nobody reads at first sight |
| A value | an atom, by its name | text in quotes | a value may hold a space or a capital; a bare word is then always a name |
| A record by its ID | a singleton signature | text where a record stands: `"harbor-api".^depends-on` | records are data, not declarations |
| `sig`, `extends` | one parent, children disjoint | `kind`, `is`, several parents | `kind` is the product's word in every command; `extends` would promise Alloy's meaning |
| A field's count | `lone`, `one`, `set` before the type | `key?:`, `list of` | the notation of typed records; `lone` in a rule stays Alloy's |
| A relation's count | `A lone -> B` | `at most one source per target` | which end the word counts is where Alloy's own readers slip; these are today's key values |
| Integers | a bit width from the scope | a JSON integer, with a range | nothing is searched |
| `fact`, `assert`, `check`, `run`, scopes, `var`, time | yes | none: a `rule` is judged on the KB there is; a lifecycle is decided on its table | |

### Grammar

```ebnf
Module    ::= Decl*
Decl      ::= "abstract"? "kind" Name ( "is" Name ( "," Name )* )? Text? "{" Member* "}"
            | "extend" "kind" Name "{" Member* "}"
            | "relation" Name ":" Pair ( "," Pair )* Text? ( "{" RelProp* "}" )?
            | "lifecycle" Name "{" ( "starts" Name ( Change | Mark )* )? "}"
            | "rule" Name Text? "{" Formula "}"
Member    ::= "lifecycle" Name
            | Name "?"? ":" Type ( "via" Name )?
            | Name                                      /* required here; a parent types it */
Type      ::= Alt ( "|" Alt )*
            | "list" "of" Elem ( "|" "null" )?          /* the list may be null */
Elem      ::= Alt | "(" Alt ( "|" Alt )* ")"            /* `list of (a | null)`: null items */
Alt       ::= Text | Int | "text" ( "(" Name ")" )? | "bool" | "null" | "any" | "ref"
            | "int" ( Int ".." Int | Int ".." | ".." Int )?
            | Name                                      /* a record of that kind */
Pair      ::= End "->" End
End       ::= Name ( "|" Name )*                       /* "any": a record of any kind */
RelProp   ::= "acyclic" | "lifecycle" Name
            | ( "one" | "some" | "at" "most" "one" )
              ( "source" "per" "target" | "target" "per" "source" )
Change    ::= Name "->" Name ( "after" "the" "fact" )? ( "needs" "gate" Name ( "," Name )* )?
Mark      ::= "state" Name ( "," Name )*               /* a state no change names */
            | "final" Name ( "," Name )*
            | "never" Name "->" Name
            | "through" Name ":" Name "->" Name
            | "all" "reach" "final"
            | "reach" "final" "from" Name ( "," Name )*

Formula   ::= ( IffC "or" )* Iff                       /* loosest */
Iff       ::= ( ImpC "iff" )* Imp
Imp       ::= AndC "implies" Imp | And                 /* to the right */
And       ::= ( NegC "and" )* Neg
Neg       ::= "not" Neg | Quant | Atom
IffC      ::= ImpC ( "iff" ImpC )*                     /* the same, closed: */
ImpC      ::= AndC ( "implies" ImpC )?                 /* no quantifier that */
AndC      ::= NegC ( "and" NegC )*                     /* is not in brackets */
NegC      ::= "not" NegC | Atom
Quant     ::= ( "all" | "some" | "no" | "lone" | "one" ) VarDecl ( "," VarDecl )* "|" Formula
VarDecl   ::= "disj"? Name ( "," Name )* ":" Set
Atom      ::= "(" Formula ")"
            | ( "some" | "no" | "lone" | "one" ) Set
            | Operand ( "in" | "not" "in" ) Set
            | Operand ( "=" | "!=" | "<" | "<=" | ">" | ">=" ) Operand
Operand   ::= Set | Int | "true" | "false"
Set       ::= Inter ( "+" Inter )*
Inter     ::= Join ( "&" Join )*
Join      ::= ( Name | Text ) ( "." Step )*
Step      ::= "~"? Name | "^" "~"? Name ( "not" "through" Name )?

Name      ::= Bare | "`" [A-Za-z0-9_./-]+ "`"
Bare      ::= Word ( "/" Word )*                       /* and no word of a formula */
Word      ::= [A-Za-z_] [A-Za-z0-9_]* ( "-" [A-Za-z0-9_]+ )*
Int       ::= "-"? [0-9]+
Text      ::= '"' ( [^"\] | "\" Escape )* '"'          /* on one line */
Escape    ::= "\" | '"' | "n" | "t" | "u{" Hex+ "}"
```

A quantifier takes everything to its right, so it is the last operand of
its formula unless it stands in brackets: the closed forms (`IffC` to
`NegC`) say that in the grammar. In a formula each word may be written as
Alloy's symbol, and is printed as the word: `&&` for `and`, `||` for `or`,
`!` for `not` (also in `!in`), `=>` for `implies`, `<=>` for `iff`; `=<`
is read for `<=`.

Lexical rules:

- A **bare name** is letters, digits and `_`, with single hyphens inside
  and `/` between the parts of a namespaced name: `depends-on`,
  `latency_budget_ms`, `infra/queue`. So `a->b` is three tokens and
  `a--b` is `a` and a comment. **Any other name stands in backticks**:
  one that starts with a digit, holds a `.` or two hyphens, or is a word
  of a formula (`` `2fa` ``, `` `a.b` ``, `` `in` ``). Every name today's
  vocabularies allow can be written; `fmt` adds the backticks and takes
  away those that are not needed.
- A **text** is in double quotes on one line. Its escapes are `\\`, `\"`,
  `\n`, `\t` and `\u{…}`; a backslash before anything else is refused, and
  so is a raw control character, so a tab is written `\t`. A **comment** is `--` or
  `//` to the end of its line. Nothing else is dropped.
- **A line ends at a line feed**, alone or after a carriage return. A
  carriage return alone, another control character, or one of the Unicode
  line separators is refused wherever it stands, also in a comment and a
  text: an editor may show a line break there where the reader sees none,
  and a rule after it would be a comment to one and a rule to the other.
- **A whole number** may have a sign. There is no minus: `5-3` is refused.
- **Layout means nothing.** A declaration ends at its closing brace, or,
  for a relation without one, where the next declaration starts.
- **`starts STATE` is the first line of a lifecycle** that has states, and
  is always printed: where a record begins, and where reachability is
  measured from. A lifecycle with a circle could not show it otherwise.
- **A field's name alone** says it is required here and typed by a parent.
  A field nobody types is `k: any`. A field named `lifecycle` or `via`
  standing alone is in backticks.
- **Three tokens of lookahead, at four places**: `some x: S | F` against
  `some S` (a name, then `:` or `,`, or `disj`); a field named `lifecycle`
  or `via`, or a kind named `list` before a field named `of` (the next
  token is `:` or `?`); a state named like a mark word (the next token is
  `->`).

The five places an outside review found two readings in the first draft of
this grammar, and what each is now (each is a test of the prototype reader):

| Was | Now |
|---|---|
| A bare word could be a value or a variable, and two records could not be compared | A value is text in quotes. `a = b` and `a != b` compare records; `disj` is Alloy's |
| No precedence | Alloy's, written into the grammar's levels above |
| `final a b` swallowed the next line's state | `final a, b`: a list with commas |
| A change and a "through" mark began alike | Every mark begins with its word: `through b: a -> c`. A state may still be named `final`: the second token decides (`final -> x` is a change) |
| `list of a \| b`, and names that are also words | `list of` binds one alternative; several stand in brackets, and `list of a \| b` is refused with both forms shown. Words are reserved as below |

**Words.** The words of a formula are never a bare name: `all`, `some`,
`no`, `lone`, `one`, `disj`, `and`, `or`, `not`, `implies`, `iff`, `in`,
`true`, `false`. Alloy reserves more (`let`, `set`, `sum`, `none`, …);
they are not reserved here, because a vocabulary's own words matter more
than words this language does not use, and if one is ever taken `fmt`
puts the names that collide in backticks. Every other word (`kind`,
`rule`, `final`, `source`, `gate`, …) is a word only where it stands, so
a kind may be named `rule` or `is`. The six type words `text`, `int`,
`bool`, `null`, `any`, `ref` cannot be the name of a kind.

**Names in a rule.** After `:` and `in` stands a set: a variable, a kind,
or a text that is a record's ID. After `.` stands a relation or a field of
the record before it; a reference field gives its record, any other field
its value. A variable may not have the name of a kind, a relation or a
field, so no reading depends on what is in scope
(`error[name.shadow]`).

**A field that is absent** equals nothing: `s.env = d.env` is false when
either has no `env`, and `!=` is its negation. A record whose file did not
read makes either `unknown`.

**A rule is checked against the declarations before any record is read.**
Every set and operand has a type (which kinds, or which values) and a
count (one, or many), from the declarations. A relation or a field that
the record before the `.` does not have is refused (`name.unknown`); so
is a field asked of many records (`rule.many`); so is a value that the
field's declaration does not allow:

```text
error[value.undeclared]: no state of a service is "retierd"
 --> .writfold/vocabulary/harbor.vocab:52:74
  = help: its states are "planned", "active", "deprecated", "retired"
```

Without this a misspelt value makes the atom false of every record, and a
rule that begins with `no` then holds of every KB. An `&` of two kinds
that share no record is a warning. The check is tested, not proved; it
can only refuse.

### Three decisions the owner asked for

**Values are quoted in rules; states are bare in a lifecycle.** In a
lifecycle block every word between the arrows declares or names a state
and nothing else can stand there, as a kind's name is bare where it is
declared; in a rule the same place can hold a variable, so a value is
marked as one.

**Several parents.** `kind database is workload, audited "…" { }`. A trait
is an abstract kind that carries fields and no lifecycle; it needs no word
of its own. What must hold, each a law with a planted mistake:

| Law | Statement | Planted mistake |
|---|---|---|
| `parents_any_order` | No verdict and no digest depends on the order the parents are written in. The normal form lists a kind's ancestors by distance, then by name, and names a lifecycle with every ancestor that states it | the first parent's field wins; ancestors in the order of a walk |
| `field_meet` | Of the declarations of one key that reach a kind (its own, and those of its ancestors), one must narrow every other; that one is the field. A kind may state it itself to bring two parents together. If none does, it is a fault that names two that do not agree (`error[field.conflict]`) | the two are merged in silence; the nearest wins |
| `one_lifecycle` | Among a kind and all its ancestors at most one lifecycle is named, by however many of them | the nearest wins |
| `kinds_acyclic` | No kind is its own ancestor | a cycle that the walk's fuel hides |
| `is_is_reach` | `x in K` is a path over `is`, in three values: `yes` by one path of declarations that read; `no` only when every file of the vocabulary read and there is no path | "no path" told with a vocabulary file unread |

Three cases from an outside reading that the first wording left open, and
what `field_meet` says of each: a parent that narrows a grandparent's
field and a second parent that only inherits it give the narrower one,
in either order; two parents with ranges `0..10` and `5..20` are a fault
until the kind states `5..10` itself; two parents that name the same
lifecycle are one lifecycle.

The last is the closure of the rule core (`reachT`), so the kernel is
`rule::reach` and the hiding law is the one already proved for a closure.
The cost: `KindDecl.parent : Option Name` becomes a list; the proofs that
walk one chain of parents (`Ontology.lean`, `Kinds.lean`, `Instance.lean`,
`Where.lean`'s `is:`, `OntologyCases.lean`: about seventy lines name
`parent`, under perhaps four hundred of proof) are restated over a graph,
and #1660's hiding law for kinds with them. It is a proof run of its own,
after #1660 because both change those files, and before the language so
that the language is only a surface: until then today's files take
`is_a = ["workload", "audited"]`
([#1814](https://github.com/writfold-dev/writfold/issues/1814)). It breaks
no law: a second parent only adds obligations.

**A reference that is a link.** `owner: team via owned-by` is #1725's `ref`
field that names its relation: one reference, one edge. It is the form of
case 1.

## The reader: forgiving, and the parser still not trusted

A reader that misreads a file in silence would hand the proved kernels a
vocabulary nobody wrote. The first draft kept the parser out of what is
trusted by refusing any file that was not in the one canonical form. That
made spare brackets a fault, which is wrong for a language people and
models write. The check is kept and the refusal is dropped, by one change:
**the tree keeps what the author wrote.**

1. **Lex.** Bytes to tokens, each with its span.
2. **Check the lexer's output**, by a function that does not share its
   code (`tiles`): the spans cover the file with no gap; each token is a
   token of its sort by a rule of its own (a text has no quote inside and
   no newline; a name is whole; a symbol is the longest that starts
   there); a blank holds only blanks; a comment starts with `--` or `//`
   and is the rest of one line. So nothing dropped holds a declaration,
   and no token holds two.
3. **Parse** into a tree that keeps the spelling: a bracket is a node, the
   members are in the order written, `&&` is recorded as `&&`. The parser
   only proposes this tree.
4. **Test the tree** (`shaped`): it is a tree of the grammar. This is the
   grammar as a predicate on a tree, node by node, with no search and no
   lookahead: an `or` does not stand under an `and` without a bracket, a
   quantifier is the last thing of its formula, a field's type is one
   type, a line of a lifecycle is one line.
5. **Print the tree and compare** (`unparse`): it emits only what the tree
   holds. If its tokens are not the file's tokens, the file is not read,
   and the message names the first token that differs.
6. **Take the meaning** (`meaning`): brackets go, a symbol becomes its
   word, and what is a set gets one order: declarations, members, parents,
   the ends and properties of a relation, the lines of a lifecycle. A
   formula keeps its order. This is the vocabulary's normal form, and its
   digest is `identity=`.

Steps 4 and 5 together say: this is a tree of the grammar whose tokens are
the file's. The grammar has one tree for a list of tokens
(`unparse_injective`, below), so it is *the* tree, whatever the parser
did. A parser that drops a declaration, a member or a `not` fails step 5;
one that reads `and` looser than `or`, lets a field take the next field,
or ends a quantifier early fails step 4. The prototype has six such
trees, each with the right tokens and the wrong shape, and a parser with
`and` and `or` at one level: all are refused.

What is trusted: `tiles`, `shaped`, `unparse`, `meaning`, each a function
over a list or a tree with no choice in it. What is not trusted: the
lexer and the parser, which is where the lookahead and the mistakes are.

**`kb vocab fmt` writes the one form.** Words for symbols; only the
brackets the precedence needs; two spaces of indent; one space between
tokens and nothing aligned; a member a line; one blank line between
declarations; a rule's formula on one line, broken after its first `|`
when it passes 100 columns. The order of declarations and of members is
the author's, and comments stay on their lines: order is how a person
groups, and identity does not depend on it. Before it writes, `fmt` reads
its own output and compares the meanings (print, read again, the same
tree); a difference is a bug of the tool and nothing is written.

**What this does not catch**, said plainly: a wrong idea of what a word
means, shared by everything (to take "source per target" for the other
end). Nothing mechanical finds that; the words are a table that a person
reads, and each has a fixture with a KB whose verdict is known. And
`shaped` is the grammar a second time: a rule missing from both it and
this page would not be seen by either.

**A file that is not read is unread**, as today (law U, and the hiding law
of #1660): its folder's flag goes down and what it could decide is
`unknown`. A fault anywhere in a file hides every declaration in it; the
reader does not guess the rest. One declaration a file stays possible.

The prototype does these six steps and the formatter in about a thousand
lines of Python, tests included. Its self-test:

- reads the two example vocabularies, the reference page's example and
  the eight cases, and checks that each is in the one form;
- has the five ambiguities among thirty-seven texts that must be read or
  refused, and seventeen pairs with one or another meaning;
- on 3,000 generated formulas, with the brackets their shape needs and
  some it does not: the tree is a tree of the grammar, the reader gives
  exactly that tree back from its tokens, and the one form reads with the
  same meaning;
- the six trees and the text above that must not be believed;
- a tree with its last declaration removed, which does not print the file.

The prototype's formatter does not keep comments.

### Proof obligations of the reader

- `read_is_shaped_and_printed`: a module is accepted only if its tree is
  `shaped` and `unparse` of it is the file's tokens. Checked at every
  read.
- `unparse_injective`: two shaped trees with the same tokens are one tree.
  This is the statement that the grammar has one reading. Owed in Lean
  over the tree type; until then the property test over generated trees
  (`parse (unparse t) = t` for every shaped `t`), which the prototype runs
  for formulas.
- `meaning_ignores_spelling`: brackets, symbols and order do not change
  `meaning`; `fmt_keeps_meaning`: checked at every `fmt`.
- `tiles_loses_nothing`: if `tiles` accepts, every byte outside a token is
  blank or in a one-line comment.
- Mutants: an `unparse` that drops a field's `?`; a `tiles` that lets a
  comment hold a newline, or a text hold a quote; a `shaped` that lets a
  bare `or` stand under `and`; a `meaning` that sorts the two sides of
  `implies`; and of the parser, to show it is not believed: one that stops
  at the first closing brace, one with `and` and `or` at one level.
- Tested and unproved: the lexer, the parser, the messages.

## The ten likeliest mistakes, and what each is told

Each refusal names the place, says what was read, and gives the corrected
line. These ten are fixtures.

```text
error[value.bare]: `retired` is no variable, kind or relation
 --> .writfold/vocabulary/harbor.vocab:52:44
  = help: a value is written in quotes: a.state != "retired"

error[rule.no-set]: the quantifier does not say what `s` ranges over
  = help: all s: service | s.env = "prod"

error[word.alloy]: `sig` and `extends` are Alloy's words for another thing
  = help: kind service is workload { }

error[name.unknown]: `dependsOn` is no relation or field of a service
  = help: did you mean: s.depends-on

error[rule.form]: a rule's formula stands in braces
  = help: rule same-env "…" { all s: service, d: s.depends-on | s.env = d.env }

error[field.count]: `lone` counts in a rule; an optional field has a `?`
  = help: criticality?: "low" | "medium" | "high"

error[rule.many]: `s.depends-on` is many records, and `.state` is asked of one
  = help: some d: s.depends-on | d.state = "retired"

error[state.quoted]: a lifecycle names its states bare
  = help: planned -> active

error[word.equals]: one `=` compares
  = help: s.env = d.env

error[policy.cost]: `s` and `d` are joined by no link: 6,000 × 4,000 pairs
  = help: take the second from the first: all s: service, d: s.depends-on & database | …
```

## Editors and the forge

The owner assumed the files would open as Alloy. What is true (checked on
the web on 27 December 2026; one search each, so "none found" is not "none
exists"):

- Alloy files end in `.als`. GitHub's Linguist knows the language by that
  extension and colours it with a grammar of scope `source.alloy`. VS Code
  has community extensions, one with Alloy's own analyzer as a language
  server; Emacs has `alloy-mode`; Sublime Text has a package. Nothing was
  found for Vim or JetBrains.
- An Alloy grammar would colour rightly in our text: the words of a rule
  (`all`, `some`, `no`, `lone`, `one`, `disj`, `and`, `or`, `not`,
  `implies`, `iff`, `in`), `abstract`, `--` and `//` comments, `->`, and
  (expected, not tested) texts and numbers. It would leave plain: `kind`,
  `is`, `relation`, `rule`, `lifecycle`, `extend`, the types and the count
  words. It may split a hyphenated name at its hyphen, since Alloy has a
  minus.

| | Our files as `.als` | `.vocab`, mapped to Alloy's colours | `.vocab` with a grammar of ours |
|---|---|---|---|
| A Git forge | coloured as Alloy | coloured as Alloy, by one line: `*.vocab linguist-language=Alloy` in `.gitattributes` (Linguist's documented override) | not used by the forge: Linguist takes a new language only once it is in wide use |
| VS Code | coloured; an Alloy extension with the analyzer marks every `kind` an error | `"files.associations": {"*.vocab": "alloy"}` where an Alloy extension is installed | a folder with `package.json` and the grammar, copied to the extensions folder or installed as a `.vsix`; all words coloured |
| Neovim, Vim | nothing built in | nothing built in | they do not read TextMate grammars: a `syntax/vocab.vim` and an `ftdetect` line, written from the same table |
| Alloy's own tools | refuse the file | never see it | never see it |

The harness colours the files itself in every case, through
`writfold-syntax`.

**Recommended: `.vocab`, a grammar of ours for editors, and the one
`.gitattributes` line for the forge.** Not `.als`: the files are not Alloy,
and an extension that names them so promises a tool that will refuse them.

**One table of words.** `writfold-syntax` gets the table (the prototype's
`WORDS`: formula words, declaration words, words inside a block, types,
values). The reader takes its reserved words from it; `xtask` writes
`editors/vocab.tmLanguage.json`, `editors/vscode/package.json` and
`editors/vim/syntax/vocab.vim` from it; a test fails when a written file
is not what the table gives, and when the reader matches a word the table
does not hold ([#1816](https://github.com/writfold-dev/writfold/issues/1816)).

## Where it applies

The vocabulary and its rules, and nothing else. Records stay data. Gates,
flows, plans, guard rules, delivery modes, tools, profiles and settings
stay TOML: they say what to run and when, a key and a value is their
natural form, and the harness's guard rules name operations and must keep
doing so. The two small grammars in strings that were in the vocabulary
(a lifecycle edge, a relation pair) go with the language; the plan step and
the tool line are outside it and are named in the tracker.

## In place of the experiment

The experiment would have told us whether models write, repair and read
this language as well as TOML. It is not run, so that is **not known**. The
language is near two notations models have seen much of, which is a reason
to expect it to go well and not evidence that it does. Three things stand
in, none of which costs a provider call:

1. **The reference page**, 80 lines, with one example and one table. It
   is what `kb vocab help` prints, what the Writfold skill points to, and
   it is read by a test (its example must read).
2. **Errors that give the corrected line**, the ten above first.
3. **A count from the sessions there are.** Every refusal of a `.vocab`
   file has a code. From the session records already kept, count the
   writes of a `.vocab` file that were followed by a refusal naming it, by
   code. What would be changed, and when:
   - one code is more than half of the refusals: its message and the
     reference page get the example; if it is a spelling, the spelling is
     read and printed in the one form, as Alloy's symbols are;
   - more than one first write in five is refused after that: the form
     that fails is given a keyword of its own (as `acyclic` is one for a
     formula);
   - rules across a link still fail more than one time in three: a short
     list of named shapes is added beside the formulas.

## The languages studied

Read from their documentation and papers; *fetched* where a page was read,
the rest from memory.

| Language | Taken | Not taken |
|---|---|---|
| **Alloy 6** (*fetched*: the language reference and the Alloy 6 page) | the formula language whole, and its meaning on a given instance; `abstract` | the search within a bound, scopes, integers of a bit width, `var` and time |
| **Forge** (*memory*) | a language in stages: keywords first, then rules | |
| **Soufflé** (*memory*) | declared, typed relations, so a misspelled name is an error | general recursion: no rule found needs it |
| **Cedar** (*fetched*: arXiv 2407.01688) | a Lean model with the Rust tested against it; a parser tested by round trip. Here the kernels are proved Rust, and the reader is checked at every read | |
| **CUE**, **Dhall** (*memory*) | total by construction; "a declaration only withholds" | an evaluator to own |
| **TypeQL** (*memory*) | a count on a role, in words | roles with more than two ends |
| **Prisma**, **EdgeDB** (*memory*) | a field a line, `?`, `abstract`, a link as a typed field, several parents | their generators and servers |

**What of Alloy's meaning carries over.** Alloy asks whether an instance
exists within a bound and answers by search. Writfold has the instance: the
KB. Evaluating a formula on a given instance is what Alloy's own evaluator
does, and it is polynomial for a fixed formula. So the logic carries over
whole and the analysis does not. One more thing carries over: Kodkod, the
engine under Alloy, takes a partial instance, a lower and an upper bound
for each relation. A KB with unread files is exactly that, and it is where
the third value comes from.

## From TOML, by one command

`writfold kb vocab fmt` on a vocabulary still in TOML writes it as
`.vocab` files, checks that the vocabulary read from them has the same
`identity=` as the one read from the TOML (the normal form's digest, so
the check is exact), removes the TOML and adds the `.gitattributes` line.
`kind=vocab` citations name declarations and carry the normal form's
digest, so each stays `fresh`. On a vocabulary already in the language
`fmt` writes the one form; `fmt --check` says whether it is in it;
`fmt --stdout` prints the model on one page and writes nothing. The
release that reads `.vocab` reads no TOML vocabulary: it names the command.

Every construct of today's grammar
([the vocabulary grammar](../writfold/vocabulary-grammar.md)) has its
form, checked against the accepted fixtures of that grammar:

| Today | In the language |
|---|---|
| a name with a leading digit, a `.`, two hyphens, or a word of a formula | in backticks |
| a subdirectory as a namespace | the same: a `.vocab` file in a subdirectory declares in that namespace, and a short name resolves as today |
| `required = ["k"]` with no `[field.k]` | `k: any`; `k` alone where a parent types it |
| `[field.k]` not in `required` | `k?: …` |
| `type = "ref"` with no `to`; with `to` | `ref`; the kinds, with a bar between |
| `minimum`, `maximum`, either alone, with a sign | `int -5..`, `int ..10`, `int 0..9` |
| `enum` of strings; of integers | `"a" \| "b"`; `1 \| 2 \| 3` |
| `format`; `nullable`; `items` | `text(date)`; `\| null`; `list of` |
| a relation with no `from` or no `to`; `pairs` | `any` at that end; pairs with a comma between |
| `each_from` | a count of `target per source` |
| the first of `states` | `starts a` |
| any other state that no edge names | `state b, c` |
| `past` | `after the fact` |
| `[needs]` with `gate:<id>` | `needs gate id` |
| `never`, `through`, `reaches_final = ["*"]`, `reaches_final = ["a"]` | `never a -> b`, `through z: a -> b`, `all reach final`, `reach final from a` |

One thing has no form, and the command stops and names it: a `[needs]`
entry that is not `gate:<id>`. Today's reader takes any string there and
no release ever acted on another.

## Compatibility and reversibility

Nothing is owed to an older binary. Going back is `kb vocab fmt --toml`
for a vocabulary that uses no rule; a vocabulary with rules has no TOML
form, which is the point of the ruling.

## Alternatives

- **Named rule shapes in TOML and no language.** Fewer things to own, and
  seven of the eight rules of the guides that need more than a keyword. Of
  58 rules from two public rule libraries it says about two thirds of
  those that need more than a keyword, and none of the rest
  ([the recount](2026-12-26-rules-over-records.md#rules-people-really-write)).
  Declined by the ruling; its shapes return as keywords only if the count
  above says formulas fail.
- **Refuse every spelling but one**, the first draft's reader. The parser
  was outside what is trusted and a spare bracket was a fault. Replaced.
- **Alloy itself, as `.als`.** Its tools would refuse the files, its
  integers and strings are those of a model finder, and it has no place
  for a description, a gated change or an optional field.
- **A general configuration language** (CUE, Dhall, Nickel). An evaluator
  to own and no record model.

## Rollout

After the core ([rules over records](2026-12-26-rules-over-records.md#rollout),
steps 1 to 3):

1. `kb vocab fmt --stdout` on today's TOML: the printer alone
   ([#1761](https://github.com/writfold-dev/writfold/issues/1761)). It
   decides nothing and may ship at any time.
2. The reader, with the check at every read, declarations and rules
   together, and `fmt` as the one command from TOML
   ([#1815](https://github.com/writfold-dev/writfold/issues/1815)).
3. The table of words, the editor files and the forge line
   ([#1816](https://github.com/writfold-dev/writfold/issues/1816)).
4. The reference page in the guide and the count
   ([#1762](https://github.com/writfold-dev/writfold/issues/1762)).

## Unresolved questions

For the owner, each with its default.

1. **The extension.** Default: `.vocab`.
2. **`?` and `list of`, or Alloy's `lone` and `set` before a field's
   type?** Default: `?` and `list of`, the notation of typed records, as
   the eight cases were shown.
3. **Does `fmt` sort declarations and members**, or keep the author's
   order? Default: it keeps it; the command that moves a vocabulary from
   TOML writes kinds, lifecycles, relations and rules, each by name.
4. **Should a write be refused when it breaks a rule?** (An idea from the
   outside reading: ten rules cost milliseconds in process.) Default: no.
   A change of several writes passes through states that break a rule
   ("every service has an owner" between the record and its link), so a
   refusal at each write would need changes that are taken whole. The
   write judges `acyclic` and the counts, as today; the rest is the gate.

## Decision log

- 2026-12-26: Drafted as a candidate with an experiment to decide.
- 2026-12-27: A second outside reading, asked to break the grammar and
  the reader. Taken, each now a test of the prototype: a parent named
  `is` vanished from the meaning; the grammar as written had two readings
  of a quantifier before `or`, and lacked the symbols; `!in`; a bound that
  is no number was called a bug of the reader; `not through` without a
  path; a kind named like a type; a carriage return alone hid a rule from
  the reader that an editor shows; names and seven constructs of today's
  vocabularies had no form (backticks, signed and open ranges, integer
  alternatives, `any`, `ref`, `state`, `reach final from`); the laws for
  several parents left three cases open (`field_meet`). Taken as an idea:
  a rule is checked against the declarations before any record is read.
  Parked: rules judged at the write.
- 2026-12-27: The owner ruled: the language is adopted for the vocabulary
  and its rules; the experiment is not run. An outside review found five
  ambiguities in the grammar and that refusing a file for a spare bracket
  made the language brittle; both taken. The owner asked for forgiving
  reading with `kb vocab fmt`, quoted values, several parents, and
  `via`; all four taken, none breaks a law.
- 2026-12-27: accepted at the curation of the six studies of 26 and 27
  December 2026 (the owner accepts by default and reviews afterwards).
  Reason: the owner's ruling of 27 December 2026 on the language. The
  printer, the editors and the reference page come first and change no
  file; the files of a vocabulary change once, in v0.6.0-dev.92.2, through
  `kb migrate`. First release: v0.6.0-dev.91.7.7; the order is in
  `docs/writfold/release-plan.md`.
- 2026-12-27: amended as the printer was built (#1761), the owner having
  read the printed page: `list of` binds one alternative and several stand
  in brackets; `after the fact` for `on record`; `starts STATE` is the first
  line of a lifecycle, because the first of `states` is where a record
  begins; a field's name alone is required here and typed by a parent; the
  escapes of a text are listed and no others are read. Printed: changes,
  a blank line, then `state`, `final`, `never`, `through`, `all reach final`,
  `reach final from`. The order of an enum's values is kept, as a scale;
  what a sorted normal form does to today's digests is settled with the
  change of the files (#1783, #1815).
