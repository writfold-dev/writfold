# Grow the knowledge base

Record or propose what this run uncovered so the next session starts from
more than this one did.

- Cite every finding to a source you read in this run (`writfold kb cite make`
  or `<repo>@<commit>:<path>:<a-b>`).
- Model-authored findings stay claims (`author: model`) until verified by a
  mechanical gate receipt or settled by an operator; they never satisfy a
  flow's `record.settled:<id>` requirement on their own, and go stale as soon
  as the cited bytes move.
- Never invent a record when nothing new was found: write a checkpoint line
  starting `no findings:` with the reason.
