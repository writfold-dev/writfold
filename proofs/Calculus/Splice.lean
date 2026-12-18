import Calculus.Word
/-!
# One exact edit (#455, docs/rfcs/2026-12-18-harness-effect-kernels.md)

An edit replaces the single occurrence of `before` in a file's present
bytes by `after`, and only when the session's read is of exactly these
bytes at this write generation. Nothing outside the occurrence moves.
Overlapping occurrences count, so `aa` in `aaa` is ambiguous. `bound` is
the largest length the host can hold: an edit whose result could exceed it
is refused rather than attempted.
-/
namespace Calculus.Splice

variable {α : Type} [DecidableEq α]

/-- `before` occurs in `text` at position `i`. -/
def OccursAt (text before : List α) (i : Nat) : Prop :=
  i + before.length ≤ text.length ∧ ∀ k, k < before.length → text[i + k]? = before[k]?

instance (text before : List α) (i : Nat) : Decidable (OccursAt text before i) := by
  unfold OccursAt; infer_instance

/-- Every position where `before` occurs, in order. -/
def hits (text before : List α) : List Nat :=
  (List.range text.length).filter (fun i => decide (OccursAt text before i))

/-- Why an edit was refused, in the order the kernel checks. -/
inductive Balk where
  | unread | stale | empty | size | absent | ambiguous
  deriving DecidableEq

/-- The file's new bytes, or why not. -/
inductive Outcome (α : Type) where
  | applied (bytes : List α)
  | refused (why : Balk)

/-- The session's read is of the present file: equal non-empty digests and
the same write generation. -/
def fresh {β : Type} [DecidableEq β] (seen : Option (List β)) (seenGen : Nat) (now : List β)
    (gen : Nat) : Option Balk :=
  match seen with
  | none => some .unread
  | some d => if d = [] ∨ now = [] ∨ d ≠ now ∨ seenGen ≠ gen then some .stale else none

/-- One edit. -/
def apply {β : Type} [DecidableEq β] (bound : Nat) (text before after : List α)
    (seen : Option (List β)) (seenGen : Nat) (now : List β) (gen : Nat) : Outcome α :=
  match fresh seen seenGen now gen with
  | some why => .refused why
  | none =>
    if before = [] then .refused .empty
    else if after.length > bound - text.length then .refused .size
    else match hits text before with
      | [] => .refused .absent
      | [i] => .applied (text.take i ++ after ++ text.drop (i + before.length))
      | _ :: _ :: _ => .refused .ambiguous

/-- What the file holds after the host acts on an outcome. -/
def written (text : List α) : Outcome α → List α
  | .applied b => b
  | .refused _ => text

variable {β : Type} [DecidableEq β]

/-- A position is a hit exactly when the needle occurs there, and either the
needle is non-empty or the position lies inside the text. -/
theorem mem_hits {text before : List α} {i : Nat} :
    i ∈ hits text before ↔ OccursAt text before i ∧ (before ≠ [] ∨ i < text.length) := by
  unfold hits OccursAt
  simp only [List.mem_filter, List.mem_range, decide_eq_true_eq]
  constructor
  · rintro ⟨h, h'⟩; exact ⟨h', Or.inr h⟩
  · rintro ⟨⟨h1, h2⟩, h3⟩
    refine ⟨?_, h1, h2⟩
    rcases h3 with h3 | h3
    · have : 0 < before.length := List.length_pos_iff.mpr h3
      omega
    · exact h3

/-- An edit applies only to a non-empty `before` that occurs exactly once. -/
theorem unique_exact (bound : Nat) (text before after : List α) (seen : Option (List β))
    (sg : Nat) (now : List β) (g : Nat) (r : List α)
    (h : apply bound text before after seen sg now g = .applied r) :
    before ≠ [] ∧ ∃ i, hits text before = [i] := by
  unfold apply at h
  split at h
  · cases h
  · split at h
    · cases h
    · split at h
      · cases h
      · rename_i hb _
        split at h
        · cases h
        · rename_i i hi; exact ⟨hb, i, hi⟩
        · cases h

/-- Nothing outside the occurrence moves: the result is the bytes before
it, `after`, then the bytes after it. -/
theorem complement_unchanged (bound : Nat) (text before after : List α)
    (seen : Option (List β)) (sg : Nat) (now : List β) (g : Nat) (r : List α)
    (h : apply bound text before after seen sg now g = .applied r) :
    ∃ i, OccursAt text before i ∧ r = text.take i ++ after ++ text.drop (i + before.length) ∧
      text = text.take i ++ before ++ text.drop (i + before.length) := by
  unfold apply at h
  split at h
  · cases h
  · split at h
    · cases h
    · split at h
      · cases h
      · split at h
        · cases h
        · rename_i i hi
          cases h
          have hm : i ∈ hits text before := by rw [hi]; simp
          have ⟨⟨hl, hk⟩, _⟩ := mem_hits.mp hm
          refine ⟨i, ⟨hl, hk⟩, rfl, ?_⟩
          have hmid : (text.drop i).take before.length = before := by
            apply List.ext_getElem?
            intro k
            by_cases hkl : k < before.length
            · rw [List.getElem?_take_of_lt hkl, List.getElem?_drop, hk k hkl]
            · rw [List.getElem?_eq_none (by simp; omega), List.getElem?_eq_none (by omega)]
          have hd : text.drop i = before ++ text.drop (i + before.length) := by
            conv => lhs; rw [← List.take_append_drop before.length (text.drop i)]
            rw [hmid, List.drop_drop]
            try (congr 2; omega)
          conv => lhs; rw [← List.take_append_drop i text]
          rw [hd, List.append_assoc]
        · cases h

/-- A refused edit leaves the file's bytes as they were. -/
theorem refuse_identity (bound : Nat) (text before after : List α) (seen : Option (List β))
    (sg : Nat) (now : List β) (g : Nat) (why : Balk)
    (h : apply bound text before after seen sg now g = .refused why) :
    written text (apply bound text before after seen sg now g) = text := by
  rw [h]; rfl

/-- An edit is refused unless the session read the present bytes at the
present write generation: a read cannot be replayed after a write, even one
that restored the same bytes. -/
theorem stale_refused (bound : Nat) (text before after : List α) (seen : Option (List β))
    (sg : Nat) (now : List β) (g : Nat) (r : List α)
    (h : apply bound text before after seen sg now g = .applied r) :
    seen = some now ∧ now ≠ [] ∧ sg = g := by
  unfold apply fresh at h
  cases seen with
  | none => cases h
  | some d =>
    by_cases hc : d = [] ∨ now = [] ∨ d ≠ now ∨ sg ≠ g
    · simp [hc] at h
    · simp only [hc, if_false] at h
      simp only [not_or, ne_eq, Decidable.not_not] at hc
      exact ⟨by rw [hc.2.2.1], hc.2.1, hc.2.2.2⟩

end Calculus.Splice
