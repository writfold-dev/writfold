/-!
# Whether a session may be opened from its journal (#849)

A session is its journal. A line counts when its newline is written, so what
follows the last newline is a line a crash cut short: it was never
acknowledged and is left out. A line that ends and does not parse means the
history is unknown, and a journal another process holds would get two
writers; neither is opened.
-/
namespace Calculus.Session

inductive Opening where
  | whole | torn | held | damaged (line : Nat)
  deriving DecidableEq

/-- The index of the first line that does not parse, counted from `i`. -/
def firstBad : Nat → List Bool → Option Nat
  | _, [] => none
  | i, parses :: rest => if parses then firstBad (i + 1) rest else some i

/-- The answer: whether each ended line parses, whether bytes follow the last
newline, whether another process holds the journal. -/
def opening (parsed : List Bool) (tail isHeld : Bool) : Opening :=
  if isHeld then .held
  else match firstBad 0 parsed with
    | some i => .damaged i
    | none => if tail then .torn else .whole

/-- The session starts, with every whole line or without the cut one. -/
def opens : Opening → Bool
  | .whole | .torn => true
  | .held | .damaged _ => false

/-- No line is bad exactly when every line parses. -/
theorem firstBad_none (parsed : List Bool) :
    ∀ i, firstBad i parsed = none ↔ ∀ p ∈ parsed, p = true := by
  induction parsed with
  | nil => simp [firstBad]
  | cons p rest ih =>
    intro i
    cases p <;> simp [firstBad, ih]

/-- The line found is bad, and every line before it parses. -/
theorem firstBad_some (parsed : List Bool) :
    ∀ i k, firstBad i parsed = some k →
      ∃ n, k = i + n ∧ parsed[n]? = some false ∧ ∀ m < n, parsed[m]? = some true := by
  induction parsed with
  | nil => simp [firstBad]
  | cons p rest ih =>
    intro i k h
    cases p with
    | false =>
      simp [firstBad] at h
      exact ⟨0, by omega, by simp, by omega⟩
    | true =>
      simp [firstBad] at h
      obtain ⟨n, hk, hbad, hgood⟩ := ih (i + 1) k h
      refine ⟨n + 1, by omega, by simpa using hbad, ?_⟩
      intro m hm
      cases m with
      | zero => simp
      | succ m => simpa using hgood m (by omega)

/-- A journal another process holds is refused, whatever it holds. -/
theorem held_never_opens (parsed : List Bool) (tail : Bool) :
    opening parsed tail true = .held := by
  simp [opening]

/-- A journal with a line that ended and does not parse is refused. -/
theorem damaged_never_opens {parsed : List Bool} {tail isHeld : Bool}
    (h : false ∈ parsed) : opens (opening parsed tail isHeld) = false := by
  unfold opening
  cases isHeld
  · cases hb : firstBad 0 parsed with
    | none =>
      have := (firstBad_none parsed 0).mp hb false h
      cases this
    | some i => simp [opens]
  · simp [opens]

/-- The refusal names the first line that does not parse. -/
theorem damage_is_first {parsed : List Bool} {tail isHeld : Bool} {n : Nat}
    (h : opening parsed tail isHeld = .damaged n) :
    parsed[n]? = some false ∧ ∀ m < n, parsed[m]? = some true := by
  unfold opening at h
  cases isHeld
  · cases hb : firstBad 0 parsed with
    | none => cases tail <;> simp [hb] at h
    | some i =>
      simp [hb] at h
      obtain ⟨k, hk, hbad, hgood⟩ := firstBad_some parsed 0 i hb
      have : k = n := by omega
      exact this ▸ ⟨hbad, hgood⟩
  · simp at h

/-- Lines that all parse and a cut one after them: the session opens, and the
answer says that a line was left out. -/
theorem torn_opens_and_says_so {parsed : List Bool} (h : ∀ p ∈ parsed, p = true) :
    opening parsed true false = .torn ∧ opens (opening parsed true false) = true := by
  have hb := (firstBad_none parsed 0).mpr h
  simp [opening, hb, opens]

/-- A journal opened without a word is free, parses whole and has no cut
line; and such a journal is opened. -/
theorem open_is_whole {parsed : List Bool} {tail isHeld : Bool} :
    opening parsed tail isHeld = .whole ↔
      isHeld = false ∧ tail = false ∧ ∀ p ∈ parsed, p = true := by
  rw [← firstBad_none parsed 0]
  unfold opening
  cases isHeld <;> cases tail <;> cases hb : firstBad 0 parsed <;> simp

end Calculus.Session
