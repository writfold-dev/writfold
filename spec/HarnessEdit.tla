----------------------------- MODULE HarnessEdit -----------------------------
(***************************************************************************)
(* The harness's `edit`, restated: a draft                                 *)
(* (docs/rfcs/2026-12-18-harness-effect-kernels.md, amendment of           *)
(* 26 December 2026). When the kernel lands this replaces                  *)
(* spec/HarnessEdit.tla.                                                   *)
(*                                                                         *)
(* An edit needed a recorded read of the file first. It needs none now.    *)
(* The call names the bytes it replaces; the tool reads the file, finds    *)
(* them at the one place where they stand, computes the new bytes from the *)
(* bytes it read, checks the digest again, writes a temporary file, syncs  *)
(* it and renames it over the file. Which bytes the splice produces is the *)
(* Lean kernel's (`splice::batch::apply_all`); here the file is two places *)
(* that each hold a value, a `before` is a value, and it occurs once when  *)
(* exactly one place holds it.                                             *)
(*                                                                         *)
(* What is left of the read rule is the view. An agent holds a view of the *)
(* file once it read it, wrote it, or its own command was reported to have *)
(* changed it: the version the file had then. An agent with a view edits   *)
(* only that version. With no view it edits what is there. `seen` is the   *)
(* harness's record of the view. What is true of the agent is kept apart   *)
(* from it, in two parts: `got` is the version the agent last read or      *)
(* wrote, the picture its context holds; `cmdv` is the version its own     *)
(* command left, when that command began on a file the agent knew (its     *)
(* picture, or what an earlier such command left) or when it knew none. A  *)
(* command that began on a file changed behind the agent's back leaves     *)
(* nothing the agent knows. A crash and a context cut take neither away.   *)
(* A context cut changes no view.                                          *)
(*                                                                         *)
(* A view has three values: none (0: the harness has told this agent       *)
(* nothing about the file), `Lost` (the harness is not sure what the agent *)
(* holds; never current) and a version. A crash takes the record with the  *)
(* process, and nothing that is written down says which files an agent was *)
(* told about: so after a resume every agent's view is `Lost`, of a file   *)
(* it never touched too, and it reads again. A rewind takes the agent's    *)
(* context back to an earlier one, which holds an older picture of the     *)
(* file or none: its view is `Lost` as well.                               *)
(*                                                                         *)
(* One call runs at a time. The session's driver takes one call from its   *)
(* queue and waits for it to end before it applies the next event          *)
(* (`Driver::pump_beside` in crates/writfold-harness/src/drive.rs), and    *)
(* that holds for every agent of the session: a child is an entry in the   *)
(* engine's map and not a thread. So no read, command or edit of one agent *)
(* starts while an edit of another is between its first read and its       *)
(* rename. `Free(a)` is that; `Interleave` is the mutant without it. What  *)
(* the driver cannot hold back is a writer outside the session.            *)
(*                                                                         *)
(* `Outside` lets another writer change the file at any moment without a   *)
(* lock. A command of an agent may change the file too; its result names   *)
(* the file, and that renews the view of the agent that ran it and of no   *)
(* other. A command that was not contained cannot be told from another     *)
(* program writing while it ran, and its result says so; `hidden` holds    *)
(* the versions that were in truth another program's.                      *)
(*                                                                         *)
(* Mutants (each must fail):                                               *)
(*   InPlace         the file is rewritten in place: a crash leaves it torn*)
(*   NoRecheck       the digest is not checked again before the rename     *)
(*   SecondRead      the place found in the bytes read first is replaced   *)
(*                   in the bytes found at the second check                *)
(*   FirstOfMany     a `before` that occurs twice is replaced at the first *)
(*   StaleAsNone     a view of another version is taken for no view: the   *)
(*                   one occurrence is enough                              *)
(*   SharedSeen      one record of views serves every agent                *)
(*   Interleave      two agents' calls run at once: one edit's rename      *)
(*                   replaces what the other wrote after its second check  *)
(*   ForgetOnResume  a crash leaves no view where it should leave `Lost`   *)
(*   RewindKeeps     a rewind leaves the view as it was                    *)
(*   RewindForgets   a rewind leaves no view                               *)
(*   CommandMendsLost   the agent's command renews a view that was lost    *)
(*   CommandMendsStale  the agent's command renews a view that was stale   *)
(*   CutForgets      a context cut drops the view                          *)
(*   InPlaceCreate, Rename   as before, for a new file                     *)
(*                                                                         *)
(* Probes (each reaches the state its name denies):                        *)
(*   WindowLoss   with an outside writer, an edit landing between the      *)
(*                second check and the rename is overwritten. The check    *)
(*                narrows that window and cannot close it; the             *)
(*                single-writer work tree closes it.                       *)
(*   NoRead       an edit applies for an agent that never read the file    *)
(*   BesideEdit   an edit applies, with no refusal, to a version another   *)
(*                program wrote while the agent's own uncontained command  *)
(*                ran: the price of a command that is not contained        *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxEdits, MaxOutside, MaxCmds, MaxCrashes, MaxRewinds, Outside, NAgents,
  InPlace, NoRecheck, SecondRead, FirstOfMany, StaleAsNone, SharedSeen,
  ForgetOnResume, CutForgets, Interleave, RewindKeeps, RewindForgets, CommandMendsLost,
  CommandMendsStale, InPlaceCreate, Rename

VARIABLES
  file,      \* the version on disk; 0 is a torn file
  text,      \* its content: a value at each place
  nextVer,   \* the next version number
  outsideV,  \* versions an outside writer made
  hidden,    \* versions another program made while an agent's command ran
  phase,     \* per agent, its edit: "Idle", "Matched", "Checked", "Temp", "Writing"
  seen,      \* per agent: the harness's record of its view (0 none, Lost)
  got,       \* per agent: the version it last read or wrote: what its context holds of the file (0 none)
  cmdv,      \* per agent: the version its own command left, begun on a file it knew or on none it knew (0 none)
  base,      \* per agent: the version the new bytes are computed from
  baseText,  \* per agent: that version's content
  named,     \* per agent: the value its call names
  newval,    \* per agent: the value its call puts there
  at,        \* per agent: the place where the tool found the value
  had,       \* per agent: `got` when the call was made
  hadc,      \* per agent: `cmdv` when the call was made
  lost,      \* ghost: versions an edit's rename replaced that it was not computed from
  window,    \* ghost: outside versions made while an edit was between its second check and its rename
  wrong,     \* ghost: an edit replaced something other than the one occurrence of what it named
  untrue,    \* ghost: an edit applied to a version other than the one its agent's context had
  unread,    \* ghost: an edit applied for an agent whose context never had the file
  beside,    \* ghost: an edit applied to a version another program wrote while a command ran
  edits, outs, cmds, crashes,
  cut,       \* a context cut has happened
  rewinds,   \* rewinds so far
  slot,      \* a path for a new file: "Absent", "Whole" or "Torn"
  cphase,    \* the create: "Idle", "Temp" (written and synced beside the name) or "Writing"
  clobbered, \* ghost: a file another writer made was replaced by a create
  creates

editVars == <<file, text, nextVer, outsideV, hidden, phase, seen, got, base, baseText, named,
             newval, at, had, lost, window, wrong, untrue, unread, beside, edits, outs, cmds,
             crashes, cut, rewinds, cmdv, hadc>>
vars == <<editVars, slot, cphase, clobbered, creates>>

Vers == 1..(1 + MaxEdits + MaxOutside + MaxCmds)
Ag == 1..NAgents
Places == 1..2
Vals == 0..2
Texts == [Places -> Vals]
Lost == 99
Start == [p \in Places |-> p - 1]

TypeOK ==
  /\ file \in Vers \cup {0}
  /\ text \in Texts
  /\ phase \in [Ag -> {"Idle", "Matched", "Checked", "Temp", "Writing"}]
  /\ seen \in [Ag -> Vers \cup {0, Lost}]
  /\ slot \in {"Absent", "Whole", "Torn"}
  /\ cphase \in {"Idle", "Temp", "Writing"}

Init ==
  /\ file = 1 /\ text = Start /\ nextVer = 2
  /\ outsideV = {1} /\ hidden = {}
  /\ phase = [a \in Ag |-> "Idle"] /\ seen = [a \in Ag |-> 0]
  /\ got = [a \in Ag |-> 0] /\ base = [a \in Ag |-> 0]
  /\ baseText = [a \in Ag |-> Start]
  /\ named = [a \in Ag |-> 0] /\ newval = [a \in Ag |-> 0]
  /\ at = [a \in Ag |-> 1] /\ had = [a \in Ag |-> 0]
  /\ cmdv = [a \in Ag |-> 0] /\ hadc = [a \in Ag |-> 0]
  /\ lost = {} /\ window = {} /\ wrong = FALSE
  /\ untrue = FALSE /\ unread = FALSE /\ beside = FALSE
  /\ edits = 0 /\ outs = 0 /\ cmds = 0 /\ crashes = 0 /\ cut = FALSE /\ rewinds = 0
  /\ slot = "Absent" /\ cphase = "Idle" /\ clobbered = FALSE /\ creates = 0

(* The view of agent `a` becomes version `v`. With a record per agent (the *)
(* design, #526) it is its own; SharedSeen is the mutant where one record  *)
(* serves every agent of the session.                                      *)
Renewed(a, v) == IF SharedSeen THEN [b \in Ag |-> v] ELSE [seen EXCEPT ![a] = v]

(* One call at a time: no call of `a` starts while another agent's edit is *)
(* in progress.                                                            *)
Free(a) == Interleave \/ \A b \in Ag \ {a} : phase[b] = "Idle"

(* What is true: the file is one the agent knows, or it knows none. *)
Knew(a) == file = got[a] \/ file = cmdv[a] \/ (got[a] = 0 /\ cmdv[a] = 0)

(* An edit ended: what its call held is of no further use. *)
Forget(a) ==
  /\ base' = [base EXCEPT ![a] = 0] /\ baseText' = [baseText EXCEPT ![a] = Start]
  /\ named' = [named EXCEPT ![a] = 0] /\ newval' = [newval EXCEPT ![a] = 0]
  /\ at' = [at EXCEPT ![a] = 1] /\ had' = [had EXCEPT ![a] = 0]
  /\ hadc' = [hadc EXCEPT ![a] = 0]

(* An agent reads the file: that is its view. *)
Read(a) ==
  /\ phase[a] = "Idle" /\ file # 0 /\ Free(a)
  /\ got' = [got EXCEPT ![a] = file] /\ cmdv' = [cmdv EXCEPT ![a] = 0]
  /\ seen' = Renewed(a, file)
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, phase, base, baseText, named, newval,
                 at, had, lost, window, wrong, untrue, unread, beside, edits, outs, cmds,
                 crashes, cut, slot, cphase, clobbered, creates, rewinds, hadc>>

(* A command of the agent changes the file, or another program does while  *)
(* the command runs and the command was not contained. Its result names    *)
(* the file. In truth the agent then knows what the command left only if   *)
(* the command began on a file it knew, or it knew none (`Knew`). The      *)
(* harness renews the agent's view only where it had none, or had one that *)
(* was of the file when the command began. A view that was lost stays lost *)
(* and one that was stale stays stale: only a read mends them              *)
(* (CommandMendsLost, CommandMendsStale: the command does).                *)
Command(a) ==
  /\ phase[a] = "Idle" /\ file # 0 /\ cmds < MaxCmds /\ Free(a)
  /\ \E t \in Texts \ {text} : text' = t
  /\ file' = nextVer /\ nextVer' = nextVer + 1
  /\ \/ hidden' = hidden
     \/ Outside /\ hidden' = hidden \cup {nextVer}
  /\ cmdv' = IF Knew(a) THEN [cmdv EXCEPT ![a] = nextVer] ELSE cmdv
  /\ seen' = IF seen[a] = 0 \/ seen[a] = file
                  \/ (seen[a] = Lost /\ CommandMendsLost)
                  \/ (seen[a] \notin {0, Lost, file} /\ CommandMendsStale)
               THEN Renewed(a, nextVer) ELSE seen
  /\ cmds' = cmds + 1
  /\ UNCHANGED <<outsideV, phase, got, base, baseText, named, newval, at, had, lost, window,
                 wrong, untrue, unread, beside, edits, outs, crashes, cut, slot, cphase,
                 clobbered, creates, rewinds, hadc>>

(* The call: it names a value and what to put there. The tool reads the    *)
(* file. An agent with a view of another version is refused (StaleAsNone:  *)
(* it is not). The value must stand at exactly one place (FirstOfMany: at  *)
(* one or more, and the first is taken).                                   *)
Match(a) ==
  /\ phase[a] = "Idle" /\ file # 0 /\ edits < MaxEdits /\ Free(a)
  /\ seen[a] = 0 \/ seen[a] = file \/ StaleAsNone
  /\ \E x \in Vals : \E y \in Vals \ {x} :
       LET hits == {p \in Places : text[p] = x} IN
         /\ Cardinality(hits) = 1 \/ (FirstOfMany /\ hits # {})
         /\ named' = [named EXCEPT ![a] = x]
         /\ newval' = [newval EXCEPT ![a] = y]
         /\ at' = [at EXCEPT ![a] = CHOOSE p \in hits : \A q \in hits : p <= q]
  /\ base' = [base EXCEPT ![a] = file]
  /\ baseText' = [baseText EXCEPT ![a] = text]
  /\ had' = [had EXCEPT ![a] = got[a]] /\ hadc' = [hadc EXCEPT ![a] = cmdv[a]]
  /\ phase' = [phase EXCEPT ![a] = "Matched"]
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, seen, got, lost, window, wrong, untrue,
                 unread, beside, edits, outs, cmds, crashes, cut, slot, cphase, clobbered,
                 creates, rewinds, cmdv>>

(* The digest is checked again: the file must be the one the new bytes     *)
(* were computed from. SecondRead: the bytes found now are used, with the  *)
(* place found before.                                                     *)
Check(a) ==
  /\ phase[a] = "Matched" /\ file # 0
  /\ IF SecondRead
       THEN /\ base' = [base EXCEPT ![a] = file]
            /\ baseText' = [baseText EXCEPT ![a] = text]
            /\ phase' = [phase EXCEPT ![a] = "Checked"]
            /\ UNCHANGED <<named, newval, at, had, hadc>>
       ELSE IF NoRecheck \/ file = base[a]
         THEN /\ phase' = [phase EXCEPT ![a] = "Checked"]
              /\ UNCHANGED <<base, baseText, named, newval, at, had, hadc>>
         ELSE /\ phase' = [phase EXCEPT ![a] = "Idle"]
              /\ Forget(a)
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, seen, got, lost, window, wrong, untrue,
                 unread, beside, edits, outs, cmds, crashes, cut, slot, cphase, clobbered,
                 creates, rewinds, cmdv>>

(* The temporary file is written and synced. *)
Temp(a) ==
  /\ phase[a] = "Checked"
  /\ phase' = [phase EXCEPT ![a] = IF InPlace THEN "Writing" ELSE "Temp"]
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, seen, got, base, baseText, named,
                 newval, at, had, lost, window, wrong, untrue, unread, beside, edits, outs,
                 cmds, crashes, cut, slot, cphase, clobbered, creates, rewinds, cmdv, hadc>>

(* The rename (or, for InPlace, the end of the in-place write). The file   *)
(* as the edit left it is the agent's view.                                *)
Publish(a) ==
  /\ phase[a] \in {"Temp", "Writing"}
  /\ file' = nextVer /\ nextVer' = nextVer + 1
  /\ text' = [baseText[a] EXCEPT ![at[a]] = newval[a]]
  /\ untrue' = (untrue \/ ((had[a] # 0 \/ hadc[a] # 0) /\ base[a] # had[a] /\ base[a] # hadc[a]))
  /\ unread' = (unread \/ had[a] = 0)
  /\ beside' = (beside \/ base[a] \in hidden)
  /\ wrong' = (wrong \/ baseText[a][at[a]] # named[a]
                     \/ Cardinality({p \in Places : baseText[a][p] = named[a]}) # 1)
  /\ lost' = IF file # base[a] THEN lost \cup {file} ELSE lost
  /\ edits' = edits + 1
  /\ phase' = [phase EXCEPT ![a] = "Idle"]
  /\ got' = [got EXCEPT ![a] = nextVer] /\ cmdv' = [cmdv EXCEPT ![a] = 0]
  /\ seen' = Renewed(a, nextVer)
  /\ Forget(a)
  /\ UNCHANGED <<outsideV, hidden, window, outs, cmds, crashes, cut, slot, cphase, clobbered,
                 creates, rewinds>>

(* Another writer edits the file, without the lock. No view is renewed. *)
OutsideEdit ==
  /\ Outside /\ outs < MaxOutside /\ file # 0
  /\ \E t \in Texts \ {text} : text' = t
  /\ file' = nextVer /\ nextVer' = nextVer + 1
  /\ outsideV' = outsideV \cup {nextVer}
  /\ window' = IF \E a \in Ag : phase[a] \in {"Checked", "Temp", "Writing"}
                 THEN window \cup {nextVer} ELSE window
  /\ outs' = outs + 1
  /\ UNCHANGED <<hidden, phase, seen, got, base, baseText, named, newval, at, had, lost, wrong,
                 untrue, unread, beside, edits, cmds, crashes, cut, slot, cphase, clobbered,
                 creates, rewinds, cmdv, hadc>>

(* A context cut: the agent's context no longer holds the bytes it read.   *)
(* Its view is as it was (CutForgets: it is dropped).                      *)
Cut(a) ==
  /\ ~cut /\ phase[a] = "Idle" /\ seen[a] # 0 /\ Free(a)
  /\ cut' = TRUE
  /\ seen' = IF CutForgets THEN [seen EXCEPT ![a] = 0] ELSE seen
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, phase, got, base, baseText, named,
                 newval, at, had, lost, window, wrong, untrue, unread, beside, edits, outs,
                 cmds, crashes, slot, cphase, clobbered, creates, rewinds, cmdv, hadc>>

(* A rewind: the agent's conversation goes back to an earlier point. Its   *)
(* context then holds an older picture of the file, or none, and nothing   *)
(* of what it read or wrote since. Its view is Lost (RewindKeeps: as it    *)
(* was; RewindForgets: none). The model rewinds an agent whose context     *)
(* held the file; for one whose context did not, Lost costs a read and     *)
(* nothing can go wrong.                                                   *)
Rewind(a) ==
  /\ rewinds < MaxRewinds /\ phase[a] = "Idle" /\ got[a] # 0 /\ Free(a)
  /\ rewinds' = rewinds + 1
  /\ \E v \in 0..(got[a] - 1) : got' = [got EXCEPT ![a] = v]
  /\ cmdv' = [cmdv EXCEPT ![a] = 0]
  /\ seen' = IF RewindKeeps THEN seen
             ELSE [seen EXCEPT ![a] = IF RewindForgets THEN 0 ELSE Lost]
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, phase, base, baseText, named, newval,
                 at, had, lost, window, wrong, untrue, unread, beside, edits, outs, cmds,
                 crashes, cut, slot, cphase, clobbered, creates, hadc>>

(* A crash: every edit in progress is gone. A rename either happened or    *)
(* not; an in-place write may leave the file torn. A leftover temporary    *)
(* file is not the file. The record of views is gone with the process, so  *)
(* what the resume gives each agent cannot depend on it: every view is     *)
(* Lost (ForgetOnResume: none). What the agent's context had of the file,  *)
(* it still has.                                                           *)
Crash ==
  /\ crashes < MaxCrashes
  /\ \E a \in Ag : phase[a] # "Idle" \/ seen[a] # Lost
  /\ crashes' = crashes + 1
  /\ file' = IF \E a \in Ag : phase[a] = "Writing" THEN 0 ELSE file
  /\ phase' = [a \in Ag |-> "Idle"]
  /\ seen' = [a \in Ag |-> IF ForgetOnResume THEN 0 ELSE Lost]
  /\ base' = [a \in Ag |-> 0] /\ baseText' = [a \in Ag |-> Start]
  /\ named' = [a \in Ag |-> 0] /\ newval' = [a \in Ag |-> 0]
  /\ at' = [a \in Ag |-> 1] /\ had' = [a \in Ag |-> 0] /\ hadc' = [a \in Ag |-> 0]
  /\ UNCHANGED <<text, nextVer, outsideV, hidden, got, lost, window, wrong, untrue, unread,
                 beside, edits, outs, cmds, cut, slot, cphase, clobbered, creates, rewinds, cmdv>>

(* A create starts: the new bytes go to a temporary file beside the name  *)
(* and are synced (InPlaceCreate: they are written under the name itself).*)
CreateStart ==
  /\ cphase = "Idle" /\ creates < MaxEdits
  /\ cphase' = IF InPlaceCreate THEN "Writing" ELSE "Temp"
  /\ slot' = IF InPlaceCreate /\ slot = "Absent" THEN "Torn" ELSE slot
  /\ UNCHANGED <<editVars, clobbered, creates>>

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
  /\ UNCHANGED editVars

(* Another writer makes the file at that name, without the lock. *)
OutsideCreate ==
  /\ Outside /\ slot = "Absent" /\ outs < MaxOutside
  /\ slot' = "Whole" /\ outs' = outs + 1
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, phase, seen, got, base,
                 baseText, named, newval, at, had, lost, window, wrong, untrue, unread, beside, edits, cmds, crashes, cut,
                 cphase, clobbered, creates, rewinds, cmdv, hadc>>

(* A crash in a create: a temporary file is not the file; an in-place     *)
(* write may leave the file torn.                                          *)
CreateCrash ==
  /\ crashes < MaxCrashes /\ cphase # "Idle"
  /\ crashes' = crashes + 1
  /\ cphase' = "Idle"
  /\ UNCHANGED <<file, text, nextVer, outsideV, hidden, phase, seen, got, base,
                 baseText, named, newval, at, had, lost, window, wrong, untrue, unread, beside, edits, outs, cmds, cut,
                 slot, clobbered, creates, rewinds, cmdv, hadc>>

Next == (\E a \in Ag : Read(a) \/ Command(a) \/ Match(a) \/ Check(a) \/ Temp(a) \/ Publish(a) \/ Cut(a)
                        \/ Rewind(a))
        \/ OutsideEdit \/ Crash
        \/ CreateStart \/ CreateLink \/ OutsideCreate \/ CreateCrash

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Properties. *)

(* The file is always one whole version, never half written. *)
NeverTorn == file # 0

(* Every edit was computed from the version it replaced, unless an outside *)
(* writer slipped into the window after the second check. A sibling's      *)
(* version counts as any other: one call at a time keeps it out.           *)
ReplacedWhatItRead == lost \subseteq window

(* With one writer, no edit is ever lost. *)
NoLostEdit == lost = {}

(* An edit replaces the one occurrence of what its call named, in the      *)
(* bytes it was computed from, and nothing else: no edit lands on bytes    *)
(* other than the ones its result shows.                                   *)
NamedOnly == ~wrong

(* An agent that knew the file edits only a version it knew: the one it    *)
(* last read or wrote, or the one its own command left when that command   *)
(* began on a file the agent knew. A change by another writer, by a        *)
(* sibling or its command, or while the session was closed, is refused     *)
(* until the agent has read the file again, whatever its own command did   *)
(* to the file since; and so is an edit from a context that a rewind took  *)
(* back.                                                                   *)
ViewTrue == ~untrue

(* Probe targets. *)
AlwaysRead == ~unread
NoBesideEdit == ~beside

(* A create never leaves a torn file: the name holds nothing or a whole file. *)
CreateNeverTorn == slot # "Torn"

(* A create never replaces a file another writer made. *)
CreateNeverOverwrites == ~clobbered

=============================================================================
