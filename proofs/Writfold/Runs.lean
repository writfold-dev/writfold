import Extracted.WritfoldCore.Runs
import Extracted.WritfoldCore.Life.Types
import Extracted.WritfoldCore.Runs.Types
import Extracted.WritfoldCore.Types

/-!
# The run list (#98)

Theorems over the Aeneas translation of `writfold_core::runs`: what
`kb runs` shows of a run, and when its list may claim to be complete.

- `shown_spec`: `shown` is its table (`shownOf`).
- `hidden_iff`: a run is left out exactly when `--open` is asked and the
  run is known to be closed. A state outside the vocabulary is never taken
  as closed, and without `--open` nothing is left out (`all_listed`).
- `flagged_iff`: a run is flagged exactly when its state is outside the
  vocabulary, so such a run is never shown as an ordinary open or closed
  one, and an `open` or `closed` run is never flagged.
- `complete_spec`, `no_manifest_incomplete`, `unreadable_incomplete`: the
  list is complete exactly when no manifest is unreadable and no run
  directory lacks one.
- `keyed_spec`, `keyed_new_iff_none`, `ambiguous_never_chooses` (#241):
  which run a key names. No open run with the key: a new one; exactly
  one: it; more than one: ambiguous, never a choice between them.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Runs

/-- `shown`, as a table. -/
def shownOf : runs.State → Bool → runs.Shown
  | .Closed, true => .Hidden
  | .Closed, false => .Listed
  | .Open, _ => .Listed
  | .Other, _ => .Flagged

theorem shown_spec (s : runs.State) (o : Bool) :
    runs.shown s o ⦃ r => r = shownOf s o ⦄ := by
  unfold runs.shown
  cases s <;> cases o <;> simp [shownOf]

/-- `--open` hides only a run known to be closed. -/
theorem hidden_iff (s : runs.State) (o : Bool) :
    shownOf s o = .Hidden ↔ o = true ∧ s = .Closed := by
  cases s <;> cases o <;> simp [shownOf]

/-- Without `--open`, every run is listed. -/
theorem all_listed (s : runs.State) : shownOf s false ≠ .Hidden := by
  cases s <;> simp [shownOf]

/-- A state outside the vocabulary is flagged, and only such a state is. -/
theorem flagged_iff (s : runs.State) (o : Bool) :
    shownOf s o = .Flagged ↔ s = .Other := by
  cases s <;> cases o <;> simp [shownOf]

/-- The list is complete exactly when nothing is unreadable and no run
directory lacks a manifest. -/
theorem complete_spec (u n : Usize) :
    runs.complete u n ⦃ b => b = true ↔ u.val = 0 ∧ n.val = 0 ⦄ := by
  unfold runs.complete
  split
  · rename_i hu
    have hu' : u.val = 0 := by scalar_tac
    simp only [WP.spec_ok, decide_eq_true_eq, hu', true_and]
    constructor
    · intro h; scalar_tac
    · intro h; have : n = 0#usize := by scalar_tac
      exact this
  · rename_i hu
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro h; exact absurd (by scalar_tac : u = 0#usize) hu

theorem no_manifest_incomplete (u n : Usize) (h : 0 < n.val) :
    runs.complete u n ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (complete_spec u n)
  intro b hb
  cases b <;> simp_all

theorem unreadable_incomplete (u n : Usize) (h : 0 < u.val) :
    runs.complete u n ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (complete_spec u n)
  intro b hb
  cases b <;> simp_all

/-- `keyed`, over the number of open runs that carry the key. -/
def keyedOf (n : Nat) : runs.Keyed :=
  if n = 0 then .New else if n = 1 then .Existing else .Ambiguous

theorem keyed_spec (n : Usize) : runs.keyed n ⦃ k => k = keyedOf n.val ⦄ := by
  unfold runs.keyed
  split
  · rename_i h0; simp [keyedOf, UScalar.val_eq_of_eq h0]
  · rename_i h0
    have h0' : n.val ≠ 0 := fun e => h0 (UScalar.eq_of_val_eq (by simpa using e))
    split
    · rename_i h1; simp [keyedOf, UScalar.val_eq_of_eq h1]
    · rename_i h1
      have h1' : n.val ≠ 1 := fun e => h1 (UScalar.eq_of_val_eq (by simpa using e))
      simp [keyedOf, h0', h1']

/-- A new run is opened exactly when no open run carries the key. -/
theorem keyed_new_iff_none (n : Nat) : keyedOf n = .New ↔ n = 0 := by
  unfold keyedOf; split <;> (try split) <;> simp_all

/-- Two or more open runs with one key are never chosen between. -/
theorem ambiguous_never_chooses (n : Usize) (h : 2 ≤ n.val) :
    runs.keyed n ⦃ k => k = .Ambiguous ⦄ := by
  apply WP.spec_mono (keyed_spec n)
  intro k hk; subst hk
  unfold keyedOf
  have : n.val ≠ 0 := by omega
  have : n.val ≠ 1 := by omega
  simp_all


/-! ## A run's state and its changes (#270) -/

/-- The table of `runs::way`: no change to the state a run has or to a
word Writfold does not know; a close either way; a reopen by the way past. -/
def wayOf : runs.State → runs.State → life.Way
  | _, .Other => .None
  | .Closed, .Closed => .None
  | _, .Closed => .Either
  | .Open, .Open => .None
  | _, .Open => .Past

theorem way_spec (f t : runs.State) : runs.way f t ⦃ r => r = wayOf f t ⦄ := by
  unfold runs.way
  cases t <;> cases f <;> simp [wayOf]

/-- A reopen is taken only by the way past, so it needs its reason. -/
theorem reopen_needs_reason : runs.way .Closed .Open ⦃ r => r = .Past ⦄ := by
  unfold runs.way; simp

/-- A change to the state a run already has is never written. -/
theorem same_state_unwritten (s : runs.State) : runs.way s s ⦃ r => r = .None ⦄ := by
  unfold runs.way; cases s <;> simp

/-- The table of `runs::state`. -/
def stateOf : runs.Sidecar → runs.State → runs.State
  | .Says s, _ => s
  | .Unreadable, _ => .Other
  | .Absent, m => m

theorem state_spec (sc : runs.Sidecar) (m : runs.State) :
    runs.state sc m ⦃ r => r = stateOf sc m ⦄ := by
  unfold runs.state
  cases sc <;> simp [stateOf]

/-- A sidecar that cannot be read never makes a run read open. -/
theorem unreadable_never_open (m : runs.State) :
    runs.state .Unreadable m ⦃ r => r ≠ .Open ⦄ := by
  unfold runs.state; simp

/-- A readable sidecar decides, whatever the manifest says. -/
theorem sidecar_decides (s m : runs.State) : runs.state (.Says s) m ⦃ r => r = s ⦄ := by
  unfold runs.state; simp

end Writfold.Core.Runs
