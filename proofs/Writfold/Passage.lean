import Extracted.WritfoldCore.Passage
import Extracted.WritfoldCore.Types
import Writfold.Guard

/-!
# Law L, passage (#241)

Theorems over the Aeneas translation of `writfold_core::passage`: how a
change to a record's state is answered. The link to `Calculus.pass` is
`Writfold.Core.Conform.pass_implements`.

- `pass_spec`: `pass` is its table (`passOf`), over whether every fact is met.
- `no_policy_unchanged`: with no policy the change is clean, as before.
- `clean_needs_met`: a clean passage asked for no way past, and every
  requirement a policy names is met.
- `unknown_never_clean`: a requirement that could not be told never gives
  a clean passage.
- `past_needs_reason`, `past_never_clean`: the way past is on the record
  only with a reason, and never reads as clean.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Passage

/-- `pass`, as a table over whether every fact is met. -/
def passOf (asked met past reasoned : Bool) : passage.Passage :=
  if past then (if reasoned then .OnRecord else .Refused)
  else if !asked || met then .Clean else .Refused

/-- `all_met` says whether every fact is `Met`, as a Boolean. -/
theorem all_met_all (fs : Slice guard.Fact) :
    guard.all_met fs ⦃ b => b = fs.val.all Core.Guard.metF ⦄ := by
  apply WP.spec_mono (Core.Guard.all_met_spec fs)
  intro b hb
  rw [Bool.eq_iff_iff, hb, List.all_eq_true]
  constructor
  · intro h f hf; simp [h f hf, Core.Guard.metF]
  · intro h f hf; have := h f hf; cases f <;> simp_all [Core.Guard.metF]

theorem pass_spec (a : Bool) (fs : Slice guard.Fact) (p r : Bool) :
    passage.pass a fs p r ⦃ x => x = passOf a (fs.val.all Core.Guard.metF) p r ⦄ := by
  unfold passage.pass
  cases p
  · cases a
    · simp [passOf]
    · simp only [Bool.false_eq_true, ↓reduceIte]
      step with all_met_all as ⟨ b, hb ⟩
      split <;> simp_all [passOf]
  · cases r <;> simp [passOf]

/-- A KB without the policy changes state as before: cleanly. -/
theorem no_policy_unchanged (fs : Slice guard.Fact) (r : Bool) :
    passage.pass false fs false r ⦃ x => x = .Clean ⦄ := by
  apply WP.spec_mono (pass_spec false fs false r)
  intro x hx; simp [hx, passOf]

/-- A clean passage asked for no way past, and every requirement a policy
names is met. -/
theorem clean_needs_met (a : Bool) (fs : Slice guard.Fact) (p r : Bool) :
    passage.pass a fs p r ⦃ x =>
      x = .Clean → p = false ∧ (a = true → ∀ f ∈ fs.val, f = .Met) ⦄ := by
  apply WP.spec_mono (pass_spec a fs p r)
  intro x hx hc
  subst hx
  cases p <;> cases a <;> cases r <;> simp_all [passOf] <;>
    first
    | (split at hc <;> simp_all)
    | (intro f hf; have := hc f hf; cases f <;> simp_all [Core.Guard.metF])

/-- Law 3.5 under law L: a requirement that could not be told never gives a
clean passage. -/
theorem unknown_never_clean (fs : Slice guard.Fact) (p r : Bool)
    (h : guard.Fact.Unknown ∈ fs.val) :
    passage.pass true fs p r ⦃ x => x ≠ .Clean ⦄ := by
  apply WP.spec_mono (clean_needs_met true fs p r)
  intro x hx hc
  have := (hx hc).2 rfl _ h
  cases this

/-- The way past is on the record only with a reason. -/
theorem past_needs_reason (a : Bool) (fs : Slice guard.Fact) (p r : Bool) :
    passage.pass a fs p r ⦃ x => x = .OnRecord → p = true ∧ r = true ⦄ := by
  apply WP.spec_mono (pass_spec a fs p r)
  intro x hx ho
  subst hx
  cases p <;> cases r <;> simp_all [passOf] <;> split at ho <;> simp_all

/-- The way past never reads as the clean passage. -/
theorem past_never_clean (a : Bool) (fs : Slice guard.Fact) (r : Bool) :
    passage.pass a fs true r ⦃ x => x ≠ .Clean ⦄ := by
  apply WP.spec_mono (pass_spec a fs true r)
  intro x hx; subst hx
  cases r <;> simp [passOf]

end Writfold.Core.Passage
