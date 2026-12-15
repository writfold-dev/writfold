import Calculus.Word
/-!
# A mechanical exit at judgment (#429)

Each declaration contributes one row, irrespective of how many remotes
match. Keys, scope declarations, paths and pins are opaque identities.
-/
namespace Calculus

structure ExitCandidate (α : Type) where
  named : Bool
  primary : Bool
  mirror : Bool
  key : α

structure ExitCommand (α : Type) where
  mechanical : Bool
  repository : Bool
  stores : Nat
  scope : α

variable {α : Type}

/-- A name alone or a remote alone competes too. -/
def exitRepository (d : ExitCommand α) (cs : List (ExitCandidate α)) : Option α :=
  if d.mechanical && d.repository && d.stores == 0 then
    match cs.filter (fun c => c.named || c.primary || c.mirror) with
    | [c] => if c.named && (c.primary || c.mirror) then some c.key else none
    | _ => none
  else none

/-- Only a mechanical repository command without stores can have a key.
Exactly one declaration competes and it matches by both name and remote. -/
theorem exit_repository_exact (d : ExitCommand α) (cs : List (ExitCandidate α)) (k : α) :
    exitRepository d cs = some k ↔
      d.mechanical ∧ d.repository ∧ d.stores = 0 ∧ ∃ c,
        cs.filter (fun x => x.named || x.primary || x.mirror) = [c] ∧
        c.named ∧ (c.primary ∨ c.mirror) ∧ c.key = k := by
  unfold exitRepository
  split
  · rename_i h
    simp only [Bool.and_eq_true, beq_iff_eq] at h
    simp only [h.1.1, h.1.2, h.2, true_and]
    split
    · rename_i heq; simp [heq, and_assoc]
    · rename_i h
      simp; intro c hc; exact (h c hc).elim
  · rename_i h
    simp only [Bool.and_eq_true, beq_iff_eq, and_assoc] at h
    simp [← and_assoc, h]

structure CaptureFiling (α : Type) where
  mechanical : Bool
  repository : Bool
  scope : α
  key : Option α
  bound : Bool
  sameDefinition : Bool
  sameContent : Bool
  outcome : Tri
  path : α
  pin : α

structure ExitWitness (α : Type) where
  key : α
  path : α
  pin : α

variable [DecidableEq α]

/-- `checked` is absent for open, stale and non-check standings. A checked
unknown is a real reading, distinct from absence. -/
def captureExit (d : ExitCommand α) (cs : List (ExitCandidate α)) (checked : Option Tri)
    (selected : Option (CaptureFiling α)) : Option (ExitWitness α) :=
  match selected, exitRepository d cs with
  | some f, some k =>
    if f.key = some k ∧ f.scope = d.scope ∧ f.mechanical ∧ f.repository ∧
        f.bound ∧ f.sameDefinition ∧ f.sameContent ∧ checked = some f.outcome then
      some ⟨k, f.path, f.pin⟩
    else none
  | _, _ => none

/-- A witness names precisely the selected, current mechanical receipt on
that independently identified repository, with the checked result it gave. -/
theorem exit_capture_exact (d : ExitCommand α) (cs : List (ExitCandidate α))
    (checked : Option Tri) (selected : Option (CaptureFiling α)) (w : ExitWitness α) :
    captureExit d cs checked selected = some w ↔
      ∃ f k, selected = some f ∧ exitRepository d cs = some k ∧
        f.key = some k ∧ f.scope = d.scope ∧ f.mechanical ∧ f.repository ∧
        f.bound ∧ f.sameDefinition ∧ f.sameContent ∧ checked = some f.outcome ∧
        (⟨k, f.path, f.pin⟩ : ExitWitness α) = w := by
  cases selected <;> cases h : exitRepository d cs <;> simp [captureExit, h, and_assoc]

end Calculus
