# How the harness will ask: one box, an approval for one exact call, and an auto mode that never answers for you

*18 December 2026*

The owner decided that a command may run outside the sandbox, with the
operator's permission, and that the agent needs a way to put a decision to
the operator. The design is one
[RFC](../rfcs/2026-12-18-operator-decisions.md) and ten issues (#543 to
#552), each naming what is proved before anything is wired.

## What runs today

- `run` is contained by bubblewrap and refuses where it cannot be. It
  never runs a command in the open.
- A call refused twice for the same owed step becomes a question to the
  operator; a rule's own deny never does. Both are proved. The question is
  a line of text today, not yet a box that takes an answer.

Nothing else in this note is built.

## What was decided

- **One queue, one box.** A question from the agent and a request for
  permission are shown one at a time, in the order they were raised. The
  box in front never changes under a key, and an answer counts only for
  the box it was pressed on.
- **The `ask` tool.** Two to four options with a line each, one choice or
  several, or a typed answer. The answer is the call's result, recorded as
  the operator's.
- **Ask for the least.** A command asks for the network, for one named
  folder, or, last, to run outside the sandbox. The box shows the exact
  command, the folder, the agent's reason and what that step adds.
- **An approval is for one exact call**, once. For a plain command it may
  instead cover a stated prefix for the session. It is never saved to a
  file and is gone when a session is resumed.
- **Auto mode is the default** and means: what the agent holds proceeds
  without a box, and nothing else does. No mode, no repetition and no
  answer turns a rule's deny into anything but a deny.
- **A project file can only narrow.** Cloning a repository grants it
  nothing; only the operator widens.
- **Toolchains are declared, not asked for.** `~/.cargo` and the like are
  read-only tool roots in `.writfold/harness.toml`, accepted once. Other
  sandboxed harnesses take such roots from configuration too; none asks
  per command.
- **Children** can ask only where their spawn allowed it, and their boxes
  carry their address.
- **Answers are journal events.** A replay asks nothing.

## What is planned

All of it: [Harness 2](https://github.com/writfold-dev/writfold/milestone/83)
holds the kernel, the model, the queue, `run`'s reach and tool roots (#544
to #548); [Harness 3](https://github.com/writfold-dev/writfold/milestone/85)
the `ask` tool, the modes and the box (#549 to #551);
[Harness 4](https://github.com/writfold-dev/writfold/milestone/84) children
asking (#552). The mocks are on
[the decisions page](https://writfold.dev/decisions.html).
