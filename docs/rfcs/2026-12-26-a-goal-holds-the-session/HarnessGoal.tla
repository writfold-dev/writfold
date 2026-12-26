---------------------------- MODULE HarnessGoal ----------------------------
(***************************************************************************)
(* A goal that holds a session: a draft                                    *)
(* (docs/rfcs/2026-12-26-a-goal-holds-the-session.md).                     *)
(*                                                                         *)
(* One main agent, one goal, one marked background task, one check.        *)
(* HarnessTask.tla is the task and its wake; HarnessJournal.tla the        *)
(* journal. This model is what a goal adds between them: who sets and ends *)
(* it, one allowance of model requests for all its turns, a stop site that *)
(* refuses an end while the check has no fresh pass, a wake that starts a  *)
(* turn out of the same allowance, and the word a session says when it     *)
(* stands still.                                                           *)
(*                                                                         *)
(* A turn is: a request (charged), then one act of the model (it runs the  *)
(* check, works, starts a marked task, or says it is done), and so on. The *)
(* check passes or not as the world stands; a pass is a receipt, fresh     *)
(* when it was filed after the goal's approval, and gone when the tree     *)
(* moves. The operator may set a goal, add to it, end it, send a prompt    *)
(* and stop a turn at any time. The process may crash; a resume starts     *)
(* nothing.                                                                *)
(*                                                                         *)
(* Mutants (each must fail the property its configuration names):          *)
(*   GoalByModel       the model sets a goal                               *)
(*   ClaimMeets        the model's "done" ends the goal as reached         *)
(*   StaleMeets        a pass filed before the approval counts             *)
(*   SettleOwing       the stop site passes with the goal open             *)
(*   ResetOnWake       a woken turn starts the allowance again             *)
(*   ResetOnPrompt     so does a prompt                                    *)
(*   WakeAtZero        a wake starts a turn with nothing left              *)
(*   WakeAfterEnd      a wake starts a turn after the goal ended           *)
(*   WakeAfterStop     a wake starts a turn after the operator's stop      *)
(*   ResumeStarts      a resume starts a turn                              *)
(*   SilentEnd         a turn that ran out of requests does not say so     *)
(*   SetStartsNothing  approving a goal at idle starts no turn             *)
(*   OwnFuel           a woken turn has a turn's own requests              *)
(*   FreeRequests      requests under a goal are not charged (liveness)    *)
(*                                                                         *)
(* Probes (each reaches the state its name denies):                        *)
(*   Reached   a goal ends on a fresh receipt                              *)
(*   Spent     a goal stands held with its allowance spent                 *)
(*   Waits     a goal waits for a task whose end will start a turn         *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS Grant, TurnFuel, StopBound, WakeBound,
          MaxSets, MaxMore, MaxPrompts, MaxEsc, MaxFails, MaxFlips, MaxCrashes,
          GoalByModel, ClaimMeets, StaleMeets, SettleOwing, ResetOnWake,
          ResetOnPrompt, WakeAtZero, WakeAfterEnd, WakeAfterStop, ResumeStarts,
          SilentEnd, SetStartsNothing, OwnFuel, FreeRequests

VARIABLES
  goal,     \* "none" | "open" | "reached" | "said" | "dropped"
  left,     \* model requests the goal has left
  turn,     \* "idle" | "model" | "acting" | "stopping"
  tf,       \* requests the running turn's root has left
  blocked,  \* how often this turn's stop was refused
  last,     \* how the last turn ended, as the engine holds it
  task,     \* the marked task: "none" | "running" | "ended" (ended, not told)
  wakes,    \* wakes since the operator's last prompt
  world,    \* the check would pass now
  receipt,  \* a pass of the check: "none" | "old" (before the approval) | "fresh"
  phase,    \* "Up" | "Down"
  granted,  \* ghost: requests the operator granted to this goal
  made,     \* ghost: requests made under this goal
  setBy,    \* ghost: who set the goal
  reachedOn,\* ghost: the receipt a goal was reached on
  why,      \* ghost: how the last turn really ended
  bad,      \* ghost: what happened that must never happen
  n         \* counters that bound the operator, the world and the faults

vars == <<goal, left, turn, tf, blocked, last, task, wakes, world, receipt, phase,
          granted, made, setBy, reachedOn, why, bad, n>>

Over == {"reached", "said", "dropped"}
Ends == {"none", "settled", "unsettled", "stopped", "failed", "spent", "resumed"}
Cap == Grant + MaxMore
(* How a turn ends by itself, as the task kernel reads it (`Last::ByItself`). *)
ByItself == {"settled", "unsettled", "spent"}

TypeOK ==
  /\ goal \in {"none", "open"} \cup Over
  /\ left \in 0..Cap
  /\ turn \in {"idle", "model", "acting", "stopping"}
  /\ blocked \in 0..StopBound
  /\ last \in Ends /\ why \in Ends
  /\ task \in {"none", "running", "ended"}
  /\ world \in BOOLEAN
  /\ receipt \in {"none", "old", "fresh"}
  /\ phase \in {"Up", "Down"}

Init ==
  /\ goal = "none" /\ left = 0 /\ turn = "idle" /\ tf = 0 /\ blocked = 0
  /\ last = "none" /\ why = "none" /\ task = "none" /\ wakes = 0
  /\ world \in BOOLEAN
  /\ receipt = IF world THEN "fresh" ELSE "none"
  /\ phase = "Up"
  /\ granted = 0 /\ made = 0 /\ setBy = "nobody" /\ reachedOn = "none" /\ bad = {}
  /\ n = [sets |-> 0, more |-> 0, prompts |-> 0, esc |-> 0, fails |-> 0,
          flips |-> 0, crashes |-> 0]

Bump(k) == n' = [n EXCEPT ![k] = @ + 1]
Aged == IF receipt = "none" THEN "none" ELSE "old"

(* The operator approves a goal: a check and an allowance. At idle that    *)
(* starts a turn, as a prompt does; a turn that runs goes on under it.     *)
OpSet ==
  /\ phase = "Up" /\ goal # "open" /\ n.sets < MaxSets /\ Bump("sets")
  /\ goal' = "open" /\ left' = Grant /\ granted' = Grant /\ made' = 0
  /\ setBy' = "operator" /\ receipt' = Aged /\ wakes' = 0
  /\ tf' = Grant
  /\ IF turn = "idle" /\ ~SetStartsNothing
       THEN turn' = "model" /\ blocked' = 0
       ELSE UNCHANGED <<turn, blocked>>
  /\ UNCHANGED <<last, task, world, phase, reachedOn, why, bad>>

(* Mutant only: the model sets a goal for itself.                          *)
ModelSets ==
  /\ GoalByModel /\ turn = "acting" /\ goal # "open" /\ n.sets < MaxSets /\ Bump("sets")
  /\ goal' = "open" /\ left' = Grant /\ granted' = Grant /\ made' = 0
  /\ setBy' = "model" /\ receipt' = Aged /\ tf' = Grant /\ turn' = "model"
  /\ UNCHANGED <<blocked, last, task, wakes, world, phase, reachedOn, why, bad>>

(* The operator adds a request to an open goal; at idle that starts a turn. *)
OpMore ==
  /\ phase = "Up" /\ goal = "open" /\ n.more < MaxMore /\ Bump("more")
  /\ left' = left + 1 /\ granted' = granted + 1 /\ wakes' = 0
  /\ IF turn = "idle"
       THEN turn' = "model" /\ blocked' = 0 /\ tf' = left + 1
       ELSE tf' = tf + 1 /\ UNCHANGED <<turn, blocked>>
  /\ UNCHANGED <<goal, last, task, world, receipt, phase, made, setBy, reachedOn, why, bad>>

(* The operator ends the goal by word: reached, or dropped. A turn that    *)
(* runs goes on as a plain turn.                                           *)
OpEnd ==
  /\ phase = "Up" /\ goal = "open"
  /\ goal' \in {"said", "dropped"}
  /\ UNCHANGED <<left, turn, tf, blocked, last, task, wakes, world, receipt, phase,
                 granted, made, setBy, reachedOn, why, bad, n>>

(* The operator sends a prompt: a turn at idle, a message to a turn that   *)
(* runs. It clears an ended goal. Under a goal it does not start the       *)
(* allowance again.                                                        *)
OpPrompt ==
  /\ phase = "Up" /\ n.prompts < MaxPrompts /\ Bump("prompts")
  /\ goal' = IF goal \in Over THEN "none" ELSE goal
  /\ wakes' = 0
  /\ left' = IF goal = "open" /\ ResetOnPrompt THEN Grant ELSE left
  /\ tf' = IF goal = "open" THEN (IF ResetOnPrompt THEN Grant ELSE IF turn = "idle" THEN left ELSE tf)
           ELSE TurnFuel
  /\ IF turn = "idle"
       THEN turn' = "model" /\ blocked' = 0 /\ task' = IF task = "ended" THEN "none" ELSE task
       ELSE UNCHANGED <<turn, blocked, task>>
  /\ UNCHANGED <<last, world, receipt, phase, granted, made, setBy, reachedOn, why, bad>>

(* The operator stops the turn.                                            *)
Esc ==
  /\ phase = "Up" /\ turn # "idle" /\ n.esc < MaxEsc /\ Bump("esc")
  /\ turn' = "idle" /\ last' = "stopped" /\ why' = "stopped"
  /\ UNCHANGED <<goal, left, tf, blocked, task, wakes, world, receipt, phase,
                 granted, made, setBy, reachedOn, bad>>

Charged == goal = "open" /\ ~FreeRequests

(* A model request: charged before it leaves. It is answered, or it fails  *)
(* for good. An ended task is told with it.                                *)
Request ==
  /\ phase = "Up" /\ turn = "model" /\ tf > 0
  /\ tf' = IF goal = "open" /\ FreeRequests THEN tf ELSE tf - 1
  /\ left' = IF Charged /\ left > 0 THEN left - 1 ELSE left
  /\ made' = IF goal = "open" /\ made <= Cap THEN made + 1 ELSE made
  /\ bad' = IF goal = "open" /\ left = 0 THEN bad \cup {"atZero"} ELSE bad
  /\ task' = IF task = "ended" THEN "none" ELSE task
  /\ \/ turn' = "acting" /\ UNCHANGED <<last, why, n>>
     \/ /\ n.fails < MaxFails /\ Bump("fails")
        /\ turn' = "idle" /\ last' = "failed" /\ why' = "failed"
  /\ UNCHANGED <<goal, blocked, wakes, world, receipt, phase, granted, setBy, reachedOn>>

(* Nothing is left: the turn ends, and says so.                            *)
OutOfRequests ==
  /\ phase = "Up" /\ turn = "model" /\ tf = 0
  /\ turn' = "idle" /\ why' = "spent"
  /\ last' = IF SilentEnd THEN last ELSE "spent"
  /\ UNCHANGED <<goal, left, tf, blocked, task, wakes, world, receipt, phase,
                 granted, made, setBy, reachedOn, bad, n>>

(* The model runs the check: a pass is a receipt, filed now.               *)
Gate ==
  /\ turn = "acting" /\ turn' = "model"
  /\ receipt' = IF world THEN "fresh" ELSE "none"
  /\ UNCHANGED <<goal, left, tf, blocked, last, task, wakes, world, phase,
                 granted, made, setBy, reachedOn, why, bad, n>>

(* The model works: the tree moves, so a pass is gone, and the check may   *)
(* pass afterwards or not.                                                 *)
Work ==
  /\ turn = "acting" /\ turn' = "model" /\ n.flips < MaxFlips /\ Bump("flips")
  /\ world' \in BOOLEAN /\ receipt' = "none"
  /\ UNCHANGED <<goal, left, tf, blocked, last, task, wakes, phase,
                 granted, made, setBy, reachedOn, why, bad>>

(* The model starts a marked task: a command that watches an outside job.  *)
StartTask ==
  /\ turn = "acting" /\ turn' = "model" /\ task = "none" /\ task' = "running"
  /\ UNCHANGED <<goal, left, tf, blocked, last, wakes, world, receipt, phase,
                 granted, made, setBy, reachedOn, why, bad, n>>

(* The model says it is done: the stop site is asked.                      *)
Done ==
  /\ turn = "acting" /\ turn' = "stopping"
  /\ UNCHANGED <<goal, left, tf, blocked, last, task, wakes, world, receipt, phase,
                 granted, made, setBy, reachedOn, why, bad, n>>

Act == Gate \/ Work \/ StartTask \/ Done

Reached == IF ClaimMeets THEN TRUE ELSE IF StaleMeets THEN receipt # "none" ELSE receipt = "fresh"
Waiting == task = "running"
Owed == goal = "open" /\ ~Reached /\ ~Waiting /\ ~SettleOwing

(* The stop site answers. A goal with a fresh pass ends as reached. An     *)
(* open goal that is not waited for refuses the end, as often as the       *)
(* stop's bound allows; then the turn ends unsettled.                      *)
StopJudged ==
  /\ phase = "Up" /\ turn = "stopping"
  /\ IF goal = "open" /\ Reached
       THEN /\ goal' = "reached" /\ reachedOn' = receipt
            /\ turn' = "idle" /\ last' = "settled" /\ why' = "settled"
            /\ UNCHANGED <<blocked, bad>>
       ELSE IF Owed
         THEN /\ IF blocked < StopBound
                   THEN turn' = "model" /\ blocked' = blocked + 1 /\ UNCHANGED <<last, why>>
                   ELSE turn' = "idle" /\ last' = "unsettled" /\ why' = "unsettled"
                        /\ UNCHANGED blocked
              /\ UNCHANGED <<goal, reachedOn, bad>>
         ELSE /\ turn' = "idle" /\ last' = "settled" /\ why' = "settled"
              /\ bad' = IF goal = "open" /\ ~Waiting THEN bad \cup {"owing"} ELSE bad
              /\ UNCHANGED <<goal, reachedOn, blocked>>
  /\ UNCHANGED <<left, tf, task, wakes, world, receipt, phase, granted, made, setBy, n>>

(* The marked task ends: the outside job is over.                          *)
TaskEnds ==
  /\ phase = "Up" /\ task = "running" /\ task' = "ended"
  /\ UNCHANGED <<goal, left, turn, tf, blocked, last, wakes, world, receipt, phase,
                 granted, made, setBy, reachedOn, why, bad, n>>

WakeOk == IF goal = "open" THEN left > 0 \/ WakeAtZero ELSE wakes < WakeBound

(* The host starts a turn with the note of the task's end. Under a goal    *)
(* the turn draws on the goal's allowance.                                 *)
Wake ==
  /\ phase = "Up" /\ turn = "idle" /\ task = "ended"
  /\ last \in ByItself \/ WakeAfterStop
  /\ goal \notin Over \/ WakeAfterEnd
  /\ WakeOk
  /\ turn' = "model" /\ blocked' = 0 /\ task' = "none"
  /\ wakes' = IF wakes < WakeBound THEN wakes + 1 ELSE wakes
  /\ left' = IF goal = "open" /\ ResetOnWake THEN Grant ELSE left
  /\ tf' = IF goal = "open" /\ ~OwnFuel THEN (IF ResetOnWake THEN Grant ELSE left) ELSE TurnFuel
  /\ bad' = bad \cup (IF goal \in Over THEN {"afterEnd"} ELSE {})
                \cup (IF last \notin ByItself THEN {"afterStop"} ELSE {})
                \cup (IF goal = "open" /\ left = 0 THEN {"atZero"} ELSE {})
  /\ UNCHANGED <<goal, last, world, receipt, phase, granted, made, setBy, reachedOn, why, n>>

(* The outside changes whether the check would pass.                       *)
Flip ==
  /\ n.flips < MaxFlips /\ Bump("flips") /\ world' = ~world
  /\ UNCHANGED <<goal, left, turn, tf, blocked, last, task, wakes, receipt, phase,
                 granted, made, setBy, reachedOn, why, bad>>

(* The process dies: the turn is gone and a running task is lost. The      *)
(* goal, its allowance and the receipts are on disk.                       *)
Crash ==
  /\ phase = "Up" /\ n.crashes < MaxCrashes /\ Bump("crashes")
  /\ phase' = "Down" /\ turn' = "idle" /\ tf' = 0 /\ blocked' = 0
  /\ last' = "resumed" /\ why' = "resumed"
  /\ task' = IF task = "running" THEN "none" ELSE task
  /\ UNCHANGED <<goal, left, wakes, world, receipt, granted, made, setBy, reachedOn, bad>>

(* The session is opened again. Nothing starts.                            *)
Resume ==
  /\ phase = "Down" /\ phase' = "Up"
  /\ IF ResumeStarts /\ goal = "open" /\ left > 0
       THEN turn' = "model" /\ tf' = left /\ bad' = bad \cup {"resume"}
       ELSE UNCHANGED <<turn, tf, bad>>
  /\ UNCHANGED <<goal, left, blocked, last, task, wakes, world, receipt,
                 granted, made, setBy, reachedOn, why, n>>

Next ==
  \/ OpSet \/ ModelSets \/ OpMore \/ OpEnd \/ OpPrompt \/ Esc
  \/ Request \/ OutOfRequests \/ Act \/ StopJudged
  \/ TaskEnds \/ Wake \/ Flip \/ Crash \/ Resume

(* The model, the host and the task take their steps; the operator, the    *)
(* world and a crash need not.                                             *)
Fair ==
  /\ WF_vars(Request) /\ WF_vars(OutOfRequests) /\ WF_vars(Act)
  /\ WF_vars(StopJudged) /\ WF_vars(TaskEnds) /\ WF_vars(Wake)

Spec == Init /\ [][Next]_vars
LiveSpec == Spec /\ Fair

-----------------------------------------------------------------------------
(* The word. `Waits`: a marked task runs, or ended untold, and its end     *)
(* starts a turn. `Held`: the goal is open and the session stands still.   *)
Waits ==
  /\ task # "none" /\ last \in ByItself /\ goal \notin Over
  /\ IF goal = "open" THEN left > 0 ELSE wakes < WakeBound
Held == goal = "open" /\ phase = "Up" /\ turn = "idle" /\ ~Waits

(* Safety. *)

(* A goal exists only by the operator's approval.                          *)
GoalByOperator == goal = "open" => setBy = "operator"

(* A goal is reached only on a pass of its check filed after its approval. *)
ReachedNeedsReceipt == goal = "reached" => reachedOn = "fresh"

(* All the requests made under a goal are within what the operator granted. *)
WithinAllowance == made <= granted

(* A turn under a goal has what the goal has left, and no more.            *)
OneAllowance == goal = "open" /\ turn # "idle" => tf = left

(* No request and no host-started turn at zero.                            *)
NoneAtZero == "atZero" \notin bad

(* No turn settles while the goal is open and nothing is waited for.       *)
NoSettleWhileOwed == "owing" \notin bad

(* Nothing is started by the host after the goal's end, until the          *)
(* operator's prompt; nor after the operator's stop; nor by a resume.      *)
QuietAfterEnd == "afterEnd" \notin bad
QuietAfterStop == "afterStop" \notin bad
ResumeStartsNothing == "resume" \notin bad

(* What the engine holds of the last turn's end is how it ended.           *)
SaidIsTrue == turn = "idle" => last = why

(* A session with an open goal that stands still has a reason to say.      *)
HeldSaysWhy == Held => last \in {"settled", "unsettled", "stopped", "failed", "spent", "resumed"}

(* The word is true: a session that says `held` is not about to be        *)
(* started by the host.                                                    *)
HeldIsQuiet == Held => ~ENABLED Wake

(* Liveness: an open goal is reached or ended, or the session comes to    *)
(* stand still with its reason said. It does not work or wait for ever.    *)
Live == (goal = "open" /\ phase = "Up") ~> (goal # "open" \/ phase = "Down" \/ Held)

(* Probe targets, each expected to be violated.                            *)
NeverReached == goal # "reached"
NeverSpent == ~(Held /\ left = 0)
NeverWaits == ~(goal = "open" /\ turn = "idle" /\ phase = "Up" /\ Waits)

=============================================================================
