---------------------------- MODULE HarnessStamp ----------------------------
(* The reader of keys and the stamp it gives a key. A draft beside the RFC
   "One owner of the screen"; it checks alone and is in no gate.

   A key is judged against the frame that was on the terminal when it
   came. When it came is not known. What the reader can know is a time at
   which it looked and nothing lay ready: the key came after that. This is
   the key's stamp. A reader that waits for a key has no such time but the
   one before the wait, however long ago that was: it cannot tell how long
   a key lay unread.

   So the reader waits with no timer while no question stands, is woken
   when one comes and at the frame that gives it the keyboard, and looks
   again in short turns while one stands. The stamp is always the last
   look that found nothing, so a key returned by a wait that had no timer
   counts as old. A wake may be lost: then the question is not answered
   by that key, which is the safe side.

   The rule, as invariants:
     StampSound       a stamp is never later than the key's coming
     AnsweredWasSeen  a key that answers came after the frame that gave
                      the question the keyboard
     RestHasNoTimer   with no question standing the reader's wait has no
                      timer: a session at rest does not wake

   The mistakes (Mutant) each break the invariant they are named for in
   their .cfg.                                                             *)
EXTENDS Naturals, Sequences

CONSTANTS MaxTime,      \* how far the clock runs
          MaxKeys,      \* how many keys come in all
          Period,       \* how long a short turn is
          Mutant        \* "none", or the mistake that is planted

VARIABLES now,
          tty,          \* the keys that came and are not read: when each came
          came,         \* how many keys came
          pc,           \* the reader: "look", "looked", "timed", "blocked"
          fromWait,     \* it comes from a wait
          timer,        \* when a short turn ends
          lastEmpty,    \* the last look that found nothing
          lastRead,     \* when the last key was read (one mistake uses it)
          stands,       \* a question stands
          given,        \* a frame says that it has the keyboard
          gaveAt,       \* when that frame was written
          wake,         \* the owner's wake for the reader, not yet heard
          restTimed,    \* a short turn was begun with no question standing
          read          \* the keys read: <<stamp, came, answered, frame, could>>

vars == <<now, tty, came, pc, fromWait, timer, lastEmpty, lastRead, stands, given, gaveAt,
          wake, restTimed, read>>

Init == /\ now = 0 /\ tty = <<>> /\ came = 0 /\ pc = "look" /\ fromWait = FALSE /\ timer = 0
        /\ lastEmpty = 0 /\ lastRead = 0 /\ stands = FALSE /\ given = FALSE /\ gaveAt = 0
        /\ wake = FALSE /\ restTimed = FALSE /\ read = {}

(* A key comes. Time passes, also between a key's coming and its reading:
   the reader is a thread like any other.                                  *)
Arrive == /\ came < MaxKeys
          /\ tty' = Append(tty, now) /\ came' = came + 1
          /\ UNCHANGED <<now, pc, fromWait, timer, lastEmpty, lastRead, stands, given, gaveAt,
                         wake, restTimed, read>>

Pass == /\ now < MaxTime
        /\ now' = now + 1
        /\ UNCHANGED <<tty, came, pc, fromWait, timer, lastEmpty, lastRead, stands, given,
                       gaveAt, wake, restTimed, read>>

(* A question comes, and the owner wakes the reader. A frame says that the
   question has the keyboard, and the owner wakes the reader again. Either
   wake may be lost. The question goes.                                    *)
Comes == /\ ~stands /\ stands' = TRUE
         /\ wake' \in {TRUE, wake}
         /\ UNCHANGED <<now, tty, came, pc, fromWait, timer, lastEmpty, lastRead, given, gaveAt,
                        restTimed, read>>
Gives == /\ stands /\ ~given /\ given' = TRUE /\ gaveAt' = now
         /\ wake' \in {TRUE, wake}
         /\ UNCHANGED <<now, tty, came, pc, fromWait, timer, lastEmpty, lastRead, stands,
                        restTimed, read>>
Goes == /\ stands /\ stands' = FALSE /\ given' = FALSE
        /\ UNCHANGED <<now, tty, came, pc, fromWait, timer, lastEmpty, lastRead, gaveAt, wake,
                       restTimed, read>>

(* The reader looks. A key that lies ready is read and stamped with the
   last look that found nothing, and it answers if that is no earlier than
   the frame that gave. The mistake "StampAtRead" stamps the first key
   after a wait with the time it is read; "StampAtLastKey" takes the time
   the key before it was read for a look that found nothing.               *)
Later(a, b) == IF a >= b THEN a ELSE b
Stamp == IF Mutant = "StampAtRead" /\ fromWait THEN now
         ELSE IF Mutant = "StampAtLastKey" THEN Later(lastRead, lastEmpty)
         ELSE lastEmpty
Answers == stands /\ given /\ Stamp >= gaveAt
Read ==
    /\ pc = "look" /\ tty # <<>>
    /\ read' = read \cup {<<Stamp, Head(tty), Answers, gaveAt,
                            stands /\ given /\ Head(tty) >= gaveAt>>}
    /\ tty' = Tail(tty)
    /\ fromWait' = FALSE
    /\ lastRead' = IF Mutant = "StampAtLastKey" THEN now ELSE lastRead
    /\ stands' = (stands /\ ~Answers) /\ given' = (given /\ ~Answers)
    /\ UNCHANGED <<now, came, pc, timer, lastEmpty, gaveAt, wake, restTimed>>

(* Nothing lies ready: this is a look that found nothing, and its time is
   the one taken before it, so the look and its time are one step here.
   The reader then waits, in a short turn while a question stands, else
   with no timer. The mistake "AlwaysLooks" takes short turns at rest as
   well. "ClockAfterLook" looks first and reads the clock afterwards: a
   key can come between the two.                                           *)
Looks ==
    /\ Mutant = "ClockAfterLook" /\ pc = "look" /\ tty = <<>>
    /\ pc' = "looked"
    /\ UNCHANGED <<now, tty, came, fromWait, timer, lastEmpty, lastRead, stands, given, gaveAt,
                   wake, restTimed, read>>
Empty ==
    /\ \/ pc = "look" /\ tty = <<>> /\ Mutant # "ClockAfterLook"
       \/ pc = "looked"
    /\ lastEmpty' = now
    /\ fromWait' = FALSE
    /\ IF stands \/ Mutant = "AlwaysLooks"
         THEN pc' = "timed" /\ timer' = now + Period /\ restTimed' = (restTimed \/ ~stands)
         ELSE pc' = "blocked" /\ timer' = timer /\ restTimed' = restTimed
    /\ UNCHANGED <<now, tty, came, lastRead, stands, given, gaveAt, wake, read>>

Wake ==
    /\ \/ pc = "timed" /\ (tty # <<>> \/ wake \/ now >= timer)
       \/ pc = "blocked" /\ (tty # <<>> \/ wake)
    /\ pc' = "look" /\ fromWait' = TRUE /\ wake' = FALSE
    /\ UNCHANGED <<now, tty, came, timer, lastEmpty, lastRead, stands, given, gaveAt,
                   restTimed, read>>

Next == Arrive \/ Pass \/ Comes \/ Gives \/ Goes \/ Read \/ Looks \/ Empty \/ Wake
Spec == Init /\ [][Next]_vars

----------------------------------------------------------------------------
TypeOK == /\ pc \in {"look", "looked", "timed", "blocked"}
          /\ now \in 0..MaxTime /\ came \in 0..MaxKeys
          /\ stands \in BOOLEAN /\ given \in BOOLEAN /\ wake \in BOOLEAN

(* A stamp is a time before the key came: judged by it, a key never counts
   as having come later than it did.                                       *)
StampSound == \A r \in read : r[1] <= r[2]

(* A key that answers came after the frame that gave the keyboard, also
   when a wake was lost.                                                   *)
AnsweredWasSeen == \A r \in read : r[3] => r[4] <= r[2]

(* At rest the reader's wait has no timer.                                 *)
RestHasNoTimer == ~restTimed

(* Probes: states that must be reachable.                                  *)
NeverWaitsWithNoTimer == pc # "blocked"
NeverAnswers == \A r \in read : ~r[3]
NeverRefusesALateKey == \A r \in read : r[5] => r[3]
=============================================================================
