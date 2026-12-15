------------------------- MODULE RunGraphRevision -------------------------
EXTENDS Naturals, Sequences, FiniteSets

(***************************************************************************
RunGraph, flat revision cut (#110, docs/rfcs/2026-12-15-plan-revision.md).
RunGraph's SplicePreserves is deliberately NOT a law of revision. Start
from one open, pinned run, its expanded paths numbered by original slot.
1 is done, 2 skipped; 6 and 7 are a locked root. The other two roots are
1..5 and 8. Only the order changes, never the steps or their obligations.

Two sessions in one clone OR one each in two clones. Each can propose its
own reorder or close the first open step. One request each, plus retry of
the same request after one crash. Session numbers stand for distinct
revision digests (one possible published revision per session), 0 for
genesis. The fixed snapshot, done and skip factor out of every parent.
Dynamic ordinary inventory = close files; policy can be repinned once in
the shared clone, without changing the locked slots. No merge of policy.

As in ExitBinding, a synced temporary file is linked create-new under the
clone lock, then the directory is synced. A preflight can see a link. A
crash drops it and all in-flight decisions in that clone; a surviving link
is covered by Sync then Crash before acknowledgement. Earlier temporary
writes stutter. As in RunGraph, merge pulls durable files between calls
at the destination, never through the local lock. No global serialization.

Safety of the protocol, not parsing, cryptography, gates, administrative
closure, filesystem refinement or progress. Assume intact snapshots,
collision-free names and whole valid input files from these writers.
***************************************************************************)
CONSTANTS None, Mutant
Sessions == 1..2
Original == <<1,2,3,4,5,6,7,8>>
Locked == {6,7}
Root(n) == IF n <= 5 THEN 1 ELSE IF n \in Locked THEN 2 ELSE 3
Proposal(s) == IF s = 1 THEN <<1,2,3,5,4,6,7,8>>  \* current unchanged
                        ELSE <<1,2,4,3,5,6,7,8>>
\* Bad requests are offered too. <<>> denotes a close, not a revision.
Requests(s) == {<<>>, Proposal(s), <<2,1,3,4,5,6,7,8>>, <<1,2,3,4,5,7,6,8>>,
                <<1,2,3,4,8,6,7,5>>, <<1,2,3,4,4,6,7,8>>}
Range(q) == {q[i] : i \in DOMAIN q}
Closed(es) == {1,2} \cup {e.step : e \in es}
Current(q, es) == Head(SelectSeq(q, LAMBDA n : n \notin Closed(es)))
Legal(q, es, r) ==
  /\ r /= q /\ Len(r) = Len(q)
  /\ Mutant = "Duplicate" \/ Range(r) = Range(q)
  /\ \A i \in DOMAIN q :
       /\ Mutant = "CrossRoot" \/ Root(r[i]) = Root(q[i])
       /\ q[i] \in Locked => Mutant = "MoveLocked" \/ r[i] = q[i]
       /\ q[i] \in Closed(es) => Mutant = "MoveClosed" \/ r[i] = q[i]

Empty == [rev |-> {}, close |-> {}]
Parent(t, es, p) == [tip |-> t, events |-> es, pin |-> p]

\* Replay from files alone. Include closes up to and including this epoch
\* in the next child's parent, not all closes in the final tree. Use the
\* child's recorded cut, never the live policy for an earlier epoch.
RECURSIVE Replay(_, _, _, _, _)
Replay(todo, events, seen, tip, q) ==
  LET cut == seen \cup {e \in events : e.epoch = tip}
      kids == {r \in todo : r.base.tip = tip}
  IN CASE todo = {} -> IF cut = events THEN [tip |-> tip, order |-> q] ELSE None
       [] kids = {} -> None
       [] Cardinality(kids) > 1 /\ Mutant /= "PickSibling" -> None
       [] OTHER ->
          LET r == CHOOSE x \in kids : TRUE
              basis == CASE Mutant = "FinalCut" -> events
                         [] Mutant = "IgnoreOldClose" -> r.base.events
                         [] OTHER -> cut
          IN IF r.base = Parent(tip, basis, r.pin) /\ Legal(q, basis, r.order)
             THEN Replay(todo \ kids, events, cut, r.id, r.order)
             ELSE None
Read(f) == Replay(f.rev, f.close, {}, 0, Original)

VARIABLES separate, files, pin, pc, request, crash
vars == <<separate, files, pin, pc, request, crash>>
Clones == IF separate THEN Sessions ELSE {1}
Home(s) == IF separate THEN s ELSE 1
Here(c) == {s \in Sessions : Home(s) = c}
Init ==
  /\ separate \in BOOLEAN
  /\ files = [c \in Clones |-> Empty]
  /\ pin = [c \in Clones |-> 0]
  /\ pc = [s \in Sessions |-> "idle"]
  /\ request = [s \in Sessions |-> None]
  /\ crash = None

Revision(s) == [id |-> s, base |-> request[s].base, pin |-> request[s].base.pin,
                order |-> request[s].order]
Close(s) == [writer |-> s, epoch |-> request[s].base.tip, step |-> request[s].current]
Revising(s) == request[s].order /= <<>>
Add(f, s) == IF Revising(s) THEN [f EXCEPT !.rev = @ \cup {Revision(s)}]
                           ELSE [f EXCEPT !.close = @ \cup {Close(s)}]
Free(c) == \A s \in Here(c) : pc[s] \notin {"held", "linked", "synced"}
Visible(c) == LET links == {s \in Here(c) : pc[s] = "linked"}
              IN IF links = {} THEN files[c] ELSE Add(files[c], CHOOSE s \in links : TRUE)

Preflight(s) ==
  LET c == Home(s) f == Visible(c) v == Read(f) IN
  /\ pc[s] = "idle" /\ v /= None
  /\ \E q \in Requests(s) :
       /\ q = <<>> \/ Legal(v.order, f.close, q)
       /\ request' = [request EXCEPT ![s] = [base |-> Parent(v.tip, f.close, pin[c]),
                              current |-> Current(v.order, f.close), order |-> q]]
  /\ pc' = [pc EXCEPT ![s] = "planned"]
  /\ UNCHANGED <<files, pin, crash>>

\* No automatic rebase: retry uses the caller's original parent. A fresh
\* preflight refusal and a refusal under the lock have the same effect.
Recheck(s, c) ==
  LET f == files[c] v == Read(f) a == request[s] IN
  /\ v /= None
  /\ (Mutant = "IgnorePin" /\ Revising(s)) \/ a.base.pin = pin[c]
  /\ (Mutant = "IgnoreEvents" /\ Revising(s)) \/ a.base.events = f.close
  /\ IF (Mutant = "CurrentOnly" /\ Revising(s)) \/ (Mutant = "CloseByStep" /\ ~Revising(s))
     THEN a.current = Current(v.order, f.close)
     ELSE a.base.tip = v.tip
  /\ IF Revising(s) THEN Legal(v.order, f.close, a.order) /\ Revision(s) \notin f.rev
     ELSE \A e \in f.close : e.step /= a.current
TakeLock(s) ==
  LET c == Home(s) IN
  /\ pc[s] \in {"planned", "retry"} /\ Free(c)
  /\ pc' = [pc EXCEPT ![s] = IF Recheck(s, c) THEN "held" ELSE "refused"]
  /\ UNCHANGED <<files, pin, request, crash>>

Link(s) ==
  /\ pc[s] = "held" /\ pc' = [pc EXCEPT ![s] = "linked"]
  /\ UNCHANGED <<files, pin, request, crash>>
Sync(s) ==
  /\ pc[s] = "linked" /\ pc' = [pc EXCEPT ![s] = "synced"]
  /\ files' = [files EXCEPT ![Home(s)] = Add(@, s)]
  /\ UNCHANGED <<pin, request, crash>>
Ack(s) ==
  /\ pc[s] = "synced" /\ pc' = [pc EXCEPT ![s] = "done"]
  /\ UNCHANGED <<files, pin, request, crash>>

Active(s) == pc[s] \in {"planned", "held", "linked", "synced"}
Crash(s) ==
  LET c == Home(s) IN
  /\ crash = None /\ Active(s)
  /\ crash' = [who |-> s, phase |-> pc[s]]
  /\ pc' = [t \in Sessions |-> IF t \in Here(c) /\ Active(t) THEN "retry" ELSE pc[t]]
  \* Mutant: metadata survives without the new order, as two separate files.
  /\ IF Mutant = "Split" /\ pc[s] = "linked" /\ Revising(s)
     THEN files' = [files EXCEPT ![c].rev = @ \cup {[Revision(s) EXCEPT !.order = <<>>]}]
     ELSE UNCHANGED files
  /\ UNCHANGED <<pin, request>>

Repin ==
  /\ ~separate /\ Free(1) /\ pin[1] = 0
  /\ pin' = [pin EXCEPT ![1] = 1]
  /\ UNCHANGED <<files, pc, request, crash>>
Merge(c, d) ==
  LET f == files[c] g == files[d]
      union == [rev |-> f.rev \cup g.rev, close |-> f.close \cup g.close] IN
  /\ c /= d /\ \A s \in Here(c) : ~Active(s)
  /\ union /= f
  \* Git stops on different bytes under the same done name. Distinct
  \* revision digests have distinct names even with identical parents.
  /\ \A e \in f.close, h \in g.close : e.step = h.step => e = h
  /\ files' = [files EXCEPT ![c] = union]
  /\ UNCHANGED <<pin, pc, request, crash>>

Next ==
  /\ separate' = separate
  /\ \/ \E s \in Sessions : Preflight(s) \/ TakeLock(s) \/ Link(s) \/ Sync(s) \/ Ack(s) \/ Crash(s)
     \/ Repin
     \/ \E c, d \in Clones : Merge(c, d)
Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Check the actual link against durable history, independent of Recheck.
ExactParent ==
  \A s \in Sessions : pc[s] = "linked" =>
    LET c == Home(s) f == files[c] v == Read(f) IN
    /\ v /= None /\ request[s].base = Parent(v.tip, f.close, pin[c])
    /\ request[s].current = Current(v.order, f.close)

\* Original slots are whole identities. Every historical close stays put,
\* including one after genesis. Check this even on files later in a fork.
PreservesWork ==
  \A c \in Clones : LET f == Visible(c) IN \A r \in f.rev :
    LET prior == IF r.base.tip = 0 THEN Original
                 ELSE (CHOOSE p \in f.rev : p.id = r.base.tip).order
    IN /\ Len(r.order) = 8 /\ Range(r.order) = 1..8
       /\ SubSeq(r.order, 6, 8) = <<6,7,8>>
       /\ \A i \in 1..5 : prior[i] \in Closed(r.base.events) => r.order[i] = prior[i]

\* Independent obstruction oracle for histories produced at these bounds.
Fork(f) == \E r, t \in f.rev : r /= t /\ r.base.tip = t.base.tip
OldClose(f) == \E r \in f.rev, e \in f.close : e.epoch = r.base.tip /\ e \notin r.base.events
NoWinner == \A c \in Clones : LET f == Visible(c) IN
  (Fork(f) \/ OldClose(f)) => Read(f) = None
HealthyReplay == \A c \in Clones : LET f == Visible(c) v == Read(f) IN
  ~Fork(f) /\ ~OldClose(f) =>
    /\ v /= None
    /\ IF f.rev = {} THEN v.tip = 0 /\ v.order = Original
       ELSE \E r \in f.rev : v.tip = r.id /\ v.order = r.order
                              /\ \A t \in f.rev : t.base.tip /= r.id
\* The link that reaches disk adds exactly the decided file, not a
\* replacement plan or a separate pointer to make the revision current.
OneFile == [][\A s \in Sessions : pc[s] = "linked" /\ pc'[s] = "synced" =>
  LET c == Home(s) f == files[c] g == files'[c] IN
  /\ g.rev = f.rev \cup (IF Revising(s) THEN {Revision(s)} ELSE {})
  /\ g.close = f.close \cup (IF Revising(s) THEN {} ELSE {Close(s)})
  /\ g /= f]_vars
CrashCut == [][crash' /= crash => UNCHANGED files]_vars

\* Isolate local races from loss of a visible link.
LocalRace == ~separate /\ crash = None /\ pin[1] = 0

\* Expected failures: the named outcomes must be reachable without a mutant.
StaleRefusal ==
  /\ LocalRace /\ pc[1] = "done" /\ pc[2] = "refused" /\ Revising(1)
  /\ request[1].base = request[2].base /\ files[1].rev = {Revision(1)}
  /\ request[2].current = Current(Read(files[1]).order, files[1].close)
NoSameCurrentRefusal == ~(StaleRefusal /\ Revising(2))
NoStaleCloseRefusal == ~(StaleRefusal /\ ~Revising(2))
NoMergedFork == ~(separate /\ \E c \in Clones : Fork(files[c]) /\ Read(files[c]) = None)
NoMergedOldClose ==
  ~(separate /\ \E c \in Clones : OldClose(files[c]) /\ Read(files[c]) = None
                                  /\ \E r \in files[c].rev : r.id = 1)
NoChain == ~(\E c \in Clones : Cardinality(files[c].rev) = 2 /\ Read(files[c]) /= None)
NoLaterClose == ~(\E c \in Clones : Read(files[c]) /= None /\ \E e \in files[c].close : e.epoch = 1)
NoPriorClose == ~(\E c \in Clones : Read(files[c]) /= None /\ \E r \in files[c].rev : r.base.events /= {})
NoRetry == ~(crash /= None /\ crash.phase = "linked" /\ Revising(crash.who)
             /\ pc[crash.who] = "done" /\ Revision(crash.who) \in files[Home(crash.who)].rev)
NoLostAck == ~(crash /= None /\ crash.phase = "synced" /\ Revising(crash.who)
               /\ pc[crash.who] = "refused" /\ files[Home(crash.who)].rev = {Revision(crash.who)})
=============================================================================
