----------------------------- MODULE HarnessEdit -----------------------------
(***************************************************************************)
(* The harness's first `edit` (#455, as simplified by                      *)
(* docs/rfcs/2026-12-18-harness-direction.md, keep/simplify/defer): one    *)
(* exact, unique replacement in a file of the run's own work tree, refused *)
(* unless this session recorded a read of the file at its current digest.  *)
(* Which bytes the splice produces (exactly one occurrence, the rest       *)
(* unchanged) is the Lean kernel's (`splice::apply`); this model is the    *)
(* publication around it: the new bytes are computed from the bytes the    *)
(* model read, the digest is checked again, a temporary file is written    *)
(* and synced, and renamed over the file; a crash may come at any moment.  *)
(*                                                                         *)
(* Versions are numbers. `basis[v]` is the version an edit was computed    *)
(* from (0 for an outside edit). `Outside` lets another writer (the        *)
(* operator's editor) change the file at any moment without a lock: the   *)
(* design says the run's work tree has one writer, and the outside writer *)
(* is how this model shows what that assumption buys.                     *)
(*                                                                         *)
(* Mutants (each must fail): InPlace (the file is rewritten in place, so a *)
(* crash leaves it torn), NoRecheck (the digest is not checked again       *)
(* before the rename), SecondRead (the splice is applied to the bytes      *)
(* found at write time, which the model never read).                       *)
(* Probe WindowLoss: with an outside writer, an edit landing between the   *)
(* re-check and the rename is overwritten. The re-check narrows that       *)
(* window and cannot close it (as `KbWriteGated.probe-OutsideEdit`); the   *)
(* single-writer work tree closes it.                                      *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxEdits, MaxOutside, MaxCrashes, Outside, InPlace, NoRecheck, SecondRead

VARIABLES
  file,      \* the version on disk; 0 is a torn file
  nextVer,   \* the next version number
  basis,     \* per version: the version an agent edit was computed from; 0 outside
  sawFor,    \* per version: the version the edit's recorded read saw
  outsideV,  \* versions an outside writer made
  phase,     \* the agent's edit: "Idle", "Read", "Checked", "Temp", "Writing"
  seen,      \* the version the session's recorded read saw (0 none)
  base,      \* the version the new bytes were computed from
  lost,      \* ghost: outside versions an agent rename overwrote
  window,    \* ghost: outside versions made while an edit was between its re-check and its rename
  edits, outs, crashes

vars == <<file, nextVer, basis, sawFor, outsideV, phase, seen, base, lost, window,
          edits, outs, crashes>>

Vers == 1..(1 + MaxEdits + MaxOutside)

TypeOK ==
  /\ file \in Vers \cup {0}
  /\ phase \in {"Idle", "Read", "Checked", "Temp", "Writing"}

Init ==
  /\ file = 1 /\ nextVer = 2
  /\ basis = [v \in Vers |-> 0] /\ sawFor = [v \in Vers |-> 0] /\ outsideV = {1}
  /\ phase = "Idle" /\ seen = 0 /\ base = 0
  /\ lost = {} /\ window = {}
  /\ edits = 0 /\ outs = 0 /\ crashes = 0

(* The session reads the file; its read is recorded at that version. *)
Read ==
  /\ phase \in {"Idle", "Read"} /\ file # 0
  /\ seen' = file /\ phase' = "Read"
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, base, lost, window, edits, outs, crashes>>

(* pre-tool passed (a recorded read at the current digest); the tool      *)
(* computes the new bytes from the bytes that read saw, and checks the    *)
(* digest again.                                                           *)
Check ==
  /\ phase = "Read" /\ edits < MaxEdits
  /\ base' = IF SecondRead THEN file ELSE seen
  /\ IF NoRecheck \/ SecondRead \/ file = seen
       THEN phase' = "Checked"
       ELSE phase' = "Idle"   \* refused: read again
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, seen, lost, window, edits, outs, crashes>>

(* The temporary file is written and synced. *)
Temp ==
  /\ phase = "Checked"
  /\ phase' = IF InPlace THEN "Writing" ELSE "Temp"
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, seen, base, lost, window, edits, outs, crashes>>

(* The rename (or, for InPlace, the end of the in-place write). *)
Publish ==
  /\ phase \in {"Temp", "Writing"}
  /\ file' = nextVer /\ nextVer' = nextVer + 1
  /\ basis' = [basis EXCEPT ![nextVer] = base]
  /\ sawFor' = [sawFor EXCEPT ![nextVer] = seen]
  /\ lost' = IF file \in outsideV /\ file # base THEN lost \cup {file} ELSE lost
  /\ edits' = edits + 1
  /\ phase' = "Idle" /\ seen' = 0
  /\ UNCHANGED <<outsideV, base, window, outs, crashes>>

(* Another writer edits the file, without the lock. *)
OutsideEdit ==
  /\ Outside /\ outs < MaxOutside /\ file # 0
  /\ file' = nextVer /\ nextVer' = nextVer + 1
  /\ outsideV' = outsideV \cup {nextVer}
  /\ window' = IF phase \in {"Checked", "Temp", "Writing"} THEN window \cup {nextVer} ELSE window
  /\ outs' = outs + 1
  /\ UNCHANGED <<basis, sawFor, phase, seen, base, lost, edits, crashes>>

(* A crash: the edit in progress is gone. A rename either happened or not;*)
(* an in-place write may leave the file torn. A leftover temporary file   *)
(* is not the file.                                                        *)
Crash ==
  /\ crashes < MaxCrashes /\ phase # "Idle"
  /\ crashes' = crashes + 1
  /\ file' = IF phase = "Writing" THEN 0 ELSE file
  /\ phase' = "Idle" /\ seen' = 0
  /\ UNCHANGED <<nextVer, basis, sawFor, outsideV, base, lost, window, edits, outs>>

Next == Read \/ Check \/ Temp \/ Publish \/ OutsideEdit \/ Crash

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Properties. *)

(* The file is always one whole version, never half written. *)
NeverTorn == file # 0

(* Every agent version was computed from the version it replaced, unless *)
(* an outside writer slipped into the window after the re-check.          *)
ReplacedWhatItRead == lost \subseteq window

(* With one writer, no edit is ever lost. *)
NoLostEdit == lost = {}

(* The model never gets an edit applied to bytes it did not read: every *)
(* agent version was computed from the version its recorded read saw.   *)
SpliceOnSeen == \A v \in Vers : (v < nextVer /\ v \notin outsideV) =>
  basis[v] = sawFor[v]

=============================================================================
