import Calculus.SitePolicy
/-!
# A flow row compiled to a rule (#710, docs/rfcs/2026-12-19-flows.md)

A flow row is a guard rule written once. Compiling it copies the row's
scope keys and requirements, makes its action a refusal (deny, ask or
block), gives it the mode enforce or an audit with an end, and writes no
actor key on a `before` row. It decides nothing. A row the format cannot
say (one that owes nothing, a `before` row that names actors, an audit
with no end) does not compile.

Hence `SitePolicy.flow_adds_no_pass`, stated over decisions, holds of the
compile: the rules a flow adds can only add refusals.
-/
namespace Calculus.Flow

open Calculus

/-- Which site a row is judged at. -/
inductive Place where
  | before | stop
  deriving DecidableEq

/-- What a `before` row says of its action. -/
inductive Say where
  | default | deny | ask
  deriving DecidableEq

/-- What a compiled rule does when its requirements are unmet. -/
inductive Act where
  | deny | ask | block
  deriving DecidableEq

/-- A rule's mode. -/
inductive Mode where
  | enforce | audit
  deriving DecidableEq

/-- One row: scope keys and requirements as the caller's numbers. -/
structure Row where
  place : Place
  say : Say
  agents : Bool
  scope : List Nat
  require : List Nat
  audited : Bool
  bound : Option Nat

/-- The rule a row compiles to. -/
structure Rule where
  place : Place
  act : Act
  agents : Bool
  mode : Mode
  bound : Option Nat
  scope : List Nat
  require : List Nat

/-- The action a row's place and saying give its rule. -/
def actOf : Place → Say → Act
  | .stop, _ => .block
  | .before, .ask => .ask
  | .before, .default => .deny
  | .before, .deny => .deny

/-- One row to one rule, or nothing for a row the format refuses. -/
def rowRule (r : Row) : Option Rule :=
  if r.require = [] then none
  else if r.place = .before ∧ r.agents = true then none
  else if r.audited = true ∧ r.bound = none then none
  else some
    { place := r.place, act := actOf r.place r.say, agents := r.agents
      mode := if r.audited then .audit else .enforce, bound := r.bound
      scope := r.scope, require := r.require }

/-- What a compiled rule is: the row passed the three checks and the rule
is its copy. -/
theorem rowRule_some (r : Row) (rule : Rule) (h : rowRule r = some rule) :
    r.require ≠ [] ∧ ¬(r.place = .before ∧ r.agents = true) ∧
      ¬(r.audited = true ∧ r.bound = none) ∧
      rule = { place := r.place, act := actOf r.place r.say, agents := r.agents
               mode := if r.audited then .audit else .enforce, bound := r.bound
               scope := r.scope, require := r.require } := by
  unfold rowRule at h
  by_cases c1 : r.require = []
  · simp [c1] at h
  by_cases c2 : r.place = .before ∧ r.agents = true
  · simp [c1, c2] at h
  by_cases c3 : r.audited = true ∧ r.bound = none
  · simp [c1, c2, c3] at h
  simp only [c1, c2, c3, if_false] at h
  exact ⟨c1, c2, c3, (Option.some.inj h).symm⟩

/-- Every requirement of a row, and every scope key, is the rule's. -/
theorem compiled_keeps_requirements (r : Row) (rule : Rule) (h : rowRule r = some rule) :
    rule.require = r.require ∧ rule.scope = r.scope := by
  obtain ⟨_, _, _, e⟩ := rowRule_some r rule h
  rw [e]; exact ⟨rfl, rfl⟩

/-- A compiled `[[stop]]` row gives its rule the row's scope keys and no
other (the stop-scope RFC reads them as the rule's scope). -/
theorem compiled_stop_scope_is_rows (r : Row) (rule : Rule) (h : rowRule r = some rule)
    (hp : r.place = .stop) : rule.scope = r.scope ∧ rule.place = .stop := by
  obtain ⟨_, _, _, e⟩ := rowRule_some r rule h
  rw [e]; exact ⟨rfl, hp⟩

/-- A compiled `before` row writes no actor key. -/
theorem compiled_before_names_no_actor (r : Row) (rule : Rule) (h : rowRule r = some rule)
    (hp : r.place = .before) : rule.agents = false := by
  obtain ⟨_, c2, _, e⟩ := rowRule_some r rule h
  rw [e]
  refine Classical.byContradiction fun hc => c2 ⟨hp, ?_⟩
  simpa using hc

/-- Whether a rule with these `agents` judges a call by an actor, from the
told facts of the actor against the names: without `agents`, every actor. -/
def takesActor (hasAgents : Bool) (included excluded : Tri) : Bool :=
  if hasAgents then Site.applies included excluded else Site.applies .yes .no

/-- A compiled `before` row applies whatever the actor (`unscoped_applies`). -/
theorem row_reaches_every_actor (r : Row) (rl : Rule)
    (h : rowRule r = some rl) (hp : r.place = .before) (included excluded : Tri) :
    takesActor rl.agents included excluded = true := by
  rw [compiled_before_names_no_actor r rl h hp]
  simp [takesActor, unscoped_applies]

/-- A compiled audit has an end. -/
theorem compiled_audit_ends (r : Row) (rule : Rule) (h : rowRule r = some rule)
    (hm : rule.mode = .audit) : rule.bound ≠ none := by
  obtain ⟨_, _, c3, e⟩ := rowRule_some r rule h
  rw [e] at hm ⊢
  by_cases ha : r.audited = true
  · intro hnone; exact c3 ⟨ha, hnone⟩
  · simp [ha] at hm

/-- A compiled stop row blocks, a compiled `before` row denies or asks. -/
theorem compiled_act (r : Row) (rule : Rule) (h : rowRule r = some rule) :
    (r.place = .stop → rule.act = .block) ∧ (r.place = .before → rule.act ≠ .block) := by
  obtain ⟨_, _, _, e⟩ := rowRule_some r rule h
  rw [e]
  cases hp : r.place <;> cases r.say <;> simp [actOf]

end Calculus.Flow
