# Gates

> **Status:** built in v0.3.0-dev.1; instruction gates, gate scripts, run-record checks and plan-owed gates built in v0.4.0-dev.1; checklist gates and `gate cover` built in v0.5.0-dev.1; observations as evidence built in v0.5.0-dev.3. Nothing owed reads as not met, and the self-staling note, built in v0.6.0-dev.1. Every fault of a definition reported at its line and column, built in v0.6.0-dev.2. A checklist's `own_evidence` and `evidence_from`, and `bound:` notes on shared and other-item evidence, built in v0.6.0-dev.9. A gate's `accept` list, a checklist's `not_applicable` and `none_found`, the `none-found` outcome and binding receipts and statements to their run and subject in the proved kernel, built in v0.6.0-dev.3. Scope globs proved (a `*` now also covers a literal `*` in a path) and `seq` on assessed receipts, built in v0.6.0-dev.4 (the assessed gate was removed on 21 November 2026). A second checkout of the KB's repository judged as itself, never as the run's recorded worktree, and `gate lines` agreeing with the plan's word: fixed in v0.6.0-dev.4. An unreadable gate directory reported, never read as empty, and the receiver's `handoff check`, built in v0.6.0-dev.14. A gate's declared `inputs` in its definition digest, built in v0.6.0-dev.69.

A gate is one small check with a path scope. `gate run` runs its command and keeps a receipt pinned to the exact bytes checked. `gate status` then says, on every read, whether that evidence still holds. Gates report; they block nothing unless a [guard rule](hooks.md#guard-rules) names them.

## A definition, every key

One file per gate, `.writfold/gates/<id>.toml`. It lives in the KB root (shared by every project) or in the repository it checks (versioned with the code). The same ID in both places is an error.

```toml
schema = "writfold-gate/1"         # required
id = "unit"                        # required; a slug equal to the file name
version = 1                        # required; your own revision number
class = "mechanical"               # required; mechanical | observed | attested | run-record | checklist
argv = ["scripts/check.sh", "{about.pr}", "{about.brief}"]   # required for a command gate; never a shell string
workdir = "."                      # optional; relative to the repository's top
timeout_seconds = 600              # required for a command gate; 1 to 86400
scope = ["src/**", "Cargo.toml", "!src/**/*.md"]   # required; see below
description = "the unit tests"     # optional; one line
accept = ["satisfied"]             # optional; which standings meet the gate (below)
ages_as = "ci"                     # optional; mechanical and observed repository gates: receipts age (below)
retain = ["report.json"]           # optional; mechanical and observed repository gates: files kept with the receipt (below)
unknown_exit = [127]               # optional; exit statuses that mean the check did not run (below)
premises = ["D-0042"]              # optional; mechanical, observed and run-record repository gates: KB records the check is about (below)
inputs = ["vale.ini", "styles/"]   # optional; mechanical and observed gates: files beside the definition the checker reads (below)
outputs = ["target"]               # optional; mechanical and observed repository gates: the places the command may write, which runs it contained (below)
network = "allowed"                # optional; needs `outputs`: the command needs the network
about = ["pr"]                     # optional; mechanical and observed repository gates: one-line values each run is about (below)
about_files = ["brief"]            # optional; the same, for files
```

- **`argv`** is executed directly, with stdin closed. A first element containing `/` is resolved against `workdir`; otherwise `PATH` finds it. Placeholders: `{artifacts}` (a fresh local directory for the command's own output files), `{gate}`, `{candidate}` and `{source}` (below). Any other `{name}` is refused. Since no shell reads `argv`, shell syntax in it is refused as `error[value.shell]` (from v0.6.0-dev.33, [#228](https://github.com/writfold-dev/writfold/issues/228)): an element `&&` or `||`, which the program would get as an argument so that nothing after it runs (`["true", "&&", "cargo", "test"]` used to record `pass` without running `cargo test`), and a shell reserved word as the first element (`!`, `if`, `{`, `for` …), which is no program. Write either through a shell: `argv = ["sh", "-c", "cargo fmt --check && cargo test"]`. `;`, `|`, `&`, redirections, `time`, `[` and `test` are text a program can be given and are accepted. The decision is proved (`command::direct`, linked to `Calculus.Tri.all`); since there is one definition parser, `kb lint`, `gate run` (exit 3, nothing written), `gate status` and every reader, a plan step, `deliver check` and `handoff check` refuse alike. A definition fixed this way has a new digest, so its earlier receipts read `stale`; none is relabelled.
- **`outputs` and `network`** ([#456](https://github.com/writfold-dev/writfold/issues/456)) declare what the command may write and reach. A gate that declares `outputs` (even `outputs = []`) runs *contained*: the work tree is read-only, only the named tree-relative places (created when missing; never `.git` or `.writfold`, nothing outside the tree) and `{artifacts}` are writable, the KB stays read-only, the home folder is hidden, the machine's services (docker included) are not reachable, there is no network unless `network = "allowed"`, and a system-call filter applies (the sandbox is the one `run` uses, [harness guide](harness.md)). Both keys are part of the definition digest, so changing them makes earlier receipts stale, and the receipt records `command.contained`, `command.outputs` and `command.network`. How a command starts is a proved decision (`native::run::gate_plan`, `Calculus.Run.gatePlan`). Through `writfold kb gate run` (a person, or Claude Code with no harness) a gate that declares `outputs` is contained when bubblewrap works here; a gate that declares none, or a machine without bubblewrap, runs exactly as before and its receipt says `contained = false`. Through the harness's `kb` tool (`gate run`, `gate verify`) a gate is never run uncontained: it is refused, before anything is recorded, when it declares no `outputs`, when containment is unavailable, or when it declares the network and the operator has not approved that call. For `gate run`, the harness reads the definition when the model asks, finds that the gate declares the network, and treats the call as one that reaches for the network: it asks the operator in the approval box (with the call's digest, as for `run`) unless a standing already covers the network. That finding is journaled with the call, so a replayed session classifies it as the live one did without reading the definition again. Containment is not proof: the kernel and bubblewrap are trusted.
- **Unknown keys are refused,** so a misspelt field never silently changes a gate. The files use a small TOML subset: top-level `key = value`, comments, strings, integers, and arrays of strings or of integers (one kind per array).
- **`repo:<store>/<glob>` in `scope`** (built in v0.6.0-dev.9) names paths in another repository, declared as a store in `.writfold/stores/` ([stores](stores.md)): `scope = ["src/api/**", "repo:docs/adr/**"]`. Its clone on this machine is found as citations find it and read at `origin/HEAD` (else `HEAD`), committed bytes only, never fetched; its in-scope paths join the scope digest, so a receipt, cover row or statement stops being current when they move there, exactly as for the subject's own paths. `!repo:docs/adr/old/**` excludes. A store that is not declared, not cloned here or a partial clone makes the gate not met (`why: this gate's scope names repo:docs, which cannot be read here …`), and `gate run`, `gate cover`, `gate attest` and `gate waive` refuse to record anything about it. This is how a checklist item like "the docs that describe this API still match" goes stale when either repository moves.
- **`ages_as`** (built in v0.6.0-dev.9) names a kind in the catalog (`.writfold/sources/KIND.toml`). A receipt then stands only while that kind's lifetime since it was recorded has not passed: for a gate about outside state (CI green, a bot's review) that an unchanged head cannot vouch for. An aged receipt reads `stale` with `why: the receipt aged: this gate ages as ci (.writfold/sources/ci.toml); recorded <time>`, and `gate run` makes it current again. An undeclared kind, or one with no `default_ttl`, never ages; a catalog that cannot be read leaves the gate stale. Candidate gates (delivery checks) refuse the key. The decision is the proved gate kernel with `pin::current_under` ([gate evidence spec](../rfcs/2026-11-18-gate-evidence-binding-and-pins.md)).
- **`retain`** (built in v0.6.0-dev.19, [#121](https://github.com/writfold-dev/writfold/issues/121)) names up to 8 files the command writes into `{artifacts}` (plain names: `A-Z a-z 0-9 . _ -`, not starting with `.`). After the command ends, each that is a regular file (not a symlink) of at most 1 MiB, 4 MiB in all, is published with the receipt, in the same write, at `runs/<run>/evidence/<receipt stem>/<name>`; commit it with the run. The receipt records each kept file's size and digest (`retained`) and names any declared file that was not kept (`result.evidence_missing`). A missing file makes the outcome `unknown`, never `pass`; a failing command stays `fail`. On every read (`gate status`, `gate lines`, `gate verify`, cover rows, `handoff check`) a receipt whose retained files are absent or differ from what it recorded is `[invalid]` (`retained evidence report.json is not here`, `… does not match its receipt`), so a clone without the evidence never reads the gate as met. Writfold does not read the files: what they say is the checker's. The decision is proved (`outcome_kept`, [RFC](../rfcs/2026-11-24-retained-gate-evidence.md)); candidate gates refuse the key. `runs/<run>/evidence/` is not indexed.
- **`unknown_exit`** (built in v0.6.0-dev.37, [#238](https://github.com/writfold-dev/writfold/issues/238)) lists one to eight exit statuses (1 to 255, each once; `0` is refused) that mean the check did not run: a wrapper's `127` when its checker is not installed, a shell's `126` and `127` when it cannot find or run the command. Such a status reads `unknown` with `exit=127 (listed in unknown_exit: the check did not run)`; every other nonzero status stays `fail`, and nothing can become a `pass`. The receipt records the list (`command.unknown_exit`) and is judged against its own list, never today's; `gate verify` runs again under the recorded list, and removing it by hand makes the receipt `[invalid]`. Adding the key changes the digest, so earlier receipts read `stale`, never `unknown`. The decision is the proved `gate::answered` and `gate::outcome` (`Calculus.settle`: a second reason to withhold, which can turn a `fail` into `unknown` and never anything into a `pass`). An older binary reads a receipt made under the key as `[invalid]`, so roll the key out after every machine has the release. `kb lint` also warns about an `argv[0]` that would not start (`policy.argv-builtin` for a shell builtin such as `cd`, `source` or `export`; `policy.argv-not-found` for a bare name not on `PATH` here); it runs no command.
- **`premises`** (built in v0.6.0-dev.57, [#326](https://github.com/writfold-dev/writfold/issues/326)) names the KB records the check is about: a decision, a constraint, a ticket, any record with an ID (the index's exact match; aliases are not followed). One or more IDs, each once; the order is not part of the gate. `gate run` resolves each before it starts the command: one that does not resolve (no record, two records, a file that cannot be read) refuses the run (exit 3, `not run: gate G relies on D-0042, which does not resolve here (missing: no record answers this ID); nothing run or written`). It records the Git blob ID of each record file's work-tree bytes in the receipt, reads them again after the command exits, and makes the outcome `unknown` (`result.subject_moved`, note `premise D-0042 changed while the command ran`) when one moved. A receipt then stands only while every premise is at the revision it recorded: one that moved reads `stale` with `why: no longer holds: premise D-0042 [moved]`, one that no longer resolves `[unresolved: missing|ambiguous|unreadable]`, and `gate run` makes it current again. The gate row shows a `premise:` line per declared premise. **What it claims, and what it does not:** the checker is handed nothing (no copy, no revision); a held premise says the record had these bytes when the check started, when it ended and now. It does not say the checker read the record, and an edit reverted while the command ran is not seen ([snapshot contract](../rfcs/2026-12-02-premise-pins.md#the-snapshot-contract-observed-input)). Attested, checklist and candidate gates refuse the key: a statement or a cover is not evidence and records no premise. The decision is proved (`gate::premise::evidence`, linked to `Calculus.premised`); every reader of a gate's state (`gate status`, `gate lines`, `resume`, `plan status` and `plan advance`, guards, `handoff check`, a lifecycle's `[needs]`) judges it the same way. Run-time premises of a plan step are a different thing: [`premise=` on a step](run-graph.md).
- **`inputs`** (built in v0.6.0-dev.69, [#116](https://github.com/writfold-dev/writfold/issues/116); [RFC](../rfcs/2026-12-04-gate-inputs.md)) names the configuration the checker reads: 1 to 16 paths relative to the definition's directory (what `{gate}` expands to), each a file or, with a trailing `/`, a directory bound with its whole tree. A Vale config and its styles, a dictionary, a rubric, thresholds: whatever the command reads that is not its subject. When the definition is read, every member file is listed and hashed (a file entry follows the rules of `{gate}/…`; inside a directory a symbolic link or anything but a regular file does not read; at most 2000 files and 8 MiB in all), and the members' paths and digests join the definition digest. So editing a rule only, or adding, removing or renaming one only, makes every receipt, statement, cover row, delivery check and plan pin made under the earlier definition `stale`, in every reader, while the code or the message checked is unchanged; restoring the bytes makes it current again. Files outside the declared entries change nothing. **Inputs that do not read** (missing, a directory written without `/` or a file with it, a symbolic link inside a directory, past the caps) are never an empty inventory: the definition is refused with `error[file.unreadable]` at the entry (`input styles/ is not a directory beside the definition: inputs that do not all read bind nothing, so this gate is never met here`), the gate reads `[invalid]` and owed everywhere, and `gate run` and `deliver check` refuse and run nothing. An empty directory that exists is an empty inventory. After the command exits, `gate run` and `deliver check` read the inputs again; inputs that changed (another member, other bytes, no longer readable) make the outcome `unknown` (`result.subject_moved`, note `an input changed while the command ran (…): the outcome is unknown`). **What it claims, and what it does not:** the checker is handed nothing; a bound inventory says the inputs had these members and bytes before the command, after it and now, not that the checker read them, and an edit reverted while the command ran is not seen. `gate verify` re-runs against the inputs as they are now and does not compare them. Attested, run-record and checklist gates refuse the key. The decisions are proved (`gate::input::whole`, `held` and `outcome`, linked to law I in [laws](../writfold/laws.md)). An older binary refuses the key, so such a definition reads `[invalid]` there.
- **`base`** (built in v0.6.0-dev.81, [#507](https://github.com/writfold-dev/writfold/issues/507); [RFC](../rfcs/2026-12-18-gate-change-base.md)) names a revision (a branch, tag or commit; one word, not an option) on a mechanical or observed repository gate. `{base}` in `argv` expands to the full ID of one commit: the merge base of that revision and the judged commit, resolved in the local repository and never fetched. `{base}` without the key, the key on another class or on a candidate gate, and the key with no `{base}` in `argv` are refused at their line. `writfold kb gate run NAME --base REV` names another revision for this receipt and is refused on a gate without `base`. A revision that does not resolve to exactly one commit refuses the run (exit 3, nothing run or written): `not run: gate changed needs a base, and origin/main does not resolve to one commit here (unknown revision | N merge bases | no common history | history cut by a shallow clone)`. The receipt records `"base": {"given": "origin/main", "commit": "<full id>"}`, the gate row shows `base=origin/main@91c2d0a41f3e`, and a gate without `base` writes the receipt it always wrote. **What the pin claims:** the base was this commit before the command, after it and now; not that the command used it. Every reader (`gate status`, `gate lines`, `resume`, plans, guards, `handoff check`, a lifecycle's `needs`) resolves the base again through one judgment: a base that moved reads `stale` with `why: no longer holds: base origin/release-2 [moved: was 91c2d0a41f3e, now 5d0e77c2a9b1]` even when the scope's bytes did not change; one that no longer resolves reads owed with the reason; `gate run` makes it current again. A base that moves while the command runs makes the outcome `unknown`. `gate verify` re-runs at the recorded base commit. The changed-files recipe takes it as `argv = ["sh", "{gate}/changed-scope.sh", "--base", "{base}", "--out", "{artifacts}/manifest.json", "--", "src"]` with `base = "origin/main"`. Not here: a changed-file list computed by Writfold, a base bound to the tip, a base for a whole run. The receiver may name its own base: [`handoff check --base REV` and `handoff receive --base REV`](#the-receivers-check-handoff-check).
- **Changing** the command, working directory, timeout, class, version, scope, `retain`, `outputs`, `network`, `unknown_exit`, the set of `premises`, or the set, membership or bytes of `inputs`, or the `base` revision makes earlier receipts stale. Changing comments, layout, the description or the order of `premises` or `inputs` does not.

### When a definition is wrong

Every fault of a definition is reported together, each at its line and column, with a fix when one can be named. `gate status` keeps the `[invalid]` row (its text the first fault, its source that fault's line), and a verb that needs the gate refuses with each fault drawn on stderr:

```text
$ writfold kb gate run unit
error[key.type]: `version` must be an integer, and this is a string
 --> .writfold/gates/unit.toml:3:11
  |
3 | version = "one"
  |           ^^^^^ expected an integer from 1 to 4294967295
  |
  = help: write a number without quotes: version = 1

error[key.missing]: a mechanical gate needs `timeout_seconds`
 --> .writfold/gates/unit.toml
  |
  = help: add a line: timeout_seconds = 600   (seconds, 1 to 86400)

2 errors in 1 file

writfold kb: refused: .writfold/gates/unit.toml: 2 errors
```

How to read these, the codes and `kb lint` are on [errors](errors.md).

### Classes

| Class | What it is | Met by |
|---|---|---|
| `mechanical` | a deterministic check of the repository's bytes: build, tests, lint | a passing receipt from `gate run` |
| `observed` | a command whose result also depends on the world: a service answering | a passing receipt from `gate run` |
| `attested` | a statement someone must make; it runs nothing | `gate attest` |
| `run-record` | a check over the run's own records, not code ([below](#run-record-checks)) | a passing receipt from `gate run` |
| `checklist` | items someone covers, each with cited evidence or a reason ([below](#checklist-gates)) | `gate cover` on every required item: stands as `attested` |

An attested gate has no `argv`, `workdir` or `timeout_seconds`:

```toml
schema = "writfold-gate/1"
id = "wording"
version = 1
class = "attested"
scope = ["README.md"]
description = "README follows the language guideline"
```

### Scope patterns

Patterns are anchored at the top of the repository. `*` and `?` match within one path segment. A `**` segment matches any number of segments, none included. A leading `!` excludes. A path is in scope when some pattern matches it and no exclusion does: `README.md` names only the top-level file, `**/*.md` every Markdown file. This is proved for every pattern and path ([assurance](assurance.md#proved)). Since v0.6.0-dev.4 a `*` also stretches over a literal `*` in a file name (`*a` covers `*ba`); before, such a file could fall outside the scope.

The scope decides staleness. A receipt is about the HEAD commit plus the content of the in-scope paths, uncommitted edits included. Committing the exact bytes a receipt was taken on leaves it satisfied; reverting to them makes it satisfied again.

**A gate about the KB itself.** When the subject is the KB's own repository and the scope admits `runs/` (`**`, say), every statement, cover row and receipt the run files is inside the scope: writing it changes the content it is bound to, and the gate reads `open` again (`why: a waiver exists, but for other content or another definition`). Exclude the run's own files with `!runs/**`. `gate waive`, `gate attest` and `gate cover` re-check the gate after their own write and, when this happened, add `# note: this gate's scope includes the run's own files, so the statement changed the content it is about; exclude runs/** from the scope` (built in v0.6.0-dev.1).

## Running, and the receipt

```text
$ writfold kb gate run unit
gate unit [satisfied] mechanical pass exit=0 at harbor-api@4be03f7897b6+dirty:2 scope=01cc14a55a8f paths=2 @runs/run-…/gates/unit-20261112T211036Z-f5f8fb.json:1
```

The run is `--run ID`, else the current run (this session's, else this work tree's, else the clone's shared one: [hooks](hooks.md#the-current-run-per-session-and-per-work-tree)). The repository is `--repo DIR`, else the one enclosing the working directory, else the run's recorded worktree, unless that is another checkout of the KB's own repository (a linked worktree of the same clone, or another clone holding this KB at the same place); then the enclosing repository, or the KB's own outside any. The recorded worktree is for a KB kept in its own repository, run from the KB clone. This choice is proved ([assurance](assurance.md#proved)). Exit status 0 is `pass`, any other exit status is `fail` unless the definition lists it in `unknown_exit`, and a listed status, a signal, a timeout, a failure to start or a subject that moved while the command ran is `unknown`, never a pass.

Fixed in v0.6.0-dev.4: with a KB kept in its code repository and two clones of it on one machine, the second clone was judged against the first clone's work tree and commit whenever the run had been started in the first: `gate run` ran the check there, and `gate status`, `gate lines`, `resume`, guards, `plan advance` and `watch` read it. A receipt filed from a second clone before this fix is about the first clone's commit. It stays as filed; in the second clone it reads `stale` or `open` until the gate runs again there.

The receipt is one JSON file, `runs/<run>/gates/<gate>-<UTC time>-<6 hex>.json` (fields regrouped for reading; `…` cuts digests, and the `output` block is left out):

```json
{
  "schema": "writfold-gate-receipt/1",
  "gate": "unit", "version": 1, "class": "mechanical",
  "definition": { "digest": "sha256:27977094…", "origin": "repo",
                  "path": ".writfold/gates/unit.toml", "scope": ["src/**"] },
  "run": "run-20261112T211025Z-7fe148",
  "subject": { "repo": "harbor-api", "commit": "4be03f7897b691715114a229ab1acc307f5de90f",
               "scope": "sha256:01cc14a5…", "paths": 2, "dirty": 2, "dirty_digest": "sha256:51157194…" },
  "command": { "argv": ["grep", "-rq", "with_retry", "src"], "workdir": ".", "timeout_seconds": 60 },
  "result": { "outcome": "pass", "exit_code": 0, "signal": null, "timed_out": false,
              "error": null, "subject_moved": false, "duration_ms": 6 },
  "evaluator": "writfold 0.3.0-dev.1",
  "recorded": "2026-11-12T21:10:36Z", "seq": 1,
  "digest": "sha256:f4dc7a4b…"
}
```

A gate that declares `premises` adds one top-level key, in its declared order: `"premises": [{"record": "D-0042", "path": "decisions/D-0042.md", "blob": "3f2a…"}]`; a receipt of a gate without premises is byte for byte what it was.

Receipts are a log: a rerun adds a file. Only `gate run` writes them. A hand-edited outcome, a file without the right digest and a real receipt copied under another gate's name all read as `[invalid]` and count for nothing. Output tails (the last 64 KiB of stdout and stderr) stay local and untracked; the receipt holds only their sizes and digests. Files a gate declares in `retain` are the exception (above).

### A gate about a KB record (built in v0.6.0-dev.46)

`writfold kb gate run NAME --record ID` names a KB record (an asset, say) as the receipt's subject, beside the repository: the receipt gains `subject.record` with the record's `id` and the `digest` (`sha256:`) of its file's bytes at the time. Only a gate that runs a command can take it; a run-record gate refuses it.

```text
$ writfold kb gate run decommission --record harbor-api
gate decommission [pass] mechanical pass exit=0 record=harbor-api@39b7f6933ab1 @runs/run-…/gates/decommission-20261202T091500Z-0d5b48.json:1
# note: recorded runs/run-…/gates/decommission-20261202T091500Z-0d5b48.json (pass in 5 ms)
```

```json
"subject": { "repo": "harbor-api", "commit": "4be03f78…", "scope": "sha256:01cc14a5…", "paths": 2, "dirty": 0,
             "dirty_digest": null, "record": { "id": "harbor-api", "digest": "sha256:39b7f693…" } },
```

A receipt is current for a record only when it names that record, in those bytes ([`gate::bound_record`](../writfold/laws.md)), and its definition and scope are current as for any gate. So a pass for another record, or for the same record after its file changed, is not current for it; and a record's receipts count for nothing in the repository's standing (they have their own rows in `gate status` and lines in `gate lines`, which never change the run's tally or exit status). If the record's file changes while the command runs, the receipt is `unknown` (the subject moved). This is what a lifecycle's [`[needs]`](vocabulary.md#gated-edges) asks for. A repository receipt keeps its bytes: the key is written only with `--record`. From v0.6.0-dev.50 the command receives the record: `gate run --record ID` sets the environment variable `WRITFOLD_RECORD` to the record's ID for the command it runs (a run with no `--record` clears it), so a gate can check the record it is run for; `kb find --where` reads it for [`@record`](#a-query-as-a-gate-built-in-v060-dev50). `gate verify` of a receipt that has a record subject re-runs the command with `WRITFOLD_RECORD` set to the receipt's record, and reads the record's file now: if its bytes are no longer the ones the receipt names, the answer is `inconclusive` and says so (the re-run is about other bytes), never `agree`.

### What a run is about: `about` (built in v0.6.0-dev.92)

Some checks judge one more thing than the code: a pull request, a brief, a claims file. A gate names those things, the caller gives them at each run, and the receipt records them, so a pass for one is never read as a pass for another ([#1215](https://github.com/writfold-dev/writfold/issues/1215), [RFC](../rfcs/2026-12-24-gate-about.md)).

This example runs as it is pasted. It works in a new temporary directory:

```sh
cd "$(mktemp -d)" && git init -q . && writfold kb init
mkdir -p .writfold/gates src
echo 'fn main() {}' > src/main.rs
cat > .writfold/gates/review.toml <<'EOF'
schema = "writfold-gate/1"
id = "review"
version = 1
class = "observed"
about = ["pr"]
about_files = ["brief"]
argv = ["sh", "{gate}/review.sh", "--pr={about.pr}", "{about.brief}"]
timeout_seconds = 60
scope = ["src/**"]
EOF
cat > .writfold/gates/review.sh <<'EOF'
echo "reviewing $1"
test -s "$2"
EOF
echo 'check the error paths' > brief.md
git add -A && git commit -qm start
writfold kb checkpoint --new-run --project demo --task "review a pull request" --note start
writfold kb gate run review --about pr=org/repo#12 --about brief=brief.md
writfold kb gate status
```

```text
gate review [satisfied] observed pass exit=0 at tmp.5U5uFZ1zFL@3b11c4bb7b34 about pr=org/repo#12 brief=sha256:3ecbb705bf3b scope=1919fab060db paths=1 @runs/run-…/gates/review-….json:1
```

**The names.** `about` lists names whose value is one line of text; `about_files` lists names whose value is a file. A name is `a-z` then `a-z 0-9 _`, at most 32 bytes, at most four in all, and each stands in `argv` as `{about.NAME}`, whole or part of an argument. A name that reads as a secret's (`api_token`, `ssh_key`) is refused.

**The values.** `--about NAME=VALUE`, once for each name, split at the first `=`. Nothing goes through a shell, nothing is cut and nothing is expanded again: `{gate}` or `$(…)` inside a value reaches the command as written. A text value is 1 to 256 bytes on one line, with no control character, no white space at either end, not starting with `-` and not shaped like a secret. A file is a regular file of at most 1 MiB, read once; `{about.NAME}` is the path of a read-only copy of the bytes that were digested, kept beside the output tails. A command that changes its copy makes the outcome `unknown`. A value that is missing, extra, given twice or not of these forms refuses the run, and nothing is run or written.

**The receipt** gains `"about": {"pr": {"text": "org/repo#12"}, "brief": {"file": "brief.md", "bytes": 22, "digest": "sha256:…"}}`. `file` is the path in the repository, or the file's name alone when it is elsewhere.

**Subjects.** The text values are what was judged; the files are the state it was judged in. A receipt counts only for its own text values, and among them the newest decides, whatever file it was given (`gate run` notes a file that differs from the last one, and the row has an `earlier:` line). A gate with only `about_files` has one subject.

**A reader that names nothing needs every subject.** `gate status` and `gate lines` show a row or a line for each, newest first (met ones past five are counted), and `plan advance`, `plan status`, `resume`, `kb check`, `handoff check` and the `gates.met` requirements are met only when every subject is, and at least one is. They say which is not: `owes: review about pr=org/repo#12 [failed]`.

**A reader that names one is about that one.** `--about pr=org/repo#13` on `gate status`, `gate lines`, `plan advance` and `handoff check`. With `--about brief=FILE` too, a receipt about other bytes reads `stale`. `plan advance --about` records in the done event which subject the step was about and which others were not met then; readers that name nothing still owe those, and the step reads `!stale` until they are met or withdrawn.

**Waiving and withdrawing.** `gate waive review --about pr=N --reason TEXT --by WHO` waives that subject, where `accept` takes a waiver. For a subject the run should not answer for at all (a mistyped number), `gate withdraw review --about pr=N --reason TEXT --by WHO` takes it out of the question. A withdrawal meets nothing: a gate with every subject withdrawn is owed. It does not go stale when files change, and a later receipt about the subject spends it.

**Elsewhere.** `gate verify` re-runs with the recorded text values, and with a file's local copy or `--about NAME=FILE` holding the recorded bytes; without them the answer is `inconclusive`. `handoff receive` does not run or accept a gate with these keys yet (`about-not-here`).

### A query as a gate (built in v0.6.0-dev.50)

A rule in the vocabulary's own words is a gate whose command is `writfold kb find --where EXPR --expect none|some` ([#317](https://github.com/writfold-dev/writfold/issues/317); [recipe](recipes/guardrail-gate.sh), which the test suite runs; rung 4 of [the ontology ladder](ontology-ladder.md#rung-4-guardrails) has the real output). `--expect none` holds, and the command exits 0, only when every record file was read and nothing matched; a match is a violation and the matched rows are printed as witnesses; a record that did not read makes it `expect=unknown`. Both violated and unknown exit 2, so the gate fails and the trailer word tells them apart (in the gate's kept output tail). `--expect some` holds on a match in any universe. `@record` in the expression is the record of `gate run NAME --record ID`, so one definition serves every record and each receipt is about one of them; `@record` outside such a run is a usage error. Set `scope` to what the query reads (`.writfold/vocabulary/**`, `inventory/**`) so the receipt reads `stale` when either moves. An older binary refuses `--expect`, so such a gate fails closed there.

`kb lint` checks, in files only, that a gate named in a lifecycle's `[needs]` has a definition, that it sees its record (warning `policy.unbound-subject`), and that the expression of a query gate names only declared kinds, relations and fields (at the line of its `argv`). See [vocabulary: mistakes Writfold catches](vocabulary.md#mistakes-writfold-catches).

**Setting an unreadable filing aside** (built in v0.6.0-dev.37, [#240](https://github.com/writfold-dev/writfold/issues/240)). A receipt, statement or cover row that reads `[invalid]` keeps `gates.met`, `gate status`, `gate lines`, `plan advance`, `resume` and `kb check` from reading clean for its run (a receipt written before `seq`, v0.6.0-dev.19, is one). `writfold kb gate set-aside FILE… --reason TEXT --by WHO [--run ID]` records, per file, a statement `runs/<run>/statements/set-aside-<time>-<hex>.json` (`kind: "set-aside"`: the file, the SHA-256 of its bytes, why it read invalid, the reason, who, when, `seq`). The row stays `[invalid]`, flagged `!set-aside` with who and why, and the trailer prints `invalid=N set_aside=M`; an invalid filing counts only while it is not set aside. It is about bytes: if the file changes, or comes to read, the statement sets nothing aside and is shown `[spent]`. A filing that reads is refused (exit 3, nothing written) with `… reads; a filing that reads is judged. To set a failing gate aside: writfold kb gate waive <gate> --reason TEXT --by WHO`; so is a file of another run, an absent file and a definition. The decision is the proved `account::member` (law U: a filing that reads is judged whatever anyone stated; a statement about other bytes sets nothing aside), counted through `account::remainder`, and `gates_fact_whole` holds `gates.met` to a whole account. A run with no set-aside statement reads as before.

## Standing

| Standing | When | Met? |
|---|---|---|
| `open` | no receipt for this repository in this run (a gate with [`about`](#what-a-run-is-about-about-built-in-v060-dev92): no receipt about the subject) | owed |
| `satisfied` | the newest receipt about the current definition and bytes passed (newest by the receipt's `seq`, never by its clock) | met |
| `failed` | that receipt failed | owed |
| `unknown` | that receipt is a timeout, crash or moved subject | owed |
| `stale` | there are receipts, but none about the current definition and bytes | owed |
| `waived` | a check that is not satisfied, with a current waiver | met |
| `attested` | an attested gate with a current attestation, or a checklist with every required item covered | met |

Every owed row carries a `why:` line where there is one and a `next:` line with the command to run. `gate status` and `gate lines` exit 0 only when every gate is met (with a plan, `gate lines` also needs the plan to read complete; below). `gate lines` prints the same facts as lines for a commit message:

```text
Gates for harbor-api@4be03f7897b6 (writfold kb gate, run run-20261112T211025Z-7fe148): 0 of 2 satisfied, 1 attested
unit:    stale pass exit=0 runs/run-20261112T211025Z-7fe148/gates/unit-20261112T211036Z-f5f8fb.json
wording: attested by agent: README unchanged runs/run-20261112T211025Z-7fe148/statements/wording-20261112T212106Z-32b104.json
```

**With a plan, `gate lines` agrees with the plan's word** (fixed in v0.6.0-dev.4). The header ends with the word `plan status` gives ([run-graph](run-graph.md#policy-unskippable-steps-pins-and-how-a-plan-ended)); a gate that only skipped steps name is listed `skipped`, never `open` or met, and counted apart; and the exit is the plan's: 0 only when the plan reads `complete` or `complete-with-exceptions`, every other listed gate is met and nothing is invalid, so `incomplete`, `policy-moved` and `complete-stale` exit 2 even when every listed gate is met. This rule is proved ([assurance](assurance.md#proved)). Without a plan the rule above is unchanged.

```text
Gates for demo-api@ee03790b34e4 (writfold kb gate, run run-…-17b8d0): 0 of 2 satisfied, 1 attested, 1 skipped; plan complete-with-exceptions
findings: skipped
research: attested by agent: … runs/run-…-17b8d0/statements/research-….json
```

### Which standings meet a gate: `accept`

`accept` (built in v0.6.0-dev.3) is an optional list of the standings that meet the gate: any of `satisfied`, `attested`, `waived`. Without it, every standing the class can reach meets the gate, as before.

| Class | Standings it can reach | Without `accept` | `accept` may say |
|---|---|---|---|
| `mechanical`, `observed`, `run-record` | `satisfied`, `waived` | both | `["satisfied"]` or both |
| `attested`, `checklist` | `attested`, `waived` | both | `["attested"]` or both |

A word that is not a standing is `value.unknown`; a standing the class cannot reach is `value.class` (`a mechanical gate is never attested`); a list without the class's own standing is `value.unmeetable`; a word twice is `value.twice`. The digest gains the line `accept=<json>` only when the key is written, so a definition without it keeps its digest; adding or changing it makes earlier receipts, statements and rows stale, so the stricter policy starts with fresh evidence.

Met has one meaning wherever a gate is judged (`gate status`, `gate lines`, `plan advance`, `plan status`, `resume`, `kb check`, the `gates.met`, `gate:<id>` and `step.met` requirements): the standing, met under the gate's `accept` (`writfold_core::policy::met`, proved). The standing itself is shown as before. `gate waive` on a gate whose `accept` leaves out `waived` is refused, exit 3, nothing written:

```text
refused: gate unit does not accept a waiver (accept = ["satisfied"] @.writfold/gates/unit.toml:8); meet it: writfold kb gate run unit
```

A waiver that exists anyway (written by hand, or merged from a clone) is shown and counts for nothing (`crates/writfold-kb/tests/policy_gates.rs`):

```text
gate unit [waived] mechanical fail exit=1 at demo-service@… scope=… paths=1 @runs/run-…/gates/unit-….json:1 !waived !not-accepted
  waived: flaky here (by owner, 2026-11-11T00:30:00Z) @runs/run-…/statements/unit-by-hand.json:1
  why: this gate accepts only: satisfied (@.writfold/gates/unit.toml:8); the waiver is recorded and does not meet it
  next: writfold kb gate run unit
```

`plan advance` then refuses with `owes: unit [waived, not accepted]`, and a guard rule names `gate unit [waived, not accepted]`. In JSON a gate row gains `"accept": [...]` when the key is written and `"accepted": false` when its standing is a met word `accept` leaves out.

**On a candidate gate** (`subject = "candidate"`, named in a delivery mode's `gates`), `accept` holds for the delivery too (built in v0.6.0-dev.4; before, it was ignored there). `deliver waive --check commit-format` on a gate with `accept = ["satisfied"]` is refused, exit 3 (`refused: gate commit-format does not accept a waiver (accept = ["satisfied"] @.writfold/gates/commit-format.toml:12); meet it: writfold kb deliver check <id>`), and a waiver that exists anyway reads `[waived] !not-accepted` with a `why:` line and leaves the candidate `[blocked]`, for `deliver status`, the delivery guard, `deliver match` and a `deliver:<mode>` step alike. A mode's own `waivable` key covers its built-in checks and `attest` names, never its gates ([delivery modes](delivery-modes.md#what-a-mode-takes-waivable-and-a-mode-gates-accept)).

## Statements: `attest` and `waive`

```text
$ writfold kb gate attest wording --statement "README unchanged" --by agent
$ writfold kb gate waive unit --reason "flaky on this machine; rerun in CI" --by owner
gate unit [waived] mechanical pass exit=0 at harbor-api@4be03f7897b6+dirty:2 scope=01cc14a55a8f paths=2 @runs/run-…/gates/unit-20261112T211036Z-f5f8fb.json:1 !waived
  waived: flaky on this machine; rerun in CI (by owner, 2026-11-12T21:47:40Z) @runs/run-…/statements/unit-20261112T214740Z-180ac5.json:1
```

A statement is a file in `runs/<run>/statements/`, bound to the same definition and bytes as a receipt, so it goes stale the same way. When several attestations or waivers of one gate are about the present, the newest stands: statements carry `seq` (built in v0.6.0-dev.12, one more than the highest among that gate's statements in the run) and are ordered by `seq`, then file name, as receipts are; `recorded` is shown, never compared (proved: `newest_is_max`). A statement written before carries none and reads as 0. It is never shown as satisfied. `attest` is refused for a command gate, and `gate run` is refused for an attested gate. `--by` is required and recorded as given; Writfold cannot check it. A convention that keeps agents and people apart: an agent passes `--by agent:<model>@<session>` (`agent:claude-opus-5-5@3f9c…`), a person their name. To keep `attest` or `waive` for people, ask before the command runs: in Claude Code, `"permissions": {"ask": ["Bash(writfold kb gate attest:*)", "Bash(writfold kb gate waive:*)"]}`; the Git author of the statement file is the record of who made it.

On a gate with [`about`](#what-a-run-is-about-about-built-in-v060-dev92), a waiver names its subject (`--about`), and `gate withdraw` writes a third kind of statement, `runs/<run>/statements/withdrawn-….json`.

## Re-running a receipt: `gate verify`

`gate verify <receipt>` re-runs the receipt's recorded command at its recorded commit, in a temporary detached worktree, and answers `agree`, `disagree`, `inconclusive` or `unverifiable`. Nothing is written to the KB. An example is in [validation](validation.md).

## Which gates a run owes

A run without a plan owes every gate defined for its repository. A run with a plan ([run-graph](run-graph.md)) owes only the gates its steps name: `gate status`, `gate lines` and `resume` list those, and `plan advance` judges the current step's.

A delivery a step owes (`deliver:<mode>`, built in v0.6.0-dev.1) is owed at its step, not here: `gate status`, `gate lines` and a `gates.met` rule neither list nor count it, and `gate status` adds one note naming the plan's deliveries and their steps (`the plan also owes deliver:pr-comment at change#1/deliver; a delivery is judged at its step: writfold kb plan status`). When a plan names only deliveries, the no-gates note reads `no gate is owed here: the run's plan names only deliveries (deliver:pr-comment), judged at their steps: writfold kb plan status`. `gate run`, `gate attest`, `gate waive` and `gate cover` given `deliver:<mode>` are refused: use `deliver check`, `deliver attest` or `deliver waive` ([delivery modes](delivery-modes.md#on-a-plan-step)).

**Nothing owed is not met** (built in v0.6.0-dev.1). When the run owes no gate here, `gate status` answers `answer=unknown reason=no-gates`, exit 2, with the note `no gates defined: …`, or, when gates are defined but the plan names none of them, `no gate is owed: the run's plan names none (N defined)`. `gate lines` ends its header with `: no gate is owed; nothing was checked` and exits 2, since the line is meant for a commit message. A [guard rule](hooks.md#guard-rules) requiring `gates.met` refuses in the same case.

Receipts are judged in the order of their `seq` field, one more than the highest of the run's receipts of that gate on that subject when it was written; `recorded` is shown, never compared, so a clock that is wrong on one machine cannot change which receipt decides. A receipt without `seq` (written before v0.6.0-dev.19) is `[invalid]`: it counts for nothing, and while a run holds one, `gates.met` is not met for that run; a new run starts clean, and a way to set such a filing aside on the record is planned ([#240](https://github.com/writfold-dev/writfold/issues/240)). Two clones that wrote the same `seq` are ordered by file name. How other records from an earlier release read: [assurance](assurance.md#what-derived-buys).

**A gate directory that cannot be listed** (built in v0.6.0-dev.14, [#56](https://github.com/writfold-dev/writfold/issues/56)). Definitions are read from `.writfold/gates/` in the KB root and in the subject repository. A directory that does not exist is simply absent. One that exists but cannot be listed (not a directory, a link whose target is missing, a permission error, or an entry that fails part-way through the listing) is reported as `error[file.unlisted]` at its path and counted in `invalid=`: `gate status` and `gate lines` are then never satisfied or clean, a `gates.met` rule is not met, `kb policy` reads `coverage=partial` (exit 2) and never says "none configured", and `kb lint` names the directory. The definitions that were read are still judged. Before, such a directory was skipped as if it were absent, so a gate defined there silently dropped out of every aggregate. The run's evidence directories (receipts, statements, covers, delivery checks, observations) are listed the same way (built in v0.6.0-dev.15, [#67](https://github.com/writfold-dev/writfold/issues/67)): one that cannot be listed in full reads as one invalid file, never as empty. Proved: an incomplete inventory never gives clean lines or an unplanned "all met", and a complete one keeps the earlier answer (`proofs/Writfold/Inventory.lean`).

## The receiver's check: `handoff check`

Built in v0.6.0-dev.14 ([#57](https://github.com/writfold-dev/writfold/issues/57), [RFC](../rfcs/2026-11-21-strict-handoff-check.md)). Hooks fail open, a plan can narrow which gates a run owes, and `gate lines` follows the plan, skipped steps included. None of that answers the question whoever receives the work has: *did every gate I require pass, mechanically, on this candidate?*

```
writfold kb handoff check --policy origin/main --candidate HEAD [--run ID] [--repo DIR]
```

- **The required set is the operator's.** `.writfold/handoff.toml` (`schema = "writfold-handoff/1"`, `required = ["quality", "unit"]`) and each required gate's TOML are read **from Git at the policy revision** of the subject repository, not from the run's plan or trailers. For `check`, files named beside a definition (scripts, instructions and declared inputs) are resolved in the work tree. Use `receive` to bind those bytes to the protected tip too.
- **The evidence is the run's receipts** (default: the current run), each judged against the approved definition's digest and the candidate commit's files in scope. Receipts bind digests, not commits, so a commit that only adds receipt lines keeps the evidence current; the output names the candidate commit and the commit each receipt was taken at.
- **Only a current mechanical pass is accepted**, for every required gate. Refused, each with the gate and the next command: `undefined` (no definition at the policy revision), `definition-changed` (evidence made under another definition), `no-evidence`, `stale` (other files in scope), `not-passed`, `statement` (a waiver or attestation, whatever the gate's `accept`), and for the whole set `empty` or `incomplete`: the required definitions could not all be read, or (built in v0.6.0-dev.15, [#67](https://github.com/writfold-dev/writfold/issues/67)) one of the run's receipts, statements or covers does not read or its directory cannot be listed in full, since the newest evidence is then not known. A skipped plan step changes nothing. Exit 0 when accepted, 2 when refused; no `handoff.toml` at the revision is refused (exit 3).
- **The receiver's base** (built in v0.6.0-dev.82, [#507](https://github.com/writfold-dev/writfold/issues/507)): `--base REV` (on `handoff check` and on `handoff receive`) names the base the receiver measures from. A required gate that declares a `base` is accepted only when its receipt was made at the merge base of `REV` and the candidate; another base is refused as `base-differs`, with `next: writfold kb gate run NAME --base REV` as the way forward. `REV` that does not resolve to one commit refuses the whole call before anything is judged or run. At `check` the base is the caller's word, at `receive` the receiver's own (`receive` hands it to the gates that declare a base, so their receipts are made at it); the answer says so in a `base:` note. A gate that declares no base is unaffected, and without the flag the check answers as it did, with each base judged as every reader judges it.
- **A cold session reads the same rows**: what is required, the `instructions:` line naming each approved definition at the policy revision, the `evidence:` receipt if any, and the next command.
- **Nothing is run.** The check never executes a gate, so it never replays a candidate's command. Its independence is the run it reads: a receiver that wants independent evidence runs `gate run` itself, with the policy revision's definitions, into its own run, and checks that run. A pre-receive hook that does exactly that is a [recipe](receiver.md) (built in v0.6.0-dev.25); signed receipts are not built ([#64](https://github.com/writfold-dev/writfold/issues/64)).

Proved (`proofs/Writfold/Handoff.lean`): accepted exactly when the inventory is complete, something is required and every item is defined, made under the approved definition and `Checked Satisfied`; a statement is never a pass; a refusal names the lowest failing gate; no set holding a failing gate is accepted.

**Where each input came from** ([#376](https://github.com/writfold-dev/writfold/issues/376), [RFC](../rfcs/2026-12-05-receiver-origins.md)). `handoff check` takes the required set, definitions, procedure and evidence as `given`: it judges a supplied policy and a named or current run, and runs nothing. A pass on distinct commits has `received=unknown`. A strict refusal or a policy resolving to the candidate has `received=no`; on a shared commit `required` and `definitions` are `candidate`. The strict verdict, rows and exits are unchanged. JSON adds `received` and the four `origins` to the trailer. For a receiver-controlled run use [`handoff receive`](receiver.md#handoff-receive-the-receiver-in-one-call), which succeeds only on a clean `received=yes`.

## Instruction gates and gate scripts

A gate may name an `instructions` file, a Markdown file beside the definition that the agent reads before running or attesting the gate. Its bytes are part of the definition digest, so editing the instructions makes earlier receipts and attestations stale. `gate status`, `gate run`, `resume` and `deliver status` print a `read:` line pointing at it.

A gate may also ship its own script. `{gate}` expands to the directory holding the definition, so a gate kept in the shared KB carries its check with it; the script's bytes are hashed into the digest too. `{candidate}` is the payload file for gates that check a delivery candidate (`subject = "candidate"`): the candidate itself, or `payload.md` when the mode's `rendering` strips citation tokens; `{source}` (built in v0.6.0-dev.4) is the candidate's own `candidate.md`. Both are refused on a repository gate. Paths that leave the definition's directory, including through a symlink, are refused.

```toml
# .writfold/gates/language-guidelines.toml: read the guideline, then attest
schema = "writfold-gate/1"
id = "language-guidelines"
version = 1
class = "attested"
subject = "candidate"
instructions = "language-guidelines.md"
description = "the message follows the language guidelines"
```

```toml
# .writfold/gates/commit-format.toml: a script shipped with the gate
schema = "writfold-gate/1"
id = "commit-format"
version = 1
class = "mechanical"
subject = "candidate"
argv = ["sh", "{gate}/commit_format.sh", "{candidate}"]
timeout_seconds = 10
description = "subject at most 72 characters, a blank second line, body wrapped at 72"
```

A script gate reports findings as `<line>: <text>` on stdout, optionally naming the rule as `<line>: [rule.name] text`; only a clean exit 0 passes. Since v0.6.0-dev.20 ([#115](https://github.com/writfold-dev/writfold/issues/115)) what it prints on exit 0 is kept as **advice**: recorded in the receipt and shown with the draft, never deciding. A script that prints on success now shows those lines; a wrapper that prints a linter's warnings and exits 0 gives advice without blocking. A timeout, a signal or a draft that changed while it ran is `unknown`. A worked example is in `fixtures/kb/commit-message/`.

## An external checker as a gate (built in v0.6.0-dev.19)

A checker that writes its own report, such as [Plyrune](https://github.com/plyrune-dev/plyrune) ([#106](https://github.com/writfold-dev/writfold/issues/106)), runs as an ordinary command gate. A small wrapper shipped beside the definition is the adapter, and `retain` keeps the report with the receipt. Nothing in Writfold needs the checker unless you define such a gate. Removing the integration means deleting the two files.

```toml
# .writfold/gates/plyrune.toml, with plyrune-check.sh beside it
schema = "writfold-gate/1"
id = "plyrune"
version = 1
class = "mechanical"
argv = ["sh", "{gate}/plyrune-check.sh", "{artifacts}", "requirements/r1.md"]
timeout_seconds = 300
scope = ["src/**", "requirements/**"]
retain = ["report.json"]
unknown_exit = [127]
```

[`recipes/plyrune-check.sh`](recipes/plyrune-check.sh) is the wrapper:
- With the checker not on `PATH`, it exits 127, and with `unknown_exit = [127]` the gate reads `unknown` (the check did not run), not `failed`, and stays owed with that message. It never installs or downloads anything.
- It refuses any checker version but its pin (exit 3).
- It passes the requirement, the base commit and the work tree explicitly.
- It copies the checker's own report, unchanged, to `{artifacts}/report.json`.

The wrapper's bytes and the pin are in the definition digest. The requirement is in `scope`, so editing either the wrapper or the requirement, or adding a file in scope, makes the receipt stale. With no report the receipt is `unknown`, whatever the checker's exit status. A fresh clone reads the gate from the committed report, and without it never reads the gate as met.

What a pass means today: the pinned checker exited 0 and its report was kept. Writfold does not yet read the report. Checking its profile, requirement and candidate against the gate's subject waits for the exchange profile agreed in [plyrune-dev/plyrune#39](https://github.com/plyrune-dev/plyrune/issues/39) ([#122](https://github.com/writfold-dev/writfold/issues/122)). A pass satisfies this one gate: it does not close a task or meet any other gate.

[`recipes/plyrune-rehearsal.sh`](recipes/plyrune-rehearsal.sh) runs every case against the stand-in checker in `fixtures/plyrune/`, which is not Plyrune and does not use its profile. The cases are:
- no checker;
- another version;
- the checker says no;
- no report;
- a crash mid-report;
- a pass;
- an edited requirement;
- a new in-scope file;
- a fresh clone with and without the evidence.

The test suite runs the rehearsal (`kb_plyrune_recipe`). Running it with a pinned real checker instead of the stand-in is the paired smoke test, planned once the profile is fixed.

### A gate whose command asks a model

Any command can be a gate's check, a local model or a service included ([#266](https://github.com/writfold-dev/writfold/issues/266)); Writfold adds nothing for it. It runs the command, binds the receipt to the definition and the bytes in `scope`, and reads the exit status and the files `retain` names. The wrapper [`recipes/ask-model.sh`](recipes/ask-model.sh) keeps one contract: 0 for a judgment that the rubric is met, 1 for a judged violation, 2 for an abstention or an unusable answer, 127 when the evaluator is not installed. An unexpected failure must not exit 1, because a failure is a judgment.

```toml
schema = "writfold-gate/1"
id = "release-claims"
version = 1
class = "observed"
description = "A model's judgment of the release note against the evidence files"
argv = ["sh", "{gate}/ask-model.sh", "{artifacts}", "policies/release-claims/rubric.md", "docs/release.md", "evidence/release/tests.txt"]
timeout_seconds = 120
scope = ["docs/release.md", "evidence/release/**", "policies/release-claims/**"]
retain = ["result.json"]
unknown_exit = [2, 127]
accept = ["satisfied"]
```

- An abstention and a missing evaluator read `unknown` and stay owed; only exit 0 with `result.json` kept satisfies the gate.
- Keep the rubric and the evaluator's pin inside `scope` (or beside the gate), so editing either makes the receipt stale. Binding declared input files into the definition is [#116](https://github.com/writfold-dev/writfold/issues/116).
- The receipt says that this command exited so on these bytes. It does not say the judgment is right. Start advisory: in no plan and no guard rule, until the team trusts it. A team that wants the result to read as a person's statement records it with `gate attest --by`.
- [`recipes/model-gate.sh`](recipes/model-gate.sh) rehearses the four outcomes against a stand-in evaluator that asks no model; `apps/writfold/tests/kb_model_gate_recipe.rs` runs it in the unit gate.

## Run-record checks

A gate of class `run-record` runs no command: `gate run` judges the run's own records against the built-in requirements its `require` list names, and records a receipt like any other (exit status 0 for met, 1 for not met, with the reason as a note).

```toml
# .writfold/gates/backfilled.toml
schema = "writfold-gate/1"
id = "backfilled"
version = 1
class = "run-record"
require = ["research.backfilled"]    # research.backfilled | run.reflected
description = "the research step wrote something back to the KB"
```

- **`research.backfilled`**: since the step began, the KB's files outside `runs/` changed (a record was written or edited) or a checkpoint entry holds a citation token.
- **`run.reflected`**: a checkpoint entry starts with `reflection:`, and the run has a pending proposal, a KB record written in the step (an accepted proposal), or a line starting `no proposal`.

A run-record gate takes no `scope`, `subject`, `argv`, `workdir` or `timeout_seconds`. Its receipt binds the run-record digest of the window it judged: the current plan step's, from the event that began the step to now (the whole run when the run has no plan). Any change to the run's records in that window (a new checkpoint entry, a retrieval receipt, a KB file) makes it `stale`; once the step is done, its window is closed and the receipt keeps standing. `gate waive` sets one aside like any check; `gate attest` is refused, and `gate verify` answers `unverifiable` (there is no commit to re-run it at).

These checks show that something was written, not that it is good. Pair one with an attested gate whose instructions say what a good backfill or reflection covers: the check shows the record exists, the statement that someone read it against the guideline.

```toml
# .writfold/gates/reflection-reviewed.toml: what a good reflection covers
schema = "writfold-gate/1"
id = "reflection-reviewed"
version = 1
class = "attested"
instructions = "reflection.md"
scope = ["**"]
description = "the reflection names what went wrong and what to change"
```

## Checklist gates

A gate of class `checklist` declares items, and someone covers each one with `gate cover`: `supported`, citing evidence Writfold grounds; `not-applicable`, with a reason; or `unsupported`, with a reason, to record that an item does not hold. It runs nothing.

A checklist may instead make its items from the manifest a scope gate kept (`items_from`): one per pair of members (`units = "pairs"`) or, from v0.6.0-dev.70, one per member (`units = "each"`, [#375](https://github.com/writfold-dev/writfold/issues/375)), so a review owed per changed file is owed for every file the change touches, not for the files the agent names. See [review units](research.md#review-units-a-generated-checklist) and [one unit per member](research.md#one-unit-per-member-units--each), with the [`changed-scope.sh`](recipes/changed-scope.sh) recipe.

```toml
# .writfold/gates/review.toml
schema = "writfold-gate/1"
id = "review"
version = 1
class = "checklist"
scope = ["src/**"]
items = ["errors: errors are handled or propagated", "tests: changed behaviour has a test", "perf: no new hot-path allocation"]
optional = ["perf"]
instructions = "review.md"
description = "code review checklist"
```

- **`items`**: one to 64 strings, each `id: text`, the ID a slug unique in the gate. **`optional`** names items that never hold the gate open. Both are part of the definition digest, so adding, removing or rewording an item makes every row stale.
- **`not_applicable`** (built in v0.6.0-dev.3): the items `not-applicable` covers. Absent: every item, as before; an empty list: none. **`none_found`**: the items `none-found` covers. Absent: none. **`snapshot`** (built in v0.6.0-dev.11, [#3](https://github.com/writfold-dev/writfold/issues/3)): the items whose `supported` row covers them only when it cites a look of the run that kept a [snapshot](stores.md#keeping-a-looks-bytes-snapshots) (`observe --snapshot`). Absent: none. A listed item whose row cites no such look shows `[supported]` followed by "cites no look that kept a snapshot" and is not counted covered (proved: `snapshot_item_needs_snapshot`; an unlisted item is covered exactly as before, `unlisted_item_unchanged`). Each names declared items only (`ref.undefined` otherwise, with the nearest ID) and joins the digest only when written.
- **`own_evidence`** (built in v0.6.0-dev.9): the items that need evidence of their own. A `supported` or `none-found` row for one of them must cite, among its references, a look recorded `--for` that item, or a gate `evidence_from` names for it. **`evidence_from`**: `["item: gate …"]`, the gates whose receipts (or `gate:<id>`) answer an item; a word `agent:<profile>` (from v0.6.0-dev.36, [#233](https://github.com/writfold-dev/writfold/issues/233)) names an agent profile, and the item then takes a worker's `delivery:` report that grounds and whose invocation record names that profile, unless it was prepared `--for` another item ([agents](agents.md#inherited-obligations-and-an-independent-review)); `kb lint` reports a profile that is not defined (`ref.undefined`). An item named here and not in `own_evidence` takes only those gates. The gates named are not checked to exist: a gate that does not exist grounds nothing. Both keys name declared items only and join the digest only when written, so adding one makes that checklist's rows stale ("the definition changed"), and the next cover row is checked against it. Items in neither take any grounded reference, as before. The decision is the proved `bind` kernel ([gate evidence spec](../rfcs/2026-11-18-gate-evidence-binding-and-pins.md)).
- **`takes`** (built in v0.6.0-dev.36, [#232](https://github.com/writfold-dev/writfold/issues/232)): the issuers whose references can answer an item, one or more of `check` (a gate's receipt or `gate:<id>` that grounds as satisfied), `citation` (a citation token compared by bytes), `report` (a worker's `delivery:` report), `look` (an observation, its recorder's word) and `statement` (an attestation or waiver, or a gate standing on one), each once. Absent: all five, as before. The issuer is read from the reference's form, never from what it says, and is not written into the row. It narrows `supported` rows only: a `none-found` row cites looks, and `kb lint` warns (`policy.none-found-untaken` (v0.6.0-dev.36 gave it as `value.conflict`)) about a checklist that takes no `look` but lists items in `none_found`. `gate cover` refuses a row whose only answering references are of issuers left out: `review.errors takes evidence issued by a check or a report (takes @.writfold/gates/review.toml:8): runs/run-…/observed/….json is a look`.
- **`evidence = "own"`** (built in v0.6.0-dev.36): every item that is not in `own_evidence` and has no `evidence_from` entry needs evidence of its own, so an item added later is covered by the default without anyone editing a list. An item with an `evidence_from` entry keeps taking only the gates it names. Under it a look or a report made for one item answers no other item: one reference made for an item and named by none answers at most one item (the proved `own_is_unshared`). The refusal names the key: `review.perf takes its own evidence (a look recorded --for review.perf) (evidence @…:9): none of the cited references does`.

Both keys join the definition's digest only when written, so a checklist without them keeps its digest, and adding one makes its rows stale once ("the definition changed"). The decisions are the proved `bind.takes`, `bind.need` and `bind.answered_under` under law P ([laws](../writfold/laws.md), [RFC](../rfcs/2026-11-29-evidence-provenance.md)).
- A checklist gate takes `scope` (the content its rows are about) and optionally `instructions` and `description`; it takes no `argv`, `workdir`, `timeout_seconds`, `subject` or `require` keys.

```text
writfold kb gate cover <gate> <item> supported REF… --by WHO [--note TEXT] [--run ID] [--repo DIR]
writfold kb gate cover <gate> <item> unsupported --reason TEXT --by WHO
writfold kb gate cover <gate> <item> not-applicable --reason TEXT --by WHO
writfold kb gate cover <gate> <item> none-found OBS… --reason TEXT --by WHO
```

**`none-found`** (built in v0.6.0-dev.3) says: these recorded looks found nothing. Each `OBS` is an [observation](#observations-as-evidence-built-in-v050-dev3) of this run whose status is `no-data` or `not-found`; at least one is required, and `--reason` states what was searched and where the search stopped. A look that did not answer (`timeout`, `denied`, `error`) or answered (`ok`, `partial`) does not ground it, and it is never a claim that nothing exists. It covers only an item the checklist names in `none_found`.

| Refused (exit 3, nothing written) | Text |
|---|---|
| `not-applicable` for an item the policy does not list | `review.record cannot be covered not-applicable (not_applicable = ["perf"] @.writfold/gates/review.toml:7); cover it supported with evidence` (and `, or none-found citing a look` when the item is in `none_found`) |
| `none-found` for an item not in `none_found` | `review.record cannot be covered none-found (none_found = ["errors"] @…:8)` |
| `supported` or `none-found` whose references do not answer the item (`own_evidence`, `evidence_from`) | `review.errors takes its own evidence (a look recorded --for review.errors) (own_evidence @.writfold/gates/review.toml:9): none of the cited references does`; `review.record takes evidence from gate:unit (evidence_from @…:10): …` |
| `none-found` citing anything but a look of this run that found nothing | `none-found needs a look that found nothing: <ref> is a look with status ok; record one with writfold kb observe --status no-data` |

A row whose outcome the policy does not take (hand-written, or merged) keeps its word and does not cover: the item line carries `!not-accepted` and the gate stays `open` with that item first owed. An owed item whose choices the policy restricts lists them once: `item: errors [open] errors are handled (supported or none-found)`. `gate lines` prints a `none-found` item as `errors: none-found (1 look): <reason>`. In JSON an item's `standing` may be `none-found`; item rows gain `"allowed": [...]` when the policy restricts them and `"accepted": false` when a current row's outcome is not allowed.

**A whole-gate waiver.** `gate waive` still sets a checklist aside unless the definition says `accept = ["attested"]`. `kb lint` warns (`policy.waivable`, a warning: exit unchanged without `--deny-warnings`) when a checklist restricts `not_applicable` and still accepts a waiver, because the restriction is then one command from being moot.

Each `REF` is one argument: a citation token, a locator, `gate:<id>`, or a gate receipt, attestation or observation of this run. Anything else, including receipts of tools removed in November 2026, is `unresolved`; a path under `runs/` that is not in this clone is `not-here`. A row whose cited file is later absent (a clone that did not get it) keeps its item `stale` with `why: cited file is not here: <path> (recorded <word>)`, flagged `!dangling`, never `moved`: there is nothing to compare (the proved `ground::cited`, `absent_never_moved`, [#239](https://github.com/writfold-dev/writfold/issues/239)). `gate status` counts such items as `dangling=N`, and `kb lint` names every such row in the KB (`error[ref.absent]`), so `kb check`'s definitions row is not clean meanwhile. Commit the file where the row was written, or cover the item again.

| Reference | Grounded when |
|---|---|
| a KB citation token `⟦cite …⟧` or a locator `repo@commit:path[:a-b]` | `stale` says it is fresh |
| `gate:<id>` | the gate is `satisfied` (or `attested`, kept as attested) |
| a gate receipt of this run, by path or name | it passed, about the gate's current definition and bytes |
| an attestation of this run, by path | it is the gate's current attestation (attested) |
| an observation (`runs/<run>/observed/…json`), by path or name (built in v0.5.0-dev.3) | its status is `ok` and its embedded citation is fresh ([observations](#observations-as-evidence-built-in-v050-dev3)) |

`supported` needs at least one, and is refused (exit 3, nothing written) when any is not grounded now, so a row never starts out false. A waiver is never evidence. A checklist is judged against the other gates only, so a reference to another checklist is not grounded. Edit and retrieval receipts are those written before `kb edit` and the Tuft adapter were removed (21 November 2026); nothing writes them now.

**Several items at once** (built in v0.5.0-dev.3): `gate cover <gate> --from FILE --by WHO [--run ID] [--repo DIR]`, or `--from -` to read standard input, takes one JSON object per line:

```text
{"item":"errors","outcome":"supported","refs":["gate:unit"],"note":"read every call site"}
{"item":"record","outcome":"supported","refs":["⟦cite kind=record path=ktlo/2026/hbr-99-flush-stall.md state=done⟧"]}
{"item":"perf","outcome":"not-applicable","reason":"no hot path is touched"}
```

`item` and `outcome` are required; `refs` (a list, one reference per string), `reason` and `note` are optional and follow the single-item rules; any other key is refused, blank lines are skipped, and `--by` applies to every row (`--reason` and `--note` are refused as flags). Every row is checked exactly as the single-item form checks its arguments, on one snapshot of the subject, and the rows are written as one write plan: one refused row (malformed JSON, an unknown item, a missing reason, a reference that is not grounded, an item named twice in the batch) refuses the whole batch, exit 3, naming its line and item (`--from line 2: item perf: …`), and nothing is written. Each row written is the file the single-item form would write. A crash part-way through the write can leave the first rows of the batch, each complete and valid; rerunning the batch records every item again, and each item's newest row decides it.

A row is a file, `runs/<run>/covers/<gate>.<item>-<time>-<hex>.json` (schema `writfold-cover/1`): the outcome, the reason or note, `by`, the subject's commit and scope content digest, the definition digest, every reference with what it stood on when written, a `seq` one more than the highest of that gate and item in the run, and a digest over the rest. An edited row, or one filed under another gate's or item's name, reads as `[invalid]` and counts for nothing.

Each item stands on its newest row by `seq` (file name on ties; never the clock), judged on every read:

| Item | When |
|---|---|
| `open` | no row |
| `supported` | the row is about the current definition and scope content, and every reference it cites still stands as recorded and is grounded |
| `not-applicable` | the row is current and says so, with a reason |
| `none-found` | the row is current, says so, and cites at least one look of this run that still reads as `no-data` or `not-found` |
| `unsupported` | the row is current and says so, with a reason |
| `stale` | the row is about another definition or other content, a reference it cites moved, or a file it cites is not in this clone (`!dangling`, from v0.6.0-dev.37) |

A checklist with every required item covered (`supported`; `not-applicable` where its policy takes it; `none-found` where its policy takes it) stands as **`attested`**: a cover row is someone's judgement with checked evidence, never a passing check, so a checklist is never `satisfied`. A required item that is `stale` makes the gate `stale`; otherwise an uncovered one keeps it `open`. `gate waive` sets the whole gate aside as for any gate; `gate attest` and `gate run` are refused and name `gate cover`, and `gate verify` answers `unverifiable` for a row.

The output below is from `crates/writfold-kb/tests/gate_checklist.rs`, where `review` covers `src/batch.rs`, `errors` cites `gate:unit` and `record` cites a record token:

```text
gate review [attested] checklist 2/2 required covered at demo-service@bcacd8cac84e scope=b16e7548f0cd @.writfold/gates/review.toml:1 !attested
  item: errors [supported] 1 reference by agent @runs/run-…/covers/review.errors-20261111T000000Z-….json:1
  item: record [supported] 1 reference by agent @runs/run-…/covers/review.record-20261111T000000Z-….json:1
  item: perf [not-applicable] (optional) no hot path is touched by agent @runs/run-…/covers/review.perf-20261111T000000Z-….json:1
```

After a file in `unit`'s scope changes, only the item citing it moves, and the gate's `next:` line names it; reverting the file restores it:

```text
gate review [stale] checklist 1/2 required covered at demo-service@bcacd8cac84e scope=b16e7548f0cd @.writfold/gates/review.toml:1 !stale
  item: errors [stale] 1 reference by agent; cited evidence moved: gate:unit was satisfied, now stale @runs/run-…/covers/review.errors-20261111T000000Z-….json:1 !stale
  item: record [supported] 1 reference by agent @runs/run-…/covers/review.record-20261111T000000Z-….json:1
  item: perf [not-applicable] (optional) no hot path is touched by agent @runs/run-…/covers/review.perf-20261111T000000Z-….json:1
  next: writfold kb gate run unit
```

The `next:` line (from v0.6.0-dev.36, [#234](https://github.com/writfold-dev/writfold/issues/234)) is the one command for the first owed item, chosen in this order: the cover command with up to three references of the run that answer the item now (a gate of the run, a look recorded `--for` it, a delivered report); the command that meets a gate the item names, or its newest row stood on, when that gate is not met (above: `unit` went stale); `agent prepare <profile> --input FILE --out DIR --for gate.item` for an item that names an agent profile; otherwise `observe … --for gate.item` and the cover command for the path it prints. A reference is proposed only when it answers the item alone under law P (`bind.answered_under` with the checklist's `takes`), never because it is present in the run. Placeholders come from one closed list: `TEXT`, `FILE`, `DIR`, `URL`, `KIND`, `WHO`.

`gate lines` prints the gate, then one line per item. A plan step that owes a checklist advances once it stands as `attested`, and its done event names a covering row.

**Grounded by a check receipt** (built in v0.5.0-dev.9). A cited token of a checked kind may be fresh because a committed [check receipt](checkers.md#sharing-verdicts-check-receipts) says so, not because this machine asked the checker. Its standing is still `fresh`, so stored rows compare as before, but the item line carries `!recorded`, and `gate status`, `gate cover`, `gate lines` and `deliver check` add one note: `1 reference is fresh by a check receipt (checked elsewhere); writfold kb stale --cached dates them`.

### Observations as evidence (built in v0.5.0-dev.3)

Some items are checked by looking somewhere outside Git: a dashboard, a ticket tracker, a log search. `observe` records one such look, and how it went, in the run:

```text
writfold kb observe --source KIND --locator TEXT --status STATUS [--revision R] [--for GATE.ITEM]
                    [--note TEXT] [--cite TOKEN] [--searched TOKEN] [--run ID]
                    [--snapshot FILE [--store NAME]]
```

| `--status` | Meaning | Embeds a citation | Grounds `supported` |
|---|---|---|---|
| `ok` | the source answered in full | yes | while the citation is fresh |
| `partial` | it answered in part | yes | never |
| `no-data`, `not-found` | it answered, with nothing for the question, or the thing is not there | no | never |
| `timeout`, `denied`, `error` | it did not answer | no | never |

The file is `runs/<run>/observed/<time>-<hex>.json` (schema `writfold-observation/1`), written create-new and never changed; with no run it is refused (exit 3). An `ok` or `partial` look embeds one ordinary citation token: the one `--cite` passes (its `kind=` must be `--source`), else `⟦cite kind=KIND locator=TEXT [rev=R] seen=<now>⟧`. Its freshness is that token's, so a kind declaration in `.writfold/sources/KIND.toml` decides how long it holds ([kind declarations](kb-layout.md)); a kind without one and without `ttl=` never ages. A built-in kind such as `code`, or a kind declared `checked`, needs `--cite` with the token `cite make` prints.

**A look that found nothing ages too** (built in v0.6.0-dev.9). A `no-data` or `not-found` look reads as having found nothing only while
- its `--source` kind's lifetime has not passed: the kind's declaration in `.writfold/sources/KIND.toml` (a `default_ttl` ages it that long after it was observed; `immutable` and an undeclared kind never age it); and
- what it searched has not moved: `--searched TOKEN` (no-data and not-found only; exactly one citation token, from `cite make` for code) records what was searched, judged like any citation on every read. An optional `searched` field in the file; a binary before v0.6.0-dev.9 ignores it.

Otherwise its standing is `aged`, `searched-moved` or `unreadable`: a `none-found` row citing it turns `stale` (`cited evidence moved: … was no-data, now aged`), and a new one is refused. The decision is the proved `pin` kernel ([gate evidence spec](../rfcs/2026-11-18-gate-evidence-binding-and-pins.md)).

**Keeping what you saw** (built in v0.6.0-dev.10). `--snapshot FILE` keeps the look's bytes (the page, the query result, the screenshot) in a pinned [attached store](stores.md#keeping-a-looks-bytes-snapshots) and cites them from the observation, beside `cite`. An `ok` look then grounds only while both its source citation and its snapshot read fresh: a snapshot whose commit no ref reaches stops it grounding, and an expired source citation is not revived by a snapshot (both proved, `store::snapshot` and `of_observation_antitone`). Its `looked:` line is flagged `!snapshot`; in `--json` that line also carries `"snapshot": {"store", "rev", "path", "verdict", "basis": "pin"}`, the newest look's snapshot and what it reads now (since v0.6.0-dev.11).

Cite the file (or its bare name in this run, with or without `.json`) as a `REF` of a `supported` row. It is grounded only while its status is `ok` and its citation is fresh; otherwise its standing is `not-fresh:<n>` or the status, and `gate cover` refuses it. When an `ok` look's citation ages, the item turns `stale` like any moved evidence.

A look that could not tell is still worth keeping. Record it with `--for GATE.ITEM`, cover the item `unsupported` (or `not-applicable`) with a reason that names the file, and every look made for that item shows under it in `gate status`, `gate cover`'s answer and `resume`, newest file last. The row may also cite the file itself (built in v0.5.0-dev.3): `gate cover review perf unsupported runs/<run>/observed/<file>.json --reason TEXT --by WHO`, or `"refs":["<file>"]` in a `--from` row. An `unsupported` or `not-applicable` row still needs its reason and may cite only observations of this run (by path or bare name, any status, refused when not a readable observation); they are recorded with their standing at write time and never change how the item stands:

```text
  item: perf [unsupported] (optional) the dashboard did not answer: runs/run-…/observed/20261111T000002Z-….json by agent @runs/run-…/covers/review.perf-20261111T000000Z-….json:1 !unsupported
  looked: 3 (timeout, no-data) @runs/run-…/observed/20261111T000002Z-….json:1
```

`resume` also counts the run's observations: `observations: 4 (timeout, no-data, ok) in runs/<run>/observed/`.

### Which item the evidence was for (built in v0.6.0-dev.9)

Grounded is not the same as relevant: any grounded reference can back any item. `gate status` and `gate cover` add a `bound:` line under an item that stands `supported` or `none-found`, for each cited reference that
- is a look recorded `--for` another item (`!other-item`); or
- also backs other items that stand on it (`!shared`, with how many, across every checklist of the run).

```text
  item: errors [supported] 1 reference by agent @runs/run-…/covers/review.errors-….json:1 !other-item !shared
  bound: recorded for review.perf, not this item @runs/run-…/observed/20261111T000000Z-….json:1 !other-item
  bound: also backs 1 other item @runs/run-…/observed/20261111T000000Z-….json:1 !shared
```

These lines only report: no item's standing changes and nothing is refused. `gate status` counts the references that back more than one item in its trailer as `shared=N` (from v0.6.0-dev.36), shown only when there is one. A shared reference is often right (one test run can answer several items), so the count is there for a reader, not a rule. An item that must have its own evidence says so in the definition: `own_evidence` and `evidence_from` (above).

## What is claimed

- **Mistakes, not adversaries.** A gate catches a forgotten check, a check run on other bytes, and a "tests pass" that is stale. A careful forger can still write a receipt that reads as valid; nothing is signed.
- **Git is the tamper evidence.** Definitions, receipts and statements are tracked text, so a weakened definition or an edited receipt shows in a diff.
- **A gate does not stop anything** unless you add a guard rule. An agent can skip `gate run`. `gate status` and `resume` will show the gate as open. A [guard rule](hooks.md#guard-rules) (built in v0.5.0-dev.1) can refuse a named command, such as `git commit`, until the run's gates are met; it is a guard, not enforcement.
