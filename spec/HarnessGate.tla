---------------------------- MODULE HarnessGate ----------------------------
(***************************************************************************)
(***************************************************************************)
(* A session killed after a gate wrote its receipt and before the agent   *)
(* recorded the call's completion (#456; `proofs/Calculus/Attempt.lean`).  *)
(*                                                                         *)
(* `HarnessJournal.tla` shows an intent without an outcome is uncertain    *)
(* and never run again. This model is the reconciling of one such call     *)
(* against Core's own record, outside the process. Core writes an attempt  *)
(* line before it runs a gate, tagged with the call that asked for it and  *)
(* naming the receipt the attempt will file, and when the receipt is filed *)
(* it closes the line. Another process (the CLI, another session sharing   *)
(* the Git directory) may run the same gate meanwhile, with its own tag.   *)
(* Resume reconciles an uncertain call: it names a receipt only when the   *)
(* ledger has exactly one attempt with this call's tag, no line it cannot  *)
(* read, and that attempt's receipt exists (`native::attempt::found`); it  *)
(* never starts the gate again. Whose receipt it really is, is a ghost the *)
(* resume does not read.                                                   *)
(*                                                                         *)
(* The process may be killed at any moment, also before the intent is     *)
(* written and after the outcome is (#1537): a resume then judges nothing  *)
(* (`view = "none"`) or reads the call as done, and names no receipt.      *)
(*                                                                         *)
(* Mutants: NewestReceipt (the newest receipt of the gate is taken,        *)
(* whoever filed it) and AnyReceipt (the gate's only receipt is taken)     *)
(* must fail ReconciledIsMine; SkipOutcome (the outcome is not read, a     *)
(* finished call is judged like an open one) must fail FinishedIsDone;     *)
(* JudgeUnwritten (a call with no intent is judged like an open one) must  *)
(* fail UnwrittenIsNothing. Probe Reconciles: a reconciliation is          *)
(* reachable.                                                              *)
(*                                                                         *)
(* A resumed session may be killed and resumed again (#1539). A resume     *)
(* that reconciles the call writes a line into the journal that says so,   *)
(* with the receipt; a later resume reads that line and does not ask the   *)
(* ledger again, and a call no resume settled is uncertain at every one.   *)
(* Mutants: ForgetSettled (the line is not read back: the code before      *)
(* #1539) must fail SettledOnce and, as ForgetSettledHarm, SettledStays;   *)
(* DropSeen (a call an earlier resume looked at is taken as dealt with,    *)
(* settled or not) must fail UnsettledStays.                               *)
(*                                                                         *)
(* What holds a session (#1542). The policy reads the journal and the      *)
(* ledger before every call that changes something. An open attempt whose  *)
(* call is still running in this process holds nothing; one whose call was *)
(* cut does: the call has no outcome and the journal holds a resume's      *)
(* marker after its intent, so the process that ran it is gone. Mutants:   *)
(* CutIsRunning (a call with no outcome counts as running whatever the     *)
(* journal says of a resume: the code before #1542) must fail CutHolds;    *)
(* NoMarker (every call with no outcome counts as cut) must fail           *)
(* LiveNotHeld.                                                            *)
(*                                                                         *)
(* The operator's answer "abandon the attempt" is two writes: Core's       *)
(* ledger first, then the journal's own line, and the process may be       *)
(* killed between them. A resume reads the journal's line; where there is  *)
(* none it reads the ledger, and writes the line. Mutants: LedgerNotAsked  *)
(* (the ledger is not read for it) must fail AbandonedStays;               *)
(* ForgetAbandoned (the journal's line is not read back) must fail         *)
(* AbandonedOnce. Probe Abandons: an abandoned call is reachable.          *)
(*                                                                         *)
(* Not in the model: a ledger that is gone, the operator's other answers,  *)
(* and `open`, where what holds is said and not refused. A resume's        *)
(* reconciliation is one step here: the ledger's close and the journal's   *)
(* line are not taken apart.                                               *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxOthers, NewestReceipt, AnyReceipt, SkipOutcome, JudgeUnwritten,
          MaxResumes, ForgetSettled, DropSeen,
          CutIsRunning, NoMarker, LedgerNotAsked, ForgetAbandoned

Me == "me"
Them == "them"

VARIABLES
  receipts,   \* the receipts filed: set of [id, maker]
  ledger,     \* Core's attempt lines: set of [id, tag, state, torn]
  next,       \* next id (receipts and attempts share it: an attempt names its receipt)
  others,     \* how many other attempts were ever started
  journal,    \* "none" | "intent" | "outcome"
  starts,     \* ghost: how often the session started the gate
  phase,      \* "Idle", "Running", "Filed", "Closed", "Returned", "Down", "Resumed", "Answering"
  named,      \* the receipt resume reconciled the call to, or 0
  view,       \* after resume: "none" | "done" | "uncertain" | "reconciled" | "abandoned"
  settled,    \* the journal's line of a reconciliation: the receipt it names, or 0
  lines,      \* ghost: how many such lines were written
  resumes,    \* how often the session was resumed: the journal holds a marker for each
  abandoned,  \* the journal's line that the operator abandoned the call's attempt
  ablines,    \* ghost: how many such lines were written
  answered,   \* ghost: the operator's abandon reached the ledger
  died,       \* ghost: the process was killed
  overran     \* ghost: a call that changes something ran over a cut call's open attempt

vars == <<receipts, ledger, next, others, journal, starts, phase, named, view,
          settled, lines, resumes, abandoned, ablines, answered, died, overran>>

(* What only the actions of #1542 change. *)
later == <<abandoned, ablines, answered, died, overran>>

Init ==
  /\ receipts = {} /\ ledger = {} /\ next = 1 /\ others = 0
  /\ journal = "none" /\ starts = 0
  /\ phase = "Idle" /\ view = "none" /\ named = 0
  /\ settled = 0 /\ lines = 0 /\ resumes = 0
  /\ abandoned = FALSE /\ ablines = 0 /\ answered = FALSE
  /\ died = FALSE /\ overran = FALSE

TypeOK ==
  /\ journal \in {"none", "intent", "outcome"}
  /\ view \in {"none", "done", "uncertain", "reconciled", "abandoned"}

(* The session writes its intent before the gate runs. *)
Intent ==
  /\ phase = "Idle" /\ journal = "none"
  /\ journal' = "intent" /\ phase' = "Running"
  /\ UNCHANGED <<receipts, ledger, next, others, starts, named, view, settled, lines, resumes>>
  /\ UNCHANGED later

(* Core opens the attempt line, tagged with the call, then runs the gate. *)
Start ==
  /\ phase = "Running" /\ starts = 0
  /\ ledger' = ledger \cup {[id |-> next, tag |-> Me, state |-> "open", torn |-> FALSE]}
  /\ next' = next + 1 /\ starts' = starts + 1
  /\ UNCHANGED <<receipts, others, journal, phase, named, view, settled, lines, resumes>>
  /\ UNCHANGED later

MyAttempt == CHOOSE a \in ledger : a.tag = Me

(* The gate's receipt is filed (it is the one the attempt names). *)
File ==
  /\ phase = "Running" /\ starts = 1 /\ \E a \in ledger : a.tag = Me
  /\ receipts' = receipts \cup {[id |-> MyAttempt.id, maker |-> Me]}
  /\ phase' = "Filed"
  /\ UNCHANGED <<ledger, next, others, journal, starts, named, view, settled, lines, resumes>>
  /\ UNCHANGED later

(* Core closes the line. *)
Close ==
  /\ phase = "Filed"
  /\ ledger' = (ledger \ {MyAttempt}) \cup {[MyAttempt EXCEPT !.state = "closed"]}
  /\ phase' = "Closed"
  /\ UNCHANGED <<receipts, next, others, journal, starts, named, view, settled, lines, resumes>>
  /\ UNCHANGED later

(* The tool returns and the session records the outcome. *)
Outcome ==
  /\ phase = "Closed"
  /\ journal' = "outcome" /\ phase' = "Returned"
  /\ UNCHANGED <<receipts, ledger, next, others, starts, named, view, settled, lines, resumes>>
  /\ UNCHANGED later

(* The process is killed at any moment: before the intent is written and  *)
(* after the outcome is as well (#1537), and after a resume (#1539), up to *)
(* MaxResumes resumes. A line being written is left torn.                  *)
Crash ==
  /\ phase # "Down"
  /\ phase \in {"Resumed", "Answering"} => resumes < MaxResumes
  /\ phase' = "Down" /\ died' = TRUE
  /\ \/ UNCHANGED ledger
     \/ \E a \in ledger : a.tag = Me /\ ledger' = (ledger \ {a}) \cup {[a EXCEPT !.torn = TRUE]}
  /\ UNCHANGED <<receipts, next, others, journal, starts, named, view, settled, lines, resumes>>
  /\ UNCHANGED <<abandoned, ablines, answered, overran>>

(* Another process runs the same gate: it opens its attempt, files the   *)
(* receipt it names, and may or may not close the line before dying.      *)
OtherStart ==
  /\ others < MaxOthers
  /\ others' = others + 1 /\ next' = next + 1
  /\ ledger' = ledger \cup {[id |-> next, tag |-> Them, state |-> "open", torn |-> FALSE]}
  /\ UNCHANGED <<receipts, journal, starts, phase, named, view, settled, lines, resumes>>
  /\ UNCHANGED later

OtherFile ==
  /\ \E a \in ledger : a.tag = Them /\ [id |-> a.id, maker |-> Them] \notin receipts
  /\ \E a \in ledger :
       /\ a.tag = Them /\ [id |-> a.id, maker |-> Them] \notin receipts
       /\ receipts' = receipts \cup {[id |-> a.id, maker |-> Them]}
  /\ UNCHANGED <<ledger, next, others, journal, starts, phase, named, view, settled, lines, resumes>>
  /\ UNCHANGED later

Exists(id) == \E r \in receipts : r.id = id
Mine == {a \in ledger : a.tag = Me}
Cut == {a \in ledger : a.torn}
Newest == {r \in receipts : \A q \in receipts : q.id <= r.id}

(* Resume reads the journal: an outcome is done; an intent without one is *)
(* uncertain, and is reconciled against the attempt ledger; a call with   *)
(* no intent is not judged. Nothing is started. A torn line is one        *)
(* nothing can be read from. A reconciliation is written into the journal *)
(* (`settled`), and a later resume reads it there and asks no ledger.     *)
Kept == UNCHANGED <<settled, lines>>
Same == UNCHANGED <<abandoned, ablines, ledger>>

(* The ledger with the session's readable lines closed as `state`. *)
Shut(state) ==
  {IF a.tag = Me /\ ~a.torn THEN [a EXCEPT !.state = state] ELSE a : a \in ledger}

(* The session's attempts that the ledger holds open, readably. *)
OpenMine == {a \in Mine : ~a.torn /\ a.state = "open"}

(* What the policy reads before a call that changes something (#1542).    *)
(* The call is running in this process when it has no outcome, nothing     *)
(* settled it, and the journal holds no resume's marker after its intent.  *)
StillRuns ==
  /\ journal = "intent" /\ settled = 0 /\ ~abandoned
  /\ ~NoMarker
  /\ (CutIsRunning \/ resumes = 0)

(* The session is held: an attempt of its own is open and its call does   *)
(* not run, or a line of its own cannot be read.                           *)
Held == (OpenMine # {} /\ ~StillRuns) \/ (\E a \in Mine : a.torn)

Resume ==
  /\ phase = "Down"
  /\ phase' = "Resumed" /\ resumes' = resumes + 1
  /\ IF journal = "outcome" /\ ~SkipOutcome THEN view' = "done" /\ named' = 0 /\ Kept /\ Same
     \* An outcome comes past the line above only under SkipOutcome.
     ELSE IF journal = "intent" \/ journal = "outcome" \/ JudgeUnwritten
       THEN IF abandoned /\ ~ForgetAbandoned
              THEN view' = "abandoned" /\ named' = 0 /\ Kept /\ Same
            ELSE IF settled # 0 /\ ~ForgetSettled
              THEN view' = "reconciled" /\ named' = settled /\ Kept /\ Same
            ELSE IF DropSeen /\ resumes > 0
              THEN view' = "done" /\ named' = 0 /\ Kept /\ Same
            \* The operator's answer that reached the ledger (#1542).
            ELSE IF ~LedgerNotAsked /\ \E a \in Mine : ~a.torn /\ a.state = "abandoned"
              THEN view' = "abandoned" /\ named' = 0 /\ Kept
                   /\ abandoned' = TRUE /\ ablines' = ablines + 1 /\ UNCHANGED ledger
            ELSE IF NewestReceipt /\ receipts # {}
              THEN view' = "reconciled" /\ named' = (CHOOSE r \in Newest : TRUE).id
                   /\ settled' = named' /\ lines' = lines + 1 /\ Same
            ELSE IF AnyReceipt /\ Cardinality(receipts) = 1
              THEN view' = "reconciled" /\ named' = (CHOOSE r \in receipts : TRUE).id
                   /\ settled' = named' /\ lines' = lines + 1 /\ Same
            \* An attempt recorded as failed filed nothing, whatever exists.
            ELSE IF ~NewestReceipt /\ ~AnyReceipt
                    /\ Cardinality(Mine) = 1 /\ Cut = {}
                    /\ \A a \in Mine : Exists(a.id) /\ a.state # "abandoned"
              THEN view' = "reconciled" /\ named' = (CHOOSE a \in Mine : TRUE).id
                   /\ settled' = named' /\ lines' = lines + 1
                   /\ ledger' = Shut("closed") /\ UNCHANGED <<abandoned, ablines>>
            ELSE view' = "uncertain" /\ named' = 0 /\ Kept /\ Same
       ELSE view' = "none" /\ named' = 0 /\ Kept /\ Same
  /\ UNCHANGED <<receipts, next, others, journal, starts, answered, died, overran>>

(* A call that changes something runs: only while nothing holds the       *)
(* session. The ghost records one that ran over an open attempt whose      *)
(* process was killed.                                                     *)
Change ==
  /\ phase \in {"Running", "Filed", "Closed", "Returned", "Resumed"}
  /\ ~Held
  /\ overran' = (overran \/ (died /\ OpenMine # {}))
  /\ UNCHANGED <<receipts, ledger, next, others, journal, starts, phase, named, view,
                 settled, lines, resumes, abandoned, ablines, answered, died>>

(* The operator abandons the attempt that holds the session: the ledger   *)
(* first.                                                                  *)
AbandonLedger ==
  /\ phase = "Resumed" /\ Held /\ OpenMine # {}
  /\ ledger' = Shut("abandoned") /\ answered' = TRUE /\ phase' = "Answering"
  /\ UNCHANGED <<receipts, next, others, journal, starts, named, view, settled, lines,
                 resumes, abandoned, ablines, died, overran>>

(* Then the journal's own line, and the view is told at once. *)
AbandonJournal ==
  /\ phase = "Answering"
  /\ abandoned' = TRUE /\ ablines' = ablines + 1
  /\ view' = "abandoned" /\ named' = 0 /\ phase' = "Resumed"
  /\ UNCHANGED <<receipts, ledger, next, others, journal, starts, settled, lines,
                 resumes, answered, died, overran>>

Next == Intent \/ Start \/ File \/ Close \/ Outcome \/ Crash
        \/ OtherStart \/ OtherFile \/ Resume
        \/ Change \/ AbandonLedger \/ AbandonJournal

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Properties. *)

(* After a reconciliation, the receipt it names is the one the session's   *)
(* own attempt filed: the receipt of the newest attempt, or of a rival,    *)
(* is never taken for it. The ghost `maker` is not read by resume.         *)
ReconciledIsMine ==
  view = "reconciled" => [id |-> named, maker |-> Me] \in receipts

(* Reconciling never starts the gate again. *)
NeverRerun == starts <= 1

(* A call whose receipt was not told apart stays uncertain, never done. *)
NoSilentPass ==
  (phase = "Resumed" /\ journal = "intent") => view \in {"uncertain", "reconciled", "abandoned"}

(* A call whose outcome is in the journal is done at a resume, and no     *)
(* receipt is named for it. Mutant SkipOutcome.                            *)
FinishedIsDone == (phase = "Resumed" /\ journal = "outcome") => (view = "done" /\ named = 0)

(* A call that was never written down is not judged: there is no view of  *)
(* it and no receipt is named, whatever others filed. Mutant               *)
(* JudgeUnwritten.                                                         *)
UnwrittenIsNothing == (phase = "Resumed" /\ journal = "none") => (view = "none" /\ named = 0)

(* A call a resume settled is not judged again: the journal gets one line  *)
(* for it, however often the session is resumed. Mutant ForgetSettled.     *)
SettledOnce == lines <= 1

(* What a resume settled stays settled, and the receipt it named is the    *)
(* one every later resume reads, whatever became of the ledger since.      *)
(* Mutant ForgetSettled (HarnessGate.mutant-ForgetSettledHarm.cfg).        *)
SettledStays == (phase = "Resumed" /\ settled # 0) => (view = "reconciled" /\ named = settled)

(* A call no resume settled is uncertain at every resume: it is not        *)
(* dropped because an earlier resume said so already. Mutant DropSeen.     *)
UnsettledStays ==
  (phase = "Resumed" /\ journal = "intent" /\ settled = 0 /\ ~answered) => view = "uncertain"

(* No call that changes something runs over an open attempt whose process *)
(* was killed: the cut call holds the session until something settles it   *)
(* (#1542). Mutant CutIsRunning.                                           *)
CutHolds == ~overran

(* An attempt whose call still runs in this process holds nothing: the    *)
(* session's other calls go on while a gate runs. Mutant NoMarker.         *)
LiveNotHeld == (~died /\ phase \in {"Running", "Filed"}) => ~Held

(* An abandon that reached the ledger, readably, ends the call's           *)
(* uncertainty at every resume after it, also when the process was killed  *)
(* before the journal's line. Mutant LedgerNotAsked.                       *)
AbandonedStays == (phase = "Resumed" /\ answered /\ Cut = {}) => view = "abandoned"

(* The journal gets one line for it, however often the session is         *)
(* resumed. Mutant ForgetAbandoned.                                        *)
AbandonedOnce == ablines <= 1

(* Probe target: nothing is ever reconciled. Expected to be violated. *)
NoReconcile == view # "reconciled"

(* Probe target: nothing is ever abandoned. Expected to be violated. *)
NoAbandon == view # "abandoned"

=============================================================================
