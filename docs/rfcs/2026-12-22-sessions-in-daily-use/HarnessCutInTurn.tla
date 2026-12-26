-------------------------- MODULE HarnessCutInTurn --------------------------
(***************************************************************************)
(* A cut of the context inside a turn: a draft                             *)
(* (docs/rfcs/2026-12-22-sessions-in-daily-use.md, amendment of            *)
(* 26 December 2026).                                                      *)
(*                                                                         *)
(* A turn is requests and calls. When every call of a response has its     *)
(* result the turn is at "ask": its next request is to be sent. There, and *)
(* at a turn's end as today, a cut may be tried: pre-compact (which cuts   *)
(* the ledger, so no earlier read is credit), a summary (a request of the  *)
(* turn, never its last), post-compact, and then the conversation is cut.  *)
(* The request waits meanwhile and is sent after, cut or not. A try inside *)
(* a turn comes only when the context has reached the limit and Gap        *)
(* requests were sent since the last try.                                  *)
(*                                                                         *)
(* The operator may type into a turn (the message waits and goes with the  *)
(* next request, as a prompt, which a cut keeps), may interrupt it (the    *)
(* turn ends and a cut in progress is given up; the conversation is as it  *)
(* was), and the process may crash at any step.                            *)
(*                                                                         *)
(* One read stands for all: `inConv` says its result is in the             *)
(* conversation, `credit` that it licenses an edit.                        *)
(*                                                                         *)
(* Mutants (each must fail):                                               *)
(*   CutWhileOpen   a cut is tried while a call is open or a request flies *)
(*   SendDuringCut  the turn's request is sent while a cut is in progress  *)
(*   ConvFirst      the conversation is cut before the ledger              *)
(*   KeepCredit     the ledger's cut leaves the credit                     *)
(*   DropTyped      the cut drops the operator's messages                  *)
(*   NoGap          a cut is tried before every request                    *)
(*   SummaryLast    the summary takes the turn's last request              *)
(*   SkipCut        the request is sent although a cut was due and allowed *)
(*                                                                         *)
(* Probes (each reaches the state its name denies):                        *)
(*   MidTurnCut     the conversation is cut inside a turn                  *)
(*   OverAfterTry   a request leaves over the limit after a cut that was   *)
(*                  tried and not made                                     *)
(*   GivenUp        an interrupt after the ledger's cut and before the     *)
(*                  conversation's: the credit is gone and the context is  *)
(*                  not (the safe side)                                    *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS Limit, MaxCtx, Gap, Allow, MaxTyped, MaxCrashes, MaxTurns,
          CutWhileOpen, SendDuringCut, ConvFirst, KeepCredit, DropTyped,
          NoGap, SummaryLast, SkipCut

VARIABLES
  phase,     \* "idle" | "ask" | "flight" | "calls" | "down"
  open,      \* calls of the last response without a result
  ctx,       \* the context's size
  stage,     \* a cut in progress: "none" | "pre" | "sum" | "post"
  wantSum,   \* its summary is asked for
  lateLedger,\* (mutant ConvFirst) the ledger's cut is still to come
  since,     \* the turn's requests since a cut was last tried, up to Gap
  left,      \* the model requests the turn may still make
  inConv,    \* the read's result is in the conversation
  credit,    \* the read licenses an edit
  waiting,   \* messages the operator typed that wait for the next request
  typedIn,   \* messages the operator typed that are in the conversation
  accepted,  \* ghost: messages the operator typed, in this life
  badCut,    \* ghost: the conversation was cut with a call open or a request in flight
  close,     \* ghost: two tries inside turns were fewer than Gap requests apart
  reqSince,  \* ghost: requests since the last try inside a turn, up to Gap
  hadTry,    \* ghost: a cut was tried inside a turn, in this life
  skipped,   \* ghost: a request left although a cut was due and allowed
  midCuts,   \* ghost: the conversation was cut inside a turn
  overTried, \* ghost: a request left over the limit after a try that made no cut
  lastTry,   \* ghost: "none" | "made" | "not": how the last try ended
  crashes, turns

vars == <<phase, open, ctx, stage, wantSum, lateLedger, since, left, inConv, credit,
          waiting, typedIn, accepted, badCut, close, reqSince, hadTry, skipped,
          midCuts, overTried, lastTry, crashes, turns>>

Due == ctx >= Limit
Up == phase # "down"
Min(a, b) == IF a < b THEN a ELSE b

TypeOK ==
  /\ phase \in {"idle", "ask", "flight", "calls", "down"}
  /\ open \in 0..2 /\ ctx \in 0..MaxCtx
  /\ stage \in {"none", "pre", "sum", "post"}
  /\ since \in 0..Gap /\ left \in 0..Allow
  /\ inConv \in BOOLEAN /\ credit \in BOOLEAN
  /\ waiting \in 0..MaxTyped /\ typedIn \in 0..MaxTyped

Init ==
  /\ phase = "idle" /\ open = 0 /\ ctx = 0 /\ stage = "none" /\ wantSum = FALSE
  /\ lateLedger = FALSE /\ since = Gap /\ left = 0
  /\ inConv = FALSE /\ credit = FALSE
  /\ waiting = 0 /\ typedIn = 0 /\ accepted = 0
  /\ badCut = FALSE /\ close = FALSE /\ reqSince = 0 /\ hadTry = FALSE
  /\ skipped = FALSE /\ midCuts = 0 /\ overTried = FALSE /\ lastTry = "none"
  /\ crashes = 0 /\ turns = 0

(* The operator's prompt starts a turn. *)
Prompt ==
  /\ phase = "idle" /\ stage = "none" /\ turns < MaxTurns
  /\ phase' = "ask" /\ left' = Allow /\ turns' = turns + 1
  /\ UNCHANGED <<open, ctx, stage, wantSum, lateLedger, since, inConv, credit,
                 waiting, typedIn, accepted, badCut, close, reqSince, hadTry,
                 skipped, midCuts, overTried, lastTry, crashes>>

(* The operator types into a turn: the message waits, and the allowance    *)
(* starts again, as it does for a prompt. (The engine starts it again when *)
(* the message goes with a request; for every request that follows that is *)
(* the same allowance.)                                                    *)
Type ==
  /\ phase \in {"ask", "flight", "calls"} /\ accepted < MaxTyped
  /\ waiting' = waiting + 1 /\ accepted' = accepted + 1 /\ left' = Allow
  /\ UNCHANGED <<phase, open, ctx, stage, wantSum, lateLedger, since, inConv,
                 credit, typedIn, badCut, close, reqSince, hadTry, skipped,
                 midCuts, overTried, lastTry, crashes, turns>>

(* Whether a cut is to be tried before the turn's next request. *)
Wanted == Due /\ (NoGap \/ since >= Gap) /\ left > 0

(* The turn's next request leaves, with what waits. *)
Send ==
  /\ phase = "ask" /\ left > 0
  /\ stage = "none" \/ SendDuringCut
  /\ ~Wanted \/ SkipCut
  /\ phase' = "flight" /\ left' = left - 1
  /\ since' = Min(Gap, since + 1) /\ reqSince' = Min(Gap, reqSince + 1)
  /\ typedIn' = typedIn + waiting /\ waiting' = 0
  /\ skipped' = (skipped \/ (Due /\ since >= Gap /\ stage = "none"))
  /\ overTried' = (overTried \/ (Due /\ lastTry = "not"))
  /\ lastTry' = "none"
  /\ UNCHANGED <<open, ctx, stage, wantSum, lateLedger, inConv, credit, accepted,
                 badCut, close, hadTry, midCuts, crashes, turns>>

(* No request is left: the turn ends. *)
Spent ==
  /\ phase = "ask" /\ left = 0 /\ stage = "none"
  /\ phase' = "idle"
  /\ UNCHANGED <<open, ctx, stage, wantSum, lateLedger, since, left, inConv,
                 credit, waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, skipped, midCuts, overTried, lastTry, crashes, turns>>

(* The response: calls, or the turn's end. *)
Respond ==
  /\ phase = "flight"
  /\ ctx' = Min(MaxCtx, ctx + 1)
  /\ \/ \E n \in 1..2 : open' = n /\ phase' = "calls"
     \/ open' = 0 /\ phase' = "idle"
  /\ UNCHANGED <<stage, wantSum, lateLedger, since, left, inConv, credit, waiting,
                 typedIn, accepted, badCut, close, reqSince, hadTry, skipped,
                 midCuts, overTried, lastTry, crashes, turns>>

(* A call's result; it may be a read. *)
Result ==
  /\ phase = "calls" /\ open > 0
  /\ open' = open - 1
  /\ phase' = IF open = 1 THEN "ask" ELSE "calls"
  /\ \E grow \in 0..1 : ctx' = Min(MaxCtx, ctx + grow)
  /\ \/ inConv' = TRUE /\ credit' = TRUE
     \/ UNCHANGED <<inConv, credit>>
  /\ UNCHANGED <<stage, wantSum, lateLedger, since, left, waiting, typedIn,
                 accepted, badCut, close, reqSince, hadTry, skipped, midCuts,
                 overTried, lastTry, crashes, turns>>

(* A cut is tried inside a turn: pre-compact is asked. *)
StartCut ==
  /\ stage = "none" /\ Wanted
  /\ phase = "ask" \/ (CutWhileOpen /\ phase \in {"flight", "calls"})
  /\ stage' = "pre"
  /\ wantSum' = (IF SummaryLast THEN left >= 1 ELSE left >= 2)
  /\ since' = 0 /\ reqSince' = 0 /\ hadTry' = TRUE
  /\ close' = (close \/ (hadTry /\ reqSince < Gap))
  /\ UNCHANGED <<phase, open, ctx, lateLedger, left, inConv, credit, waiting,
                 typedIn, accepted, badCut, skipped, midCuts, overTried, lastTry,
                 crashes, turns>>

(* A cut is tried at a turn's end, as today: its summary is charged to no  *)
(* turn.                                                                   *)
StartCutIdle ==
  /\ stage = "none" /\ phase = "idle" /\ Due /\ since > 0
  /\ stage' = "pre" /\ wantSum' = TRUE /\ since' = 0
  /\ UNCHANGED <<phase, open, ctx, lateLedger, left, inConv, credit, waiting,
                 typedIn, accepted, badCut, close, reqSince, hadTry, skipped,
                 midCuts, overTried, lastTry, crashes, turns>>

(* pre-compact passed: the ledger is cut, so no earlier read is credit.    *)
PrePass ==
  /\ Up /\ stage = "pre"
  /\ IF ConvFirst THEN lateLedger' = TRUE /\ UNCHANGED credit
     ELSE /\ credit' = (IF KeepCredit THEN credit ELSE FALSE)
          /\ UNCHANGED lateLedger
  /\ stage' = IF wantSum THEN "sum" ELSE "post"
  /\ left' = IF wantSum /\ phase # "idle" THEN left - 1 ELSE left
  /\ UNCHANGED <<phase, open, ctx, wantSum, since, inConv, waiting, typedIn,
                 accepted, badCut, close, reqSince, hadTry, skipped, midCuts,
                 overTried, lastTry, crashes, turns>>

(* pre-compact refused or ran out of time: nothing is cut, and a row says so. *)
PreRefuse ==
  /\ Up /\ stage = "pre"
  /\ stage' = "none" /\ lastTry' = "not"
  /\ UNCHANGED <<phase, open, ctx, wantSum, lateLedger, since, left, inConv,
                 credit, waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, skipped, midCuts, overTried, crashes, turns>>

(* The summary came, or did not: the cut goes on either way. *)
Summed ==
  /\ Up /\ stage = "sum"
  /\ stage' = "post"
  /\ UNCHANGED <<phase, open, ctx, wantSum, lateLedger, since, left, inConv,
                 credit, waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, skipped, midCuts, overTried, lastTry, crashes, turns>>

(* post-compact named the rows and they fit: the conversation is cut. The  *)
(* operator's messages stay, word for word.                                *)
Cut ==
  /\ Up /\ stage = "post"
  /\ stage' = "none" /\ ctx' = 0 /\ inConv' = FALSE
  /\ typedIn' = IF DropTyped THEN 0 ELSE typedIn
  /\ badCut' = (badCut \/ open # 0 \/ phase = "flight")
  /\ midCuts' = IF phase # "idle" THEN midCuts + 1 ELSE midCuts
  /\ lastTry' = "made"
  /\ UNCHANGED <<phase, open, wantSum, lateLedger, since, left, credit, waiting,
                 accepted, close, reqSince, hadTry, skipped, overTried, crashes,
                 turns>>

(* The rows to put back do not fit: nothing is cut. *)
Tiny ==
  /\ Up /\ stage = "post"
  /\ stage' = "none" /\ lastTry' = "not"
  /\ UNCHANGED <<phase, open, ctx, wantSum, lateLedger, since, left, inConv,
                 credit, waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, skipped, midCuts, overTried, crashes, turns>>

(* (Mutant ConvFirst) the ledger is cut after the conversation. *)
LateLedger ==
  /\ lateLedger /\ stage = "none"
  /\ credit' = FALSE /\ lateLedger' = FALSE
  /\ UNCHANGED <<phase, open, ctx, stage, wantSum, since, left, inConv, waiting,
                 typedIn, accepted, badCut, close, reqSince, hadTry, skipped,
                 midCuts, overTried, lastTry, crashes, turns>>

(* The operator interrupts: the turn ends, its open calls are closed, and  *)
(* a cut in progress is given up. What waited is given back to the prompt. *)
Interrupt ==
  /\ phase \in {"ask", "flight", "calls"}
  /\ phase' = "idle" /\ open' = 0 /\ stage' = "none"
  /\ accepted' = accepted - waiting /\ waiting' = 0
  /\ lastTry' = "none"
  /\ UNCHANGED <<ctx, wantSum, lateLedger, since, left, inConv, credit, typedIn,
                 badCut, close, reqSince, hadTry, skipped, midCuts, overTried,
                 crashes, turns>>

(* The process dies: what was in memory is gone, the credit with it. *)
Crash ==
  /\ Up /\ crashes < MaxCrashes
  /\ phase' = "down" /\ crashes' = crashes + 1
  /\ open' = 0 /\ stage' = "none" /\ credit' = FALSE /\ lateLedger' = FALSE
  /\ accepted' = accepted - waiting /\ waiting' = 0
  /\ since' = Gap /\ reqSince' = 0 /\ hadTry' = FALSE /\ lastTry' = "none"
  /\ UNCHANGED <<ctx, wantSum, left, inConv, typedIn, badCut, close, skipped,
                 midCuts, overTried, turns>>

Resume ==
  /\ phase = "down" /\ phase' = "idle"
  /\ UNCHANGED <<open, ctx, stage, wantSum, lateLedger, since, left, inConv,
                 credit, waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, skipped, midCuts, overTried, lastTry, crashes, turns>>

Next ==
  \/ Prompt \/ Type \/ Send \/ Spent \/ Respond \/ Result \/ StartCut
  \/ StartCutIdle \/ PrePass \/ PreRefuse \/ Summed \/ Cut \/ Tiny \/ LateLedger
  \/ Interrupt \/ Crash \/ Resume

Spec == Init /\ [][Next]_vars

(* For the liveness check: the host does what it can, and the operator and *)
(* a crash are not obliged to do anything.                                 *)
FairSpec ==
  /\ Spec
  /\ WF_vars(Send) /\ WF_vars(Spent) /\ WF_vars(StartCut)
  /\ WF_vars(PrePass \/ PreRefuse) /\ WF_vars(Summed) /\ WF_vars(Cut \/ Tiny)

-----------------------------------------------------------------------------
(* Properties. *)

(* The conversation is cut only with no call open and no request in flight. *)
NeverCutOpen == ~badCut

(* While a cut is in progress the turn's request waits. *)
RequestWaits == ~(phase = "flight" /\ stage # "none")

(* Credit never outlives the context: a read whose result the cut dropped  *)
(* licenses nothing, at any step, whatever is given up or lost on the way. *)
CreditInContext == credit => inConv

(* What the operator typed is in the conversation or waits: a cut drops    *)
(* none of it.                                                             *)
TypedKept == accepted = waiting + typedIn

(* Two tries inside turns are at least Gap requests apart. *)
Spaced == ~close

(* A cut that asks for a summary leaves the request it was made for. *)
CutIsFollowed == (phase = "ask" /\ stage # "none") => left >= 1

(* No request leaves when a cut was due and allowed and was not tried. *)
TriedWhenDue == ~skipped

(* Liveness: a cut in progress ends, and a turn at "ask" moves on. *)
CutEnds == (stage # "none") ~> (stage = "none")
AskEnds == (phase = "ask") ~> (phase # "ask")

(* Probe targets. *)
NoMidCut == midCuts = 0
NeverOverAfterTry == ~overTried
NeverGivenUp == ~(phase = "idle" /\ stage = "none" /\ inConv /\ ~credit /\ ctx >= Limit /\ midCuts = 0 /\ crashes = 0)

=============================================================================
