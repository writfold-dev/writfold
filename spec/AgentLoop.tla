----------------------------- MODULE AgentLoop -----------------------------
(***************************************************************************)
(* The event loop for agents (RFC "Agents and messages"): a parent, two    *)
(* children that work at the same time, a stop by the operator, one crash  *)
(* of the host with a resume, a child that is continued with a second      *)
(* turn, lent shared-tree write returned before rest (#1839), hand-over to *)
(* the session with a single wake counter of 3 across marked tasks,        *)
(* handed-over turns and outside mail (#1840), and one message that a      *)
(* program outside appends to the session's inbox while a person sits at   *)
(* the session. A design model, not a refinement of the Rust.              *)
(*                                                                         *)
(* Planted mistakes (constants; each must violate the invariant named):    *)
(*  Barrier                 (Unheld)               answer barrier: dev.91.7*)
(*  CutFinished             (ReportKept)           stop drops report: #1821*)
(*  SettleEarly             (NoFalseSettle)        stop settles unpassed   *)
(*  DropWords               (WordsKept)            stop drops applied words*)
(*  TwoResults              (OneResult)            wait leaves result      *)
(*  ContinueUntold          (NoneBuried)           continue before told    *)
(*  EndLeaves               (NoOrphan)             stop leaves kids open   *)
(*  AskUp                   (NotStuck)             child blocks on parent  *)
(*  NoKey                   (NoDouble)             resume ignores journal  *)
(*  QueueFirst              (NoDouble)             queue before journal    *)
(*  ResumeFrees             (PersonFirst)          resume delivers held    *)
(*  ResumeForgets           (Remembered)           resume drops queue      *)
(*  DropForgotten           (Remembered)           drop not journalled     *)
(*  Unnoted                 (Replays)              apply with no line      *)
(*  GiveBackAfterRest       (RestHoldsNothingLent) give-back after rest    *)
(*  StopKeepsWrite          (RestHoldsNothingLent) stop keeps lent write   *)
(*  OwnerEndsBeforeHandOver (NoOrphan)             owner ends before hand  *)
(*  SeparateWakeCounters    (WakeBounded)          separate wake counters  *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Barrier, CutFinished, SettleEarly, DropWords, TwoResults, ContinueUntold, EndLeaves, AskUp,
          NoKey, QueueFirst, ResumeFrees, ResumeForgets, DropForgotten, Unnoted,
          GiveBackAfterRest, StopKeepsWrite, OwnerEndsBeforeHandOver, SeparateWakeCounters

Kids == {"a", "b"}
Msgs == {"m"}
WakeKinds == {"task", "child", "mail"}
MaxTurn == 2
MaxWakes == 3

VARIABLES
  st,         \* none | asking | arrived | calling | back | done | ended | sealed | told | askup
  left,       \* tool calls left in this turn
  turn,       \* which turn of the child this is (journalled)
  said,       \* <<child, turn>> whose last word was applied (journalled before it is applied)
  settled,    \* <<child, turn>> whose end the stop site passed (journalled)
  res,        \* what the parent was last told of the child (journalled)
  nres,       \* how many results the parent was given (journalled)
  up,         \* the host runs
  stopped,    \* the operator stopped the parent's turn
  crashed,    \* the one crash happened
  waitR,      \* the parent is inside `wait` on its children
  heardJ,     \* message ids the journal holds as heard
  letJ,       \* message ids the person let through (journalled)
  dropJ,      \* message ids the person dropped (journalled)
  heard,      \* messages in the parent's queue, in memory: held for the person, or let through
  seen,       \* how often each message entered the parent's conversation (journalled)
  jst,        \* `st` as the journal's lines alone give it
  writer,     \* who holds lent write-of-shared-tree: "parent" or a child in Kids (#1839)
  handed,     \* subset of Kids whose live turn was handed over to the session (#1840)
  ownerEnded, \* parent's turn ended normally (resting/idle) while session may own handed kids (#1840)
  wakes,      \* single unified wake counter across task, handed-over child, and outside mail (#1840)
  sepWakes    \* mutant-only separate wake counters per kind (constant 0 unless SeparateWakeCounters)

vars == <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR,
          heardJ, letJ, dropJ, heard, seen, jst, writer, handed, ownerEnded, wakes, sepWakes>>

Open(c) == st[c] \notin {"none", "told"}
Said(c) == <<c, turn[c]>> \in said
Settled(c) == <<c, turn[c]>> \in settled

Init ==
  /\ st = [c \in Kids |-> "none"] /\ left = [c \in Kids |-> 1] /\ turn = [c \in Kids |-> 1]
  /\ said = {} /\ settled = {} /\ res = [c \in Kids |-> "none"] /\ nres = [c \in Kids |-> 0]
  /\ up = TRUE /\ stopped = FALSE /\ crashed = FALSE /\ waitR = FALSE
  /\ jst = [c \in Kids |-> "none"]
  /\ heardJ = {} /\ letJ = {} /\ dropJ = {} /\ heard = {} /\ seen = [m \in Msgs |-> 0]
  /\ writer = "parent" /\ handed = {} /\ ownerEnded = FALSE /\ wakes = 0
  /\ sepWakes = [k \in WakeKinds |-> 0]

Mail == <<heardJ, letJ, dropJ, heard, seen>>
Life == <<writer, handed, ownerEnded, wakes, sepWakes>>
Run == up /\ ~stopped

(* An answer or a result that came and was not applied has no line. *)
Unapplied(s) == CASE s = "arrived" -> "asking" [] s = "back" -> "calling" [] OTHER -> s

(* The parent starts a child in the background: child "a" borrows the shared-tree write for its turn. *)
Start(c) ==
  /\ Run /\ ~ownerEnded /\ st[c] = "none" /\ ~waitR
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ writer' = IF c = "a" /\ writer = "parent" THEN c ELSE writer
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail,
                 handed, ownerEnded, wakes, sepWakes>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

(* The provider answers: the world's step. *)
Answer(c) ==
  /\ up /\ st[c] = "asking"
  /\ st' = [st EXCEPT ![c] = "arrived"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, Life>>
  /\ UNCHANGED jst

(* The answer is applied: a call starts, or it was the child's last word. *)
Apply(c) ==
  /\ Run /\ st[c] = "arrived"
  /\ Barrier => \A d \in Kids : st[d] # "asking"
  /\ IF left[c] > 0
       THEN /\ st' = [st EXCEPT ![c] = "calling"] /\ left' = [left EXCEPT ![c] = @ - 1]
            /\ said' = said
       ELSE /\ st' = [st EXCEPT ![c] = "done"] /\ left' = left
            /\ said' = said \cup {<<c, turn[c]>>}
  /\ UNCHANGED <<turn, settled, res, nres, up, stopped, crashed, waitR, Mail, Life>>
  /\ jst' = IF Unnoted THEN jst ELSE [jst EXCEPT ![c] = IF left[c] > 0 THEN "calling" ELSE "done"]

Return(c) ==
  /\ up /\ st[c] = "calling"
  /\ st' = [st EXCEPT ![c] = "back"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, Life>>
  /\ UNCHANGED jst

ApplyBack(c) ==
  /\ Run /\ st[c] = "back"
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, Life>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

(* The stop site passes the child's end. *)
StopSite(c) ==
  /\ Run /\ st[c] = "done"
  /\ st' = [st EXCEPT ![c] = "ended"] /\ settled' = settled \cup {<<c, turn[c]>>}
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail, Life>>
  /\ jst' = [jst EXCEPT ![c] = "ended"]

(* Before entering rest ("sealed"), anything lent for the turn is given back to the owner. *)
Seal(c) ==
  /\ Run /\ st[c] = "ended"
  /\ st' = [st EXCEPT ![c] = "sealed"]
  /\ writer' = IF GiveBackAfterRest THEN writer
               ELSE IF writer = c THEN "parent" ELSE writer
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail,
                 handed, ownerEnded, wakes, sepWakes>>
  /\ jst' = [jst EXCEPT ![c] = "sealed"]

(* Mutant-only: give-back happens only after the child has entered rest. *)
LateGiveBack(c) ==
  /\ GiveBackAfterRest /\ Run /\ writer = c /\ st[c] \in {"sealed", "told"}
  /\ writer' = "parent"
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, jst,
                 handed, ownerEnded, wakes, sepWakes>>

(* The parent's `wait` releases one result. *)
Tell(c) ==
  /\ Run /\ ~ownerEnded /\ waitR /\ st[c] = "sealed"
  /\ st' = [st EXCEPT ![c] = IF TwoResults THEN "sealed" ELSE "told"]
  /\ res' = [res EXCEPT ![c] = "report"] /\ nres' = [nres EXCEPT ![c] = @ + 1]
  /\ handed' = handed \ {c}
  /\ waitR' = FALSE
  /\ UNCHANGED <<left, turn, said, settled, up, stopped, crashed, Mail,
                 writer, ownerEnded, wakes, sepWakes>>
  /\ jst' = [jst EXCEPT ![c] = IF TwoResults THEN "sealed" ELSE "told"]

(* The parent waits on its children: only while one is open. *)
Wait ==
  /\ Run /\ ~ownerEnded /\ ~waitR /\ \E c \in Kids : Open(c)
  /\ waitR' = TRUE
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, Mail, Life>>
  /\ UNCHANGED jst

(* A child that rests is told something and goes on with its context: a *)
(* second turn and a second result. Only after the first was told.      *)
Continue(c) ==
  /\ Run /\ ~ownerEnded /\ ~waitR /\ turn[c] < MaxTurn
  /\ \/ st[c] = "told" /\ res[c] = "report"
     \/ ContinueUntold /\ st[c] = "sealed"
  /\ st' = [st EXCEPT ![c] = "asking"] /\ turn' = [turn EXCEPT ![c] = @ + 1]
  /\ left' = [left EXCEPT ![c] = 0]
  /\ writer' = IF c = "a" /\ writer = "parent" THEN c ELSE writer
  /\ UNCHANGED <<said, settled, res, nres, up, stopped, crashed, waitR, Mail,
                 handed, ownerEnded, wakes, sepWakes>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

(* Hand a live child turn over to the session so the owner's turn may end (#1840). *)
HandOver(c) ==
  /\ Run /\ ~ownerEnded /\ ~waitR /\ Open(c) /\ c \notin handed /\ st[c] # "sealed"
  /\ handed' = handed \cup {c}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, jst,
                 writer, ownerEnded, wakes, sepWakes>>

(* The owner's turn ends normally: allowed only when every open child was handed over. *)
OwnerEnd ==
  /\ Run /\ ~ownerEnded /\ ~waitR
  /\ OwnerEndsBeforeHandOver \/ (\A c \in Kids : Open(c) => c \in handed)
  /\ handed # {} \/ wakes < MaxWakes \/ SeparateWakeCounters
  /\ ownerEnded' = TRUE
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, jst,
                 writer, handed, wakes, sepWakes>>

(* A non-person wake (marked task, handed-over child end, or outside mail) starts a turn
   of the resting owner under ONE shared counter of MaxWakes (3), never after operator stop. *)
WakeChild(c) ==
  /\ Run /\ ownerEnded /\ c \in handed /\ st[c] = "sealed"
  /\ IF SeparateWakeCounters THEN sepWakes["child"] < MaxWakes ELSE wakes < MaxWakes
  /\ st' = [st EXCEPT ![c] = "told"]
  /\ jst' = [jst EXCEPT ![c] = "told"]
  /\ res' = [res EXCEPT ![c] = "report"] /\ nres' = [nres EXCEPT ![c] = @ + 1]
  /\ handed' = handed \ {c}
  /\ ownerEnded' = FALSE
  /\ wakes' = wakes + 1
  /\ sepWakes' = IF SeparateWakeCounters THEN [sepWakes EXCEPT !["child"] = @ + 1] ELSE sepWakes
  /\ UNCHANGED <<left, turn, said, settled, up, stopped, crashed, waitR, Mail, writer>>

WakeTask ==
  /\ Run /\ ownerEnded
  /\ IF SeparateWakeCounters THEN sepWakes["task"] < MaxWakes ELSE wakes < MaxWakes
  /\ ownerEnded' = FALSE
  /\ wakes' = wakes + 1
  /\ sepWakes' = IF SeparateWakeCounters THEN [sepWakes EXCEPT !["task"] = @ + 1] ELSE sepWakes
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, jst,
                 writer, handed>>

WakeMail(m) ==
  /\ Run /\ ownerEnded /\ m \in heard /\ m \in letJ
  /\ IF SeparateWakeCounters THEN sepWakes["mail"] < MaxWakes ELSE wakes < MaxWakes
  /\ heard' = heard \ {m} /\ seen' = [seen EXCEPT ![m] = @ + 1]
  /\ ownerEnded' = FALSE
  /\ wakes' = wakes + 1
  /\ sepWakes' = IF SeparateWakeCounters THEN [sepWakes EXCEPT !["mail"] = @ + 1] ELSE sepWakes
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, jst,
                 heardJ, letJ, dropJ, writer, handed>>

(* Only the operator's next prompt resets the unified wake counter. *)
OperatorPrompt ==
  /\ Run /\ ownerEnded /\ wakes > 0
  /\ ownerEnded' = FALSE /\ wakes' = 0 /\ sepWakes' = [k \in WakeKinds |-> 0]
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, jst,
                 writer, handed>>

(* The mutant's shape: a child blocks on its parent. *)
AskParent(c) ==
  /\ AskUp /\ Run /\ st[c] = "arrived"
  /\ st' = [st EXCEPT ![c] = "askup"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, Life>>
  /\ jst' = [jst EXCEPT ![c] = "askup"]

AnswerChild(c) ==
  /\ AskUp /\ Run /\ st[c] = "askup" /\ ~waitR
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail, Life>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

What(c) == IF Settled(c) /\ ~CutFinished THEN "report"
           ELSE IF Said(c) /\ ~DropWords THEN (IF SettleEarly THEN "report" ELSE "words")
           ELSE "stopped"

(* The owner's turn ends (here: the operator stops it). Every open child *)
(* is closed and told: its report if the stop site had passed its end,   *)
(* its last words if it had said them, else that it was stopped.         *)
Interrupt ==
  /\ Run
  /\ stopped' = TRUE /\ waitR' = FALSE /\ ownerEnded' = FALSE
  /\ IF EndLeaves THEN UNCHANGED <<st, res, nres, handed>>
     ELSE /\ st' = [c \in Kids |-> IF Open(c) THEN "told" ELSE st[c]]
          /\ res' = [c \in Kids |-> IF Open(c) THEN What(c) ELSE res[c]]
          /\ nres' = [c \in Kids |-> IF Open(c) THEN nres[c] + 1 ELSE nres[c]]
          /\ handed' = {}
  /\ writer' = IF StopKeepsWrite THEN writer ELSE "parent"
  /\ UNCHANGED <<left, turn, said, settled, up, crashed, Mail, wakes, sepWakes>>
  /\ jst' = IF EndLeaves THEN jst ELSE [c \in Kids |-> IF jst[c] \notin {"none", "told"} THEN "told" ELSE jst[c]]

(* The host dies: what is in memory is gone. *)
Crash ==
  /\ up /\ ~crashed
  /\ up' = FALSE /\ crashed' = TRUE /\ heard' = {} /\ waitR' = FALSE
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, stopped, heardJ, letJ, dropJ, seen,
                 Life>>
  /\ UNCHANGED jst

(* A resume starts no child again. Each open one is told once, from the *)
(* journal. The queue is what the journal heard and the conversation    *)
(* has not seen; what the person had not let through is held again.     *)
Resume ==
  /\ ~up
  /\ up' = TRUE
  /\ st' = [c \in Kids |-> IF Open(c) THEN "told" ELSE st[c]]
  /\ res' = [c \in Kids |-> IF Open(c)
               THEN (IF Settled(c) THEN "report" ELSE IF Said(c) THEN "words" ELSE "lost")
               ELSE res[c]]
  /\ nres' = [c \in Kids |-> IF Open(c) THEN nres[c] + 1 ELSE nres[c]]
  /\ heard' = IF ResumeForgets THEN {} ELSE {m \in heardJ \ dropJ : seen[m] = 0}
  /\ writer' = "parent" /\ handed' = {} /\ ownerEnded' = FALSE
  /\ UNCHANGED <<left, turn, said, settled, stopped, crashed, waitR, heardJ, letJ, dropJ, seen,
                 wakes, sepWakes>>
  /\ jst' = [c \in Kids |-> IF jst[c] \notin {"none", "told"} THEN "told" ELSE jst[c]]

(* A line of the inbox is taken: the journal first, then the queue. *)
Take(m) ==
  /\ up /\ m \notin heard
  /\ m \notin heardJ \/ (NoKey /\ crashed)
  /\ heard' = heard \cup {m}
  /\ heardJ' = IF QueueFirst THEN heardJ ELSE heardJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, letJ,
                 dropJ, seen, Life>>
  /\ UNCHANGED jst

Note(m) ==
  /\ QueueFirst /\ up /\ m \in heard /\ m \notin heardJ
  /\ heardJ' = heardJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, letJ,
                 dropJ, heard, seen, Life>>
  /\ UNCHANGED jst

(* The person lets a held message through. *)
Let(m) ==
  /\ up /\ m \in heard /\ m \notin letJ
  /\ letJ' = letJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, heardJ,
                 dropJ, heard, seen, Life>>
  /\ UNCHANGED jst

(* The person drops a held message: it is never delivered. *)
Drop(m) ==
  /\ up /\ m \in heard /\ m \notin letJ /\ (DropForgotten \/ m \in heardJ)
  /\ heard' = heard \ {m}
  /\ dropJ' = IF DropForgotten THEN dropJ ELSE dropJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, heardJ,
                 letJ, seen, Life>>
  /\ UNCHANGED jst

(* The parent's next request takes it: one journal line, written before *)
(* the request leaves.                                                  *)
Deliver(m) ==
  /\ up /\ m \in heard
  /\ m \in letJ \/ (ResumeFrees /\ crashed)
  /\ heard' = heard \ {m} /\ seen' = [seen EXCEPT ![m] = @ + 1]
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, heardJ,
                 letJ, dropJ, Life>>
  /\ UNCHANGED jst

Work(c) == Answer(c) \/ Apply(c) \/ Return(c) \/ ApplyBack(c) \/ StopSite(c) \/ Seal(c)
             \/ LateGiveBack(c) \/ Tell(c) \/ HandOver(c) \/ WakeChild(c)
             \/ AskParent(c) \/ AnswerChild(c)

Next ==
  \/ \E c \in Kids : Start(c) \/ Work(c) \/ Continue(c)
  \/ Wait \/ OwnerEnd \/ WakeTask \/ OperatorPrompt \/ Interrupt \/ Crash \/ Resume
  \/ \E m \in Msgs : Take(m) \/ Note(m) \/ Let(m) \/ Drop(m) \/ Deliver(m) \/ WakeMail(m)

Spec == Init /\ [][Next]_vars

(* --- What must hold --- *)

(* An answer that has arrived can be applied, whatever the siblings do. *)
Unheld == \A c \in Kids : (Run /\ st[c] = "arrived") => ENABLED Apply(c)

(* Each turn of a child gives its parent at most one result, and none   *)
(* is buried under the next turn.                                       *)
OneResult == \A c \in Kids : nres[c] <= turn[c]
NoneBuried == \A c \in Kids : nres[c] + 1 >= turn[c]

(* A child whose end the stop site passed is told as its report; what   *)
(* it had said is never dropped; nothing is told as a settled report    *)
(* that the stop site did not pass.                                     *)
ReportKept == \A c \in Kids : (st[c] = "told" /\ Settled(c)) => res[c] = "report"
WordsKept == \A c \in Kids : (st[c] = "told" /\ Said(c)) => res[c] \in {"report", "words"}
NoFalseSettle == \A c \in Kids : (st[c] = "told" /\ res[c] = "report") => Settled(c)

(* No child works after its owner's turn ended, unless explicitly handed over. *)
NoOrphan ==
  /\ (stopped => \A c \in Kids : ~Open(c))
  /\ (ownerEnded => \A c \in Kids : Open(c) => c \in handed)

(* A resting or closed child holds nothing lent (#1839). *)
RestHoldsNothingLent ==
  \A c \in Kids : (st[c] \in {"none", "sealed", "told"}) => writer # c

(* One unified wake counter of at most 3 across tasks, handed-over turns, and outside mail (#1840). *)
WakeBounded == wakes <= MaxWakes

(* While the parent waits, a child it waits for can move without it. *)
NotStuck == (Run /\ waitR) => \E c \in Kids : Open(c) /\ st[c] # "askup"

(* A message from outside enters the conversation at most once, only    *)
(* after the person let it through, and one the journal heard is in a   *)
(* queue until it was seen or the person dropped it.                    *)
NoDouble == \A m \in Msgs : seen[m] <= 1
PersonFirst == \A m \in Msgs : seen[m] > 0 => m \in letJ
Remembered == \A m \in Msgs :
  (up /\ m \in heardJ /\ m \notin dropJ /\ seen[m] = 0) => m \in heard

(* A replay of the journal stands where the engine does. *)
Replays == \A c \in Kids : jst[c] = Unapplied(st[c])

(* Probe: what is NOT promised. *)
NeverLost == \A c \in Kids : res[c] # "lost"
=============================================================================
