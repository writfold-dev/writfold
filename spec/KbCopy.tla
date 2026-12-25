------------------------------- MODULE KbCopy -------------------------------
EXTENDS Naturals, FiniteSets

(***************************************************************************
A work tree without an index takes over a sibling work tree's (#1357;
crates/writfold-kb/src/index/takeover.rs, sibling.rs). The copier is one
more builder of spec "a file of its own for each rebuild" (#1226): its
content is the sibling's file, brought to its own tree before it is put in
place. spec/KbRefresh.tla says which files a refresh reads between two
pins of one tree; here the two pins are of two trees.

Trees. Each file has one value out of `Values`. A pin shows the values of
the files that are not `Hidden`: a file Git is told not to look at (a
sparse checkout, a skip bit, a checkout filter of one tree) can differ
between two trees at one pin.

Sibling. Its index holds a pin and each file's rows, each a page of its
own. Its refresher stores another state page by page, or dies in the
middle and leaves a journal, which the next reader rolls back.

Copier. Takes the read lock (ReadLock), copies page by page, lets the lock
go. Then it observes its own tree and reads again the files that differ
between the two pins and, with Compare, every file whose bytes are not
those of its row. Last it names the file and then the pointer. It can stop
at any step (MaxCrashes); the temporary is then never put in place.

Mutants (constants, each FALSE in exactly one configuration): ReadLock (the
copy is made under no lock), Compare (the refresh trusts the two pins),
PointLast (the pointer is set before the copy is refreshed).

Trusted premises: a read transaction keeps writers from the file
(rollback journal); rename is atomic. Not modelled: edits of the tree
while the files are read (KbRefresh's Recheck and Stat); two copiers, or a
copier and a rebuild (the build lock, and the write lock of the current
file, #1226).
***************************************************************************)
CONSTANTS Files, Values, Hidden, MaxWrites, MaxCrashes,
          ReadLock, Compare, PointLast

Trees == [Files -> Values]
Shown(t) == [f \in Files \ Hidden |-> t[f]]
Pages == Files \cup {"pin"}

\* An index: the pin and each file's rows.
Index(t) == [pin |-> Shown(t), rows |-> t]

VARIABLES
  tree,      \* the copier's own tree
  sib,       \* the sibling's index, its committed state
  writing,   \* the sibling's refresh: [on, to, done]
  writes, crashes,
  pc,        \* the copier's step
  got,       \* the pages copied
  copy,      \* the pages of the copy
  ptr        \* the index the pointer names: [set, ix]

vars == <<tree, sib, writing, writes, crashes, pc, got, copy, ptr>>

\* Records with a flag, since TLC compares no record with a string.
Idle == [on |-> FALSE, to |-> Index([f \in Files |-> CHOOSE v \in Values : TRUE]), done |-> {}]
NoPtr == [set |-> FALSE, ix |-> Idle.to]
Named(i) == [set |-> TRUE, ix |-> i]

Init ==
  /\ tree \in Trees
  /\ \E t \in Trees : sib = Index(t) /\ copy = Index(t)
  /\ writing = Idle /\ writes = 0 /\ crashes = 0
  /\ pc = "start" /\ got = {} /\ ptr = NoPtr

Reading == pc = "copying"

\* The sibling's file as its bytes are now: a page already written shows
\* the new value.
Page(p) ==
  LET new == writing.on /\ p \in writing.done
  IN IF p = "pin" THEN (IF new THEN writing.to.pin ELSE sib.pin)
     ELSE (IF new THEN writing.to.rows[p] ELSE sib.rows[p])

WriteBegin(t) ==
  /\ ~writing.on /\ writes < MaxWrites
  /\ writing' = [on |-> TRUE, to |-> Index(t), done |-> {}]
  /\ writes' = writes + 1
  /\ UNCHANGED <<tree, sib, crashes, pc, got, copy, ptr>>

\* A writer changes pages of the file only once no reader holds it.
WritePage(p) ==
  /\ writing.on /\ p \notin writing.done
  /\ ~(ReadLock /\ Reading)
  /\ writing' = [writing EXCEPT !.done = @ \cup {p}]
  /\ UNCHANGED <<tree, sib, writes, crashes, pc, got, copy, ptr>>

WriteCommit ==
  /\ writing.on /\ writing.done = Pages
  /\ sib' = writing.to /\ writing' = Idle
  /\ UNCHANGED <<tree, writes, crashes, pc, got, copy, ptr>>

\* A dead writer's journal is rolled back: the file is as committed.
RollBack ==
  /\ writing.on
  /\ ~(ReadLock /\ Reading)
  /\ writing' = Idle
  /\ UNCHANGED <<tree, sib, writes, crashes, pc, got, copy, ptr>>

\* The read lock is had when no writer has changed a page.
Lock ==
  /\ pc = "start"
  /\ ReadLock => writing.done = {}
  /\ pc' = "copying"
  /\ UNCHANGED <<tree, sib, writing, writes, crashes, got, copy, ptr>>

CopyPage(p) ==
  /\ pc = "copying" /\ p \notin got
  /\ copy' = IF p = "pin" THEN [copy EXCEPT !.pin = Page(p)]
                          ELSE [copy EXCEPT !.rows[p] = Page(p)]
  /\ got' = got \cup {p}
  /\ UNCHANGED <<tree, sib, writing, writes, crashes, pc, ptr>>

Copied ==
  /\ pc = "copying" /\ got = Pages
  /\ pc' = "copied"
  /\ ptr' = IF PointLast THEN ptr ELSE Named(copy)
  /\ UNCHANGED <<tree, sib, writing, writes, crashes, got, copy>>

\* The files read again: those the two pins differ in, and with Compare
\* those whose bytes are not their rows'.
ToRead ==
  {f \in Files \ Hidden : copy.pin[f] /= tree[f]}
    \cup (IF Compare THEN {f \in Files : copy.rows[f] /= tree[f]} ELSE {})

CatchUp ==
  /\ pc = "copied"
  /\ copy' = [pin |-> Shown(tree),
              rows |-> [f \in Files |->
                          IF f \in ToRead THEN tree[f] ELSE copy.rows[f]]]
  /\ pc' = "caught"
  /\ UNCHANGED <<tree, sib, writing, writes, crashes, got, ptr>>

Point ==
  /\ pc = "caught"
  /\ ptr' = Named(copy)
  /\ pc' = "done"
  /\ UNCHANGED <<tree, sib, writing, writes, crashes, got, copy>>

\* The copier stops; the next command starts again while there is no index.
Crash ==
  /\ pc \notin {"start", "done"} /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ pc' = IF ptr.set THEN "done" ELSE "start"
  /\ got' = {}
  /\ UNCHANGED <<tree, sib, writing, writes, copy, ptr>>

Next ==
  \/ \E t \in Trees : WriteBegin(t)
  \/ \E p \in Pages : WritePage(p) \/ CopyPage(p)
  \/ WriteCommit \/ RollBack
  \/ Lock \/ Copied \/ CatchUp \/ Point \/ Crash

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* The index in place, if any, is the derivation of this tree and names its
\* pin.
InPlaceIsDerivation == ptr.set => ptr.ix = Index(tree)

\* A finished copy is a state the sibling committed: some tree's derivation.
CopyIsCommitted == pc = "copied" => \E t \in Trees : copy = Index(t)

Safety == InPlaceIsDerivation /\ CopyIsCommitted
=============================================================================
