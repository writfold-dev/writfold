---------------------------- MODULE HarnessJournal ----------------------------
(***************************************************************************)
(* The session journal and resume (#470; RFCs                              *)
(* docs/rfcs/2026-12-18-harness-direction.md, keep/simplify/defer, and     *)
(* docs/rfcs/2026-12-18-harness-machinery.md, the engine).                 *)
(*                                                                         *)
(* NativeRead.tla checks one read's dispatch boundary in detail (#452):    *)
(* a forced intent before dispatch, crashes either side of it that leave   *)
(* the same durable prefix, no automatic retry. This model is the session  *)
(* around it: several calls over turns, one append-only JSONL file, a      *)
(* crash at any moment that may tear the line being written, and resume.   *)
(*                                                                         *)
(* The engine writes and syncs an intent line for a call before the        *)
(* dispatch leaves its edge; the tool worker's `starts` counts what        *)
(* actually ran, independently of the journal. When a call returns, its    *)
(* outcome line is appended. A crash loses everything volatile; the line   *)
(* being appended may be torn (unparseable, never acknowledged). The file  *)
(* itself may be lost (deleted, another machine). Resume reads the whole   *)
(* lines and judges each call: an outcome means done; an intent without   *)
(* an outcome means uncertain (it may or may not have run), as            *)
(* `effect::recover` decides (#452: `uncertain_stays_reserved`); an        *)
(* uncertain call is never dispatched again automatically, and a new call *)
(* gets a fresh identity. A missing journal means no local history, never *)
(* a clean session.                                                        *)
(*                                                                         *)
(* Mutants (each must fail): DispatchFirst (the dispatch leaves before the *)
(* intent is synced), RetryUncertain (resume dispatches an uncertain call  *)
(* again), MissingIsClean (a missing journal reads as a session with       *)
(* nothing in flight), Restart (after a resume, call identities start      *)
(* again from one instead of past every identity the journal names).     *)
(* Probe UncertainAfterCrash: a call that ran is uncertain after resume    *)
(* (the state is reachable).                                               *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS MaxCalls, MaxCrashes, DispatchFirst, RetryUncertain, MissingIsClean,
          Restart

Ids == 1..(MaxCalls + 1)

VARIABLES
  file,     \* the journal: lines [k: "intent"|"outcome", id, whole]
  lost,     \* the file is gone
  phase,    \* per session incarnation: "Idle", "Writing", "Running", "Ending"
  cur,      \* the call in hand
  starts,   \* per id: how often the tool worker started it (ghost, independent)
  returned, \* ids whose tool run returned (the result may not be recorded)
  view,     \* after a resume: per id, "none" | "done" | "uncertain"
  seen,     \* ghost: `starts` as it was when the last resume read the file
  known,    \* FALSE when resume found no journal: no history, not "none"
  issued,   \* ids handed out, ever
  calls, crashes, resumed

vars == <<file, lost, phase, cur, starts, returned, view, seen, known, issued,
          calls, crashes, resumed>>

Line(k, i, w) == [k |-> k, id |-> i, whole |-> w]
Whole == {file[n] : n \in {n \in 1..Len(file) : file[n].whole}}

TypeOK ==
  /\ phase \in {"Idle", "Writing", "Running", "Ending", "Down"}
  /\ starts \in [Ids -> Nat]
  /\ view \in [Ids -> {"none", "done", "uncertain"}]
  /\ known \in BOOLEAN

Init ==
  /\ file = <<>> /\ lost = FALSE
  /\ phase = "Idle" /\ cur = 0
  /\ starts = [i \in Ids |-> 0] /\ returned = {}
  /\ view = [i \in Ids |-> "none"] /\ known = TRUE
  /\ seen = [i \in Ids |-> 0]
  /\ issued = {} /\ calls = 0 /\ crashes = 0 /\ resumed = FALSE

(* The identity of a new call. The engine numbers calls past every id it  *)
(* has issued, and on resume it adds every id the journal names, whole   *)
(* or torn (a torn line names its id in its readable prefix).             *)
Fresh ==
  IF Restart
    THEN 1 + Len(SelectSeq(file, LAMBDA l : l.whole /\ l.k = "intent"))
    ELSE 1 + Cardinality(issued \cup {l.id : l \in {file[n] : n \in 1..Len(file)}})

(* The model asks for a call: the engine writes its intent (or, in the    *)
(* mutant, dispatches first).                                              *)
Want ==
  /\ phase = "Idle" /\ calls < MaxCalls /\ ~lost
  /\ LET i == Fresh IN
     /\ i \in Ids
     /\ calls' = calls + 1 /\ cur' = i /\ issued' = issued \cup {i}
     /\ IF DispatchFirst
          THEN /\ starts' = [starts EXCEPT ![i] = @ + 1]
               /\ phase' = "Writing"
          ELSE /\ phase' = "Writing" /\ UNCHANGED starts
  /\ UNCHANGED <<file, lost, returned, view, seen, known, crashes, resumed>>

(* The intent line is appended and synced; then the dispatch leaves.     *)
Intent ==
  /\ phase = "Writing"
  /\ file' = Append(file, Line("intent", cur, TRUE))
  /\ phase' = "Running"
  /\ starts' = IF DispatchFirst THEN starts ELSE [starts EXCEPT ![cur] = @ + 1]
  /\ UNCHANGED <<lost, cur, returned, view, seen, known, issued, calls, crashes, resumed>>

Return ==
  /\ phase = "Running"
  /\ returned' = returned \cup {cur}
  /\ phase' = "Ending"
  /\ UNCHANGED <<file, lost, cur, starts, view, seen, known, issued, calls, crashes, resumed>>

Outcome ==
  /\ phase = "Ending"
  /\ file' = Append(file, Line("outcome", cur, TRUE))
  /\ phase' = "Idle" /\ cur' = 0
  /\ UNCHANGED <<lost, starts, returned, view, seen, known, issued, calls, crashes, resumed>>

(* A crash: everything volatile is lost; a line being appended may be    *)
(* left torn.                                                              *)
Crash ==
  /\ phase # "Down" /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ \/ file' = file
     \/ phase = "Writing" /\ file' = Append(file, Line("intent", cur, FALSE))
     \/ phase = "Ending" /\ file' = Append(file, Line("outcome", cur, FALSE))
  /\ phase' = "Down" /\ cur' = 0 /\ resumed' = FALSE
  /\ UNCHANGED <<lost, starts, returned, view, seen, known, issued, calls>>

(* The journal file is lost. *)
Lose ==
  /\ ~lost /\ phase = "Down"
  /\ lost' = TRUE
  /\ UNCHANGED <<file, phase, cur, starts, returned, view, seen, known, issued,
                 calls, crashes, resumed>>

(* How resume reads one id from the whole lines. *)
Judge(i) ==
  IF Line("outcome", i, TRUE) \in Whole THEN "done"
  ELSE IF Line("intent", i, TRUE) \in Whole THEN "uncertain"
  ELSE "none"

Resume ==
  /\ phase = "Down"
  /\ resumed' = TRUE
  /\ known' = ~(lost /\ ~MissingIsClean)
  /\ seen' = starts
  /\ view' = [i \in Ids |-> IF lost THEN "none" ELSE Judge(i)]
  /\ \* The mutant runs every uncertain call again.
     IF RetryUncertain /\ ~lost
       THEN starts' = [i \in Ids |-> IF Judge(i) = "uncertain" THEN starts[i] + 1 ELSE starts[i]]
       ELSE UNCHANGED starts
  /\ phase' = IF lost THEN "Down" ELSE "Idle"
  /\ issued' = IF Restart THEN {}
               ELSE issued \cup {file[n].id : n \in 1..Len(file)}
  /\ UNCHANGED <<file, lost, cur, returned, calls, crashes>>

Next == Want \/ Intent \/ Return \/ Outcome \/ Crash \/ Lose \/ Resume

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Properties. *)

(* Every call the tool worker started has a whole, synced intent line,    *)
(* unless that call is the one in hand before the line is written         *)
(* (impossible outside the mutant).                                       *)
IntentBeforeDispatch ==
  \A i \in Ids : starts[i] > 0 => Line("intent", i, TRUE) \in Whole

(* A call runs at most once: an uncertain call is never retried. *)
NoAutoRetry == \A i \in Ids : starts[i] <= 1

(* Resume never says a call that had run did not run. *)
ResumeHonest ==
  (resumed /\ known) => \A i \in Ids : seen[i] > 0 => view[i] \in {"done", "uncertain"}

(* A missing journal is no history, never a clean session. *)
MissingIsUnknown == (resumed /\ lost) => ~known

(* One identity names one call: no two intent lines share an id. *)
IdsUnique == \A n, m \in 1..Len(file) :
  (file[n].k = "intent" /\ file[m].k = "intent" /\ file[n].id = file[m].id) => n = m

(* Probe target: no call is uncertain after a resume. Expected to be      *)
(* violated (the state is reachable).                                     *)
NoUncertain == (resumed /\ known) => \A i \in Ids : view[i] # "uncertain"

=============================================================================
