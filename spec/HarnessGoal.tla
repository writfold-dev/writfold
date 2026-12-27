---------------------------- MODULE HarnessGoal ----------------------------
(***************************************************************************)
(* A goal that holds a session (#460, #1601;                               *)
(* docs/rfcs/2026-12-26-a-goal-holds-the-session.md).                      *)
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
(* check, works, starts a marked task, claims that the end is reached, or  *)
(* says it is done), and so on. A goal has a check or is in words. The     *)
(* check passes or not as the world stands; a pass is a receipt, fresh     *)
(* when it was filed after the goal's approval. The check is a gate or a   *)
(* command. A gate's pass is Core's receipt: it is gone when the tree      *)
(* moves, and nothing else takes it away. A command's pass is the host's   *)
(* own record of the main agent's last call: any call that returns after   *)
(* it, the operator's prompt and a crash take it away.                     *)
(* A goal in words has no check: only the operator ends it. A claim        *)
(* puts one box before the operator (yes, it is reached; no, go on) and    *)
(* the session is `asking` until it is answered; claims are counted from   *)
(* the operator's last prompt. The operator may set a goal, add to it, end *)
(* it, send a prompt and stop a turn at any time. Esc at a claim's box     *)
(* closes the box and the turn goes on; the next one stops the turn. The   *)
(* process may crash; a resume starts nothing and reads the goal from the  *)
(* journal, which has every approval and every end before it is shown.     *)
(*                                                                         *)
(* Beyond the draft beside the RFC (which stays as it was reviewed): the   *)
(* two kinds of check (`late`, WorkKeeps, CommandKeeps, GatePassStands,    *)
(* CommandPassIsLast), the two keys of Esc (EscBox, OneKeyStops,           *)
(* BoxClosesFirst), and the journal's own copy of the goal (`disk`, Write, *)
(* ShowFirst, ShownEndHolds, ShownApprovalHolds).                          *)
(*                                                                         *)
(* Mutants (each must fail the property its configuration names):          *)
(*   GoalByModel       the model sets a goal                               *)
(*   ClaimMeets        the model's "done" ends the goal as reached         *)
(*   ClaimSays         the model's claim ends the goal as said             *)
(*   ClaimUncounted    a claim is not counted                              *)
(*   WordsMet          a receipt reaches a goal in words                   *)
(*   WakeWhileAsking   a wake starts a turn while a claim is unanswered    *)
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
(*   WorkKeeps         a gate's pass outlives the model's work             *)
(*   CommandKeeps      a command's pass outlives a later call, the         *)
(*                     operator's prompt, or a crash (one configuration    *)
(*                     each)                                               *)
(*   OneKeyStops       one Esc closes a claim's box and stops the turn     *)
(*   ShowFirst         what the operator says of the goal while a turn     *)
(*                     runs is shown at once and written at the worker's   *)
(*                     next step                                           *)
(*                                                                         *)
(* Probes (each reaches the state its name denies):                        *)
(*   Reached   a goal ends on a fresh receipt                              *)
(*   ReachedByCommand   and so does one whose check is a command           *)
(*   Spent     a goal stands held with its allowance spent                 *)
(*   Waits     a goal waits for a task whose end will start a turn         *)
(*   Asks      a claim is before the operator                              *)
(*   SaidYes   the operator's yes on a claim ends a goal in words          *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS Grant, TurnFuel, StopBound, WakeBound, Kinds,
          MaxSets, MaxMore, MaxPrompts, MaxEsc, MaxFails, MaxFlips, MaxCrashes,
          GoalByModel, ClaimMeets, StaleMeets, SettleOwing, ResetOnWake,
          ResetOnPrompt, WakeAtZero, WakeAfterEnd, WakeAfterStop, ResumeStarts,
          SilentEnd, SetStartsNothing, OwnFuel, FreeRequests,
          ClaimSays, ClaimUncounted, WordsMet, WakeWhileAsking,
          WorkKeeps, CommandKeeps, OneKeyStops, ShowFirst

VARIABLES
  goal,     \* "none" | "open" | "reached" | "said" | "dropped"
  kind,     \* "gate" | "command" (the check says it) | "words" (only the operator)
  claims,   \* claims the model may still make before the operator's next prompt
  left,     \* model requests the goal has left
  turn,     \* "idle" | "model" | "acting" | "stopping" | "asking" (a claim's box)
  tf,       \* requests the running turn's root has left
  blocked,  \* how often this turn's stop was refused
  last,     \* how the last turn ended, as the engine holds it
  task,     \* the marked task: "none" | "running" | "ended" (ended, not told)
  wakes,    \* wakes since the operator's last prompt
  world,    \* the check would pass now
  receipt,  \* a pass of the check: "none" | "old" (before the approval) | "fresh"
  late,     \* ghost: what came after a fresh pass that should have taken it away
  disk,     \* the goal and its kind as the journal has them
  phase,    \* "Up" | "Down"
  granted,  \* ghost: requests the operator granted to this goal
  made,     \* ghost: requests made under this goal
  setBy,    \* ghost: who set the goal
  saidBy,   \* ghost: who said that it is reached
  boxes,    \* ghost: claims shown since the operator's last prompt
  reachedOn,\* ghost: the receipt a goal was reached on
  why,      \* ghost: how the last turn really ended
  bad,      \* ghost: what happened that must never happen
  n         \* counters that bound the operator, the world and the faults

vars == <<goal, kind, claims, left, turn, tf, blocked, last, task, wakes, world,
          receipt, late, disk, phase, granted, made, setBy, saidBy, boxes, reachedOn,
          why, bad, n>>

Over == {"reached", "said", "dropped"}
Ends == {"none", "settled", "unsettled", "stopped", "failed", "spent", "resumed"}
Cap == Grant + MaxMore
(* How a turn ends by itself, as the task kernel reads it (`Last::ByItself`). *)
ByItself == {"settled", "unsettled", "spent"}

TypeOK ==
  /\ goal \in {"none", "open"} \cup Over
  /\ left \in 0..Cap
  /\ turn \in {"idle", "model", "acting", "stopping", "asking"}
  /\ kind \in {"gate", "command", "words"}
  /\ late \in {"no", "moved", "call", "prompt", "crash"}
  /\ disk \in [goal : {"none", "open"} \cup Over, kind : {"gate", "command", "words"}]
  /\ claims \in 0..StopBound
  /\ boxes \in 0..(StopBound + 1)
  /\ blocked \in 0..StopBound
  /\ last \in Ends /\ why \in Ends
  /\ task \in {"none", "running", "ended"}
  /\ world \in BOOLEAN
  /\ receipt \in {"none", "old", "fresh"}
  /\ phase \in {"Up", "Down"}

Init ==
  /\ goal = "none" /\ left = 0 /\ turn = "idle" /\ tf = 0 /\ blocked = 0
  /\ kind = "gate" /\ claims = 0 /\ saidBy = "nobody" /\ boxes = 0
  /\ late = "no" /\ disk = [goal |-> "none", kind |-> "gate"]
  /\ last = "none" /\ why = "none" /\ task = "none" /\ wakes = 0
  /\ world \in BOOLEAN
  /\ receipt = IF world THEN "fresh" ELSE "none"
  /\ phase = "Up"
  /\ granted = 0 /\ made = 0 /\ setBy = "nobody" /\ reachedOn = "none" /\ bad = {}
  /\ n = [sets |-> 0, more |-> 0, prompts |-> 0, esc |-> 0, fails |-> 0,
          flips |-> 0, crashes |-> 0]

Bump(k) == n' = [n EXCEPT ![k] = @ + 1]
Aged == IF receipt = "none" THEN "none" ELSE "old"

(* What comes after a pass: the model's work ("moved"), another call that  *)
(* returned, the operator's prompt, a crash. For a command the model's     *)
(* work is a call. `Kept`: the pass outlives it. `late` holds the first    *)
(* that a pass should not have outlived, and "no" while there is none.     *)
What(x) == IF kind = "command" /\ x = "moved" THEN "call" ELSE x
Kept(x) == IF kind = "command" THEN What(x) \in CommandKeeps
           ELSE x # "moved" \/ WorkKeeps
Came(x) ==
  /\ receipt' = IF Kept(x) THEN receipt ELSE "none"
  /\ late' = IF ~Kept(x) THEN "no"
             ELSE IF receipt = "fresh" /\ late = "no" /\ (kind = "command" \/ x = "moved")
               THEN What(x) ELSE late

(* The journal has the goal as the session has it. `Lagging`: only the     *)
(* mutant ShowFirst lets a running turn show first and write later.        *)
Writes(g, k) == disk' = [goal |-> g, kind |-> k]
Lagging == ShowFirst /\ turn # "idle"

(* The operator approves a goal: a check and an allowance. At idle that    *)
(* starts a turn, as a prompt does; a turn that runs goes on under it.     *)
OpSet ==
  /\ phase = "Up" /\ goal # "open" /\ n.sets < MaxSets /\ Bump("sets")
  /\ goal' = "open" /\ left' = Grant /\ granted' = Grant /\ made' = 0
  /\ setBy' = "operator" /\ receipt' = Aged /\ late' = "no" /\ wakes' = 0
  /\ kind' \in Kinds /\ claims' = StopBound /\ boxes' = 0 /\ saidBy' = "nobody"
  /\ tf' = Grant
  /\ IF Lagging THEN UNCHANGED disk ELSE Writes("open", kind')
  /\ IF turn = "idle" /\ ~SetStartsNothing
       THEN turn' = "model" /\ blocked' = 0
       ELSE UNCHANGED <<turn, blocked>>
  /\ UNCHANGED <<last, task, world, phase, reachedOn, why, bad>>

(* Mutant only: the model sets a goal for itself.                          *)
ModelSets ==
  /\ GoalByModel /\ turn = "acting" /\ goal # "open" /\ n.sets < MaxSets /\ Bump("sets")
  /\ goal' = "open" /\ left' = Grant /\ granted' = Grant /\ made' = 0
  /\ setBy' = "model" /\ receipt' = Aged /\ late' = "no" /\ tf' = Grant /\ turn' = "model"
  /\ kind' \in Kinds /\ claims' = StopBound /\ boxes' = 0 /\ saidBy' = "nobody"
  /\ Writes("open", kind')
  /\ UNCHANGED <<blocked, last, task, wakes, world, phase, reachedOn, why, bad>>

(* The operator adds a request to an open goal; at idle that starts a turn. *)
OpMore ==
  /\ phase = "Up" /\ goal = "open" /\ n.more < MaxMore /\ Bump("more")
  /\ left' = left + 1 /\ granted' = granted + 1 /\ wakes' = 0
  /\ IF turn = "idle"
       THEN turn' = "model" /\ blocked' = 0 /\ tf' = left + 1
       ELSE tf' = tf + 1 /\ UNCHANGED <<turn, blocked>>
  /\ UNCHANGED <<goal, kind, claims, last, task, world, receipt, late, disk, phase, made,
                 setBy, saidBy, boxes, reachedOn, why, bad>>

(* The operator ends the goal by word: reached, or dropped. A turn that    *)
(* runs goes on as a plain turn; a claim's box is closed by it.            *)
OpEnd ==
  /\ phase = "Up" /\ goal = "open"
  /\ goal' \in {"said", "dropped"}
  /\ saidBy' = IF goal' = "said" THEN "operator" ELSE saidBy
  /\ turn' = IF turn = "asking" THEN "model" ELSE turn
  /\ IF Lagging THEN UNCHANGED disk ELSE Writes(goal', kind)
  /\ UNCHANGED <<kind, claims, left, tf, blocked, last, task, wakes, world, receipt, late,
                 phase, granted, made, setBy, boxes, reachedOn, why, bad, n>>

(* The operator answers the claim's box. Yes ends the goal as said; no     *)
(* lets the turn go on. Either is told to the model.                       *)
OpYes ==
  /\ phase = "Up" /\ turn = "asking" /\ goal = "open"
  /\ goal' = "said" /\ saidBy' = "operator" /\ turn' = "model"
  /\ Writes("said", kind)
  /\ UNCHANGED <<kind, claims, left, tf, blocked, last, task, wakes, world, receipt, late,
                 phase, granted, made, setBy, boxes, reachedOn, why, bad, n>>

OpNo ==
  /\ phase = "Up" /\ turn = "asking"
  /\ turn' = "model"
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, last, task, wakes, world, receipt,
                 late, disk, phase, granted, made, setBy, saidBy, boxes, reachedOn, why, bad, n>>

(* Esc at the claim's box: the box is closed with no answer, and the turn  *)
(* goes on. It stops nothing.                                              *)
EscBox ==
  /\ phase = "Up" /\ turn = "asking" /\ n.esc < MaxEsc /\ Bump("esc")
  /\ turn' = "model"
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, last, task, wakes, world, receipt,
                 late, disk, phase, granted, made, setBy, saidBy, boxes, reachedOn, why, bad>>

(* The operator sends a prompt: a turn at idle, a message to a turn that   *)
(* runs. It clears an ended goal. Under a goal it does not start the       *)
(* allowance again.                                                        *)
OpPrompt ==
  /\ phase = "Up" /\ turn # "asking" /\ n.prompts < MaxPrompts /\ Bump("prompts")
  /\ claims' = IF goal = "open" THEN StopBound ELSE claims
  /\ boxes' = 0
  /\ goal' = IF goal \in Over THEN "none" ELSE goal
  /\ wakes' = 0
  /\ left' = IF goal = "open" /\ ResetOnPrompt THEN Grant ELSE left
  /\ tf' = IF goal = "open" THEN (IF ResetOnPrompt THEN Grant ELSE IF turn = "idle" THEN left ELSE tf)
           ELSE TurnFuel
  /\ IF turn = "idle"
       THEN turn' = "model" /\ blocked' = 0 /\ task' = IF task = "ended" THEN "none" ELSE task
       ELSE UNCHANGED <<turn, blocked, task>>
  /\ IF goal = "open" THEN Came("prompt") ELSE UNCHANGED <<receipt, late>>
  /\ Writes(goal', kind)
  /\ UNCHANGED <<kind, last, world, phase, granted, made, setBy, saidBy, reachedOn, why, bad>>

(* The operator stops the turn, with no box open. Mutant only: one key     *)
(* closes a claim's box and stops the turn.                                *)
Esc ==
  /\ phase = "Up" /\ turn # "idle" /\ n.esc < MaxEsc /\ Bump("esc")
  /\ turn # "asking" \/ OneKeyStops
  /\ turn' = "idle" /\ last' = "stopped" /\ why' = "stopped"
  /\ bad' = IF turn = "asking" THEN bad \cup {"stoppedAtBox"} ELSE bad
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, task, wakes, world, receipt, late,
                 disk, phase, granted, made, setBy, saidBy, boxes, reachedOn>>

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
  /\ UNCHANGED <<goal, kind, claims, blocked, wakes, world, receipt, late, disk, phase,
                 granted, setBy, saidBy, boxes, reachedOn>>

(* Nothing is left: the turn ends, and says so.                            *)
OutOfRequests ==
  /\ phase = "Up" /\ turn = "model" /\ tf = 0
  /\ turn' = "idle" /\ why' = "spent"
  /\ last' = IF SilentEnd THEN last ELSE "spent"
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, task, wakes, world, receipt, late,
                 disk, phase, granted, made, setBy, saidBy, boxes, reachedOn, bad, n>>

(* The model runs the check: a pass is a receipt, filed now.               *)
Gate ==
  /\ turn = "acting" /\ turn' = "model"
  /\ receipt' = (IF world THEN "fresh" ELSE "none") /\ late' = "no"
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, last, task, wakes, world, disk, phase,
                 granted, made, setBy, saidBy, boxes, reachedOn, why, bad, n>>

(* The model works: the tree moves, so a pass is gone, and the check may   *)
(* pass afterwards or not.                                                 *)
Work ==
  /\ turn = "acting" /\ turn' = "model" /\ n.flips < MaxFlips /\ Bump("flips")
  /\ world' \in BOOLEAN /\ Came("moved")
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, last, task, wakes, disk, phase,
                 granted, made, setBy, saidBy, boxes, reachedOn, why, bad>>

(* The model starts a marked task: a command that watches an outside job.  *)
StartTask ==
  /\ turn = "acting" /\ turn' = "model" /\ task = "none" /\ task' = "running"
  /\ Came("call")
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, last, wakes, world, disk, phase,
                 granted, made, setBy, saidBy, boxes, reachedOn, why, bad, n>>

(* The model says it is done: the stop site is asked.                      *)
Done ==
  /\ turn = "acting" /\ turn' = "stopping"
  /\ UNCHANGED <<goal, kind, claims, left, tf, blocked, last, task, wakes, world, receipt,
                 late, disk, phase, granted, made, setBy, saidBy, boxes, reachedOn, why, bad, n>>

(* The model claims that the end is reached. While it has a claim left the *)
(* box is put before the operator and the session is `asking`; with none   *)
(* left it is told so at once and the turn goes on. The claim ends nothing. *)
(* It is a call as any other.                                              *)
Claim ==
  /\ turn = "acting" /\ goal = "open"
  /\ Came("call")
  /\ IF ClaimSays
       THEN /\ goal' = "said" /\ saidBy' = "model" /\ turn' = "model"
            /\ Writes("said", kind)
            /\ UNCHANGED <<claims, boxes>>
       ELSE /\ UNCHANGED <<goal, saidBy, disk>>
            /\ IF claims > 0
                 THEN /\ turn' = "asking"
                      /\ claims' = IF ClaimUncounted THEN claims ELSE claims - 1
                      /\ boxes' = IF boxes <= StopBound THEN boxes + 1 ELSE boxes
                 ELSE turn' = "model" /\ UNCHANGED <<claims, boxes>>
  /\ UNCHANGED <<kind, left, tf, blocked, last, task, wakes, world, phase,
                 granted, made, setBy, reachedOn, why, bad, n>>

Act == Gate \/ Work \/ StartTask \/ Done \/ Claim

Passed == IF StaleMeets THEN receipt # "none" ELSE receipt = "fresh"
Reached == IF ClaimMeets THEN TRUE ELSE (kind # "words" \/ WordsMet) /\ Passed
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
            /\ bad' = IF late = "no" THEN bad
                      ELSE bad \cup {IF kind = "command" THEN "lateCommand" ELSE "lateGate"}
            /\ Writes("reached", kind)
            /\ UNCHANGED blocked
       ELSE IF Owed
         THEN /\ IF blocked < StopBound
                   THEN turn' = "model" /\ blocked' = blocked + 1 /\ UNCHANGED <<last, why>>
                   ELSE turn' = "idle" /\ last' = "unsettled" /\ why' = "unsettled"
                        /\ UNCHANGED blocked
              /\ UNCHANGED <<goal, reachedOn, bad, disk>>
         ELSE /\ turn' = "idle" /\ last' = "settled" /\ why' = "settled"
              /\ bad' = IF goal = "open" /\ ~Waiting THEN bad \cup {"owing"} ELSE bad
              /\ UNCHANGED <<goal, reachedOn, blocked, disk>>
  /\ UNCHANGED <<kind, claims, left, tf, task, wakes, world, receipt, late, phase, granted,
                 made, setBy, saidBy, boxes, n>>

(* The marked task ends: the outside job is over.                          *)
TaskEnds ==
  /\ phase = "Up" /\ task = "running" /\ task' = "ended"
  /\ UNCHANGED <<goal, kind, claims, left, turn, tf, blocked, last, wakes, world, receipt,
                 late, disk, phase, granted, made, setBy, saidBy, boxes, reachedOn, why, bad, n>>

WakeOk == IF goal = "open" THEN left > 0 \/ WakeAtZero ELSE wakes < WakeBound

(* The host starts a turn with the note of the task's end. Under a goal    *)
(* the turn draws on the goal's allowance.                                 *)
Wake ==
  /\ phase = "Up" /\ task = "ended"
  /\ turn = "idle" \/ (WakeWhileAsking /\ turn = "asking")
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
                \cup (IF turn = "asking" THEN {"whileAsking"} ELSE {})
  /\ UNCHANGED <<goal, kind, claims, last, world, receipt, late, disk, phase, granted, made,
                 setBy, saidBy, boxes, reachedOn, why, n>>

(* The outside changes whether the check would pass.                       *)
Flip ==
  /\ n.flips < MaxFlips /\ Bump("flips") /\ world' = ~world
  /\ UNCHANGED <<goal, kind, claims, left, turn, tf, blocked, last, task, wakes, receipt,
                 late, disk, phase, granted, made, setBy, saidBy, boxes, reachedOn, why, bad>>

(* The process dies: the turn is gone and a running task is lost. The      *)
(* goal as the journal has it, its allowance and a gate's receipts are on  *)
(* disk; a command's pass is not. What the session held is what the        *)
(* operator was shown: an end or an approval that the journal does not     *)
(* have is lost.                                                           *)
Crash ==
  /\ phase = "Up" /\ n.crashes < MaxCrashes /\ Bump("crashes")
  /\ phase' = "Down" /\ turn' = "idle" /\ tf' = 0 /\ blocked' = 0
  /\ last' = "resumed" /\ why' = "resumed"
  /\ task' = IF task = "running" THEN "none" ELSE task
  /\ goal' = disk.goal /\ kind' = disk.kind
  /\ Came("crash")
  /\ bad' = bad \cup (IF goal # "open" /\ disk.goal = "open" THEN {"endLost"} ELSE {})
                \cup (IF goal = "open" /\ disk.goal # "open" THEN {"approvalLost"} ELSE {})
  /\ UNCHANGED <<claims, left, wakes, world, disk, granted, made, setBy, saidBy, boxes,
                 reachedOn>>

(* The session is opened again. Nothing starts.                            *)
Resume ==
  /\ phase = "Down" /\ phase' = "Up"
  /\ IF ResumeStarts /\ goal = "open" /\ left > 0
       THEN turn' = "model" /\ tf' = left /\ bad' = bad \cup {"resume"}
       ELSE UNCHANGED <<turn, tf, bad>>
  /\ UNCHANGED <<goal, kind, claims, left, blocked, last, task, wakes, world, receipt,
                 late, disk, granted, made, setBy, saidBy, boxes, reachedOn, why, n>>

(* Mutant ShowFirst only: the worker's next step writes what was shown.    *)
Write ==
  /\ phase = "Up" /\ disk # [goal |-> goal, kind |-> kind]
  /\ disk' = [goal |-> goal, kind |-> kind]
  /\ UNCHANGED <<goal, kind, claims, left, turn, tf, blocked, last, task, wakes, world,
                 receipt, late, phase, granted, made, setBy, saidBy, boxes, reachedOn, why,
                 bad, n>>

Next ==
  \/ OpSet \/ ModelSets \/ OpMore \/ OpEnd \/ OpYes \/ OpNo \/ EscBox \/ OpPrompt \/ Esc
  \/ Request \/ OutOfRequests \/ Act \/ StopJudged
  \/ TaskEnds \/ Wake \/ Flip \/ Crash \/ Resume \/ Write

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

(* A goal in words is never reached: only the operator's word ends it.     *)
WordsNeverReached == goal = "reached" => kind # "words"

(* A gate's pass that reaches a goal was filed on the tree as it stands.   *)
GatePassStands == "lateGate" \notin bad

(* A command's pass that reaches a goal was the main agent's last call,    *)
(* in this process and since the operator's last prompt.                   *)
CommandPassIsLast == "lateCommand" \notin bad

(* That it is reached is said by the operator only: `/goal done`, or yes   *)
(* on the claim's box. The model's claim says nothing.                     *)
SaidByOperator == goal = "said" => saidBy = "operator"

(* No row of claims without the operator between: at most the stop's bound *)
(* of boxes since the operator's last prompt.                              *)
ClaimsBounded == boxes <= StopBound

(* Nothing is started by the host while a claim is before the operator.    *)
QuietWhileAsking == "whileAsking" \notin bad
AskingHasGoal == turn = "asking" => goal = "open"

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

(* The operator's stop is never the key that closed a claim's box.         *)
BoxClosesFirst == "stoppedAtBox" \notin bad

(* What was shown as ended is not open at the resume, and what was shown   *)
(* as approved is there.                                                   *)
ShownEndHolds == "endLost" \notin bad
ShownApprovalHolds == "approvalLost" \notin bad

(* What the engine holds of the last turn's end is how it ended.           *)
SaidIsTrue == turn = "idle" => last = why

(* A session with an open goal that stands still has a reason to say.      *)
HeldSaysWhy == Held => last \in {"settled", "unsettled", "stopped", "failed", "spent", "resumed"}

(* The word is true: a session that says `held` is not about to be        *)
(* started by the host.                                                    *)
HeldIsQuiet == Held => ~ENABLED Wake

(* Liveness: an open goal is reached or ended, or the session comes to    *)
(* stand still with its reason said, or a claim is before the operator.    *)
(* It does not work or wait for ever.                                      *)
Live ==
  (goal = "open" /\ phase = "Up") ~>
    (goal # "open" \/ phase = "Down" \/ Held \/ turn = "asking")

(* Probe targets, each expected to be violated.                            *)
NeverReached == goal # "reached"
NeverSpent == ~(Held /\ left = 0)
NeverWaits == ~(goal = "open" /\ turn = "idle" /\ phase = "Up" /\ Waits)
NeverAsks == turn # "asking"
NeverSaidYes == ~(goal = "said" /\ kind = "words" /\ boxes > 0)
NeverReachedByCommand == ~(goal = "reached" /\ kind = "command")

=============================================================================
