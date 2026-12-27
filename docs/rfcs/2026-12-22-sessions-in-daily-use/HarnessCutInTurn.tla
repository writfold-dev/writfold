-------------------------- MODULE HarnessCutInTurn --------------------------
(***************************************************************************)
(* A cut of the context inside a turn: a draft                             *)
(* (docs/rfcs/2026-12-22-sessions-in-daily-use.md, amendment of            *)
(* 26 December 2026).                                                      *)
(*                                                                         *)
(* A turn is requests and calls. When every call of a response has its     *)
(* result, or a stop was refused, the turn is at "ask": its next request   *)
(* is to be sent. There, and at a turn's end as today, a cut may be tried: *)
(* pre-compact (which cuts the ledger, so no earlier read is credit), a    *)
(* summary (a request of the turn, never its last), post-compact, and then *)
(* the conversation is cut. The request waits meanwhile and is sent after, *)
(* cut or not: a cut is tried once for a request.                          *)
(*                                                                         *)
(* The size a request is judged by is the size the provider last reported  *)
(* (`rep`) and what was appended since; `ctx` is the two together. There   *)
(* are two marks. From Limit a cut is tried when Gap requests of the       *)
(* session were sent since a try that the gap allowed. From Hard no gap    *)
(* holds a try back: a cut is tried before every request, and only its     *)
(* summary keeps the gap. A try begins with the weighing of what a cut     *)
(* would do. A try that only the second mark made goes on to pre-compact   *)
(* only when the weighing says that the cut would make room; after a try   *)
(* whose rows did not fit, it says that none would, until a cut is made.   *)
(* So at the second mark the ledger is not cut before every request for a  *)
(* cut that cannot be made.                                                *)
(*                                                                         *)
(* What was appended since the last request left (the results, what the    *)
(* operator typed) is released into the conversation before the cut is     *)
(* planned, and the cut keeps all of it.                                   *)
(*                                                                         *)
(* The operator may type into a turn (the message waits and goes with the  *)
(* next request, as a prompt, which a cut keeps), may interrupt it (the    *)
(* turn ends and a cut in progress is given up; the conversation is as it  *)
(* was; a summary that was asked for may still arrive, and it is not the   *)
(* summary of any later cut), and the process may crash at any step.       *)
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
(*   NoGap          under the second mark a cut is tried before every      *)
(*                  request                                                *)
(*   SummaryLast    the summary takes the turn's last request              *)
(*   SkipCut        the request is sent although a cut was due and allowed *)
(*   ReportedOnly   the size is the provider's last report alone           *)
(*   NoHard         there is no second mark: the gap holds every try back  *)
(*   HardSummary    at the second mark the summary is asked every time     *)
(*   NoIdentity     a given-up cut's summary is taken for the next cut's   *)
(*   HardBlind      at the second mark pre-compact is asked without the    *)
(*                  weighing                                               *)
(*   DropUnsent     the cut drops what was appended since the last request *)
(*                                                                         *)
(* Probes (each reaches the state its name denies):                        *)
(*   MidTurnCut     the conversation is cut inside a turn                  *)
(*   OverAfterTry   a request leaves over the limit after a cut that was   *)
(*                  tried and not made                                     *)
(*   GivenUp        an interrupt after the ledger's cut and before the     *)
(*                  conversation's: the credit is gone and the context is  *)
(*                  not (the safe side)                                    *)
(*   TriedAtEnd     after a cut was given up, the turn's end tries one     *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS Limit, Hard, MaxCtx, Gap, Allow, MaxTyped, MaxCrashes, MaxTurns,
          CutWhileOpen, SendDuringCut, ConvFirst, KeepCredit, DropTyped,
          NoGap, SummaryLast, SkipCut, ReportedOnly, NoHard, HardSummary,
          NoIdentity, HardBlind, DropUnsent

VARIABLES
  phase,     \* "idle" | "ask" | "flight" | "calls" | "down"
  open,      \* calls of the last response without a result
  ctx,       \* the context's size: what was reported and what was appended since
  rep,       \* the size the provider last reported
  stage,     \* a cut in progress: "none" | "pre" | "sum" | "post"
  wantSum,   \* its summary is asked for
  forced,    \* only the second mark made it: the gap had not passed
  noRoom,    \* the last try's rows did not fit, and no cut was made since
  fresh,     \* the conversation ends in items that no request has carried yet
  lateLedger,\* (mutant ConvFirst) the ledger's cut is still to come
  since,     \* the session's requests since a try that the gap allowed, up to Gap
  left,      \* the model requests the turn may still make
  asked,     \* a cut was tried for the request that waits
  idleTried, \* a cut was tried at this turn's end
  stale,     \* a given-up cut's summary is still on its way
  inConv,    \* the read's result is in the conversation
  credit,    \* the read licenses an edit
  waiting,   \* messages the operator typed that wait for the next request
  typedIn,   \* messages the operator typed that are in the conversation
  accepted,  \* ghost: messages the operator typed, in this life
  badCut,    \* ghost: the conversation was cut with a call open or a request in flight
  close,     \* ghost: two tries under the second mark were fewer than Gap requests apart
  reqSince,  \* ghost: requests since the last try under the second mark, up to Gap
  hadTry,    \* ghost: such a try was made inside a turn, in this life
  sumClose,  \* ghost: a summary inside a turn was asked fewer than Gap requests after one
  sumSince,  \* ghost: requests since a summary was last asked for, up to Gap
  hadSum,    \* ghost: a summary was asked for, in this life
  skipped,   \* ghost: a request left although a cut was due and allowed
  hardSkipped, \* ghost: a request left at the second mark with no cut tried for it
  wrongSum,  \* ghost: a cut took a summary that was asked for another
  wasted,    \* ghost: tries that only the second mark made, cut the ledger and made no cut, in a row
  droppedUnsent, \* ghost: a cut dropped an item that no request had carried
  gaveUp,    \* ghost: this turn's cut was given up
  midCuts,   \* ghost: the conversation was cut inside a turn
  overTried, \* ghost: a request left over the limit after a try that made no cut
  lastTry,   \* ghost: "none" | "made" | "not": how the last try ended
  crashes, turns

vars == <<phase, open, ctx, rep, stage, wantSum, forced, noRoom, fresh, lateLedger, since, left, asked,
          idleTried, stale, inConv, credit, waiting, typedIn, accepted, badCut,
          close, reqSince, hadTry, sumClose, sumSince, hadSum, skipped,
          hardSkipped, wrongSum, wasted, droppedUnsent, gaveUp, midCuts, overTried, lastTry, crashes,
          turns>>

(* The size a request is judged by. *)
Size == IF ReportedOnly THEN rep ELSE ctx
Due == Size >= Limit
Over == ~NoHard /\ Size >= Hard
Up == phase # "down"
Min(a, b) == IF a < b THEN a ELSE b

TypeOK ==
  /\ phase \in {"idle", "ask", "flight", "calls", "down"}
  /\ open \in 0..2 /\ ctx \in 0..MaxCtx /\ rep \in 0..MaxCtx
  /\ stage \in {"none", "pre", "sum", "post"}
  /\ since \in 0..Gap /\ left \in 0..Allow
  /\ inConv \in BOOLEAN /\ credit \in BOOLEAN /\ asked \in BOOLEAN
  /\ waiting \in 0..MaxTyped /\ typedIn \in 0..MaxTyped

Init ==
  /\ phase = "idle" /\ open = 0 /\ ctx = 0 /\ rep = 0 /\ stage = "none"
  /\ wantSum = FALSE /\ forced = FALSE /\ noRoom = FALSE /\ fresh = FALSE
  /\ lateLedger = FALSE /\ since = Gap /\ left = 0
  /\ asked = FALSE /\ idleTried = FALSE /\ stale = FALSE
  /\ inConv = FALSE /\ credit = FALSE
  /\ waiting = 0 /\ typedIn = 0 /\ accepted = 0
  /\ badCut = FALSE /\ close = FALSE /\ reqSince = 0 /\ hadTry = FALSE
  /\ sumClose = FALSE /\ sumSince = 0 /\ hadSum = FALSE
  /\ skipped = FALSE /\ hardSkipped = FALSE /\ wrongSum = FALSE /\ gaveUp = FALSE
  /\ wasted = 0 /\ droppedUnsent = FALSE
  /\ midCuts = 0 /\ overTried = FALSE /\ lastTry = "none"
  /\ crashes = 0 /\ turns = 0

(* The operator's prompt starts a turn. *)
Prompt ==
  /\ phase = "idle" /\ stage = "none" /\ turns < MaxTurns
  /\ phase' = "ask" /\ left' = Allow /\ turns' = turns + 1
  /\ idleTried' = FALSE /\ gaveUp' = FALSE
  /\ UNCHANGED <<open, ctx, rep, stage, wantSum, forced, noRoom, fresh,
                 lateLedger, since, asked, stale, inConv, credit, waiting,
                 typedIn, accepted, badCut, close, reqSince, hadTry,
                 sumClose, sumSince, hadSum, skipped, hardSkipped, wrongSum,
                 wasted, droppedUnsent, midCuts, overTried, lastTry,
                 crashes>>

(* The operator types into a turn: the message waits, and the allowance    *)
(* starts again, as it does for a prompt. (The engine starts it again when *)
(* the message goes with a request; for every request that follows that is *)
(* the same allowance. Under an open goal the allowance is the goal's one  *)
(* and a typed message does not start it again: a smaller `left`, which    *)
(* every action here allows.)                                              *)
Type ==
  /\ phase \in {"ask", "flight", "calls"} /\ accepted < MaxTyped
  /\ waiting' = waiting + 1 /\ accepted' = accepted + 1 /\ left' = Allow
  /\ UNCHANGED <<phase, open, ctx, rep, stage, wantSum, forced, noRoom,
                 fresh, lateLedger, since, asked, idleTried, stale, inConv,
                 credit, typedIn, badCut, close, reqSince, hadTry, sumClose,
                 sumSince, hadSum, skipped, hardSkipped, wrongSum, wasted,
                 droppedUnsent, gaveUp, midCuts, overTried, lastTry,
                 crashes, turns>>

(* Whether a cut is to be tried before the request that waits: at the      *)
(* second mark always, at the first when the gap allows; once for a        *)
(* request; never for a turn with none left.                               *)
Allowed == NoGap \/ since >= Gap
Wanted == left > 0 /\ ~asked /\ (Over \/ (Due /\ Allowed))
(* Whether the try asks for a summary, the allowance aside. *)
SumAllowed == HardSummary \/ Allowed

(* The turn's next request leaves, with what waits. *)
Send ==
  /\ phase = "ask" /\ left > 0
  /\ stage = "none" \/ SendDuringCut
  /\ ~Wanted \/ SkipCut
  /\ phase' = "flight" /\ left' = left - 1 /\ asked' = FALSE /\ fresh' = FALSE
  /\ since' = Min(Gap, since + 1) /\ reqSince' = Min(Gap, reqSince + 1)
  /\ sumSince' = Min(Gap, sumSince + 1)
  /\ typedIn' = typedIn + waiting /\ waiting' = 0
  /\ skipped' = (skipped \/ (~asked /\ ctx >= Limit /\ since >= Gap /\ stage = "none"))
  /\ hardSkipped' = (hardSkipped \/ (~asked /\ ctx >= Hard /\ stage = "none"))
  /\ overTried' = (overTried \/ (ctx >= Limit /\ lastTry = "not"))
  /\ lastTry' = "none"
  /\ UNCHANGED <<open, ctx, rep, stage, wantSum, forced, noRoom, lateLedger,
                 idleTried, stale, inConv, credit, accepted, badCut, close,
                 hadTry, sumClose, hadSum, wrongSum, wasted, droppedUnsent,
                 gaveUp, midCuts, crashes, turns>>

(* No request is left: the turn ends. *)
Spent ==
  /\ phase = "ask" /\ left = 0 /\ stage = "none"
  /\ phase' = "idle" /\ asked' = FALSE
  /\ UNCHANGED <<open, ctx, rep, stage, wantSum, forced, noRoom, fresh,
                 lateLedger, since, left, idleTried, stale, inConv, credit,
                 waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, sumClose, sumSince, hadSum, skipped, hardSkipped,
                 wrongSum, wasted, droppedUnsent, gaveUp, midCuts,
                 overTried, lastTry, crashes, turns>>

(* The response: calls; or the turn's end; or a stop that was refused,     *)
(* whose words are appended, and the turn asks again.                      *)
Respond ==
  /\ phase = "flight"
  /\ ctx' = Min(MaxCtx, ctx + 1) /\ rep' = ctx'
  /\ \/ \E n \in 1..2 : open' = n /\ phase' = "calls"
     \/ open' = 0 /\ phase' = "idle"
     \/ open' = 0 /\ phase' = "ask"
  /\ UNCHANGED <<stage, wantSum, forced, noRoom, fresh, lateLedger, since,
                 left, asked, idleTried, stale, inConv, credit, waiting,
                 typedIn, accepted, badCut, close, reqSince, hadTry,
                 sumClose, sumSince, hadSum, skipped, hardSkipped, wrongSum,
                 wasted, droppedUnsent, gaveUp, midCuts, overTried, lastTry,
                 crashes, turns>>

(* A call's result; it may be a read. The provider has not reported it. *)
Result ==
  /\ phase = "calls" /\ open > 0
  /\ open' = open - 1
  /\ phase' = IF open = 1 THEN "ask" ELSE "calls"
  /\ \E grow \in 0..1 : ctx' = Min(MaxCtx, ctx + grow)
  /\ fresh' = TRUE
  /\ \/ inConv' = TRUE /\ credit' = TRUE
     \/ UNCHANGED <<inConv, credit>>
  /\ UNCHANGED <<rep, stage, wantSum, forced, noRoom, lateLedger, since,
                 left, asked, idleTried, stale, waiting, typedIn, accepted,
                 badCut, close, reqSince, hadTry, sumClose, sumSince,
                 hadSum, skipped, hardSkipped, wrongSum, wasted,
                 droppedUnsent, gaveUp, midCuts, overTried, lastTry,
                 crashes, turns>>

(* A cut is tried inside a turn. What waits is released into the           *)
(* conversation, the cut is weighed, and pre-compact is asked: for a try   *)
(* that only the second mark made, only when no earlier try showed that    *)
(* the rows do not fit. The count of requests starts again when the gap    *)
(* allowed the try, and stays when only the second mark made it.           *)
StartCut ==
  /\ stage = "none" /\ Wanted
  /\ phase = "ask" \/ (CutWhileOpen /\ phase \in {"flight", "calls"})
  /\ Allowed \/ ~noRoom \/ HardBlind
  /\ stage' = "pre" /\ asked' = TRUE /\ forced' = ~Allowed
  /\ wasted' = IF Allowed THEN 0 ELSE wasted
  /\ typedIn' = typedIn + waiting /\ waiting' = 0
  /\ wantSum' = (SumAllowed /\ (IF SummaryLast THEN left >= 1 ELSE left >= 2))
  /\ since' = IF since >= Gap THEN 0 ELSE since
  /\ close' = (close \/ (ctx < Hard /\ hadTry /\ reqSince < Gap))
  /\ reqSince' = IF ctx < Hard THEN 0 ELSE reqSince
  /\ hadTry' = (hadTry \/ ctx < Hard)
  /\ sumClose' = (sumClose \/ (wantSum' /\ hadSum /\ sumSince < Gap))
  /\ sumSince' = IF wantSum' THEN 0 ELSE sumSince
  /\ hadSum' = (hadSum \/ wantSum')
  /\ UNCHANGED <<phase, open, ctx, rep, noRoom, fresh, lateLedger, left,
                 idleTried, stale, inConv, credit, accepted, badCut,
                 skipped, hardSkipped, wrongSum, droppedUnsent, gaveUp,
                 midCuts, overTried, lastTry, crashes, turns>>

(* The weighing says that a cut would make no room, for a try that only    *)
(* the second mark made: nothing is asked of pre-compact, no credit ends,  *)
(* and the request is sent. A row says so.                                 *)
WeighNoRoom ==
  /\ stage = "none" /\ Wanted /\ phase = "ask" /\ ~Allowed
  /\ asked' = TRUE /\ lastTry' = "not"
  /\ UNCHANGED <<phase, open, ctx, rep, stage, wantSum, forced, noRoom,
                 fresh, lateLedger, since, left, idleTried, stale, inConv,
                 credit, waiting, typedIn, accepted, badCut, close,
                 reqSince, hadTry, sumClose, sumSince, hadSum, skipped,
                 hardSkipped, wrongSum, wasted, droppedUnsent, gaveUp,
                 midCuts, overTried, crashes, turns>>

(* A cut is tried at a turn's end, as today, once: its summary is charged  *)
(* to no turn.                                                             *)
StartCutIdle ==
  /\ stage = "none" /\ phase = "idle" /\ Due /\ ~idleTried
  /\ stage' = "pre" /\ wantSum' = TRUE /\ since' = 0 /\ idleTried' = TRUE
  /\ sumSince' = 0 /\ hadSum' = TRUE /\ forced' = FALSE /\ wasted' = 0
  /\ UNCHANGED <<phase, open, ctx, rep, noRoom, fresh, lateLedger, left,
                 asked, stale, inConv, credit, waiting, typedIn, accepted,
                 badCut, close, reqSince, hadTry, sumClose, skipped,
                 hardSkipped, wrongSum, droppedUnsent, gaveUp, midCuts,
                 overTried, lastTry, crashes, turns>>

(* pre-compact passed: the ledger is cut, so no earlier read is credit. *)
PrePass ==
  /\ Up /\ stage = "pre"
  /\ IF ConvFirst THEN lateLedger' = TRUE /\ UNCHANGED credit
     ELSE /\ credit' = (IF KeepCredit THEN credit ELSE FALSE)
          /\ UNCHANGED lateLedger
  /\ stage' = IF wantSum THEN "sum" ELSE "post"
  /\ left' = IF wantSum /\ phase # "idle" THEN left - 1 ELSE left
  /\ UNCHANGED <<phase, open, ctx, rep, wantSum, forced, noRoom, fresh,
                 since, asked, idleTried, stale, inConv, waiting, typedIn,
                 accepted, badCut, close, reqSince, hadTry, sumClose,
                 sumSince, hadSum, skipped, hardSkipped, wrongSum, wasted,
                 droppedUnsent, gaveUp, midCuts, overTried, lastTry,
                 crashes, turns>>

(* pre-compact refused or ran out of time: nothing is cut, and a row says  *)
(* so.                                                                     *)
PreRefuse ==
  /\ Up /\ stage = "pre"
  /\ stage' = "none" /\ lastTry' = "not"
  /\ UNCHANGED <<phase, open, ctx, rep, wantSum, forced, noRoom, fresh,
                 lateLedger, since, left, asked, idleTried, stale, inConv,
                 credit, waiting, typedIn, accepted, badCut, close,
                 reqSince, hadTry, sumClose, sumSince, hadSum, skipped,
                 hardSkipped, wrongSum, wasted, droppedUnsent, gaveUp,
                 midCuts, overTried, crashes, turns>>

(* The summary of this cut came, or did not: the cut goes on either way. *)
Summed ==
  /\ Up /\ stage = "sum"
  /\ stage' = "post"
  /\ UNCHANGED <<phase, open, ctx, rep, wantSum, forced, noRoom, fresh,
                 lateLedger, since, left, asked, idleTried, stale, inConv,
                 credit, waiting, typedIn, accepted, badCut, close,
                 reqSince, hadTry, sumClose, sumSince, hadSum, skipped,
                 hardSkipped, wrongSum, wasted, droppedUnsent, gaveUp,
                 midCuts, overTried, lastTry, crashes, turns>>

(* The summary of a cut that was given up arrives. It names that cut, so   *)
(* it changes nothing. (Mutant NoIdentity: it is taken for the cut in      *)
(* progress.)                                                              *)
LateSummary ==
  /\ Up /\ stale
  /\ stale' = FALSE
  /\ IF NoIdentity /\ stage = "sum"
     THEN stage' = "post" /\ wrongSum' = TRUE
     ELSE UNCHANGED <<stage, wrongSum>>
  /\ UNCHANGED <<phase, open, ctx, rep, wantSum, forced, noRoom, fresh,
                 lateLedger, since, left, asked, idleTried, inConv, credit,
                 waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, sumClose, sumSince, hadSum, skipped, hardSkipped,
                 wasted, droppedUnsent, gaveUp, midCuts, overTried, lastTry,
                 crashes, turns>>

(* post-compact named the rows and they fit: the conversation is cut. The  *)
(* operator's messages stay, word for word.                                *)
Cut ==
  /\ Up /\ stage = "post"
  /\ stage' = "none" /\ ctx' = 0 /\ rep' = 0 /\ inConv' = FALSE
  /\ typedIn' = IF DropTyped THEN 0 ELSE typedIn
  /\ badCut' = (badCut \/ open # 0 \/ phase = "flight")
  /\ midCuts' = IF phase # "idle" THEN midCuts + 1 ELSE midCuts
  /\ lastTry' = "made" /\ noRoom' = FALSE /\ wasted' = 0
  /\ droppedUnsent' = (droppedUnsent \/ (DropUnsent /\ fresh))
  /\ UNCHANGED <<phase, open, wantSum, forced, fresh, lateLedger, since,
                 left, asked, idleTried, stale, credit, waiting, accepted,
                 close, reqSince, hadTry, sumClose, sumSince, hadSum,
                 skipped, hardSkipped, wrongSum, gaveUp, overTried, crashes,
                 turns>>

(* The rows to put back do not fit: nothing is cut, and the weighing knows *)
(* it.                                                                     *)
Tiny ==
  /\ Up /\ stage = "post"
  /\ stage' = "none" /\ lastTry' = "not" /\ noRoom' = TRUE
  /\ wasted' = IF forced THEN Min(2, wasted + 1) ELSE wasted
  /\ UNCHANGED <<phase, open, ctx, rep, wantSum, forced, fresh, lateLedger,
                 since, left, asked, idleTried, stale, inConv, credit,
                 waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, sumClose, sumSince, hadSum, skipped, hardSkipped,
                 wrongSum, droppedUnsent, gaveUp, midCuts, overTried,
                 crashes, turns>>

(* (Mutant ConvFirst) the ledger is cut after the conversation. *)
LateLedger ==
  /\ lateLedger /\ stage = "none"
  /\ credit' = FALSE /\ lateLedger' = FALSE
  /\ UNCHANGED <<phase, open, ctx, rep, stage, wantSum, forced, noRoom,
                 fresh, since, left, asked, idleTried, stale, inConv,
                 waiting, typedIn, accepted, badCut, close, reqSince,
                 hadTry, sumClose, sumSince, hadSum, skipped, hardSkipped,
                 wrongSum, wasted, droppedUnsent, gaveUp, midCuts,
                 overTried, lastTry, crashes, turns>>

(* The operator interrupts: the turn ends, its open calls are closed, and  *)
(* a cut in progress is given up; its summary, if asked for, may still     *)
(* come. What waited is given back to the prompt.                          *)
Interrupt ==
  /\ phase \in {"ask", "flight", "calls"}
  /\ phase' = "idle" /\ open' = 0 /\ stage' = "none" /\ asked' = FALSE
  /\ stale' = (stale \/ stage = "sum")
  /\ gaveUp' = (gaveUp \/ stage # "none")
  /\ accepted' = accepted - waiting /\ waiting' = 0
  /\ lastTry' = "none"
  /\ UNCHANGED <<ctx, rep, wantSum, forced, noRoom, fresh, lateLedger,
                 since, left, idleTried, inConv, credit, typedIn, badCut,
                 close, reqSince, hadTry, sumClose, sumSince, hadSum,
                 skipped, hardSkipped, wrongSum, wasted, droppedUnsent,
                 midCuts, overTried, crashes, turns>>

(* The process dies: what was in memory is gone, the credit with it. *)
Crash ==
  /\ Up /\ crashes < MaxCrashes
  /\ phase' = "down" /\ crashes' = crashes + 1
  /\ open' = 0 /\ stage' = "none" /\ credit' = FALSE /\ lateLedger' = FALSE
  /\ asked' = FALSE /\ idleTried' = FALSE /\ stale' = FALSE /\ gaveUp' = FALSE
  /\ accepted' = accepted - waiting /\ waiting' = 0
  /\ since' = Gap /\ reqSince' = 0 /\ hadTry' = FALSE /\ lastTry' = "none"
  /\ sumSince' = 0 /\ hadSum' = FALSE
  /\ forced' = FALSE /\ noRoom' = FALSE /\ wasted' = 0 /\ fresh' = FALSE
  /\ UNCHANGED <<ctx, rep, wantSum, left, inConv, typedIn, badCut, close,
                 sumClose, skipped, hardSkipped, wrongSum, droppedUnsent,
                 midCuts, overTried, turns>>

Resume ==
  /\ phase = "down" /\ phase' = "idle"
  /\ UNCHANGED <<open, ctx, rep, stage, wantSum, forced, noRoom, fresh,
                 lateLedger, since, left, asked, idleTried, stale, inConv,
                 credit, waiting, typedIn, accepted, badCut, close,
                 reqSince, hadTry, sumClose, sumSince, hadSum, skipped,
                 hardSkipped, wrongSum, wasted, droppedUnsent, gaveUp,
                 midCuts, overTried, lastTry, crashes, turns>>

Next ==
  \/ Prompt \/ Type \/ Send \/ Spent \/ Respond \/ Result \/ StartCut
  \/ WeighNoRoom \/ StartCutIdle \/ PrePass \/ PreRefuse \/ Summed \/ LateSummary \/ Cut \/ Tiny
  \/ LateLedger \/ Interrupt \/ Crash \/ Resume

Spec == Init /\ [][Next]_vars

(* For the liveness check: the host does what it can, and the operator and *)
(* a crash are not obliged to do anything.                                 *)
FairSpec ==
  /\ Spec
  /\ WF_vars(Send) /\ WF_vars(Spent) /\ WF_vars(StartCut \/ WeighNoRoom)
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

(* Under the second mark two tries inside turns are at least Gap requests  *)
(* apart.                                                                  *)
Spaced == ~close

(* Two summaries inside turns are at least Gap requests apart, at either   *)
(* mark.                                                                   *)
SummariesSpaced == ~sumClose

(* A cut that asks for a summary leaves the request it was made for. *)
CutIsFollowed == (phase = "ask" /\ stage # "none") => left >= 1

(* No request leaves when a cut was due and allowed and was not tried: the *)
(* size is what was reported and what was appended since.                  *)
TriedWhenDue == ~skipped

(* No request leaves at the second mark without a cut tried for it. *)
HardTried == ~hardSkipped

(* A cut takes no summary but its own. *)
SummaryIsOwn == ~wrongSum

(* At the second mark the ledger is not cut again and again for a cut that *)
(* cannot be made: of the tries that only that mark made, at most one cuts *)
(* the ledger and makes no cut, until a cut is made or the gap has passed. *)
CreditSpared == wasted <= 1

(* A cut drops nothing that no request has carried yet. *)
UnsentKept == ~droppedUnsent

(* Liveness: a cut in progress ends, and a turn at "ask" moves on. *)
CutEnds == (stage # "none") ~> (stage = "none")
AskEnds == (phase = "ask") ~> (phase # "ask")

(* Probe targets. *)
NoMidCut == midCuts = 0
NeverOverAfterTry == ~overTried
NeverGivenUp == ~(phase = "idle" /\ stage = "none" /\ inConv /\ ~credit /\ ctx >= Limit /\ midCuts = 0 /\ crashes = 0)
NeverTriedAtEnd == ~(gaveUp /\ phase = "idle" /\ stage = "pre")

=============================================================================
