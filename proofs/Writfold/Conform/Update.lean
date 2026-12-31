import Calculus.Update
import Extracted.WritfoldCore.Native.Update

/-!
# Harness background self-update (#1381)

`native::update::{newer, eligible, decide, check_due}` implement
`Calculus.Update` for every version, mode, writability flag, external-manager
flag, and cooldown window, and none fails. Version string parsing, HTTPS
fetching, SHA-256 verification, `.prev` backup/rename IO, and cooldown state
file persistence are the host's and are tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def updateVersionOf (v : native.update.Version) : Calculus.Update.Version :=
  { major := v.major.val
    minor := v.minor.val
    patch := v.patch.val
    isDev := v.is_dev
    dev := v.dev.val
    devPatch := v.dev_patch.val }

def updateModeOf : native.update.Mode → Calculus.Update.Mode
  | .Off => .off
  | .Notify => .notify
  | .Auto => .auto

def updateActionOf : native.update.Action → Calculus.Update.Action
  | .Skip => .skip
  | .Notify => .notify
  | .Apply => .apply

private theorem u32_ne_iff (a b : U32) : (a != b) = true ↔ a.val ≠ b.val := by
  by_cases h : a = b
  · subst h; simp
  · have hv : a.val ≠ b.val := by scalar_tac
    simp [h, hv]

private theorem u64_lt_iff (a b : U64) : (a < b) ↔ a.val < b.val := by
  constructor <;> intro h <;> scalar_tac

@[step]
theorem update_newer_implements (current candidate : native.update.Version) :
    native.update.newer current candidate ⦃ b =>
      b = Calculus.Update.newer (updateVersionOf current) (updateVersionOf candidate) ⦄ := by
  unfold native.update.newer Calculus.Update.newer updateVersionOf
  simp only
  by_cases hm : candidate.major = current.major
  · simp only [hm, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
    by_cases hmin : candidate.minor = current.minor
    · simp only [hmin, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
      by_cases hp : candidate.patch = current.patch
      · simp only [hp, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
        cases hcd : current.is_dev <;> cases hdd : candidate.is_dev
        · simp [WP.spec_ok]
        · simp [WP.spec_ok]
        · simp [WP.spec_ok]
        · simp only [↓reduceIte, Bool.not_true, Bool.and_false, Bool.false_eq_true, Bool.false_and]
          by_cases hd : candidate.dev = current.dev
          · simp [hd, WP.spec_ok]
          · have hdv : candidate.dev.val ≠ current.dev.val := by scalar_tac
            have hne : (candidate.dev != current.dev) = true := (u32_ne_iff _ _).2 hdv
            simp [hne, hdv, WP.spec_ok]
      · have hpv : candidate.patch.val ≠ current.patch.val := by scalar_tac
        have hne : (candidate.patch != current.patch) = true := (u32_ne_iff _ _).2 hpv
        simp [hne, hpv, WP.spec_ok]
    · have hminv : candidate.minor.val ≠ current.minor.val := by scalar_tac
      have hne : (candidate.minor != current.minor) = true := (u32_ne_iff _ _).2 hminv
      simp [hne, hminv, WP.spec_ok]
  · have hmv : candidate.major.val ≠ current.major.val := by scalar_tac
    have hne : (candidate.major != current.major) = true := (u32_ne_iff _ _).2 hmv
    simp [hne, hmv, WP.spec_ok]

@[step]
theorem update_eligible_implements (current candidate : native.update.Version) :
    native.update.eligible current candidate ⦃ b =>
      b = Calculus.Update.eligible (updateVersionOf current) (updateVersionOf candidate) ⦄ := by
  unfold native.update.eligible Calculus.Update.eligible
  cases hdd : candidate.is_dev <;> cases hcd : current.is_dev
  · simp only [Bool.false_eq_true, ↓reduceIte, updateVersionOf, hdd, hcd, Bool.false_and]
    step with update_newer_implements as ⟨r, hr⟩
    simp [hr, updateVersionOf, hdd, hcd]
  · simp only [Bool.false_eq_true, ↓reduceIte, updateVersionOf, hdd, hcd, Bool.false_and]
    step with update_newer_implements as ⟨r, hr⟩
    simp [hr, updateVersionOf, hdd, hcd]
  · simp [WP.spec_ok, updateVersionOf, hdd, hcd]
  · simp only [↓reduceIte, updateVersionOf, hdd, hcd, Bool.not_true, Bool.and_false,
      Bool.false_eq_true]
    step with update_newer_implements as ⟨r, hr⟩
    simp [hr, updateVersionOf, hdd, hcd]

theorem update_decide_implements (mode : native.update.Mode)
    (current candidate : native.update.Version) (writable external_manager : Bool) :
    native.update.decide mode current candidate writable external_manager ⦃ a =>
      updateActionOf a =
        Calculus.Update.decideAction (updateModeOf mode)
          (updateVersionOf current) (updateVersionOf candidate) writable external_manager ⦄ := by
  unfold native.update.decide Calculus.Update.decideAction
  cases mode
  · simp [WP.spec_ok, updateModeOf, updateActionOf]
  · simp only [updateModeOf]
    step with update_eligible_implements as ⟨b, hb⟩
    rw [← hb]
    cases b <;> simp [WP.spec_ok, updateActionOf]
  · simp only [updateModeOf]
    step with update_eligible_implements as ⟨b, hb⟩
    rw [← hb]
    cases b <;> cases writable <;> cases external_manager <;> simp [WP.spec_ok, updateActionOf]

private theorem check_due_branch (now_s last_checked_s : U64) (has_last : Bool) (cooldown_s : U64) :
    (if has_last then
       if now_s < last_checked_s then ok false
       else do
         let i ← now_s - last_checked_s
         ok (decide (i ≥ cooldown_s))
     else ok true) ⦃ b =>
      b = (if !has_last then true
           else if now_s.val < last_checked_s.val then false
           else decide (now_s.val - last_checked_s.val ≥ cooldown_s.val)) ⦄ := by
  cases has_last
  · simp [WP.spec_ok]
  · simp only [↓reduceIte, Bool.not_true, Bool.false_eq_true]
    by_cases hlt : now_s < last_checked_s
    · have hltv : now_s.val < last_checked_s.val := (u64_lt_iff _ _).1 hlt
      simp [hlt, hltv, WP.spec_ok]
    · have hltv : ¬(now_s.val < last_checked_s.val) := by
        intro h; exact hlt ((u64_lt_iff _ _).2 h)
      simp only [hlt, hltv, ↓reduceIte]
      step as ⟨d, hd⟩
      simp [hd]

theorem update_check_due_implements (mode : native.update.Mode)
    (now_s last_checked_s : U64) (has_last : Bool) (cooldown_s : U64) :
    native.update.check_due mode now_s last_checked_s has_last cooldown_s ⦃ b =>
      b = Calculus.Update.checkDue (updateModeOf mode) now_s.val last_checked_s.val
            has_last cooldown_s.val ⦄ := by
  unfold native.update.check_due Calculus.Update.checkDue
  cases mode
  · simp [WP.spec_ok, updateModeOf]
  · simpa [updateModeOf] using check_due_branch now_s last_checked_s has_last cooldown_s
  · simpa [updateModeOf] using check_due_branch now_s last_checked_s has_last cooldown_s

end Writfold.Core.Conform
