import Calculus.Account
/-!
# A witnessed start (#452)

A broker inventory is reconciled before inspection. A gap includes a
missing adapter, an unresolved identity or a broken sequence. A pending
intent is still missing evidence either way. A confirmed start is an
observation even when the call later failed or its result was lost.
-/
namespace Calculus.Native

/-- The observations in one inspection. Only a start bears a witness. -/
inductive Observation (α : Type) where
  | grant | denied | pending | gap | started (key : α)
  deriving DecidableEq

variable {α : Type} [DecidableEq α]

/-- Search for a confirmed start. An unresolved query cannot even be
compared with the inventory. Absence needs a closed, gap-free scope. -/
def called (query : Option α) (closed : Bool) (xs : List (Observation α)) : Tri :=
  match query with
  | none => .unknown
  | some k => search (closed && decide (.pending ∉ xs ∧ .gap ∉ xs))
                     (decide (.started k ∈ xs))

/-- A matching start suffices, even in a broken or still open inventory.
Permission, refusal and starts under other identities are not witnesses. -/
theorem called_iff (k : α) (closed : Bool) (xs : List (Observation α)) :
    called (some k) closed xs = .yes ↔ .started k ∈ xs := by
  simp only [called, search_yes_iff, decide_eq_true_eq]

/-- A negative is exact: a matching start is absent and the scope is sealed
with neither missing evidence nor a dispatch left in doubt. -/
theorem absent_needs_closed (k : α) (closed : Bool) (xs : List (Observation α)) :
    called (some k) closed xs = .no ↔
      closed = true ∧ .pending ∉ xs ∧ .gap ∉ xs ∧ .started k ∉ xs := by
  by_cases h : Observation.started k ∈ xs <;>
    simp [called, search, h]

/-- A missing query identity cannot be evidence for either answer. -/
theorem unresolved_unknown (closed : Bool) (xs : List (Observation α)) :
    called none closed xs = .unknown := rfl

end Calculus.Native
