------------------------------ MODULE KbRefresh ------------------------------
EXTENDS Integers, FiniteSets

(***************************************************************************
Which files a refresh of the index reads, and what it stores (#1332,
#1272; crates/writfold-kb/src/index/refresh.rs).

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
    observation differs from the pin the index is at now (BaseInLock);
  - reads the files of the set into memory, one step each;
  - observes again (Check). When the KB is as it observed it (Recheck)
    and no file it read was written since the round began (Stat, the
    metadata taken before the read and compared after it, #1278), what
    it holds is the KB at its observation, and it goes on to derive.
    Else, while it has rounds left, it reads again: the files that differ
    between the two observations join the set, and every file of the set
    is read again (ReadAll). With no round left it gives up, and the
    index is as it was;
  - derives from what it holds and stores that with its observation as
    the pin (Store). The KB may have been edited since: the index is
    then the derivation of an earlier state, and names that state.

Mutants (constants, each off in exactly one configuration): BaseInLock
(the set is computed from the pin read before the lock), Recheck, Stat,
ReadAll (a later round reads only what differs between the last two
observations), CleanRound (a round whose read met an edit takes the new
observation as the pin and stores without reading again).

Trusted premises: the write lock is exclusive; a transaction that is not
committed leaves the index as it was; a file's metadata changes when it
is written. Not modelled: a build, which reads every file
(spec/KbRepair.tla); the graph over all files, recomputed in the same
transaction (spec/KbWrite.tla, PhaseB); a change of more bytes than a
refresh holds, which is derived as it is read in one round (the same
steps with Store at Check); a crash.
***************************************************************************)
CONSTANTS Files, Values, MaxEdits, MaxRounds,
          BaseInLock, Recheck, Stat, ReadAll, CleanRound

Refreshers == {"r1", "r2"}
None == "none"
States == [Files -> Values]

VARIABLES
  kb, edits,   \* the KB, and how often it was edited
  ix,          \* the index: [pin, rows]
  lock,        \* who holds the write lock
  pc,          \* a refresher's step
  obs, base,   \* its observation, and the pin it read before the lock
  set, todo,   \* the files it reads, and those it has yet to read this round
  round,       \* how often it has read again
  held,        \* the values it read
  touched      \* the files written since its round began

vars == <<kb, edits, ix, lock, pc, obs, base, set, todo, round, held, touched>>

Start == [f \in Files |-> CHOOSE v \in Values : \A w \in Values : v <= w]

Init ==
  /\ kb = Start /\ edits = 0
  /\ ix = [pin |-> Start, rows |-> Start]
  /\ lock = None
  /\ pc = [r \in Refreshers |-> "idle"]
  /\ obs = [r \in Refreshers |-> Start]
  /\ base = [r \in Refreshers |-> Start]
  /\ set = [r \in Refreshers |-> {}]
  /\ todo = [r \in Refreshers |-> {}]
  /\ round = [r \in Refreshers |-> 0]
  /\ held = [r \in Refreshers |-> Start]
  /\ touched = [r \in Refreshers |-> {}]

Edit(f, v) ==
  /\ edits < MaxEdits /\ v /= kb[f]
  /\ kb' = [kb EXCEPT ![f] = v]
  /\ edits' = edits + 1
  /\ touched' = [r \in Refreshers |->
                   IF pc[r] = "reading" THEN touched[r] \cup {f} ELSE touched[r]]
  /\ UNCHANGED <<ix, lock, pc, obs, base, set, todo, round, held>>

Observe(r) ==
  /\ pc[r] = "idle"
  /\ obs' = [obs EXCEPT ![r] = kb]
  /\ pc' = [pc EXCEPT ![r] = "observed"]
  /\ UNCHANGED <<kb, edits, ix, lock, base, set, todo, round, held, touched>>

ReadBase(r) ==
  /\ pc[r] = "observed"
  /\ base' = [base EXCEPT ![r] = ix.pin]
  /\ pc' = [pc EXCEPT ![r] = IF ix.pin = obs[r] THEN "idle" ELSE "based"]
  /\ UNCHANGED <<kb, edits, ix, lock, obs, set, todo, round, held, touched>>

Differ(a, b) == {f \in Files : a[f] /= b[f]}

TakeLock(r) ==
  /\ pc[r] = "based" /\ lock = None
  /\ IF ix.pin = obs[r]
       THEN /\ pc' = [pc EXCEPT ![r] = "idle"]
            /\ UNCHANGED <<lock, set, todo, round, held, touched>>
       ELSE LET from == IF BaseInLock THEN ix.pin ELSE base[r]
                read == Differ(from, obs[r])
            IN /\ lock' = r
               /\ set' = [set EXCEPT ![r] = read]
               /\ todo' = [todo EXCEPT ![r] = read]
               /\ round' = [round EXCEPT ![r] = 0]
               /\ held' = [held EXCEPT ![r] = ix.rows]
               /\ touched' = [touched EXCEPT ![r] = {}]
               /\ pc' = [pc EXCEPT ![r] = "reading"]
  /\ UNCHANGED <<kb, edits, ix, obs, base>>

ReadFile(r, f) ==
  /\ pc[r] = "reading" /\ f \in todo[r]
  /\ held' = [held EXCEPT ![r][f] = kb[f]]
  /\ todo' = [todo EXCEPT ![r] = @ \ {f}]
  /\ UNCHANGED <<kb, edits, ix, lock, pc, obs, base, set, round, touched>>

\* The observation after the read. `set` is every file read in any round;
\* with ReadAll all of it was read in this one.
Check(r) ==
  /\ pc[r] = "reading" /\ todo[r] = {}
  /\ LET moved == \/ Recheck /\ kb /= obs[r]
                  \/ Stat /\ touched[r] \cap set[r] /= {}
         more == Differ(obs[r], kb)
     IN IF ~moved
          THEN /\ pc' = [pc EXCEPT ![r] = "deriving"]
               /\ UNCHANGED <<lock, obs, set, todo, round, touched>>
          ELSE IF ~CleanRound
          THEN /\ obs' = [obs EXCEPT ![r] = kb]
               /\ pc' = [pc EXCEPT ![r] = "deriving"]
               /\ UNCHANGED <<lock, set, todo, round, touched>>
          ELSE IF round[r] < MaxRounds
          THEN /\ obs' = [obs EXCEPT ![r] = kb]
               /\ set' = [set EXCEPT ![r] = @ \cup more]
               /\ todo' = [todo EXCEPT ![r] = IF ReadAll THEN set[r] \cup more ELSE more]
               /\ round' = [round EXCEPT ![r] = @ + 1]
               /\ touched' = [touched EXCEPT ![r] = {}]
               /\ UNCHANGED <<lock, pc>>
          ELSE /\ lock' = None
               /\ pc' = [pc EXCEPT ![r] = "idle"]
               /\ UNCHANGED <<obs, set, todo, round, touched>>
  /\ UNCHANGED <<kb, edits, ix, base, held>>

\* Derive from what is held, and commit. The KB may have moved on.
Store(r) ==
  /\ pc[r] = "deriving"
  /\ ix' = [pin |-> obs[r], rows |-> held[r]]
  /\ lock' = None
  /\ pc' = [pc EXCEPT ![r] = "idle"]
  /\ UNCHANGED <<kb, edits, obs, base, set, todo, round, held, touched>>

Next ==
  \/ \E f \in Files, v \in Values : Edit(f, v)
  \/ \E r \in Refreshers :
       Observe(r) \/ ReadBase(r) \/ TakeLock(r) \/ Check(r) \/ Store(r)
       \/ \E f \in Files : ReadFile(r, f)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
TypeOK ==
  /\ kb \in States /\ ix.pin \in States /\ ix.rows \in States
  /\ lock \in Refreshers \cup {None}
  /\ edits \in 0..MaxEdits
  /\ \A r \in Refreshers : round[r] \in 0..MaxRounds

\* The index is the derivation of the pin it names.
IndexIsDerivation == ix.rows = ix.pin

\* What a refresher derives from is the KB as it observed it.
HeldIsObserved == \A r \in Refreshers : pc[r] = "deriving" => held[r] = obs[r]

Safety == TypeOK /\ IndexIsDerivation /\ HeldIsObserved
=============================================================================
