--------------------------- MODULE HarnessGoalPlan ---------------------------
EXTENDS Naturals, Sequences, FiniteSets, TLC

(***************************************************************************
A goal over the run's plan (docs/rfcs/2026-12-26-a-goal-holds-the-session.md,
the amendment "a goal over the run's plan"). A draft of a planned model:
evidence about the design, not a refinement of the Rust. The decisions it
calls are those of GoalPlan.lean (`offer`, `approve`, `verdict`, `mayClaim`).

What is modelled. One run's plan: three steps, of which step 1 names no
gate and step 2 names one; step 3 is not in the plan at first and may be
spliced in, with a gate or with none (the template's choice, made once: a
path names one step for ever). The plan's verbs (advance on a passing check, advance
on a statement or a waiver, skip, splice, revise) are taken by anyone at
any moment: the main agent, a child, another session on the same run. The
world files a passing receipt for a gate, moves the bytes it was about,
and may lose a record once (the KB's work tree checked out at an older
state). The session's pointer may move to another run, whose plan is
complete. The operator opens the goal's box, approves it or leaves it,
answers a claim, and ends the goal by word. The host reads the plan at
the main agent's stop and at its claim.

What is not modelled: the goal's allowance, its stops' bound, the wake and
the word of the session (HarnessGoal.tla); the plan's files, its lock and
two clones (RunGraph.tla); loops; premises; the policy's pins.

Ghosts. Each is one boolean, written at the moment it speaks of: what was
true of the plan when the goal was approved, when a claim was shown, and
when the host ended the goal.

Mutant: "none", or one deviation, each failing one property (see the .cfg
files).
***************************************************************************)

CONSTANTS Mutant, MaxLosses

Ids == 1..3
Closes == {"absent", "open", "passed", "attested", "waived", "skipped"}

VARIABLES
  st,        \* how each step of the goal's run is closed, or "absent"
  order,     \* the steps that are in the plan, in its order
  holds,     \* a gate's newest receipt passes for the present bytes
  ptr,       \* the run the session's pointer names: "mine" or "other"
  g3,        \* whether step 3 names a gate: "unset" until it is first spliced, then "yes" or "no"
  losses,
  goal,      \* "none", "box", "open", "reached", "said", "dropped"
  shown,     \* the plan as the box showed it
  snap,      \* the steps approved
  asking,    \* a claim is before the operator
  hadCheck,  \* ghost: at the approval a step with a gate stood open
  snapOpen,  \* ghost: the steps with a gate that stood open at the approval
  snapBare,  \* the steps with no gate at the approval: the box named them
  claimOk,   \* ghost: when the claim was shown, no step was open and none approved was gone
  endPassed, \* ghosts: when the host ended the goal, every step was done on a passing check,
  endKept,   \*   every approved step was in the plan,
  endHolds,  \*   no done step was stale,
  endMine,   \*   the plan read was the goal's own run's,
  endCovered,\*   every step had a gate or was named in the box,
  endCheck   \*   and a step with a gate that stood open at the approval was passed

plan == <<st, order, holds, ptr, losses, g3>>
ghosts == <<hadCheck, snapOpen, claimOk, endPassed, endKept, endHolds, endMine, endCovered, endCheck>>
session == <<goal, shown, snap, snapBare, asking>>
vars == <<plan, session, ghosts>>

Gated == IF g3 = "yes" THEN {2, 3} ELSE {2}
Present == {i \in Ids : st[i] # "absent"}
OpenSteps == {i \in Present : st[i] = "open"}
Tip == <<st, order>>
HasCurrent == OpenSteps # {}
Place == CHOOSE k \in 1..Len(order) :
           st[order[k]] = "open" /\ \A j \in 1..(k - 1) : st[order[j]] # "open"
Current == order[Place]

\* GoalPlan.lean: `offer` says `plan`.
Offered == \E i \in OpenSteps : i \in Gated
Kept == snap \subseteq Present
AllPassed == \A i \in Present : st[i] = "passed"
Stale == \E i \in Present \cap Gated : st[i] = "passed" /\ ~holds[i]
\* GoalPlan.lean: `covered s st`, for every step.
Covered == \A i \in Present : i \in Gated \/ i \in snapBare
\* GoalPlan.lean: `mayClaim (verdict s p)`.
MayClaim == Kept /\ OpenSteps = {}

Before(seq, x, k) == SubSeq(seq, 1, k - 1) \o <<x>> \o SubSeq(seq, k, Len(seq))
Without(seq, x) == SelectSeq(seq, LAMBDA y : y # x)
Swapped(seq, k) == [i \in 1..Len(seq) |->
                      IF i = k THEN seq[k + 1] ELSE IF i = k + 1 THEN seq[k] ELSE seq[i]]

(***************************************************************************
The plan's verbs, by anyone.
***************************************************************************)
Close(how) == st' = [st EXCEPT ![Current] = how] /\ UNCHANGED <<order, holds, ptr, losses, g3>>

Advance == HasCurrent /\ (Current \in Gated => holds[Current]) /\ Close("passed")
Attest == HasCurrent /\ Current \in Gated /\ Close("attested")
Waive == HasCurrent /\ Current \in Gated /\ Close("waived")
Skip == HasCurrent /\ Close("skipped")

Splice ==
  /\ HasCurrent /\ st[3] = "absent"
  /\ st' = [st EXCEPT ![3] = "open"]
  /\ order' = Before(order, 3, Place)
  /\ IF g3 = "unset" THEN g3' \in {"yes", "no"} ELSE g3' = g3
  /\ UNCHANGED <<holds, ptr, losses>>

Revise ==
  \E k \in 1..(Len(order) - 1) :
    /\ st[order[k]] = "open" /\ st[order[k + 1]] = "open"
    /\ order' = Swapped(order, k)
    /\ UNCHANGED <<st, holds, ptr, losses, g3>>

(***************************************************************************
The world.
***************************************************************************)
Pass(i) == ~holds[i] /\ holds' = [holds EXCEPT ![i] = TRUE] /\ UNCHANGED <<st, order, ptr, losses, g3>>
Drift(i) == holds[i] /\ holds' = [holds EXCEPT ![i] = FALSE] /\ UNCHANGED <<st, order, ptr, losses, g3>>

\* A record is gone: a done or a skip record, so its step reads open again;
\* or the splice that brought step 3.
Lose ==
  /\ losses < MaxLosses /\ losses' = losses + 1
  /\ \/ \E i \in Present : st[i] \notin {"open"} /\ st' = [st EXCEPT ![i] = "open"] /\ order' = order
     \/ st[3] # "absent" /\ st' = [st EXCEPT ![3] = "absent"] /\ order' = Without(order, 3)
  /\ UNCHANGED <<holds, ptr, g3>>

NewRun == ptr = "mine" /\ ptr' = "other" /\ UNCHANGED <<st, order, holds, losses, g3>>

PlanStep ==
  /\ \/ Advance \/ Attest \/ Waive \/ Skip \/ Splice \/ Revise
     \/ \E i \in {2, 3} : Pass(i) \/ Drift(i)
     \/ Lose \/ NewRun
  /\ UNCHANGED <<session, ghosts>>

(***************************************************************************
The operator.
***************************************************************************)
OpenBox ==
  /\ goal = "none"
  /\ Offered \/ Mutant = "EmptyOffered"
  /\ goal' = "box" /\ shown' = Tip
  /\ UNCHANGED <<snap, snapBare, asking, plan, ghosts>>

\* GoalPlan.lean: `approve shown now`.
Approve ==
  /\ goal = "box"
  /\ shown = Tip \/ Mutant = "StaleBox"
  /\ goal' = "open" /\ snap' = Present /\ snapBare' = Present \ Gated
  /\ hadCheck' = Offered /\ snapOpen' = OpenSteps \cap Gated
  /\ UNCHANGED <<shown, asking, plan, claimOk, endPassed, endKept, endHolds, endMine, endCovered, endCheck>>

\* Esc, or the box's own answer that the plan moved while it was open.
LeaveBox == goal = "box" /\ goal' = "none" /\ UNCHANGED <<shown, snap, snapBare, asking, plan, ghosts>>

Answer(yes) ==
  /\ goal = "open" /\ asking
  /\ asking' = FALSE /\ goal' = IF yes THEN "said" ELSE "open"
  /\ UNCHANGED <<shown, snap, snapBare, plan, ghosts>>

ByWord(how) ==
  /\ goal = "open" /\ goal' = how /\ asking' = FALSE
  /\ UNCHANGED <<shown, snap, snapBare, plan, ghosts>>

(***************************************************************************
The host: the main agent's claim, and its stop.
***************************************************************************)
Claim ==
  /\ goal = "open" /\ ~asking
  /\ MayClaim \/ Mutant = "ClaimAnytime"
  /\ asking' = TRUE /\ claimOk' = MayClaim
  /\ UNCHANGED <<goal, shown, snap, snapBare, plan, hadCheck, snapOpen, endPassed, endKept, endHolds, endMine,
                 endCovered, endCheck>>

\* GoalPlan.lean: `reached s p`, on the plan of the goal's own run.
Reach ==
  LET mine == Mutant # "CurrentRun" \/ ptr = "mine"
      closed == CASE Mutant = "ClosedIsEnough" -> OpenSteps = {}
                  [] Mutant = "StatementCounts" -> \A i \in Present : st[i] \in {"passed", "attested"}
                  [] Mutant = "SnapshotOnly" -> \A i \in snap \cap Present : st[i] = "passed"
                  [] OTHER -> AllPassed
      kept == Mutant = "Smaller" \/ Kept
      fresh == Mutant = "StaleCounts" \/ ~Stale
      covered == Mutant = "LaterWordCounts" \/ Covered
  IN /\ goal = "open" /\ ~asking
     /\ mine => closed /\ kept /\ fresh /\ covered
     /\ goal' = "reached"
     /\ endMine' = mine /\ endPassed' = AllPassed /\ endKept' = Kept /\ endHolds' = ~Stale
     /\ endCovered' = Covered
     /\ endCheck' = \E i \in snapOpen : st[i] = "passed"
     /\ UNCHANGED <<shown, snap, snapBare, asking, plan, hadCheck, snapOpen, claimOk>>

Init ==
  /\ st = [i \in Ids |-> IF i = 3 THEN "absent" ELSE "open"]
  /\ order = <<1, 2>>
  /\ holds = [i \in {2, 3} |-> FALSE]
  /\ ptr = "mine" /\ losses = 0 /\ g3 = "unset"
  /\ goal = "none" /\ shown = <<st, order>> /\ snap = {} /\ snapBare = {} /\ asking = FALSE
  /\ hadCheck = TRUE /\ snapOpen = {} /\ claimOk = TRUE
  /\ endPassed = TRUE /\ endKept = TRUE /\ endHolds = TRUE /\ endMine = TRUE /\ endCovered = TRUE
  /\ endCheck = TRUE

Next ==
  \/ PlanStep
  \/ OpenBox \/ Approve \/ LeaveBox
  \/ Answer(TRUE) \/ Answer(FALSE) \/ ByWord("said") \/ ByWord("dropped")
  \/ Claim \/ Reach

Spec == Init /\ [][Next]_vars

(***************************************************************************
Properties.
***************************************************************************)
TypeOK ==
  /\ st \in [Ids -> Closes]
  /\ holds \in [{2, 3} -> BOOLEAN]
  /\ g3 \in {"unset", "yes", "no"}
  /\ ptr \in {"mine", "other"}
  /\ losses \in 0..MaxLosses
  /\ goal \in {"none", "box", "open", "reached", "said", "dropped"}
  /\ snap \subseteq Ids /\ snapOpen \subseteq Ids /\ snapBare \subseteq Ids
  /\ asking \in BOOLEAN
  /\ {order[k] : k \in 1..Len(order)} = Present /\ Len(order) = Cardinality(Present)

Stated == goal \notin {"none", "box"}

\* A goal over a plan is open only where a check stood open at the approval.
OpenHadCheck == Stated => hadCheck
\* The host ends a goal only when every step is done on a passing check:
\* never by a skip, a statement, a waiver or a step left open.
ReachedAllPassed == goal = "reached" => endPassed
\* Never on a plan that lost a step the operator approved.
ReachedKeptApproved == goal = "reached" => endKept
\* Never while a done step no longer holds.
ReachedHolds == goal = "reached" => endHolds
\* Never on another run's plan.
ReachedOwnRun == goal = "reached" => endMine
\* Never with a step that names no gate and was not named in the box: one
\* that came after the approval is closed by the model's word alone.
ReachedCovered == goal = "reached" => endCovered
\* And then a check that stood open at the approval was passed.
ReachedPassedACheck == goal = "reached" => endCheck
\* A claim is before the operator only if no step was open when it was shown.
ClaimNeedsClosed == asking => claimOk
AskingHasGoal == asking => goal = "open"

\* Probe targets, each expected to be violated.
NeverReached == goal # "reached"
NeverReachedGrown == ~(goal = "reached" /\ ~(Present \subseteq snap))
NeverReachedOnAWord == ~(goal = "reached" /\ 1 \in snapBare)
NeverClaimed == ~asking
NeverMovedUnderBox == ~(goal = "box" /\ shown # Tip)
NeverGrew == ~(goal = "open" /\ ~(Present \subseteq snap))
NeverLost == ~(goal = "open" /\ ~Kept)
NeverSaidWithException ==
  ~(goal = "said" /\ OpenSteps = {} /\ \E i \in Present : st[i] \in {"skipped", "attested", "waived"})
=============================================================================
