----------------------------- MODULE HarnessMail -----------------------------
(***************************************************************************)
(* Mail and subagents in the harness (#478; RFCs                           *)
(* docs/rfcs/2026-12-18-harness-direction.md and                           *)
(* docs/rfcs/2026-12-18-harness-machinery.md, `crates/writfold-harness/     *)
(* src/bus.rs`, `engine/agents.rs`).                                       *)
(*                                                                         *)
(* Two agents: `main`, and a child `main` may spawn with a judged          *)
(* `spawn` call. The child's grants are what it asked for, met with its    *)
(* parent's; the parent's spawn call stays running until the child's turn  *)
(* ends, and the child's report returns as that call's result, judged and *)
(* recorded at subagent-return like any result. Either agent may send      *)
(* mail with a judged `mail` call. Mail waits in the recipient's bounded   *)
(* box and is delivered only when the recipient's next model request is   *)
(* assembled (the mail-deliver site), oldest first; mail-deliver may       *)
(* refuse a message, which bounces it to its sender. A full box refuses    *)
(* the sender: nothing is dropped. Mail to an agent whose turn has ended   *)
(* for good is bounced. Mail is data: it never changes anyone's grants.    *)
(*                                                                         *)
(* The site protocol itself (deadlines, late answers, crashes) is          *)
(* HarnessSite.tla; here every site answers pass or deny at once.          *)
(*                                                                         *)
(* The operator is a sender too (#528): its mail waits in the child's box *)
(* and is delivered at the child's next request, never mid-call (mutant   *)
(* OperatorMidCall).                                                       *)
(*                                                                         *)
(* Mutants (each must fail): MidCall (mail is delivered while the          *)
(* recipient is in a call), Twice (a delivered message stays in the box),  *)
(* DropOnFull (a full box drops the message and tells the sender it was    *)
(* queued), WidenGrants (the child gets what it asked for).                *)
(* Probe WaitsForSpawn: mail to `main` while it waits on the spawn call is *)
(* held until main's next request (the state is reachable).                *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS BoxLimit, MaxMail, MaxPrompts, MidCall, Twice, DropOnFull, WidenGrants,
          OperatorMidCall

Agents == {"main", "kid"}
Effects == {"read", "write"}
Msgs == 1..MaxMail
\* main may read but not write; a spawn may ask for either.
MainGrants == {"read"}
Other(a) == IF a = "main" THEN "kid" ELSE "main"

VARIABLES
  phase,      \* per agent: "Off" (kid not started / gone), "Idle", "Ready", "Model", "Call"
  call,       \* per agent: the kind of call in progress: "none", "tool", "spawn"
  alive,      \* the kid has been spawned and its turn has not ended
  grants,     \* per agent
  box,        \* per agent: the waiting messages, oldest first
  mstate,     \* per message: "unsent", "waiting", "delivered", "bounced", "refused", "lost"
  mfrom, mto, \* per message
  told,       \* per message: what its sender's call reported: "none", "queued", "full", "bounced"
  deliveries, \* per message: how often it reached a model request
  midcall,    \* ghost: messages delivered while the recipient was in a call
  got,        \* per agent: the messages delivered, in order
  nextMsg, prompts, spawned, reported

vars == <<phase, call, alive, grants, box, mstate, mfrom, mto, told, deliveries,
          midcall, got, nextMsg, prompts, spawned, reported>>

TypeOK ==
  /\ phase \in [Agents -> {"Off", "Idle", "Ready", "Model", "Call"}]
  /\ call \in [Agents -> {"none", "tool", "spawn"}]
  /\ grants \in [Agents -> SUBSET Effects]
  /\ box \in [Agents -> Seq(Msgs)]
  /\ mstate \in [Msgs -> {"unsent", "waiting", "delivered", "bounced", "refused", "lost"}]
  /\ told \in [Msgs -> {"none", "queued", "full", "bounced"}]
  /\ deliveries \in [Msgs -> Nat]

Init ==
  /\ phase = [a \in Agents |-> IF a = "main" THEN "Idle" ELSE "Off"]
  /\ call = [a \in Agents |-> "none"]
  /\ alive = FALSE
  /\ grants = [a \in Agents |-> IF a = "main" THEN MainGrants ELSE {}]
  /\ box = [a \in Agents |-> <<>>]
  /\ mstate = [m \in Msgs |-> "unsent"]
  /\ mfrom = [m \in Msgs |-> "main"] /\ mto = [m \in Msgs |-> "main"]
  /\ told = [m \in Msgs |-> "none"]
  /\ deliveries = [m \in Msgs |-> 0]
  /\ midcall = {}
  /\ got = [a \in Agents |-> <<>>]
  /\ nextMsg = 0 /\ prompts = 0 /\ spawned = FALSE /\ reported = FALSE

Live(a) == phase[a] # "Off"

(* The operator prompts `main`. *)
Prompt ==
  /\ phase["main"] = "Idle" /\ prompts < MaxPrompts
  /\ prompts' = prompts + 1
  /\ phase' = [phase EXCEPT !["main"] = "Ready"]
  /\ UNCHANGED <<call, alive, grants, box, mstate, mfrom, mto, told, deliveries,
                 midcall, got, nextMsg, spawned, reported>>

(* Deliver the head of `a`'s box: the mail-deliver site passes (`ok`) or   *)
(* refuses, which bounces it to its sender.                                *)
DeliverHead(a, ok) ==
  LET m == Head(box[a]) IN
  /\ box' = [box EXCEPT ![a] = IF Twice THEN @ ELSE Tail(@)]
  /\ IF ok
       THEN /\ mstate' = [mstate EXCEPT ![m] = "delivered"]
            /\ deliveries' = [deliveries EXCEPT ![m] = @ + 1]
            /\ got' = [got EXCEPT ![a] = Append(@, m)]
            /\ UNCHANGED told
       ELSE /\ mstate' = [mstate EXCEPT ![m] = "bounced"]
            /\ told' = [told EXCEPT ![m] = "bounced"]
            /\ UNCHANGED <<deliveries, got>>

(* The next model request is assembled for `a`. Waiting mail goes in it,   *)
(* one message at a time at the mail-deliver site, then the request is    *)
(* sent.                                                                   *)
DeliverAtRequest(a, ok) ==
  /\ phase[a] = "Ready" /\ box[a] # <<>>
  /\ (Twice => deliveries[Head(box[a])] < 2)
  /\ DeliverHead(a, ok)
  /\ UNCHANGED <<phase, call, alive, grants, mfrom, mto, midcall, nextMsg,
                 prompts, spawned, reported>>

Request(a) ==
  /\ phase[a] = "Ready" /\ (~Twice => box[a] = <<>>)
  /\ phase' = [phase EXCEPT ![a] = "Model"]
  /\ UNCHANGED <<call, alive, grants, box, mstate, mfrom, mto, told, deliveries,
                 midcall, got, nextMsg, prompts, spawned, reported>>

(* Mutant MidCall: mail reaches an agent that is in a call. *)
DeliverMidCall(a) ==
  /\ MidCall
  /\ phase[a] = "Call" /\ box[a] # <<>>
  /\ DeliverHead(a, TRUE)
  /\ midcall' = midcall \cup {Head(box[a])}
  /\ UNCHANGED <<phase, call, alive, grants, mfrom, mto, nextMsg, prompts,
                 spawned, reported>>

(* `a` sends mail to the other agent; mail-send passed (a denied send is  *)
(* a refusal like any call's and posts nothing).                           *)
Send(a) ==
  LET b == Other(a)
      m == nextMsg + 1 IN
  /\ phase[a] = "Model" /\ nextMsg < MaxMail
  /\ nextMsg' = m
  /\ mfrom' = [mfrom EXCEPT ![m] = a] /\ mto' = [mto EXCEPT ![m] = b]
  /\ CASE ~Live(b) ->
            /\ mstate' = [mstate EXCEPT ![m] = "bounced"]
            /\ told' = [told EXCEPT ![m] = "bounced"]
            /\ UNCHANGED box
       [] Len(box[b]) < BoxLimit ->
            /\ box' = [box EXCEPT ![b] = Append(@, m)]
            /\ mstate' = [mstate EXCEPT ![m] = "waiting"]
            /\ told' = [told EXCEPT ![m] = "queued"]
       [] OTHER ->
            IF DropOnFull
              THEN /\ mstate' = [mstate EXCEPT ![m] = "lost"]
                   /\ told' = [told EXCEPT ![m] = "queued"]
                   /\ UNCHANGED box
              ELSE /\ mstate' = [mstate EXCEPT ![m] = "refused"]
                   /\ told' = [told EXCEPT ![m] = "full"]
                   /\ UNCHANGED box
  \* The send's result is recorded and released: the next request follows.
  /\ phase' = [phase EXCEPT ![a] = "Ready"]
  /\ UNCHANGED <<call, alive, grants, deliveries, midcall, got, prompts,
                 spawned, reported>>

(* An ordinary tool call: dispatched, later returned and released. *)
Tool(a) ==
  /\ phase[a] = "Model"
  /\ phase' = [phase EXCEPT ![a] = "Call"] /\ call' = [call EXCEPT ![a] = "tool"]
  /\ UNCHANGED <<alive, grants, box, mstate, mfrom, mto, told, deliveries,
                 midcall, got, nextMsg, prompts, spawned, reported>>

ToolReturns(a) ==
  /\ phase[a] = "Call" /\ call[a] = "tool"
  /\ phase' = [phase EXCEPT ![a] = "Ready"] /\ call' = [call EXCEPT ![a] = "none"]
  /\ UNCHANGED <<alive, grants, box, mstate, mfrom, mto, told, deliveries,
                 midcall, got, nextMsg, prompts, spawned, reported>>

(* `main` spawns the kid; subagent-start passed. The kid's grants are     *)
(* what it asked for, met with main's.                                     *)
Spawn(asked) ==
  /\ phase["main"] = "Model" /\ ~spawned
  /\ spawned' = TRUE /\ alive' = TRUE
  /\ grants' = [grants EXCEPT !["kid"] = IF WidenGrants THEN asked ELSE asked \cap grants["main"]]
  /\ phase' = [phase EXCEPT !["main"] = "Call", !["kid"] = "Ready"]
  /\ call' = [call EXCEPT !["main"] = "spawn"]
  /\ UNCHANGED <<box, mstate, mfrom, mto, told, deliveries, midcall, got,
                 nextMsg, prompts, reported>>

(* An agent's model ends its turn (stop passed). The kid's end returns    *)
(* its report as the result of main's spawn call (subagent-return passed, *)
(* recorded); mail still waiting for the kid bounces to its senders.      *)
EndTurn(a) ==
  /\ phase[a] = "Model"
  /\ IF a = "kid"
       THEN LET waiting == {box["kid"][i] : i \in 1..Len(box["kid"])} IN
            /\ phase' = [phase EXCEPT !["kid"] = "Off", !["main"] = "Ready"]
            /\ call' = [call EXCEPT !["main"] = "none"]
            /\ alive' = FALSE /\ reported' = TRUE
            /\ box' = [box EXCEPT !["kid"] = <<>>]
            /\ mstate' = [m \in Msgs |-> IF m \in waiting THEN "bounced" ELSE mstate[m]]
            /\ told' = [m \in Msgs |-> IF m \in waiting THEN "bounced" ELSE told[m]]
       ELSE /\ phase' = [phase EXCEPT !["main"] = "Idle"]
            /\ UNCHANGED <<call, alive, reported, box, mstate, told>>
  /\ UNCHANGED <<grants, mfrom, mto, deliveries, midcall, got, nextMsg, prompts, spawned>>

(* The operator mails the child (`m` in the picker): judged at mail-send *)
(* like any send (a denied send posts nothing), recorded as the operator's*)
(* and delivered at the child's next request like any other mail, marked  *)
(* from the operator. Mail to a child that is gone bounces to the         *)
(* operator. Mutant OperatorMidCall: the operator's mail is handed to a   *)
(* child that is in a call.                                                *)
OperatorSend ==
  LET m == nextMsg + 1 IN
  /\ nextMsg < MaxMail
  /\ nextMsg' = m
  /\ mfrom' = [mfrom EXCEPT ![m] = "operator"] /\ mto' = [mto EXCEPT ![m] = "kid"]
  /\ CASE ~Live("kid") ->
            /\ mstate' = [mstate EXCEPT ![m] = "bounced"]
            /\ told' = [told EXCEPT ![m] = "bounced"]
            /\ UNCHANGED <<box, deliveries, midcall, got>>
       [] OperatorMidCall /\ phase["kid"] = "Call" ->
            /\ mstate' = [mstate EXCEPT ![m] = "delivered"]
            /\ told' = [told EXCEPT ![m] = "queued"]
            /\ deliveries' = [deliveries EXCEPT ![m] = @ + 1]
            /\ got' = [got EXCEPT !["kid"] = Append(@, m)]
            /\ midcall' = midcall \cup {m}
            /\ UNCHANGED box
       [] Len(box["kid"]) < BoxLimit ->
            /\ box' = [box EXCEPT !["kid"] = Append(@, m)]
            /\ mstate' = [mstate EXCEPT ![m] = "waiting"]
            /\ told' = [told EXCEPT ![m] = "queued"]
            /\ UNCHANGED <<deliveries, midcall, got>>
       [] OTHER ->
            /\ mstate' = [mstate EXCEPT ![m] = "refused"]
            /\ told' = [told EXCEPT ![m] = "full"]
            /\ UNCHANGED <<box, deliveries, midcall, got>>
  /\ UNCHANGED <<phase, call, alive, grants, prompts, spawned, reported>>

Next ==
  \/ Prompt
  \/ OperatorSend
  \/ \E a \in Agents :
       \/ \E ok \in BOOLEAN : DeliverAtRequest(a, ok)
       \/ Request(a) \/ DeliverMidCall(a) \/ Send(a)
       \/ Tool(a) \/ ToolReturns(a) \/ EndTurn(a)
  \/ \E asked \in SUBSET Effects : Spawn(asked)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Properties. *)

Sent == {m \in Msgs : mstate[m] # "unsent"}

(* Mail reaches a model only when the recipient's request is assembled,   *)
(* never in the middle of a call.                                          *)
NeverMidCall == midcall = {}

(* A message reaches a model at most once. *)
AtMostOnce == \A m \in Msgs : deliveries[m] <= 1

(* Nothing is dropped: a message the sender was told is queued is waiting,*)
(* delivered or bounced back to it; a full box refused it in the open.    *)
NothingDropped ==
  /\ \A m \in Sent : mstate[m] # "lost"
  /\ \A m \in Sent : told[m] = "queued" => mstate[m] \in {"waiting", "delivered", "bounced"}
  /\ \A m \in Sent : mstate[m] = "refused" <=> told[m] = "full"

(* Each recipient gets its mail oldest first (messages are numbered in    *)
(* the order they were sent).                                              *)
InOrder == \A a \in Agents : \A i, j \in 1..Len(got[a]) : i < j => got[a][i] < got[a][j]

(* A box never holds more than its limit. *)
Bounded == \A a \in Agents : Len(box[a]) <= BoxLimit

(* A child never holds an effect its parent does not; mail changes no     *)
(* grants.                                                                 *)
GrantsNarrow == /\ grants["kid"] \subseteq grants["main"]
                /\ grants["main"] = MainGrants

(* Probe target: main has mail waiting while its spawn call runs.         *)
(* Expected to be violated (the state is reachable).                      *)
NoMailDuringSpawn == ~(call["main"] = "spawn" /\ box["main"] # <<>>)

=============================================================================
