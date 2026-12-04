import Aeneas
import Calculus.Referent

/-!
# Resolution, read back (#389)

Moved from `Conform/Referents.lean`: what other links need of `Calculus.resolve`
without the referent kernels.
-/

namespace Writfold.Core.Conform

def resolvedOf {ρ : Type} : Calculus.Resolution ρ → Option ρ
  | .one r => some r
  | _ => none

theorem resolve_aliases (n : Nat) :
    Calculus.resolve ((List.range n).map fun i => (⟨0, some i⟩ : Calculus.Candidate Nat)) =
      if n = 0 then .none else if n = 1 then .one 0 else .ambiguous := by
  match n with
  | 0 => rfl
  | 1 => rfl
  | k + 2 =>
    have htop : ∀ cs : List (Calculus.Candidate Nat), (∀ c ∈ cs, c.level = 0) →
        cs.filter (Calculus.Candidate.top cs) = cs := by
      intro cs hcs
      apply List.filter_eq_self.mpr
      intro c hc
      simp only [Calculus.Candidate.top, List.all_eq_true, decide_eq_true_eq]
      intro c' hc'; rw [hcs c' hc', hcs c hc]
    unfold Calculus.resolve
    rw [htop _ (by intro c hc; simp at hc; obtain ⟨_, _, rfl⟩ := hc; rfl)]
    rw [List.range_succ_eq_map]
    simp only [List.map_cons, List.map_map]
    have h1 : (1 : Nat) ∈ (List.range (k + 1)).map (Nat.succ) := by
      simp
    simp only [Nat.add_eq, Nat.add_one_ne_zero, ite_false, Nat.succ_ne_self]
    split
    · rename_i hall
      have := List.all_eq_true.mp hall ⟨0, some 1⟩ (by simp)
      simp at this
    · rfl

end Writfold.Core.Conform
