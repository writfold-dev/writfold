import Extracted.WritfoldCore.Passage
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Passage.Types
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

/-- `pass_named`, as a table: with no names nothing is asked; with names,
the requirements are met only when there are as many facts as names and
every one is met. -/
def passNamedOf (names : Nat) (facts : List guard.Fact) (past reasoned : Bool) : passage.Passage :=
  passOf (names != 0) (decide (facts.length = names) && facts.all Core.Guard.metF) past reasoned

theorem pass_named_spec (names : Usize) (fs : Slice guard.Fact) (p r : Bool) :
    passage.pass_named names fs p r ⦃ x => x = passNamedOf names.val fs.val p r ⦄ := by
  unfold passage.pass_named
  have hL : (Slice.len fs).val = fs.val.length := by simp
  split
  · rename_i h0
    have : names.val = 0 := by rw [h0]; rfl
    apply WP.spec_mono (pass_spec false fs p r)
    intro x hx; rw [hx]; simp [passNamedOf, this, passOf]
  · rename_i h0
    have hn : names.val ≠ 0 := by
      intro h; apply h0; apply UScalar.eq_of_val_eq; simpa using h
    simp only []
    split
    · rename_i hl
      have hl' : fs.val.length = names.val := by rw [← hL, hl]
      apply WP.spec_mono (pass_spec true fs p r)
      have hb : (names.val != 0) = true := by simpa using hn
      intro x hx; rw [hx]; simp [passNamedOf, hb, hl']
    · rename_i hl
      have hl' : fs.val.length ≠ names.val := by
        intro h; apply hl; apply UScalar.eq_of_val_eq; rw [hL, h]
      simp only [lift, bind_tc_ok]
      have hb : (names.val != 0) = true := by simpa using hn
      step with pass_spec as ⟨ x, hx ⟩
      rw [hx]
      simp [passNamedOf, hb, hl', Array.to_slice, Array.make, Core.Guard.metF, passOf]

/-- A named requirement with no fact, or with the wrong number, is never
clean. -/
theorem short_never_clean (names : Usize) (fs : Slice guard.Fact) (p r : Bool)
    (h0 : names.val ≠ 0) (h : fs.val.length ≠ names.val) :
    passage.pass_named names fs p r ⦃ x => x ≠ .Clean ⦄ := by
  apply WP.spec_mono (pass_named_spec names fs p r)
  intro x hx; subst hx
  cases p <;> cases r <;> simp [passNamedOf, passOf, h0, h]

/-- With no names, `pass_named` is `pass` with nothing asked. -/
theorem no_names_unchanged (fs : Slice guard.Fact) (p r : Bool) :
    passage.pass_named 0#usize fs p r ⦃ x => x = passOf false true p r ⦄ := by
  apply WP.spec_mono (pass_named_spec 0#usize fs p r)
  intro x hx; subst hx; simp [passNamedOf, passOf]

/-- With as many facts as names, `pass_named` is `pass` with a policy. -/
theorem counted_unchanged (names : Usize) (fs : Slice guard.Fact) (p r : Bool)
    (h0 : names.val ≠ 0) (h : fs.val.length = names.val) :
    passage.pass_named names fs p r ⦃ x => x = passOf true (fs.val.all Core.Guard.metF) p r ⦄ := by
  apply WP.spec_mono (pass_named_spec names fs p r)
  intro x hx; subst hx; simp [passNamedOf, h0, h, passOf]

end Writfold.Core.Passage
