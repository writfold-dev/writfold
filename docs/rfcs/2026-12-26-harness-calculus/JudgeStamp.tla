----------------------------- MODULE JudgeStamp -----------------------------
(* The judge reads the world, and the world moves between the moment a
   call is judged and the moment it starts: an answer is taken back, a
   mode is switched, a policy file changes, a requirement no longer
   stands. A draft beside docs/rfcs/2026-12-26-harness-calculus.md; in no
   gate.

   What the driver owes: everything the judge reads has one identity, the
   stamp, which changes whenever any of it changes. A pass carries the
   stamp it was given at. The performer starts only while that stamp is
   the present one; otherwise the call is judged again, not refused.

   What is promised is soundness at the start. The probe Revoked shows
   that an operation which has started is not ended by a later no: ending
   it is `stop`, a call of its own. *)
EXTENDS Naturals

CONSTANTS Moves,   \* how many times what the judge reads may change
          Mutant   \* "none", or the planted mistake

VARIABLES allowed,   \* what the judge says of the call now
          stamp,     \* the identity of everything the judge reads
          at,        \* the stamp the call was passed at
          state,     \* "asked" | "passed" | "running" | "refused"
          okAtStart, \* ghost: what the judge said in the state it started in
          moves

vars == <<allowed, stamp, at, state, okAtStart, moves>>

Init == /\ allowed \in BOOLEAN /\ stamp = 0 /\ at = 0
        /\ state = "asked" /\ okAtStart = TRUE /\ moves = 0

Judge == /\ state = "asked"
         /\ IF allowed THEN state' = "passed" /\ at' = stamp
                       ELSE state' = "refused" /\ at' = at
         /\ UNCHANGED <<allowed, stamp, okAtStart, moves>>

(* Anything the judge reads changes; the stamp changes with it. *)
Move == /\ moves < Moves
        /\ allowed' \in BOOLEAN
        /\ stamp' = IF Mutant = "SilentMove" THEN stamp ELSE stamp + 1
        /\ moves' = moves + 1
        /\ UNCHANGED <<at, state, okAtStart>>

(* The performer starts, or the call goes back to the judge. *)
Start == /\ state = "passed"
         /\ IF at = stamp \/ Mutant = "NoCompare"
               THEN state' = "running" /\ okAtStart' = allowed
               ELSE state' = "asked" /\ okAtStart' = okAtStart
         /\ UNCHANGED <<allowed, stamp, at, moves>>

Next == Judge \/ Move \/ Start \/ (state \in {"running", "refused"} /\ UNCHANGED vars)

Spec == Init /\ [][Next]_vars

TypeOK == /\ allowed \in BOOLEAN /\ stamp \in 0..Moves /\ at \in 0..Moves
          /\ state \in {"asked", "passed", "running", "refused"}
          /\ okAtStart \in BOOLEAN /\ moves \in 0..Moves

(* An operation that started was passed by the judge in the state it
   started in. *)
StartedAsJudged == state = "running" => okAtStart

(* Not promised: that a running operation is still allowed. *)
NeverRevoked == state = "running" => allowed
=============================================================================
