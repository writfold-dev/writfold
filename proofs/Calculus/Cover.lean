import Calculus.Read
/-!
# What a direct read's result may claim (#468,
docs/rfcs/2026-12-18-harness-effect-kernels.md)

The trailer a host appends to a read's result claims a coverage. It is
computed from the proved exact extent (`Native.extent`): a reply that is
not exactly the selected bytes is a gap, a range is never the whole file,
and a part names exactly what was left. A result with an unknown coverage
or no record never witnesses a `saw:` requirement.
-/
namespace Calculus.Cover

open Calculus.Native (Span extent extent_iff)

inductive Cover where
  | whole
  | part (left : Nat)
  | unknown
  deriving DecidableEq

variable {α : Type} [DecidableEq α]

/-- The coverage of one read. -/
def cover (source : List α) (w : Span) (reported : Option Span) (size : Nat) (text : List α) :
    Cover :=
  if extent source w reported size text = false then .unknown
  else if w.first = 0 ∧ w.last = size then .whole
  else .part (size - (w.last - w.first))

/-- Whether a result witnesses a `saw:` requirement. -/
def saw (c : Cover) (recorded whole : Bool) : Bool :=
  recorded && match c with
    | .whole => true
    | .part _ => !whole
    | .unknown => false

/-- A reply that is not exactly the selected bytes is a gap. -/
theorem gap_stays_gap (source : List α) (w : Span) (reported : Option Span) (size : Nat)
    (text : List α) (h : extent source w reported size text = false) :
    cover source w reported size text = .unknown := by
  simp [cover, h]

/-- A range that does not run from byte zero to the file's size never
claims the whole file. -/
theorem range_never_whole (source : List α) (w : Span) (reported : Option Span) (size : Nat)
    (text : List α) (h : w.first ≠ 0 ∨ w.last ≠ source.length) :
    cover source w reported size text ≠ .whole := by
  unfold cover
  split; · simp
  rename_i he
  have ⟨_, hs, _⟩ := (extent_iff source w reported size text).mp (by simpa using he)
  split
  · rename_i hw; subst hs; omega
  · simp

/-- A whole coverage is exactly the whole file, returned byte for byte. -/
theorem whole_is_source (source : List α) (w : Span) (reported : Option Span) (size : Nat)
    (text : List α) (h : cover source w reported size text = .whole) : text = source := by
  unfold cover at h
  split at h; · cases h
  rename_i he
  have ⟨_, hs, _, _, hx, _⟩ := (extent_iff source w reported size text).mp (by simpa using he)
  split at h
  · rename_i hw
    rw [hw.1, hw.2, hs] at hx
    simpa using hx
  · cases h

/-- A part names exactly the bytes left out, and what was returned and
what was left make up the file. -/
theorem left_exact (source : List α) (w : Span) (reported : Option Span) (size : Nat)
    (text : List α) (n : Nat) (h : cover source w reported size text = .part n) :
    n + text.length = source.length := by
  unfold cover at h
  split at h; · cases h
  rename_i he
  have ⟨_, hs, h1, h2, _, hl⟩ := (extent_iff source w reported size text).mp (by simpa using he)
  split at h
  · cases h
  · cases h; omega

/-- A result with an unknown coverage never witnesses `saw:`. -/
theorem unknown_never_saw (recorded whole : Bool) : saw .unknown recorded whole = false := by
  cases recorded <;> rfl

/-- A result with no record never witnesses `saw:`. -/
theorem unrecorded_never_saw (c : Cover) (whole : Bool) : saw c false whole = false := rfl

/-- A requirement for the whole file needs a whole coverage. -/
theorem whole_needs_whole (c : Cover) (recorded : Bool) (h : saw c recorded true = true) :
    c = .whole := by
  cases c <;> cases recorded <;> simp_all [saw]

/-! ## Search (#533) -/

/-- What a search skipped, by reason: files too large, not text,
unreadable, and ignored. -/
structure Skipped where
  tooLarge : Nat
  notText : Nat
  unreadable : Nat
  ignored : Nat

inductive Found where
  | complete
  | partial
  deriving DecidableEq

/-- A search is complete only when no file was skipped for any reason and
no match was cut. -/
def searchCover (s : Skipped) (cut : Nat) : Found :=
  if s.tooLarge = 0 ∧ s.notText = 0 ∧ s.unreadable = 0 ∧ s.ignored = 0 ∧ cut = 0
  then .complete else .partial

/-- Whether a search result witnesses a `saw:` requirement. -/
def searchSaw (_ : Found) (_ _ : Bool) : Bool := false

/-- A search is complete exactly when nothing was skipped or cut: a skipped
file is never counted as searched, and a cut result is never complete. -/
theorem search_complete_iff (s : Skipped) (cut : Nat) :
    searchCover s cut = .complete ↔
      (s.tooLarge = 0 ∧ s.notText = 0 ∧ s.unreadable = 0 ∧ s.ignored = 0 ∧ cut = 0) := by
  unfold searchCover
  split <;> simp_all

/-- A search result never witnesses a `saw:` requirement, whatever it
covers and however it was recorded. -/
theorem search_never_saw (f : Found) (recorded whole : Bool) :
    searchSaw f recorded whole = false := rfl

end Calculus.Cover
