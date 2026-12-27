----------------------------- MODULE AgentLoop -----------------------------
(***************************************************************************)
(* The event loop for agents (RFC "Agents and messages"): a parent, two    *)
(* children that work at the same time, a stop by the operator, one crash  *)
(* of the host with a resume, a child that is continued with a second      *)
(* turn, and one message that a program outside appends to the session's   *)
(* inbox while a person sits at the session. A design model, not a         *)
(* refinement of the Rust.                                                 *)
(*                                                                         *)
(* `jst` is each child's state as the journal's lines alone give it, which *)
(* is what a replay builds. An arrival (`Answer`, `Return`) writes no line. *)
(* `Replays` says that the engine never stands anywhere else. It is checked *)
(* state by state: that every step of the engine has its line, not that the *)
(* lines stand in the order of the steps, which would take the whole journal *)
(* as a variable and one state for each interleaving. The scripted replay   *)
(* test of #1837 holds the order.                                           *)
(*                                                                         *)
(* What it has that `spec/HarnessFleet.tla` has not, and why:              *)
(*  - a model's answer ARRIVES and is APPLIED in two steps: today's        *)
(*    program applies an answer only when every answer of a round is in    *)
(*    (`Barrier`);                                                         *)
(*  - a child's last word, the stop site's verdict on it, the seal of its  *)
(*    tree and the giving of its result are four steps, each journalled:   *)
(*    #1821 lies between them;                                             *)
(*  - what a crash keeps is exactly the journalled variables.              *)
(*                                                                         *)
(* What it still fuses, said so that nobody leans on it: a stop tells      *)
(* every open child in one step (the program seals and counts each first); *)
(* the two mail sites are not steps; a child makes at most one call; the   *)
(* parent's own work is not modelled beyond `Wait`.                        *)
(*                                                                         *)
(* Planted mistakes (constants; each must violate the invariant named):    *)
(*  Barrier        (Unheld)       an answer is applied only when no        *)
(*                                sibling's answer is out: v0.6.0-dev.91.7.2*)
(*  CutFinished    (ReportKept)   a stop tells a child whose end the stop  *)
(*                                site had passed as "stopped": #1821      *)
(*  SettleEarly    (NoFalseSettle) a stop tells a last word the stop site  *)
(*                                had not passed as a settled report       *)
(*  DropWords      (WordsKept)    a stop drops a last word the stop site   *)
(*                                had not yet passed                       *)
(*  TwoResults     (OneResult)    `wait` gives a result and leaves it to   *)
(*                                be given again                           *)
(*  ContinueUntold (NoneBuried)   a child is continued before its result   *)
(*                                was told                                 *)
(*  EndLeaves      (NoOrphan)     the owner's turn ends and its children   *)
(*                                work on                                  *)
(*  AskUp          (NotStuck)     a child may block on an answer of its    *)
(*                                parent while the parent waits for it     *)
(*  NoKey          (NoDouble)     after a resume the inbox is read again   *)
(*                                without asking the journal               *)
(*  QueueFirst     (NoDouble)     a message is queued before the journal   *)
(*                                has it                                   *)
(*  ResumeFrees    (PersonFirst)  after a resume a message the person had  *)
(*                                not let through is delivered             *)
(*  ResumeForgets  (Remembered)   after a resume a message the journal     *)
(*                                heard is in no queue                     *)
(*  DropForgotten  (Remembered)   the person's drop is not journalled      *)
(*  Unnoted        (Replays)      an answer is applied with no journal line *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Barrier, CutFinished, SettleEarly, DropWords, TwoResults, ContinueUntold, EndLeaves, AskUp,
          NoKey, QueueFirst, ResumeFrees, ResumeForgets, DropForgotten, Unnoted

Kids == {"a", "b"}
Msgs == {"m"}
MaxTurn == 2

VARIABLES
  st,       \* none | asking | arrived | calling | back | done | ended | sealed | told | askup
  left,     \* tool calls left in this turn
  turn,     \* which turn of the child this is (journalled)
  said,     \* <<child, turn>> whose last word was applied (journalled before it is applied)
  settled,  \* <<child, turn>> whose end the stop site passed (journalled)
  res,      \* what the parent was last told of the child (journalled)
  nres,     \* how many results the parent was given (journalled)
  up,       \* the host runs
  stopped,  \* the operator stopped the parent's turn
  crashed,  \* the one crash happened
  waitR,    \* the parent is inside `wait` on its children
  heardJ,   \* message ids the journal holds as heard
  letJ,     \* message ids the person let through (journalled)
  dropJ,    \* message ids the person dropped (journalled)
  heard,    \* messages in the parent's queue, in memory: held for the person, or let through
  seen,     \* how often each message entered the parent's conversation (journalled)
  jst       \* `st` as the journal's lines alone give it

vars == <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR,
          heardJ, letJ, dropJ, heard, seen, jst>>

Open(c) == st[c] \notin {"none", "told"}
Said(c) == <<c, turn[c]>> \in said
Settled(c) == <<c, turn[c]>> \in settled

Init ==
  /\ st = [c \in Kids |-> "none"] /\ left = [c \in Kids |-> 1] /\ turn = [c \in Kids |-> 1]
  /\ said = {} /\ settled = {} /\ res = [c \in Kids |-> "none"] /\ nres = [c \in Kids |-> 0]
  /\ up = TRUE /\ stopped = FALSE /\ crashed = FALSE /\ waitR = FALSE
  /\ jst = [c \in Kids |-> "none"]
  /\ heardJ = {} /\ letJ = {} /\ dropJ = {} /\ heard = {} /\ seen = [m \in Msgs |-> 0]

Mail == <<heardJ, letJ, dropJ, heard, seen>>
Run == up /\ ~stopped

(* An answer or a result that came and was not applied has no line. *)
Unapplied(s) == CASE s = "arrived" -> "asking" [] s = "back" -> "calling" [] OTHER -> s

(* The parent starts a child in the background: a line of the parent. *)
Start(c) ==
  /\ Run /\ st[c] = "none" /\ ~waitR
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

(* The provider answers: the world's step. *)
Answer(c) ==
  /\ up /\ st[c] = "asking"
  /\ st' = [st EXCEPT ![c] = "arrived"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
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
  /\ UNCHANGED <<turn, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = IF Unnoted THEN jst ELSE [jst EXCEPT ![c] = IF left[c] > 0 THEN "calling" ELSE "done"]

Return(c) ==
  /\ up /\ st[c] = "calling"
  /\ st' = [st EXCEPT ![c] = "back"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ UNCHANGED jst

ApplyBack(c) ==
  /\ Run /\ st[c] = "back"
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

(* The stop site passes the child's end. *)
StopSite(c) ==
  /\ Run /\ st[c] = "done"
  /\ st' = [st EXCEPT ![c] = "ended"] /\ settled' = settled \cup {<<c, turn[c]>>}
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = [jst EXCEPT ![c] = "ended"]

(* Its tree is sealed and its calls are counted. *)
Seal(c) ==
  /\ Run /\ st[c] = "ended"
  /\ st' = [st EXCEPT ![c] = "sealed"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = [jst EXCEPT ![c] = "sealed"]

(* The parent's `wait` releases one result. *)
Tell(c) ==
  /\ Run /\ waitR /\ st[c] = "sealed"
  /\ st' = [st EXCEPT ![c] = IF TwoResults THEN "sealed" ELSE "told"]
  /\ res' = [res EXCEPT ![c] = "report"] /\ nres' = [nres EXCEPT ![c] = @ + 1]
  /\ waitR' = FALSE
  /\ UNCHANGED <<left, turn, said, settled, up, stopped, crashed, Mail>>
  /\ jst' = [jst EXCEPT ![c] = IF TwoResults THEN "sealed" ELSE "told"]

(* The parent waits on its children: only while one is open. *)
Wait ==
  /\ Run /\ ~waitR /\ \E c \in Kids : Open(c)
  /\ waitR' = TRUE
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, Mail>>
  /\ UNCHANGED jst

(* A child that rests is told something and goes on with its context: a *)
(* second turn and a second result. Only after the first was told.      *)
Continue(c) ==
  /\ Run /\ ~waitR /\ turn[c] < MaxTurn
  /\ \/ st[c] = "told" /\ res[c] = "report"
     \/ ContinueUntold /\ st[c] = "sealed"
  /\ st' = [st EXCEPT ![c] = "asking"] /\ turn' = [turn EXCEPT ![c] = @ + 1]
  /\ left' = [left EXCEPT ![c] = 0]
  /\ UNCHANGED <<said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

(* The mutant's shape: a child blocks on its parent. *)
AskParent(c) ==
  /\ AskUp /\ Run /\ st[c] = "arrived"
  /\ st' = [st EXCEPT ![c] = "askup"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = [jst EXCEPT ![c] = "askup"]

AnswerChild(c) ==
  /\ AskUp /\ Run /\ st[c] = "askup" /\ ~waitR
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, settled, res, nres, up, stopped, crashed, waitR, Mail>>
  /\ jst' = [jst EXCEPT ![c] = "asking"]

What(c) == IF Settled(c) /\ ~CutFinished THEN "report"
           ELSE IF Said(c) /\ ~DropWords THEN (IF SettleEarly THEN "report" ELSE "words")
           ELSE "stopped"

(* The owner's turn ends (here: the operator stops it). Every open child *)
(* is closed and told: its report if the stop site had passed its end,   *)
(* its last words if it had said them, else that it was stopped.         *)
Interrupt ==
  /\ Run
  /\ stopped' = TRUE /\ waitR' = FALSE
  /\ IF EndLeaves THEN UNCHANGED <<st, res, nres>>
     ELSE /\ st' = [c \in Kids |-> IF Open(c) THEN "told" ELSE st[c]]
          /\ res' = [c \in Kids |-> IF Open(c) THEN What(c) ELSE res[c]]
          /\ nres' = [c \in Kids |-> IF Open(c) THEN nres[c] + 1 ELSE nres[c]]
  /\ UNCHANGED <<left, turn, said, settled, up, crashed, Mail>>
  /\ jst' = IF EndLeaves THEN jst ELSE [c \in Kids |-> IF jst[c] \notin {"none", "told"} THEN "told" ELSE jst[c]]

(* The host dies: what is in memory is gone. *)
Crash ==
  /\ up /\ ~crashed
  /\ up' = FALSE /\ crashed' = TRUE /\ heard' = {} /\ waitR' = FALSE
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, stopped, heardJ, letJ, dropJ, seen>>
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
  /\ UNCHANGED <<left, turn, said, settled, stopped, crashed, waitR, heardJ, letJ, dropJ, seen>>
  /\ jst' = [c \in Kids |-> IF jst[c] \notin {"none", "told"} THEN "told" ELSE jst[c]]

(* A line of the inbox is taken: the journal first, then the queue. The *)
(* file is only appended to; the id is the key.                          *)
Take(m) ==
  /\ up /\ m \notin heard
  /\ m \notin heardJ \/ (NoKey /\ crashed)
  /\ heard' = heard \cup {m}
  /\ heardJ' = IF QueueFirst THEN heardJ ELSE heardJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, letJ,
                 dropJ, seen>>
  /\ UNCHANGED jst

Note(m) ==
  /\ QueueFirst /\ up /\ m \in heard /\ m \notin heardJ
  /\ heardJ' = heardJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, letJ,
                 dropJ, heard, seen>>
  /\ UNCHANGED jst

(* The person lets a held message through. *)
Let(m) ==
  /\ up /\ m \in heard /\ m \notin letJ
  /\ letJ' = letJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, heardJ,
                 dropJ, heard, seen>>
  /\ UNCHANGED jst

(* The person drops a held message: it is never delivered. *)
Drop(m) ==
  /\ up /\ m \in heard /\ m \notin letJ /\ (DropForgotten \/ m \in heardJ)
  /\ heard' = heard \ {m}
  /\ dropJ' = IF DropForgotten THEN dropJ ELSE dropJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, heardJ,
                 letJ, seen>>
  /\ UNCHANGED jst

(* The parent's next request takes it: one journal line, written before *)
(* the request leaves.                                                  *)
Deliver(m) ==
  /\ up /\ m \in heard
  /\ m \in letJ \/ (ResumeFrees /\ crashed)
  /\ heard' = heard \ {m} /\ seen' = [seen EXCEPT ![m] = @ + 1]
  /\ UNCHANGED <<st, left, turn, said, settled, res, nres, up, stopped, crashed, waitR, heardJ,
                 letJ, dropJ>>
  /\ UNCHANGED jst

Work(c) == Answer(c) \/ Apply(c) \/ Return(c) \/ ApplyBack(c) \/ StopSite(c) \/ Seal(c)
             \/ Tell(c) \/ AskParent(c) \/ AnswerChild(c)

Next ==
  \/ \E c \in Kids : Start(c) \/ Work(c) \/ Continue(c)
  \/ Wait \/ Interrupt \/ Crash \/ Resume
  \/ \E m \in Msgs : Take(m) \/ Note(m) \/ Let(m) \/ Drop(m) \/ Deliver(m)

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

(* No child works after its owner's turn ended. *)
NoOrphan == stopped => \A c \in Kids : ~Open(c)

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
