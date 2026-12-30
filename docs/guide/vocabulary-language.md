# The vocabulary language on one page

What the records of a KB are and what must hold of them: every file under
`.writfold/vocabulary/**/*.vocab` (subdirectories are namespaces). `writfold kb vocab fmt`
writes the one form; `writfold kb vocab fmt --check` checks it; `writfold kb vocab fmt --stdout`
prints the whole vocabulary on one page. A legacy TOML vocabulary is converted in one step by
`writfold kb vocab fmt` (or `writfold kb migrate`), preserving `identity=` and `kind=vocab`
citations.

## An example

A small estate of services, databases and rules:

```text
kind team "People who own things" { }

abstract kind workload "Anything that runs" {
  env: "prod" | "staging"
  owner: team via owned-by
}

kind database is workload "A store with a schema" {
  lifecycle service
}

kind service is workload "A deployed process" {
  lifecycle service
  locator: text
  owner
  criticality?: "low" | "medium" | "high"
  latency_budget_ms?: int 0..60000
  regions?: list of ("eu" | "us")
  review_by?: text(date) | null
}

lifecycle service {
  starts planned
  planned -> active
  active -> deprecated
  active -> retired after the fact
  deprecated -> active
  deprecated -> retired needs gate decommission

  final retired
  never retired -> active
  through active: planned -> retired
  all reach final
}

relation depends-on: service -> database, service -> service "What it needs to work" {
  acyclic
}

relation owned-by: workload -> team "Who answers for it" {
  one target per source
}

relation writes: service -> database "The service that writes a database" {
  at most one source per target
}

rule same-env "A service and its database share an environment" {
  all s: service, d: s.depends-on & database | s.env = d.env
}
```

## Kinds, lifecycles and relations

**`kind service is workload "A deployed process" { … }`** declares a sort of record.
`is workload` (or `is a, b`) means every field and rule of those parents holds for it too.
**`abstract kind workload`** is never a record's own kind: only a non-abstract subkind fits.
**`extend kind decision { … }`** adds fields to a built-in record kind (`decision`, `ticket`,
`investigation`, `signature`, `correction`, `runbook`).

**`lifecycle service`** inside a kind names the lifecycle its records move through. A
kind without the line inherits the one of a parent kind.

**`locator: text`** is a required field. **`criticality?:`** has a `?`: a record may leave it
out. **`owner`** alone means required here and typed as a parent types it. **`key: any`** is
an untyped required key.

**`text`, `int`, `bool`** are the plain types. Also `text(date)` (or `datetime`,
`duration`), a range such as `int 0..9` or `int 1..`, and `ref` (any record).

**`owner: team`** means a reference to a record of kind `team`. Adding **`via owned-by`**
also produces an `owned-by` link for rules and queries.

**`"low" | "medium" | "high"`** (or `1 | 2 | 3`) is a closed set of values; kinds join the
same way (`team | person`). **`list of text`** or **`list of ("eu" | "us")`** is a list.
**`| null`** allows `null`.

**`starts planned`** is the first state of a lifecycle. **`planned -> active`** is a change;
**`after the fact`** marks a change recorded only once it has happened, with a note saying
why. **`needs gate decommission`** holds the change back until that gate passes.
**`state paused`** lists a state no change mentions. **`final retired`** ends a record.
**`never retired -> active`**, **`through active: planned -> retired`**, **`all reach final`**,
and **`reach final from a, b`** are lifecycle invariants checked on the table.

**`relation writes: service -> database "…"`** declares a link and its ends (`any` for any
kind; `a -> b, c -> d` for explicit pairs). Inside `{ … }`: **`lifecycle NAME`**,
**`one|some|at most one target per source`**, **`one|some|at most one source per target`**,
and **`acyclic`** (refused at `record link` when a cycle would form, and checked by
`kb vocab check`).

## Rules

Rules are Alloy's first-order formulas evaluated over the KB's records by `kb vocab check`
(or `kb vocab check --rule NAME`). A rule holds, is violated (naming the breaking records),
or is unknown (naming what did not read, or `reason=work-limit` / `reason=moving`).

| Write | Meaning |
|---|---|
| `all x: service \| F` | `F` holds for every service; also `some`, `no`, `lone` (at most one), `one` |
| `no disj a, b: service \| F` | no two distinct services satisfy `F` |
| `d: s.depends-on` | records `s` links to; `s.~depends-on` records that link to `s` |
| `d: s.^depends-on` | one hop or more; `not through gateway` skips paths through a `gateway` |
| `s.env`, `s.state`, `s.owner` | a field value, state, or referenced record |
| `=` `!=` `<` `<=` `>` `>=` | compare scalar values or record identity (`a != b`) |
| `x in database`, `x in a.r` | membership in a kind or set; `not in` |
| `some s.runbook`, `no s.~writes` | non-empty or empty set/field |
| `A + B`, `A & B` | union or intersection of sets |
| `not`, `and`, `implies`, `iff`, `or` | logical connectives in precedence order; `( )` group formulas |

A word in quotes is a value (`s.state = "retired"`) or a record ID (`x in "harbor-api".^depends-on`).
A bare word is a name (variable, kind, relation, or field after `.`); `true`, `false` and
numbers are the only bare values. States are bare only inside `lifecycle { }`. Unusual names
(a leading digit, a `.`, or a keyword such as `in`) stand in backticks: `` `2fa` ``.
`--` or `//` starts a line comment.

**If you know Alloy:** quantifiers, connectives, precedence, `.`, `^`, `~`, `+`, `&`, `in`,
`disj` are Alloy's; `&&`, `||`, `!`, `=>`, `<=>`, `=<` are accepted and formatted to `and`,
`or`, `not`, `implies`, `iff`, `<=`. Not here: `sig` (`kind`), `extends` (`is`), `-`, `*`,
`let`, `fun`, `pred`, block comments, scopes. Take a second variable from the first
(`d: s.depends-on`): two unlinked kinds whose product exceeds 10,000,000 pairs are refused by
`kb lint` (`policy.cost`).

## Formatting and editors

`writfold kb vocab help` prints this page. `writfold kb vocab fmt` keeps your declaration
order and rewrites every file into canonical form (verifying that meaning is unchanged).
Colours ([how](../../editors/README.md)):

- **VS Code:** copy `editors/vscode` into your extensions folder. The Writfold harness
  colours a `vocab` code block by itself.
- **Vim and Neovim:** copy the two folders of `editors/vim` into your configuration.
- **A Git forge:** `*.vocab linguist-language=Alloy` in `.gitattributes`.
