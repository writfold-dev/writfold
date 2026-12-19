/-!
# Where a conversation may be cut (#457)

The context is cut only between turns, keeping the newest `keep` items and
never separating a result from its call; a cut is refused when the rows the
harness must put back after it do not fit the budget, so no obligation is
silently dropped for room. A conversation is `Paired` when every result
directly follows its call (one call at a time) and none comes first.
-/
namespace Calculus.Compact

inductive Item where
  | prompt | said | call | output
  deriving DecidableEq

inductive Plan where
  | cut (n : Nat) | open_ | tiny
  deriving DecidableEq

/-- Every result directly follows a call, and none comes first. -/
def Paired (l : List Item) : Prop :=
  l[0]? ≠ some .output ∧ ∀ i, l[i + 1]? = some .output → l[i]? = some .call

/-- Where the newest `keep` items begin. -/
def want (l : List Item) (keep : Nat) : Nat :=
  if keep < l.length then l.length - keep else 0

/-- The first kept item: the newest `keep` are kept; a result that would
start the kept part brings its call along. -/
def cutAt (l : List Item) (keep : Nat) : Nat :=
  if 0 < want l keep ∧ l[want l keep]? = some .output then want l keep - 1 else want l keep

/-- The plan: never while a call is open; never when what is owed exceeds
the budget; else the cut. -/
def plan (l : List Item) (keep owed budget : Nat) (open_ : Bool) : Plan :=
  if open_ then .open_ else if budget < owed then .tiny else .cut (cutAt l keep)

/-- A cut point never lies past the end of the history. -/
theorem cut_bounded (l : List Item) (keep : Nat) : cutAt l keep ≤ l.length := by
  unfold cutAt want
  split <;> split <;> omega

/-- A cut keeps at least the newest `keep` items (or all of them, when there are fewer). -/
theorem cut_keeps (l : List Item) (keep : Nat) :
    min keep l.length ≤ l.length - cutAt l keep := by
  unfold cutAt want
  split <;> split <;> omega

/-- A cut never parts a result from its call: the first kept item is never a result. -/
theorem cut_pairs (l : List Item) (keep : Nat) (h : Paired l) :
    l[cutAt l keep]? ≠ some .output := by
  unfold cutAt
  by_cases hw : 0 < want l keep ∧ l[want l keep]? = some .output
  · rw [if_pos hw]
    obtain ⟨hpos, hout⟩ := hw
    have h1 := h.2 (want l keep - 1)
      (by rw [show want l keep - 1 + 1 = want l keep by omega]; exact hout)
    rw [h1]; simp
  · rw [if_neg hw]
    by_cases h0 : want l keep = 0
    · rw [h0]; exact h.1
    · intro hc; exact hw ⟨by omega, hc⟩

/-- A cut is refused while a call is open. -/
theorem plan_open (l : List Item) (keep owed budget : Nat) :
    plan l keep owed budget true = .open_ := by
  simp [plan]

/-- A cut is refused when the rows owed exceed the room left, so no obligation is dropped for room. -/
theorem plan_tiny (l : List Item) (keep owed budget : Nat) (h : budget < owed) :
    plan l keep owed budget false = .tiny := by
  simp [plan, h]

/-- A cut is planned only between calls, only when what is owed fits, and only at `cutAt`. -/
theorem plan_cut_fits (l : List Item) (keep owed budget n : Nat) (open_ : Bool)
    (h : plan l keep owed budget open_ = .cut n) :
    open_ = false ∧ owed ≤ budget ∧ n = cutAt l keep := by
  unfold plan at h
  by_cases ho : open_ = true
  · simp [ho] at h
  · by_cases hb : budget < owed
    · simp [ho, hb] at h
    · simp [ho, hb] at h
      refine ⟨by simpa using ho, by omega, h.symm⟩

/-- A compaction is due when the context has reached the limit; never with
no limit (zero). -/
def due (context limit : Nat) : Bool := 0 < limit && limit ≤ context

/-- Due exactly when the limit is set and the context has reached it. -/
theorem due_iff (context limit : Nat) : due context limit = true ↔ 0 < limit ∧ limit ≤ context := by
  simp [due]

/-- A zero limit is never due, however large the context. -/
theorem never_due_unlimited (context : Nat) : due context 0 = false := by
  simp [due]

end Calculus.Compact
