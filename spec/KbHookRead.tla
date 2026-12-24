----------------------------- MODULE KbHookRead -----------------------------
EXTENDS Integers

(***************************************************************************
What a hook of the guard decides from, on a KB that other processes keep
editing and an index they keep refreshing (#1272; crates/writfold-kb/src/
index/rounds.rs and src/session.rs, `Session::for_decision`).

A command that finds the index behind the KB says so. A rule of the guard
cannot, and on a busy KB the index is never at the hook's latest look:
another process holds the write lock, and by the time that one commits the
KB has moved on. So the hook decides from the KB as it was at a moment
after the call began, and this model says when a stored index is that.

KB. One value out of `States`; an editor gives it any other value
(MaxEdits times), so an edit and a revert, X to Y to X, is in every run.
A snapshot shows the value; the pin is the snapshot.

Refreshers (two). Each observes the KB, takes the write lock of the index
file, observes again and, only when the KB is as first observed, commits
that pin and lets go of the lock (spec/KbWrite.tla, RecheckPin). The
second look and the commit are two steps: a commit waits for readers to
leave, so it can come long after the look.

Builder. Observes the KB, and later puts a whole new file in place at the
pin it observed (spec/KbRepair.tla), without the write lock of the file it
replaces. A refresher that held that lock commits into the old file, which
nobody reads any more.

Hook. Begins at some moment. Then, round after round: it looks at the KB,
and reads the pin and the file of the index in place. It takes the index
when
  - the pin is one of its own looks (OwnLook), or
  - the pin has changed `Need` times in the same file since the hook
    first read that file (a new file starts the count again: FileReset).
It then begins one read transaction, reads the pin in it, and goes round
again if that is not the pin it took (PinInTxn). It reads two facts in the
transaction, during which no refresher commits (ReadTxn).

Why two changes: the second of two writers took the lock after the first
one's commit, which came after the hook's first read; its second look is
under that lock, so the KB was at its pin after the hook began. The first
writer may have looked before the hook began.

Ghost: `since`, every value the KB has had since the hook began.

Mutants (constants, each off in exactly one configuration): Need = 1 (one
change is enough), FileReset (a replaced file starts the count again),
PinInTxn (the pin is read again in the transaction), ReadTxn (the facts
are read in one transaction).

Trusted premises: the write lock of a file is exclusive among refreshers;
a refresh commits only the pin it observed twice, the second time under
that lock; SQLite's read transaction keeps commits out. Not modelled: the
hook's own refresh (its pin is one of the hook's looks), a crash (a dead
writer commits nothing), and the Git reads a rule makes beside the index
(they are looks of the same hook, at moments of their own).
***************************************************************************)
CONSTANTS States, MaxEdits, MaxBuilds, Need, OwnLook, FileReset, PinInTxn, ReadTxn

VARIABLES
  kb, edits,
  since,                    \* ghost: the KB's values since the hook began
  ix,                       \* the index in place: [file, pin]
  lock,                     \* who holds the write lock of that file; 0: nobody
  rpc, robs, rfile,         \* the refreshers
  bpc, bobs, builds,        \* the builder
  hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn

vars == <<kb, edits, since, ix, lock, rpc, robs, rfile, bpc, bobs, builds,
          hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn>>

R == {1, 2}
world == <<kb, edits, since>>
refreshers == <<rpc, robs, rfile>>
builder == <<bpc, bobs, builds>>
hook == <<hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn>>

Init ==
  /\ kb = 0 /\ edits = 0 /\ since = {}
  /\ ix = [file |-> 0, pin |-> 0] /\ lock = 0
  /\ rpc = [r \in R |-> "idle"] /\ robs = [r \in R |-> 0] /\ rfile = [r \in R |-> 0]
  /\ bpc = "idle" /\ bobs = 0 /\ builds = 0
  /\ hpc = "off" /\ hlooks = {} /\ hfile = -1 /\ hlast = -1 /\ hchanges = 0
  /\ hcand = -1 /\ hacc = -1 /\ hview = -1 /\ hfacts = {} /\ hn = 0

Edit ==
  /\ edits < MaxEdits
  /\ \E s \in States \ {kb} :
       /\ kb' = s
       /\ since' = IF hpc = "off" THEN since ELSE since \cup {s}
  /\ edits' = edits + 1
  /\ UNCHANGED <<ix, lock, refreshers, builder, hook>>

RObserve(r) ==
  /\ rpc[r] = "idle"
  /\ robs' = [robs EXCEPT ![r] = kb] /\ rpc' = [rpc EXCEPT ![r] = "seen"]
  /\ UNCHANGED <<world, ix, lock, rfile, builder, hook>>

RLock(r) ==
  /\ rpc[r] = "seen" /\ lock = 0
  /\ lock' = r /\ rfile' = [rfile EXCEPT ![r] = ix.file]
  /\ rpc' = [rpc EXCEPT ![r] = "locked"]
  /\ UNCHANGED <<world, ix, robs, builder, hook>>

\* The second look, under the lock. A KB that moved ends the refresh.
RRecheck(r) ==
  /\ rpc[r] = "locked"
  /\ IF kb = robs[r]
       THEN rpc' = [rpc EXCEPT ![r] = "checked"] /\ lock' = lock
       ELSE rpc' = [rpc EXCEPT ![r] = "idle"] /\ lock' = IF lock = r THEN 0 ELSE lock
  /\ UNCHANGED <<world, ix, robs, rfile, builder, hook>>

\* The commit, which waits while the hook holds its read transaction. A
\* refresher whose file was replaced commits into a file nobody reads.
RCommit(r) ==
  /\ rpc[r] = "checked"
  /\ ReadTxn => hpc /= "facts"
  /\ ix' = IF rfile[r] = ix.file THEN [ix EXCEPT !.pin = robs[r]] ELSE ix
  /\ lock' = IF lock = r THEN 0 ELSE lock
  /\ rpc' = [rpc EXCEPT ![r] = "idle"]
  /\ UNCHANGED <<world, robs, rfile, builder, hook>>

BObserve ==
  /\ bpc = "idle" /\ builds < MaxBuilds
  /\ bobs' = kb /\ bpc' = "built"
  /\ UNCHANGED <<world, ix, lock, refreshers, builds, hook>>

BSwap ==
  /\ bpc = "built"
  /\ ix' = [file |-> ix.file + 1, pin |-> bobs] /\ lock' = 0
  /\ builds' = builds + 1 /\ bpc' = "idle"
  /\ UNCHANGED <<world, refreshers, bobs, hook>>

HBegin ==
  /\ hpc = "off"
  /\ hpc' = "look" /\ since' = {kb}
  /\ UNCHANGED <<kb, edits, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn>>

HLook ==
  /\ hpc = "look"
  /\ hlooks' = hlooks \cup {kb} /\ hpc' = "read"
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn>>

HRead ==
  /\ hpc = "read"
  /\ LET moved == IF ix.pin /= hlast THEN hchanges + 1 ELSE hchanges
         count == IF hfile = -1 THEN 0
                  ELSE IF ix.file /= hfile /\ FileReset THEN 0
                  ELSE IF moved > Need THEN Need ELSE moved
         take == (OwnLook /\ ix.pin \in hlooks) \/ count >= Need
     IN /\ hfile' = ix.file /\ hlast' = ix.pin /\ hchanges' = count
        /\ hcand' = IF take THEN ix.pin ELSE hcand
        /\ hpc' = IF take THEN "txn" ELSE "look"
  /\ UNCHANGED <<world, ix, lock, refreshers, builder, hlooks, hacc, hview, hfacts, hn>>

\* The read transaction begins, and the pin is read in it.
HTxn ==
  /\ hpc = "txn"
  /\ IF PinInTxn /\ ix.pin /= hcand
       THEN hpc' = "look" /\ UNCHANGED <<hacc, hview>>
       ELSE hpc' = "facts" /\ hacc' = hcand /\ hview' = ix.pin
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hfacts, hn>>

\* A fact: of the transaction's state, or without one of the index as it
\* is at that read.
HFact ==
  /\ hpc = "facts" /\ hn < 2
  /\ hfacts' = hfacts \cup {IF ReadTxn THEN hview ELSE ix.pin}
  /\ hn' = hn + 1
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview>>

HDone ==
  /\ hpc = "facts" /\ hn = 2
  /\ hpc' = "done"
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn>>

Next ==
  \/ Edit
  \/ \E r \in R : RObserve(r) \/ RLock(r) \/ RRecheck(r) \/ RCommit(r)
  \/ BObserve \/ BSwap
  \/ HBegin \/ HLook \/ HRead \/ HTxn \/ HFact \/ HDone

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
TypeOK ==
  /\ kb \in States /\ since \subseteq States /\ hlooks \subseteq States
  /\ ix.pin \in States /\ lock \in R \cup {0}
  /\ hacc \in States \cup {-1} /\ hfacts \subseteq States

\* The pin the hook decides from was the KB's value at some moment after
\* the hook began.
AfterBegin == hacc /= -1 => hacc \in since

\* Every fact of the decision is of that one pin.
OneState == hfacts \subseteq {hacc}

Safety == TypeOK /\ AfterBegin /\ OneState
=============================================================================
