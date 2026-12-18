----------------------------- MODULE HarnessSite -----------------------------
(***************************************************************************)
(* The harness's site protocol (#465; RFCs                                 *)
(* docs/rfcs/2026-12-18-harness-direction.md and                           *)
(* docs/rfcs/2026-12-18-harness-machinery.md).                             *)
(*                                                                         *)
(* One engine drives one agent's turns. It follows the proved turn kernel  *)
(* `writfold_core::native::turn::step` (proofs/Calculus/Turn.lean) phase   *)
(* by phase: a prompt is judged at prompt-submit, each call at pre-tool,   *)
(* each returned result at post-tool (its record), and the end of a turn   *)
(* at stop, which may continue the turn at most `Limit` times. Around the  *)
(* engine, everything the Lean laws cannot see:                            *)
(*   - a policy worker that answers each consult with pass, deny or ask,   *)
(*     arbitrarily late (after the engine moved on), or never (it may      *)
(*     crash), its answers arriving in any order;                          *)
(*   - an operator who answers an `ask` for the exact call and may         *)
(*     interrupt the turn at any moment;                                   *)
(*   - a tool worker that runs dispatched calls and returns each one       *)
(*     (a dead tool is turned into an error return by the edge's           *)
(*     supervisor, #456), possibly after the turn was interrupted;         *)
(*   - a clock whose tick passes the deadline of the consult being         *)
(*     waited on, after which the site is undecided (`Expired`).           *)
(*                                                                         *)
(* Every consult gets a token. `Bind` says how the engine matches an       *)
(* answer to what it waits on: "token" (the answer names the consult it    *)
(* answers: the design, and the engine since the consult tokens of        *)
(* `native::turn`), "site-call" (the site, and the call where the phase    *)
(* has one: the scaffold as of #464), "site" (the site only).              *)
(*                                                                         *)
(* `said` is every answer ever given; `effects` is the ghost history of    *)
(* every transition that a pass allows (a request after prompt-submit, a   *)
(* dispatch, a release, a settled end), each with the token of the consult *)
(* the engine was waiting on when it took it.                              *)
(*                                                                         *)
(* Mutants (each must fail): AcceptStale (Bind = "site"), AsShipped        *)
(* (Bind = "site-call": a late stop or prompt-submit answer from an        *)
(* earlier consult is taken for the current one), NoDeadline (the clock    *)
(* never makes a site undecided: a crashed policy worker stalls the turn), *)
(* ReleaseFirst (a result is released before its record), RedispatchLate   *)
(* (a late result is answered by running the call again).                 *)
(* NoCancel (Cancel = FALSE: an interrupt orders nothing) breaks           *)
(* QuietAfterCancel's premise: the call it closed keeps running.          *)
(* Probe LateAfterInterrupt: a result returning after an interrupt is      *)
(* kept as history and not released (the state is reachable).             *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS MaxPrompts, MaxCalls, Limit, MaxWorkerCrashes,
          Bind, Deadline, ReleaseFirst, RedispatchLate, Cancel, ObeyCancel

ASSUME Bind \in {"token", "site-call", "site"}

Phases == {"Idle", "Opening", "Model", "Judging", "Running", "Settling", "Stopping"}
Sites == {"none", "prompt-submit", "pre-tool", "post-tool", "stop"}
Decisions == {"Pass", "Deny", "Ask"}
Calls == 1..MaxCalls

VARIABLES
  phase, cur, blocked,        \* the turn (kernel state) and the call in hand
  site, tok, asked, late,     \* the consult being waited on
  asks,                       \* every consult: [site, call], token = index
  said,                       \* every answer: [for, site, call, d]
  inflight,                   \* answers not yet seen by the engine
  wcrashes, wdead,            \* the policy worker
  running,                    \* calls the tool worker is running
  cancelled,                  \* calls closed as uncertain by an interrupt (#529)
  dispatches,                 \* how often each call was dispatched
  recorded, released, kept,   \* calls recorded, released, kept as history
  effects, accepted,          \* ghost histories
  prompts, nextCall

vars == <<phase, cur, blocked, site, tok, asked, late, asks, said, inflight,
          wcrashes, wdead, running, cancelled, dispatches, recorded, released, kept,
          effects, accepted, prompts, nextCall>>

Answer(f, s, c, d) == [for |-> f, site |-> s, call |-> c, d |-> d]
Effect(k, t, c) == [kind |-> k, tok |-> t, call |-> c]

TypeOK ==
  /\ phase \in Phases
  /\ cur \in 0..MaxCalls
  /\ blocked \in 0..Limit
  /\ site \in Sites
  /\ tok \in Nat
  /\ asked \in BOOLEAN /\ late \in BOOLEAN
  /\ wdead \in BOOLEAN /\ wcrashes \in 0..MaxWorkerCrashes
  /\ running \subseteq Calls /\ cancelled \subseteq Calls
  /\ dispatches \in [Calls -> Nat]
  /\ recorded \subseteq Calls /\ released \subseteq Calls /\ kept \subseteq Calls
  /\ inflight \subseteq said

Init ==
  /\ phase = "Idle" /\ cur = 0 /\ blocked = 0
  /\ site = "none" /\ tok = 0 /\ asked = FALSE /\ late = FALSE
  /\ asks = <<>> /\ said = {} /\ inflight = {}
  /\ wcrashes = 0 /\ wdead = FALSE
  /\ running = {} /\ cancelled = {} /\ dispatches = [c \in Calls |-> 0]
  /\ recorded = {} /\ released = {} /\ kept = {}
  /\ effects = {} /\ accepted = {}
  /\ prompts = 0 /\ nextCall = 0

(* Ask a site. The new consult's token is its index in `asks`. *)
Consult(s, c) ==
  /\ asks' = Append(asks, [site |-> s, call |-> c])
  /\ tok' = Len(asks) + 1
  /\ site' = s
  /\ asked' = FALSE /\ late' = FALSE

(* The turn ended: nothing is waited on, the stop count starts again. *)
End ==
  /\ phase' = "Idle" /\ cur' = 0 /\ blocked' = 0
  /\ site' = "none" /\ asked' = FALSE /\ late' = FALSE
  /\ UNCHANGED <<cancelled, tok, asks>>

(* The engine stops waiting and goes on with a model request. *)
ToModel ==
  /\ phase' = "Model" /\ site' = "none" /\ asked' = FALSE /\ late' = FALSE
  /\ UNCHANGED <<cancelled, tok, asks>>

-----------------------------------------------------------------------------
(* The operator and the model. *)

Prompt ==
  /\ phase = "Idle" /\ prompts < MaxPrompts
  /\ prompts' = prompts + 1
  /\ phase' = "Opening" /\ cur' = 0 /\ blocked' = 0
  /\ Consult("prompt-submit", 0)
  /\ UNCHANGED <<cancelled, said, inflight, wcrashes, wdead, running, dispatches,
                 recorded, released, kept, effects, accepted, nextCall>>

Wants ==
  /\ phase = "Model" /\ nextCall < MaxCalls
  /\ nextCall' = nextCall + 1 /\ cur' = nextCall + 1
  /\ phase' = "Judging"
  /\ Consult("pre-tool", nextCall + 1)
  /\ UNCHANGED <<cancelled, blocked, said, inflight, wcrashes, wdead, running,
                 dispatches, recorded, released, kept, effects, accepted, prompts>>

Done ==
  /\ phase = "Model"
  /\ phase' = "Stopping" /\ cur' = 0
  /\ Consult("stop", 0)
  /\ UNCHANGED <<cancelled, blocked, said, inflight, wcrashes, wdead, running,
                 dispatches, recorded, released, kept, effects, accepted,
                 prompts, nextCall>>

(* Interrupting a running call (#529): the engine closes it as uncertain   *)
(* and orders `Command::Cancel`. A worker that obeys ends the call at once  *)
(* (the edge kills the sandbox, and with it every descendant); one that     *)
(* ignores the order leaves it running, and its late result is only kept.  *)
Interrupt ==
  /\ phase # "Idle"
  /\ End
  /\ IF phase = "Running"
       THEN /\ cancelled' = cancelled \cup {cur}
            /\ running' = IF Cancel /\ ObeyCancel THEN running \ {cur} ELSE running
       ELSE UNCHANGED <<cancelled, running>>
  /\ UNCHANGED <<said, inflight, wcrashes, wdead, dispatches,
                 recorded, released, kept, effects, accepted, prompts, nextCall>>

(* The operator answers an `ask` for the exact call being judged. *)
OperatorAnswers(d) ==
  /\ phase = "Judging" /\ asked
  /\ said' = said \cup {Answer(tok, "pre-tool", cur, d)}
  /\ accepted' = accepted \cup {[for |-> tok, cur |-> tok]}
  /\ IF d = "Pass"
       THEN /\ phase' = "Running" /\ site' = "none" /\ asked' = FALSE /\ late' = FALSE
            /\ running' = running \cup {cur}
            /\ dispatches' = [dispatches EXCEPT ![cur] = @ + 1]
            /\ effects' = effects \cup {Effect("dispatch", tok, cur)}
            /\ UNCHANGED <<cancelled, tok, asks, cur>>
       ELSE /\ ToModel /\ cur' = 0
            /\ UNCHANGED <<cancelled, running, dispatches, effects>>
  /\ UNCHANGED <<cancelled, blocked, inflight, wcrashes, wdead, recorded, released, kept,
                 prompts, nextCall>>

-----------------------------------------------------------------------------
(* The policy worker: slow, out of order, or dead. *)

WorkerAnswers(t, d) ==
  /\ ~wdead
  /\ t \in 1..Len(asks)
  /\ ~\E a \in said : a.for = t
  /\ LET a == Answer(t, asks[t].site, asks[t].call, d)
     IN /\ said' = said \cup {a}
        /\ inflight' = inflight \cup {a}
  /\ UNCHANGED <<cancelled, phase, cur, blocked, site, tok, asked, late, asks, wcrashes,
                 wdead, running, dispatches, recorded, released, kept, effects,
                 accepted, prompts, nextCall>>

WorkerCrashes ==
  /\ ~wdead /\ wcrashes < MaxWorkerCrashes
  /\ wdead' = TRUE /\ wcrashes' = wcrashes + 1
  /\ UNCHANGED <<cancelled, phase, cur, blocked, site, tok, asked, late, asks, said,
                 inflight, running, dispatches, recorded, released, kept,
                 effects, accepted, prompts, nextCall>>

-----------------------------------------------------------------------------
(* The engine takes an answer, as `engine/turns.rs::verdict` and the       *)
(* kernel's `step` do.                                                     *)

Match(a) ==
  /\ site # "none" /\ ~asked
  /\ a.site = site
  /\ CASE Bind = "token" -> a.for = tok
       [] Bind = "site-call" -> (phase \in {"Judging", "Settling"} => a.call = cur)
       [] Bind = "site" -> TRUE

(* Apply the kernel's answer to decision `d` in the current phase. *)
Apply(d) ==
  CASE phase = "Opening" ->
         IF d = "Pass"
           THEN /\ ToModel /\ effects' = effects \cup {Effect("request", tok, 0)}
                /\ UNCHANGED <<cancelled, cur, blocked, running, dispatches, recorded, released>>
           ELSE /\ End /\ UNCHANGED <<cancelled, effects, running, dispatches, recorded, released>>
    [] phase = "Judging" ->
        (CASE d = "Pass" ->
                /\ phase' = "Running" /\ site' = "none" /\ late' = FALSE /\ asked' = FALSE
                /\ running' = running \cup {cur}
                /\ dispatches' = [dispatches EXCEPT ![cur] = @ + 1]
                /\ effects' = effects \cup {Effect("dispatch", tok, cur)}
                /\ UNCHANGED <<cancelled, tok, asks, cur, blocked, recorded, released>>
           [] d = "Deny" ->
                /\ ToModel /\ cur' = 0
                /\ UNCHANGED <<cancelled, blocked, effects, running, dispatches, recorded, released>>
           [] d = "Ask" ->
                /\ asked' = TRUE /\ late' = FALSE
                /\ UNCHANGED <<cancelled, phase, cur, blocked, site, tok, asks, effects,
                               running, dispatches, recorded, released>>)
    [] phase = "Settling" ->
         IF d = "Pass"
           THEN /\ ToModel /\ cur' = 0
                /\ recorded' = recorded \cup {cur}
                /\ released' = released \cup {cur}
                /\ effects' = effects \cup {Effect("release", tok, cur)}
                /\ UNCHANGED <<cancelled, blocked, running, dispatches>>
           ELSE /\ End /\ UNCHANGED <<cancelled, effects, running, dispatches, recorded, released>>
    [] phase = "Stopping" ->
         IF d = "Pass"
           THEN /\ End /\ effects' = effects \cup {Effect("settle", tok, 0)}
                /\ UNCHANGED <<cancelled, running, dispatches, recorded, released>>
           ELSE IF blocked < Limit
             THEN /\ ToModel /\ blocked' = blocked + 1 /\ cur' = 0
                  /\ UNCHANGED <<cancelled, effects, running, dispatches, recorded, released>>
             ELSE /\ End /\ UNCHANGED <<cancelled, effects, running, dispatches, recorded, released>>

Deliver(a) ==
  /\ a \in inflight
  /\ inflight' = inflight \ {a}
  /\ IF Match(a)
       THEN /\ accepted' = accepted \cup {[for |-> a.for, cur |-> tok]}
            /\ Apply(a.d)
       ELSE /\ UNCHANGED <<cancelled, phase, cur, blocked, site, tok, asked, late, asks,
                           running, dispatches, recorded, released, effects, accepted>>
  /\ UNCHANGED <<cancelled, said, wcrashes, wdead, kept, prompts, nextCall>>

(* The clock passes the deadline of the consult being waited on. An ask    *)
(* waits for the operator and has no deadline.                             *)
Tick ==
  /\ site # "none" /\ ~asked /\ ~late
  /\ late' = TRUE
  /\ UNCHANGED <<cancelled, phase, cur, blocked, site, tok, asked, asks, said, inflight,
                 wcrashes, wdead, running, dispatches, recorded, released, kept,
                 effects, accepted, prompts, nextCall>>

(* The site is undecided: `Input::Expired`. Never a pass. *)
Expire ==
  /\ Deadline
  /\ site # "none" /\ ~asked /\ late
  /\ CASE phase = "Opening" -> End
       [] phase = "Judging" -> ToModel /\ cur' = 0 /\ UNCHANGED blocked
       [] phase = "Settling" -> End
       [] phase = "Stopping" ->
            IF blocked < Limit
              THEN ToModel /\ blocked' = blocked + 1 /\ cur' = 0
              ELSE End
  /\ UNCHANGED <<cancelled, said, inflight, wcrashes, wdead, running, dispatches, recorded,
                 released, kept, effects, accepted, prompts, nextCall>>

-----------------------------------------------------------------------------
(* The tool worker returns a dispatched call. *)

Return(c) ==
  /\ c \in running
  /\ IF phase = "Running" /\ cur = c
       THEN IF ReleaseFirst
              THEN /\ running' = running \ {c}
                   /\ ToModel /\ cur' = 0
                   /\ released' = released \cup {c}
                   /\ effects' = effects \cup {Effect("release", tok, c)}
                   /\ UNCHANGED <<cancelled, blocked, dispatches, recorded, kept>>
              ELSE /\ running' = running \ {c}
                   /\ phase' = "Settling"
                   /\ Consult("post-tool", c)
                   /\ UNCHANGED <<cancelled, cur, blocked, dispatches, recorded, released,
                                  kept, effects>>
       ELSE \* A late result: the turn has moved past this call.
            IF RedispatchLate
              THEN /\ dispatches' = [dispatches EXCEPT ![c] = @ + 1]
                   /\ UNCHANGED <<cancelled, running, phase, cur, blocked, site, tok, asked,
                                  late, asks, recorded, released, kept, effects>>
              ELSE /\ running' = running \ {c}
                   /\ kept' = kept \cup {c}
                   /\ UNCHANGED <<cancelled, phase, cur, blocked, site, tok, asked, late, asks,
                                  dispatches, recorded, released, effects>>
  /\ UNCHANGED <<cancelled, said, inflight, wcrashes, wdead, accepted, prompts, nextCall>>

-----------------------------------------------------------------------------

Next ==
  \/ Prompt \/ Wants \/ Done \/ Interrupt
  \/ \E d \in {"Pass", "Deny"} : OperatorAnswers(d)
  \/ \E t \in 1..Len(asks), d \in Decisions : WorkerAnswers(t, d)
  \/ WorkerCrashes
  \/ \E a \in inflight : Deliver(a)
  \/ Tick \/ Expire
  \/ \E c \in Calls : Return(c)

(* The engine, the clock, the model and the tools make progress; the       *)
(* policy worker need not (it may be slow forever or dead), and the        *)
(* operator need not interrupt. The operator does answer an ask.           *)
Fairness ==
  /\ WF_vars(Tick) /\ WF_vars(Expire)
  /\ WF_vars(Wants \/ Done)
  /\ \A c \in Calls : WF_vars(Return(c))
  /\ WF_vars(\E d \in {"Pass", "Deny"} : OperatorAnswers(d))

Spec == Init /\ [][Next]_vars /\ Fairness

-----------------------------------------------------------------------------
(* Properties. *)

PassFor(t, s, c) == \E a \in said : a.for = t /\ a.d = "Pass" /\ a.site = s /\ a.call = c

(* No tool starts without a pass for that call, at its own consult. *)
DispatchNeedsPass ==
  \A e \in effects : e.kind = "dispatch" =>
    /\ asks[e.tok] = [site |-> "pre-tool", call |-> e.call]
    /\ PassFor(e.tok, "pre-tool", e.call)

(* No result is released without its record. *)
ReleaseNeedsRecord ==
  /\ released \subseteq recorded
  /\ \A e \in effects : e.kind = "release" =>
       /\ asks[e.tok] = [site |-> "post-tool", call |-> e.call]
       /\ PassFor(e.tok, "post-tool", e.call)

(* An answer about a consult the engine has moved past changes nothing. *)
StaleChangesNothing == \A x \in accepted : x.for = x.cur

(* A call is dispatched at most once. *)
AtMostOnce == \A c \in Calls : dispatches[c] <= 1

(* An undecided site never passes: every transition a pass allows stands  *)
(* on a pass for the consult being waited on.                             *)
UndecidedNeverPasses ==
  \A e \in effects : PassFor(e.tok, asks[e.tok].site, asks[e.tok].call)

(* A late result is history: it never reaches the model. *)
LateNeverReleased == kept \cap released = {}

(* Liveness: every turn ends, even with the policy worker dead. *)
TurnsEnd == (phase # "Idle") ~> (phase = "Idle")

(* With a worker that obeys a cancel, no call closed by an interrupt is   *)
(* left running:                                                            *)
(* nothing it does can happen after the cancel (#529). Mutant NoCancel.   *)
QuietAfterCancel == ObeyCancel => (cancelled \cap running = {})

(* Probe target: a late result was kept. Expected to be violated. *)
NoLateResult == kept = {}

=============================================================================
