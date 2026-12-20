---------------------------- MODULE SessionLedger ----------------------------
(***************************************************************************)
(* The session ledger behind `saw:` (#186, #229; RFC                       *)
(* docs/rfcs/2026-11-27-session-ledger.md).                                *)
(*                                                                         *)
(* Two hooks (two actors) append one line per event to one local file,     *)
(* each line one write with O_APPEND, so two appends never interleave.     *)
(* Compaction appends a cut line. A crash may leave the line being         *)
(* written torn: written, unparseable and never acknowledged; later        *)
(* appends follow it, so a torn line can sit mid-file. A reader judges     *)
(* `saw:` for an actor and an event as `writfold_core::account::search`    *)
(* does: met with a parseable matching line after the last parseable cut,  *)
(* otherwise unmet only when every line parsed (the ledger is `Whole`),    *)
(* otherwise unknown (`Partial`).                                          *)
(*                                                                         *)
(* `acked` is the ghost history: the lines whose write returned, in that   *)
(* order. A line a crash tore was attempted, and may have been followed    *)
(* by the call it reports, so the reader must never say it did not happen. *)
(*                                                                         *)
(* Admission (#764, RFC docs/rfcs/2026-12-19-stop-scope.md): a line is    *)
(* appended before the call it reports may run. `pending` is the calls     *)
(* a written line, torn or whole, lets run; `ran` is the calls that did.   *)
(* A stop rule's scope fact reads every line since the session began (a    *)
(* cut does not end it) and is unmet only over a ledger read whole in      *)
(* which no line answers for the call.                                      *)
(*                                                                         *)
(* Mutants: TornIsWhole reads a ledger with a torn line as whole           *)
(* (violates UnmetIsTrue and LeftOutIsTrue); IgnoreCut reads lines from    *)
(* before the last cut (violates MetIsTrue); AdmitAfterCall writes the     *)
(* line after the call, so a crash between the two leaves a call that ran  *)
(* with no line (violates LeftOutIsTrue).                                   *)
(***************************************************************************)
EXTENDS Naturals, Sequences

CONSTANTS Events, Actors, MaxLines, MaxCrashes, TornIsWhole, IgnoreCut, AdmitAfterCall

VARIABLES file, acked, crashes, pending, ran, owed

vars == <<file, acked, crashes, pending, ran, owed>>

Line(k, a, e, ok) == [k |-> k, a |-> a, e |-> e, ok |-> ok]

EventLines == {Line("event", a, e, ok) : a \in Actors, e \in Events, ok \in BOOLEAN}
CutLines == {Line("cut", "none", "none", ok) : ok \in BOOLEAN}

TypeOK ==
  /\ file \in Seq(EventLines \cup CutLines)
  /\ acked \in Seq(EventLines \cup CutLines)
  /\ crashes \in 0..MaxCrashes
  /\ pending \subseteq Actors \X Events
  /\ ran \subseteq Actors \X Events
  /\ owed \subseteq Actors \X Events

Init == file = <<>> /\ acked = <<>> /\ crashes = 0
        /\ pending = {} /\ ran = {} /\ owed = {}

Room == Len(file) < MaxLines

\* A hook's write returns: the line is whole and acknowledged.
Write(a, e) ==
  /\ Room
  /\ file' = Append(file, Line("event", a, e, TRUE))
  /\ acked' = Append(acked, Line("event", a, e, TRUE))
  /\ pending' = IF AdmitAfterCall THEN pending ELSE pending \cup {<<a, e>>}
  /\ UNCHANGED <<crashes, ran, owed>>

\* A crash during a hook's write: the line is torn and never acknowledged.
TearEvent(a, e) ==
  /\ Room /\ crashes < MaxCrashes
  /\ file' = Append(file, Line("event", a, e, FALSE))
  /\ crashes' = crashes + 1
  /\ pending' = IF AdmitAfterCall THEN pending ELSE pending \cup {<<a, e>>}
  /\ UNCHANGED <<acked, ran, owed>>

\* The call runs once its line is written (shipped), or without one
\* (AdmitAfterCall: the line is written after, if no crash comes first).
Run(a, e) ==
  /\ ~AdmitAfterCall /\ <<a, e>> \in pending
  /\ pending' = pending \ {<<a, e>>}
  /\ ran' = ran \cup {<<a, e>>}
  /\ UNCHANGED <<file, acked, crashes, owed>>

RunFirst(a, e) ==
  /\ AdmitAfterCall
  /\ ran' = ran \cup {<<a, e>>}
  /\ owed' = owed \cup {<<a, e>>}
  /\ UNCHANGED <<file, acked, crashes, pending>>

WriteLate(a, e) ==
  /\ AdmitAfterCall /\ <<a, e>> \in owed /\ Room
  /\ file' = Append(file, Line("event", a, e, TRUE))
  /\ acked' = Append(acked, Line("event", a, e, TRUE))
  /\ owed' = owed \ {<<a, e>>}
  /\ UNCHANGED <<crashes, pending, ran>>

\* A crash between the call and its line: the line is never written.
CrashBeforeLine ==
  /\ AdmitAfterCall /\ owed # {} /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ owed' = {}
  /\ UNCHANGED <<file, acked, pending, ran>>

Cut ==
  /\ Room
  /\ file' = Append(file, Line("cut", "none", "none", TRUE))
  /\ acked' = Append(acked, Line("cut", "none", "none", TRUE))
  /\ UNCHANGED <<crashes, pending, ran, owed>>

TearCut ==
  /\ Room /\ crashes < MaxCrashes
  /\ file' = Append(file, Line("cut", "none", "none", FALSE))
  /\ crashes' = crashes + 1
  /\ UNCHANGED <<acked, pending, ran, owed>>

Next ==
  \/ \E a \in Actors, e \in Events :
       Write(a, e) \/ TearEvent(a, e) \/ Run(a, e) \/ RunFirst(a, e) \/ WriteLate(a, e)
  \/ Cut \/ TearCut \/ CrashBeforeLine

Spec == Init /\ [][Next]_vars

(* ---- The reader, as `saw_fact` over `account::search` ---- *)

LastCutIn(s) ==
  LET cuts == {i \in 1..Len(s) : s[i].k = "cut" /\ s[i].ok}
  IN IF cuts = {} THEN 0 ELSE CHOOSE i \in cuts : \A j \in cuts : j <= i

From == IF IgnoreCut THEN 0 ELSE LastCutIn(file)

Whole == TornIsWhole \/ \A i \in 1..Len(file) : file[i].ok

Found(a, e) ==
  \E i \in (From + 1)..Len(file) :
    file[i].ok /\ file[i].k = "event" /\ file[i].a = a /\ file[i].e = e

Saw(a, e) ==
  IF Found(a, e) THEN "met" ELSE IF Whole THEN "unmet" ELSE "unknown"

(* ---- The stop scope, as `stop_scope` over `account::search` ---- *)

\* Every line since the session began: a cut does not end it.
ScopeFound(a, e) ==
  \E i \in 1..Len(file) :
    file[i].ok /\ file[i].k = "event" /\ file[i].a = a /\ file[i].e = e

ScopeFact(a, e) ==
  IF ScopeFound(a, e) THEN "met" ELSE IF Whole THEN "unmet" ELSE "unknown"

(* ---- What happened ---- *)

\* An acknowledged event by `a` about `e` since the last acknowledged cut.
Happened(a, e) ==
  \E j \in (LastCutIn(acked) + 1)..Len(acked) :
    acked[j].k = "event" /\ acked[j].a = a /\ acked[j].e = e

\* Attempted since the last acknowledged cut: acknowledged, or torn after
\* the last whole cut in the file.
Attempted(a, e) ==
  \/ Happened(a, e)
  \/ \E i \in (LastCutIn(file) + 1)..Len(file) :
       ~file[i].ok /\ file[i].k = "event" /\ file[i].a = a /\ file[i].e = e

(* ---- Invariants ---- *)

\* The whole lines of the file are the acknowledged writes, in order.
OrderIsAckOrder == SelectSeq(file, LAMBDA l : l.ok) = acked

\* `met` needs a witness: an acknowledged event since the last cut, by
\* that actor (`saw_met_iff`, `stale_never_meets`).
MetIsTrue == \A a \in Actors, e \in Events : Saw(a, e) = "met" => Happened(a, e)

\* `unmet` is said only of what was not even attempted since the last cut
\* (`absence_needs_whole`): a torn line keeps the answer unknown.
UnmetIsTrue == \A a \in Actors, e \in Events : Saw(a, e) = "unmet" => ~Attempted(a, e)

\* Another actor's event never meets this actor's requirement.
OwnActorOnly ==
  \A a, b \in Actors, e \in Events :
    (a # b /\ Saw(a, e) = "met") => Happened(a, e)

\* The scope fact is unmet only if no call the scope takes ran (an attempt
\* brings the rule in): a rule is left out only on a true absence.
LeftOutIsTrue == \A a \in Actors, e \in Events : ScopeFact(a, e) = "unmet" => <<a, e>> \notin ran

=============================================================================
