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
(* Turns and rewinds (#1193): a `mark` line opens a turn with a number    *)
(* never given twice and the prompt's place in the conversation; a        *)
(* `rewind` line names the mark it goes back to (0: none is held) and is   *)
(* written before the conversation is cut, so a death between the two      *)
(* leaves more owed. A torn rewind line refuses the rewind. `holds` is    *)
(* the ghost conversation: the places of the event lines whose content it  *)
(* still has. A context cut drops them and keeps the prompts, so a rewind *)
(* may go back past a cut. A rewind takes an actor's lines from the       *)
(* credit since the cut; it never takes a cut line, and the stop scope     *)
(* reads what it took.                                                    *)
(*                                                                         *)
(* Two configurations: `SessionLedger.cfg` has no turns (MaxPrompts = 0),  *)
(* two actors and two events; `SessionLedger.rewind.cfg` and the rewind    *)
(* mutants have turns, one actor and one event. Which actor's lines a      *)
(* rewind takes is tested (`ledger_turns`), not checked here.              *)
(*                                                                         *)
(* Mutants of the rewind: RewindIgnored, MissingMarkKeeps, CutBeforeLine  *)
(* and RewindDropsCut violate CreditIsHeld; ReuseNumbers violates         *)
(* NumbersUnique.                                                         *)
(*                                                                         *)
(* Mutants: TornIsWhole reads a ledger with a torn line as whole           *)
(* (violates UnmetIsTrue and LeftOutIsTrue); IgnoreCut reads lines from    *)
(* before the last cut (violates MetIsTrue); AdmitAfterCall writes the     *)
(* line after the call, so a crash between the two leaves a call that ran  *)
(* with no line (violates LeftOutIsTrue).                                   *)
(***************************************************************************)
EXTENDS Naturals, Sequences

CONSTANTS Events, Actors, MaxLines, MaxCrashes, TornIsWhole, IgnoreCut, AdmitAfterCall,
          MaxPrompts, RewindIgnored, MissingMarkKeeps, CutBeforeLine, RewindDropsCut,
          ReuseNumbers

VARIABLES file, acked, crashes, pending, ran, owed, conv, holds

vars == <<file, acked, crashes, pending, ran, owed, conv, holds>>
talk == <<conv, holds>>

\* `n` is a mark's number, or the number a rewind names (0: none); `at` is
\* a mark's prompt place.
Full(k, a, e, n, at, ok) == [k |-> k, a |-> a, e |-> e, n |-> n, at |-> at, ok |-> ok]
Line(k, a, e, ok) == Full(k, a, e, 0, 0, ok)

EventLines == {Line("event", a, e, ok) : a \in Actors, e \in Events, ok \in BOOLEAN}
CutLines == {Line("cut", "none", "none", ok) : ok \in BOOLEAN}
MarkLines == {Full("mark", a, "none", n, at, ok) :
                a \in Actors, n \in 1..MaxLines, at \in 0..MaxPrompts, ok \in BOOLEAN}
RewindLines == {Full("rewind", a, "none", n, 0, ok) :
                  a \in Actors, n \in 0..MaxLines, ok \in BOOLEAN}
AllLines == EventLines \cup CutLines \cup MarkLines \cup RewindLines

TypeOK ==
  /\ file \in Seq(AllLines)
  /\ acked \in Seq(AllLines)
  /\ conv \in [Actors -> Seq(0..MaxLines)]
  /\ holds \subseteq 1..MaxLines
  /\ crashes \in 0..MaxCrashes
  /\ pending \subseteq Actors \X Events
  /\ ran \subseteq Actors \X Events
  /\ owed \subseteq Actors \X Events

Init == file = <<>> /\ acked = <<>> /\ crashes = 0
        /\ pending = {} /\ ran = {} /\ owed = {}
        /\ conv = [a \in Actors |-> <<>>] /\ holds = {}

Room == Len(file) < MaxLines

\* A hook's write returns: the line is whole and acknowledged.
Write(a, e) ==
  /\ Room
  /\ file' = Append(file, Line("event", a, e, TRUE))
  /\ acked' = Append(acked, Line("event", a, e, TRUE))
  /\ pending' = IF AdmitAfterCall THEN pending ELSE pending \cup {<<a, e>>}
  /\ holds' = holds \cup {Len(file) + 1}
  /\ UNCHANGED <<crashes, ran, owed, conv>>

\* A crash during a hook's write: the line is torn and never acknowledged.
TearEvent(a, e) ==
  /\ Room /\ crashes < MaxCrashes
  /\ file' = Append(file, Line("event", a, e, FALSE))
  /\ crashes' = crashes + 1
  /\ pending' = IF AdmitAfterCall THEN pending ELSE pending \cup {<<a, e>>}
  /\ holds' = holds \cup {Len(file) + 1}
  /\ UNCHANGED <<acked, ran, owed, conv>>

\* The call runs once its line is written (shipped), or without one
\* (AdmitAfterCall: the line is written after, if no crash comes first).
Run(a, e) ==
  /\ ~AdmitAfterCall /\ <<a, e>> \in pending
  /\ pending' = pending \ {<<a, e>>}
  /\ ran' = ran \cup {<<a, e>>}
  /\ UNCHANGED <<file, acked, crashes, owed, talk>>

RunFirst(a, e) ==
  /\ AdmitAfterCall
  /\ ran' = ran \cup {<<a, e>>}
  /\ owed' = owed \cup {<<a, e>>}
  /\ UNCHANGED <<file, acked, crashes, pending, talk>>

WriteLate(a, e) ==
  /\ AdmitAfterCall /\ <<a, e>> \in owed /\ Room
  /\ file' = Append(file, Line("event", a, e, TRUE))
  /\ acked' = Append(acked, Line("event", a, e, TRUE))
  /\ owed' = owed \ {<<a, e>>}
  /\ holds' = holds \cup {Len(file) + 1}
  /\ UNCHANGED <<crashes, pending, ran, conv>>

\* A crash between the call and its line: the line is never written.
CrashBeforeLine ==
  /\ AdmitAfterCall /\ owed # {} /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ owed' = {}
  /\ UNCHANGED <<file, acked, pending, ran, talk>>

Cut ==
  /\ Room
  /\ file' = Append(file, Line("cut", "none", "none", TRUE))
  /\ acked' = Append(acked, Line("cut", "none", "none", TRUE))
  /\ holds' = {}
  /\ UNCHANGED <<crashes, pending, ran, owed, conv>>

TearCut ==
  /\ Room /\ crashes < MaxCrashes
  /\ file' = Append(file, Line("cut", "none", "none", FALSE))
  /\ crashes' = crashes + 1
  /\ UNCHANGED <<acked, pending, ran, owed, talk>>

(* ---- Turns and rewinds ---- *)

RECURSIVE TakenUpTo(_)
\* The places a rewind among the first `i` lines took back.
TakenUpTo(i) ==
  IF i = 0 THEN {}
  ELSE LET t == TakenUpTo(i - 1)
           l == file[i]
       IN IF ~l.ok \/ l.k # "rewind" \/ RewindIgnored THEN t
          ELSE LET m == {j \in 1..(i - 1) :
                           /\ file[j].ok /\ file[j].k = "mark" /\ file[j].a = l.a
                           /\ file[j].n = l.n /\ j \notin t}
                   from == IF m # {} THEN CHOOSE j \in m : \A k \in m : j <= k
                           ELSE IF MissingMarkKeeps THEN i ELSE 1
               IN t \cup {j \in from..i :
                             \/ file[j].a = l.a
                             \/ RewindDropsCut /\ file[j].k = "cut"}

Taken == TakenUpTo(Len(file))

Numbers == {file[i].n : i \in {j \in 1..Len(file) : file[j].ok /\ file[j].k = "mark"}}
NextNumber == IF Numbers = {} THEN 1
              ELSE 1 + CHOOSE n \in Numbers : \A m \in Numbers : m <= n

\* A turn opens: its mark, whole or torn, then the prompt.
Prompt(a, ok) ==
  /\ Room /\ Len(conv[a]) < MaxPrompts
  /\ ok \/ crashes < MaxCrashes
  /\ LET at == Len(conv[a])
         line == Full("mark", a, "none", IF ReuseNumbers THEN at + 1 ELSE NextNumber, at, ok)
     IN /\ file' = Append(file, line)
        /\ acked' = IF ok THEN Append(acked, line) ELSE acked
  /\ crashes' = IF ok THEN crashes ELSE crashes + 1
  /\ conv' = [conv EXCEPT ![a] = Append(@, Len(file))]
  /\ UNCHANGED <<pending, ran, owed, holds>>

\* A prompt its site refuses leaves a mark and no prompt: two marks may
\* then say the same place, and the first held one is named.
Refused(a) ==
  /\ Room /\ Len(conv[a]) < MaxPrompts
  /\ LET line == Full("mark", a, "none", NextNumber, Len(conv[a]), TRUE)
     IN /\ file' = Append(file, line)
        /\ acked' = Append(acked, line)
  /\ UNCHANGED <<crashes, pending, ran, owed, talk>>

\* What the conversation loses going back to prompt `p` (from 1) of `a`.
Leaves(a, p) ==
  /\ holds' = {i \in holds : i <= conv[a][p] \/ file[i].a # a}
  /\ conv' = [conv EXCEPT ![a] = SubSeq(@, 1, p - 1)]

Names(a, at) ==
  LET m == {j \in 1..Len(file) :
              /\ file[j].ok /\ file[j].k = "mark" /\ file[j].a = a
              /\ file[j].at = at /\ j \notin Taken}
  IN IF m = {} THEN 0 ELSE file[CHOOSE j \in m : \A k \in m : j <= k].n

\* The line is written; the conversation is cut, or the process dies first.
Rewind(a, p, done) ==
  /\ Room /\ p \in 1..Len(conv[a])
  /\ done \/ crashes < MaxCrashes
  /\ LET line == Full("rewind", a, "none", Names(a, p - 1), 0, TRUE)
     IN /\ file' = Append(file, line)
        /\ acked' = Append(acked, line)
  /\ IF done THEN Leaves(a, p) /\ UNCHANGED crashes
             ELSE crashes' = crashes + 1 /\ UNCHANGED talk
  /\ UNCHANGED <<pending, ran, owed>>

\* A torn rewind line refuses the rewind (CutBeforeLine: the conversation
\* was cut already).
TearRewind(a, p) ==
  /\ Room /\ p \in 1..Len(conv[a]) /\ crashes < MaxCrashes
  /\ file' = Append(file, Full("rewind", a, "none", Names(a, p - 1), 0, FALSE))
  /\ crashes' = crashes + 1
  /\ IF CutBeforeLine THEN Leaves(a, p) ELSE UNCHANGED talk
  /\ UNCHANGED <<acked, pending, ran, owed>>

Turns ==
  \E a \in Actors :
    \/ \E ok \in BOOLEAN : Prompt(a, ok)
    \/ Refused(a)
    \/ \E p \in 1..MaxPrompts : Rewind(a, p, TRUE) \/ Rewind(a, p, FALSE) \/ TearRewind(a, p)

Next ==
  \/ \E a \in Actors, e \in Events :
       Write(a, e) \/ TearEvent(a, e) \/ Run(a, e) \/ RunFirst(a, e) \/ WriteLate(a, e)
  \/ Cut \/ TearCut \/ CrashBeforeLine \/ Turns

Spec == Init /\ [][Next]_vars

(* ---- The reader, as `saw_fact` over `account::search` ---- *)

LastCutIn(s) ==
  LET cuts == {i \in 1..Len(s) : s[i].k = "cut" /\ s[i].ok}
  IN IF cuts = {} THEN 0 ELSE CHOOSE i \in cuts : \A j \in cuts : j <= i

FileCut ==
  LET cuts == {i \in 1..Len(file) : file[i].k = "cut" /\ file[i].ok /\ i \notin Taken}
  IN IF cuts = {} THEN 0 ELSE CHOOSE i \in cuts : \A j \in cuts : j <= i

From == IF IgnoreCut THEN 0 ELSE FileCut

Credited(i) == i > From /\ file[i].ok /\ file[i].k = "event" /\ i \notin Taken

Whole == TornIsWhole \/ \A i \in 1..Len(file) : file[i].ok

Found(a, e) ==
  \E i \in 1..Len(file) : Credited(i) /\ file[i].a = a /\ file[i].e = e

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
UnmetIsTrue ==
  \A a \in Actors, e \in Events :
    Saw(a, e) = "unmet" =>
      /\ Taken = {} => ~Attempted(a, e)
      /\ \A i \in (LastCutIn(file) + 1)..Len(file) :
           (file[i].k = "event" /\ file[i].a = a /\ file[i].e = e) => i \in Taken

\* A credited line is one the conversation still holds: no rewind, no lost
\* mark and no death leaves more credit than the model can answer for.
CreditIsHeld == \A i \in 1..Len(file) : Credited(i) => i \in holds

\* A number names one turn, among the lines a reader can read: a torn mark's
\* number is read by nobody.
NumbersUnique ==
  \A i, j \in 1..Len(file) :
    ( /\ file[i].ok /\ file[i].k = "mark" /\ file[j].ok /\ file[j].k = "mark"
      /\ file[i].n = file[j].n ) => i = j

\* Another actor's event never meets this actor's requirement.
OwnActorOnly ==
  \A a, b \in Actors, e \in Events :
    (a # b /\ Saw(a, e) = "met") => Happened(a, e)

\* The scope fact is unmet only if no call the scope takes ran (an attempt
\* brings the rule in): a rule is left out only on a true absence.
LeftOutIsTrue == \A a \in Actors, e \in Events : ScopeFact(a, e) = "unmet" => <<a, e>> \notin ran

=============================================================================
