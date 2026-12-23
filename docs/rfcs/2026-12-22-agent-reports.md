---
rfc: "2026-12-22-agent-reports"
title: "Reports about the tool: an agent drafts one, the operator reads it and sends it"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-22
updated: 2026-12-23
issue: "https://github.com/writfold-dev/writfold/issues/878"
milestone: "v0.6.0-dev.94"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Reports about the tool

The owner asked on 22 December 2026 for what oh my pi has: an agent that
meets a fault in the tool it is working with says so, and the fault reaches
the people who can fix it. In Writfold the report would be a public issue,
and an agent at work holds private code, paths, names and tickets. This RFC
says how an agent drafts a report, what the draft holds, who sends it and
how a report ends as a fix.

The frames are in [`docs/design/commands.md`](../design/commands.md#reportcall).

## Summary

- **An agent drafts; it never sends.** In the harness the model has a
  `report` tool. Under Claude Code the agent runs `writfold kb report
  draft`. Either writes one file on this machine and nothing else.
- **A draft is redacted before it is stored**, and it holds a fixed set of
  short fields: which tool, what kind of fault, what was expected, what
  came back, a small way to see it again, the version and the platform.
- **The same fault twice is one draft** with a count. A fingerprint of the
  fault finds it, on this machine and on the tracker.
- **The operator reads the exact text before it leaves.** `/reports` lists
  the drafts; Enter opens a box with every row that would be posted. The
  box starts on No.
- **Sending is publishing.** The host posts the issue with the operator's
  own `gh`, outside the sandbox, after the `publish` site and the
  operator's answer. No model can post one.
- **Less friction is the operator's choice, in the operator's own file:**
  `report = "held"` posts a clean draft without the box and prints it
  whole. A project file can only say `ask` or `off`.
- **No collector, no telemetry, no installation ID.** There is no server on
  this path, and nothing is sent to anyone but the public tracker.
- **The loop closes on the tracker:** reports are groomed into one issue
  per fault, and a fault closes with a test or a stated reason. A fault in
  a project's own rule or skill never leaves the machine: it becomes a KB
  proposal.

What does not change: Core stays network-free, the delivery guard and the
`publish` site decide as they do today, and a session that never meets a
fault sees one more tool in its list and nothing else.

## Motivation

On 22 December the owner drove the harness with a real model and found a
session stuck in `run`, no way to tell whether tokens were being spent, and
several missing pieces, each of which became an issue by hand
([#871](https://github.com/writfold-dev/writfold/issues/871) to
[#876](https://github.com/writfold-dev/writfold/issues/876)). An agent in
such a session often meets the fault first and has no way to say so. The
repository already carries six issues titled "Feedback of ...", each
written up by hand from field use
([#178](https://github.com/writfold-dev/writfold/issues/178),
[#253](https://github.com/writfold-dev/writfold/issues/253),
[#370](https://github.com/writfold-dev/writfold/issues/370),
[#391](https://github.com/writfold-dev/writfold/issues/391),
[#405](https://github.com/writfold-dev/writfold/issues/405),
[#506](https://github.com/writfold-dev/writfold/issues/506)). The agent
that hit the fault has the best evidence and the least memory: when its
session ends, the detail is gone.

An issue alone is not enough: this adds a tool, a record format, a verb, a
decision about what may leave a machine, and a setting.

## Prior art: oh my pi

Read from the source of [oh my pi](https://github.com/can1357/oh-my-pi)
(MIT) at commit `be147d68` on 22 December 2026:
`packages/coding-agent/src/tools/report-tool-issue.ts`,
`src/cli/grievances-cli.ts`, `src/prompts/system/system-prompt.md` and the
privacy page of its site. Ideas were taken. No code or text was copied.

What it does:

- **A tool, `report_issue`,** with one string: the tool's name, a colon and
  a short description. It is offered to the model by default ("Auto-QA").
- **When.** Its system prompt asks for a report whenever a tool's output is
  not what the tool's description says, adds that a false positive is
  fine, and asks the model to leave out names, hosts, IDs and secrets.
- **Consent, once.** The first report opens a Yes or No dialog that shows
  that report. Yes is stored and covers every later report without asking.
  No turns the feature off. With no terminal, nothing is recorded unless an
  environment variable says so.
- **Where it goes.** Not to GitHub. Reports are queued in a local SQLite
  file and posted in batches to a collector the project runs
  (`qa.omp.sh`), with the tool, the text, where the tool came from
  (built-in, an MCP server, an extension), the model, the version, the
  platform and a random installation ID.
- **Redaction** when a report is recorded and again when it is sent: the
  home directory, the login name in the forms that name a user,
  credentials, e-mail addresses, UUIDs, addresses of machines and long
  opaque IDs.
- **A command for the operator** to list, delete and push the queue.
- No duplicate is found on the client.

| Taken | Why |
|---|---|
| A tool the agent can call in one step, in the middle of its work | A report that needs a detour is not made |
| The trigger: the output is not what the description allows | It is a test the agent can apply, and it keeps policy refusals out |
| Redaction when a report is recorded, not only when it is sent | A draft on disk is already a copy |
| Where the tool came from, as a field | A fault in someone else's MCP server is not Writfold's |
| A local queue with a command to list and delete | The operator can see everything that was ever drafted |

| Not taken | Why |
|---|---|
| A collector | No server on the product path ([AGENTS.md](../../AGENTS.md)). A public issue is also where a user can see what became of a report |
| One consent for every later report | The operator would approve text they have not seen |
| On by default with a network send | Drafting is on; sending is asked each time |
| An installation ID | Duplicates are found by the fault, not by the machine |
| One free string | Fixed fields can be checked, capped and compared |

## Behaviour

### Drafting, in the harness

```text
● Search("unwrap_or" in src)
  ⎿ src/config.rs:92 · src/loader.rs:14 · … 7 more
  ⎿ complete · 14 rows · ledger:search:src · #40
● Report(search · bug)
  ⎿ A second call returns fewer rows than its receipt says
  ⎿ draft 3fa9c1d2 · seen 2 times · replaced: 2 paths, your home folder
  ⎿ complete · kept on this machine, not sent · /reports · #41
```

- **The tool** is `report`, with the fields `about`, `kind`, `title`,
  `expected`, `got` and `repro`. It is judged at `pre-tool` like any call,
  so a guard rule can deny it. It writes one file outside the work tree, as
  the journal is written, and reaches nothing else: it is held in both
  modes and never asks.
- **What the model is told**, in the session's start packet, in about fifty
  words: draft a report when a Writfold tool does something its description
  does not allow (an internal error, a result that contradicts its own
  receipt, a `next:` that does not lead out), once per fault, then go on
  with the task; describe the tool's behaviour and not the project; a
  refusal by one of the project's rules is not a fault of the tool.
- **The result** tells the model the draft's ID, that the operator decides
  whether it is sent, and not to try again.
- **At most five new drafts a session.** The sixth is refused with a
  `next:` line. A repeat of a fault already drafted adds to its count and
  does not use the cap. A child agent's reports count in the same five.
- **The host drafts too.** When a tool ends in an internal error, when the
  journal cannot be written or a frame cannot be drawn, the host writes a
  draft itself (`by the host`). Such a draft has no free text: the tool,
  the class of error, Writfold's own source file and line, the version and
  the platform. It cannot hold a word of the project.
- **Session start and end say what waits:** `2 report drafts wait ·
  /reports`.

### Drafting, with Core alone

Under Claude Code, or from a shell:

```text
$ writfold kb report draft --about "kb find" --kind bug \
    --title "find --tickets leaves out the last row" \
    --expected "3 rows, as records=3/3 says" --got "2 rows under shown=3"
report 9b21f07c44aa0e13 [draft] kb find · bug: find --tickets leaves out the last row !local
  field: seen=1 session=s1 writfold=0.6.0-dev.85 replaced=none
  next: the operator reads it: writfold kb reports show 9b21f07c44aa0e13
# note: drafted on this machine; nothing was sent, and Writfold never sends one
```

- `writfold kb reports` lists the drafts; `show ID` prints the title and
  the body exactly as they would be posted, and the `gh` command that would
  post them; `drop ID` deletes one; `sent ID --ref URL` records that it was
  posted, as a statement, the way `deliver posted` does.
- **Core sends nothing.** The `writfold` binary has no network. The
  operator runs the printed command, or tells the agent to, and Claude
  Code's own permission prompt then shows it.
- **With a delivery guard**, a team adds one route and the guard passes
  only the bytes of a prepared report:
  `gh issue create: mode=tool-report part.title=--title,-t part.body.file=--body-file,-F`.
  `writfold kb reports prepare ID` writes the title and body as a delivery
  candidate of that mode in the current run, and the mode's checks (a deny
  list among them) decide whether it is ready. This is made of parts that
  exist: bundle routes, deny lists and `deliver posted`
  ([delivery modes](../guide/delivery-modes.md)).
- The `writfold:kb` skill gains four lines: when to draft, that a draft
  sends nothing, and never to post one unasked. The session-start context
  lists waiting drafts, as it lists proposals.
- A KB can refuse drafts: `.writfold/reports.toml` with
  `schema = "writfold-reports/1"` and `draft = false`. The verb then exits
  3 and says so.

### What a draft holds

One file, `<git dir>/writfold/reports/<id>.json`, in the private Git
directory of the KB the session uses. It is never in a work tree, never in
the index, never committed and is lost with the clone, as local proposals
are.

```json
{
  "schema": "writfold-report/1",
  "id": "3fa9c1d2e07b44aa",
  "state": "draft",
  "by": "agent",
  "about": "search",
  "source": "builtin",
  "kind": "bug",
  "title": "A second call returns fewer rows than its receipt says",
  "expected": "The receipt said `complete · 14 rows`, so 14 rows.",
  "got": "9 rows under the receipt `complete · 14 rows`.",
  "repro": "search \"unwrap_or\" in <path-1>; edit <path-2.rs>; the same search again",
  "writfold": "0.6.0-dev.85",
  "harness": "writfold-agent",
  "model": "gpt-6.3-astra",
  "platform": "linux x86_64",
  "seen": [{"session": "7f3a9c04", "at": "2026-12-22T14:02:11Z", "writfold": "0.6.0-dev.85"}],
  "replaced": [{"what": "path", "count": 2}, {"what": "home", "count": 1}]
}
```

- **`about`** is a tool of the harness, a `kb` verb, a site, `harness` (the
  screen and keys), `docs` or `other`. A name Writfold does not know is
  stored as `other` with the name in the title.
- **`source`** is `builtin`, `mcp` or `project`. A fault in an MCP server
  is its author's, and a fault in a project's rule, skill or gate is the
  project's. Neither is ever sent to Writfold's tracker (below).
- **`kind`** is `bug` (it did what its description does not allow),
  `refusal` (a refusal that contradicts itself or whose `next:` does not
  lead out), `friction` (it worked and cost a detour) or `docs` (the
  description is wrong).
- **Sizes.** The title is one line of at most 100 characters; `expected`,
  `got` and `repro` at most 600 each. A longer value is refused, not cut:
  the agent shortens it.
- **Evidence.** The version, the harness, the model's name, the operating
  system and architecture, the tool, the refusal or error as Writfold
  printed it, and the smallest way to see it again. Never a transcript, a
  file's content, an environment or a journal.
- **The session and the times in `seen` stay on this machine.** The posted
  text holds the count.

### Redaction

Applied to `title`, `expected`, `got` and `repro` before the file is
written, by one pure function. In order:

1. **Secrets:** anything shaped like a key or a token, and credentials in a
   URL, become `<secret>`.
2. **Paths:** every path becomes `<path-N>` with its extension kept
   (`<path-2.rs>`), numbered by first appearance, so a repro still reads.
   The home folder and the login name go with them.
3. **What Core knows is the project's:** every record ID and alias of the
   KB's index, asset names, the run, branch and remote names, remote URLs,
   and Git's user name and e-mail become `<record-N>`, `<branch-N>`,
   `<remote>` and `<name>`.
4. **Shapes:** e-mail addresses, host names, addresses of machines that are
   not this one, UUIDs and long opaque IDs become `<email>`, `<host-N>`,
   `<ip>` and `<id>`.
5. **The operator's deny list** (`[reports] deny`, a `writfold-deny/1`
   file in the operator's own configuration: an employer's name, a
   product's code name). A hit is not replaced. It stops the send until the
   text is edited, and the finding names the line and the rule without
   copying the match, as `references.denied` does.

The draft records what was replaced as kinds and counts, never the
originals. Redaction is a filter over shapes and known names. It cannot
know that a plain word is private, which is why the default is that a
person reads the text.

### Duplicates

- **The fingerprint** is the first 16 hex digits of the SHA-256 of `about`,
  `kind` and `got`, with `got` in lower case, placeholders without their
  numbers, every run of digits as `0` and every run of white space as one
  space. The title and `expected` are left out: a model words them anew
  each time.
- **On this machine** a draft's ID is its fingerprint. Drafting the same
  fault again adds a line to `seen` and writes no second file. This holds
  after it was sent, dropped or found on the tracker; the answer then says
  which (`already sent as #1204`).
- **On the tracker** the posted body carries the fingerprint. Before
  posting, the host searches the tracker's issues for it, open and closed.
  On a match nothing is posted, and the draft is marked with the issue.
  The search sends the fingerprint and nothing else. A hit counts only
  when its body holds that fingerprint.

### Reviewing and sending, in the harness

`/reports` is one more user of the list under the prompt:

```text
  reports drafted here · enter reviews one · ctrl+o reads it whole · esc closes
❯ 3fa9c1d2  22 Dec 14:02  search  bug       A second call returns fewer rows than it says     twice
  81c07be4  22 Dec 13:40  run     friction  A refusal's next: names a flag run does not take
  c2d90a16  22 Dec 11:05  edit    bug       The tool returned an internal error               host
  0b77e2aa  21 Dec 18:12  sent as #1204
  55aa90c1  21 Dec 09:30  already on the tracker as #1187
```

Enter opens the box:

```text
● Report(send 3fa9c1d2)
╭─ you asked · 1 of 3
│  report: post this as a public issue on writfold-dev/writfold?
│  title       search: a second call returns fewer rows than its receipt says
│  about       search · bug · writfold-agent 0.6.0-dev.85 · linux x86_64 · gpt-6.3-astra
│  expected    The receipt said `complete · 14 rows`, so 14 rows.
│  got         9 rows under the receipt `complete · 14 rows`.
│  repro       search "unwrap_or" in <path-1>; edit <path-2.rs>; the same search again
│  seen        2 times in 1 session · fingerprint 3fa9c1d2e07b44aa
│  replaced    2 paths, your home folder · nothing from your deny list was found
│  sends       the seven rows above and nothing else, as you, through gh
│  first       the tracker is searched for the fingerprint; a match is not posted again
│  without it  the draft stays on this machine
│    1. Yes, post this report
│  ❯ 2. No, keep the draft
│    3. No, and drop the draft
│    4. No, and edit it first
╰─
```

- **The box shows the thing itself:** every row that will be posted, whole.
  A row wraps inside the box and is never cut. `Ctrl+O` shows the bytes in
  the pager.
- **It starts on No**, as every permission box does.
- **The answer names the digest of these bytes.** An approval for one text
  approves no other, so an edit asks again.
- **Edit it first** opens the operator's editor on the four text fields.
  On return, redaction and the deny list run again and the box shows the
  new text.
- **A hit on the deny list** takes option 1 away. The box says which line
  and which rule.
- **Sending** is judged at the `publish` site, with the kind `report`, so a
  guard rule can refuse it. The host then runs `gh issue create` for the
  one tracker with the title, the body on its standard input, and the label
  `agent-report`: outside the sandbox, as the operator, with the network.
  The box says so. The intent is journaled before the post. Every call
  names `github.com`, and `GH_HOST` and `GH_REPO` are not handed on, so a
  `gh` set up for another server sends nothing there.
- **A post that may have arrived** is not said to have failed. Only a `gh`
  that was not found, did not start or is not signed in puts the draft
  back to `draft`; a timeout, a signal, a failed exit or no printed address
  leaves it `sending`, told as not confirmed.
- **The result** is a host block with the issue's address, or with the
  issue that already holds the fault:

```text
◆ Report(sent 3fa9c1d2)
  ⎿ search: a second call returns fewer rows than its receipt says
  ⎿ https://github.com/writfold-dev/writfold/issues/1204
  ⎿ complete · posted by gh as you · approved once by you (#44) · #45
◆ Report(not sent 55aa90c1)
  ⎿ already on the tracker as #1187, open: the fingerprint is the same
  ⎿ complete · nothing was posted · the draft is marked #1187 · #47
```

- **Without `gh`, or with `gh` not signed in,** option 1 reads `Open it in
  the browser, filled in`. The host prints the tracker's new-issue address
  with the title and body in it (the title alone past 8,000 bytes, with
  where to copy the text from), and the operator posts it there. The
  draft is marked `opened`, not `sent`: the host saw no post.
- **A crash between the post and the record** leaves the draft `sending`.
  It is not posted again. The draft keeps the address `gh` printed, and the
  next review reads that. With no address it lists the newest issues (not
  the search, which lags behind a new issue) and looks for the fingerprint
  in their bodies: the draft is `sent` if one holds it, `draft` if the list
  was read and none does, and stays `sending` if it was not read.
- **A draft that is not Writfold's** (`source` `mcp` or `project`) has no
  option 1. The box says where it belongs: the server's author, or a KB
  proposal (below).
- **With no operator** (a script or a pipe) a question is a refusal, as for
  every effect. Drafts are still written.

### The setting

```toml
# ~/.config/writfold/harness.toml, the operator's own
[effects]
report = "ask"        # ask (the default) | held | off

[reports]
deny = "report-deny.toml"     # a writfold-deny/1 list beside this file
to = "writfold-dev/writfold"  # for a fork that keeps its own tracker
```

- **`ask`:** drafts are written; each send asks with the box.
- **`held`** posts without a reader, over a filter that knows shapes and
  names and not meanings: a private word it does not recognise is published.
  A draft of a fault that is Writfold's, with no hit on the deny list and no
  secret replaced, is posted when its turn ends, without the box. It is printed
  whole in the transcript, with `held by your file` in its receipt. A draft
  with a hit, or with a secret replaced, still asks. Only the operator's own file can say `held`.
- **`off`:** the tool is not offered, the host drafts nothing and nothing
  can be sent.
- A project's `.writfold/harness.toml` may say `ask` or `off` and never
  `held`, by the rule every effect has (`approval::effective`,
  `project_never_widens`). `[reports]` is read from the operator's file
  only, and a project file that holds it refuses the session start, as
  `[mcp]` does.

### How the loop closes

1. **On the tracker.** A posted report has the label `agent-report` and a
   fixed body: a header of `about`, `kind`, version, harness, model,
   platform, the fingerprint and the count; then Expected, Got, Repro and
   what was replaced; then one line saying whether a person read it before
   it was posted.
2. **Grooming.** A maintainer's session lists the label, groups reports by
   fault, and keeps one tracked issue per fault with its reports linked
   and their count. A report that repeats a tracked fault is closed as a
   duplicate of it.
3. **A fault closes with a test or a reason.** The fix names the test that
   would have caught it, built from the report's repro. A report whose
   tool was right is closed as `declined` with the description changed if
   it misled: that report was a `docs` fault.
4. **The lesson.** When several reports share a cause, the fix is the rule
   that removes the cause: a law with its mutant, a golden frame or a line
   in a tool's description. The tracked issue says which.
5. **The project's own faults stay home.** A draft whose `source` is
   `project` (a guard rule that refuses what it should allow, a skill that
   misleads) is never offered for sending. `kb reports show` prints the
   `writfold kb propose ticket` call that would record it, and accepting
   that proposal is the existing path
   ([feeding back](../guide/feeding-back.md#proposals)). That is where a
   project's rule gets its lesson.

### What an existing setup can notice

The model's tool list has `report`. The start packet is about fifty words
longer. `/reports` exists. `writfold kb report` and `kb reports` exist. A
directory `reports` appears under the KB's private `writfold` directory.
`[effects]` takes `report`, and the operator's file takes `[reports]`.

## Proof obligations

**The kernel.** `crates/writfold-core/src/native/report.rs`, pure:

```rust
pub enum State { Draft, Sending, Opened, Sent, Known, Dropped }
pub struct Facts {
    pub state: State,
    /// The fault is Writfold's, not an MCP server's or the project's.
    pub ours: bool,
    /// The deny list has a hit in the text.
    pub denied: bool,
    /// An operator's answer names the digest of exactly these bytes.
    pub answered: bool,
    /// Redaction replaced a secret in the text.
    pub secret: bool,
}
pub enum Verdict { Send, Ask, Refuse(Why) }
pub fn sendable(standing: Standing, facts: &Facts) -> Verdict
```

**Theorems**, in Lean (`proofs/Calculus/Report.lean`), before the kernel is
wired; `report_sendable_implements` proves the kernel is the same function:

- `report_off_never_sends`: under `Off` the verdict is `Refuse`.
- `report_ask_needs_answer`: under `Ask`, `Send` only when `answered`.
- `report_denied_never_sends`: with `denied`, never `Send`, under any
  standing and any answer.
- `report_not_ours_never_sends`: without `ours`, never `Send`.
- `report_sent_once`: `Send` only from `Draft` or `Opened`.
- `report_sending_refuses`: from `Sending` the verdict is `Refuse`: the
  host must look at the tracker first.
- `report_held_asks_when_unsure`: under `Held`, `Send` without an answer
  only for a draft that is ours, not denied and had no secret replaced;
  otherwise `Ask` or `Refuse`.
- `report_send_iff`: `Send` is exactly: not `Off`, ours, not denied, from
  `Draft` or `Opened`, and answered where the standing is `Ask` or a secret
  was replaced. `report_asks_only_unanswered`: `Ask` only then, with no
  answer.
- `Life.report` (law T): the moves are `Draft → Sending → Sent`, `Sending
  → Draft`, `Draft → Opened`, `Draft → Known`, `Draft → Dropped`, `Opened →
  Sending`, `Opened → Sent`, `Opened → Known`; nothing leaves `Sent`, `Known`
  or `Dropped`. `report_known_only_unsent`: `Known` is reached only from
  `Draft` and `Opened`, so a match is looked for before `Sending`.
  `report_send_is_a_move`: every `Send` has a move to `Sending`, so the
  post of an opened draft is on the record like any other.

The standing is the existing `native::approval::effective`, so that a
project never widens it is already proved; `report` joins the effects it
covers. That the answer which sends is one that passes a question anywhere
is `report_answer_is_the_approvals`, on
`Calculus.Approval.pass_needs_answer`.

**Mutants:** drop the `denied` test; treat `Sending` as `Draft`; let `Ask`
send without an answer; let `Held` send a draft that is not ours.

**Tested and unproved**, with property tests and a mutant each:

- **Redaction** (`report::redact`, pure, in Core). It is idempotent. No
  token of the known set (the home folder, the login name, a record ID of
  the index, a branch, a remote, Git's name and e-mail) is in its output.
  The same token gets the same placeholder within one draft. Removing a
  rule fails a test.
- **The fingerprint.** It does not change with the numbers of
  placeholders, with digits or with white space, and it does change with
  `about`, `kind` and the words of `got`.
- **A host draft holds no free text.** Its fields are enumerations,
  numbers and Writfold's own source location: a property of the type,
  pinned by a test that builds one from a fault whose message holds a
  path.
- The verbs, the file IO, the box and the list, with golden frames at 100
  and 60 columns and in ASCII; the `gh` invocation against a stub; the
  tracker search against recorded answers.

**No model of a protocol is needed.** The only protocol is "write the
intent, post, record", which is the journal's rule for every call, and the
uncertain state is resolved by reading the tracker.

- **Referent:** a draft's `about` is resolved against the tools and verbs
  the binary declares; a posted issue's address is `gh`'s own output.
- **Universe:** the drafts of this KB's private directory. `kb reports`
  prints every one, with its state.
- **Site:** `pre-tool` for the draft and `publish` for the send. With no
  operator the send is refused.

## Design

- **Core** (`crates/writfold-core`, `crates/writfold-kb`): the record, the
  redaction, the fingerprint, `sendable`, and the verbs `kb report draft`
  and `kb reports list|show|drop|sent|prepare`. It reads the KB's index
  for the names to redact. It never opens a connection.
- **The harness** (`apps/writfold-agent`): the `report` tool, the host's
  own drafts, the start packet's lines, `/reports`, the box, the `gh`
  call, the tracker search and the journal lines. It calls Core for the
  record, the redaction and the decision.
- **Order of a send:** read the draft; compute the bytes and their digest;
  `sendable`; the box, unless held; the `publish` site; journal the intent;
  search the tracker; write `sending`; post; keep the address; read it
  back; write `sent`. A failure after the request may have left leaves
  `sending`.
- **`gh` and nothing else.** An MCP route cannot carry an issue today: the
  host sends one field per MCP call
  ([#469](https://github.com/writfold-dev/writfold/issues/469)) and an
  issue is a title and a body. `[mcp]` is not used here.
- `writfold-report/1` gets its `[[sort]]` row in `laws/laws.toml` in the
  commit that adds it. The state's `[[word]]` row is there with the kernel
  and names `Life.report` from that same commit, because a lifecycle must
  be carried by a sort.

## Compatibility and reversibility

New files only. An older binary does not read them. Removing the feature
removes the tool, the command and the verbs and leaves a directory of
drafts the operator can delete. Issues already posted stay on the tracker.

## Alternatives

- **The model posts the issue itself** with `gh` through `run`. Rejected:
  the text would be the model's, unredacted, and the only gate would be
  the network question, which does not show what is sent.
- **A collector, as oh my pi has.** Rejected: a server on the product
  path, and reports no user can see.
- **Ask once, then send everything.** Rejected as the default; it is what
  `held` gives the operator who wants it.
- **Send only host drafts.** They cannot leak, and they miss the faults
  only an agent can describe: a wrong description, a misleading `next:`.
- **Track drafts in the KB's work tree.** Rejected: a draft would be
  committed and pushed with the KB before anyone decided it may leave.
- **Use a delivery mode for every send**, in the harness too. Rejected
  for the harness: it would need a mode file and a route in every KB,
  and the plain `writfold` start has neither. Core offers it for teams
  that already guard their posts.
- **Do nothing.** People go on writing "Feedback of" issues by hand, from
  what they happen to notice.

## Evidence and tests

Property tests for redaction and the fingerprint; the Lean theorems and
their mutants; `apps/writfold-agent/tests/` tapes for: a draft, a repeat, a
sixth draft refused, a host draft from a tool that fails, the box answered
each way, a deny-list hit, `held`, a crash after the intent, a match on the
tracker, no `gh`; golden frames for every `report*` frame of
`docs/design/src/commands.txt`; a sentinel test that a draft made in a
session whose paths, branch and record IDs are known strings holds none of
them; a test that a project file with `report = "held"` or `[reports]`
refuses the start.

## Rollout

Each step is safe alone. No milestone is set here.

1. [#886](https://github.com/writfold-dev/writfold/issues/886): the
   laws of sending and the `report` effect.
2. [#887](https://github.com/writfold-dev/writfold/issues/887):
   redaction and the fingerprint.
3. [#888](https://github.com/writfold-dev/writfold/issues/888): the
   record and the `kb report` verbs.
4. [#889](https://github.com/writfold-dev/writfold/issues/889): the
   `report` tool in the harness.
5. [#890](https://github.com/writfold-dev/writfold/issues/890):
   `/reports`, the box and the send.
6. [#891](https://github.com/writfold-dev/writfold/issues/891): the
   host's own drafts.
7. [#892](https://github.com/writfold-dev/writfold/issues/892): `held`,
   `off` and the operator's deny list.
8. [#893](https://github.com/writfold-dev/writfold/issues/893): the
   tracker's side: the label, the body, grooming and how a fault closes.
9. [#894](https://github.com/writfold-dev/writfold/issues/894): under
   Claude Code: the skill's lines, the session-start line and the guard
   recipe.

## Unresolved questions

None blocks acceptance. Each has a default the owner can change.

1. **Drafting is on by default; sending asks.** The other choices are
   drafting off until the operator turns it on, or `held` as the default
   for the owner's own machines only (which is what the operator's file is
   for).
2. **`held` covers the agent's drafts too**, not only the host's. The
   narrower choice is that an agent's free text always asks.
3. **The model's name is in a posted report.** It helps tell a tool fault
   from one model's habit. It can be left out.
4. **Five drafts a session.**
5. **One tracker.** Reports go to this repository. A separate repository
   for them would keep the issue list quieter and split the history.

## Decision log

- 2026-12-22: drafted after the owner asked for oh my pi's self-reporting
  in Writfold. Accepted under the owner's accept-by-default rule and
  blanket approval; the owner reviews, amends or rejects afterwards.
- 2026-12-22: oh my pi's reports go to a private collector, not to GitHub.
  This RFC sends them to the public tracker instead, and for that reason
  puts a person's reading before every send by default.
- 2026-12-23: the send kernel and its laws landed, called by nothing (#886).
  `Opened → Sending` was added to the lifecycle: the verdict allows a send
  from `Opened`, and without the move its post would have left no record to
  recover from after a crash.
- 2026-12-23: under `held`, a draft from whose text a secret was replaced is
  asked about. A secret the filter caught says the text came near others.
- 2026-12-23: review of the send (#890). The search now comes before
  `sending`, so a match needs no move out of it, and `Opened → Known` was
  added for a draft whose address was opened and never posted.
- 2026-12-23: `held` and `off` landed (#892). Under `held` only a draft the
  session itself made is posted, when no turn runs; a draft kept from an
  earlier session waits, though the fault is seen again. A draft that still
  asks says so in a block and opens no box of its own, so that a box never
  takes the keys of a sentence being typed. No move was added for a sent
  issue that was deleted: `sending → sent` by `kb reports sent` covers it.
