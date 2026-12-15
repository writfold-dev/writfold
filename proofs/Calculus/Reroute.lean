/-! # Revising an ordered route (#110)

The cut is the one the caller named. Every change is a permutation; it
neither reopens closed work nor asserts completion of anything.
-/
namespace Calculus

/-- Fold facts at the named cut. The permutation is over whole step identities. -/
structure RouteBasis where
  isOpen : Bool
  clean : Bool
  flat : Bool
  pinned : Bool
  policySame : Bool
  permutation : Bool
  changed : Bool

/-- Admission requires the complete nonempty token, not a display prefix. -/
def reviseOrder {α : Type} [DecidableEq α] (b : RouteBasis)
    (expected : List α) (parent : Option (List α)) : Bool :=
  decide (expected ≠ [] ∧ parent = some expected) && b.isOpen && b.clean && b.flat &&
    b.pinned && b.policySame && b.permutation && b.changed

/-- A stale or unavailable parent cannot authorize a revision, even when the
current step did not move. Neither can an incomplete or unchanged route. -/
theorem replan_requires_current_parent {α : Type} [DecidableEq α] (b : RouteBasis)
    (e : List α) (p : Option (List α)) : reviseOrder b e p = true ↔
    e ≠ [] ∧ p = some e ∧ b.isOpen ∧ b.clean ∧ b.flat ∧ b.pinned ∧ b.policySame ∧
    b.permutation ∧ b.changed := by
  simp [reviseOrder, and_assoc]

/-- Consume the only child, finish with no remainder, or report ambiguity. -/
def routeNext (remaining children : Nat) (current : Bool) : Option Bool :=
  if remaining = 0 then
    if children = 0 ∧ current then some false else none
  else if children = 1 then some true else none

/-- A fork has no winner. Neither an orphaned revision nor a stranded event
allows the route to be reported as fully read. -/
theorem route_next_exact (n k : Nat) (ok : Bool) :
    (routeNext n k ok = some true ↔ n ≠ 0 ∧ k = 1) ∧
    (routeNext n k ok = some false ↔ n = 0 ∧ k = 0 ∧ ok = true) := by
  by_cases h : n = 0 <;> simp [routeNext, h]

end Calculus
