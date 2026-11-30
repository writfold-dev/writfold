---------------------------- MODULE RunKey ----------------------------
(***************************************************************************)
(* The run a key names (#241, RFC 2026-11-29-run-records).                 *)
(*                                                                         *)
(* `checkpoint --new-run --key K` opens a run for K, or continues the one  *)
(* open run that carries K. Two writers in one clone race on one key; each *)
(* takes the KB write lock, counts the open runs carrying K, and then      *)
(* creates (a staged directory, then a rename into runs/), continues, or   *)
(* refuses. A writer may crash between any two of those steps: the lock is *)
(* reclaimed and a staged directory is never a run. A second clone may     *)
(* have opened its own run for K; `Merge` brings it here.                  *)
(*                                                                         *)
(* OneOpenPerKeyPerClone: this clone never opens a second run for a key    *)
(* that already has an open one. NeverChoosesBetweenTwo: a writer          *)
(* continues a run only when its count, under the lock, found exactly one  *)
(* (law R, `runs::keyed`), and no writer of this clone has made a second.  *)
(* After a merge leaves two open runs, a later count is two and `keyed`    *)
(* refuses (proved of the kernel). A merge that lands between a writer's  *)
(* and its continue is outside the lock: TLC finds it, and it leaves two   *)
(* open runs that the next count reports; it is not prevented.            *)
(*                                                                         *)
(* NoRecheck = TRUE counts before taking the lock (the mutant): it must    *)
(* violate OneOpenPerKeyPerClone.                                          *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Writers, MaxCrashes, NoRecheck

VARIABLES
  runs,     \* the open runs carrying K in this clone: [id, origin]
  lock,     \* the writer holding the KB write lock, or "none"
  pc,       \* each writer's place
  seen,     \* the count each writer read
  staged,   \* writers with a staged run directory
  crashes,  \* crashes so far
  merged,   \* whether the other clone's run was merged
  chose     \* for each writer that continued: how many runs of this clone carried K then

vars == <<runs, lock, pc, seen, staged, crashes, merged, chose>>

Places == {"idle", "counted", "locked", "ready", "staged", "done"}

Open == Cardinality(runs)
Local == {r \in runs : r.origin = "here"}

TypeOK ==
  /\ pc \in [Writers -> Places]
  /\ seen \in [Writers -> 0..3]
  /\ lock \in Writers \cup {"none"}
  /\ staged \subseteq Writers
  /\ crashes \in 0..MaxCrashes
  /\ merged \in BOOLEAN

Init ==
  /\ runs = {}
  /\ lock = "none"
  /\ pc = [w \in Writers |-> "idle"]
  /\ seen = [w \in Writers |-> 0]
  /\ staged = {}
  /\ crashes = 0
  /\ merged = FALSE
  /\ chose = [w \in Writers |-> 0]

\* The mutant reads the open runs before it holds the lock.
CountEarly(w) ==
  /\ NoRecheck
  /\ pc[w] = "idle"
  /\ seen' = [seen EXCEPT ![w] = Open]
  /\ pc' = [pc EXCEPT ![w] = "counted"]
  /\ UNCHANGED <<runs, lock, staged, crashes, merged, chose>>

Lock(w) ==
  /\ lock = "none"
  /\ \/ /\ ~NoRecheck /\ pc[w] = "idle"
     \/ /\ NoRecheck /\ pc[w] = "counted"
  /\ lock' = w
  /\ pc' = [pc EXCEPT ![w] = IF NoRecheck THEN "ready" ELSE "locked"]
  /\ UNCHANGED <<runs, seen, staged, crashes, merged, chose>>

\* As shipped: the count is taken under the lock.
Count(w) ==
  /\ pc[w] = "locked"
  /\ seen' = [seen EXCEPT ![w] = Open]
  /\ pc' = [pc EXCEPT ![w] = "ready"]
  /\ UNCHANGED <<runs, lock, staged, crashes, merged, chose>>

Release(w) == lock' = "none" /\ pc' = [pc EXCEPT ![w] = "done"]

\* runs::keyed: none -> create, one -> continue, more -> refuse.
Decide(w) ==
  /\ pc[w] = "ready"
  /\ \/ /\ seen[w] = 0
        /\ staged' = staged \cup {w}
        /\ pc' = [pc EXCEPT ![w] = "staged"]
        /\ UNCHANGED <<runs, lock, seen, crashes, merged, chose>>
     \/ /\ seen[w] = 1
        /\ chose' = [chose EXCEPT ![w] = Cardinality(Local)]
        /\ Release(w)
        /\ UNCHANGED <<runs, seen, staged, crashes, merged>>
     \/ /\ seen[w] > 1
        /\ Release(w)
        /\ UNCHANGED <<runs, seen, staged, crashes, merged, chose>>

\* The rename publishes the staged directory as a run.
Rename(w) ==
  /\ pc[w] = "staged"
  /\ runs' = runs \cup {[id |-> w, origin |-> "here"]}
  /\ staged' = staged \ {w}
  /\ Release(w)
  /\ UNCHANGED <<seen, crashes, merged, chose>>

\* A crash anywhere between the lock and the rename: the lock is reclaimed,
\* the staged directory is left behind and never read as a run, the writer
\* starts again.
Crash(w) ==
  /\ crashes < MaxCrashes
  /\ pc[w] \in {"counted", "locked", "ready", "staged"}
  /\ crashes' = crashes + 1
  /\ lock' = IF lock = w THEN "none" ELSE lock
  /\ staged' = staged \ {w}
  /\ pc' = [pc EXCEPT ![w] = "idle"]
  /\ UNCHANGED <<runs, seen, merged, chose>>

\* The other clone's run for the same key arrives by a merge.
Merge ==
  /\ ~merged
  /\ merged' = TRUE
  /\ runs' = runs \cup {[id |-> "other", origin |-> "there"]}
  /\ UNCHANGED <<lock, pc, seen, staged, crashes, chose>>

Next ==
  \/ Merge
  \/ \E w \in Writers :
       CountEarly(w) \/ Lock(w) \/ Count(w) \/ Decide(w) \/ Rename(w) \/ Crash(w)

Spec == Init /\ [][Next]_vars

OneOpenPerKeyPerClone == Cardinality(Local) <= 1

NeverChoosesBetweenTwo == \A w \in Writers : chose[w] \in {0, 1}

=============================================================================
