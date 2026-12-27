----------------------------- MODULE AgentLoop -----------------------------
(***************************************************************************)
(* The event loop for agents (RFC "Agents and messages"): a parent, two    *)
(* children that work at the same time, a stop by the operator, one crash  *)
(* of the host with a resume, a child that is continued with a second      *)
(* turn, and one message that a program outside puts into the session's    *)
(* spool. A design model, not a refinement of the Rust; what it leans on   *)
(* is named beside each step.                                              *)
(*                                                                         *)
(* What differs from `spec/HarnessFleet.tla`, and why:                     *)
(*  - a model's answer ARRIVES and is APPLIED in two steps, and so is a    *)
(*    child's end and the giving of its result: the program has those      *)
(*    steps, and the faults #1821 and the wider #919 lie between them;     *)
(*  - an answer is applied when it has arrived, whatever the siblings do   *)
(*    (today's program waits for all answers of a round: `Barrier`);       *)
(*  - what a crash keeps is exactly the journalled variables.              *)
(*                                                                         *)
(* Planted mistakes (constants; each must fail the property named):        *)
(*  Barrier     (Unheld)      an answer is applied only when no sibling's  *)
(*                            answer is still out: v0.6.0-dev.91.7.2       *)
(*  CutFinished (ReportKept)  a stop tells a child that had said its last  *)
(*                            word as "stopped": #1821                     *)
(*  TwoResults  (OneResult)   a stop tells an ended child and leaves it to *)
(*                            be told again by `wait`                      *)
(*  NoKey       (NoDouble)    the spool is read without asking the journal *)
(*  RemoveFirst (Accounted)   a message leaves the spool before the journal*)
(*                            has it                                       *)
(*  AskUp       (NotStuck)    a child may block on an answer of its parent *)
(*                            while the parent waits for the child         *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Barrier, CutFinished, TwoResults, NoKey, RemoveFirst, AskUp

Kids == {"a", "b"}
Msgs == {"m"}
Calls == [c \in Kids |-> IF c = "a" THEN 1 ELSE 0]   \* tool calls before the last word
MaxTurn == 2

VARIABLES
  st,       \* none | asking | arrived | calling | back | done | ended | told | askup
  left,     \* tool calls left in this turn
  turn,     \* which turn of the child this is (journalled)
  said,     \* <<child, turn>> whose last word was applied (journalled before it is applied)
  res,      \* what the parent was last told of the child (journalled)
  nres,     \* how many results the parent was given (journalled)
  up,       \* the host runs
  stopped,  \* the operator stopped the parent's turn
  crashed,  \* the one crash happened
  waitR,    \* the parent is inside `wait` on its children
  spool,    \* messages a program outside wrote and the host has not removed
  heardJ,   \* message ids the journal holds as heard
  heard,    \* messages queued for the parent, in memory
  seen      \* how often each message entered the parent's conversation (journalled)

vars == <<st, left, turn, said, res, nres, up, stopped, crashed, waitR, spool, heardJ, heard, seen>>

Open(c) == st[c] \notin {"none", "told"}
Said(c) == <<c, turn[c]>> \in said

Init ==
  /\ st = [c \in Kids |-> "none"] /\ left = Calls /\ turn = [c \in Kids |-> 1]
  /\ said = {} /\ res = [c \in Kids |-> "none"] /\ nres = [c \in Kids |-> 0]
  /\ up = TRUE /\ stopped = FALSE /\ crashed = FALSE /\ waitR = FALSE
  /\ spool = Msgs /\ heardJ = {} /\ heard = {} /\ seen = [m \in Msgs |-> 0]

Mail == <<spool, heardJ, heard, seen>>
Run == up /\ ~stopped

(* The parent starts a child: a line of the parent. *)
Start(c) ==
  /\ Run /\ st[c] = "none" /\ ~waitR
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>

(* The provider answers: the world's step. *)
Answer(c) ==
  /\ up /\ st[c] = "asking"
  /\ st' = [st EXCEPT ![c] = "arrived"]
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>

(* The answer is applied: a call starts, or it was the child's last word. *)
Apply(c) ==
  /\ Run /\ st[c] = "arrived"
  /\ Barrier => \A d \in Kids : st[d] # "asking"
  /\ IF left[c] > 0
       THEN /\ st' = [st EXCEPT ![c] = "calling"] /\ left' = [left EXCEPT ![c] = @ - 1]
            /\ said' = said
       ELSE /\ st' = [st EXCEPT ![c] = "done"] /\ left' = left
            /\ said' = said \cup {<<c, turn[c]>>}
  /\ UNCHANGED <<turn, res, nres, up, stopped, crashed, waitR, Mail>>

Return(c) ==
  /\ up /\ st[c] = "calling"
  /\ st' = [st EXCEPT ![c] = "back"]
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>

ApplyBack(c) ==
  /\ Run /\ st[c] = "back"
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>

(* The stop site passes the child's end. *)
StopSite(c) ==
  /\ Run /\ st[c] = "done"
  /\ st' = [st EXCEPT ![c] = "ended"]
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>

(* The parent's `wait` releases one result. *)
Tell(c) ==
  /\ up /\ st[c] = "ended"
  /\ st' = [st EXCEPT ![c] = "told"]
  /\ res' = [res EXCEPT ![c] = "report"] /\ nres' = [nres EXCEPT ![c] = @ + 1]
  /\ waitR' = FALSE
  /\ UNCHANGED <<left, turn, said, up, stopped, crashed, Mail>>

(* The parent waits on its children: only while one is open. *)
Wait ==
  /\ Run /\ ~waitR /\ \E c \in Kids : Open(c)
  /\ waitR' = TRUE
  /\ UNCHANGED <<st, left, turn, said, res, nres, up, stopped, crashed, Mail>>

(* A child that rests is told something and goes on with its context: a *)
(* second turn, a second handle, a second result.                        *)
Continue(c) ==
  /\ Run /\ st[c] = "told" /\ res[c] = "report" /\ turn[c] < MaxTurn /\ ~waitR
  /\ st' = [st EXCEPT ![c] = "asking"] /\ turn' = [turn EXCEPT ![c] = @ + 1]
  /\ left' = [left EXCEPT ![c] = 0]
  /\ UNCHANGED <<said, res, nres, up, stopped, crashed, waitR, Mail>>

(* The mutant's shape: a child blocks on its parent. *)
AskParent(c) ==
  /\ AskUp /\ Run /\ st[c] = "arrived"
  /\ st' = [st EXCEPT ![c] = "askup"]
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>

AnswerChild(c) ==
  /\ AskUp /\ Run /\ st[c] = "askup" /\ ~waitR
  /\ st' = [st EXCEPT ![c] = "asking"]
  /\ UNCHANGED <<left, turn, said, res, nres, up, stopped, crashed, waitR, Mail>>

(* The operator stops the parent's turn: every open child is told, with *)
(* its last word if it had said it.                                      *)
Interrupt ==
  /\ Run
  /\ stopped' = TRUE /\ waitR' = FALSE
  /\ LET closing == {c \in Kids : Open(c)} IN
     /\ st' = [c \in Kids |-> IF c \in closing /\ ~(TwoResults /\ st[c] = "ended")
                  THEN "told" ELSE st[c]]
     /\ res' = [c \in Kids |-> IF c \in closing
                  THEN (IF Said(c) /\ ~CutFinished THEN "report" ELSE "stopped")
                  ELSE res[c]]
     /\ nres' = [c \in Kids |-> IF c \in closing THEN nres[c] + 1 ELSE nres[c]]
  /\ UNCHANGED <<left, turn, said, up, crashed, Mail>>

(* The host dies: what is in memory is gone. *)
Crash ==
  /\ up /\ ~crashed
  /\ up' = FALSE /\ crashed' = TRUE /\ heard' = {} /\ waitR' = FALSE
  /\ UNCHANGED <<st, left, turn, said, res, nres, stopped, spool, heardJ, seen>>

(* A resume starts no child again. Each open one is told once: its last *)
(* word if the journal has it, else that it was lost. The queue is what  *)
(* the journal heard and the conversation has not seen.                  *)
Resume ==
  /\ ~up
  /\ up' = TRUE
  /\ st' = [c \in Kids |-> IF Open(c) THEN "told" ELSE st[c]]
  /\ res' = [c \in Kids |-> IF Open(c) THEN (IF Said(c) THEN "report" ELSE "lost") ELSE res[c]]
  /\ nres' = [c \in Kids |-> IF Open(c) THEN nres[c] + 1 ELSE nres[c]]
  /\ heard' = {m \in heardJ : seen[m] = 0}
  /\ UNCHANGED <<left, turn, said, stopped, crashed, waitR, spool, heardJ, seen>>

(* A message from outside: the journal first, then the queue, then the *)
(* spool is cleared. The id is the key.                                 *)
Take(m) ==
  /\ up /\ m \in spool /\ m \notin heard
  /\ NoKey \/ m \notin heardJ
  /\ heard' = heard \cup {m}
  /\ IF RemoveFirst THEN spool' = spool \ {m} /\ heardJ' = heardJ
                    ELSE spool' = spool /\ heardJ' = heardJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, res, nres, up, stopped, crashed, waitR, seen>>

Note(m) ==
  /\ RemoveFirst /\ up /\ m \in heard /\ m \notin heardJ
  /\ heardJ' = heardJ \cup {m}
  /\ UNCHANGED <<st, left, turn, said, res, nres, up, stopped, crashed, waitR, spool, heard, seen>>

Remove(m) ==
  /\ up /\ m \in spool /\ m \in heardJ /\ (NoKey => m \notin heard /\ seen[m] > 1)
  /\ spool' = spool \ {m}
  /\ UNCHANGED <<st, left, turn, said, res, nres, up, stopped, crashed, waitR, heardJ, heard, seen>>

(* The parent's next request takes it: one journal line, written before *)
(* the request leaves, so a resumed conversation holds it exactly once.  *)
Deliver(m) ==
  /\ up /\ m \in heard
  /\ heard' = heard \ {m} /\ seen' = [seen EXCEPT ![m] = @ + 1]
  /\ UNCHANGED <<st, left, turn, said, res, nres, up, stopped, crashed, waitR, spool, heardJ>>

Work(c) == Answer(c) \/ Apply(c) \/ Return(c) \/ ApplyBack(c) \/ StopSite(c) \/ Tell(c)
             \/ AskParent(c) \/ AnswerChild(c)

Next ==
  \/ \E c \in Kids : Start(c) \/ Work(c) \/ Continue(c)
  \/ Wait \/ Interrupt \/ Crash \/ Resume
  \/ \E m \in Msgs : Take(m) \/ Note(m) \/ Remove(m) \/ Deliver(m)

Spec == Init /\ [][Next]_vars
FairSpec == Spec /\ WF_vars(Apply("b")) /\ WF_vars(Resume)

(* --- What must hold --- *)

(* Each turn of a child gives its parent at most one result. *)
OneResult == \A c \in Kids : nres[c] <= turn[c]

(* A child whose last word was applied is never told as stopped or lost. *)
ReportKept == \A c \in Kids :
  (st[c] = "told" /\ res[c] \in {"stopped", "lost"}) => ~Said(c)

(* A message from outside enters the conversation at most once. *)
NoDouble == \A m \in Msgs : seen[m] <= 1

(* A message that was written is in the spool, in the journal, or (while *)
(* the host lives) in its memory: a crash cannot make it vanish.          *)
Accounted == \A m \in Msgs : m \in spool \/ m \in heardJ \/ (up /\ m \in heard)

(* While a child is open and nobody stopped, some agent's own step is     *)
(* possible: waiting never forms a ring.                                  *)
NotStuck == (Run /\ \E c \in Kids : Open(c)) => ENABLED (\E c \in Kids : Work(c))

(* A child whose answer has arrived takes its next step, whatever its    *)
(* sibling's provider does.                                              *)
Unheld == (st["b"] = "arrived") ~> (st["b"] # "arrived")

(* Probes: what is NOT promised. *)
NeverLost == \A c \in Kids : res[c] # "lost"
=============================================================================
