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
(* NoLock (a second process opens the journal while the first has it open), *)
(* KeepTorn (opening leaves a cut line where the next is appended).       *)
(*                                                                         *)
(* A second process (#849) may open the same journal to resume it. The     *)
(* lock is the kernel's, on the open file: a process that dies, dies       *)
(* without it, so a crash while holding never locks the journal for good   *)
(* (probe SecondAfterCrash: the second opens after the first crashed).     *)
(* The second's own life is the first's by symmetry; here it is one step   *)
(* per call, numbered past every id the file names.                        *)
(*                                                                         *)
(* Probe UncertainAfterCrash: a call that ran is uncertain after resume    *)
(* (the state is reachable).                                               *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS MaxCalls, MaxCrashes, DispatchFirst, RetryUncertain, MissingIsClean,
          Restart, NoLock, KeepTorn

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
  calls, crashes, resumed,
  lock,     \* who holds the journal's lock: 0 nobody, 1 the first, 2 the second
  up        \* the processes that have the journal open for appending

vars == <<file, lost, phase, cur, starts, returned, view, seen, known, issued,
          calls, crashes, resumed, lock, up>>
(* What the first process's own steps leave alone. *)
doors == <<lock, up>>

Line(k, i, w) == [k |-> k, id |-> i, whole |-> w]
Whole == {file[n] : n \in {n \in 1..Len(file) : file[n].whole}}

TypeOK ==
  /\ phase \in {"Idle", "Writing", "Running", "Ending", "Down"}
  /\ starts \in [Ids -> Nat]
  /\ view \in [Ids -> {"none", "done", "uncertain"}]
  /\ known \in BOOLEAN
  /\ lock \in 0..2 /\ up \subseteq {1, 2}

Init ==
  /\ file = <<>> /\ lost = FALSE
  /\ phase = "Idle" /\ cur = 0
  /\ starts = [i \in Ids |-> 0] /\ returned = {}
  /\ view = [i \in Ids |-> "none"] /\ known = TRUE
  /\ seen = [i \in Ids |-> 0]
  /\ issued = {} /\ calls = 0 /\ crashes = 0 /\ resumed = FALSE
  /\ lock = 1 /\ up = {1}

(* The identity of a new call: past every id the engine has issued. On     *)
(* resume that is every id the journal names; the mutant starts again.    *)
Past(ids) == 1 + (IF ids = {} THEN 0 ELSE CHOOSE m \in ids : \A n \in ids : n <= m)
Fresh == Past(issued)

(* What opening the journal leaves of it: the line a crash cut short is   *)
(* cut off, so the next line does not run on from it. It was never        *)
(* acknowledged, so no call left on it (`native::session::opening`).      *)
Cut == IF KeepTorn THEN file ELSE SelectSeq(file, LAMBDA l : l.whole)
Named(lines) == {lines[n].id : n \in 1..Len(lines)}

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
  /\ UNCHANGED <<file, lost, returned, view, seen, known, crashes, resumed, doors>>

(* The intent line is appended and synced; then the dispatch leaves.     *)
Intent ==
  /\ phase = "Writing"
  /\ file' = Append(file, Line("intent", cur, TRUE))
  /\ phase' = "Running"
  /\ starts' = IF DispatchFirst THEN starts ELSE [starts EXCEPT ![cur] = @ + 1]
  /\ UNCHANGED <<lost, cur, returned, view, seen, known, issued, calls, crashes, resumed, doors>>

Return ==
  /\ phase = "Running"
  /\ returned' = returned \cup {cur}
  /\ phase' = "Ending"
  /\ UNCHANGED <<file, lost, cur, starts, view, seen, known, issued, calls, crashes, resumed, doors>>

Outcome ==
  /\ phase = "Ending"
  /\ file' = Append(file, Line("outcome", cur, TRUE))
  /\ phase' = "Idle" /\ cur' = 0
  /\ UNCHANGED <<lost, starts, returned, view, seen, known, issued, calls, crashes, resumed, doors>>

(* A crash: everything volatile is lost; a line being appended may be    *)
(* left torn.                                                              *)
Crash ==
  /\ phase # "Down" /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ \/ file' = file
     \/ phase = "Writing" /\ file' = Append(file, Line("intent", cur, FALSE))
     \/ phase = "Ending" /\ file' = Append(file, Line("outcome", cur, FALSE))
  /\ phase' = "Down" /\ cur' = 0 /\ resumed' = FALSE
  /\ up' = up \ {1} /\ lock' = IF lock = 1 THEN 0 ELSE lock
  /\ UNCHANGED <<lost, starts, returned, view, seen, known, issued, calls>>

(* The journal file is lost. *)
Lose ==
  /\ ~lost /\ phase = "Down" /\ up = {}
  /\ lost' = TRUE
  /\ UNCHANGED <<file, phase, cur, starts, returned, view, seen, known, issued,
                 calls, crashes, resumed, doors>>

(* How resume reads one id from the whole lines. *)
Judge(i) ==
  IF Line("outcome", i, TRUE) \in Whole THEN "done"
  ELSE IF Line("intent", i, TRUE) \in Whole THEN "uncertain"
  ELSE "none"

Resume ==
  /\ phase = "Down"
  /\ lock = 0 \/ NoLock
  /\ IF lost THEN UNCHANGED doors ELSE lock' = 1 /\ up' = up \cup {1}
  /\ resumed' = TRUE
  /\ known' = ~(lost /\ ~MissingIsClean)
  /\ seen' = starts
  /\ view' = [i \in Ids |-> IF lost THEN "none" ELSE Judge(i)]
  /\ \* The mutant runs every uncertain call again.
     IF RetryUncertain /\ ~lost
       THEN starts' = [i \in Ids |-> IF Judge(i) = "uncertain" THEN starts[i] + 1 ELSE starts[i]]
       ELSE UNCHANGED starts
  /\ phase' = IF lost THEN "Down" ELSE "Idle"
  /\ issued' = IF Restart THEN {} ELSE Named(Cut)
  /\ file' = IF lost THEN file ELSE Cut
  /\ UNCHANGED <<lost, cur, returned, calls, crashes>>

(* The second process opens the journal, when the lock lets it. *)
SecondOpens ==
  /\ 2 \notin up /\ ~lost
  /\ lock = 0 \/ NoLock
  /\ lock' = 2 /\ up' = up \cup {2} /\ file' = Cut
  /\ UNCHANGED <<lost, phase, cur, starts, returned, view, seen, known,
                 issued, calls, crashes, resumed>>

(* It runs one call: intent, dispatch and outcome. *)
SecondCalls ==
  /\ 2 \in up /\ calls < MaxCalls
  /\ LET i == Past(Named(file)) IN
     /\ i \in Ids
     /\ file' = file \o <<Line("intent", i, TRUE), Line("outcome", i, TRUE)>>
     /\ starts' = [starts EXCEPT ![i] = @ + 1]
     /\ returned' = returned \cup {i}
  /\ calls' = calls + 1
  /\ UNCHANGED <<lost, phase, cur, view, seen, known, issued, crashes, resumed, doors>>

(* It leaves, or is killed: the lock goes with it either way. *)
SecondEnds ==
  /\ 2 \in up
  /\ up' = up \ {2} /\ lock' = IF lock = 2 THEN 0 ELSE lock
  /\ UNCHANGED <<file, lost, phase, cur, starts, returned, view, seen, known,
                 issued, calls, crashes, resumed>>

Next == Want \/ Intent \/ Return \/ Outcome \/ Crash \/ Lose \/ Resume
        \/ SecondOpens \/ SecondCalls \/ SecondEnds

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

(* A cut line is never followed by another: only the last can be cut.     *)
OnlyLastTorn == \A n \in 1..Len(file) : file[n].whole \/ n = Len(file)

(* At most one process appends to the journal. *)
OneAppender == Cardinality(up) <= 1

(* Probe target: the second never has the journal once the first crashed.  *)
NeverSecond == ~(crashes > 0 /\ 2 \in up)

(* Probe target: no call is uncertain after a resume. Expected to be      *)
(* violated (the state is reachable).                                     *)
NoUncertain == (resumed /\ known) => \A i \in Ids : view[i] # "uncertain"

=============================================================================
