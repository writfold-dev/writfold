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

/-- Whether a child may ask the operator for one effect (#552): the meet of
what its spawn asked and what its parent may ask, only when its parent may
spawn. -/
def askableMeet (parentSpawn parentAskable spawnAsks : Bool) : Bool :=
  match parentSpawn with
  | true => parentAskable && spawnAsks
  | false => false

/-- A child's `askable` set is the meet of what its spawn asked and its
parent's, and is empty when the parent may not spawn (#552). -/
theorem askable_narrow (ps pa sa : Bool) :
    askableMeet ps pa sa = true ↔ ps = true ∧ pa = true ∧ sa = true := by
  cases ps <;> cases pa <;> cases sa <;> simp [askableMeet]

/-- At any depth, an effect in a descendant's `askable` set was in its
ancestor's `askable` set (#552). -/
theorem askable_narrow_depth (ps1 ps2 pa sa1 sa2 : Bool)
    (h : askableMeet ps2 (askableMeet ps1 pa sa1) sa2 = true) : pa = true := by
  have h1 := (askable_narrow ps2 (askableMeet ps1 pa sa1) sa2).mp h
  exact ((askable_narrow ps1 pa sa1).mp h1.2.1).2.1

/-- Whether an agent may raise a request to the operator (#552): the effect
must be in its `askable` set, and an `ask` tool call also requires holding
the `ask` effect. -/
def canRaise (inAskable isAskCall holdsAsk : Bool) : Bool :=
  if isAskCall then inAskable && holdsAsk else inAskable

/-- A permission request is raised only for an effect its agent may ask for;
otherwise the call is denied with no box (#552). -/
theorem request_within_askable (inAskable isAskCall holdsAsk : Bool)
    (h : canRaise inAskable isAskCall holdsAsk = true) : inAskable = true := by
  cases inAskable <;> cases isAskCall <;> cases holdsAsk <;> simp_all [canRaise]

/-- An `ask` call by an agent without the `ask` effect is denied (#552). -/
theorem ask_needs_ask (inAskable holdsAsk : Bool)
    (h : canRaise inAskable true holdsAsk = true) : holdsAsk = true := by
  cases inAskable <;> cases holdsAsk <;> simp_all [canRaise]

end Calculus.Grants
