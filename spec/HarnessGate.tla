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
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxOthers, NewestReceipt, AnyReceipt, SkipOutcome, JudgeUnwritten,
          MaxResumes, ForgetSettled, DropSeen

Me == "me"
Them == "them"

VARIABLES
  receipts,   \* the receipts filed: set of [id, maker]
  ledger,     \* Core's attempt lines: set of [id, tag, state, torn]
  next,       \* next id (receipts and attempts share it: an attempt names its receipt)
  others,     \* how many other attempts were ever started
  journal,    \* "none" | "intent" | "outcome"
  starts,     \* ghost: how often the session started the gate
  phase,      \* "Idle", "Running", "Filed", "Closed", "Returned", "Down", "Resumed"
  named,      \* the receipt resume reconciled the call to, or 0
  view,       \* after resume: "none" | "done" | "uncertain" | "reconciled"
  settled,    \* the journal's line of a reconciliation: the receipt it names, or 0
  lines,      \* ghost: how many such lines were written
  resumes     \* how often the session was resumed

vars == <<receipts, ledger, next, others, journal, starts, phase, named, view,
          settled, lines, resumes>>

Init ==
  /\ receipts = {} /\ ledger = {} /\ next = 1 /\ others = 0
  /\ journal = "none" /\ starts = 0
  /\ phase = "Idle" /\ view = "none" /\ named = 0
  /\ settled = 0 /\ lines = 0 /\ resumes = 0

TypeOK ==
  /\ journal \in {"none", "intent", "outcome"}
  /\ view \in {"none", "done", "uncertain", "reconciled"}

(* The session writes its intent before the gate runs. *)
Intent ==
  /\ phase = "Idle" /\ journal = "none"
  /\ journal' = "intent" /\ phase' = "Running"
  /\ UNCHANGED <<receipts, ledger, next, others, starts, named, view, settled, lines, resumes>>

(* Core opens the attempt line, tagged with the call, then runs the gate. *)
Start ==
  /\ phase = "Running" /\ starts = 0
  /\ ledger' = ledger \cup {[id |-> next, tag |-> Me, state |-> "open", torn |-> FALSE]}
  /\ next' = next + 1 /\ starts' = starts + 1
  /\ UNCHANGED <<receipts, others, journal, phase, named, view, settled, lines, resumes>>

MyAttempt == CHOOSE a \in ledger : a.tag = Me

(* The gate's receipt is filed (it is the one the attempt names). *)
File ==
  /\ phase = "Running" /\ starts = 1 /\ \E a \in ledger : a.tag = Me
  /\ receipts' = receipts \cup {[id |-> MyAttempt.id, maker |-> Me]}
  /\ phase' = "Filed"
  /\ UNCHANGED <<ledger, next, others, journal, starts, named, view, settled, lines, resumes>>

(* Core closes the line. *)
Close ==
  /\ phase = "Filed"
  /\ ledger' = (ledger \ {MyAttempt}) \cup {[MyAttempt EXCEPT !.state = "closed"]}
  /\ phase' = "Closed"
  /\ UNCHANGED <<receipts, next, others, journal, starts, named, view, settled, lines, resumes>>

(* The tool returns and the session records the outcome. *)
Outcome ==
  /\ phase = "Closed"
  /\ journal' = "outcome" /\ phase' = "Returned"
  /\ UNCHANGED <<receipts, ledger, next, others, starts, named, view, settled, lines, resumes>>

(* The process is killed at any moment: before the intent is written and  *)
(* after the outcome is as well (#1537), and after a resume (#1539), up to *)
(* MaxResumes resumes. A line being written is left torn.                  *)
Crash ==
  /\ phase # "Down"
  /\ phase = "Resumed" => resumes < MaxResumes
  /\ phase' = "Down"
  /\ \/ UNCHANGED ledger
     \/ \E a \in ledger : a.tag = Me /\ ledger' = (ledger \ {a}) \cup {[a EXCEPT !.torn = TRUE]}
  /\ UNCHANGED <<receipts, next, others, journal, starts, named, view, settled, lines, resumes>>

(* Another process runs the same gate: it opens its attempt, files the   *)
(* receipt it names, and may or may not close the line before dying.      *)
OtherStart ==
  /\ others < MaxOthers
  /\ others' = others + 1 /\ next' = next + 1
  /\ ledger' = ledger \cup {[id |-> next, tag |-> Them, state |-> "open", torn |-> FALSE]}
  /\ UNCHANGED <<receipts, journal, starts, phase, named, view, settled, lines, resumes>>

OtherFile ==
  /\ \E a \in ledger : a.tag = Them /\ [id |-> a.id, maker |-> Them] \notin receipts
  /\ \E a \in ledger :
       /\ a.tag = Them /\ [id |-> a.id, maker |-> Them] \notin receipts
       /\ receipts' = receipts \cup {[id |-> a.id, maker |-> Them]}
  /\ UNCHANGED <<ledger, next, others, journal, starts, phase, named, view, settled, lines, resumes>>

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

Resume ==
  /\ phase = "Down"
  /\ phase' = "Resumed" /\ resumes' = resumes + 1
  /\ IF journal = "outcome" /\ ~SkipOutcome THEN view' = "done" /\ named' = 0 /\ Kept
     \* An outcome comes past the line above only under SkipOutcome.
     ELSE IF journal = "intent" \/ journal = "outcome" \/ JudgeUnwritten
       THEN IF settled # 0 /\ ~ForgetSettled
              THEN view' = "reconciled" /\ named' = settled /\ Kept
            ELSE IF DropSeen /\ resumes > 0
              THEN view' = "done" /\ named' = 0 /\ Kept
            ELSE IF NewestReceipt /\ receipts # {}
              THEN view' = "reconciled" /\ named' = (CHOOSE r \in Newest : TRUE).id
                   /\ settled' = named' /\ lines' = lines + 1
            ELSE IF AnyReceipt /\ Cardinality(receipts) = 1
              THEN view' = "reconciled" /\ named' = (CHOOSE r \in receipts : TRUE).id
                   /\ settled' = named' /\ lines' = lines + 1
            ELSE IF ~NewestReceipt /\ ~AnyReceipt
                    /\ Cardinality(Mine) = 1 /\ Cut = {}
                    /\ \A a \in Mine : Exists(a.id)
              THEN view' = "reconciled" /\ named' = (CHOOSE a \in Mine : TRUE).id
                   /\ settled' = named' /\ lines' = lines + 1
            ELSE view' = "uncertain" /\ named' = 0 /\ Kept
       ELSE view' = "none" /\ named' = 0 /\ Kept
  /\ UNCHANGED <<receipts, ledger, next, others, journal, starts>>

Next == Intent \/ Start \/ File \/ Close \/ Outcome \/ Crash
        \/ OtherStart \/ OtherFile \/ Resume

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
NoSilentPass == (phase = "Resumed" /\ journal = "intent") => view \in {"uncertain", "reconciled"}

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
UnsettledStays == (phase = "Resumed" /\ journal = "intent" /\ settled = 0) => view = "uncertain"

(* Probe target: nothing is ever reconciled. Expected to be violated. *)
NoReconcile == view # "reconciled"

=============================================================================
