------------------------------ MODULE KbCommit ------------------------------
EXTENDS Naturals, Sequences, FiniteSets, TLC

(***************************************************************************
A write verb that commits what it wrote (RFC 2026-12-26
many-writers-one-kb, slice one; issue #1724). Model evidence about the
design, written before the code: nothing in the crates is cited yet.

The KB has a repository of its own and says `commit = "each-write"`.
Writers share one clone. A write verb takes the KB write lock, first
commits what earlier verbs left (a note per plan under the Git directory),
then notes its own plan, publishes the plan's two files one after the
other (the write protocol of spec/KbWrite.tla, not modelled again), stages
exactly those paths, commits exactly those paths, removes the note and
releases the lock.

The operator has one entry staged in the index (`os`) and one open edit
in the work tree (`oe`), neither of them a path of any plan. They stand
for whatever a person left in the clone.

Crash. A writer dies between any two steps (at most MaxCrashes): the lock
is released, the files it published stay, its note stays. GiveUp: the
commit cannot be made (the index is held by the operator's Git, a signing
program does not answer, a rebase is in progress): the verb releases the
lock with its files written and its note kept, and exits 0 for the write.

Mutants (one deviation each; see the .cfg files):
  AddAll            stage every dirty path, as `git add -A` does
  CommitIndex       commit the whole index, as `git commit` without paths
  NoteAfterPublish  the note is written after the files
  UnnoteFirst       the note is removed before the commit
  NoRecovery        a verb does not commit what earlier verbs left
  NoLockAddAll      no lock, `git add -A`, `git commit`: writers today

Trusted: Git's partial commit (`git commit -- PATHS`) commits those paths
and leaves every other index entry as it was; a published file is durable
(KbWrite). Not modelled: a plan path that held the operator's uncommitted
changes before the verb replaced it (never committed: tested), push,
fetch, merge, a second clone (spec/KbUnion.tla).
***************************************************************************)
CONSTANTS MaxCrashes, MaxPlans, Mutant

Writers == {"w1", "w2"}
Plans == Writers \X (1..MaxPlans)
PathsOf(p) == {<<p, 1>>, <<p, 2>>}
PlanPaths == UNION {PathsOf(p) : p \in Plans}
\* The operator's two paths, shaped as plan paths so that they compare.
Os == <<<<"operator", 0>>, 1>>
Oe == <<<<"operator", 0>>, 2>>
Op == {Os, Oe}

VARIABLES
  tree,     \* plan paths published in the work tree
  staged,   \* index entries that differ from HEAD
  commits,  \* the commits Writfold made, in order
  notes,    \* plans noted as written and not committed
  lock, pc, cur, crashes,
  clean     \* the last verb to leave ended with its commit made

vars == <<tree, staged, commits, notes, lock, pc, cur, crashes, clean>>

Committed == UNION {commits[i].paths : i \in 1..Len(commits)}
Dirty == (tree \ Committed) \cup {Oe}
Locked == Mutant /= "NoLockAddAll"
Mine(w) == <<w, cur[w]>>

Init ==
  /\ tree = {} /\ staged = {Os} /\ commits = <<>> /\ notes = {}
  /\ lock = "none" /\ pc = [w \in Writers |-> "idle"]
  /\ cur = [w \in Writers |-> 1] /\ crashes = 0 /\ clean = TRUE

Take(w) ==
  /\ pc[w] = "idle" /\ cur[w] <= MaxPlans
  /\ ~Locked \/ lock = "none"
  /\ lock' = IF Locked THEN w ELSE lock
  /\ pc' = [pc EXCEPT ![w] = "recover"]
  /\ UNCHANGED <<tree, staged, commits, notes, cur, crashes, clean>>

\* What an earlier verb left: its published paths, in a commit of their own.
Recover(w) ==
  /\ pc[w] = "recover"
  /\ IF notes = {} \/ Mutant \in {"NoRecovery", "NoLockAddAll"}
       THEN /\ pc' = [pc EXCEPT ![w] = "note"]
            /\ UNCHANGED <<staged, commits, notes>>
       ELSE \E p \in notes :
              LET left == (PathsOf(p) \cap tree) \ Committed
              IN /\ commits' = IF left = {} THEN commits
                               ELSE Append(commits, [paths |-> left, plan |-> p, kind |-> "recovered"])
                 /\ staged' = staged \ left
                 /\ notes' = notes \ {p}
                 /\ UNCHANGED pc
  /\ UNCHANGED <<tree, lock, cur, crashes, clean>>

Note(w) ==
  /\ pc[w] = "note"
  /\ notes' = IF Mutant = "NoteAfterPublish" THEN notes ELSE notes \cup {Mine(w)}
  /\ pc' = [pc EXCEPT ![w] = "pub1"]
  /\ UNCHANGED <<tree, staged, commits, lock, cur, crashes, clean>>

Publish(w, k) ==
  /\ pc[w] = (IF k = 1 THEN "pub1" ELSE "pub2")
  /\ tree' = tree \cup {<<Mine(w), k>>}
  /\ pc' = [pc EXCEPT ![w] = IF k = 1 THEN "pub2" ELSE "stage"]
  /\ notes' = IF k = 2 /\ Mutant = "NoteAfterPublish" THEN notes \cup {Mine(w)} ELSE notes
  /\ UNCHANGED <<staged, commits, lock, cur, crashes, clean>>

Stage(w) ==
  /\ pc[w] = "stage"
  /\ staged' = staged \cup (IF Mutant \in {"AddAll", "NoLockAddAll"} THEN Dirty ELSE PathsOf(Mine(w)))
  /\ notes' = IF Mutant = "UnnoteFirst" THEN notes \ {Mine(w)} ELSE notes
  /\ pc' = [pc EXCEPT ![w] = "commit"]
  /\ UNCHANGED <<tree, commits, lock, cur, crashes, clean>>

Commit(w) ==
  /\ pc[w] = "commit"
  /\ LET whole == Mutant \in {"AddAll", "CommitIndex", "NoLockAddAll"}
         paths == IF whole THEN staged ELSE PathsOf(Mine(w))
     IN /\ commits' = Append(commits, [paths |-> paths, plan |-> Mine(w), kind |-> "verb"])
        /\ staged' = staged \ paths
  /\ pc' = [pc EXCEPT ![w] = "unnote"]
  /\ UNCHANGED <<tree, notes, lock, cur, crashes, clean>>

Unnote(w) ==
  /\ pc[w] = "unnote"
  /\ notes' = notes \ {Mine(w)}
  /\ pc' = [pc EXCEPT ![w] = "unlock"]
  /\ UNCHANGED <<tree, staged, commits, lock, cur, crashes, clean>>

Leave(w, ok) ==
  /\ lock' = IF lock = w THEN "none" ELSE lock
  /\ pc' = [pc EXCEPT ![w] = "idle"]
  /\ cur' = [cur EXCEPT ![w] = @ + 1]
  /\ clean' = ok

Unlock(w) ==
  /\ pc[w] = "unlock" /\ Leave(w, TRUE)
  /\ UNCHANGED <<tree, staged, commits, notes, crashes>>

\* The commit cannot be made now: written, noted, not committed.
GiveUp(w) ==
  /\ pc[w] \in {"stage", "commit"} /\ Leave(w, FALSE)
  /\ UNCHANGED <<tree, staged, commits, notes, crashes>>

Crash(w) ==
  /\ pc[w] \notin {"idle"} /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1 /\ Leave(w, FALSE)
  /\ UNCHANGED <<tree, staged, commits, notes>>

Next ==
  \E w \in Writers :
    \/ Take(w) \/ Recover(w) \/ Note(w) \/ Publish(w, 1) \/ Publish(w, 2)
    \/ Stage(w) \/ Commit(w) \/ Unnote(w) \/ Unlock(w) \/ GiveUp(w) \/ Crash(w)

Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ tree \subseteq PlanPaths /\ staged \subseteq PlanPaths \cup Op
  /\ notes \subseteq Plans /\ lock \in Writers \cup {"none"}
  /\ crashes \in 0..MaxCrashes /\ clean \in BOOLEAN
  /\ \A i \in 1..Len(commits) : commits[i].kind \in {"verb", "recovered"}

\* A commit holds paths of one plan and of nothing else; a verb's own
\* commit holds all of them.
CommitHoldsOnePlan ==
  \A i \in 1..Len(commits) :
    /\ commits[i].paths \subseteq PathsOf(commits[i].plan)
    /\ commits[i].kind = "verb" => commits[i].paths = PathsOf(commits[i].plan)

\* What the operator staged is still staged, and neither that nor the open
\* edit was committed by Writfold.
OperatorKept ==
  /\ Os \in staged
  /\ \A i \in 1..Len(commits) : commits[i].paths \cap Op = {}

\* A published file that is not committed is named in a note.
NothingLeftUnnoted == \A x \in tree \ Committed : x[1] \in notes

\* After a verb that made its commit, nothing of Writfold's is uncommitted.
CleanAfterVerb ==
  (clean /\ lock = "none" /\ \A w \in Writers : pc[w] = "idle")
    => notes = {} /\ tree \subseteq Committed /\ staged = {Os}

\* No path is committed twice.
CommittedOnce ==
  \A i, j \in 1..Len(commits) : i /= j => commits[i].paths \cap commits[j].paths = {}

Safety == CommitHoldsOnePlan /\ OperatorKept /\ NothingLeftUnnoted /\ CleanAfterVerb /\ CommittedOnce

\* Probe: a plan interrupted between its two files is committed as the
\* part it published. Expected: a counterexample.
NoPartCommitted == \A i \in 1..Len(commits) : commits[i].paths = PathsOf(commits[i].plan)
=============================================================================
