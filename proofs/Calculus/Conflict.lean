import Calculus.Account
import Calculus.Life
/-!
# A declared dispute at a decision read (#139)

This is a reading, not a transition or a judgment of semantic truth.
The existence of a declaration and delivery of the warnings are separate.
-/
namespace Calculus

/-- Whether a resolved endpoint is a live decision. -/
def decisionLive : DecisionState → Tri
  | .accepted | .applied | .verified | .landing => .yes
  | .other => .unknown
  | _ => .no

/-- Only the four live decision states can witness a dispute; an unresolved endpoint stays unknown. -/
theorem decision_live_exact (s : DecisionState) :
    decisionLive s = (if s ∈ [.accepted, .applied, .verified, .landing] then .yes
                      else if s = .other then .unknown else .no) := by
  cases s <;> decide

/-- Compare only known subjects and qualifiers without a condition left to interpret. -/
def disputeScope (subject qualifiers : Option Bool) (unconditional : Bool) : Tri :=
  if unconditional then
    match subject, qualifiers with
    | some a, some b => if a && b then .yes else .no
    | _, _ => .unknown
  else .unknown

/-- Only complete unconditional comparisons can tell either equal or distinct scopes. -/
theorem dispute_scope_exact (a b : Option Bool) (u : Bool) :
    disputeScope a b u = (if u ∧ a.isSome ∧ b.isSome then
      if a = some true ∧ b = some true then .yes else .no else .unknown) := by
  cases u <;> cases a <;> cases b <;> simp [disputeScope]

/-- What the relationship itself says about its origin. -/
inductive DisputeOrigin where
  | authored | inferred | retired | unknown
  deriving DecidableEq

/-- One incident relationship, keeping suggestions separate from declarations. -/
inductive Finding where
  | declared | inferred | unknown | out
  deriving DecidableEq

/-- Do not evaluate an apparent mismatch through a missing end or missing provenance. -/
def dispute (o : DisputeOrigin) (sourced : Bool) (l r scope : Tri) : Finding :=
  if !sourced ∨ o = .unknown then .unknown
  else if o = .retired then .out
  else if .unknown ∈ [l, r, scope] then .unknown
  else if .no ∈ [l, r, scope] then .out
  else if o = .authored then .declared else .inferred

/-- An authored declaration requires two live ends in one known scope; an inference never becomes one. -/
theorem dispute_exact (o : DisputeOrigin) (s : Bool) (l r a : Tri) :
    dispute o s l r a = match s, o, l, r, a with
      | false, _, _, _, _ | _, .unknown, _, _, _ => .unknown
      | _, .retired, _, _, _ => .out
      | _, _, .unknown, _, _ | _, _, _, .unknown, _ | _, _, _, _, .unknown => .unknown
      | _, .authored, .yes, .yes, .yes => .declared
      | _, .inferred, .yes, .yes, .yes => .inferred
      | _, _, _, _, _ => .out := by
  cases s <;> cases o <;> cases l <;> cases r <;> cases a <;> decide

/-- Law U on declarations, plus a separate account of required warnings delivered. -/
def disputeReport (xs : List (Finding × Bool)) (cut : Bool) : Tri × Bool :=
  let gap := cut || xs.any (fun x => x.1 == .unknown)
  let witness := xs.any (fun x => x.1 == .declared)
  let hidden := xs.any (fun x => x.1 != .out && !x.2)
  (search (!gap) witness, gap || hidden)

/-- A witness survives any cut; absence needs a whole scan and completeness also needs every warning shown. -/
theorem dispute_report_exact (xs : List (Finding × Bool)) (cut : Bool) :
    ((disputeReport xs cut).1 = .yes ↔ ∃ x ∈ xs, x.1 = .declared) ∧
    ((disputeReport xs cut).1 = .no ↔ cut = false ∧
      ∀ x ∈ xs, x.1 ≠ .unknown ∧ x.1 ≠ .declared) ∧
    ((disputeReport xs cut).2 = true ↔ cut ∨ (∃ x ∈ xs, x.1 = .unknown) ∨
      ∃ x ∈ xs, x.1 ≠ .out ∧ x.2 = false) := by
  have no (w f : Bool) : search w f = .no ↔ w = true ∧ f = false := by
    cases w <;> cases f <;> decide
  simp only [disputeReport, search_yes_iff, no, Bool.not_eq_true', Bool.or_eq_false_iff,
    Bool.or_eq_true, List.any_eq_true, List.any_eq_false, Bool.and_eq_true, beq_iff_eq,
    bne_iff_ne, and_assoc, or_assoc, forall_and, true_and]

end Calculus
