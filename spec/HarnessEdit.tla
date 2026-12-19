----------------------------- MODULE HarnessEdit -----------------------------
(***************************************************************************)
(* The harness's first `edit` (#455, as simplified by                      *)
(* docs/rfcs/2026-12-18-harness-direction.md, keep/simplify/defer): one    *)
(* exact, unique replacement in a file of the run's own work tree, refused *)
(* unless this session recorded a read of the file at its current digest.  *)
(* Which bytes the splice produces (exactly one occurrence, the rest       *)
(* unchanged) is the Lean kernel's (`splice::batch::apply_all`); this model is the    *)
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
(*                                                                         *)
(* The create step (#535, `splice::batch::create`): a new file is written  *)
(* to a temporary file beside it and linked into place under its name,    *)
(* which fails when the name is taken. `slot` is the path: "Absent",      *)
(* "Whole" or "Torn". Another creator (`Outside`) may fill the slot at any *)
(* moment. A crash leaves no file or the whole file. Mutants (each must   *)
(* fail): InPlaceCreate (the file is written under its own name, so a     *)
(* crash leaves it torn), Rename (the temporary file is renamed over the  *)
(* name, which replaces a file another writer made).                       *)
(* Probe WindowLoss: with an outside writer, an edit landing between the   *)
(* re-check and the rename is overwritten. The re-check narrows that       *)
(* window and cannot close it (as `KbWriteGated.probe-OutsideEdit`); the   *)
(* single-writer work tree closes it.                                      *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxEdits, MaxOutside, MaxCrashes, Outside, InPlace, NoRecheck, SecondRead,
  InPlaceCreate, Rename, NAgents, SharedSeen

VARIABLES
  file,      \* the version on disk; 0 is a torn file
  nextVer,   \* the next version number
  basis,     \* per version: the version an agent edit was computed from; 0 outside
  sawFor,    \* per version: the version the edit's recorded read saw
  outsideV,  \* versions an outside writer made
  phase,     \* per agent, its edit: "Idle", "Read", "Checked", "Temp", "Writing"
  seen,      \* per agent: the version the witness for its edit records (0 none)
  got,       \* per agent: the version its own model read (0 none)
  base,      \* per agent: the version the new bytes were computed from
  lost,      \* ghost: outside versions an agent rename overwrote
  window,    \* ghost: outside versions made while an edit was between its re-check and its rename
  edits, outs, crashes,
  slot,      \* a path for a new file: "Absent", "Whole" or "Torn"
  cphase,    \* the create: "Idle", "Temp" (written and synced beside the name) or "Writing"
  clobbered, \* ghost: a file another writer made was replaced by a create
  creates

vars == <<file, nextVer, basis, sawFor, outsideV, phase, seen, got, base, lost, window,
          edits, outs, crashes, slot, cphase, clobbered, creates>>

Vers == 1..(1 + MaxEdits + MaxOutside)
Ag == 1..NAgents

TypeOK ==
  /\ file \in Vers \cup {0}
  /\ phase \in [Ag -> {"Idle", "Read", "Checked", "Temp", "Writing"}]
  /\ slot \in {"Absent", "Whole", "Torn"}
  /\ cphase \in {"Idle", "Temp", "Writing"}

Init ==
  /\ file = 1 /\ nextVer = 2
  /\ basis = [v \in Vers |-> 0] /\ sawFor = [v \in Vers |-> 0] /\ outsideV = {1}
  /\ phase = [a \in Ag |-> "Idle"] /\ seen = [a \in Ag |-> 0]
  /\ got = [a \in Ag |-> 0] /\ base = [a \in Ag |-> 0]
  /\ lost = {} /\ window = {}
  /\ edits = 0 /\ outs = 0 /\ crashes = 0
  /\ slot = "Absent" /\ cphase = "Idle" /\ clobbered = FALSE /\ creates = 0

(* An agent reads the file; its read is recorded at that version. With a *)
(* witness per agent (the design, #526) the record is its own; SharedSeen *)
(* is the mutant where one record serves every agent of the session.      *)
Read(a) ==
  /\ phase[a] \in {"Idle", "Read"} /\ file # 0
  /\ got' = [got EXCEPT ![a] = file]
  /\ seen' = IF SharedSeen THEN [b \in Ag |-> file] ELSE [seen EXCEPT ![a] = file]
  /\ phase' = [phase EXCEPT ![a] = "Read"]
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, base, lost, window, edits, outs, crashes, slot, cphase, clobbered, creates>>

(* pre-tool passed (a recorded read at the current digest: the agent's    *)
(* own, or with SharedSeen a sibling's); the tool computes the new bytes  *)
(* from the bytes the agent's own read saw, and checks the digest again.  *)
Check(a) ==
  /\ \/ phase[a] = "Read"
     \/ phase[a] = "Idle" /\ seen[a] # 0 /\ seen[a] = file
  /\ edits < MaxEdits
  /\ base' = [base EXCEPT ![a] = IF SecondRead THEN file ELSE got[a]]
  /\ IF NoRecheck \/ SecondRead \/ file = seen[a]
       THEN phase' = [phase EXCEPT ![a] = "Checked"]
       ELSE phase' = [phase EXCEPT ![a] = "Idle"]   \* refused: read again
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, seen, got, lost, window, edits, outs, crashes, slot, cphase, clobbered, creates>>

(* The temporary file is written and synced. *)
Temp(a) ==
  /\ phase[a] = "Checked"
  /\ phase' = [phase EXCEPT ![a] = IF InPlace THEN "Writing" ELSE "Temp"]
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, seen, got, base, lost, window, edits, outs, crashes, slot, cphase, clobbered, creates>>

(* The rename (or, for InPlace, the end of the in-place write). Every     *)
(* record of the file is spent: its write generation moved.               *)
Publish(a) ==
  /\ phase[a] \in {"Temp", "Writing"}
  /\ file' = nextVer /\ nextVer' = nextVer + 1
  /\ basis' = [basis EXCEPT ![nextVer] = base[a]]
  /\ sawFor' = [sawFor EXCEPT ![nextVer] = got[a]]
  /\ lost' = IF file \in outsideV /\ file # base[a] THEN lost \cup {file} ELSE lost
  /\ edits' = edits + 1
  /\ phase' = [phase EXCEPT ![a] = "Idle"]
  /\ seen' = [b \in Ag |-> 0] /\ got' = [got EXCEPT ![a] = 0]
  /\ UNCHANGED <<outsideV, base, window, outs, crashes, slot, cphase, clobbered, creates>>

(* Another writer edits the file, without the lock. *)
OutsideEdit ==
  /\ Outside /\ outs < MaxOutside /\ file # 0
  /\ file' = nextVer /\ nextVer' = nextVer + 1
  /\ outsideV' = outsideV \cup {nextVer}
  /\ window' = IF \E a \in Ag : phase[a] \in {"Checked", "Temp", "Writing"} THEN window \cup {nextVer} ELSE window
  /\ outs' = outs + 1
  /\ UNCHANGED <<basis, sawFor, phase, seen, got, base, lost, edits, crashes, slot, cphase, clobbered, creates>>

(* A crash: every edit in progress is gone. A rename either happened or   *)
(* not; an in-place write may leave the file torn. A leftover temporary   *)
(* file is not the file.                                                   *)
Crash ==
  /\ crashes < MaxCrashes /\ \E a \in Ag : phase[a] # "Idle"
  /\ crashes' = crashes + 1
  /\ file' = IF \E a \in Ag : phase[a] = "Writing" THEN 0 ELSE file
  /\ phase' = [a \in Ag |-> "Idle"] /\ seen' = [a \in Ag |-> 0] /\ got' = [a \in Ag |-> 0]
  /\ UNCHANGED <<nextVer, basis, sawFor, outsideV, base, lost, window, edits, outs, slot, cphase, clobbered, creates>>

(* A create starts: the new bytes go to a temporary file beside the name  *)
(* and are synced (InPlaceCreate: they are written under the name itself).*)
CreateStart ==
  /\ cphase = "Idle" /\ creates < MaxEdits
  /\ cphase' = IF InPlaceCreate THEN "Writing" ELSE "Temp"
  /\ slot' = IF InPlaceCreate /\ slot = "Absent" THEN "Torn" ELSE slot
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, phase, seen, got, base, lost, window,
                 edits, outs, crashes, clobbered, creates>>

(* The temporary file is linked in under the name. The link fails when    *)
(* the name is taken, and the create is refused (nothing is replaced). A  *)
(* rename (the Rename mutant) replaces what is there.                      *)
CreateLink ==
  /\ cphase \in {"Temp", "Writing"}
  /\ IF InPlaceCreate
       THEN slot' = "Whole" /\ clobbered' = clobbered
       ELSE IF slot = "Absent"
              THEN slot' = "Whole" /\ clobbered' = clobbered
              ELSE IF Rename
                     THEN slot' = "Whole" /\ clobbered' = TRUE
                     ELSE slot' = slot /\ clobbered' = clobbered
  /\ cphase' = "Idle" /\ creates' = creates + 1
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, phase, seen, got, base, lost, window,
                 edits, outs, crashes>>

(* Another writer makes the file at that name, without the lock. *)
OutsideCreate ==
  /\ Outside /\ slot = "Absent" /\ outs < MaxOutside
  /\ slot' = "Whole" /\ outs' = outs + 1
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, phase, seen, got, base, lost, window,
                 edits, crashes, cphase, clobbered, creates>>

(* A crash in a create: a temporary file is not the file; an in-place     *)
(* write may leave the file torn.                                          *)
CreateCrash ==
  /\ crashes < MaxCrashes /\ cphase # "Idle"
  /\ crashes' = crashes + 1
  /\ cphase' = "Idle"
  /\ UNCHANGED <<file, nextVer, basis, sawFor, outsideV, phase, seen, got, base, lost, window,
                 edits, outs, slot, clobbered, creates>>

Next == (\E a \in Ag : Read(a) \/ Check(a) \/ Temp(a) \/ Publish(a)) \/ OutsideEdit \/ Crash
        \/ CreateStart \/ CreateLink \/ OutsideCreate \/ CreateCrash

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

(* Per agent (#526): every agent version was computed from bytes that  *)
(* agent itself read; a sibling's read never licenses another's edit.   *)
OwnRead == \A v \in Vers : (v < nextVer /\ v \notin outsideV) => basis[v] # 0


(* A create never leaves a torn file: the name holds nothing or a whole file. *)
CreateNeverTorn == slot # "Torn"

(* A create never replaces a file another writer made. *)
CreateNeverOverwrites == ~clobbered

=============================================================================
