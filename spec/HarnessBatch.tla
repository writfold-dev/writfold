----------------------------- MODULE HarnessBatch -----------------------------
(***************************************************************************)
(* One model step that asks for two calls (#523; kernel                    *)
(* `writfold_core::native::batch::step`, proofs/Calculus/Batch.lean,       *)
(* engine/calls.rs). Beside `HarnessSite`, whose one agent has one call at *)
(* a time, here both calls of the step are judged at once, run apart and   *)
(* answered in any order; the model is asked again only when both were     *)
(* released, in the order they were written.                               *)
(*                                                                         *)
(* Around the engine, as in HarnessSite: a policy worker that answers each *)
(* consult with pass or deny, arbitrarily late and out of order; a tool    *)
(* worker that returns each running call in any order, also after the     *)
(* step was ended; a clock that makes a waited-on site undecided; an       *)
(* operator who may interrupt at any moment.                               *)
(*                                                                         *)
(* Every consult has a token, the index in `asks`. `Bind` is how the      *)
(* engine matches an answer to the call it is about: "token" (the design)  *)
(* or "site" (an answer for the site a call is at is taken by any call at *)
(* that site).                                                              *)
(*                                                                         *)
(* Mutants (each must fail): BindBySite (Bind = "site": call 2's pass is   *)
(* taken for call 1's consult, a dispatch without its pass) and           *)
(* ReleaseAsFinished (Ordered = FALSE: a result is released when it is    *)
(* answered, not at its position).                                         *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Bind, Ordered, Deadline

ASSUME Bind \in {"token", "site"}

N == 2
Calls == 1..N
Decisions == {"Pass", "Deny"}

VARIABLES
  st,          \* each call's place in its step
  tokOf,       \* the token of the consult each call waits on
  asks,        \* every consult: [site, call]; token = index
  said, inflight,
  running,     \* calls the tool worker is running
  late,        \* calls whose consult passed its deadline
  dispatched, recorded, refused, kept,
  released,    \* the calls given to the model, in the order given
  requested, ended,
  effects, accepted

vars == <<st, tokOf, asks, said, inflight, running, late, dispatched, recorded,
          refused, kept, released, requested, ended, effects, accepted>>

Answer(f, s, c, d) == [for |-> f, site |-> s, call |-> c, d |-> d]
Effect(k, t, c) == [kind |-> k, tok |-> t, call |-> c]

Init ==
  /\ st = [c \in Calls |-> "idle"] /\ tokOf = [c \in Calls |-> 0]
  /\ asks = <<>> /\ said = {} /\ inflight = {}
  /\ running = {} /\ late = {}
  /\ dispatched = [c \in Calls |-> 0]
  /\ recorded = {} /\ refused = {} /\ kept = {}
  /\ released = <<>> /\ requested = FALSE /\ ended = FALSE
  /\ effects = {} /\ accepted = {}

TypeOK ==
  /\ st \in [Calls -> {"idle", "judging", "running", "settling", "answered", "released", "closed"}]
  /\ running \subseteq Calls /\ late \subseteq Calls /\ kept \subseteq Calls
  /\ recorded \subseteq Calls /\ refused \subseteq Calls
  /\ dispatched \in [Calls -> Nat]
  /\ inflight \subseteq said

(* The model asked for both calls: each is judged at pre-tool. *)
Open ==
  /\ \A c \in Calls : st[c] = "idle"
  /\ ~ended
  /\ asks' = <<[site |-> "pre-tool", call |-> 1], [site |-> "pre-tool", call |-> 2]>>
  /\ tokOf' = [c \in Calls |-> c]
  /\ st' = [c \in Calls |-> "judging"]
  /\ UNCHANGED <<said, inflight, running, late, dispatched, recorded, refused, kept,
                 released, requested, ended, effects, accepted>>

(* The policy worker answers a consult, when it likes. *)
WorkerAnswers(t, d) ==
  /\ t \in 1..Len(asks)
  /\ ~\E a \in said : a.for = t
  /\ LET a == Answer(t, asks[t].site, asks[t].call, d)
     IN /\ said' = said \cup {a} /\ inflight' = inflight \cup {a}
  /\ UNCHANGED <<st, tokOf, asks, running, late, dispatched, recorded, refused, kept,
                 released, requested, ended, effects, accepted>>

SiteOf(c) == IF st[c] = "judging" THEN "pre-tool" ELSE "post-tool"

Take(c, a) ==
  /\ st[c] \in {"judging", "settling"}
  /\ a.site = SiteOf(c)
  /\ IF Bind = "token" THEN a.for = tokOf[c] ELSE TRUE

(* The batch ends: the calls not yet answered are closed, the ones running *)
(* are told to stop (an interrupt, or a result that could not be recorded). *)
End ==
  /\ ended' = TRUE
  /\ st' = [c \in Calls |-> IF st[c] \in {"answered", "released"} THEN st[c] ELSE "closed"]
  /\ late' = {}

Apply(c, a) ==
  /\ accepted' = accepted \cup {[for |-> a.for, cur |-> tokOf[c]]}
  /\ CASE st[c] = "judging" /\ a.d = "Pass" ->
            /\ st' = [st EXCEPT ![c] = "running"]
            /\ running' = running \cup {c}
            /\ dispatched' = [dispatched EXCEPT ![c] = @ + 1]
            /\ effects' = effects \cup {Effect("dispatch", a.for, c)}
            /\ UNCHANGED <<recorded, refused, ended, late>>
       [] st[c] = "judging" ->
            /\ st' = [st EXCEPT ![c] = "answered"]
            /\ refused' = refused \cup {c} /\ late' = late \ {c}
            /\ UNCHANGED <<running, dispatched, recorded, ended, effects>>
       [] st[c] = "settling" /\ a.d = "Pass" ->
            /\ st' = [st EXCEPT ![c] = "answered"]
            /\ recorded' = recorded \cup {c} /\ late' = late \ {c}
            /\ effects' = effects \cup {Effect("record", a.for, c)}
            /\ UNCHANGED <<running, dispatched, refused, ended>>
       [] OTHER -> /\ End /\ UNCHANGED <<running, dispatched, recorded, refused, effects>>
  /\ UNCHANGED <<tokOf, asks, said, kept, released, requested>>

DeliverTaken ==
  \E a \in inflight, c \in Calls :
    /\ Take(c, a)
    /\ inflight' = inflight \ {a}
    /\ Apply(c, a)

DeliverDropped ==
  \E a \in inflight :
    /\ ~\E c \in Calls : Take(c, a)
    /\ inflight' = inflight \ {a}
    /\ UNCHANGED <<st, tokOf, asks, said, running, late, dispatched, recorded, refused,
                   kept, released, requested, ended, effects, accepted>>

(* A tool returns a running call; one closed by the end returns late. *)
Return(c) ==
  /\ c \in running
  /\ running' = running \ {c}
  /\ IF st[c] = "running"
       THEN /\ st' = [st EXCEPT ![c] = "settling"]
            /\ asks' = Append(asks, [site |-> "post-tool", call |-> c])
            /\ tokOf' = [tokOf EXCEPT ![c] = Len(asks) + 1]
            /\ UNCHANGED kept
       ELSE /\ kept' = kept \cup {c} /\ UNCHANGED <<st, asks, tokOf>>
  /\ UNCHANGED <<said, inflight, late, dispatched, recorded, refused, released,
                 requested, ended, effects, accepted>>

Tick ==
  /\ \E c \in Calls : st[c] \in {"judging", "settling"} /\ c \notin late /\ late' = late \cup {c}
  /\ UNCHANGED <<st, tokOf, asks, said, inflight, running, dispatched, recorded, refused,
                 kept, released, requested, ended, effects, accepted>>

(* The site is undecided: never a pass. *)
Expire ==
  /\ Deadline
  /\ \E c \in late :
       IF st[c] = "judging"
         THEN /\ st' = [st EXCEPT ![c] = "answered"]
              /\ refused' = refused \cup {c} /\ late' = late \ {c}
              /\ UNCHANGED <<ended>>
         ELSE /\ End /\ UNCHANGED <<refused>>
  /\ UNCHANGED <<tokOf, asks, said, inflight, running, dispatched, recorded, kept,
                 released, requested, effects, accepted>>

(* The next answer is released, in the order the calls were written. *)
Release ==
  /\ ~ended /\ ~requested
  /\ \E c \in Calls :
       /\ st[c] = "answered"
       /\ Ordered => c = Len(released) + 1
       /\ released' = Append(released, c)
       /\ st' = [st EXCEPT ![c] = "released"]
  /\ UNCHANGED <<tokOf, asks, said, inflight, running, late, dispatched, recorded, refused,
                 kept, requested, ended, effects, accepted>>

(* Every call answered and released: ask the model again. *)
Request ==
  /\ ~ended /\ ~requested
  /\ Len(released) = N
  /\ requested' = TRUE
  /\ effects' = effects \cup {Effect("request", 0, 0)}
  /\ UNCHANGED <<st, tokOf, asks, said, inflight, running, late, dispatched, recorded,
                 refused, kept, released, ended, accepted>>

Interrupt ==
  /\ ~ended /\ ~requested /\ \E c \in Calls : st[c] # "idle"
  /\ End
  /\ UNCHANGED <<tokOf, asks, said, inflight, running, dispatched, recorded, refused, kept,
                 released, requested, effects, accepted>>

Next ==
  \/ Open \/ Release \/ Request \/ Interrupt \/ Tick \/ Expire
  \/ \E t \in 1..Len(asks), d \in Decisions : WorkerAnswers(t, d)
  \/ DeliverTaken \/ DeliverDropped
  \/ \E c \in Calls : Return(c)

(* The engine, the clock and the tools make progress; the policy worker   *)
(* need not, and nobody need interrupt.                                    *)
Fairness ==
  /\ WF_vars(Open) /\ WF_vars(Tick) /\ WF_vars(Expire)
  /\ WF_vars(Release) /\ WF_vars(Request)
  /\ \A c \in Calls : WF_vars(Return(c))

Spec == Init /\ [][Next]_vars /\ Fairness

-----------------------------------------------------------------------------

PassFor(t, s, c) == \E a \in said : a.for = t /\ a.d = "Pass" /\ a.site = s /\ a.call = c

(* Dispatch_needs_pass, per call: a call runs only on a pass for its own   *)
(* pre-tool consult.                                                       *)
DispatchNeedsPass ==
  \A e \in effects : e.kind = "dispatch" =>
    /\ asks[e.tok] = [site |-> "pre-tool", call |-> e.call]
    /\ PassFor(e.tok, "pre-tool", e.call)

(* Release_needs_record: a result is released only recorded, or as the     *)
(* refusal of a call that was not run.                                     *)
ReleaseNeedsRecord ==
  /\ \A i \in DOMAIN released : released[i] \in recorded \cup refused
  /\ \A e \in effects : e.kind = "record" =>
       /\ asks[e.tok] = [site |-> "post-tool", call |-> e.call]
       /\ PassFor(e.tok, "post-tool", e.call)

(* Release_in_call_order: whatever order the calls were answered in. *)
ReleaseInOrder == \A i \in DOMAIN released : released[i] = i

(* Request_needs_all_answered: the model is asked again only when every    *)
(* call was answered and released.                                         *)
RequestNeedsAll ==
  requested => /\ Len(released) = N /\ \A c \in Calls : st[c] = "released"

StaleChangesNothing == \A x \in accepted : x.for = x.cur

AtMostOnce == \A c \in Calls : dispatched[c] <= 1

UndecidedNeverPasses ==
  \A e \in effects : e.kind # "request" => PassFor(e.tok, asks[e.tok].site, asks[e.tok].call)

(* Interrupt_ends: an ended step leaves no call open and asks no more. *)
EndedIsQuiet ==
  ended => /\ ~requested
           /\ \A c \in Calls : st[c] \in {"answered", "released", "closed"}

(* A late result is history. *)
LateNeverReleased == \A i \in DOMAIN released : released[i] \notin kept

(* Liveness: the step is asked again or ended, even with the policy worker *)
(* dead.                                                                   *)
StepEnds == (\E c \in Calls : st[c] # "idle") ~> (requested \/ ended)

=============================================================================
