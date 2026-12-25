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

The hook's view (#1285; src/index/lens.rs; View). When the pin it reads is
not its latest look, the hook can also do without the stored pin being
any moment it knows: it reads the files that differ between that pin and
its look, between two looks that agree, and puts the rows it derives from
them in front of the stored rows of the file it read the pin from. The
rows it then reads are the KB at its look, as long as the file behind
them is at the pin the difference was taken from. So it begins the read
transaction on that file and reads the pin in it again (ViewPinInTxn);
if it is another, it goes round again. The file is the one it opened: a
builder that puts a new file in place leaves it readable, and a refresher
that held its lock still commits into it.

The view also holds rows it made from the stored ones when it was put in
place: the records of project directories no file claims. They are a scan
of the file, so they are made in the transaction, after the pin is read
(PutInTxn); made before it, they can be of a pin the index has since left
and come back to.

Why two changes: the second of two writers took the lock after the first
one's commit, which came after the hook's first read; its second look is
under that lock, so the KB was at its pin after the hook began. The first
writer may have looked before the hook began.

Ghost: `since`, every value the KB has had since the hook began.

Mutants (constants, each off in exactly one configuration): Need = 1 (one
change is enough), FileReset (a replaced file starts the count again),
PinInTxn (the pin is read again in the transaction), ReadTxn (the facts
are read in one transaction); and with the view, ViewPinInTxn (the pin of
the file behind the view is read again in the transaction) PutInTxn
(that scan is made inside that transaction) and Shadow
(the derived rows are in front of the stored ones: without it the hook
reads the stored rows, as a timing prototype of the view did).

Trusted premises: the write lock of a file is exclusive among refreshers;
a refresh commits only the pin it observed twice, the second time under
that lock; SQLite's read transaction keeps commits out; the files a view
is derived from, read between two looks that agree and with the check of
their metadata, are the files of that look (spec/KbRefresh.tla,
HeldIsObserved), and the stored rows without the paths that differ, with
the rows derived from those paths, are the rows of a build (the equality
test crates/writfold-kb/tests/index_view.rs). Not modelled: the
hook's own refresh (its pin is one of the hook's looks), a crash (a dead
writer commits nothing), the Git reads a rule makes beside the index
(they are looks of the same hook, at moments of their own), and a path
the view leaves as stored because the index has its bytes (compared
again in the transaction; a test).
***************************************************************************)
CONSTANTS States, MaxEdits, MaxBuilds, Need, OwnLook, FileReset, PinInTxn, ReadTxn,
          View, ViewPinInTxn, PutInTxn, Shadow

VARIABLES
  kb, edits,
  since,                    \* ghost: the KB's values since the hook began
  ix,                       \* the index in place: [file, pin]
  lock,                     \* who holds the write lock of that file; 0: nobody
  rpc, robs, rfile,         \* the refreshers
  bpc, bobs, builds,        \* the builder
  hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn,
  hnow,                     \* the view: the hook's latest look
  vbase, vfile,             \* the pin the difference is taken from; its file
  vold,                     \* the pin of that file once it is replaced
  vgot,                     \* the KB as read for the view
  vin,                      \* whether the decision is read through the view
  vscan                     \* the pin of the rows a view made too early holds

vars == <<kb, edits, since, ix, lock, rpc, robs, rfile, bpc, bobs, builds,
          hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn,
          hnow, vbase, vfile, vold, vgot, vin, vscan>>

R == {1, 2}
world == <<kb, edits, since>>
refreshers == <<rpc, robs, rfile>>
builder == <<bpc, bobs, builds>>
hook == <<hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn>>
lens == <<hnow, vbase, vfile, vold, vgot, vin, vscan>>

\* What a mix of stored rows of one pin and a difference taken from
\* another shows: no value the KB ever had.
Mixed == -2

\* The pin of the file behind the hook's view.
VPin == IF vfile = ix.file THEN ix.pin ELSE vold

Init ==
  /\ kb = 0 /\ edits = 0 /\ since = {}
  /\ ix = [file |-> 0, pin |-> 0] /\ lock = 0
  /\ rpc = [r \in R |-> "idle"] /\ robs = [r \in R |-> 0] /\ rfile = [r \in R |-> 0]
  /\ bpc = "idle" /\ bobs = 0 /\ builds = 0
  /\ hpc = "off" /\ hlooks = {} /\ hfile = -1 /\ hlast = -1 /\ hchanges = 0
  /\ hcand = -1 /\ hacc = -1 /\ hview = -1 /\ hfacts = {} /\ hn = 0
  /\ hnow = -1 /\ vbase = -1 /\ vfile = -1 /\ vold = -1 /\ vgot = -1 /\ vin = FALSE /\ vscan = -1

Edit ==
  /\ edits < MaxEdits
  /\ \E s \in States \ {kb} :
       /\ kb' = s
       /\ since' = IF hpc = "off" THEN since ELSE since \cup {s}
  /\ edits' = edits + 1
  /\ UNCHANGED <<ix, lock, refreshers, builder, hook, lens>>

RObserve(r) ==
  /\ rpc[r] = "idle"
  /\ robs' = [robs EXCEPT ![r] = kb] /\ rpc' = [rpc EXCEPT ![r] = "seen"]
  /\ UNCHANGED <<world, ix, lock, rfile, builder, hook, lens>>

RLock(r) ==
  /\ rpc[r] = "seen" /\ lock = 0
  /\ lock' = r /\ rfile' = [rfile EXCEPT ![r] = ix.file]
  /\ rpc' = [rpc EXCEPT ![r] = "locked"]
  /\ UNCHANGED <<world, ix, robs, builder, hook, lens>>

\* The second look, under the lock. A KB that moved ends the refresh.
RRecheck(r) ==
  /\ rpc[r] = "locked"
  /\ IF kb = robs[r]
       THEN rpc' = [rpc EXCEPT ![r] = "checked"] /\ lock' = lock
       ELSE rpc' = [rpc EXCEPT ![r] = "idle"] /\ lock' = IF lock = r THEN 0 ELSE lock
  /\ UNCHANGED <<world, ix, robs, rfile, builder, hook, lens>>

\* The commit, which waits while the hook holds its read transaction. A
\* refresher whose file was replaced commits into a file that only a
\* hook with a view of it still reads.
RCommit(r) ==
  /\ rpc[r] = "checked"
  /\ ReadTxn => hpc /= "facts"
  /\ ix' = IF rfile[r] = ix.file THEN [ix EXCEPT !.pin = robs[r]] ELSE ix
  /\ vold' = IF rfile[r] /= ix.file /\ rfile[r] = vfile THEN robs[r] ELSE vold
  /\ lock' = IF lock = r THEN 0 ELSE lock
  /\ rpc' = [rpc EXCEPT ![r] = "idle"]
  /\ UNCHANGED <<world, robs, rfile, builder, hook, hnow, vbase, vfile, vgot, vin, vscan>>

BObserve ==
  /\ bpc = "idle" /\ builds < MaxBuilds
  /\ bobs' = kb /\ bpc' = "built"
  /\ UNCHANGED <<world, ix, lock, refreshers, builds, hook, lens>>

BSwap ==
  /\ bpc = "built"
  /\ ix' = [file |-> ix.file + 1, pin |-> bobs] /\ lock' = 0
  /\ builds' = builds + 1 /\ bpc' = "idle"
  /\ vold' = IF vfile = ix.file THEN ix.pin ELSE vold
  /\ UNCHANGED <<world, refreshers, bobs, hook, hnow, vbase, vfile, vgot, vin, vscan>>

HBegin ==
  /\ hpc = "off"
  /\ hpc' = "look" /\ since' = {kb}
  /\ UNCHANGED <<kb, edits, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn, lens>>

HLook ==
  /\ hpc = "look"
  /\ hlooks' = hlooks \cup {kb} /\ hpc' = "read"
  /\ hnow' = IF View THEN kb ELSE hnow
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn,
                 vbase, vfile, vold, vgot, vin, vscan>>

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
  /\ UNCHANGED <<world, ix, lock, refreshers, builder, hlooks, hacc, hview, hfacts, hn,
                 lens>>

\* The read transaction begins, and the pin is read in it.
HTxn ==
  /\ hpc = "txn"
  /\ IF PinInTxn /\ ix.pin /= hcand
       THEN hpc' = "look" /\ UNCHANGED <<hacc, hview>>
       ELSE hpc' = "facts" /\ hacc' = hcand /\ hview' = ix.pin
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hfacts, hn, lens>>

\* The view. The hook reads the pin the stored rows are at, and the file
\* it reads them from; a pin that is its latest look needs no view.
VBase ==
  /\ View /\ hpc = "read" /\ ix.pin /= hnow
  /\ vbase' = ix.pin /\ vfile' = ix.file /\ vold' = -1 /\ hpc' = "vread"
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn,
                 hnow, vgot, vin, vscan>>

\* It reads the files that differ, and looks again: a KB that is not as
\* at its latest look ends the round.
VRead ==
  /\ hpc = "vread"
  /\ IF kb = hnow
       THEN vgot' = kb /\ hpc' = "vtxn" /\ UNCHANGED <<vbase, vfile, vold>>
       ELSE vgot' = -1 /\ hpc' = "look" /\ vbase' = -1 /\ vfile' = -1 /\ vold' = -1
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn,
                 hnow, vin, vscan>>

\* A view put in place before the transaction scans the file as it is.
VPut ==
  /\ ~PutInTxn /\ hpc = "vtxn" /\ vscan = -1
  /\ vscan' = VPin
  /\ UNCHANGED <<world, ix, lock, refreshers, builder, hook,
                 hnow, vbase, vfile, vold, vgot, vin>>

\* What is read through the view while the file behind it is at `pin`.
Through(pin) == IF ~Shadow THEN pin ELSE IF pin = vbase THEN vgot ELSE Mixed

\* The read transaction begins on the file behind the view, and its pin
\* is read in it.
VTxn ==
  /\ hpc = "vtxn" /\ (PutInTxn \/ vscan /= -1)
  /\ IF ViewPinInTxn /\ VPin /= vbase
       THEN /\ hpc' = "look" /\ vbase' = -1 /\ vfile' = -1 /\ vold' = -1 /\ vgot' = -1
            /\ vscan' = -1
            /\ UNCHANGED <<hacc, hview, vin>>
       ELSE /\ hpc' = "facts" /\ vin' = TRUE
            /\ hacc' = IF Shadow THEN vgot ELSE VPin
            /\ hview' = IF vscan \in {-1, vbase} THEN Through(VPin) ELSE Mixed
            /\ UNCHANGED <<vbase, vfile, vold, vgot, vscan>>
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hfacts, hn, hnow>>

\* A fact: of the transaction's state, or without one of the index as it
\* is at that read.
HFact ==
  /\ hpc = "facts" /\ hn < 2
  /\ hfacts' = hfacts \cup {IF ReadTxn THEN hview ELSE IF vin THEN Through(VPin) ELSE ix.pin}
  /\ hn' = hn + 1
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hpc, hlooks, hfile, hlast, hchanges, hcand, hacc, hview, lens>>

HDone ==
  /\ hpc = "facts" /\ hn = 2
  /\ hpc' = "done"
  /\ UNCHANGED <<world, ix, lock, refreshers, builder,
                 hlooks, hfile, hlast, hchanges, hcand, hacc, hview, hfacts, hn, lens>>

Next ==
  \/ Edit
  \/ \E r \in R : RObserve(r) \/ RLock(r) \/ RRecheck(r) \/ RCommit(r)
  \/ BObserve \/ BSwap
  \/ HBegin \/ HLook \/ HRead \/ HTxn \/ HFact \/ HDone
  \/ VBase \/ VRead \/ VPut \/ VTxn

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
TypeOK ==
  /\ kb \in States /\ since \subseteq States /\ hlooks \subseteq States
  /\ ix.pin \in States /\ lock \in R \cup {0}
  /\ hacc \in States \cup {-1} /\ hfacts \subseteq States \cup {Mixed}
  /\ vin \in BOOLEAN /\ vgot \in States \cup {-1}

\* The pin the hook decides from was the KB's value at some moment after
\* the hook began.
AfterBegin == hacc /= -1 => hacc \in since

\* Every fact of the decision is of that one pin.
OneState == hfacts \subseteq {hacc}

Safety == TypeOK /\ AfterBegin /\ OneState
=============================================================================
