------------------------------- MODULE KbSync -------------------------------
EXTENDS Naturals, TLC

(***************************************************************************
The push that a KB makes by itself (RFC 2026-12-26 many-writers-one-kb,
section 4). Model evidence about the design, written before the code:
nothing in the crates is cited yet.

One clone and its remote. Whether a sync is owed is not a file of
Writfold's: it is what Git already holds, the branch's tip against the
tip this clone last saw the remote take (the ref Git keeps for the
remote's branch, or one of Writfold's own where the push goes to another
address). Owed means that the tip has a commit which that state lacks;
on this model's one line of commits that is `head /= known`. No
mark can be lost, cleared too early or written too late, because there is
none. Two earlier forms of this model had a mark, first a flag and then a
count; each lost a commit when a writer or a child died at the wrong
moment, and they are the mutant MarkFlag.

A write verb
  commit  moves the branch (KbCommit)
  start   takes the sync lock if it is free and leaves a child behind;
          if the lock is held it does nothing more
and returns. No write waits for a push. The child, holding the lock:
  tip     reads the branch's tip
  push    fetches, merges and pushes that tip, each under a hard bound.
          If the remote did not take it (unreachable, refused, a
          connection that hung and was ended), the failure is written
          where every later verb, the status line and the hooks read it
  record  Git moves the remote-tracking ref
  look    if the tip is not the one it pushed, it goes round
  release the lock, and then looks once more: a writer that found the
          lock held a moment ago has committed and gone

A writer and a child may each die between any two steps (the lock is the
kernel's and goes with the child).

At rest (no writer between its steps, no child):
  - the remote has every commit, or a sync is owed, which every verb's
    last line, the status line and the hooks show and which makes the
    next verb or hook start a child (OwedOrPushed);
  - and if nothing failed and nobody died since the last good push, the
    remote has every commit: no wake-up is lost (QuietMeansPushed).
How long a child waits before it pushes is time, and is not modelled; nor
is the bound that ends a connection.

Mutants (one deviation each; see the .cfg files):
  MarkFlag       a sync is owed by a flag that the writer sets after its
                 commit and the child takes away before it pushes
  MarkCount      a sync is owed by a count that the writer raises before
                 its commit; the child reads it, then the tip, and after
                 a good push writes down the count it read. A writer
                 that has marked and not yet committed is answered for
                 a commit the child never saw
  NoLookAgain    the child does not look after it released the lock
  SkipInWindow   a write shortly after a push starts no child: "at most
                 one push a minute" as a debounce
  SilentFailure  a push that failed tells nobody
***************************************************************************)
CONSTANTS MaxWrites, MaxFlips, MaxCrashes, Mutant

VARIABLES
  head,     \* commits on the branch
  pushed,   \* commits the remote has
  known,    \* commits this clone saw the remote take
  flag,     \* MarkFlag only: a sync is owed
  mark, answered, token,  \* MarkCount only
  hurt,     \* a push failed or somebody died, and no push succeeded since
  said,     \* a failed push is written where a person reads it
  failing,
  lock, cpc, wpc, snap, up, flips, recent, crashes

vars == <<head, pushed, known, flag, mark, answered, token, hurt, said, failing, lock, cpc, wpc, snap, up, flips, recent, crashes>>

Flagged == Mutant = "MarkFlag"
Counted == Mutant = "MarkCount"
Owed == IF Flagged THEN flag ELSE IF Counted THEN mark /= answered ELSE head /= known

Init ==
  /\ head = 0 /\ pushed = 0 /\ known = 0 /\ flag = FALSE /\ hurt = FALSE
  /\ mark = 0 /\ answered = 0 /\ token = 0
  /\ said = FALSE /\ failing = FALSE /\ lock = FALSE /\ cpc = "idle" /\ wpc = "idle"
  /\ snap = 0 /\ up = TRUE /\ flips = 0 /\ recent = FALSE /\ crashes = 0

\* MarkCount only: the count is raised before the commit.
MarkFirst ==
  /\ Counted /\ wpc = "idle" /\ head < MaxWrites
  /\ mark' = mark + 1 /\ wpc' = "commit"
  /\ UNCHANGED <<head, pushed, known, flag, answered, token, hurt, said, failing, lock, cpc, snap, up, flips, recent, crashes>>

Commit ==
  /\ wpc = (IF Counted THEN "commit" ELSE "idle") /\ head < MaxWrites
  /\ head' = head + 1 /\ wpc' = "start"
  /\ UNCHANGED <<pushed, known, flag, mark, answered, token, hurt, said, failing, lock, cpc, snap, up, flips, recent, crashes>>

Start ==
  /\ wpc = "start"
  /\ wpc' = "idle"
  /\ flag' = IF Flagged THEN TRUE ELSE flag
  /\ IF ~lock /\ ~(Mutant = "SkipInWindow" /\ recent)
       THEN lock' = TRUE /\ cpc' = (IF Counted THEN "token" ELSE "tip")
       ELSE UNCHANGED <<lock, cpc>>
  /\ UNCHANGED <<head, pushed, known, mark, answered, token, hurt, said, failing, snap, up, flips, recent, crashes>>

\* MarkCount only: the child reads the count before the tip.
Token ==
  /\ cpc = "token"
  /\ token' = mark /\ cpc' = "tip"
  /\ UNCHANGED <<head, pushed, known, flag, mark, answered, hurt, said, failing, lock, wpc, snap, up, flips, recent, crashes>>

Tip ==
  /\ cpc = "tip"
  /\ snap' = head /\ cpc' = "push"
  /\ flag' = IF Flagged THEN FALSE ELSE flag
  /\ UNCHANGED <<head, pushed, known, mark, answered, token, hurt, said, failing, lock, wpc, up, flips, recent, crashes>>

Push ==
  /\ cpc = "push"
  /\ IF up
       THEN /\ pushed' = snap /\ failing' = FALSE /\ said' = FALSE /\ recent' = TRUE
            /\ hurt' = FALSE /\ cpc' = "record"
            /\ answered' = IF Counted THEN token ELSE answered
            /\ UNCHANGED flag
       ELSE /\ failing' = TRUE /\ said' = (Mutant /= "SilentFailure") /\ hurt' = TRUE
            /\ flag' = IF Flagged THEN TRUE ELSE flag
            /\ cpc' = "failed"
            /\ UNCHANGED <<pushed, recent, answered>>
  /\ UNCHANGED <<head, known, mark, token, lock, wpc, snap, up, flips, crashes>>

Record ==
  /\ cpc = "record"
  /\ known' = snap /\ cpc' = "look"
  /\ UNCHANGED <<head, pushed, flag, mark, answered, token, hurt, said, failing, lock, wpc, snap, up, flips, recent, crashes>>

Look ==
  /\ cpc = "look"
  /\ cpc' = IF Owed THEN (IF Counted THEN "token" ELSE "tip") ELSE "release"
  /\ UNCHANGED <<head, pushed, known, flag, mark, answered, token, hurt, said, failing, lock, wpc, snap, up, flips, recent, crashes>>

Release ==
  /\ cpc \in {"release", "failed"}
  /\ lock' = FALSE
  /\ cpc' = IF cpc = "failed" \/ Mutant = "NoLookAgain" THEN "idle" ELSE "after"
  /\ UNCHANGED <<head, pushed, known, flag, mark, answered, token, hurt, said, failing, wpc, snap, up, flips, recent, crashes>>

\* Once more, after the lock is free.
After ==
  /\ cpc = "after"
  /\ IF Owed /\ ~lock
       THEN lock' = TRUE /\ cpc' = (IF Counted THEN "token" ELSE "tip")
       ELSE cpc' = "idle" /\ UNCHANGED lock
  /\ UNCHANGED <<head, pushed, known, flag, mark, answered, token, hurt, said, failing, wpc, snap, up, flips, recent, crashes>>

\* A child, or a writer, dies between two steps.
ChildDies ==
  /\ cpc /= "idle" /\ crashes < MaxCrashes
  /\ cpc' = "idle" /\ lock' = FALSE /\ crashes' = crashes + 1 /\ hurt' = TRUE
  /\ UNCHANGED <<head, pushed, known, flag, mark, answered, token, said, failing, wpc, snap, up, flips, recent>>
WriterDies ==
  /\ wpc /= "idle" /\ crashes < MaxCrashes
  /\ wpc' = "idle" /\ crashes' = crashes + 1 /\ hurt' = TRUE
  /\ UNCHANGED <<head, pushed, known, flag, mark, answered, token, said, failing, lock, cpc, snap, up, flips, recent>>

\* The remote comes and goes; the window after a push ends.
Flip == flips < MaxFlips /\ up' = ~up /\ flips' = flips + 1
        /\ UNCHANGED <<head, pushed, known, flag, mark, answered, token, hurt, said, failing, lock, cpc, wpc, snap, recent, crashes>>
WindowEnds == recent /\ recent' = FALSE
              /\ UNCHANGED <<head, pushed, known, flag, mark, answered, token, hurt, said, failing, lock, cpc, wpc, snap, up, flips, crashes>>

Next == MarkFirst \/ Commit \/ Start \/ Token \/ Tip \/ Push \/ Record \/ Look \/ Release \/ After
        \/ ChildDies \/ WriterDies \/ Flip \/ WindowEnds

Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ head \in 0..MaxWrites /\ pushed \in 0..MaxWrites /\ known \in 0..MaxWrites /\ snap \in 0..MaxWrites
  /\ cpc \in {"idle", "token", "tip", "push", "record", "look", "release", "failed", "after"}
  /\ wpc \in {"idle", "commit", "start"} /\ flips \in 0..MaxFlips /\ crashes \in 0..MaxCrashes

AtRest == cpc = "idle" /\ wpc = "idle"

\* At rest the remote has every commit, or a sync is owed, whoever died.
OwedOrPushed == AtRest => (pushed = head \/ Owed)

\* At rest, when nothing failed and nobody died since the last good push,
\* the remote has every commit: no wake-up is lost.
QuietMeansPushed == (AtRest /\ ~hurt) => pushed = head

\* A failure that nothing has made good is written where a person reads it.
FailureSaid == failing => said

\* The clone never believes more than the remote has, the remote never
\* holds what the clone does not, and never goes back.
KnownIsPushed == known <= pushed /\ pushed <= head
OnlyForward == [][pushed' >= pushed]_vars

\* The lock is held exactly while a child works.
LockIsChild == lock = (cpc \in {"token", "tip", "push", "record", "look", "release", "failed"})

Safety == OwedOrPushed /\ QuietMeansPushed /\ FailureSaid /\ KnownIsPushed /\ LockIsChild

\* Probe: at rest with commits the remote does not have (the remote was
\* down, or somebody died); a sync is owed. Expected: a counterexample.
AlwaysPushedAtRest == AtRest => pushed = head
=============================================================================
