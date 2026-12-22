---------------------------- MODULE HarnessSteer ----------------------------
(***************************************************************************)
(* What the operator types while the main agent works (#872,               *)
(* docs/rfcs/2026-12-22-talk-while-it-works.md,                            *)
(* `crates/writfold-harness/src/engine/steer.rs`).                         *)
(*                                                                         *)
(* A message typed in an idle session starts a turn. One typed during a    *)
(* turn waits. All that wait go to the prompt-submit site when the next    *)
(* model request is assembled, and those that pass are in that request, in *)
(* the order typed, after every result released before it. A turn that     *)
(* ends by itself with messages waiting starts the next turn with them. A  *)
(* turn the operator stops, one that fails, and a resume after a crash     *)
(* give them back to the editor: nothing runs after a stop until the       *)
(* operator presses Enter. The operator can take them back at any time.    *)
(*                                                                         *)
(* Mutants (each must fail): DropBusy (a message typed during a turn is    *)
(* ignored: the engine before #872 while a request was open), MidCall (a   *)
(* message is given to the model while a call runs), Twice (a delivered    *)
(* message keeps waiting), RunAfterStop (a stop starts the next turn with  *)
(* what waits), ForgetOnCrash (a resume does not know what waited).        *)
(* Probe Steered: a message typed during a turn reaches that same turn.    *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS MaxMsgs, MaxCalls, MaxTurns,
          DropBusy, MidCall, Twice, RunAfterStop, ForgetOnCrash

Msgs == 1..MaxMsgs

VARIABLES
  phase,    \* "Idle", "Ready" (a request is due), "Model", "Call"
  waiting,  \* the messages typed and not yet delivered, oldest first
  mstate,   \* per message: "unsent", "waiting", "delivered", "refused", "returned"
  times,    \* per message: how often it was given to the model
  got,      \* the messages the model was given, in order
  turnOf,   \* per message: the turn during which it was typed (0: idle)
  readIn,   \* per message: the turn in which it was delivered
  midcall,  \* ghost: messages given while a call ran
  calls, turns,
  stopped,  \* the last turn was stopped, and Enter was not pressed since
  sent      \* how many were typed

vars == <<phase, waiting, mstate, times, got, turnOf, readIn, midcall, calls,
          turns, stopped, sent>>

Range(s) == {s[i] : i \in 1..Len(s)}

TypeOK ==
  /\ phase \in {"Idle", "Ready", "Model", "Call"}
  /\ waiting \in Seq(Msgs)
  /\ mstate \in [Msgs -> {"unsent", "waiting", "delivered", "refused", "returned", "lost"}]
  /\ times \in [Msgs -> Nat]
  /\ stopped \in BOOLEAN

Init ==
  /\ phase = "Idle" /\ waiting = <<>>
  /\ mstate = [m \in Msgs |-> "unsent"]
  /\ times = [m \in Msgs |-> 0]
  /\ got = <<>>
  /\ turnOf = [m \in Msgs |-> 0] /\ readIn = [m \in Msgs |-> 0]
  /\ midcall = {} /\ calls = 0 /\ turns = 0 /\ stopped = FALSE /\ sent = 0

(* Enter. In an idle session it starts a turn. *)
Type ==
  LET m == sent + 1 IN
  /\ sent < MaxMsgs /\ sent' = m
  /\ stopped' = FALSE
  /\ IF phase = "Idle"
       THEN /\ turns < MaxTurns
            /\ turns' = turns + 1 /\ phase' = "Ready"
            /\ waiting' = Append(waiting, m)
            /\ mstate' = [mstate EXCEPT ![m] = "waiting"]
            /\ UNCHANGED turnOf
       ELSE /\ turnOf' = [turnOf EXCEPT ![m] = turns]
            /\ UNCHANGED <<turns, phase>>
            /\ IF DropBusy
                 THEN /\ mstate' = [mstate EXCEPT ![m] = "lost"]
                      /\ UNCHANGED waiting
                 ELSE /\ waiting' = Append(waiting, m)
                      /\ mstate' = [mstate EXCEPT ![m] = "waiting"]
  /\ UNCHANGED <<times, got, readIn, midcall, calls>>

(* Prompt-submit answers for the oldest: it is in the request, or refused. *)
Give(m, ok) ==
  /\ waiting' = IF Twice THEN waiting ELSE Tail(waiting)
  /\ mstate' = [mstate EXCEPT ![m] = IF ok THEN "delivered" ELSE "refused"]
  /\ IF ok
       THEN /\ times' = [times EXCEPT ![m] = @ + 1]
            /\ got' = Append(got, m)
            /\ readIn' = [readIn EXCEPT ![m] = turns]
       ELSE UNCHANGED <<times, got, readIn>>

Deliver(ok) ==
  /\ phase = "Ready" /\ waiting # <<>>
  /\ (Twice => times[Head(waiting)] < 2)
  /\ Give(Head(waiting), ok)
  /\ UNCHANGED <<phase, turnOf, midcall, calls, turns, stopped, sent>>

DeliverMidCall ==
  /\ MidCall /\ phase = "Call" /\ waiting # <<>>
  /\ Give(Head(waiting), TRUE)
  /\ midcall' = midcall \cup {Head(waiting)}
  /\ UNCHANGED <<phase, turnOf, calls, turns, stopped, sent>>

Request ==
  /\ phase = "Ready" /\ (~Twice => waiting = <<>>)
  /\ phase' = "Model"
  /\ UNCHANGED <<waiting, mstate, times, got, turnOf, readIn, midcall, calls,
                 turns, stopped, sent>>

Call ==
  /\ phase = "Model" /\ calls < MaxCalls
  /\ phase' = "Call" /\ calls' = calls + 1
  /\ UNCHANGED <<waiting, mstate, times, got, turnOf, readIn, midcall, turns,
                 stopped, sent>>

Returns ==
  /\ phase = "Call" /\ phase' = "Ready"
  /\ UNCHANGED <<waiting, mstate, times, got, turnOf, readIn, midcall, calls,
                 turns, stopped, sent>>

GiveBack ==
  /\ waiting' = <<>>
  /\ mstate' = [m \in Msgs |-> IF m \in Range(waiting) THEN "returned" ELSE mstate[m]]

(* The model ends its turn. What waits starts the next one. *)
End ==
  /\ phase = "Model"
  /\ IF waiting = <<>>
       THEN phase' = "Idle" /\ UNCHANGED turns
       ELSE turns < MaxTurns /\ phase' = "Ready" /\ turns' = turns + 1
  /\ UNCHANGED <<waiting, mstate, times, got, turnOf, readIn, midcall, calls,
                 stopped, sent>>

(* Esc, or a request that failed. *)
Stop ==
  /\ phase # "Idle"
  /\ stopped' = TRUE
  /\ IF RunAfterStop /\ waiting # <<>>
       THEN /\ turns < MaxTurns
            /\ phase' = "Ready" /\ turns' = turns + 1
            /\ UNCHANGED <<waiting, mstate>>
       ELSE phase' = "Idle" /\ GiveBack /\ UNCHANGED turns
  /\ UNCHANGED <<times, got, turnOf, readIn, midcall, calls, sent>>

(* Up on an empty prompt. *)
TakeBack ==
  /\ waiting # <<>> /\ phase \in {"Model", "Call"} /\ GiveBack
  /\ UNCHANGED <<phase, times, got, turnOf, readIn, midcall, calls, turns,
                 stopped, sent>>

(* The process dies and the session is resumed from its journal. *)
Crash ==
  /\ phase # "Idle" /\ phase' = "Idle" /\ stopped' = TRUE
  /\ IF ForgetOnCrash
       THEN /\ waiting' = <<>>
            /\ mstate' = [m \in Msgs |-> IF m \in Range(waiting) THEN "lost" ELSE mstate[m]]
       ELSE GiveBack
  /\ UNCHANGED <<times, got, turnOf, readIn, midcall, calls, turns, sent>>

Next ==
  \/ Type \/ Request \/ Call \/ Returns \/ End \/ Stop \/ TakeBack \/ Crash
  \/ DeliverMidCall
  \/ \E ok \in BOOLEAN : Deliver(ok)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Every message typed is waiting, was given to the model, was refused by  *)
(* a rule in the open, or is back with the operator.                       *)
NothingLost ==
  \A m \in Msgs : /\ mstate[m] # "lost"
                  /\ (mstate[m] = "waiting" <=> m \in Range(waiting))

AtMostOnce == \A m \in Msgs : times[m] <= 1

InOrder == \A i, j \in 1..Len(got) : i < j => got[i] < got[j]

(* Never between a call and its result. *)
NeverMidCall == midcall = {}

(* After a stop nothing runs until the operator sends something. *)
StopHolds == stopped => phase = "Idle"

(* An idle session holds no message back. *)
IdleHoldsNone == phase = "Idle" => waiting = <<>>

(* Probe target, expected to be violated: the state is reachable. *)
NeverSteered == \A m \in Msgs : ~(turnOf[m] > 0 /\ readIn[m] = turnOf[m])

=============================================================================
