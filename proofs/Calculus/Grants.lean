import Calculus.Word
/-!
# Lending `Act::Plan` to a child (#478, #1353)

All permissions live in `Calculus.Authority.attenuate`; the plan writer
(`Act::Plan`) is a single resource that is lent on spawn and returned once
when the child ends.
-/
namespace Calculus.Grants

/-- Whether a parent that may spawn lends `Act::Plan` to a child that asks
for it: returns `(kept, kid)`, or `none` when the parent may not spawn. -/
def lend (parentSpawn parentPlan asksPlan : Bool) : Option (Bool × Bool) :=
  if parentSpawn then
    let kid := asksPlan && parentPlan
    if kid then some (false, kid) else some (parentPlan, kid)
  else none

/-- What a parent holds of `Act::Plan` once the child ended: the plan returns
if the child held it. -/
def giveBack (keptPlan kidPlan : Bool) : Bool := keptPlan || kidPlan

/-- The plan effect is lent, never copied: after a spawn at most one of the
parent and the child holds it. -/
theorem one_plan_writer (ps pp ap kept kid : Bool)
    (h : lend ps pp ap = some (kept, kid)) : ¬(kept = true ∧ kid = true) := by
  cases ps <;> cases pp <;> cases ap <;> simp_all [lend]

/-- Only a parent allowed to spawn lends. -/
theorem lend_needs_spawn (ps pp ap kept kid : Bool)
    (h : lend ps pp ap = some (kept, kid)) : ps = true := by
  cases ps <;> simp_all [lend]

/-- A child holds the plan effect only if its spawn asked for it and its
parent held it. -/
theorem plan_needs_ask_and_parent (ps pp ap kept kid : Bool)
    (h : lend ps pp ap = some (kept, kid)) (hp : kid = true) :
    ap = true ∧ pp = true := by
  cases ps <;> cases pp <;> cases ap <;> simp_all [lend]

/-- Spawning and then ending gives the parent back exactly what it held:
the plan is not lost and not made twice. -/
theorem lend_then_give_back (ps pp ap kept kid : Bool)
    (h : lend ps pp ap = some (kept, kid)) : giveBack kept kid = pp := by
  cases ps <;> cases pp <;> cases ap <;> simp_all [lend, giveBack]

end Calculus.Grants
