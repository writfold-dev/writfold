------------------------------- MODULE KbUnion -------------------------------
EXTENDS Naturals, Sequences, FiniteSets, TLC

(***************************************************************************
Several machines write one run and one KB, and meet through a remote (RFC
2026-12-26 many-writers-one-kb). Model evidence about the design, written
before the code: nothing in the crates is cited yet. spec/RunGraph.tla has
two clones that merge, for the plan alone, and leaves out what this model
is about: both clones closing a step, a closed run, receipts from both.

Records. Every record a verb writes is a file of its own, never rewritten:
a checkpoint entry, a `done` for a step, a change of the run's state
(closed or open), a receipt of the one gate, an act of proposing a call
(a claim), and the record a curator makes of a call. A record carries its
writer and the writer's count, so no two are equal.

Names. Entries, state changes, receipts and acts are named by their
writer and count. A `done` is named by its step and its writer, so two
machines that close one step leave two files (the mutant NodeNamedDone
names it by the step alone, as the code does today). The record of a call
is named by the call alone: it is one thing.

Machines. Each has a clone: its files in the order they arrived. A machine
writes (the commit is part of the write: spec/KbCommit.tla), pulls (the
union with the remote's files, refused when one name carries different
bytes on the two sides, as Git's add/add conflict) and pushes (only when it
holds everything the remote has). No write waits for a push: when a push
happens is the model KbSync.tla. A machine may vanish at any step: its
clone is gone, and what was only there is lost and counted as lost.

The folds, each a function of the set of files and never of their order:
  steps    a step is done when some `done` names it; it counts once
  state    a change names the records it saw; the changes no other change
           saw decide (the heads): open when one of them is an opening,
           else closed, and `closed-unseen` unless every deciding close
           saw every record of the run
  gate     a receipt names the receipts it saw; the receipts no other
           receipt saw decide (the heads), and among them the worst
           outcome. `seq` (one more than the highest seen) is carried and
           decides nothing
  records  a call has a record or has none

Mutants (one deviation each; see the .cfg files):
  NodeNamedDone      a `done` is named by its step alone (today)
  CountDoneFiles     steps done are counted as `done` files
  LastStateWins      the run's state is the last change that arrived
  LastReceiptWins    the gate is the last receipt that arrived
  NameBreaksTie      the receipt with the highest `seq` decides, and among
                     those that tie the greater name (today: the order is
                     (seq, name))
  WorstOfTopSeq      the receipts with the highest `seq` decide, the worst
                     of them (the first draft of this design)
  CloseIgnoresLater  a closed run is closed whatever arrived after
  SomeCloseCovers    a run is closed when the deciding closes saw every
                     record between them (the first draft)
  OursOnConflict     entries are one rewritten file; a pull that meets
                     entries on both sides keeps its own, and its push
                     replaces the remote's (today's `checkpoint.md` in the
                     hands of a hurried agent)
  RecordByAcceptor   the record of a call is named by who accepted it

Not modelled: the plan's splices and the order of steps beyond "first open
step" (RunGraph), a gate's subject moving (one version of the bytes), the
write protocol and the commit (KbWrite, KbCommit), when a machine pushes
and a remote that cannot be reached (KbSync), a third outcome `unknown`
(ranked between the two in Union.lean), statements and cover rows (decided
as receipts are).
***************************************************************************)
CONSTANTS MaxWrites, MaxVanish, Curators, Mutant

Machines == {"m1", "m2"}
Nodes == {1, 2}
Calls == {"c1"}
Ids == Machines \X (1..MaxWrites)

VARIABLES
  files,     \* machine -> its files, in the order they arrived
  origin,    \* the remote's files, in the order they arrived
  wr,        \* machine -> records it has written so far
  vanished, maxLost,
  written,   \* every record ever written
  lost,      \* records that were on a vanished machine only
  over       \* machine -> the remote's entries its last pull set aside (OursOnConflict)

vars == <<files, origin, wr, vanished, maxLost, written, lost, over>>

Range(F) == {F[i] : i \in 1..Len(F)}
Id(e) == <<e.w, e.n>>
IdsOf(S) == {Id(e) : e \in S}

Rec(k, s, w, n, seen, seq) == [k |-> k, s |-> s, w |-> w, n |-> n, seen |-> seen, seq |-> seq]

Name(e) ==
  CASE e.k = "done" /\ Mutant = "NodeNamedDone" -> <<"done", e.s, "-", 0>>
    [] e.k = "done" -> <<"done", e.s, e.w, e.n>>
    [] e.k = "record" /\ Mutant /= "RecordByAcceptor" -> <<"record", e.s, "-", 0>>
    [] OTHER -> <<e.k, e.s, e.w, e.n>>

\* ---- the folds ----------------------------------------------------------
Of(S, k) == {e \in S : e.k = k}
DoneNodes(S) == {e.s : e \in Of(S, "done")}
DoneCount(S) ==
  IF Mutant = "CountDoneFiles" THEN Cardinality(Of(S, "done")) ELSE Cardinality(DoneNodes(S))

Last(F, k) ==
  LET at == {i \in 1..Len(F) : F[i].k = k}
  IN F[CHOOSE i \in at : \A j \in at : j <= i]

\* A run's own records: what a close can have seen or not. A claim and a
\* call's record belong to the KB, not to the run.
RunRecs(S) == Of(S, "entry") \cup Of(S, "done") \cup Of(S, "receipt")
Heads(S) == {e \in Of(S, "state") : ~\E f \in Of(S, "state") : Id(e) \in f.seen}
Seen(S) == UNION {h.seen : h \in Heads(S)}
RunState(F) ==
  LET S == Range(F)
  IN IF Of(S, "state") = {} THEN "open"
     ELSE IF Mutant = "LastStateWins" THEN Last(F, "state").s
     ELSE IF \E h \in Heads(S) : h.s = "open" THEN "open"
     ELSE IF Mutant = "CloseIgnoresLater" THEN "closed"
     ELSE IF Mutant = "SomeCloseCovers" /\ \A e \in RunRecs(S) : Id(e) \in Seen(S) THEN "closed"
     ELSE IF \A h \in Heads(S) : \A e \in RunRecs(S) : Id(e) \in h.seen THEN "closed"
     ELSE "closed-unseen"

\* The receipts no receipt saw. A receipt names the heads its writer had.
RHeads(S) == {r \in Of(S, "receipt") : ~\E q \in Of(S, "receipt") : Id(r) \in q.seen}
Top(S) == {r \in Of(S, "receipt") : \A q \in Of(S, "receipt") : q.seq <= r.seq}
Greater(a, b) == (a.w = "m2" /\ b.w = "m1") \/ (a.w = b.w /\ a.n > b.n)
Gate(F) ==
  LET S == Range(F)
  IN IF Of(S, "receipt") = {} THEN "open"
     ELSE IF Mutant = "LastReceiptWins" THEN Last(F, "receipt").s
     ELSE IF Mutant = "NameBreaksTie"
       THEN (CHOOSE r \in Top(S) : \A q \in Top(S) \ {r} : Greater(r, q)).s
     ELSE IF Mutant = "WorstOfTopSeq"
       THEN (IF \E r \in Top(S) : r.s = "fail" THEN "fail" ELSE "pass")
     ELSE IF \E r \in RHeads(S) : r.s = "fail" THEN "fail" ELSE "pass"

RecordsOf(S, c) == {e \in Of(S, "record") : e.s = c}

Standing(F) ==
  [done |-> DoneNodes(Range(F)), count |-> DoneCount(Range(F)),
   state |-> RunState(F), gate |-> Gate(F),
   records |-> {c \in Calls : RecordsOf(Range(F), c) /= {}},
   entries |-> IdsOf(Of(Range(F), "entry"))]

\* ---- the machines -------------------------------------------------------
Init ==
  /\ files = [m \in Machines |-> <<>>] /\ origin = <<>>
  /\ wr = [m \in Machines |-> 0]
  /\ vanished = 0 /\ maxLost = 0 /\ written = {} /\ lost = {}
  /\ over = [m \in Machines |-> {}]

MayWrite(m) == wr[m] < MaxWrites

Put(m, e) ==
  /\ files' = [files EXCEPT ![m] = Append(@, e)]
  /\ wr' = [wr EXCEPT ![m] = @ + 1]
  /\ written' = written \cup {e}
  /\ UNCHANGED <<origin, vanished, maxLost, lost, over>>

Open(m) == RunState(files[m]) = "open"
S(m) == Range(files[m])
New(m, k, s, seen, seq) == Rec(k, s, m, wr[m] + 1, seen, seq)

WEntry(m) == MayWrite(m) /\ Open(m) /\ Put(m, New(m, "entry", "-", {}, 0))

\* The first step that is not done, as `plan advance` takes it.
WDone(m) ==
  /\ MayWrite(m) /\ Open(m) /\ DoneNodes(S(m)) /= Nodes
  /\ LET n == CHOOSE n \in Nodes \ DoneNodes(S(m)) : \A o \in Nodes \ DoneNodes(S(m)) : n <= o
     IN Put(m, New(m, "done", n, {}, 0))

WClose(m) == MayWrite(m) /\ Open(m) /\ Put(m, New(m, "state", "closed", IdsOf(S(m)), 0))
WReopen(m) == MayWrite(m) /\ ~Open(m) /\ Put(m, New(m, "state", "open", IdsOf(S(m)), 0))

WReceipt(m, o) ==
  /\ MayWrite(m) /\ Open(m)
  /\ LET rs == Of(S(m), "receipt")
         seq == IF rs = {} THEN 1 ELSE 1 + (CHOOSE q \in {r.seq : r \in rs} : \A p \in {r.seq : r \in rs} : p <= q)
     IN Put(m, New(m, "receipt", o, IdsOf(RHeads(S(m))), seq))

WAct(m, c) == MayWrite(m) /\ Put(m, New(m, "act", c, {}, 0))

\* One writer's act: a call that was proposed and has no record here.
WAccept(m, c) ==
  /\ MayWrite(m) /\ m \in Curators
  /\ \E a \in Of(S(m), "act") : a.s = c
  /\ RecordsOf(S(m), c) = {}
  /\ Put(m, New(m, "record", c, {}, 0))

Clash(A, B) == \E e \in A, f \in B : Name(e) = Name(f) /\ e /= f

Pull(m) ==
  /\ ~Clash(Range(origin), S(m))
  /\ LET mine == S(m) \ Range(origin)
         theirs == Range(origin) \ S(m)
         aside == IF Mutant = "OursOnConflict" /\ Of(mine, "entry") /= {} /\ Of(theirs, "entry") /= {}
                    THEN Of(theirs, "entry") ELSE {}
     IN /\ theirs /= {}
        /\ files' = [files EXCEPT ![m] = @ \o SelectSeq(origin, LAMBDA e : e \notin S(m) /\ e \notin aside)]
        /\ over' = [over EXCEPT ![m] = @ \cup aside]
  /\ UNCHANGED <<origin, wr, vanished, maxLost, written, lost>>

Push(m) ==
  /\ Range(origin) \ over[m] \subseteq S(m)
  /\ S(m) \ Range(origin) /= {} \/ over[m] \cap Range(origin) /= {}
  /\ origin' = SelectSeq(origin, LAMBDA e : e \notin over[m])
                 \o SelectSeq(files[m], LAMBDA e : e \notin Range(origin))
  /\ over' = [over EXCEPT ![m] = {}]
  /\ UNCHANGED <<files, wr, vanished, maxLost, written, lost>>

Vanish(m) ==
  /\ vanished < MaxVanish
  /\ LET gone == S(m) \ (Range(origin) \cup UNION {S(o) : o \in Machines \ {m}})
     IN /\ lost' = lost \cup gone
        /\ maxLost' = IF Cardinality(gone) > maxLost THEN Cardinality(gone) ELSE maxLost
  /\ files' = [files EXCEPT ![m] = <<>>]
  /\ over' = [over EXCEPT ![m] = {}]
  /\ vanished' = vanished + 1
  /\ UNCHANGED <<origin, wr, written>>

Next ==
  \E m \in Machines :
    \/ WEntry(m) \/ WDone(m) \/ WClose(m) \/ WReopen(m)
    \/ \E o \in {"pass", "fail"} : WReceipt(m, o)
    \/ \E c \in Calls : WAct(m, c) \/ WAccept(m, c)
    \/ Pull(m) \/ Push(m) \/ Vanish(m)

Spec == Init /\ [][Next]_vars

\* ---- what must hold -----------------------------------------------------
Clones == [m \in Machines |-> files[m]]
All == {files[m] : m \in Machines} \cup {origin}

TypeOK ==
  /\ \A F \in All : \A e \in Range(F) : Id(e) \in Ids
  /\ maxLost \in 0..(2 * MaxWrites) /\ vanished \in 0..MaxVanish

\* Every order of merges gives the same standing: two places that hold the
\* same files say the same, however the files arrived.
OrderFree == \A F, G \in All : Range(F) = Range(G) => Standing(F) = Standing(G)

\* Nothing counts twice. (For steps this checks the fold's definition
\* against the mutant CountDoneFiles; the law, that the count is a function
\* of the set of steps named, is `count_of_steps` in Union.lean.)
StepCountsOnce == \A F \in All : DoneCount(Range(F)) <= Cardinality(Nodes)
RecordOnce == \A F \in All : \A c \in Calls : Cardinality(RecordsOf(Range(F), c)) <= 1

\* No pull is ever refused: no name carries different bytes in two places.
NeverBlocked == \A F, G \in All : ~Clash(Range(F), Range(G))

\* A failure about the present bytes that no receipt saw is not hidden.
FailNotHidden ==
  \A F \in All : (\E r \in RHeads(Range(F)) : r.s = "fail") => Gate(F) /= "pass"

\* A run reads as closed only when every deciding close saw every record.
CloseCovers ==
  \A F \in All :
    RunState(F) = "closed" =>
      \A h \in Heads(Range(F)) : \A e \in RunRecs(Range(F)) : Id(e) \in h.seen

\* Nothing recorded is lost: a record is on the remote, on a machine, or
\* was on a machine that vanished before its push.
Accounted == written \subseteq Range(origin) \cup UNION {S(m) : m \in Machines} \cup lost
\* What a vanished machine takes is what it wrote since its last push:
\* how long that is, is KbSync's subject, not this model's.
OriginOnlyGrows == [][Range(origin) \subseteq Range(origin')]_vars

Safety ==
  /\ OrderFree /\ StepCountsOnce /\ RecordOnce /\ NeverBlocked
  /\ FailNotHidden /\ CloseCovers /\ Accounted

\* Probes.
\* A run that reads `closed-unseen` is reachable: closed on one machine
\* while the other went on. Expected: a counterexample.
NeverUnseen == \A F \in All : RunState(F) /= "closed-unseen"
\* A step done on both machines is reachable and is two files. Expected: a counterexample.
NeverTwoDone == \A F \in All : \A n \in Nodes : Cardinality({e \in Of(Range(F), "done") : e.s = n}) <= 1
=============================================================================
