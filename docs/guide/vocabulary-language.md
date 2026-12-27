# Your vocabulary on one page

`writfold kb vocab fmt --stdout` prints every kind, lifecycle and relation you declared as
one page, in a small language made for reading. It only prints. You still write the
vocabulary in [TOML](vocabulary.md), and Writfold does not read `.vocab` files yet.

## An example

A small estate of services and databases:

```text
kind team "People who own things" { }

kind workload "Anything that runs" {
  env: "prod" | "staging"
  owner: team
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

relation depends-on: service -> database, service -> service "What it needs to work"

relation owned-by: workload -> team "Who answers for it" {
  one target per source
}

relation writes: service -> database "A service that writes a database" {
  at most one target per source
}

-- Built in, each from any record to any: alerts-on, consumes, defines-contract-for, deploys,
-- documents, implements, monitors, produces.
```

## Each part

**`kind service is workload "A deployed process" { … }`** is one sort of thing you keep
records of. `is workload` means every field and rule of `workload` holds for it too.

**`lifecycle service`** inside a kind names the lifecycle its records move through. A
kind without the line takes the one of the kind above it, if that has one.

**`locator: text`** is a field every record must have. **`criticality?:`** has a `?`: a
record may leave it out.

**`owner`** alone, with no type, means: required here, and typed as a kind above types it.
**`key: any`** is a required key that no kind types.

**`text`, `int`, `bool`** are the plain types. Also `text(date)` (or `datetime`,
`duration`), a range such as `int 0..9` or `int 1..`, and `ref`, the name of any record.

**`owner: team`**: a kind's name as a type means the name of a record of that kind.

**`"low" | "medium" | "high"`** means one of these values. Kinds join the same way:
`team | person`.

**`list of text`** is a list. Several choices for each item go in brackets:
`list of ("eu" | "us")`. **`| null`** says the value may be `null`.

**`starts planned`** says which state a new record has when none is given. It is the first
line of every lifecycle.

**`planned -> active`** is a change anyone may make. **`after the fact`** marks a change
that is only recorded once it has happened, with a note saying why.

**`needs gate decommission`** holds the change back until that gate has passed.
**`state paused`** lists a state that no change mentions.

**`final retired`**: nothing leaves this state. **`never retired -> active`**: no chain of
changes leads from the first to the second.

**`through active: planned -> retired`**: every way from `planned` to `retired` passes
`active`. **`all reach final`** (or `reach final from a, b`): an end is always reachable.

**`relation writes: service -> database "…"`** is a link between records, and says who may
be at each end. `any` is any kind; `a -> b, c -> d` allows only those pairs. A
`lifecycle` in its braces names the states of the link itself.

**`one target per source`** counts the links of each record at the left end. It reads
`one`, `some` (at least one) or `at most one`.

**`-- …`** is a comment. The printer uses one to say that a file did not read
(`-- not read:`) or that something in your TOML has no form here yet
(`-- not in the language yet:`). Nothing is left out in silence: a file that did not read
is named at the top, and when two files declare one name (`x.toml` and `x.toml.toml`) both
are printed, under a line that names the two.

**Unusual names** (a leading digit, a `.`, a word such as `in`) stand in backticks:
`` `2fa` ``. In a text the escapes are `\"`, `\\`, `\n`, `\t` and `\u{…}`.

## What the page does not keep

Only the order in your files where it decides nothing. Kinds come by name, a kind before
the kinds below it; required fields before optional ones; changes from the starting state
onward. The same vocabulary always prints the same page. Two orders are kept: the state
you listed first in `states`, as `starts`, and the choices of a `"a" | "b"` as you wrote
them, so that `low`, `medium`, `high` stays a scale.

`writfold kb vocab help` prints this page. Colours ([how](../../editors/README.md)):

- **VS Code:** copy `editors/vscode` into your extensions folder. The Writfold harness
  colours a `vocab` code block by itself.
- **Vim and Neovim:** copy the two folders of `editors/vim` into your configuration.
- **A Git forge:** `*.vocab linguist-language=Alloy` in `.gitattributes`.
