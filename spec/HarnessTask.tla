------------------------------ MODULE HarnessTask ------------------------------
(***************************************************************************)
(* Background tasks in the harness (#951, #1745; RFC                       *)
(* docs/rfcs/2026-12-23-background-tasks.md, amended 25 December 2026).    *)
(* Each decision is a `native::task` kernel's; this is the order in which  *)
(* the host asks, with the process, the journal and the two agents beside  *)
(* it.                                                                     *)
(*                                                                         *)
(* Lifecycle unification (#1745): `Kinds` is a parameter carried on each   *)
(* started handle and read by no lifecycle transition. The same lifecycle  *)
(* law ("started once, ended once, told once, ended with its owner, none   *)
(* live after a resume") appears in the sibling models as:                 *)
(*   - HarnessFleet: `NoOrphan` (= `NoOrphanTask`), `OneResult` (=         *)
(*     `ToldOnce` / `OneEnd`), `AfterCrash` (= `ResumeNoneLive`),          *)
(*     `ReportKept` (= `NothingDropped`).                                  *)
(*   - HarnessAsk: `NoOrphanBox` (= `NoOrphanTask`), `ResumeHoldsNothing`  *)
(*     (= `ResumeNoneLive`), `OnlyNamedLeaves` (= `StopByIdentity`),       *)
(*     `ApprovalOnce` (= `ToldOnce`).                                      *)
(*                                                                         *)
(* Two agents, `main` and a child `kid`. A start is dispatched and then    *)
(* admitted, so a child can be stopped in between. A task's process and    *)
(* its record are apart: the process exits or is killed, and the record    *)
(* ends when the kernel is handed an event. The host hands it an exit only *)
(* once the output is at its end, or after a bounded wait, saying then     *)
(* that output may be missing. A stop is decided before the kill. The end  *)
(* line is written after the record ends, and a crash can fall between.    *)
(* An end is said in a note with the owner's next request, by the result   *)
(* of the owner's own stop or wait, or in the child's spawn result. A      *)
(* start whose process does not come up ends the task "not started", and   *)
(* is told when the starting call's result is released, not before.        *)
(*                                                                         *)
(* Waking (25 December 2026 amendment): only a task started with `wake`    *)
(* (`marked`) may wake the model; a task started in a turn the operator's  *)
(* prompt began (`attended`) wakes without spending the wake limit, while  *)
(* a task started in a woken turn spends the limit.                        *)
(*                                                                         *)
(* Mutants (each must fail): KeepOnOwnerEnd, TellTwice, PushMidCall,       *)
(* StopByPlace, WakeUnbounded, WakeAfterStop, ResumeRunning,               *)
(* OutcomeWhileRunning, SecondEndWins, StartAfterOwnerEnd,                 *)
(* DropOnChildReport, ExitBeforeDrained, NotStartedCountsAsTold,           *)
(* WakeForOperatorStop, WakeUnmarked, FreeWakeFromWoken.                   *)
(* Probe EndsInInterrupt: a task ends while an interrupt is settling.      *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxTasks, SessionLimit, AgentLimit, WakeLimit, MaxPrompts, MaxCrashes,
          Kinds,
          KeepOnOwnerEnd, TellTwice, PushMidCall, StopByPlace, WakeUnbounded,
          WakeAfterStop, ResumeRunning, OutcomeWhileRunning, SecondEndWins,
          StartAfterOwnerEnd, DropOnChildReport, ExitBeforeDrained,
          NotStartedCountsAsTold, WakeForOperatorStop, WakeUnmarked,
          FreeWakeFromWoken

Agents == {"main", "kid"}
Tasks == 1..MaxTasks
\* What an agent's call is on: nothing, a start not yet admitted, a wait, or
\* a start that failed and whose result is not yet released. That last is
\* kept apart from a later wait on the same task, which its owner has heard.
NoCall == 0
Starting == MaxTasks + 1
Failed(t) == Starting + t
Unreleased == {Failed(t) : t \in Tasks}

VARIABLES
  sitting,     \* "terminal" or "headless"
  sess,        \* "up", "down" (crashed) or "over"
  kid,         \* "off", "live", "done"
  phase,       \* per agent: "idle", "ready", "model", "call"
  pending,     \* per agent: NoCall, Starting, or the task its `wait` is on
  esc,         \* an interrupt is settling
  lastEnd,     \* how main's last turn ended
  inWoken,     \* whether main's current turn was started by a wake
  started,     \* how many tasks have been started
  rec,         \* per task: "none", "running", "ended"
  how,         \* per task: how it ended
  owner,       \* per task
  kind,        \* per task: carried Kind parameter (#1745), never read
  marked,      \* per task: started with `wake`
  attended,    \* per task: treated as attended by the wake bound
  bornInWoken, \* per task: history bit — actually started in a woken turn
  proc,        \* per task: "none", "alive", "exited", "gone"
  pipe,        \* per task: output written and not yet read
  logged,      \* per task: the journal holds its end line
  lines,       \* per task: end lines written
  told,        \* per task: how often its end has been said
  focus,       \* the task `x` was pressed on, or 0
  wakes,       \* counted wakes since the operator's last prompt
  totalWakes,  \* all wakes (free + counted) since the operator's last prompt
  prompts, crashes,
  ghost        \* the set of what went wrong

vars == <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started,
          rec, how, owner, kind, marked, attended, bornInWoken,
          proc, pipe, logged, lines, told, focus, wakes, totalWakes,
          prompts, crashes, ghost>>

DefaultKind == CHOOSE k \in Kinds : TRUE

Init ==
  /\ sitting \in {"terminal", "headless"}
  /\ sess = "up" /\ kid = "off"
  /\ phase = [a \in Agents |-> "idle"]
  /\ pending = [a \in Agents |-> NoCall]
  /\ esc = FALSE /\ lastEnd = "byItself" /\ inWoken = FALSE /\ started = 0
  /\ rec = [t \in Tasks |-> "none"]
  /\ how = [t \in Tasks |-> "none"]
  /\ owner = [t \in Tasks |-> "main"]
  /\ kind = [t \in Tasks |-> DefaultKind]
  /\ marked = [t \in Tasks |-> FALSE]
  /\ attended = [t \in Tasks |-> FALSE]
  /\ bornInWoken = [t \in Tasks |-> FALSE]
  /\ proc = [t \in Tasks |-> "none"]
  /\ pipe = [t \in Tasks |-> 0]
  /\ logged = [t \in Tasks |-> FALSE]
  /\ lines = [t \in Tasks |-> 0]
  /\ told = [t \in Tasks |-> 0]
  /\ focus = 0 /\ wakes = 0 /\ totalWakes = 0 /\ prompts = 0 /\ crashes = 0
  /\ ghost = {}

Running == {t \in Tasks : rec[t] = "running"}
RunningFor(a) == {t \in Running : owner[t] = a}
\* An end that is owed to `a`: the host says only what the journal holds.
Due(a) == {t \in Tasks : /\ rec[t] = "ended" /\ logged[t] /\ owner[t] = a
                        /\ (told[t] = 0 \/ (TellTwice /\ told[t] = 1))}
Live(a) == IF a = "main" THEN TRUE ELSE kid = "live"

\* `native::task::apply`: a running record takes the end, an ended one keeps it.
Ends(S, why) ==
  /\ rec' = [t \in Tasks |-> IF t \in S /\ rec[t] = "running" THEN "ended" ELSE rec[t]]
  /\ how' = [t \in Tasks |-> IF t \in S /\ rec[t] = "running" THEN why ELSE how[t]]

Say(S) == told' = [t \in Tasks |-> IF t \in S THEN told[t] + 1 ELSE told[t]]

---------------------------------------------------------------------------
(* The operator and the turns. *)

Prompt ==
  /\ sess = "up" /\ phase["main"] = "idle" /\ prompts < MaxPrompts
  /\ prompts' = prompts + 1 /\ wakes' = 0 /\ totalWakes' = 0 /\ inWoken' = FALSE
  /\ phase' = [phase EXCEPT !["main"] = "ready"]
  /\ UNCHANGED <<sitting, sess, kid, pending, esc, lastEnd, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, crashes, ghost>>

\* A request goes out only between calls, and takes the notes with it.
Request(a) ==
  /\ sess = "up" /\ Live(a) /\ ~esc
  /\ \/ phase[a] = "ready"
     \/ PushMidCall /\ phase[a] = "call" /\ Due(a) # {}
  /\ phase' = [phase EXCEPT ![a] = IF phase[a] = "call" THEN "call" ELSE "model"]
  /\ Say(Due(a))
  /\ ghost' = ghost \cup (IF phase[a] = "call" THEN {"midcall"} ELSE {})
  /\ UNCHANGED <<sitting, sess, kid, pending, esc, lastEnd, inWoken, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, focus,
                 wakes, totalWakes, prompts, crashes>>

\* The model's answer: a call that starts a task, a wait, the spawn, or the end.
CallStart(a) ==
  /\ sess = "up" /\ phase[a] = "model" /\ started < MaxTasks /\ ~esc
  /\ phase' = [phase EXCEPT ![a] = "call"]
  /\ pending' = [pending EXCEPT ![a] = Starting]
  /\ UNCHANGED <<sitting, sess, kid, esc, lastEnd, inWoken, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, wakes, totalWakes, prompts, crashes, ghost>>

\* `native::task::start`: the live flags are read when the task would start.
\* Only main in a terminal sitting may start a marked task; whether it is
\* attended records whether main's turn began with the operator's prompt.
Admit(a) ==
  /\ sess = "up" /\ pending[a] = Starting /\ started < MaxTasks
  /\ Live(a) \/ StartAfterOwnerEnd
  /\ Cardinality(Running) < SessionLimit
  /\ Cardinality(RunningFor(a)) < AgentLimit
  /\ \E m \in (IF a = "main" /\ sitting = "terminal" THEN {TRUE, FALSE} ELSE {FALSE}),
        k \in Kinds :
     LET t == started + 1
         att == (~inWoken) \/ FreeWakeFromWoken
     IN /\ started' = t
        /\ rec' = [rec EXCEPT ![t] = "running"]
        /\ owner' = [owner EXCEPT ![t] = a]
        /\ kind' = [kind EXCEPT ![t] = k]
        /\ marked' = [marked EXCEPT ![t] = m]
        /\ attended' = [attended EXCEPT ![t] = att]
        /\ bornInWoken' = [bornInWoken EXCEPT ![t] = inWoken]
        /\ proc' = [proc EXCEPT ![t] = "alive"]
        /\ pipe' = [pipe EXCEPT ![t] = 1]
  /\ pending' = [pending EXCEPT ![a] = NoCall]
  /\ phase' = [phase EXCEPT ![a] = IF Live(a) THEN "ready" ELSE "idle"]
  /\ UNCHANGED <<sitting, sess, kid, esc, lastEnd, inWoken, how, logged, lines, told,
                 focus, wakes, totalWakes, prompts, crashes, ghost>>

Refuse(a) ==
  /\ sess = "up" /\ pending[a] = Starting
  /\ pending' = [pending EXCEPT ![a] = NoCall]
  /\ phase' = [phase EXCEPT ![a] = IF Live(a) THEN "ready" ELSE "idle"]
  /\ UNCHANGED <<sitting, sess, kid, esc, lastEnd, inWoken, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, wakes, totalWakes, prompts, crashes, ghost>>

\* The start is admitted and its process does not come up. The call's result
\* is still to be released: `Waited` releases it, and that tells the end.
NotUp(a) ==
  /\ sess = "up" /\ pending[a] = Starting /\ started < MaxTasks /\ Live(a)
  /\ Cardinality(Running) < SessionLimit
  /\ Cardinality(RunningFor(a)) < AgentLimit
  /\ \E k \in Kinds :
     LET t == started + 1 IN
     /\ started' = t
     /\ rec' = [rec EXCEPT ![t] = "ended"]
     /\ how' = [how EXCEPT ![t] = "notstarted"]
     /\ owner' = [owner EXCEPT ![t] = a]
     /\ kind' = [kind EXCEPT ![t] = k]
     /\ marked' = [marked EXCEPT ![t] = FALSE]
     /\ attended' = [attended EXCEPT ![t] = ~inWoken]
     /\ bornInWoken' = [bornInWoken EXCEPT ![t] = inWoken]
     /\ proc' = [proc EXCEPT ![t] = "gone"]
     /\ pending' = [pending EXCEPT ![a] = Failed(t)]
     /\ Say(IF NotStartedCountsAsTold THEN {t} ELSE {})
  /\ UNCHANGED <<sitting, sess, kid, phase, esc, lastEnd, inWoken, pipe, logged, lines,
                 focus, wakes, totalWakes, prompts, crashes, ghost>>

\* The agent's own `stop`: decided, then killed. Its result says the end.
AgentStop(a, t) ==
  /\ sess = "up" /\ phase[a] = "model" /\ ~esc /\ t \in Running
  /\ owner[t] = a \/ a = "main"
  /\ Ends({t}, "stopped")
  /\ Say(IF owner[t] = a THEN {t} ELSE {})
  /\ phase' = [phase EXCEPT ![a] = "ready"]
  /\ UNCHANGED <<sitting, sess, kid, pending, esc, lastEnd, inWoken, started, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, focus,
                 wakes, totalWakes, prompts, crashes, ghost>>

CallWait(a, t) ==
  /\ sess = "up" /\ phase[a] = "model" /\ ~esc /\ owner[t] = a /\ rec[t] # "none"
  /\ phase' = [phase EXCEPT ![a] = "call"]
  /\ pending' = [pending EXCEPT ![a] = t]
  /\ UNCHANGED <<sitting, sess, kid, esc, lastEnd, inWoken, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, wakes, totalWakes, prompts, crashes, ghost>>

\* A wait returns: with the end, which is then told, or out of time, which tells nothing.
\* So does the result of a start that failed.
Waited(a) ==
  /\ sess = "up" /\ pending[a] \in Tasks \cup Unreleased
  /\ LET t == IF pending[a] \in Tasks THEN pending[a] ELSE pending[a] - Starting IN
     Say(IF rec[t] = "ended" /\ logged[t] /\ told[t] = 0 THEN {t} ELSE {})
  /\ pending' = [pending EXCEPT ![a] = NoCall]
  /\ phase' = [phase EXCEPT ![a] = "ready"]
  /\ UNCHANGED <<sitting, sess, kid, esc, lastEnd, inWoken, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, focus,
                 wakes, totalWakes, prompts, crashes, ghost>>

Spawn ==
  /\ sess = "up" /\ phase["main"] = "model" /\ kid = "off" /\ ~esc
  /\ kid' = "live"
  /\ phase' = [phase EXCEPT !["main"] = "call", !["kid"] = "ready"]
  /\ UNCHANGED <<sitting, sess, pending, esc, lastEnd, inWoken, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, wakes, totalWakes, prompts, crashes, ghost>>

\* The child ends, by its report, a failure or an interrupt: its tasks end
\* and every end of its not yet said is in the spawn result.
KidEnd ==
  /\ sess = "up" /\ kid = "live" /\ (phase["kid"] = "model" \/ esc)
  /\ kid' = "done"
  /\ LET mine == {t \in Tasks : rec[t] # "none" /\ owner[t] = "kid"}
         over == IF KeepOnOwnerEnd THEN {} ELSE mine
         unsaid == {t \in mine : told[t] = 0 /\ (t \in over \/ rec[t] = "ended")}
     IN /\ Ends(over, "owner")
        /\ logged' = [t \in Tasks |-> logged[t] \/ t \in unsaid]
        /\ lines' = [t \in Tasks |-> IF t \in unsaid /\ ~logged[t] THEN lines[t] + 1 ELSE lines[t]]
        /\ Say(IF DropOnChildReport THEN {} ELSE unsaid)
        /\ ghost' = ghost \cup (IF DropOnChildReport /\ unsaid # {} THEN {"dropped"} ELSE {})
  /\ phase' = [phase EXCEPT !["kid"] = "idle", !["main"] = "ready"]
  /\ pending' = [pending EXCEPT !["kid"] = IF StartAfterOwnerEnd THEN @ ELSE NoCall]
  /\ UNCHANGED <<sitting, sess, esc, lastEnd, inWoken, started, owner, kind, marked,
                 attended, bornInWoken, proc, pipe, focus, wakes, totalWakes, prompts,
                 crashes>>

TurnEnd ==
  /\ sess = "up" /\ phase["main"] = "model" /\ ~esc
  /\ phase' = [phase EXCEPT !["main"] = "idle"]
  /\ lastEnd' = "byItself"
  /\ ghost' = ghost \cup (IF OutcomeWhileRunning /\ Running # {} THEN {"outcome"} ELSE {})
  /\ UNCHANGED <<sitting, sess, kid, pending, esc, inWoken, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, wakes, totalWakes, prompts, crashes>>

Esc ==
  /\ sess = "up" /\ phase["main"] # "idle" /\ ~esc
  /\ esc' = TRUE
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, lastEnd, inWoken, started, rec, how,
                 owner, kind, marked, attended, bornInWoken, proc, pipe, logged, lines,
                 told, focus, wakes, totalWakes, prompts, crashes, ghost>>

\* The interrupt has settled: the child first, then the turn. Main's tasks stay.
Settled ==
  /\ sess = "up" /\ esc /\ kid # "live"
  /\ esc' = FALSE /\ lastEnd' = "stopped"
  /\ phase' = [phase EXCEPT !["main"] = "idle"]
  /\ pending' = [pending EXCEPT !["main"] = NoCall]
  /\ UNCHANGED <<sitting, sess, kid, inWoken, started, rec, how, owner, kind, marked,
                 attended, bornInWoken, proc, pipe, logged, lines, told, focus, wakes,
                 totalWakes, prompts, crashes, ghost>>

\* `x` on a row, then `y`: the task is fixed by identity at `x`.
Focus(t) ==
  /\ sess = "up" /\ sitting = "terminal" /\ t \in Running /\ focus = 0
  /\ focus' = t
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, rec,
                 how, owner, kind, marked, attended, bornInWoken, proc, pipe, logged,
                 lines, told, wakes, totalWakes, prompts, crashes, ghost>>

Confirm ==
  /\ sess = "up" /\ focus # 0
  /\ LET at == IF StopByPlace /\ Running # {}
               THEN CHOOSE t \in Running : \A u \in Running : t <= u
               ELSE focus
     IN /\ Ends({at}, "operator")
        /\ ghost' = ghost \cup (IF at # focus /\ at \in Running THEN {"wrongrow"} ELSE {})
  /\ focus' = 0
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 wakes, totalWakes, prompts, crashes>>

\* The ends a turn may be started for: not a start that failed, which its
\* call was told of, not the operator's own stop, which they know of, and
\* only tasks started with `wake` (`marked`).
Calls == {t \in Due("main") : /\ how[t] # "notstarted"
                             /\ (how[t] # "operator" \/ WakeForOperatorStop)
                             /\ (marked[t] \/ WakeUnmarked)}

FreeCalls == {t \in Calls : attended[t]}
CountedCalls == {t \in Calls : ~attended[t]}

Wake ==
  /\ sess = "up" /\ phase["main"] = "idle" /\ Calls # {}
  /\ sitting = "terminal"
  /\ lastEnd = "byItself" \/ WakeAfterStop
  /\ \/ FreeCalls # {}
     \/ (CountedCalls # {} /\ (wakes < WakeLimit \/ (WakeUnbounded /\ wakes = WakeLimit)))
  /\ wakes' = IF CountedCalls # {} /\ (FreeCalls = {} \/ wakes < WakeLimit)
              THEN wakes + 1 ELSE wakes
  /\ totalWakes' = totalWakes + 1
  /\ inWoken' = TRUE
  /\ phase' = [phase EXCEPT !["main"] = "ready"]
  /\ ghost' = ghost \cup (IF lastEnd = "stopped" THEN {"wokeafterstop"} ELSE {})
                  \cup (IF \A t \in Calls : how[t] = "operator" THEN {"wokeforstop"} ELSE {})
                  \cup (IF \A t \in Calls : ~marked[t] THEN {"wokeunmarked"} ELSE {})
  /\ UNCHANGED <<sitting, sess, kid, pending, esc, lastEnd, started, rec, how, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, prompts, crashes>>

---------------------------------------------------------------------------
(* The process and the journal. *)

Drain(t) ==
  /\ sess = "up" /\ rec[t] = "running" /\ pipe[t] = 1
  /\ pipe' = [pipe EXCEPT ![t] = 0]
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, rec,
                 how, owner, kind, marked, attended, bornInWoken, proc, logged, lines,
                 told, focus, wakes, totalWakes, prompts, crashes, ghost>>

Exit(t) ==
  /\ sess = "up" /\ proc[t] = "alive"
  /\ proc' = [proc EXCEPT ![t] = "exited"]
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, rec,
                 how, owner, kind, marked, attended, bornInWoken, pipe, logged, lines,
                 told, focus, wakes, totalWakes, prompts, crashes, ghost>>

\* The exit reaches the kernel: with the output read, or said to be missing.
Reap(t) ==
  /\ sess = "up" /\ proc[t] = "exited"
  /\ proc' = [proc EXCEPT ![t] = "gone"]
  /\ \E why \in {"exit", "exit, output may be missing"} :
       /\ why = "exit" => pipe[t] = 0 \/ ExitBeforeDrained
       /\ IF SecondEndWins
          THEN /\ rec' = [rec EXCEPT ![t] = "ended"]
               /\ how' = [how EXCEPT ![t] = why]
               /\ ghost' = ghost \cup (IF rec[t] = "ended" THEN {"rewritten"} ELSE {})
          ELSE /\ Ends({t}, why)
               /\ ghost' = ghost \cup
                    (IF why = "exit" /\ pipe[t] = 1 /\ rec[t] = "running" THEN {"cut"} ELSE {})
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, owner,
                 kind, marked, attended, bornInWoken, pipe, logged, lines, told, focus,
                 wakes, totalWakes, prompts, crashes>>

Kill(t) ==
  /\ sess # "down" /\ rec[t] = "ended" /\ proc[t] = "alive"
  /\ proc' = [proc EXCEPT ![t] = IF SecondEndWins THEN "exited" ELSE "gone"]
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, rec,
                 how, owner, kind, marked, attended, bornInWoken, pipe, logged, lines,
                 told, focus, wakes, totalWakes, prompts, crashes, ghost>>

Limit(t) ==
  /\ sess = "up" /\ t \in Running
  /\ Ends({t}, "limit")
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, owner,
                 kind, marked, attended, bornInWoken, proc, pipe, logged, lines, told,
                 focus, wakes, totalWakes, prompts, crashes, ghost>>

Log(t) ==
  /\ sess = "up" /\ rec[t] = "ended" /\ ~logged[t]
  /\ logged' = [logged EXCEPT ![t] = TRUE]
  /\ lines' = [lines EXCEPT ![t] = @ + 1]
  /\ UNCHANGED <<sitting, sess, kid, phase, pending, esc, lastEnd, inWoken, started, rec,
                 how, owner, kind, marked, attended, bornInWoken, proc, pipe, told, focus,
                 wakes, totalWakes, prompts, crashes, ghost>>

Close ==
  /\ sess = "up" /\ phase["main"] = "idle" /\ kid # "live"
  /\ sess' = "over"
  /\ Ends(Tasks, "session")
  /\ UNCHANGED <<sitting, kid, phase, pending, esc, lastEnd, inWoken, started, owner, kind,
                 marked, attended, bornInWoken, proc, pipe, logged, lines, told, focus,
                 wakes, totalWakes, prompts, crashes, ghost>>

\* Every process dies with the harness; what was not journalled is forgotten.
Crash ==
  /\ sess = "up" /\ crashes < MaxCrashes
  /\ sess' = "down" /\ crashes' = crashes + 1
  /\ proc' = [t \in Tasks |-> IF proc[t] = "none" THEN "none" ELSE "gone"]
  /\ rec' = [t \in Tasks |-> IF rec[t] = "ended" /\ ~logged[t] THEN "running" ELSE rec[t]]
  /\ how' = [t \in Tasks |-> IF rec[t] = "ended" /\ ~logged[t] THEN "none" ELSE how[t]]
  /\ phase' = [a \in Agents |-> "idle"]
  /\ pending' = [a \in Agents |-> NoCall]
  /\ kid' = IF kid = "off" THEN "off" ELSE "done"
  /\ esc' = FALSE /\ focus' = 0 /\ inWoken' = FALSE
  \* A call that had not released its failed start: its owner never heard it.
  /\ ghost' = ghost \cup
       (IF \E a \in Agents : pending[a] \in Unreleased /\ told[pending[a] - Starting] > 0
        THEN {"unheard"} ELSE {})
  /\ UNCHANGED <<sitting, lastEnd, started, owner, kind, marked, attended, bornInWoken,
                 pipe, logged, lines, told, wakes, totalWakes, prompts>>

\* `native::task::resumed`: what ran is lost, and a gone child's ends are main's.
Resume ==
  /\ sess = "down"
  /\ sess' = "up" /\ lastEnd' = "stopped"
  /\ IF ResumeRunning
     THEN UNCHANGED <<rec, how, logged, lines>>
     ELSE /\ Ends(Tasks, "lost")
          /\ logged' = [t \in Tasks |-> logged[t] \/ rec[t] = "running"]
          /\ lines' = [t \in Tasks |-> IF rec[t] = "running" THEN lines[t] + 1 ELSE lines[t]]
  /\ owner' = [t \in Tasks |-> "main"]
  /\ ghost' = ghost \cup (IF ResumeRunning /\ Running # {} THEN {"live"} ELSE {})
  /\ UNCHANGED <<sitting, kid, phase, pending, esc, inWoken, started, kind, marked,
                 attended, bornInWoken, proc, pipe, told, focus, wakes, totalWakes,
                 prompts, crashes>>

Next ==
  \/ Prompt \/ Spawn \/ KidEnd \/ TurnEnd \/ Esc \/ Settled \/ Confirm \/ Wake
  \/ Close \/ Crash \/ Resume
  \/ \E a \in Agents : Request(a) \/ CallStart(a) \/ Admit(a) \/ NotUp(a) \/ Refuse(a) \/ Waited(a)
  \/ \E a \in Agents, t \in Tasks : AgentStop(a, t) \/ CallWait(a, t)
  \/ \E t \in Tasks : Focus(t) \/ Drain(t) \/ Exit(t) \/ Reap(t) \/ Kill(t) \/ Limit(t) \/ Log(t)

Spec == Init /\ [][Next]_vars

Fair ==
  /\ WF_vars(Resume) /\ WF_vars(Settled)
  \* A child's fuel is bounded, so it ends.
  /\ SF_vars(KidEnd)
  /\ \A a \in Agents : WF_vars(Request(a)) /\ WF_vars(Waited(a)) /\ WF_vars(Admit(a) \/ Refuse(a))
  /\ WF_vars(TurnEnd)
  /\ \A t \in Tasks : WF_vars(Log(t))
LiveSpec == Spec /\ Fair

---------------------------------------------------------------------------
TypeOK ==
  /\ started \in 0..MaxTasks
  /\ \A t \in Tasks : rec[t] \in {"none", "running", "ended"}
  /\ \A t \in Tasks : kind[t] \in Kinds

NoOrphanTask ==
  sess = "up" => \A t \in Running : owner[t] = "main" \/ kid = "live"
NoneAfterTheSession == sess = "over" => Running = {}
ToldOnce == \A t \in Tasks : told[t] <= 1
ToldAtBoundary == "midcall" \notin ghost
StopByIdentity == "wrongrow" \notin ghost
\* One end line a task, and an end once taken is not rewritten.
OneEnd == (\A t \in Tasks : lines[t] <= 1) /\ "rewritten" \notin ghost
\* While the harness is down nothing runs; the journal may show more open starts.
LimitsHold ==
  sess = "up" =>
    /\ Cardinality(Running) <= SessionLimit
    /\ \A a \in Agents : Cardinality(RunningFor(a)) <= AgentLimit
\* Counted wakes (for tasks started in woken turns) stay within WakeLimit.
WakeBounded == wakes <= WakeLimit
\* Only marked tasks may wake the model.
WakeOnlyMarked == "wokeunmarked" \notin ghost
\* Total wakes after one prompt are at most the attended waits plus WakeLimit.
AttendedWaits == Cardinality({t \in Tasks : rec[t] # "none" /\ marked[t] /\ ~bornInWoken[t]})
TotalWakesBounded == totalWakes <= AttendedWaits + WakeLimit
NoWakeAfterStop == "wokeafterstop" \notin ghost
NoWakeForOperatorStop == "wokeforstop" \notin ghost
RunningNeverSettles == "outcome" \notin ghost
ResumeNoneLive == "live" \notin ghost
NothingDropped == "dropped" \notin ghost
WholeMeansDrained == "cut" \notin ghost
EndHeard == "unheard" \notin ghost

\* Every end is said, or the session stops asking.
EveryEndTold ==
  \A t \in Tasks :
    (rec[t] = "ended") ~> (told[t] > 0 \/ sess # "up" \/ phase["main"] = "idle" \/ rec[t] # "ended")

EndsInInterrupt == ~(esc /\ \E t \in Tasks : rec[t] = "ended" /\ told[t] = 0 /\ proc[t] = "exited")
=============================================================================
