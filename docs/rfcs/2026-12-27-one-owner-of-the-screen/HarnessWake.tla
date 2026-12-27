---------------------------- MODULE HarnessWake ----------------------------
(* The loop of the terminal interface and what wakes it. A draft beside the
   RFC "One owner of the screen"; it checks alone and is in no gate.

   One queue takes everything that can change the screen: a key, a batch of
   the engine's views, a worker's answer, the writer's word that a frame is
   on the terminal. The owner of the state takes what is queued, steps,
   hands a frame to the writer and sleeps on the queue until something is
   queued or its nearest deadline comes.

   The rule, as invariants:
     NoEventWaitsForATimer  nothing is queued while the owner sleeps unwoken
     DeadlineKept           the owner never sleeps past a deadline of its own
     OwnerNeverBlocks       an owner that is not asleep can always step: it
                            waits on the queue alone, never on the terminal
     InOrder                the writer never goes back to an older frame
     FramesHaveCauses       a frame is made for something that came or was
                            due, never for the word that a frame is written
     HeardIsWritten         the owner counts a frame as on the terminal only
                            after the writer wrote it

   The mistakes (Mutant) each break the invariant they are named for in
   their .cfg ("ReportRedraws" makes a frame for the writer's word, and so
   never rests). "safety" is not a mistake: it is the first version with a
   long timeout kept, and BoundedWait says what that buys.                 *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Sources,      \* who can queue: the reader, the engine, each worker
          Wakes,        \* the sources whose send wakes the loop
          MaxTime,      \* how far the clock runs
          MaxSent,      \* how many items are sent in all
          Safety,       \* a timeout kept in every sleep; 0 for none
          Mutant        \* "none", or the mistake that is planted

VARIABLES queue,        \* what was sent and not yet taken, with its time
          wake,         \* the queue's word to a sleeper; it stays until taken
          pc,           \* the owner: "take", "hand", "rest", "going", "asleep"
          now,
          timer,        \* when the sleep ends by itself; 0 for never
          deadlines,    \* the times the owner's own state asks to be woken at
          sent,
          dirty,        \* the state changed since the last frame was handed
          handed,       \* the newest frame the owner gave the writer
          slot,         \* the writer's one place: the newest frame, or 0
          written,      \* the newest frame on the terminal
          heard,        \* the newest frame the owner knows to be there
          causes,       \* how often something came or was due
          stalled       \* the terminal takes no bytes

vars == <<queue, wake, pc, now, timer, deadlines, sent, dirty, handed, slot, written, heard,
          causes, stalled>>

Min(S) == CHOOSE x \in S : \A y \in S : x <= y

Init == /\ queue = <<>> /\ wake = FALSE /\ pc = "take" /\ now = 0 /\ timer = 0
        /\ deadlines = {} /\ sent = 0 /\ dirty = FALSE
        /\ handed = 0 /\ slot = 0 /\ written = 0 /\ heard = 0 /\ causes = 0
        /\ stalled = FALSE

(* A source queues an item. The queue's lock makes the item and the word to
   the sleeper one step. A source outside Wakes says nothing. The mistake
   "LostWake" has a word that is heard only by one who already sleeps.     *)
Send(s) ==
    /\ sent < MaxSent
    /\ queue' = Append(queue, <<s, now, 0>>)
    /\ sent' = sent + 1
    /\ wake' = IF s \in Wakes /\ (Mutant # "LostWake" \/ pc = "asleep") THEN TRUE ELSE wake
    /\ UNCHANGED <<pc, now, timer, deadlines, dirty, handed, slot, written, heard, causes, stalled>>

(* The owner takes all that is queued and steps. What it took, or a
   deadline that was due, may give it a deadline of its own (a frame held
   back, a box's quiet second, the turn's next second: one follows
   another); deadlines that have passed are served by this step.           *)
Came == \E i \in 1..Len(queue) : queue[i][1] # "writer"
Told == {queue[i][3] : i \in 1..Len(queue)}
Max(S) == CHOOSE x \in S : \A y \in S : y <= x
Caused == Came \/ \E d \in deadlines : d <= now

Take ==
    /\ pc = "take"
    /\ queue' = <<>>
    /\ wake' = FALSE
    /\ dirty' = (dirty \/ Caused \/ (Mutant = "ReportRedraws" /\ queue # <<>>))
    /\ causes' = IF Caused THEN causes + 1 ELSE causes
    /\ heard' = Max(Told \cup {heard})
    /\ \E more \in {{}, {now + 1}, {now + 2}} :
         deadlines' = {d \in deadlines : d > now} \cup
                      (IF Caused THEN {d \in more : d <= MaxTime} ELSE {})
    /\ pc' = "hand"
    /\ UNCHANGED <<now, timer, sent, handed, slot, written, stalled>>

(* It hands the frame to the writer's one place and goes on: the newest
   frame replaces one the writer has not taken. The mistake "OwnerWrites"
   writes to the terminal itself, and so waits for it.                     *)
Hand ==
    /\ pc = "hand"
    /\ Mutant = "OwnerWrites" => ~stalled
    /\ IF dirty
         THEN /\ handed' = handed + 1
              /\ IF Mutant = "OwnerWrites"
                   THEN written' = handed + 1 /\ slot' = slot
                   ELSE slot' = handed + 1 /\ written' = written
         ELSE UNCHANGED <<handed, slot, written>>
    /\ dirty' = FALSE
    /\ causes' = IF dirty /\ causes > handed THEN handed + 1 ELSE causes
    /\ pc' = "rest"
    /\ UNCHANGED <<queue, wake, now, timer, deadlines, sent, heard, stalled>>

Nearest == IF deadlines = {} THEN 0 ELSE Min(deadlines)
Kept == IF Safety = 0 THEN Nearest
        ELSE IF Nearest = 0 THEN now + Safety ELSE Min({Nearest, now + Safety})

(* Looking and going to sleep are one step under the queue's lock: with
   something queued, a word waiting or a deadline due, it does not sleep.
   The mistake "LostWake" looks first and sleeps later; "NoTimer" sleeps
   with no timer whatever its deadlines.                                   *)
Rest ==
    /\ pc = "rest"
    /\ IF queue # <<>> \/ wake \/ (\E d \in deadlines : d <= now)
         THEN pc' = "take" /\ timer' = timer
         ELSE IF Mutant = "LostWake"
                THEN pc' = "going" /\ timer' = timer
                ELSE /\ pc' = "asleep"
                     /\ timer' = IF Mutant = "NoTimer" THEN 0 ELSE Kept
    /\ UNCHANGED <<queue, wake, now, deadlines, sent, dirty, handed, slot, written, heard, causes, stalled>>

Going ==
    /\ pc = "going"
    /\ pc' = "asleep"
    /\ timer' = Kept
    /\ UNCHANGED <<queue, wake, now, deadlines, sent, dirty, handed, slot, written, heard, causes, stalled>>

Woken ==
    /\ pc = "asleep"
    /\ wake \/ (timer # 0 /\ now >= timer)
    /\ pc' = "take"
    /\ timer' = 0
    /\ UNCHANGED <<queue, wake, now, deadlines, sent, dirty, handed, slot, written, heard, causes, stalled>>

(* Time passes, but not past a sleeper that is due: a word or a timer wakes
   it in the same moment.                                                  *)
Pass ==
    /\ now < MaxTime
    /\ ~(pc = "asleep" /\ (wake \/ (timer # 0 /\ now >= timer)))
    /\ now' = now + 1
    /\ UNCHANGED <<queue, wake, pc, timer, deadlines, sent, dirty, handed, slot, written, heard, causes, stalled>>

(* The writer takes the newest frame when the terminal takes bytes, and
   says so through the queue, as any source does: a key is judged against
   the frame that was on the terminal when it was pressed.                 *)
Write ==
    /\ slot # 0 /\ ~stalled
    /\ written' = slot
    /\ slot' = 0
    /\ queue' = Append(queue, <<"writer", now, slot>>)
    /\ wake' = IF Mutant # "LostWake" \/ pc = "asleep" THEN TRUE ELSE wake
    /\ UNCHANGED <<pc, now, timer, deadlines, sent, dirty, handed, heard, causes, stalled>>

Stall == /\ stalled' = ~stalled
         /\ UNCHANGED <<queue, wake, pc, now, timer, deadlines, sent, dirty, handed, slot, written, heard, causes>>

Owner == Take \/ Hand \/ Rest \/ Going \/ Woken
Next == (\E s \in Sources : Send(s)) \/ Owner \/ Pass \/ Write \/ Stall

Spec == Init /\ [][Next]_vars

----------------------------------------------------------------------------
TypeOK == /\ pc \in {"take", "hand", "rest", "going", "asleep"}
          /\ wake \in BOOLEAN /\ dirty \in BOOLEAN /\ stalled \in BOOLEAN
          /\ now \in 0..MaxTime /\ sent \in 0..MaxSent

(* Nothing waits in the queue for a timer to end the sleep.                *)
NoEventWaitsForATimer == pc = "asleep" /\ queue # <<>> => wake

(* A sleep ends by itself no later than the nearest deadline.              *)
DeadlineKept ==
    pc = "asleep" /\ deadlines # {} => timer # 0 /\ timer <= Min(deadlines)

(* With the timer kept, the sleeper is never past it.                      *)
NotPast == pc = "asleep" /\ timer # 0 => now <= timer

(* An owner that is not asleep can step, whatever the terminal does.       *)
OwnerNeverBlocks == pc # "asleep" => ENABLED Owner

(* The writer goes forward only, and never writes what was not handed.     *)
InOrder == written <= handed /\ (slot # 0 => slot > written /\ slot <= handed)

(* A frame has a cause of its own, something that came or was due since
   the frame before it (a frame that is handed uses up what came before
   it): the word that a frame is written makes no frame. So a session at
   rest writes nothing.                                                    *)
FramesHaveCauses == handed <= causes

(* The owner knows of a frame only what the writer told it.                *)
HeardIsWritten == heard <= written

(* What a timeout kept in every sleep buys when a source has no wake: its
   item waits no longer than the timeout. A bound, not the rule.           *)
Oldest == queue[1][2]
BoundedWait == pc = "asleep" /\ queue # <<>> /\ Safety # 0 => now - Oldest <= Safety

(* Probes: states that must be reachable, each named in a .cfg that expects
   the "invariant" to be violated.                                         *)
NeverSleepsWithATimer == ~(pc = "asleep" /\ timer # 0)
NeverSleepsWithNoTimer == ~(pc = "asleep" /\ timer = 0 /\ now > 0)
NeverSkipsAFrame == ~(written # 0 /\ handed > written + 1)
NeverStepsWhileStalled == ~(stalled /\ pc = "hand" /\ handed > 0)
NeverHearsOfAFrame == heard = 0
=============================================================================
