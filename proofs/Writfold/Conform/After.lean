import Writfold.After
import Writfold.Conform.PlanFresh
import Writfold.Conform.AuditEnd

/-!
# A file a shell call wrote where a write rule applies, linked (#748)

`guard::after::owed` is law U over a listing (`Calculus.owedOf`): the files
a write rule takes are the listing, the files a judged write covers the
cover. `guard::after::found` is the search of law R (`Calculus.search`):
unjudged files are a witness in any universe, and "none" needs both states.
The judgement of each reported file is `guard::decide` for the rule and its
effect on the call is `guard::effect` with `Mode::Audit`: it never refuses.
Taking a tree state, which files changed, which repositories a call acts on
and every output are the caller's, tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- `owed` is `Calculus.After.reported`, which is `Calculus.owedOf` with the
taken files as the listing and the judged ones as the cover: the report is
exactly the files taken and not judged, and is empty exactly when that
account is whole. -/
theorem owed_implements (taken judged : Slice Bool) :
    guard.after.owed taken judged ⦃ r =>
      r.val.map (fun u => u.val) = Calculus.After.reported taken.val judged.val ∧
      (∀ i, i ∈ r.val.map (fun u => u.val) ↔
        i < taken.val.length ∧ taken.val.getD i false = true ∧ judged.val.getD i false = false) ∧
      (r.val = [] ↔
        Calculus.whole (Calculus.owedOf (Calculus.After.takenFiles taken.val)
          (Calculus.After.judgedFiles taken.val judged.val)) = true) ⦄ := by
  apply WP.spec_mono (Core.After.owed_spec taken judged)
  intro r hr
  refine ⟨hr, fun i => by rw [hr]; exact Calculus.After.mem_reported _ _ i, ?_⟩
  rw [← (Calculus.After.report_whole_iff taken.val judged.val).2, ← hr]
  simp

/-- A changed file that a write rule takes and nobody judged is in the
report. -/
theorem unjudged_write_is_reported (taken judged : Slice Bool) (i : Nat)
    (hi : i < taken.val.length) (ht : taken.val.getD i false = true)
    (hj : judged.val.getD i false = false) :
    guard.after.owed taken judged ⦃ r => i ∈ r.val.map (fun u => u.val) ⦄ := by
  apply WP.spec_mono (owed_implements taken judged)
  intro r ⟨_, hm, _⟩
  exact (hm i).mpr ⟨hi, ht, hj⟩

/-- A file no write rule's `paths` take is never in the report. -/
theorem outside_paths_never_reported (taken judged : Slice Bool) (i : Nat)
    (h : taken.val.getD i false = false) :
    guard.after.owed taken judged ⦃ r => i ∉ r.val.map (fun u => u.val) ⦄ := by
  apply WP.spec_mono (owed_implements taken judged)
  intro r ⟨_, hm, _⟩ hin
  have := ((hm i).mp hin).2.1
  rw [h] at this
  exact Bool.noConfusion this

/-- A judged write of the path takes it out of the report. -/
theorem judged_write_not_reported (taken judged : Slice Bool) (i : Nat)
    (h : judged.val.getD i false = true) :
    guard.after.owed taken judged ⦃ r => i ∉ r.val.map (fun u => u.val) ⦄ := by
  apply WP.spec_mono (owed_implements taken judged)
  intro r ⟨_, hm, _⟩ hin
  have := ((hm i).mp hin).2.2
  rw [h] at this
  exact Bool.noConfusion this

/-- A judged write of another path covers nothing: file `i` is in the report
or not by its own judgement and no other's. -/
theorem other_path_covers_nothing (taken judged judged' : Slice Bool) (i : Nat)
    (h : judged'.val.getD i false = judged.val.getD i false) :
    guard.after.owed taken judged ⦃ r =>
      guard.after.owed taken judged' ⦃ r' =>
        (i ∈ r'.val.map (fun u => u.val) ↔ i ∈ r.val.map (fun u => u.val)) ⦄ ⦄ := by
  apply WP.spec_mono (owed_implements taken judged)
  intro r ⟨_, hm, _⟩
  apply WP.spec_mono (owed_implements taken judged')
  intro r' ⟨_, hm', _⟩
  rw [hm, hm', h]

/-- The report is empty exactly when every taken file was judged. -/
theorem report_whole_iff (taken judged : Slice Bool) :
    guard.after.owed taken judged ⦃ r =>
      (r.val = [] ↔ ∀ i, i < taken.val.length → taken.val.getD i false = true →
        judged.val.getD i false = true) ⦄ := by
  apply WP.spec_mono (Core.After.owed_spec taken judged)
  intro r hr
  have h := (Calculus.After.report_whole_iff taken.val judged.val).1
  rw [← h, ← hr]
  simp

/-- `found` is `Calculus.search`: the call is said to have written nothing a
rule names only from two states that were both taken. -/
theorem found_implements (before after : guard.require.Looked) (owed : Usize) :
    guard.after.found before after owed ⦃ r =>
      factTri r = Calculus.After.found (lookedRead before) (lookedRead after) owed.val ⦄ := by
  apply WP.spec_mono (Core.After.found_spec before after owed)
  intro r hr
  rw [hr]
  by_cases h : owed.val ≠ 0
  · simp [h, factTri, Calculus.After.found, Calculus.search]
  · have h0 : owed.val = 0 := by omega
    cases before <;> cases after <;>
      simp [h0, factTri, Calculus.After.found, Calculus.search, lookedRead, Core.After.readB]

/-- A state not taken never reads as a clean call. -/
theorem clean_needs_both_states (before after : guard.require.Looked) (owed : Usize) :
    guard.after.found before after owed ⦃ r =>
      r = .Unmet → before = .Read ∧ after = .Read ⦄ := by
  apply WP.spec_mono (found_implements before after owed)
  intro r hr hun
  have h := Calculus.After.clean_needs_both_states (lookedRead before) (lookedRead after) owed.val
    (by rw [← hr, hun]; rfl)
  cases before <;> cases after <;> simp [lookedRead] at h ⊢

/-- Whatever the rule would have decided, the call's decision is unchanged:
the report has the effect of an audit rule. -/
theorem after_never_refuses (d : guard.Decision) :
    guard.effect .Audit d ⦃ r => decisionOf r = .pass ⦄ := by
  apply WP.spec_mono (Core.Guard.effect_audit_passes d)
  intro r hr; subst hr; rfl

end Writfold.Core.Conform
