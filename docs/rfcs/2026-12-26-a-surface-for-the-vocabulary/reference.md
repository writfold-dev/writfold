# The vocabulary language on one page

A vocabulary says what the records of a KB are and what must hold of them.
It lives in `.writfold/vocabulary/*.vocab`; every file is read, in any
order. `kb vocab fmt` writes the one form; `kb vocab check` judges the KB.

```text
abstract kind workload "Anything that runs" {   -- abstract: no record is a bare workload
  owner: team via owned-by                      -- one team; the field is also an owned-by link
}

kind service is workload "A deployed process" { -- is: every field and rule of workload holds
  lifecycle service                             -- its states and changes, below
  locator: text
  env: "prod" | "staging"                       -- one of these words
  criticality?: "low" | "medium" | "high"       -- ?: may be absent
  latency_budget_ms?: int 0..60000
  tags?: list of text
}

lifecycle service {
  planned -> active
  active -> retired on record                   -- only recorded after the fact
  deprecated -> retired needs gate decommission
  final retired
  never retired -> active                       -- no path, however long
  through deprecated: planned -> retired        -- every path passes it
  all reach final
}

relation depends-on: workload -> workload "What it needs to work" {
  acyclic
}

relation writes: service -> database "The service that writes it" {
  at most one source per target                 -- or: one, some; target per source
}

rule same-env "A service and its database share an environment" {
  all s: service, d: s.depends-on & database | s.env = d.env
}
```

**Kinds.** `kind NAME is PARENT, PARENT "description" { fields }`. A field is
`key: type`; `key?:` may be absent. Types: `text`, `int`, `int 1..9`, `bool`,
`text(date)`, words in quotes joined by `|`, a kind (a reference to a
record), `list of` any of these. `via RELATION` makes the reference a link.
Fields of all parents apply; the same key in two parents must be declared
alike; at most one lifecycle comes from the parents. `extend kind decision
{ risk?: "low" | "high" }` adds a field to a built-in kind.

**Rules** are Alloy's formulas. A rule holds, is violated (it names the
records), or is unknown (it names the file that did not read).

| Write | Meaning |
|---|---|
| `all x: service \| F` | F of every service. Also `some`, `no`, `lone` (at most one), `one` |
| `no disj a, b: service \| F` | no two different services |
| `d: s.depends-on` | the records `s` links to; `s.~depends-on` those that link to `s` |
| `d: s.^depends-on` | over one hop or more; `not through gateway` skips paths through one |
| `s.env`, `s.state`, `s.owner` | a field's value; a reference field gives the record |
| `=` `!=` `<` `<=` `>` `>=` | values, or records: `a != b` |
| `x in database`, `x in a.r` | is of the kind; is among them. `not in` |
| `some s.runbook`, `no s.~writes` | has one; has none |
| `A + B`, `A & B` | either set; both |
| `not`, `and`, `implies`, `iff`, `or` | binding in this order, tightest first; `( )` group formulas |

A word in quotes is a value (`s.state = "retired"`) or, where a record
stands, its ID (`x in "harbor-api".^depends-on`). A bare word is a variable,
a kind or a relation. States are bare only inside `lifecycle { }`, where
they are declared. `--` starts a comment. Names keep hyphens: no minus.

**If you know Alloy:** quantifiers, connectives, precedence, `.`, `^`, `~`,
`+`, `&`, `in`, `disj` are Alloy's; `&&`, `||`, `!`, `=>`, `<=>`, `=<` are
read and printed as words. Not here: `sig` (`kind`), `extends` (`is`), `-`,
`*`, `let`, `fun`, `pred`, block comments, brackets round a set, scopes and
commands. Nothing is searched: a rule is judged on the records there are.

**Every quantifier names its set.** Take a second variable from the first
(`d: s.depends-on`): two kinds with no link between them make too many pairs.
