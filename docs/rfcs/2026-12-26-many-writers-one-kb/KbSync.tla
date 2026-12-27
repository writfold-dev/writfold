------------------------------- MODULE KbSync -------------------------------
EXTENDS Naturals, TLC

(***************************************************************************
The push that a KB makes by itself (RFC 2026-12-26 many-writers-one-kb,
section 4). Model evidence about the design, written before the code:
nothing in the crates is cited yet.

One clone and its remote. A write verb commits (KbCommit) and then
  mark   notes that a sync is owed (a file under the Git directory)
  start  takes the sync lock if it is free and leaves a child behind;
         if the lock is held it does nothing more
and returns. No write waits for a push. The child, holding the lock:
  clear  takes the mark away
  read   reads the branch's tip
  push   fetches, merges and pushes that tip, each under a hard bound.
         If the remote took it: look. If not (unreachable, refused, the
         bound ended a connection that hung): the mark is set again, the
         failure is written where every later verb, the status line and
         the hooks read it, and the child lets go
  look   if a sync is owed again, or the tip is not the one it pushed,
         it goes round again
  release the lock, and then looks once more: a writer that found the
         lock held a moment ago has marked and gone

At rest (no writer between its two steps, no child) one of two things is
true: the remote has every commit, or a sync is owed and the person has
been told. That is what this model checks. How long a child waits before
it pushes (it stays to the end of a short window after the last write, so
that the last write before a pause is pushed without a further trigger)
is time, and is not modelled; nor is the bound that ends a connection.

Mutants (one deviation each; see the .cfg files):
  NoLookAgain    the child does not look after it released the lock
  HeldNoMark     a write that finds the lock held marks nothing
  SkipInWindow   a write shortly after a push neither marks nor starts a
                 child: "at most one push a minute" as a debounce
  NoLookAtTip    the mark is cleared when the push is done, not before
                 the tip is read, and the child looks at the mark alone
  SilentFailure  a push that failed tells nobody
  FailureForgets a push that failed leaves no mark
***************************************************************************)
CONSTANTS MaxWrites, MaxFlips, Mutant

VARIABLES head, pushed, owed, said, lock, cpc, wpc, snap, up, flips, recent

vars == <<head, pushed, owed, said, lock, cpc, wpc, snap, up, flips, recent>>

Init ==
  /\ head = 0 /\ pushed = 0 /\ owed = FALSE /\ said = FALSE /\ lock = FALSE
  /\ cpc = "idle" /\ wpc = "idle" /\ snap = 0 /\ up = TRUE /\ flips = 0 /\ recent = FALSE

\* The commit of a write, and the mark.
Mark ==
  /\ wpc = "idle" /\ head < MaxWrites
  /\ head' = head + 1
  /\ owed' = IF Mutant = "HeldNoMark" /\ lock THEN owed
             ELSE IF Mutant = "SkipInWindow" /\ recent THEN owed
             ELSE TRUE
  /\ wpc' = "marked"
  /\ UNCHANGED <<pushed, said, lock, cpc, snap, up, flips, recent>>

\* The child is left behind if the lock is free.
Start ==
  /\ wpc = "marked"
  /\ wpc' = "idle"
  /\ IF ~lock /\ ~(Mutant = "SkipInWindow" /\ recent)
       THEN lock' = TRUE /\ cpc' = "clear"
       ELSE UNCHANGED <<lock, cpc>>
  /\ UNCHANGED <<head, pushed, owed, said, snap, up, flips, recent>>

Clear ==
  /\ cpc = "clear"
  /\ owed' = IF Mutant = "NoLookAtTip" THEN owed ELSE FALSE
  /\ cpc' = "read"
  /\ UNCHANGED <<head, pushed, said, lock, wpc, snap, up, flips, recent>>

Read ==
  /\ cpc = "read"
  /\ snap' = head
  /\ cpc' = "push"
  /\ UNCHANGED <<head, pushed, owed, said, lock, wpc, up, flips, recent>>

Push ==
  /\ cpc = "push"
  /\ IF up
       THEN /\ pushed' = snap /\ said' = FALSE /\ recent' = TRUE /\ cpc' = "look"
            /\ owed' = IF Mutant = "NoLookAtTip" THEN FALSE ELSE owed
       ELSE /\ owed' = (Mutant /= "FailureForgets")
            /\ said' = (Mutant /= "SilentFailure")
            /\ cpc' = "failed"
            /\ UNCHANGED <<pushed, recent>>
  /\ UNCHANGED <<head, lock, wpc, snap, up, flips>>

Look ==
  /\ cpc = "look"
  /\ cpc' = IF owed \/ (Mutant /= "NoLookAtTip" /\ head /= pushed) THEN "clear" ELSE "release"
  /\ UNCHANGED <<head, pushed, owed, said, lock, wpc, snap, up, flips, recent>>

Release ==
  /\ cpc \in {"release", "failed"}
  /\ lock' = FALSE
  /\ cpc' = IF cpc = "failed" \/ Mutant = "NoLookAgain" THEN "idle" ELSE "after"
  /\ UNCHANGED <<head, pushed, owed, said, wpc, snap, up, flips, recent>>

\* Once more, after the lock is free.
After ==
  /\ cpc = "after"
  /\ IF owed /\ ~lock
       THEN lock' = TRUE /\ cpc' = "clear"
       ELSE cpc' = "idle" /\ UNCHANGED lock
  /\ UNCHANGED <<head, pushed, owed, said, wpc, snap, up, flips, recent>>

\* The remote comes and goes; the window after a push ends.
Flip == flips < MaxFlips /\ up' = ~up /\ flips' = flips + 1
        /\ UNCHANGED <<head, pushed, owed, said, lock, cpc, wpc, snap, recent>>
WindowEnds == recent /\ recent' = FALSE
              /\ UNCHANGED <<head, pushed, owed, said, lock, cpc, wpc, snap, up, flips>>

Next == Mark \/ Start \/ Clear \/ Read \/ Push \/ Look \/ Release \/ After \/ Flip \/ WindowEnds

Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ head \in 0..MaxWrites /\ pushed \in 0..MaxWrites /\ snap \in 0..MaxWrites
  /\ cpc \in {"idle", "clear", "read", "push", "look", "release", "failed", "after"}
  /\ wpc \in {"idle", "marked"} /\ flips \in 0..MaxFlips

AtRest == cpc = "idle" /\ wpc = "idle"

\* At rest the remote has every commit, or a sync is owed and has been
\* said to be: no wake-up is lost and no failure is silent.
OwedOrPushed == AtRest => (pushed = head \/ (owed /\ said))

\* The remote never holds what the clone does not, and never goes back.
PushedIsOurs == pushed <= head
OnlyForward == [][pushed' >= pushed]_vars

\* The lock is held exactly while a child works.
LockIsChild == lock = (cpc \in {"clear", "read", "push", "look", "release", "failed"})

Safety == OwedOrPushed /\ PushedIsOurs /\ LockIsChild

\* Probe: at rest with commits the remote does not have (the remote was
\* down). Expected: a counterexample.
AlwaysPushedAtRest == AtRest => pushed = head
=============================================================================
