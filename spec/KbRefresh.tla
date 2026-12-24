------------------------------ MODULE KbRefresh ------------------------------
EXTENDS Integers, FiniteSets

(***************************************************************************
Which files a refresh of the index reads (#1332; crates/writfold-kb/src/
index/refresh.rs).

spec/KbWrite.tla reads the whole KB in one step. A refresh does not: it
reads only the files that differ between the pin the index is at and the
KB as it observed it, one after the other, while the KB is edited. This
model says when what it stores is the derivation of the pin it stores.

KB. Each file has one value out of `Values`; an editor gives a file any
other value (MaxEdits times), so an edit that is put back is in every
run. An observation shows every file's value; the pin is the observation.

Index. A pin and, for each file, the value its rows were derived from.

Refreshers (two). Each
  - observes the KB;
  - reads the pin the index is at (ReadBase), with no lock;
  - takes the write lock. When the index is at its observation by then,
    there is nothing to do. Else the set of files to read is where its
    observation differs from the pin the index is at now (BaseInLock), and
    its transaction starts from the rows the index has;
  - reads the files of the set, one step each;
  - observes again, and stores its observation as the pin with the rows
    of its transaction only if the KB is as it observed it (Recheck) and
    no file of the set was written since the read began (Stat, the
    metadata taken before the read and compared after it, #1278).

Mutants (constants, each FALSE in exactly one configuration): BaseInLock
(the set is computed from the pin read before the lock), Recheck, Stat.

Trusted premises: the write lock is exclusive; a transaction that is not
committed leaves the index as it was; a file's metadata changes when it
is written. Not modelled: a build, which reads every file
(spec/KbRepair.tla); the graph over all files, recomputed in the same
transaction (spec/KbWrite.tla, PhaseB); a crash.
***************************************************************************)
CONSTANTS Files, Values, MaxEdits, BaseInLock, Recheck, Stat

Refreshers == {"r1", "r2"}
None == "none"
States == [Files -> Values]

VARIABLES
  kb, edits,   \* the KB, and how often it was edited
  ix,          \* the index: [pin, rows]
  lock,        \* who holds the write lock
  pc,          \* a refresher's step
  obs, base,   \* its observation, and the pin it read before the lock
  todo, set,   \* the files it has yet to read, and all it reads
  tx,          \* the rows of its transaction
  touched      \* the files written since its read began

vars == <<kb, edits, ix, lock, pc, obs, base, todo, set, tx, touched>>

Start == [f \in Files |-> CHOOSE v \in Values : \A w \in Values : v <= w]

Init ==
  /\ kb = Start /\ edits = 0
  /\ ix = [pin |-> Start, rows |-> Start]
  /\ lock = None
  /\ pc = [r \in Refreshers |-> "idle"]
  /\ obs = [r \in Refreshers |-> Start]
  /\ base = [r \in Refreshers |-> Start]
  /\ todo = [r \in Refreshers |-> {}]
  /\ set = [r \in Refreshers |-> {}]
  /\ tx = [r \in Refreshers |-> Start]
  /\ touched = [r \in Refreshers |-> {}]

Edit(f, v) ==
  /\ edits < MaxEdits /\ v /= kb[f]
  /\ kb' = [kb EXCEPT ![f] = v]
  /\ edits' = edits + 1
  /\ touched' = [r \in Refreshers |->
                   IF pc[r] = "reading" THEN touched[r] \cup {f} ELSE touched[r]]
  /\ UNCHANGED <<ix, lock, pc, obs, base, todo, set, tx>>

Observe(r) ==
  /\ pc[r] = "idle"
  /\ obs' = [obs EXCEPT ![r] = kb]
  /\ pc' = [pc EXCEPT ![r] = "observed"]
  /\ UNCHANGED <<kb, edits, ix, lock, base, todo, set, tx, touched>>

ReadBase(r) ==
  /\ pc[r] = "observed"
  /\ base' = [base EXCEPT ![r] = ix.pin]
  /\ pc' = [pc EXCEPT ![r] = IF ix.pin = obs[r] THEN "idle" ELSE "based"]
  /\ UNCHANGED <<kb, edits, ix, lock, obs, todo, set, tx, touched>>

Differ(a, b) == {f \in Files : a[f] /= b[f]}

TakeLock(r) ==
  /\ pc[r] = "based" /\ lock = None
  /\ IF ix.pin = obs[r]
       THEN /\ pc' = [pc EXCEPT ![r] = "idle"]
            /\ UNCHANGED <<lock, todo, set, tx, touched>>
       ELSE LET from == IF BaseInLock THEN ix.pin ELSE base[r]
                read == Differ(from, obs[r])
            IN /\ lock' = r
               /\ set' = [set EXCEPT ![r] = read]
               /\ todo' = [todo EXCEPT ![r] = read]
               /\ tx' = [tx EXCEPT ![r] = ix.rows]
               /\ touched' = [touched EXCEPT ![r] = {}]
               /\ pc' = [pc EXCEPT ![r] = "reading"]
  /\ UNCHANGED <<kb, edits, ix, obs, base>>

ReadFile(r, f) ==
  /\ pc[r] = "reading" /\ f \in todo[r]
  /\ tx' = [tx EXCEPT ![r][f] = kb[f]]
  /\ todo' = [todo EXCEPT ![r] = @ \ {f}]
  /\ UNCHANGED <<kb, edits, ix, lock, pc, obs, base, set, touched>>

Store(r) ==
  /\ pc[r] = "reading" /\ todo[r] = {}
  /\ LET moved == \/ Recheck /\ kb /= obs[r]
                  \/ Stat /\ touched[r] \cap set[r] /= {}
     IN ix' = IF moved THEN ix ELSE [pin |-> obs[r], rows |-> tx[r]]
  /\ lock' = None
  /\ pc' = [pc EXCEPT ![r] = "idle"]
  /\ UNCHANGED <<kb, edits, obs, base, todo, set, tx, touched>>

Next ==
  \/ \E f \in Files, v \in Values : Edit(f, v)
  \/ \E r \in Refreshers :
       Observe(r) \/ ReadBase(r) \/ TakeLock(r) \/ Store(r)
       \/ \E f \in Files : ReadFile(r, f)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
TypeOK ==
  /\ kb \in States /\ ix.pin \in States /\ ix.rows \in States
  /\ lock \in Refreshers \cup {None}
  /\ edits \in 0..MaxEdits

\* The index is the derivation of the pin it names.
IndexIsDerivation == ix.rows = ix.pin

Safety == TypeOK /\ IndexIsDerivation
=============================================================================
