---
rfc: "2026-12-18-harness-machinery"
title: "Harness machinery: one engine, events in, commands out"
status: accepted
implementation: in-progress
authors: [Fable]
created: 2026-12-18
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/463"
milestone: "Harness 1: a mediated turn"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Harness machinery: one engine, events in, commands out

The [direction RFC](2026-12-18-harness-direction.md) says what the harness
must guarantee. This one says how it is built so that the guarantee has one
place to live and the terminal stays fast: a Rust engine that is a pure step
function, an event bus with two classes of traffic, a terminal that repaints
only a small live region, and a crate layout in which Core never learns the
harness exists.

**Verdict on the machinery as the owner described it: build it.** A Rust
core, an event bus for subagents and other agents on the host, a terminal
that feels like Claude Code, loops and subagents, no plugins, no public
customisation API yet. Three shapes are fixed here that the description left
open: the engine is synchronous and single-writer (no async runtime in it);
the bus is mail with a delivery point, not a broadcast channel; and the
terminal is an inline viewport over the terminal's own scrollback, not a
full-screen application.

## Proof obligations

No new verdict is decided here; the decisions and their theorems are in the
[direction RFC](2026-12-18-harness-direction.md#proof-obligations). This RFC
adds structure that is checked, not proved:

- `writfold-harness` and `writfold-harness-view` are Tauten `core` crates:
  no file, process, network, clock, terminal or global state. Checked by
  `cargo tauten check` in the quality gate.
- The ring map admits `writfold-harness` to import only `writfold-core`,
  and no Core package to import either harness crate
  (`rings::tests::core_never_depends_on_the_harness`).
- The properties in [Which tool proves what](#which-tool-proves-what), each
  with its issue.

## The engine

```text
            ┌────────────── edge (apps/writfold-agent) ──────────────┐
 keys ─────▶│ input thread                                            │
 provider ─▶│ provider thread ─┐                                      │
 tools ────▶│ tool workers ────┼─▶ intake ─▶ Engine::step(Event) ──┐  │
 Core ─────▶│ policy worker ───┘   (bounded)        │               │  │
 clock ────▶│ Tick{now_ms}                          ▼               │  │
            │                              Vec<Command>             │  │
            │   Consult ─▶ policy worker   Dispatch ─▶ tool worker  │  │
            │   Request ─▶ provider        Show ─▶ scene ─▶ frame   │  │
            └──────────────────────────────────────────────────────────┘
```

- **One writer.** `Engine::step(&mut self, Event) -> Vec<Command>` is the
  only function that changes session state. There is no lock inside the
  engine and no second entry point.
- **Events in.** A prompt, a site's verdict, model text, a model's call, a
  tool's output and return, an interrupt, a tick. Nothing else.
- **Commands out.** Ask a site (`Consult`, with a deadline), send a model
  request (`Request`, with exactly what was released), run a call
  (`Dispatch`), tell the presentation (`Show`). The engine performs none of
  them.
- **Time is an event.** The edge samples its clock into `Tick { now_ms }`.
  The engine never reads one. A site not answered by its deadline becomes
  the turn input `Expired` on the first tick at or after it. There is no
  fixed-rate tick: an idle session receives none and wakes for nothing.
- **Decisions are not here.** Each agent's turn advances only through
  `turn::step`, which moves to Core once proved (#464). The engine keeps
  the bookkeeping the kernel does not need: which call is pending, what
  will be released, which deadline is running, who the parent is.
- **Replay.** Because every input is an event, a recorded list of events
  reproduces a session's commands exactly. That list is the test fixture,
  the bug report and, later, the journal's shape (#470).

No async runtime in the engine or the application's core loop: threads and
bounded queues. If a provider client needs async, it stays inside the
provider adapter's own thread.

### What was taken from strop, and what was changed

The owner pointed at strop's engine: a tick as clock, and every mutation as
an event into a small proved core. Read against strop's source:

**Taken.** One owner of state behind one entry point. Time as a sampled
value carried on events, never read inside. Requests distinguished from
completions, so a late answer can be recognised. Effects returned as
commands for an edge to perform. Bounded lanes, with the rule that fairness
is not backpressure and backpressure may slow a worker but never the
keyboard. Painting as a pure function of state, written as one buffered
update. Replaying a tape as the main test. TLA+ models that ship with
mutants.

**Changed.**

- **No engine and server processes.** strop separates an engine from a
  server with a bridge protocol between them. A harness session has one
  terminal. One process, with
  threads at the edge, removes a protocol to specify and version. Paired
  sessions on a host meet as mail through a socket adapter (#458), not as
  clients of a shared engine.
- **The proved part is the kernel, not the reducer.** strop's whole reducer
  is not proved either: its kernel crate is. The same holds here. `turn::step`
  and `admit` are small enough to prove and the engine around them is
  replay-tested.
- **Blocking is a phase.** An editor's reducer never waits. A harness must
  wait for policy before an effect. A site being asked is a phase of the
  turn with a deadline, so waiting is state the kernel can reason about and
  not a thread parked somewhere.
- **Streams are merged before the engine.** Model text and tool output
  arrive far faster than they need to be shown. They merge in the intake
  (below), so the engine's work is bounded by lossless events.
- **No fixed tick.** strop itself samples time on events and has no
  fixed-rate tick. Neither does this.

strop's own history gives the warning to design for: its single entry point
drifted as callers accumulated beside it. Here the entry point is one
function on a type that the edge owns, and a second writer needs a `&mut`
the compiler will not hand out.

## The bus

Two different things were being called a bus. They are separate.

**Mail** (`bus::Mailboxes`) carries messages between agents. A message is
addressed to one agent, waits in a bounded box, and is delivered at the
recipient's **next model request** and at no other moment. It never
interrupts a call, and it never carries authority: it arrives marked as
data from its sender, judged at `mail-send` and `mail-deliver`. A full box
refuses the sender; nothing is dropped. A child's final report is not mail:
it is the result of its parent's `spawn` call, recorded like any result.
Agents of other sessions on the host get an address behind a Unix socket
adapter in the application (#458); the engine sees only mail.

**Intake** (`intake::Intake`) is the queue in front of the engine. Two
classes:

- **Lossless**: prompts, verdicts, calls, returns, interrupts. Never
  dropped, merged or reordered. When the queue is full the producer waits.
- **Stream**: model text and tool output. A stream item merges into the
  waiting item of the same stream if no lossless item was queued after it.
  A flood costs one entry per stream.

The rule from the 16 December RFC holds exactly: coalesce repaints, never
evidence. Merging concatenates display text; a tool's full output goes to
its record through the tool's own outcome, not through the stream.

Editing keys do not pass through the intake. The input thread owns the
prompt editor, so typing is never behind a model. Only what a key means for
the session (a submitted prompt, an interrupt) becomes a lossless event.

## Rendering

The terminal is where a harness is felt. The design removes work instead of
doing it faster.

1. **Inline, not full-screen.** (Amended 22 December 2026, #873: the full
   screen is the default and inline is a setting; see the decision log.)
   Finished blocks are written **once** into
   the terminal's own scrollback and never touched again. Scrolling, search
   and copy are the terminal's, at the terminal's speed. `Ctrl+O` opens a
   pager overlay for retained output; that is the only full-screen surface.
2. **A bounded live region.** Only what can still change is repainted: the
   open blocks (streaming text, a running call's last rows), the agent rows,
   the prompt and the footer. Its height is capped (12 rows in the scaffold),
   so the cost of a frame does not grow with the session.
3. **Scene, then lines, then damage.** `Show` commands update a `Scene` of
   blocks, each with a revision. A block's lines are laid out again only
   when its revision or the width changed (`cache::LineCache`). The live
   lines are compared with what is on screen and only changed rows are
   written (`damage::diff`).
4. **One write per frame.** A frame is one buffer inside a synchronised
   update (DEC mode 2026), so supporting terminals never show half a frame.
5. **Paced by cause.** A key paints at once. Streams share a frame at most
   every 17 ms (`clock::FrameClock`; 16 ms would allow 62.5 a second, over the 60 below). With nothing dirty there is no timer.
6. **Width is the terminal's.** The presentation crate takes the character
   measure as a function; the application supplies it. Resize re-lays the
   live region only; the scrollback is the terminal's to reflow.

### Budgets

Measured on a release build through a PTY into an independent terminal
emulator at 60 and 120 columns, as the existing console test does. The
**standard load** is 16 agents streaming text at 200 tokens a second each
and one tool printing 10,000 lines a second, for 30 seconds.

| Measure | Budget |
|---|---|
| Key to painted cell, standard load | p95 ≤ 16 ms, p99 ≤ 33 ms |
| Key to painted cell, idle | p95 ≤ 8 ms |
| Frame build (scene to bytes) | p99 ≤ 4 ms |
| `Engine::step`, excluding the edge's work | p99 ≤ 200 µs |
| Engine pass before yielding to paint | at most 64 events or 2 ms |
| Bytes written per frame | ≤ 16 KiB |
| Frames per second from streams | ≤ 60 |
| Wakeups per second, idle | 0 |
| Launch to first prompt, warm | p95 ≤ 50 ms |
| Memory held for the live scene | ≤ 32 MiB |
| Lost keystrokes, lost lossless events | 0 |

These are targets until #453 lands the load test; the provisional 50 ms
key-to-paint bound of 16 December is the gate until then. After that the
measured numbers become the budget and a regression fails the gate. The
agent count is not a hard limit: past 16 the agent rows fold into a count,
and the budget is re-measured, not assumed.

## Layering and crates

Owner decision, 18 December 2026: **Writfold Core** is everything Writfold
was, and works alone. **Writfold** is the full toolchain: Core and the
harness. The harness depends on Core. Core never depends on the harness,
because Core must keep working inside harnesses its users cannot replace.

| Ring | Package | Part of | Role |
|---|---|---|---|
| kernel | `writfold-core` | Core | Proved decisions, including the turn kernel (#464) |
| domain | `writfold-domain` | Core | Checked values |
| adapter | `writfold-sources`, `writfold-runtime` | Core | Codecs; Git, files, processes |
| composition | `writfold-kb` | Core | The KB, runs, gates, guards, hooks |
| composition | `writfold-harness` | harness | The engine. Imports `writfold-core` only |
| presentation | `writfold-app` | Core | `kb` verbs (`writfold-tui` and `watch` removed, #487) |
| presentation | `writfold-harness-view` | harness | Scene, layout, damage, frame clock |
| application | `writfold` | Core | The offline binary and the Claude Code plugin's target |
| application | `writfold-agent` | harness | The edge: threads, clock, terminal, provider, tools, Core's policy in process |

`writfold-agent` is the only place the two halves meet: it implements the
engine's `Policy` port by calling `writfold-kb` in process under a closed
posture, and its tools by calling `writfold-runtime` through `writfold-kb`.
Shared tools (reading at a commit, the command reader, gates) are Core
library code used by both the `kb` verbs and the harness tools; there is
one implementation of each. The final command name and how the two ship
together are open (#481).

## No plugins

Everything is in the binary and works without configuration, as in Helix.
There is no plugin runtime, no public Rust API and no scripting hook into
the terminal. What a project customises is **data** that Core already
reads: rules, modes, skills, plans, later flows. Project command hooks at
sites are data too (a command, a site, a time limit) and can only narrow.
The configurable footer and extension slots sketched on 16 December are
deferred with the rest of customisation (#480). Vim motions in the prompt
are later (#479), after the core loop is settled.

## Which tool proves what

| Property | Tool | Where |
|---|---|---|
| What a turn may do next; admission; the cut of a request | Lean over Aeneas-extracted Rust | #464, existing `proofs/Calculus` |
| Sites under slow, crashed and late workers; mail delivery | TLA+ with TLC, mutants and probes | #465, #478 |
| Intake never drops or reorders a lossless event; layout and damage never panic or overflow, for bounded sizes | Kani | #471 |
| The edge's queue under real thread interleavings | loom | #471 |
| Tiers, layers, no ambient authority, mutation ratchets | Tauten | every gate |
| A recorded event tape gives the same commands | replay tests | #463, grows with each issue |
| Wrapping loses no character and never exceeds the width | tests over every width, then Kani | in the scaffold; #471 |
| What the terminal shows | PTY and an independent emulator | #453 |

**Verus.** Removed from the workspace on 21 November 2026 and not
reintroduced. The owner reopened the question on 18 December 2026 and,
the same day, asked for it to be dropped if it adds nothing: every
property above has a carrier already in the toolchain, and a second proof
toolchain in the gate has a standing cost. An unbounded invariant of a
Rust data structure (for example the intake's ordering) is reached by
keeping that data structure's decisions in the Aeneas-extracted kernel
subset, or is stated as checked up to Kani's bound. Creusot and Prusti are
not proposed either: they would overlap Aeneas on pure code and Kani on
bounded code.

## What the scaffold contains (#463)

On branch `design/harness-direction`:

- `crates/writfold-harness`: `event` (events, commands, views), `engine`
  (the step function, turns, agents, spawn and mail), `turn` (a re-export of
  the proved kernel `writfold_core::native::turn`, #464), `site` (the catalogue, powers,
  deadlines, verdicts), `tool` (calls, outcomes, receipts, the tool trait),
  `bus`, `intake`, `port` (model, policy, tools), `drive` (a single-threaded
  driver), `mock` (scripted model, table policy, canned tools, the demo).
- `crates/writfold-harness-view`: `scene`, `layout`, `cache`, `live`,
  `damage`, `clock`, `line`.
- `apps/writfold-agent`: `--demo` (inline terminal) and `--demo --once`
  (plain transcript), with `demo.rs` and `inline.rs`.

It builds, its tests pass, and the demo runs end to end. It decides nothing
real: the policy is a table, the model a script, the tools canned. Nothing
in it reads a KB.

## Alternatives

- **An async runtime throughout.** It makes "who mutates state" a question
  again and adds a dependency tree to audit. The work is a handful of
  long-lived threads. Rejected for the engine and core loop.
- **A full-screen terminal with its own scrollback.** Every frame then
  costs in proportion to the viewport, and search and copy must be
  rebuilt. Rejected in favour of the terminal's scrollback. Reversed on
  22 December 2026 (#873) after the owner used it: in the scrollback the
  prompt moves, the start of a session is mixed with the shell's output, and
  selecting does not copy. The cost is paid by writing only the rows that
  changed, and by one selection of our own.
- **An engine process and a client.** Useful for several front ends; there
  is one. Rejected until there is a second.
- **A broadcast event bus that tools and extensions subscribe to.** It
  turns ordering into an emergent property. Rejected: commands are
  addressed, and the presentation is the only subscriber.

## Decision log

- 2026-12-18: Owner described the machinery: Rust core, event bus between
  subagents and other agents on the host, a Claude Code feel, loops and
  subagents, no plugins and no public customisation API yet, vim motions
  later, performance first. Reviewed; built as set out here.
- 2026-12-18: Owner asked that strop's engine model be considered. Adopted
  in the form above; the process split is not.
- 2026-12-18: Owner decision: Core is everything Writfold was and stands
  alone; Writfold is the toolchain and the harness. Recorded in the ring
  map.
- 2026-12-18: Owner decision: Verus and other verification tools are on the
  table again. Assignment above.
- 2026-12-18: Owner decision: drop Verus; the curated set (Lean over
  Aeneas, TLA+, Kani, loom, Tauten) is the toolchain. #482 closed.
- 2026-12-18: Accepted under the owner's accept-by-default rule.
- 2026-12-18: First terminal slice (#453). Input is read on its own
  thread into a bounded queue that never drops (a full queue makes the
  reader wait); the loop does at most 64 events or 2 ms of work before it
  paints; a resize clears and repaints only the live region; the terminal
  is restored on drop, on `q`/Esc/Ctrl+C and from a panic hook on any
  thread. A headless load test (`writfold-agent --load-test SECONDS`) runs
  the standard load on simulated time through the scene, composer, diff
  and painter. It found a running call's layout scanning its whole output
  each frame: with one 30 s call, frame build p99 reached 4.4 ms, over the
  4 ms budget, and grew with the output. A block now keeps its line count
  and is laid out from its end. Release build, AMD Ryzen 9 9950X3D (32
  threads) at load 18 to 28 from other work, 30 s at 60 and 120 columns:
  frame build p50 4 µs, p99 10 to 13 µs; one millisecond's views applied
  p99 3 to 4 µs; a key's pass plus frame p99 11 to 26 µs; at most 923
  bytes a frame; 51 paced stream frames a second. These exclude the PTY
  and the terminal emulator, so they are a lower bound on key to painted
  cell. The stream interval is 17 ms: 16 ms allowed 62.5 frames a second.
- 2026-12-18: Terminal, second slice (#453). The prompt editor runs on
  the input thread: it sends the draft after each edit, and submit,
  interrupt (Esc) and leave (Ctrl+C on an empty prompt) as lossless
  events, so typing never waits on the loop. Below the transcript's live
  rows: a rule, the prompt (wrapped by cell, at most six rows, scrolled to
  the cursor), a rule and two footer lines (where the session is; what it
  is doing and the keys), each cut to the width so no row wraps. More than
  five active agents fold into four rows and a count. `Ctrl+O` opens a
  pager on the alternate screen with every row of every block, each
  agent's included, so nothing the live region folds is lost; a stream
  repaints it at most four times a second. A streaming answer keeps its
  rows with their byte offsets and wraps only from the row its last word
  starts on (greedy wrapping makes a row start a fresh state; a property
  test checks the result equals a whole layout at every width), and a
  frame copies only the rows of open blocks that can reach the screen.
  Measured, release build, same host at load 19 to 26: headless, the
  growing-answer load wraps 98 to 157 KB over 30 s (the whole-layout cost
  would grow with the square of the answer) with frame build p99 2 to 3 µs;
  through tmux (`tests/inline.py`, which includes the PTY, tmux's emulator
  and `capture-pane`, so an upper bound): key to painted cell p50 4.4 to
  4.8 ms, p95 7.1 to 8.7 ms, p99 8.2 to 10.9 ms over 150 keys at 60 and
  120 columns under the tool flood and under a growing answer, no key
  lost; launch to first prompt p95 14.7 to 33.4 ms. All within budget.
  Not measured yet: idle key to paint, memory held, `Engine::step` under
  a real provider.
- 2026-12-18: Terminal restyle, to match writfold.dev's harness screens.
  A row now carries tones per part and a background fill, so the
  renderer paints what the mocks show: the operator's message on a band,
  coloured call bullets (amber running, green done, red failed) with the
  tool's name bold, faint `⎿` gutters, an edit's replacement as whole red
  and green rows, `◆` host blocks for context a site injected (a new
  `View::Injected`, emitted beside the note the model gets, so the
  operator sees what the model was given), and a boxed status line
  (`╭─` model and place with a context meter when `ctx N%` is known, `╰─`
  what the session is doing and the keys). Agent rows sit below the status
  box, as in Claude Code (owner, 18 December), and show only while a child
  agent works; each says what the agent is doing and, once its model
  reports them (`View::Usage`), the tokens it has used. The palette is
  built once from the environment: 24-bit colour, else the nearest
  xterm-256 colour, else the 16 named colours, none under `NO_COLOR`;
  plain and bold text keep the terminal's own foreground; a terminal
  without UTF-8 (or `WRITFOLD_ASCII=1`) gets one-cell ASCII glyphs.
  Measured, release build, load 1.6: frame build p99 6 to 7 µs, at most
  1336 bytes a frame (923 before: the 24-bit colour sequences), 51 stream
  frames a second; through tmux, key to painted cell p95 4.8 to 5.2 ms,
  p99 5.7 to 6.1 ms, launch p95 9.1 to 10.5 ms, no key lost.
- 2026-12-19: Children at scale (#532). `writfold-agent --load-test 1
  --children 64` runs the engine alone with a root of 8 children of 7, every
  one streaming (no Core policy, no model: the engine's own cost, a floor).
  Release build: `subagent-start` to the child's first model request p50
  0 to 1 µs, p99 4 to 7 µs (budget 200 µs); `Engine::step` with 64 children
  p99 90 to 100 ns (budget 200 µs); about 10 KiB resident per idle child
  (budget 64 KiB); 200 reads of a clean file cost 5.9 ms of Git work, down
  from 604 ms. `tick` still scans the agents, and no ordered deadline index
  was added: the scan does not show at 64. Provider requests of agents ready
  together run on a pool of 8, claimed in the order given, so a fleet is a
  queue and not a thread each. Children of one profile hold one copy of the
  profile's start rows, so their request prefixes are the same bytes. The
  64-child budgets are not gated in CI yet; neither are the stop-key to
  every-descendant-gone and the Core-judged `subagent-start` budgets.
- 2026-12-19: The `run` tree walk (#532). `inventory::take` is bounded by
  `LIMIT` (200,000 entries): past it the walk stops and the inventory says it
  is not complete, so a change is then of unknown cause and nothing is
  skipped silently (`a_walk_past_its_limit_stops_and_says_it_is_not_complete`).
  Measured on a work tree with a built `target/` (12,461 entries, debug build,
  load 8 to 9): one walk median 64 ms (min 55, max 78), so about 5 µs an entry;
  a writer walks twice (about 130 ms there), a read-only command reuses the
  last inventory and walks once, its before costing 2.5 µs. At the limit a
  walk would take about a second in this build. No lower limit was set: a
  tree that large is rare, and its commands then end with unknown changes,
  which the receipt says.
- 2026-12-19: Budgets gated (#532). `writfold-agent --load-test N --children
  64` now exits 1 and names the budget when, in a release build, the
  engine-only numbers pass `subagent-start` to first request p99 200 µs,
  `Engine::step` p99 200 µs, or 64 KiB a child (the run printed 1/4/6 µs,
  101/171/291 ns and about 11 KiB). Two budgets that needed more than the
  engine have tests that bind in a release build and print in a debug one:
  the stop key to the command and all its descendants gone, p95 100 ms
  (measured p50 8.6 ms, p95 9.2 ms over 20 stops), and `subagent-start` with
  Core's policy judging a declared profile (`agent prepare` in process), p95
  20 ms (measured p50 15.6 ms, p95 18.6 ms at load 8: a thin margin, and
  that cost is mostly Core's own work, not the harness's). The 16-child key
  to painted cell is the terminal load test's.
- **22 December 2026: the full screen is the default** (#873, the owner's
  decision after using v0.6.0-dev.83). `Full` holds the transcript's rows,
  the window over them and the selection, and is tested without a terminal;
  `Page` writes the rows that changed. A selection is kept in transcript
  rows, so it stays on its text while more arrives. A resize lays the
  transcript out again. `[screen] mode = "inline"` keeps the first design,
  and the pager is the same in both.
