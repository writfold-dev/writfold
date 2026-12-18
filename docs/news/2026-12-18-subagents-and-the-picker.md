# Subagents you can pick, and a join that does not depend on who finished first

*18 December 2026*

The harness's subagents were reviewed end to end, with its tools. The
result is one [RFC](../rfcs/2026-12-18-subagents-and-tools.md), six small
fixes on `main`, and fourteen issues that each name what is proved before
anything is wired.

## What runs today

- A scripted parent spawns one child in the same engine; the child's calls
  pass the same sites; its report returns as the result of the spawn.
- Interrupting an agent now ends its children at every depth. Their running
  calls are marked uncertain and a late result is never released (#522).
- `read` refuses a range that is not one, or that starts past the end of
  the file, and says which lines the file has. It no longer pins an ignored
  file to a commit that does not hold it.
- `edit` never writes `.git`, `.writfold/` or the KB, directly or through a
  link. The decision is a proved kernel's, asked before the write.
- `kb find "timeout default"` is one query.

No model provider is wired yet, so all of this runs under a script.

## What was decided

- **A child lives inside its parent's spawn call.** No child outlives the
  turn that asked for it, and the run's obligations are still judged in one
  place.
- **Several children are several calls in one model step**, and their
  results reach the parent in the order it wrote the calls, not the order
  they finished. The parent's next request is the same bytes either way.
- **A child inherits obligations and not witnesses.** Gates and plan steps
  stay owed whoever works. What the parent read does not count for a child
  whose model never saw it.
- **One writer per work tree.** A second editing child gets its own Git
  worktree, and the parent takes its work through a judged call that
  refuses a moved base.
- **The report is the child's final message**, with a line the host writes
  about what the child did, and a transcript the parent can read.
- **The agent picker.** Agent rows sit under the status line. Each says
  what the agent is doing, its tokens when the provider reported them, and
  whether mail is waiting for it. Arrow keys move into the list, Enter
  opens a child's transcript, Esc goes back, `x` stops it, `m` mails it,
  and a click does what Enter does. Opening a child changes nothing any
  agent sees; that is a tested property of the design, not a habit.

## What is planned

All of the decisions above except the first are planned, not built:
[Harness 4](https://github.com/writfold-dev/writfold/milestone/84) holds
the work (#478, #523 to #532), and the tool gaps (`search`, a bounded
`read`, creating a file with `edit`, a better `run`) are in
[Harness 2](https://github.com/writfold-dev/writfold/milestone/83) (#533 to
#536). The picker's mocks are on
[the harness screens page](https://writfold.dev/harness.html#picker).
