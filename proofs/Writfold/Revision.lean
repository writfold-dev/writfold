import Extracted.WritfoldCore.Revision
import Extracted.WritfoldCore.Account.Types
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Revision.Types
import Extracted.WritfoldCore.Types
import Writfold.Verdict
import Writfold.Account

/-!
# Record revisions and replacement (#256)

Theorems over the Aeneas translation of `writfold_core::revision`
(`docs/rfcs/2026-12-03-record-revisions.md`): a citation of a KB record
may pin the revision it read, and a replaced record names its successor.

- `cited_spec`, `cited_held_refines`, `cited_unresolved`,
  `cited_fresh_needs_held`, `cited_changed_told`, `cited_total`: away from
  the cited state a pinned citation reads as an unpinned one; at it, the
  pin decides; a held pin is today's answer for every state; a present
  revision that cannot be read is `unverifiable`, never fresh and never
  changed; `fresh` needs the cited state and a held pin; `changed` needs
  another state or a moved pin.
- `current_spec`, `current_met_iff`: a reading is current exactly when its
  verdict is fresh; the record's state is not an input.
- `old_spec`, `old_here_iff`, `old_unresolved`, `old_total`: the cited
  text is the present file only when the pin holds; otherwise a commit of
  this clone that holds it, else unresolved. The kernel's answers name the
  cited revision's places only: the successor is never one of them.
- `hop_spec`, `hop_judged_iff`: a link counts as judged exactly when it
  resolved to one record.
- `successor_spec`, `successor_gap_unknown`, `successor_told_iff`,
  `successor_itself_iff`, `replaced_never_itself`, `successor_total`: a
  chain with no link is the record itself; with a link that did not
  resolve (a gap, a branch, a cycle, a cut walk) no successor is told,
  whatever came before it; a replaced record never reads as its own
  current answer.
-/

open Aeneas Aeneas.Std Result
open writfold_core

deriving instance DecidableEq for writfold_core.account.Member

namespace Writfold.Core.Revision

/-! ## `cited`: the verdict of a pinned record citation -/

/-- The table: at the cited state the pin decides; elsewhere `observed`. -/
def citedOf : Option (Option Bool) → pin.Pin → verdict.Verdict
  | some (some true), .Held => .Fresh
  | some (some true), .Moved => .Changed
  | some (some true), .Aged => .Unverifiable
  | some (some true), .Unreadable => .Unverifiable
  | s, _ => Core.Verdict.observedOf (.State s)

theorem cited_spec (s : Option (Option Bool)) (p : pin.Pin) :
    revision.cited s p ⦃ v => v = citedOf s p ⦄ := by
  unfold revision.cited
  rcases s with _ | _ | b
  · apply WP.spec_mono (Core.Verdict.observed_spec _)
    intro v hv; cases p <;> simp_all [citedOf]
  · apply WP.spec_mono (Core.Verdict.observed_spec _)
    intro v hv; cases p <;> simp_all [citedOf]
  · cases b
    · simp only [Bool.false_eq_true, ↓reduceIte]
      apply WP.spec_mono (Core.Verdict.observed_spec _)
      intro v hv; cases p <;> simp_all [citedOf]
    · cases p <;> simp [citedOf]

/-- A held pin is today's answer, for every state. -/
theorem cited_held_refines (s : Option (Option Bool)) :
    revision.cited s .Held ⦃ v => v = Core.Verdict.observedOf (.State s) ⦄ := by
  apply WP.spec_mono (cited_spec s .Held)
  intro v hv; subst hv
  rcases s with _ | _ | b
  · rfl
  · rfl
  · cases b <;> rfl

/-- At the cited state, a present revision that cannot be read is no
verdict: never fresh, never changed. -/
theorem cited_unresolved :
    revision.cited (some (some true)) .Unreadable ⦃ v => v = .Unverifiable ⦄ := by
  apply WP.spec_mono (cited_spec _ _)
  intro v hv; simp [hv, citedOf]

/-- `fresh` needs the cited state and a held pin. -/
theorem cited_fresh_needs_held (s : Option (Option Bool)) (p : pin.Pin) :
    revision.cited s p ⦃ v => v = .Fresh → s = some (some true) ∧ p = .Held ⦄ := by
  apply WP.spec_mono (cited_spec s p)
  intro v hv hf; subst hv
  rcases s with _ | _ | b
  · cases p <;> simp_all [citedOf, Core.Verdict.observedOf]
  · cases p <;> simp_all [citedOf, Core.Verdict.observedOf]
  · cases b <;> cases p <;> simp_all [citedOf, Core.Verdict.observedOf]

/-- `changed` is told: another state, or a resolved revision at other
bytes. -/
theorem cited_changed_told (s : Option (Option Bool)) (p : pin.Pin) :
    revision.cited s p ⦃ v => v = .Changed →
      s = some (some false) ∨ (s = some (some true) ∧ p = .Moved) ⦄ := by
  apply WP.spec_mono (cited_spec s p)
  intro v hv hc; subst hv
  rcases s with _ | _ | b
  · cases p <;> simp_all [citedOf, Core.Verdict.observedOf]
  · cases p <;> simp_all [citedOf, Core.Verdict.observedOf]
  · cases b <;> cases p <;> simp_all [citedOf, Core.Verdict.observedOf]

theorem cited_total (s : Option (Option Bool)) (p : pin.Pin) :
    revision.cited s p ⦃ _ => True ⦄ :=
  WP.spec_mono (cited_spec s p) (fun _ _ => trivial)

/-! ## `current`: whether a reading still holds -/

def currentOf : verdict.Verdict → guard.Fact
  | .Fresh => .Met
  | .Changed | .Gone | .Moved | .Renamed | .Expired => .Unmet
  | .Unverifiable | .Marked | .Due => .Unknown

theorem current_spec (v : verdict.Verdict) :
    revision.current v ⦃ f => f = currentOf v ⦄ := by
  unfold revision.current
  cases v <;> simp [currentOf]

theorem current_met_iff (v : verdict.Verdict) :
    revision.current v ⦃ f => f = .Met ↔ v = .Fresh ⦄ := by
  apply WP.spec_mono (current_spec v)
  intro f hf; subst hf
  cases v <;> simp [currentOf]

/-! ## `old`: the route to the cited revision -/

def oldOf : pin.Pin → Bool → revision.Old
  | .Held, _ => .Here
  | _, true => .Earlier
  | _, false => .Unresolved

theorem old_spec (p : pin.Pin) (c : Bool) :
    revision.old p c ⦃ o => o = oldOf p c ⦄ := by
  unfold revision.old
  cases p <;> cases c <;> simp [oldOf]

/-- The present file is the cited text exactly when the pin holds. -/
theorem old_here_iff (p : pin.Pin) (c : Bool) :
    revision.old p c ⦃ o => o = .Here ↔ p = .Held ⦄ := by
  apply WP.spec_mono (old_spec p c)
  intro o ho; subst ho
  cases p <;> cases c <;> simp [oldOf]

/-- A revision that is not the present one and that no commit of this
clone holds is unresolved. -/
theorem old_unresolved (p : pin.Pin) (h : p ≠ .Held) :
    revision.old p false ⦃ o => o = .Unresolved ⦄ := by
  apply WP.spec_mono (old_spec p false)
  intro o ho; subst ho
  cases p <;> simp_all [oldOf]

theorem old_total (p : pin.Pin) (c : Bool) : revision.old p c ⦃ _ => True ⦄ :=
  WP.spec_mono (old_spec p c) (fun _ _ => trivial)

/-! ## `hop` and `successor`: a replacement chain (law U) -/

def hopOf : revision.Hop → account.Member
  | .One => .Judged
  | _ => .Remainder

theorem hop_spec (h : revision.Hop) : revision.hop h ⦃ m => m = hopOf h ⦄ := by
  unfold revision.hop
  cases h <;> simp [hopOf]

/-- A link counts as judged exactly when it resolved to one record. -/
theorem hop_judged_iff (h : revision.Hop) :
    revision.hop h ⦃ m => m = .Judged ↔ h = .One ⦄ := by
  apply WP.spec_mono (hop_spec h)
  intro m hm; subst hm
  cases h <;> simp [hopOf]

/-- The table: no link, the record itself; a link left over, unknown;
else told. -/
def successorOf (ms : List account.Member) : revision.Successor :=
  if ms = [] then .Itself
  else if account.Member.Remainder ∈ ms then .Unknown
  else .Told

theorem successor_spec (ms : Slice account.Member) :
    revision.successor ms ⦃ s => s = successorOf ms.val ⦄ := by
  unfold revision.successor
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  split
  · rename_i h
    have : ms.val = [] := by simp_all [Slice.length]
    simp [successorOf, this]
  · rename_i h
    have hne : ms.val ≠ [] := by
      intro hn; apply h; rw [he]; simp [Slice.length, hn]
    step with Core.Account.whole_iff_no_remainder as ⟨ w, hw ⟩
    split
    · rename_i hw'
      have hr := hw.mp hw'
      simp [successorOf, hne, hr]
    · rename_i hw'
      have hr : account.Member.Remainder ∈ ms.val := by
        by_contra hn; exact hw' (hw.mpr hn)
      simp [successorOf, hne, hr]

/-- A chain with a link that did not resolve tells no successor, whatever
the links before it resolved to. -/
theorem successor_gap_unknown (ms : Slice account.Member)
    (h : account.Member.Remainder ∈ ms.val) :
    revision.successor ms ⦃ s => s = .Unknown ⦄ := by
  apply WP.spec_mono (successor_spec ms)
  intro s hs; subst hs
  have hne : ms.val ≠ [] := by intro hn; simp [hn] at h
  simp [successorOf, hne, h]

/-- A successor is told exactly when there is a link and every link
resolved. -/
theorem successor_told_iff (ms : Slice account.Member) :
    revision.successor ms ⦃ s => s = .Told ↔
      ms.val ≠ [] ∧ account.Member.Remainder ∉ ms.val ⦄ := by
  apply WP.spec_mono (successor_spec ms)
  intro s hs; subst hs
  unfold successorOf
  by_cases h0 : ms.val = []
  · simp [h0]
  · by_cases h1 : account.Member.Remainder ∈ ms.val <;> simp [h0, h1]

theorem successor_itself_iff (ms : Slice account.Member) :
    revision.successor ms ⦃ s => s = .Itself ↔ ms.val = [] ⦄ := by
  apply WP.spec_mono (successor_spec ms)
  intro s hs; subst hs
  unfold successorOf
  by_cases h0 : ms.val = []
  · simp [h0]
  · by_cases h1 : account.Member.Remainder ∈ ms.val <;> simp [h0, h1]

/-- A replaced record (a chain with at least one link) never reads as its
own current answer: superseded stays final. -/
theorem replaced_never_itself (ms : Slice account.Member) (h : ms.val ≠ []) :
    revision.successor ms ⦃ s => s ≠ .Itself ⦄ := by
  apply WP.spec_mono (successor_itself_iff ms)
  intro s hs he; exact h (hs.mp he)

theorem successor_total (ms : Slice account.Member) :
    revision.successor ms ⦃ _ => True ⦄ :=
  WP.spec_mono (successor_spec ms) (fun _ _ => trivial)

end Writfold.Core.Revision
