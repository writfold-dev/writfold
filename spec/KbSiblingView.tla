--------------------------- MODULE KbSiblingView ---------------------------
EXTENDS Naturals, Sequences
(* A guard's hook in a work tree that has no index (#1357) decides from a    *)
(* sibling work tree's index behind a view. It reads the sibling's rows,     *)
(* compares every file of its own tree with them, derives in memory the      *)
(* files that differ, looks at its tree again, and then, in one read         *)
(* transaction on the sibling's file, reads the pin and the rows it did not  *)
(* derive again and checks that the file is still the one the sibling's      *)
(* pointer names. Nothing is written. Meanwhile an editor writes the hook's  *)
(* tree, and the sibling commits to its index, replaces it or removes it.    *)
(*                                                                           *)
(* A file's bytes are a value; the derivation of bytes is the value itself.  *)
(* A pin names the values of the paths Git sees. The paths in Hidden can     *)
(* differ between trees without any pin showing it.                          *)
(*                                                                           *)
(* The code is crates/writfold-kb/src/index/lens/borrowed.rs.                *)

CONSTANTS Paths, Hidden, Values, MaxEdits, MaxCommits, MaxFiles,
          Recheck,    \* FALSE: a mutant, the index is not read again
          RowsToo,    \* FALSE: a mutant, only the pin is read again
          Compare,    \* FALSE: a mutant, the hidden files are trusted
          Pointer     \* FALSE: a mutant, the pointer is not read again

VARIABLES own,      \* the files of the hook's tree
          files,    \* the sibling's index files made so far: rows and pin
          current,  \* the file its pointer names; 0: none
          edits, commits, hook, read, derived, view, looked,
          stale     \* a decision was taken from a file that was not the index

vars == <<own, files, current, edits, commits, hook, read, derived, view,
          looked, stale>>

Seen == Paths \ Hidden
NoRows == [p \in {} |-> CHOOSE v \in Values : TRUE]
Index(rows) == [rows |-> rows, pin |-> [p \in Seen |-> rows[p]]]

Init ==
  /\ own \in [Paths -> Values]
  /\ \E rows \in [Paths -> Values] : files = <<Index(rows)>>
  /\ current = 1
  /\ edits = 0 /\ commits = 0
  /\ hook = "start"
  /\ read = [file |-> 0, rows |-> NoRows, pin |-> NoRows]
  /\ derived = NoRows /\ view = NoRows /\ looked = NoRows
  /\ stale = FALSE

Edit ==
  /\ edits < MaxEdits
  /\ \E p \in Paths, v \in Values : own' = [own EXCEPT ![p] = v]
  /\ edits' = edits + 1
  /\ UNCHANGED <<files, current, commits, hook, read, derived, view, looked, stale>>

(* One commit of the sibling's refresher into the file in place: any rows,   *)
(* and the pin of the seen ones. A pin may come back with other rows of the  *)
(* hidden paths.                                                             *)
Refresh ==
  /\ commits < MaxCommits /\ current # 0
  /\ \E rows \in [Paths -> Values] :
       files' = [files EXCEPT ![current] = Index(rows)]
  /\ commits' = commits + 1
  /\ UNCHANGED <<own, current, edits, hook, read, derived, view, looked, stale>>

(* The sibling builds a new file, or its index is removed. The old file      *)
(* stays readable to a process that has it open.                             *)
Replace ==
  /\ Len(files) < MaxFiles /\ current # 0
  /\ \E rows \in [Paths -> Values] :
       /\ files' = Append(files, Index(rows))
       /\ current' = Len(files) + 1
  /\ UNCHANGED <<own, edits, commits, hook, read, derived, view, looked, stale>>

Remove ==
  /\ current # 0 /\ current' = 0
  /\ UNCHANGED <<own, files, edits, commits, hook, read, derived, view, looked, stale>>

ReadStored ==
  /\ hook = "start" /\ current # 0
  /\ read' = [file |-> current, rows |-> files[current].rows,
              pin |-> files[current].pin]
  /\ hook' = "stored"
  /\ UNCHANGED <<own, files, current, edits, commits, derived, view, looked, stale>>

(* The first look at the hook's tree, with the files read and derived.       *)
Differ ==
  IF Compare THEN {p \in Paths : own[p] # read.rows[p]}
             ELSE {p \in Seen : own[p] # read.rows[p]}

Look ==
  /\ hook = "stored"
  /\ derived' = [p \in Differ |-> own[p]]
  /\ looked' = own
  /\ hook' = "looked"
  /\ UNCHANGED <<own, files, current, edits, commits, read, view, stale>>

(* The second look agrees (the metadata check: no write in between is        *)
(* missed), or the hook starts again.                                        *)
LookAgain ==
  /\ hook = "looked"
  /\ IF own = looked THEN hook' = "agreed" ELSE hook' = "start"
  /\ UNCHANGED <<own, files, current, edits, commits, read, derived, view, looked, stale>>

(* The read transaction of the decision.                                     *)
Kept == Paths \ DOMAIN derived
Now == files[read.file]

Holds ==
  /\ Pointer => current = read.file
  /\ \/ ~Recheck
     \/ /\ Now.pin = read.pin
        /\ RowsToo => \A p \in Kept : Now.rows[p] = read.rows[p]

Decide ==
  /\ hook = "agreed"
  /\ IF Holds
     THEN /\ view' = [p \in Paths |->
                        IF p \in DOMAIN derived THEN derived[p] ELSE Now.rows[p]]
          /\ stale' = (current # read.file)
          /\ hook' = "decided"
     ELSE /\ hook' = "start" /\ UNCHANGED <<view, stale>>
  /\ UNCHANGED <<own, files, current, edits, commits, read, derived, looked>>

Next == Edit \/ Refresh \/ Replace \/ Remove \/ ReadStored \/ Look
          \/ LookAgain \/ Decide

Spec == Init /\ [][Next]_vars

(* What is decided from is the derivation of the hook's tree as it looked.   *)
OwnTree == hook = "decided" => view = looked

(* And never from a file that was no longer the sibling's index.             *)
FromTheIndex == ~stale
=============================================================================
