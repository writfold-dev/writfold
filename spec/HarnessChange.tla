---------------------------- MODULE HarnessChange ----------------------------
(* One `change` that names several cells, in a store with no atomic commit
   of several cells (a file tree) and in one that has it (a ref
   transaction), with another program writing beside it and the host
   stopping in the middle. A draft beside
   docs/rfcs/2026-12-26-harness-calculus.md; in no gate.

   What a store's performer owes, as the RFC states it:
     - the decision is made once, before any write (every preimage stands);
     - the journal holds the change before the first write;
     - a write replaces a cell only where its preimage still stands, and
       a cell is never anything but its old or its new value;
     - a store with an atomic commit writes all or nothing. Its commit and
       the journal's closing line are two steps, and the host may stop
       between them;
     - a store without one writes a prefix of the cells in their order.
       Nobody may read "transaction" into such a store: the probe Torn
       shows a state with some cells written and others not;
     - while the host lives it goes forward. After a stop the next start
       WRITES NOTHING. Nobody judged the rest in the state the host wakes
       in: the permit may be gone (Revoke). It looks, and says what stands;
       finishing is a new change, judged as any other;
     - what the look says is what stands, not what happened. Of a file it
       knows the bytes there. Of a ref it knows the tip and its ancestry:
       the planned commit stands when it is the tip or an ancestor of the
       tip ("after": another program committed on top). A reflog may be
       off or expired, so it is no evidence, and a commit that was made
       and then reset away cannot be told from one never made: the probe
       Happened.

   Not modelled: the window between comparing a preimage and replacing the
   file. spec/HarnessEdit.tla has it (its probe WindowLoss). *)
EXTENDS Naturals, FiniteSets

CONSTANTS N,           \* the cells are 1..N, written in that order
          Atomic,      \* TRUE: the store commits the whole at once
          OtherWrites, \* how many writes another program may make
          Stops,       \* how many times the host may stop in the middle
          Mutant       \* "none", or the planted mistake

VARIABLES disk,    \* cell -> "pre" | "post" | "after" | "other" | "half"
          intent,  \* "none" | "logged" | "closed": the journal's line
          pc,      \* "idle" | "staged" | "writing" | "committed" | "down" | "mending" | "done"
          next,    \* the next cell to write
          held,    \* the permit the change was judged under still stands
          wrote,   \* ghost: the cells this change replaced
          over,    \* ghost: it replaced a cell whose preimage did not stand
          late,    \* ghost: it wrote when its permit no longer stood
          told,    \* what the result says
          toldSet, \* the cells the result names as standing new
          others, stops

vars == <<disk, intent, pc, next, held, wrote, over, late, told, toldSet, others, stops>>
Cells == 1..N

(* The new value stands in a cell: it holds it, or (a ref) a later value
   that has it in its ancestry. *)
Stands(c) == disk[c] \in {"post", "after"}
(* What a look finds. The planted TipOnly compares the tip alone. *)
Found == {c \in Cells : IF Mutant = "TipOnly" THEN disk[c] = "post" ELSE Stands(c)}

Init == /\ disk = [c \in Cells |-> "pre"]
        /\ intent = "none" /\ pc = "idle" /\ next = 1 /\ held = TRUE
        /\ wrote = {} /\ over = FALSE /\ late = FALSE
        /\ told = "nothing" /\ toldSet = {}
        /\ others = 0 /\ stops = 0

(* The decision: every preimage stands, or nothing is written. *)
Decide == /\ pc = "idle"
          /\ IF \A c \in Cells : disk[c] = "pre"
                THEN pc' = "staged" /\ UNCHANGED <<told, toldSet>>
                ELSE pc' = "done" /\ told' = "refused" /\ toldSet' = {}
          /\ UNCHANGED <<disk, intent, next, held, wrote, over, late, others, stops>>

(* The journal holds the change before the first write. *)
Log == /\ pc = "staged"
       /\ intent' = IF Mutant = "NoIntent" THEN intent ELSE "logged"
       /\ pc' = "writing"
       /\ UNCHANGED <<disk, next, held, wrote, over, late, told, toldSet, others, stops>>

(* The result of a look: the cells found new, and a word for them. A
   living host that wrote nothing may say so; after a stop nobody can. *)
Say(knowsUnwritten) ==
    /\ pc' = "done" /\ intent' = "closed" /\ toldSet' = Found
    /\ told' = IF Found = Cells THEN "stands"
               ELSE IF Found # {} THEN "torn"
               ELSE IF knowsUnwritten THEN "refused" ELSE "absent"

(* A store without an atomic commit: one cell after the other. A cell
   that is not as it was decided on ends the change, whatever it holds:
   the host says which cells hold the new value and writes no more. *)
WriteOne ==
    /\ ~Atomic /\ pc \in {"writing", "mending"} /\ next <= N
    /\ LET c == next IN
       CASE disk[c] = "pre" \/ (Mutant = "NoRecheck" /\ disk[c] = "other") ->
              /\ disk' = [disk EXCEPT ![c] = IF Mutant = "InPlace" THEN "half" ELSE "post"]
              /\ wrote' = wrote \cup {c}
              /\ over' = (over \/ disk[c] # "pre")
              /\ late' = (late \/ ~held)
              /\ next' = next + 1
              /\ UNCHANGED <<intent, pc, told, toldSet>>
         [] pc = "mending" /\ disk[c] = "post" ->  \* only the planted FinishForward gets here
              /\ next' = next + 1
              /\ UNCHANGED <<disk, wrote, over, late, intent, pc, told, toldSet>>
         [] OTHER ->
              /\ Say(pc = "writing" /\ wrote = {})
              /\ UNCHANGED <<disk, wrote, over, late, next>>
    /\ UNCHANGED <<held, others, stops>>

(* The planted in-place write is finished in a second step. *)
FinishHalf == /\ Mutant = "InPlace"
              /\ \E c \in Cells : disk[c] = "half" /\ disk' = [disk EXCEPT ![c] = "post"]
              /\ UNCHANGED <<intent, pc, next, held, wrote, over, late, told, toldSet, others, stops>>

Close == /\ ~Atomic /\ pc \in {"writing", "mending"} /\ next > N
         /\ pc' = "done" /\ told' = "applied" /\ toldSet' = Cells /\ intent' = "closed"
         /\ UNCHANGED <<disk, next, held, wrote, over, late, others, stops>>

(* A store with an atomic commit: all, or nothing and it says so. The
   store moves in this step and the journal is closed in the next. *)
CommitAll ==
    /\ Atomic /\ pc \in {"writing", "mending"}
    /\ IF \A c \in Cells : disk[c] = "pre"
          THEN /\ disk' = [c \in Cells |-> "post"] /\ wrote' = Cells
               /\ late' = (late \/ ~held)
               /\ pc' = "committed"
               /\ UNCHANGED <<intent, told, toldSet>>
          ELSE /\ Say(pc = "writing")
               /\ UNCHANGED <<disk, wrote, late>>
    /\ UNCHANGED <<next, held, over, others, stops>>

CloseAll == /\ Atomic /\ pc = "committed"
            /\ pc' = "done" /\ told' = "applied" /\ toldSet' = Cells /\ intent' = "closed"
            /\ UNCHANGED <<disk, next, held, wrote, over, late, others, stops>>

(* Another program writes a cell, at any moment before the result: its
   own value, the very value this change would write (bytes do not say
   who wrote them), or (a ref) a value on top of the new one. *)
Other == /\ others < OtherWrites /\ pc # "done"
         /\ \E c \in Cells :
              \/ disk' = [disk EXCEPT ![c] = "other"]
              \/ disk' = [disk EXCEPT ![c] = "post"]
              \/ Atomic /\ Stands(c) /\ disk' = [disk EXCEPT ![c] = "after"]
         /\ others' = others + 1
         /\ UNCHANGED <<intent, pc, next, held, wrote, over, late, told, toldSet, stops>>

(* The host stops: what it held in memory is gone, the journal is not. *)
Stop == /\ stops < Stops /\ pc \in {"staged", "writing", "committed", "mending"}
        /\ pc' = "down" /\ stops' = stops + 1
        /\ UNCHANGED <<disk, intent, next, held, wrote, over, late, told, toldSet, others>>

(* While it is down the world of the judge moves: another branch, a
   stricter mode, a no. *)
Revoke == /\ pc = "down" /\ held
          /\ held' = FALSE
          /\ UNCHANGED <<disk, intent, pc, next, wrote, over, late, told, toldSet, others, stops>>

(* It starts again and reads the journal. With no line nothing was
   written. With an open line it looks and says what stands. *)
Look == /\ pc = "down"
        /\ CASE intent = "none" ->
                  /\ pc' = "done" /\ told' = "unrun" /\ toldSet' = {}
                  /\ UNCHANGED <<intent, next>>
             [] intent = "logged" /\ Mutant = "NoLook" ->
                  /\ pc' = "done" /\ told' = "stands" /\ toldSet' = Cells
                  /\ intent' = "closed" /\ UNCHANGED next
             [] intent = "logged" /\ Mutant = "Redecide" ->
                  \* the first draft of this model: decide again, and call
                  \* a change that finds no cell new "refused"
                  /\ pc' = "done" /\ intent' = "closed" /\ toldSet' = Found
                  /\ told' = IF Found = Cells THEN "stands"
                             ELSE IF Found # {} THEN "torn" ELSE "refused"
                  /\ UNCHANGED next
             [] intent = "logged" /\ Mutant = "FinishForward" ->
                  /\ pc' = "mending" /\ next' = 1
                  /\ UNCHANGED <<intent, told, toldSet>>
             [] OTHER ->
                  /\ Say(FALSE) /\ UNCHANGED next
        /\ UNCHANGED <<disk, held, wrote, over, late, others, stops>>

Next == Decide \/ Log \/ WriteOne \/ FinishHalf \/ Close \/ CommitAll \/ CloseAll
        \/ Other \/ Stop \/ Revoke \/ Look
        \/ (pc = "done" /\ UNCHANGED vars)

Spec == Init /\ [][Next]_vars

TypeOK == /\ disk \in [Cells -> {"pre", "post", "after", "other", "half"}]
          /\ intent \in {"none", "logged", "closed"}
          /\ pc \in {"idle", "staged", "writing", "committed", "down", "mending", "done"}
          /\ next \in 1..(N + 1) /\ wrote \subseteq Cells
          /\ held \in BOOLEAN /\ over \in BOOLEAN /\ late \in BOOLEAN
          /\ told \in {"nothing", "refused", "unrun", "applied", "stands", "torn", "absent"}
          /\ toldSet \subseteq Cells

(* A cell is its old or its new value, or another program's: no third. *)
NoThird == \A c \in Cells : disk[c] # "half"

(* Nothing is written before the journal holds the change. *)
LoggedFirst == wrote # {} => intent # "none"

(* A cell is replaced only where its preimage stands. *)
NeverOver == ~over

(* Nothing is written under a permit that no longer stands: the next
   start finishes nothing. *)
NeverLate == ~late

(* What is written is a prefix of the cells in their order. *)
Prefix == \E n \in 0..N : wrote = {c \in Cells : c <= n}

(* The result is true. "applied", "refused" and "unrun" say what this
   host did, and only a host that knows says them. "stands", "torn" and
   "absent" say what the cells hold, never who wrote it, and a torn
   result names exactly the cells that hold the new value. *)
ToldTrue == /\ told = "applied" => wrote = Cells
            /\ told \in {"refused", "unrun"} => wrote = {}
            /\ told = "stands" => \A c \in Cells : Stands(c)
            /\ told = "torn" => (toldSet = {c \in Cells : Stands(c)} /\ toldSet \notin {{}, Cells})
            /\ told = "absent" => \A c \in Cells : ~Stands(c)

(* With no other program writing and no stop, a finished change is whole
   or nothing. *)
AloneIsWhole == (pc = "done" /\ others = 0 /\ stops = 0) => (wrote = {} \/ wrote = Cells)

(* What only a store with an atomic commit gives, at every moment. *)
Whole == wrote = {} \/ wrote = Cells

(* Not promised: that "absent" means it was never written. *)
AbsentIsUnwritten == told = "absent" => wrote = {}
=============================================================================
