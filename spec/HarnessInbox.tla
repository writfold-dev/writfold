---------------------------- MODULE HarnessInbox ----------------------------
(***************************************************************************)
(* Mail and stop lines to a driven sitting through its inbox file (#1081;  *)
(* RFC docs/rfcs/2026-12-23-sitting-mail.md, `writfold-inbox/1`).          *)
(*                                                                         *)
(* Two senders (1 and 2) and three messages (1 and 3 from sender 1, 2 from *)
(* sender 2) that may each be appended up to twice, plus a stop line,      *)
(* over one session with up to two sittings, a crash at any step and a     *)
(* resume. A session may be driven (`own = TRUE`) or have run at a         *)
(* terminal (`own = FALSE`).                                               *)
(*                                                                         *)
(* Each driven sitting appends `open` when it starts and `close` when it   *)
(* ends, then reads remaining lines up to its own `close` line. Messages   *)
(* between `open` and `close` are taken once by ID, judged at mail-send,   *)
(* queued in FIFO order, and delivered at the next model request           *)
(* (mail-deliver), never mid-call. Mail carries no authority and renews    *)
(* neither grants nor request allowance. A stop ends the sitting without   *)
(* further calls or deliveries. A crash writes no `close`; the resumed     *)
(* sitting accounts for untaken earlier lines as `lapsed` and taken        *)
(* undelivered lines as `bounced`.                                         *)
(*                                                                         *)
(* Mutants (each must fail): DropAtEnd (OneFate), TakeTwice (AtMostOnce),  *)
(* RetakeOnResume (AtMostOnce), MidCall (NeverMidCall), ByArrival          *)
(* (OrderKept), TakeStale (OutsideNeverTaken), RunAfterStop (StopStops),   *)
(* Renew (DataOnly), AnySession (OwnOnly).                                 *)
(* Probes (each must report a violation: the state is reachable):          *)
(* DeliveredInTurn, TwoSendersInterleave, BouncedAtEnd, LapsedAfterCrash.  *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS MaxSittings, MaxCrashes, MaxAllowance, MaxCalls, MaxDupes, MaxStops,
          DropAtEnd, TakeTwice, RetakeOnResume, MidCall, ByArrival,
          TakeStale, RunAfterStop, Renew, AnySession

Msgs == 1..3
SenderOf(m) == IF m = 2 THEN 2 ELSE 1
FinalFates == {"delivered", "refused", "bounced", "lapsed"}

VARIABLES
  own,              \* TRUE: driven session; FALSE: session ran at a terminal
  sitting,          \* 0..MaxSittings
  phase,            \* "Off", "Ready", "Model", "Call", "Stopped", "Ended", "Crashed"
  inbox,            \* Seq of [kind, id, sit]
  cursor,           \* last read index in inbox (0..Len(inbox))
  openIdx,          \* index of sitting 1's open line (0 if none)
  seen,             \* message IDs already journaled (persists across resume)
  box,              \* queued messages waiting for mail-deliver
  appends,          \* [Msgs -> 0..2] append count per message
  dupes,            \* duplicate appends so far
  stops,            \* stop lines appended so far
  fate,             \* [Msgs -> "none"|"pending"|"queued"|FinalFates]
  fateWrites,       \* [Msgs -> 0..2] how often a final fate was journaled
  deliveries,       \* [Msgs -> 0..2] how often delivered to the model
  got,              \* sequence of delivered messages
  firstPos,         \* [Msgs -> Nat] inbox index of first append (0 if unsent)
  sentInSitting,    \* [Msgs -> 0..MaxSittings] sitting running at first append
  beforeClose,      \* SUBSET Msgs: messages appended before a sitting's close
  outsideIdx,       \* SUBSET Nat: inbox indices appended while no sitting ran
  takenIdx,         \* SUBSET Nat: inbox indices taken by any sitting
  midcall,          \* SUBSET Msgs: ghost, delivered while in a call
  stopTaken,        \* BOOLEAN: stop line taken in current sitting
  postStopWork,     \* BOOLEAN: ghost, call or delivery after stopTaken
  allowance,        \* remaining request allowance in current sitting
  grants,           \* "base" (data only: never changes)
  renewed,          \* BOOLEAN: ghost, mail renewed allowance
  crashes, calls,
  deliveredInTurn,  \* ghost probe: message sent during a turn delivered in it
  bouncedAtEnd,     \* ghost probe: message bounced at sitting end
  lapsedAfterCrash  \* ghost probe: message marked lapsed after a crash

vars == <<own, sitting, phase, inbox, cursor, openIdx, seen, box, appends,
          dupes, stops, fate, fateWrites, deliveries, got, firstPos,
          sentInSitting, beforeClose, outsideIdx, takenIdx, midcall,
          stopTaken, postStopWork, allowance, grants, renewed, crashes, calls,
          deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

Range(s) == {s[i] : i \in 1..Len(s)}
LineMsg(m) == [kind |-> "msg", id |-> m, sit |-> 0]
LineStop == [kind |-> "stop", id |-> 0, sit |-> 0]
LineOpen(n) == [kind |-> "open", id |-> 0, sit |-> n]
LineClose(n) == [kind |-> "close", id |-> 0, sit |-> n]

TypeOK ==
  /\ own \in BOOLEAN
  /\ sitting \in 0..MaxSittings
  /\ phase \in {"Off", "Ready", "Model", "Call", "Stopped", "Ended", "Crashed"}
  /\ cursor \in 0..Len(inbox)
  /\ seen \subseteq Msgs
  /\ box \in Seq(Msgs)
  /\ appends \in [Msgs -> 0..2]
  /\ fate \in [Msgs -> {"none", "pending", "queued"} \cup FinalFates]
  /\ fateWrites \in [Msgs -> 0..3]
  /\ deliveries \in [Msgs -> 0..2]
  /\ allowance \in 0..MaxAllowance
  /\ grants = "base"

Init ==
  /\ own \in BOOLEAN
  /\ sitting = 0
  /\ phase = "Off"
  /\ inbox = <<>>
  /\ cursor = 0
  /\ openIdx = 0
  /\ seen = {}
  /\ box = <<>>
  /\ appends = [m \in Msgs |-> 0]
  /\ dupes = 0 /\ stops = 0
  /\ fate = [m \in Msgs |-> "none"]
  /\ fateWrites = [m \in Msgs |-> 0]
  /\ deliveries = [m \in Msgs |-> 0]
  /\ got = <<>>
  /\ firstPos = [m \in Msgs |-> 0]
  /\ sentInSitting = [m \in Msgs |-> 0]
  /\ beforeClose = {}
  /\ outsideIdx = {}
  /\ takenIdx = {}
  /\ midcall = {}
  /\ stopTaken = FALSE
  /\ postStopWork = FALSE
  /\ allowance = MaxAllowance
  /\ grants = "base"
  /\ renewed = FALSE
  /\ crashes = 0 /\ calls = 0
  /\ deliveredInTurn = FALSE
  /\ bouncedAtEnd = FALSE
  /\ lapsedAfterCrash = FALSE

(* A sitting starts cleanly (first sitting, or a new sitting after a clean end). *)
OpenSitting ==
  /\ phase \in {"Off", "Ended"} /\ sitting < MaxSittings
  /\ LET n == sitting + 1
         nextInbox == Append(inbox, LineOpen(n)) IN
     /\ sitting' = n
     /\ phase' = "Ready"
     /\ inbox' = nextInbox
     /\ openIdx' = IF openIdx = 0 THEN Len(nextInbox) ELSE openIdx
     /\ cursor' = IF TakeStale THEN 0
                  ELSE IF RetakeOnResume /\ n > 1 /\ openIdx > 0 THEN openIdx
                  ELSE Len(nextInbox)
     /\ seen' = IF RetakeOnResume /\ n > 1 THEN {} ELSE seen
     /\ box' = <<>>
     /\ stopTaken' = FALSE
     /\ allowance' = MaxAllowance
     /\ calls' = 0
  /\ UNCHANGED <<own, appends, dupes, stops, fate, fateWrites, deliveries, got,
                 firstPos, sentInSitting, beforeClose, outsideIdx, takenIdx,
                 midcall, postStopWork, grants, renewed, crashes,
                 deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

(* A sender appends a message line to the inbox file. Sender 1 appends 1   *)
(* before 3 (so its two messages have a fixed append order); sender 2 may  *)
(* append 2 at any time. Any message sent to a running sitting may be      *)
(* appended a second time with the same ID.                                *)
AppendMsg(m) ==
  LET isDup == appends[m] = 1
      running == phase \in {"Ready", "Model", "Call"}
      idx == Len(inbox) + 1 IN
  /\ IF ~isDup
       THEN /\ appends[m] = 0
            /\ (m = 3 => appends[1] >= 1)
            /\ UNCHANGED dupes
       ELSE /\ running /\ own /\ fate[m] \notin {"lapsed"} /\ dupes < MaxDupes
            /\ dupes' = dupes + 1
  /\ appends' = [appends EXCEPT ![m] = @ + 1]
  /\ inbox' = Append(inbox, LineMsg(m))
  /\ IF ~isDup THEN firstPos' = [firstPos EXCEPT ![m] = idx] ELSE UNCHANGED firstPos
  /\ IF ~isDup /\ running /\ own
       THEN sentInSitting' = [sentInSitting EXCEPT ![m] = sitting]
       ELSE UNCHANGED sentInSitting
  /\ IF phase \in {"Off", "Ended"}
       THEN outsideIdx' = outsideIdx \cup {idx}
       ELSE UNCHANGED outsideIdx
  /\ IF ~isDup
       THEN IF running /\ own
              THEN /\ fate' = [fate EXCEPT ![m] = "pending"]
                   /\ UNCHANGED fateWrites
              ELSE /\ fate' = [fate EXCEPT ![m] = "lapsed"]
                   /\ fateWrites' = [fateWrites EXCEPT ![m] = @ + 1]
       ELSE UNCHANGED <<fate, fateWrites>>
  /\ UNCHANGED <<own, sitting, phase, cursor, openIdx, seen, box, stops,
                 deliveries, got, beforeClose, takenIdx, midcall, stopTaken,
                 postStopWork, allowance, grants, renewed, crashes, calls,
                 deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

(* Caller appends a stop line while a sitting runs. *)
AppendStop ==
  /\ phase \in {"Ready", "Model", "Call"} /\ stops < MaxStops
  /\ stops' = stops + 1
  /\ inbox' = Append(inbox, LineStop)
  /\ UNCHANGED <<own, sitting, phase, cursor, openIdx, seen, box, appends,
                 dupes, fate, fateWrites, deliveries, got, firstPos,
                 sentInSitting, beforeClose, outsideIdx, takenIdx, midcall,
                 stopTaken, postStopWork, allowance, grants, renewed, crashes,
                 calls, deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

(* The running sitting reads the next line from the inbox file.            *)
(* `ok` is whether mail-send admits a taken message (TRUE) or refuses it.  *)
Take(ok) ==
  /\ phase \in {"Ready", "Model", "Call"}
  /\ cursor < Len(inbox)
  /\ LET idx == cursor + 1
         ln == inbox[idx] IN
     /\ cursor' = idx
     /\ IF (~own /\ ~AnySession) \/ ln.kind \in {"open", "close"}
          THEN UNCHANGED <<phase, seen, box, fate, fateWrites, takenIdx,
                           stopTaken, bouncedAtEnd>>
        ELSE IF ln.kind = "stop"
          THEN /\ takenIdx' = takenIdx \cup {idx}
               /\ stopTaken' = TRUE
               /\ IF RunAfterStop
                    THEN UNCHANGED <<phase, box, fate, fateWrites, bouncedAtEnd>>
                    ELSE LET waiting == Range(box) IN
                         /\ phase' = "Stopped"
                         /\ box' = <<>>
                         /\ fate' = [m \in Msgs |->
                              IF m \in waiting THEN "bounced" ELSE fate[m]]
                         /\ fateWrites' = [m \in Msgs |->
                              IF m \in waiting THEN fateWrites[m] + 1 ELSE fateWrites[m]]
                         /\ bouncedAtEnd' = (bouncedAtEnd \/ waiting # {})
               /\ UNCHANGED seen
        ELSE \* ln.kind = "msg"
          LET m == ln.id IN
          IF m \in seen /\ ~TakeTwice
            THEN UNCHANGED <<phase, seen, box, fate, fateWrites, takenIdx,
                             stopTaken, bouncedAtEnd>>
            ELSE /\ takenIdx' = takenIdx \cup {idx}
                 /\ seen' = seen \cup {m}
                 /\ IF ok
                      THEN /\ box' = Append(box, m)
                           /\ fate' = IF idx \in outsideIdx \/ ~own \/ m \in seen
                                        THEN fate
                                        ELSE [fate EXCEPT ![m] = "queued"]
                           /\ UNCHANGED fateWrites
                      ELSE /\ box' = box
                           /\ IF idx \in outsideIdx \/ ~own \/ m \in seen
                                THEN UNCHANGED <<fate, fateWrites>>
                                ELSE /\ fate' = [fate EXCEPT ![m] = "refused"]
                                     /\ fateWrites' = [fateWrites EXCEPT ![m] = @ + 1]
                 /\ UNCHANGED <<phase, stopTaken, bouncedAtEnd>>
  /\ UNCHANGED <<own, sitting, inbox, openIdx, appends, dupes, stops,
                 deliveries, got, firstPos, sentInSitting, beforeClose,
                 outsideIdx, midcall, postStopWork, allowance, grants, renewed,
                 crashes, calls, deliveredInTurn, lapsedAfterCrash>>

(* Deliver one waiting message from `box` while assembling the next        *)
(* model request (`phase = "Ready"`). `ok` is mail-deliver's verdict.      *)
Deliver(ok) ==
  /\ phase = "Ready" /\ box # <<>>
  /\ LET pick == IF ByArrival THEN Len(box) ELSE 1
         m == box[pick]
         rest == IF ByArrival THEN SubSeq(box, 1, Len(box) - 1) ELSE Tail(box) IN
     /\ box' = rest
     /\ postStopWork' = (postStopWork \/ stopTaken)
     /\ IF ok
          THEN /\ deliveries' = [deliveries EXCEPT ![m] = @ + 1]
               /\ got' = Append(got, m)
               /\ IF fate[m] = "queued"
                    THEN /\ fate' = [fate EXCEPT ![m] = "delivered"]
                         /\ fateWrites' = [fateWrites EXCEPT ![m] = @ + 1]
                    ELSE UNCHANGED <<fate, fateWrites>>
               /\ deliveredInTurn' = (deliveredInTurn \/ sentInSitting[m] = sitting)
               /\ IF Renew /\ allowance < MaxAllowance
                    THEN /\ allowance' = MaxAllowance
                         /\ renewed' = TRUE
                    ELSE UNCHANGED <<allowance, renewed>>
          ELSE /\ IF fate[m] = "queued"
                    THEN /\ fate' = [fate EXCEPT ![m] = "refused"]
                         /\ fateWrites' = [fateWrites EXCEPT ![m] = @ + 1]
                    ELSE UNCHANGED <<fate, fateWrites>>
               /\ UNCHANGED <<deliveries, got, deliveredInTurn, allowance, renewed>>
  /\ UNCHANGED <<own, sitting, phase, inbox, cursor, openIdx, seen, appends,
                 dupes, stops, firstPos, sentInSitting, beforeClose,
                 outsideIdx, takenIdx, midcall, stopTaken, grants, crashes,
                 calls, bouncedAtEnd, lapsedAfterCrash>>

(* Mutant MidCall: deliver waiting mail while a tool call is in progress. *)
DeliverMidCall ==
  /\ MidCall /\ phase = "Call" /\ box # <<>>
  /\ LET m == Head(box) IN
     /\ box' = Tail(box)
     /\ deliveries' = [deliveries EXCEPT ![m] = @ + 1]
     /\ got' = Append(got, m)
     /\ midcall' = midcall \cup {m}
     /\ IF fate[m] = "queued"
          THEN /\ fate' = [fate EXCEPT ![m] = "delivered"]
               /\ fateWrites' = [fateWrites EXCEPT ![m] = @ + 1]
          ELSE UNCHANGED <<fate, fateWrites>>
  /\ UNCHANGED <<own, sitting, phase, inbox, cursor, openIdx, seen, appends,
                 dupes, stops, firstPos, sentInSitting, beforeClose,
                 outsideIdx, takenIdx, stopTaken, postStopWork, allowance,
                 grants, renewed, crashes, calls, deliveredInTurn,
                 bouncedAtEnd, lapsedAfterCrash>>

(* Send the assembled model request, spending one unit of allowance. *)
Request ==
  /\ phase = "Ready" /\ box = <<>> /\ allowance > 0
  /\ phase' = "Model"
  /\ allowance' = allowance - 1
  /\ UNCHANGED <<own, sitting, inbox, cursor, openIdx, seen, box, appends,
                 dupes, stops, fate, fateWrites, deliveries, got, firstPos,
                 sentInSitting, beforeClose, outsideIdx, takenIdx, midcall,
                 stopTaken, postStopWork, grants, renewed, crashes, calls,
                 deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

(* Model dispatches a tool call. *)
Call ==
  /\ phase = "Model" /\ calls < MaxCalls
  /\ phase' = "Call"
  /\ calls' = calls + 1
  /\ postStopWork' = (postStopWork \/ stopTaken)
  /\ UNCHANGED <<own, sitting, inbox, cursor, openIdx, seen, box, appends,
                 dupes, stops, fate, fateWrites, deliveries, got, firstPos,
                 sentInSitting, beforeClose, outsideIdx, takenIdx, midcall,
                 stopTaken, allowance, grants, renewed, crashes,
                 deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

(* Tool call finishes and returns to Ready for the next model request. *)
CallReturns ==
  /\ phase = "Call"
  /\ phase' = "Ready"
  /\ UNCHANGED <<own, sitting, inbox, cursor, openIdx, seen, box, appends,
                 dupes, stops, fate, fateWrites, deliveries, got, firstPos,
                 sentInSitting, beforeClose, outsideIdx, takenIdx, midcall,
                 stopTaken, postStopWork, allowance, grants, renewed, crashes,
                 calls, deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

(* Helper: unread pending message IDs before the close line. *)
UnreadPending ==
  {inbox[i].id : i \in {j \in (cursor + 1)..Len(inbox) :
                          inbox[j].kind = "msg" /\ inbox[j].id \notin seen
                          /\ fate[inbox[j].id] = "pending"}}

(* The sitting ends cleanly (from Model or Stopped): appends `close`,      *)
(* bounces queued mail, and (unless DropAtEnd) drains unread lines up to   *)
(* `close` as bounced.                                                     *)
EndSitting ==
  /\ phase \in {"Model", "Stopped"}
  /\ LET nextInbox == Append(inbox, LineClose(sitting))
         waiting == Range(box)
         unread == IF DropAtEnd THEN {} ELSE UnreadPending
         toBounce == waiting \cup unread
         allBefore == {inbox[i].id : i \in {j \in 1..Len(inbox) : inbox[j].kind = "msg"}} IN
     /\ phase' = "Ended"
     /\ inbox' = nextInbox
     /\ cursor' = IF DropAtEnd THEN cursor ELSE Len(nextInbox)
     /\ box' = <<>>
     /\ seen' = seen \cup unread
     /\ beforeClose' = beforeClose \cup allBefore
     /\ fate' = [m \in Msgs |-> IF m \in toBounce THEN "bounced" ELSE fate[m]]
     /\ fateWrites' = [m \in Msgs |->
          IF m \in toBounce THEN fateWrites[m] + 1 ELSE fateWrites[m]]
     /\ bouncedAtEnd' = (bouncedAtEnd \/ toBounce # {})
  /\ UNCHANGED <<own, sitting, openIdx, appends, dupes, stops, deliveries, got,
                 firstPos, sentInSitting, outsideIdx, takenIdx, midcall,
                 stopTaken, postStopWork, allowance, grants, renewed, crashes,
                 calls, deliveredInTurn, lapsedAfterCrash>>

(* The sitting crashes at any active step (writes no `close` line). *)
Crash ==
  /\ phase \in {"Ready", "Model", "Call", "Stopped"} /\ crashes < MaxCrashes
  /\ phase' = "Crashed"
  /\ crashes' = crashes + 1
  /\ UNCHANGED <<own, sitting, inbox, cursor, openIdx, seen, box, appends,
                 dupes, stops, fate, fateWrites, deliveries, got, firstPos,
                 sentInSitting, beforeClose, outsideIdx, takenIdx, midcall,
                 stopTaken, postStopWork, allowance, grants, renewed, calls,
                 deliveredInTurn, bouncedAtEnd, lapsedAfterCrash>>

(* A new sitting resumes after a crash: accounts for taken-but-undelivered *)
(* messages as `bounced` and untaken earlier lines as `lapsed`, then       *)
(* appends its own `open` line.                                            *)
Resume ==
  /\ phase = "Crashed" /\ sitting < MaxSittings
  /\ LET n == sitting + 1
         nextInbox == Append(inbox, LineOpen(n))
         queuedSet == {m \in Msgs : fate[m] = "queued"}
         pendingSet == {m \in Msgs : fate[m] = "pending"} IN
     /\ sitting' = n
     /\ phase' = "Ready"
     /\ inbox' = nextInbox
     /\ cursor' = IF RetakeOnResume /\ openIdx > 0 THEN openIdx ELSE Len(nextInbox)
     /\ seen' = IF RetakeOnResume THEN {} ELSE seen \cup pendingSet
     /\ box' = <<>>
     /\ stopTaken' = FALSE
     /\ allowance' = MaxAllowance
     /\ calls' = 0
     /\ fate' = [m \in Msgs |->
          IF m \in queuedSet THEN "bounced"
          ELSE IF m \in pendingSet THEN "lapsed"
          ELSE fate[m]]
     /\ fateWrites' = [m \in Msgs |->
          IF m \in queuedSet \/ m \in pendingSet THEN fateWrites[m] + 1 ELSE fateWrites[m]]
     /\ lapsedAfterCrash' = (lapsedAfterCrash \/ pendingSet # {})
  /\ UNCHANGED <<own, openIdx, appends, dupes, stops, deliveries, got,
                 firstPos, sentInSitting, beforeClose, outsideIdx, takenIdx,
                 midcall, postStopWork, grants, renewed, crashes,
                 deliveredInTurn, bouncedAtEnd>>

Next ==
  \/ OpenSitting
  \/ \E m \in Msgs : AppendMsg(m)
  \/ AppendStop
  \/ \E ok \in BOOLEAN : Take(ok)
  \/ \E ok \in BOOLEAN : Deliver(ok)
  \/ DeliverMidCall
  \/ Request
  \/ Call
  \/ CallReturns
  \/ EndSitting
  \/ Crash
  \/ Resume

Spec == Init /\ [][Next]_vars

(* ------------------------------ Invariants ------------------------------ *)

\* Every appended message has at most one final fate, and once a sitting
\* closes cleanly, every message appended before its close has a final fate.
OneFate ==
  /\ \A m \in Msgs : fateWrites[m] <= 1
  /\ (phase = "Ended") => \A m \in beforeClose : fate[m] \in FinalFates

\* A message is given to the model at most once, appended twice or not, crash or not.
AtMostOnce == \A m \in Msgs : deliveries[m] <= 1

\* Delivered only when a request is assembled, never while a call runs.
NeverMidCall == midcall = {}

\* One sender's messages are delivered in the order they were appended.
OrderKept ==
  \A i, j \in 1..Len(got) :
    (i < j /\ SenderOf(got[i]) = SenderOf(got[j])) =>
      firstPos[got[i]] < firstPos[got[j]]

\* A line appended with no sitting running is never taken.
OutsideNeverTaken == takenIdx \cap outsideIdx = {}

\* After a stop is taken no call is dispatched and no mail is delivered.
StopStops == ~postStopWork

\* No line changes grants or renews the request allowance.
DataOnly == ~renewed /\ grants = "base" /\ allowance <= MaxAllowance

\* A session that ran at a terminal takes nothing from its inbox.
OwnOnly == (~own) => (takenIdx = {})

(* ------------------------------ Probes ---------------------------------- *)

\* Probe 1: a message sent during a turn reaches that same turn.
NoDeliveredInTurn == ~deliveredInTurn

\* Probe 2: two senders interleave (1, 2, 3 delivered with sender 2 between sender 1's two).
NoTwoSendersInterleave ==
  ~(Len(got) = 3 /\ got[1] = 1 /\ got[2] = 2 /\ got[3] = 3)

\* Probe 3: a message bounces at the end of a turn.
NoBouncedAtEnd == ~bouncedAtEnd

\* Probe 4: a sender reads `lapsed` after a crash.
NoLapsedAfterCrash == ~lapsedAfterCrash
================================================================================
