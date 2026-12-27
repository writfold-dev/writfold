------------------------------ MODULE KbCommit ------------------------------
EXTENDS Naturals, Sequences, FiniteSets, TLC

(***************************************************************************
A write verb that commits what it wrote (RFC 2026-12-26
many-writers-one-kb, slice one; issue #1724). bounded.toml names the code
it stands for (crates/writfold-kb/src/write/commit) and the tests that hold
it there. The code keeps two things the model does not have: a plan not
committed on a detached HEAD or an open merge waits (GiveUp before the
build), and a commit that lands on a detached HEAD is kept under a ref.

The KB has a repository of its own and says `commit = "each-write"`.
Writers share one clone. A write verb takes the KB write lock and then:

  recover  what earlier verbs left (a note per plan under the Git
           directory), one plan at a time, by the steps below
  note     its own plan: the paths, and whether Git may commit them here
  publish  the plan's two files, one after the other (the write protocol
           of spec/KbWrite.tla, not modelled again)
  build    the commit, on an index of its own: nothing shared is touched
  index    the shared index gets the plan's entries
  ref      the branch moves to the commit, if it still is where the
           commit was built
  unnote, unlock

The operator has one entry staged (`os`), one open edit (`oe`), and a
staged change to a path one plan writes (`Theirs`: a staged removal or
rename of a path we create). At any moment the operator may commit the
index as it is (OperatorCommit): no lock of ours holds a person's Git.

A plan with a path that is also theirs is written and never committed by
Writfold. A plan cut between its two files stays cut: after a stop nobody
writes the rest. What was written of it, a prefix in the plan's order, is
committed by the next verb, and that commit says it is a part of an
unfinished write.

Crash. A writer dies between any two steps (at most MaxCrashes): the lock
is released, its files and its note stay, and so does the shared index.
GiveUp: the commit cannot be made (signing does not answer, the index is
held by another Git, the branch moved): before the index step nothing
shared was touched; after it the verb takes its entries out again.

Mutants (one deviation each; see the .cfg files):
  StageFirst        the shared index first, the commit after: the first
                    draft of this design (`git add`, then `git commit`)
  NoLook            a path that is also theirs is committed
  PartUnmarked      the part of a cut plan is committed with the words of
                    a whole write
  PartFinished      the next verb writes the rest of a cut plan
  AddAll            stage every dirty path, as `git add -A` does
  CommitIndex       commit the whole index, as `git commit` without paths
  NoteAfterPublish  the note is written after the files
  UnnoteFirst       the note is removed before the branch moves
  NoRecovery        a verb does not commit what earlier verbs left
  NoLockAddAll      no lock, `git add -A`, `git commit`: writers today
  NoCas             the branch is moved wherever it is, not from the tip
                    the commit was built on

Trusted: a published file is durable (KbWrite); `git update-ref NEW OLD`
moves the branch or does not. Not modelled: the bytes of a file (a note
holds each path's digest, and a path whose bytes changed since is left),
a second branch (the note holds the branch), an ignored path or one in
another repository (noted as not Git's to commit here, like `Theirs`),
push, fetch, merge, a second clone (KbUnion).
***************************************************************************)
CONSTANTS MaxCrashes, MaxPlans, MaxOp, Mutant

Writers == {"w1", "w2"}
Plans == Writers \X (1..MaxPlans)
PathsOf(p) == {<<p, 1>>, <<p, 2>>}
PlanPaths == UNION {PathsOf(p) : p \in Plans}
\* The operator's two paths, shaped as plan paths so that they compare.
Os == <<<<"operator", 0>>, 1>>
Oe == <<<<"operator", 0>>, 2>>
Op == {Os, Oe}
\* A path of the first plan that the operator has a staged change to.
Theirs == {<<<<"w1", 1>>, 2>>}
Ours == PlanPaths \ Theirs
None == <<"none", 0>>

VARIABLES
  tree,     \* plan paths published in the work tree
  staged,   \* entries of the shared index that differ from HEAD
  commits,  \* every commit, in order: Writfold's and the operator's
  notes,    \* plans noted as written and not committed
  left,     \* noted plans Writfold will not commit: cut, or also theirs
  win,      \* plans whose entries are in the shared index, branch not moved
  cwin,     \* of those, the ones whose writer died there
  lock, pc, cur, job, gave, crashes, ops,
  clean,    \* the last verb to leave had nothing it gave up
  written,  \* what each verb published of its own plan
  base      \* writer -> the branch's tip its commit was built on

vars == <<tree, staged, commits, notes, left, win, cwin, lock, pc, cur, job, gave, crashes, ops, clean, written, base>>

Committed == (UNION {commits[i].paths : i \in 1..Len(commits)}) \cap Ours
Dirty == (tree \ Committed) \cup {Oe}
Locked == Mutant /= "NoLockAddAll"
Mine(w) == <<w, cur[w]>>
Whole(p) == PathsOf(p) \subseteq tree
AlsoTheirs(p) == PathsOf(p) \cap Theirs /= {}
Held(p) == Mutant /= "NoLook" /\ AlsoTheirs(p)
JobPaths(w) == PathsOf(job[w]) \cap tree
Sweeps == Mutant \in {"AddAll", "NoLockAddAll"}
TakesIndex == Mutant \in {"AddAll", "CommitIndex", "NoLockAddAll"}

Init ==
  /\ tree = {} /\ staged = {Os} \cup Theirs /\ commits = <<>> /\ notes = {} /\ left = {}
  /\ win = {} /\ cwin = {} /\ lock = "none" /\ pc = [w \in Writers |-> "idle"]
  /\ cur = [w \in Writers |-> 1] /\ job = [w \in Writers |-> None]
  /\ gave = [w \in Writers |-> FALSE] /\ crashes = 0 /\ ops = 0 /\ clean = TRUE /\ written = {}
  /\ base = [w \in Writers |-> 0]

Take(w) ==
  /\ pc[w] = "idle" /\ cur[w] <= MaxPlans
  /\ ~Locked \/ lock = "none"
  /\ lock' = IF Locked THEN w ELSE lock
  /\ pc' = [pc EXCEPT ![w] = "recover"]
  /\ UNCHANGED <<tree, staged, commits, notes, left, win, cwin, cur, job, gave, crashes, ops, clean, written, base>>

\* What earlier verbs left, one plan at a time. A plan already in HEAD
\* loses its note; what was written of a plan, whole or the part before a
\* stop, is committed by the steps a verb's own plan takes. Nothing is
\* written here (the mutant PartFinished writes the rest).
Recover(w) ==
  /\ pc[w] = "recover"
  /\ LET todo == IF Mutant \in {"NoRecovery", "NoLockAddAll"} THEN {} ELSE notes \ left
     IN IF todo = {}
          THEN /\ pc' = [pc EXCEPT ![w] = "note"]
               /\ UNCHANGED <<notes, left, job, win, cwin>>
          ELSE \E p \in todo :
                 IF PathsOf(p) \cap Ours \subseteq Committed
                   THEN /\ notes' = notes \ {p}
                        /\ win' = win \ {p} /\ cwin' = cwin \ {p}
                        /\ UNCHANGED <<left, job, pc>>
                   ELSE /\ job' = [job EXCEPT ![w] = p]
                        /\ pc' = [pc EXCEPT ![w] = IF Mutant = "StageFirst" THEN "index" ELSE "build"]
                        /\ UNCHANGED <<notes, left, win, cwin>>
  /\ tree' = IF Mutant = "PartFinished" /\ job'[w] /= None THEN tree \cup PathsOf(job'[w]) ELSE tree
  /\ UNCHANGED <<staged, commits, lock, cur, gave, crashes, ops, clean, written, base>>

\* The verb's own plan: noted before a file is written, and looked at:
\* a path with a staged change of the operator's is not ours to commit.
Note(w) ==
  /\ pc[w] = "note"
  /\ notes' = IF Mutant = "NoteAfterPublish" THEN notes ELSE notes \cup {Mine(w)}
  /\ left' = IF Held(Mine(w)) THEN left \cup {Mine(w)} ELSE left
  /\ job' = [job EXCEPT ![w] = Mine(w)]
  /\ pc' = [pc EXCEPT ![w] = "pub1"]
  /\ UNCHANGED <<tree, staged, commits, win, cwin, lock, cur, gave, crashes, ops, clean, written, base>>

Publish(w, k) ==
  /\ pc[w] = (IF k = 1 THEN "pub1" ELSE "pub2")
  /\ tree' = tree \cup {<<Mine(w), k>>}
  /\ written' = written \cup {<<Mine(w), k>>}
  /\ pc' = [pc EXCEPT ![w] = IF k = 1 THEN "pub2"
                             ELSE IF Mine(w) \in left THEN "unlock"
                             ELSE IF Mutant = "StageFirst" THEN "index" ELSE "build"]
  /\ notes' = IF k = 2 /\ Mutant = "NoteAfterPublish" THEN notes \cup {Mine(w)} ELSE notes
  /\ UNCHANGED <<staged, commits, left, win, cwin, lock, cur, job, gave, crashes, ops, clean, base>>

\* The commit object, built on an index of Writfold's own. Private.
Build(w) ==
  /\ pc[w] = "build"
  /\ pc' = [pc EXCEPT ![w] = IF Mutant = "StageFirst" \/ job[w] \in win THEN "ref" ELSE "index"]
  /\ base' = [base EXCEPT ![w] = Len(commits)]
  /\ UNCHANGED <<tree, staged, commits, notes, left, win, cwin, lock, cur, job, gave, crashes, ops, clean, written>>

\* The shared index gets the plan's entries.
Index(w) ==
  /\ pc[w] = "index"
  /\ staged' = staged \cup (IF Sweeps THEN Dirty ELSE JobPaths(w) \ Committed)
  /\ win' = win \cup {job[w]}
  /\ notes' = IF Mutant = "UnnoteFirst" THEN notes \ {job[w]} ELSE notes
  /\ pc' = [pc EXCEPT ![w] = IF Mutant = "StageFirst" THEN "build" ELSE "ref"]
  /\ UNCHANGED <<tree, commits, left, cwin, lock, cur, job, gave, crashes, ops, clean, written, base>>

\* The branch moves, if it still is where the commit was built. If the
\* operator's commit took the entries meanwhile, the files are in HEAD and
\* there is nothing to commit. If the branch moved otherwise, nothing
\* moves and the commit is built again on the new tip (the mutant NoCas
\* moves it all the same).
Ref(w) ==
  /\ pc[w] = "ref"
  /\ LET paths == IF TakesIndex THEN staged ELSE JobPaths(w)
         taken == ~TakesIndex /\ (paths \ Theirs) \subseteq Committed
         moved == Len(commits) /= base[w] /\ Mutant \notin {"NoCas", "NoLockAddAll"}
     IN IF taken
          THEN /\ staged' = staged \ paths /\ win' = win \ {job[w]} /\ cwin' = cwin \ {job[w]}
               /\ pc' = [pc EXCEPT ![w] = "unnote"] /\ UNCHANGED commits
          ELSE IF moved
            THEN /\ pc' = [pc EXCEPT ![w] = "build"] /\ UNCHANGED <<staged, win, cwin, commits>>
            ELSE /\ commits' = Append(commits, [paths |-> paths, plan |-> job[w], win |-> FALSE,
                                                 part |-> Mutant /= "PartUnmarked" /\ ~Whole(job[w]),
                                                 on |-> base[w],
                                                 kind |-> IF job[w] = Mine(w) THEN "verb" ELSE "recovered"])
                 /\ staged' = staged \ paths /\ win' = win \ {job[w]} /\ cwin' = cwin \ {job[w]}
                 /\ pc' = [pc EXCEPT ![w] = "unnote"]
  /\ UNCHANGED <<tree, notes, left, lock, cur, job, gave, crashes, ops, clean, written, base>>

Unnote(w) ==
  /\ pc[w] = "unnote"
  /\ notes' = notes \ {job[w]}
  /\ IF job[w] = Mine(w)
       THEN pc' = [pc EXCEPT ![w] = "unlock"] /\ UNCHANGED job
       ELSE pc' = [pc EXCEPT ![w] = "recover"] /\ job' = [job EXCEPT ![w] = None]
  /\ UNCHANGED <<tree, staged, commits, left, win, cwin, lock, cur, gave, crashes, ops, clean, written, base>>

Leave(w, ok) ==
  /\ lock' = IF lock = w THEN "none" ELSE lock
  /\ pc' = [pc EXCEPT ![w] = "idle"]
  /\ cur' = [cur EXCEPT ![w] = @ + 1]
  /\ job' = [job EXCEPT ![w] = None]
  /\ gave' = [gave EXCEPT ![w] = FALSE]
  /\ clean' = ok

Unlock(w) ==
  /\ pc[w] = "unlock" /\ Leave(w, ~gave[w])
  /\ UNCHANGED <<tree, staged, commits, notes, left, win, cwin, crashes, ops, written, base>>

\* The commit cannot be made now. Before the index step nothing shared
\* was touched. After it the verb takes its entries out again, in a step
\* of its own: the operator may commit, and the verb may die, between the
\* refusal and that step. The plan stays written and noted. A recovery
\* that gives up lets the verb go on with its own plan.
Go(w) ==
  IF job[w] = Mine(w)
    THEN Leave(w, FALSE)
    ELSE /\ pc' = [pc EXCEPT ![w] = "note"]
         /\ job' = [job EXCEPT ![w] = None]
         /\ gave' = [gave EXCEPT ![w] = TRUE]
         /\ UNCHANGED <<lock, cur, clean>>

GiveUp(w) ==
  /\ pc[w] \in {"build", "index", "ref"}
  /\ IF job[w] \in win /\ Mutant /= "StageFirst"
       THEN /\ pc' = [pc EXCEPT ![w] = "unstage"]
            /\ UNCHANGED <<lock, cur, job, gave, clean>>
       ELSE Go(w)
  /\ UNCHANGED <<tree, staged, commits, notes, left, win, cwin, crashes, ops, written, base>>

Unstage(w) ==
  /\ pc[w] = "unstage"
  /\ staged' = staged \ (JobPaths(w) \ Theirs) /\ win' = win \ {job[w]}
  /\ Go(w)
  /\ UNCHANGED <<tree, commits, notes, left, cwin, crashes, ops, written, base>>

Crash(w) ==
  /\ pc[w] \notin {"idle"} /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ cwin' = IF job[w] \in win THEN cwin \cup {job[w]} ELSE cwin
  /\ Leave(w, FALSE)
  /\ UNCHANGED <<tree, staged, commits, notes, left, win, ops, written, base>>

\* The operator commits the index as it is, at any moment.
OperatorCommit ==
  /\ staged /= {} /\ ops < MaxOp
  /\ commits' = Append(commits, [paths |-> staged, plan |-> None, win |-> win /= {}, part |-> FALSE, on |-> Len(commits), kind |-> "operator"])
  /\ staged' = {} /\ ops' = ops + 1
  /\ UNCHANGED <<tree, notes, left, win, cwin, lock, pc, cur, job, gave, crashes, clean, written, base>>

Next ==
  \/ OperatorCommit
  \/ \E w \in Writers :
       \/ Take(w) \/ Recover(w) \/ Note(w) \/ Publish(w, 1) \/ Publish(w, 2)
       \/ Build(w) \/ Index(w) \/ Ref(w) \/ Unnote(w) \/ Unlock(w) \/ GiveUp(w) \/ Unstage(w) \/ Crash(w)

Spec == Init /\ [][Next]_vars

Writ(i) == commits[i].kind /= "operator"

TypeOK ==
  /\ tree \subseteq PlanPaths /\ staged \subseteq PlanPaths \cup Op
  /\ notes \subseteq Plans /\ left \subseteq Plans /\ win \subseteq Plans /\ cwin \subseteq Plans
  /\ lock \in Writers \cup {"none"}
  /\ crashes \in 0..MaxCrashes /\ ops \in 0..MaxOp /\ clean \in BOOLEAN
  /\ \A i \in 1..Len(commits) : commits[i].kind \in {"verb", "recovered", "operator"}

\* A commit of Writfold's holds files of one plan and nothing else: all
\* of it, or the files before a stop, and then it says so. Only a
\* recovery commits a part.
Prefix(c) == c.paths = PathsOf(c.plan) \/ c.paths = {<<c.plan, 1>>}
CommitHoldsOnePlan ==
  \A i \in 1..Len(commits) : Writ(i) =>
    /\ Prefix(commits[i])
    /\ commits[i].part = (commits[i].paths /= PathsOf(commits[i].plan))
    /\ commits[i].part => commits[i].kind = "recovered"

\* After a stop nobody writes the rest: a file is in the work tree only
\* by the verb whose plan it is.
NothingWrittenLater == tree = written

\* No commit of Writfold's holds a path of the operator's, and what the
\* operator staged is still staged until the operator commits it.
OperatorKept ==
  /\ \A i \in 1..Len(commits) : Writ(i) => commits[i].paths \cap (Op \cup Theirs) = {}
  /\ \A x \in {Os} \cup Theirs :
       x \in staged \/ \E i \in 1..Len(commits) : ~Writ(i) /\ x \in commits[i].paths

\* An entry of ours is in the shared index only between the index step
\* and the ref step of a verb that is alive, or of one that died there;
\* never after a give-up. So an operator's commit takes a file of ours
\* only in that window.
IndexOnlyInWindow ==
  /\ staged \cap Ours \subseteq UNION {PathsOf(p) : p \in win}
  /\ win \subseteq {job[w] : w \in Writers} \cup cwin
  /\ \A i \in 1..Len(commits) : (~Writ(i) /\ commits[i].paths \cap Ours /= {}) => commits[i].win

\* A published file that is not committed is named in a note.
NothingLeftUnnoted == \A x \in tree \ Committed : x[1] \in notes

\* After a verb that gave nothing up, what is uncommitted is a plan that
\* is also theirs, and nothing of ours is in the shared index.
CleanAfterVerb ==
  (clean /\ lock = "none" /\ \A w \in Writers : pc[w] = "idle")
    => /\ notes \subseteq left /\ win = {} /\ staged \cap Ours = {}
       /\ tree \ Committed \subseteq UNION {PathsOf(p) : p \in left}

\* Only a plan that is also theirs is left.
LeftIsTrue == \A p \in left : AlsoTheirs(p)

\* A commit of Writfold's stands on the tip it was built on: the branch
\* moves by compare-and-swap.
BuiltOnTip == \A i \in 1..Len(commits) : commits[i].on = i - 1

\* No file of ours is committed twice.
CommittedOnce ==
  \A i, j \in 1..Len(commits) : i /= j => commits[i].paths \cap commits[j].paths \cap Ours = {}

Safety == /\ CommitHoldsOnePlan /\ NothingWrittenLater /\ OperatorKept /\ IndexOnlyInWindow /\ NothingLeftUnnoted
          /\ CleanAfterVerb /\ LeftIsTrue /\ CommittedOnce /\ BuiltOnTip

\* Probe: the operator's commit takes a file of ours (in the window).
\* Expected: a counterexample.
OperatorNeverTakesOurs == \A i \in 1..Len(commits) : ~Writ(i) => commits[i].paths \cap Ours = {}

\* Probe: a plan is left for good. Expected: a counterexample.
NothingLeft == left = {}

\* Probe: a part of a cut plan is committed. Expected: a counterexample.
NoPartCommitted == \A i \in 1..Len(commits) : ~commits[i].part
=============================================================================
