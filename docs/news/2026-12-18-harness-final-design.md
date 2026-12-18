# The harness's final design: one look, one set of keys, and what an approval cannot do

*18 December 2026*

The harness had been drawn several ways: by the code, by three RFCs, by
the site's Screens and Decisions pages and by three alternative layouts.
One [RFC](../rfcs/2026-12-18-harness-final-design.md) now decides between
them, and [the Screens page](https://writfold.dev/harness.html) shows the
result as 26 screens of one session, each marked built, partial or
planned.

## What runs today

- The inline terminal: a live region over the terminal's own scrollback,
  the boxed two-line status line, agent rows under it, and the pager.
- The agent list's keys: move, open one agent's transcript, stop a child.
- Refusals in Core's words with a `next:` line, receipt trailers on tool
  results, edits shown as red and green rows.
- A call refused twice for the same owed step becomes a question to the
  operator. A rule's own deny never does. Both are proved.

Nothing else in this note is built.

## What was decided

- **True first, then familiar.** The same events paint the same frame, so
  there is no spinner and no clock, and a key hint shows only while its
  key does something. Inside that, it looks and moves like Claude Code.
- **Results in parts.** A refusal sits under the head of the call it
  refused: the rule, what is owed, the rule's file, one `next:` line. A
  result ends in a receipt line that states its coverage; Ctrl+O shows the
  trailer the model was given.
- **Opening an agent swaps only the transcript.** The prompt, the status
  box and the agent rows stay. The prompt says who it is addressed to.
  `m` mails an agent; `x` then `y` stops one.
- **An owed step may be passed once by the operator; a rule's deny may
  not.** The approval is recorded as the operator's. It meets nothing: the
  step stays owed, and the turn does not end as done until it is met.

## What comes next

Twelve slices, in order, on [#556](https://github.com/writfold-dev/writfold/issues/556).
The first is a set of golden frames, so each later change to the look is
a reviewed diff.
