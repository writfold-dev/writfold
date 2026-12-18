import Calculus.Admit
/-!
# Core's policy at the harness's sites (#483, #466, #472;
docs/rfcs/2026-12-18-harness-direction.md)

What the harness asks Core at a site, and nothing it decides alone: a site
is judged under a closed posture and only while the policy pinned at
session start is still in force; a refusal repeated for the same thing
becomes a question to the operator and never a pass; a prerequisite the
host can satisfy is satisfied at most once per call; and a flow's rules
can only add refusals to the rules written by hand.
-/
namespace Calculus.SitePolicy

open Calculus

/-- A harness site's decision: denied when the pinned policy is not the
one in force (or could not be read), otherwise the site under the stricter
of a closed posture and the KB's. -/
def judge (pin : Tri) (kb : Posture) (b : Basis) : Decision :=
  if pin = .yes then Site.decide b (Posture.stricter .deny kb) else .deny

/-- The KB's posture never loosens a harness site: it is closed. -/
theorem judge_closed (pin : Tri) (kb : Posture) (b : Basis) :
    judge pin kb b = if pin = .yes then Site.decide b .deny else .deny := by
  cases kb <;> rfl

/-- A harness site passes exactly when its policy is the pinned one and
the site passed (no rules, no match or a judged pass). -/
theorem judge_pass_iff (pin : Tri) (kb : Posture) (b : Basis) :
    judge pin kb b = .pass ↔ pin = .yes ∧ Passing b := by
  rw [judge_closed]
  have h := closed_pass_iff b .deny (by decide)
  by_cases hp : pin = .yes <;> simp [hp, Passing] at h ⊢
  exact h

/-- A policy that moved, or could not be read, stops every call. -/
theorem pin_moved_denies (pin : Tri) (kb : Posture) (b : Basis) (h : pin ≠ .yes) :
    judge pin kb b = .deny := by
  simp [judge, h]

/-- Why a call was refused: a rule's own deny is absolute; something owed
(a prerequisite, a gate, a checkpoint) may be put to the operator. -/
inductive Refusal where
  | rule | owed
  deriving DecidableEq, Repr

/-- What the harness shows for a decision on a call already refused
`refused` times for the same thing: the refusal up to `limit` times, then,
only for something owed, a question to the operator. -/
def escalate (d : Decision) (why : Refusal) (refused limit : Nat) : Decision :=
  match d, why with
  | .deny, .rule => .deny
  | .deny, .owed => if refused < limit then .deny else .ask
  | .ask, _ => .ask
  | .pass, _ => .pass

/-- Asking the operator never turns a refusal into a pass. -/
theorem escalate_never_passes (d : Decision) (why : Refusal) (refused limit : Nat) :
    escalate d why refused limit = .pass ↔ d = .pass := by
  cases d <;> cases why <;> simp [escalate] <;> split <;> simp

/-- A refusal for something owed becomes a question exactly once it was
shown `limit` times; any other decision is unchanged. -/
theorem escalate_asks_after (d : Decision) (refused limit : Nat) :
    escalate d .owed refused limit =
      if d = .deny ∧ limit ≤ refused then .ask else d := by
  cases d <;> simp [escalate]
  split <;> simp_all <;> omega

/-- A rule's own deny stays a deny however often it was shown: repetition
never walks an operator past an absolute rule. -/
theorem deny_rule_never_escalates (refused limit : Nat) :
    escalate .deny .rule refused limit = .deny := rfl

/-- What the host does with one prerequisite. -/
inductive Prereq where
  | pass | satisfyThenRefuse | satisfyThenJudge | owed
  deriving DecidableEq, Repr

/-- The host does the prerequisite itself. -/
def Prereq.satisfies : Prereq → Bool
  | .satisfyThenRefuse | .satisfyThenJudge => true
  | .pass | .owed => false

/-- One prerequisite: met passes; unmet and satisfiable, not yet satisfied
for this call, the host satisfies it and either refuses the call once
(`once`) or judges it again; otherwise it is owed. -/
def prerequisite (f : Tri) (satisfiable satisfied once : Bool) : Prereq :=
  match f with
  | .yes => .pass
  | .unknown => .owed
  | .no => if satisfiable && !satisfied then
      (if once then .satisfyThenRefuse else .satisfyThenJudge) else .owed

/-- A prerequisite passes only when it is met. -/
theorem prerequisite_pass_iff (f : Tri) (s d o : Bool) :
    prerequisite f s d o = .pass ↔ f = .yes := by
  cases f <;> cases s <;> cases d <;> cases o <;> simp [prerequisite]

/-- The host satisfies only an unmet, satisfiable prerequisite it has not
satisfied for this call. -/
theorem satisfy_needs_unmet (f : Tri) (s d o : Bool) :
    (prerequisite f s d o).satisfies = true ↔ f = .no ∧ s = true ∧ d = false := by
  cases f <;> cases s <;> cases d <;> cases o <;> simp [prerequisite, Prereq.satisfies]

/-- Once satisfied for a call, a prerequisite is not satisfied again. -/
theorem satisfy_once (f : Tri) (s o : Bool) :
    (prerequisite f s true o).satisfies = false := by
  cases f <;> cases s <;> cases o <;> simp [prerequisite, Prereq.satisfies]

/-- A prerequisite that could not be read is owed: never satisfied by the
host, never a pass. -/
theorem unknown_owed (s d o : Bool) : prerequisite .unknown s d o = .owed := rfl

/-- Whether satisfying refuses the call once is the `once` setting and
nothing else (the owner's open choice, #466). -/
theorem refuse_once_iff (f : Tri) (s d o : Bool) (h : (prerequisite f s d o).satisfies = true) :
    prerequisite f s d o = .satisfyThenRefuse ↔ o = true := by
  cases f <;> cases s <;> cases d <;> cases o <;> simp_all [prerequisite, Prereq.satisfies]

/-- One requirement of a rule that refused a call, as the host sees it
(#466). -/
inductive Need where
  | declaredSkill | other
  deriving DecidableEq, Repr

/-- A skill load whose skill is declared is the host's to do; anything
else is owed. -/
def need (skillLoad : Bool) (declared : Tri) : Need :=
  if skillLoad then
    (match declared with
      | .yes => .declaredSkill
      | .no | .unknown => .other)
  else .other

/-- Only a skill load of a declared skill is the host's. -/
theorem need_declared_iff (s : Bool) (d : Tri) :
    need s d = .declaredSkill ↔ s = true ∧ d = .yes := by
  cases s <;> cases d <;> simp [need]

/-- One step over the needs: every one so far is a declared skill load. -/
def allStep (acc : Bool) : Need → Bool
  | .declaredSkill => acc
  | .other => false

/-- Whether the host may satisfy a refusal itself. -/
def hostSatisfiable (clear : Bool) (needs : List Need) : Bool :=
  clear && !needs.isEmpty && needs.foldl allStep true

/-- The fold holds exactly when it started true and every need is a
declared skill load. -/
theorem foldl_allStep_iff (needs : List Need) (acc : Bool) :
    needs.foldl allStep acc = true ↔ acc = true ∧ ∀ n ∈ needs, n = .declaredSkill := by
  induction needs generalizing acc with
  | nil => simp
  | cons x xs ih => cases x <;> simp [allStep, ih]

/-- The host satisfies a refusal itself exactly when Core named nothing
beyond the rules, something is owed, and everything owed is a declared
skill load; any other requirement, or none, leaves the refusal owed. -/
theorem host_satisfiable_iff (clear : Bool) (needs : List Need) :
    hostSatisfiable clear needs = true ↔
      clear = true ∧ needs ≠ [] ∧ ∀ n ∈ needs, n = .declaredSkill := by
  simp [hostSatisfiable, foldl_allStep_iff, List.isEmpty_iff]

/-- A flow's rules only add (#472): whatever passes with a flow's compiled
rules beside the rules written by hand passes with the hand-written rules
alone. -/
theorem flow_adds_no_pass (hand flow : List Decision)
    (h : (hand ++ flow).foldl Decision.join .pass = .pass) :
    hand.foldl Decision.join .pass = .pass := by
  have fold (xs : List Decision) (a : Decision) :
      xs.foldl Decision.join a = Decision.join a (xs.foldl Decision.join .pass) := by
    induction xs generalizing a with
    | nil => rw [List.foldl_nil, List.foldl_nil, Decision.join_comm, Decision.pass_join]
    | cons x xs ih =>
      simp only [List.foldl_cons]
      rw [ih, ih (Decision.join .pass x), Decision.pass_join, Decision.join_assoc]
  rw [List.foldl_append, fold] at h
  exact (Decision.join_eq_pass.mp h).1

end Calculus.SitePolicy
