---------------------------- MODULE ChangeCrash ----------------------------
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
     - a store with an atomic commit writes all or nothing;
     - a store without one writes a prefix of the cells in their order,
       and after a stop the host finishes the rest or says which prefix
       stands. Nobody may read "transaction" into such a store: the probe
       Torn shows a state with some cells written and others not.

   Not modelled: the window between comparing a preimage and replacing the
   file. spec/HarnessEdit.tla has it (its probe WindowLoss). *)
EXTENDS Naturals, FiniteSets

CONSTANTS N,           \* the cells are 1..N, written in that order
          Atomic,      \* TRUE: the store commits the whole at once
          OtherWrites, \* how many writes another program may make
          Stops,       \* how many times the host may stop in the middle
          Mutant       \* "none", or the planted mistake

VARIABLES disk,    \* cell -> "pre" | "post" | "other" | "half"
          intent,  \* "none" | "logged" | "closed": the journal's line
          pc,      \* "idle" | "staged" | "writing" | "down" | "mending" | "done"
          next,    \* the next cell to write
          wrote,   \* ghost: the cells this change replaced
          over,    \* ghost: it replaced a cell whose preimage did not stand
          covered, \* ghost: cells it wrote that another program wrote afterwards
          told,    \* "nothing" | "refused" | "unrun" | "applied" | "torn"
          toldSet, \* the cells the result names as written
          others, stops

vars == <<disk, intent, pc, next, wrote, over, covered, told, toldSet, others, stops>>
Cells == 1..N

Init == /\ disk = [c \in Cells |-> "pre"]
        /\ intent = "none" /\ pc = "idle" /\ next = 1
        /\ wrote = {} /\ over = FALSE /\ covered = {}
        /\ told = "nothing" /\ toldSet = {}
        /\ others = 0 /\ stops = 0

(* The decision: every preimage stands, or nothing is written. *)
Decide == /\ pc = "idle"
          /\ IF \A c \in Cells : disk[c] = "pre"
                THEN pc' = "staged" /\ UNCHANGED <<told, toldSet>>
                ELSE pc' = "done" /\ told' = "refused" /\ toldSet' = {}
          /\ UNCHANGED <<disk, intent, next, wrote, over, covered, others, stops>>

(* The journal holds the change before the first write. *)
Log == /\ pc = "staged"
       /\ intent' = IF Mutant = "NoIntent" THEN intent ELSE "logged"
       /\ pc' = "writing"
       /\ UNCHANGED <<disk, next, wrote, over, covered, told, toldSet, others, stops>>

(* A cell holds neither its old nor its new value. The result names the
   cells found new, wherever they are: after a stop the host knows of a
   cell only what stands there. *)
Torn == /\ pc' = "done" /\ told' = "torn" /\ intent' = "closed"
        /\ toldSet' = {c \in Cells : disk[c] = "post"}

(* A store without an atomic commit: one cell after the other. A cell
   found already new was written before a stop. *)
WriteOne ==
    /\ ~Atomic /\ pc \in {"writing", "mending"} /\ next <= N
    /\ LET c == next IN
       CASE disk[c] = "pre" \/ (Mutant = "NoRecheck" /\ disk[c] = "other") ->
              /\ disk' = [disk EXCEPT ![c] = IF Mutant = "InPlace" THEN "half" ELSE "post"]
              /\ wrote' = wrote \cup {c}
              /\ over' = (over \/ disk[c] # "pre")
              /\ next' = next + 1
              /\ UNCHANGED <<intent, pc, told, toldSet>>
         [] disk[c] = "post" ->
              /\ next' = next + 1
              /\ UNCHANGED <<disk, wrote, over, intent, pc, told, toldSet>>
         [] OTHER ->
              /\ Torn
              /\ UNCHANGED <<disk, wrote, over, next>>
    /\ UNCHANGED <<covered, others, stops>>

(* The planted in-place write is finished in a second step. *)
FinishHalf == /\ Mutant = "InPlace"
              /\ \E c \in Cells : disk[c] = "half" /\ disk' = [disk EXCEPT ![c] = "post"]
              /\ UNCHANGED <<intent, pc, next, wrote, over, covered, told, toldSet, others, stops>>

Close == /\ ~Atomic /\ pc \in {"writing", "mending"} /\ next > N
         /\ pc' = "done" /\ told' = "applied" /\ toldSet' = Cells /\ intent' = "closed"
         /\ UNCHANGED <<disk, next, wrote, over, covered, others, stops>>

(* A store with an atomic commit: all, or nothing and it says so. *)
WriteAll ==
    /\ Atomic /\ pc \in {"writing", "mending"}
    /\ IF \A c \in Cells : disk[c] = "pre"
          THEN /\ disk' = [c \in Cells |-> "post"] /\ wrote' = Cells
               /\ told' = "applied" /\ toldSet' = Cells
          ELSE /\ UNCHANGED <<disk, wrote>>
               /\ told' = IF \E c \in Cells : disk[c] = "post" THEN "applied" ELSE "refused"
               /\ toldSet' = IF \E c \in Cells : disk[c] = "post" THEN Cells ELSE {}
    /\ pc' = "done" /\ intent' = "closed"
    /\ UNCHANGED <<next, over, covered, others, stops>>

(* Another program writes a cell, at any moment before the result. *)
Other == /\ others < OtherWrites /\ pc # "done"
         /\ \E c \in Cells : /\ disk' = [disk EXCEPT ![c] = "other"]
                              /\ covered' = IF c \in wrote THEN covered \cup {c} ELSE covered
         /\ others' = others + 1
         /\ UNCHANGED <<intent, pc, next, wrote, over, told, toldSet, stops>>

(* The host stops: what it held in memory is gone, the journal is not. *)
Stop == /\ stops < Stops /\ pc \in {"staged", "writing", "mending"}
        /\ pc' = "down" /\ stops' = stops + 1
        /\ UNCHANGED <<disk, intent, next, wrote, over, covered, told, toldSet, others>>

(* It starts again and reads the journal. With no line nothing was
   written; with an open line it goes over the cells from the first. *)
Mend == /\ pc = "down"
        /\ CASE intent = "none" ->
                  /\ pc' = "done" /\ told' = "unrun" /\ toldSet' = {}
                  /\ UNCHANGED <<intent, next>>
             [] intent = "logged" /\ Mutant = "NoMend" ->
                  /\ pc' = "done" /\ told' = "applied" /\ toldSet' = Cells
                  /\ intent' = "closed" /\ UNCHANGED next
             [] OTHER ->
                  /\ pc' = "mending" /\ next' = 1
                  /\ UNCHANGED <<intent, told, toldSet>>
        /\ UNCHANGED <<disk, wrote, over, covered, others, stops>>

Next == Decide \/ Log \/ WriteOne \/ FinishHalf \/ Close \/ WriteAll \/ Other \/ Stop \/ Mend
        \/ (pc = "done" /\ UNCHANGED vars)

Spec == Init /\ [][Next]_vars

TypeOK == /\ disk \in [Cells -> {"pre", "post", "other", "half"}]
          /\ intent \in {"none", "logged", "closed"}
          /\ pc \in {"idle", "staged", "writing", "down", "mending", "done"}
          /\ next \in 1..(N + 1) /\ wrote \subseteq Cells /\ over \in BOOLEAN
          /\ covered \subseteq Cells
          /\ told \in {"nothing", "refused", "unrun", "applied", "torn"}
          /\ toldSet \subseteq Cells

(* A cell is its old or its new value, or another program's: no third. *)
NoThird == \A c \in Cells : disk[c] # "half"

(* Nothing is written before the journal holds the change. *)
LoggedFirst == wrote # {} => intent # "none"

(* A cell is replaced only where its preimage stands. *)
NeverOver == ~over

(* What is written is a prefix of the cells in their order. *)
Prefix == \E n \in 0..N : wrote = {c \in Cells : c <= n}

(* The result says what happened. A torn result names exactly the cells
   this change wrote and nobody wrote after it, and never all of them. *)
ToldTrue == /\ told = "applied" => wrote = Cells
            /\ told = "torn" => (toldSet = wrote \ covered /\ toldSet # Cells)
            /\ told \in {"refused", "unrun"} => wrote = {}

(* With no other program writing, a finished change is whole or nothing. *)
AloneIsWhole == (pc = "done" /\ others = 0) => (wrote = {} \/ wrote = Cells)

(* What only a store with an atomic commit gives, at every moment. *)
Whole == wrote = {} \/ wrote = Cells
=============================================================================
