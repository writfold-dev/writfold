import Calculus.Word
/-!
# An edit within what was read (#455, #535, docs/rfcs/2026-12-18-harness-effect-kernels.md)

An edit replaces the single occurrence of `before` in a file's present
bytes by `after`, and only when the session's read is of exactly these
bytes at this write generation. Nothing outside the occurrence moves.
Overlapping occurrences count, so `aa` in `aaa` is ambiguous. `bound` is
the largest length the host can hold: an edit whose result could exceed it
is refused rather than attempted.

Several replacements are one edit (#535): `applyAll` applies them in the
order written, each to the bytes the earlier ones left, and the file
changes only if every one applies. The session's read is a mask of which
bytes it returned (`known`, one flag a byte): an occurrence must lie wholly
within them, so a partial read licenses only the lines it returned. Bytes
an edit writes are known to the session. `create` makes a file that is not
there and never overwrites one.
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
  | unread | stale | empty | size | absent | ambiguous | outside | nothing
  deriving DecidableEq

/-- The session's read is of the present file: equal non-empty digests and
the same write generation. -/
def fresh {β : Type} [DecidableEq β] (seen : Option (List β)) (seenGen : Nat) (now : List β)
    (gen : Nat) : Option Balk :=
  match seen with
  | none => some .unread
  | some d => if d = [] ∨ now = [] ∨ d ≠ now ∨ seenGen ≠ gen then some .stale else none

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


/-! ## Several replacements, within what was read (#535) -/

/-- Every byte of `known[i, i+n)` was returned to the session. -/
def AllKnown (known : List Bool) (i n : Nat) : Prop :=
  i + n ≤ known.length ∧ ∀ k, k < n → known[i + k]? = some true

instance (known : List Bool) (i n : Nat) : Decidable (AllKnown known i n) := by
  unfold AllKnown; infer_instance

/-- The flags after a replacement: those of the bytes around it, and the
replacement's own bytes known (the session wrote them). -/
def knownAfter (known : List Bool) (i n m : Nat) : List Bool :=
  known.take i ++ List.replicate m true ++ known.drop (i + n)

/-- One replacement of one occurrence, with the flags that go with it. -/
inductive Stepped (α : Type) where
  | done (text : List α) (known : List Bool)
  | balked (why : Balk)

/-- One replacement: the checks of an edit, then the occurrence must lie
within the bytes the session returned. -/
def stepOne (bound : Nat) (text : List α) (known : List Bool) (before after : List α) :
    Stepped α :=
  if before = [] then .balked .empty
  else if after.length > bound - text.length then .balked .size
  else match hits text before with
    | [] => .balked .absent
    | [i] =>
      if AllKnown known i before.length then
        .done (text.take i ++ after ++ text.drop (i + before.length))
          (knownAfter known i before.length after.length)
      else .balked .outside
    | _ :: _ :: _ => .balked .ambiguous

/-- A batch's answer: the new bytes and flags, or why not and at which
replacement (0-based; 0 for a refusal before any). -/
inductive Batch (α : Type) where
  | applied (text : List α) (known : List Bool)
  | refused (why : Balk) (at_ : Nat)

/-- The replacements in the order written, each to what the earlier left. -/
def run (bound : Nat) : List (List α × List α) → Nat → List α → List Bool → Batch α
  | [], _, text, known => .applied text known
  | (b, a) :: es, n, text, known =>
    match stepOne bound text known b a with
    | .done text' known' => run bound es (n + 1) text' known'
    | .balked why => .refused why n

/-- Several replacements as one edit. -/
def applyAll {β : Type} [DecidableEq β] (bound : Nat) (text : List α) (known : List Bool)
    (edits : List (List α × List α)) (seen : Option (List β)) (seenGen : Nat) (now : List β)
    (gen : Nat) : Batch α :=
  match fresh seen seenGen now gen with
  | some why => .refused why 0
  | none =>
    if known.length ≠ text.length then .refused .stale 0
    else if edits = [] then .refused .nothing 0
    else run bound edits 0 text known

/-- What the file holds after the host acts on a batch's answer. -/
def writtenAll (text : List α) : Batch α → List α
  | .applied b _ => b
  | .refused _ _ => text

/-- The replacements as they applied: each `before` occurred once, wholly
within the flagged bytes, and the next replacement starts from the result. -/
inductive Chain : List (List α × List α) → List α → List Bool → List α → List Bool → Prop where
  | nil (t : List α) (k : List Bool) : Chain [] t k t k
  | cons (b a : List α) (es : List (List α × List α)) (t : List α) (k : List Bool)
      (r : List α) (rk : List Bool) (i : Nat) :
      b ≠ [] → hits t b = [i] → AllKnown k i b.length →
      Chain es (t.take i ++ a ++ t.drop (i + b.length)) (knownAfter k i b.length a.length) r rk →
      Chain ((b, a) :: es) t k r rk

/-- A replacement that is done is a unique, flagged occurrence replaced. -/
theorem stepOne_done (bound : Nat) (text : List α) (known : List Bool) (before after : List α)
    (t' : List α) (k' : List Bool) (h : stepOne bound text known before after = .done t' k') :
    ∃ i, before ≠ [] ∧ hits text before = [i] ∧ AllKnown known i before.length ∧
      t' = text.take i ++ after ++ text.drop (i + before.length) ∧
      k' = knownAfter known i before.length after.length := by
  unfold stepOne at h
  split at h
  · cases h
  · split at h
    · cases h
    · rename_i hb _
      split at h
      · cases h
      · rename_i i hi
        split at h
        · rename_i hk
          cases h
          exact ⟨i, hb, hi, hk, rfl, rfl⟩
        · cases h
      · cases h

/-- The run's answer is a chain: if it applies, every step was one. -/
theorem run_applied (bound : Nat) (edits : List (List α × List α)) (n : Nat) (text : List α)
    (known : List Bool) (r : List α) (rk : List Bool)
    (h : run bound edits n text known = .applied r rk) : Chain edits text known r rk := by
  induction edits generalizing n text known with
  | nil => simp only [run, Batch.applied.injEq] at h; obtain ⟨rfl, rfl⟩ := h; exact .nil _ _
  | cons e es ih =>
    obtain ⟨b, a⟩ := e
    simp only [run] at h
    split at h
    · rename_i t' k' hs
      obtain ⟨i, hb, hi, hk, rfl, rfl⟩ := stepOne_done _ _ _ _ _ _ _ hs
      exact .cons b a es _ _ r rk i hb hi hk (ih _ _ _ h)
    · cases h

/-- A batch changes the file only if every replacement applied, in order;
otherwise the file's bytes are as they were. -/
theorem all_or_nothing (bound : Nat) (text : List α) (known : List Bool)
    (edits : List (List α × List α)) (seen : Option (List β)) (sg : Nat) (now : List β) (g : Nat) :
    (∀ r rk, applyAll bound text known edits seen sg now g = .applied r rk →
      Chain edits text known r rk) ∧
    (∀ why n, applyAll bound text known edits seen sg now g = .refused why n →
      writtenAll text (applyAll bound text known edits seen sg now g) = text) := by
  refine ⟨fun r rk h => ?_, fun why n h => by rw [h]; rfl⟩
  unfold applyAll at h
  split at h
  · cases h
  · split at h
    · cases h
    · split at h
      · cases h
      · exact run_applied _ _ _ _ _ _ _ h

/-- Each `before` occurs exactly once, and is non-empty, in the bytes it is
applied to (the bytes the earlier replacements left). -/
theorem chain_unique_exact (edits : List (List α × List α)) (t : List α) (k : List Bool)
    (r : List α) (rk : List Bool) (h : Chain edits t k r rk) :
    ∀ n e, edits[n]? = some e → ∃ t' k', Chain (edits.drop n) t' k' r rk ∧
      e.1 ≠ [] ∧ ∃ i, hits t' e.1 = [i] := by
  induction h with
  | nil => intro n e he; simp at he
  | cons b a es t k r rk i hb hi hk _ ih =>
    intro n e he
    cases n with
    | zero =>
      simp only [List.getElem?_cons_zero, Option.some.injEq] at he
      subst he
      exact ⟨t, k, .cons b a es t k r rk i hb hi hk ‹_›, hb, i, hi⟩
    | succ n =>
      simp only [List.getElem?_cons_succ] at he
      exact ih n e he

/-- A replacement changes only its occurrence: the bytes before it, then
`after`, then the bytes after it. -/
theorem chain_complement (b a : List α) (es : List (List α × List α)) (t : List α)
    (k : List Bool) (r : List α) (rk : List Bool) (h : Chain ((b, a) :: es) t k r rk) :
    ∃ i, OccursAt t b i ∧ t = t.take i ++ b ++ t.drop (i + b.length) ∧
      Chain es (t.take i ++ a ++ t.drop (i + b.length)) (knownAfter k i b.length a.length) r rk := by
  cases h with
  | cons _ _ _ _ _ _ _ i hb hi hk hc =>
    have hm : i ∈ hits t b := by rw [hi]; simp
    have ⟨⟨hl, hkk⟩, _⟩ := mem_hits.mp hm
    refine ⟨i, ⟨hl, hkk⟩, ?_, hc⟩
    have hmid : (t.drop i).take b.length = b := by
      apply List.ext_getElem?
      intro j
      by_cases hjl : j < b.length
      · rw [List.getElem?_take_of_lt hjl, List.getElem?_drop, hkk j hjl]
      · rw [List.getElem?_eq_none (by simp; omega), List.getElem?_eq_none (by omega)]
    have hd : t.drop i = b ++ t.drop (i + b.length) := by
      conv => lhs; rw [← List.take_append_drop b.length (t.drop i)]
      rw [hmid, List.drop_drop]
      try (congr 2; omega)
    conv => lhs; rw [← List.take_append_drop i t]
    rw [hd, List.append_assoc]

/-- An occurrence is replaced only if every byte of it was returned to the
session: a partial read licenses the lines it returned and no others. -/
theorem chain_within_read (b a : List α) (es : List (List α × List α)) (t : List α) (k : List Bool)
    (r : List α) (rk : List Bool) (h : Chain ((b, a) :: es) t k r rk) :
    ∃ i, hits t b = [i] ∧ AllKnown k i b.length ∧
      ∀ j, j < b.length → k[i + j]? = some true := by
  cases h with
  | cons _ _ _ _ _ _ _ i _ hi hk _ => exact ⟨i, hi, hk, hk.2⟩

/-- A unique occurrence that is not wholly within the returned bytes is
refused, and the file is unchanged. -/
theorem outside_refused_step (bound : Nat) (t : List α) (k : List Bool) (b a : List α) (i : Nat)
    (hb : b ≠ []) (hs : ¬ a.length > bound - t.length) (hi : hits t b = [i])
    (hk : ¬ AllKnown k i b.length) :
    stepOne bound t k b a = .balked .outside := by
  unfold stepOne
  simp [hb, hs, hi, hk]

/-- The flags stay aligned with the bytes. -/
theorem known_aligned (bound : Nat) (t : List α) (k : List Bool) (b a : List α)
    (t' : List α) (k' : List Bool) (hl : k.length = t.length)
    (h : stepOne bound t k b a = .done t' k') : k'.length = t'.length := by
  obtain ⟨i, hb, hi, hk, rfl, rfl⟩ := stepOne_done _ _ _ _ _ _ _ h
  have hm : i ∈ hits t b := by rw [hi]; simp
  have ⟨⟨hle, _⟩, _⟩ := mem_hits.mp hm
  simp only [knownAfter, List.length_append, List.length_take, List.length_replicate,
    List.length_drop]
  omega

/-- Replacements are applied in the order written: the second is judged
against the bytes the first left, so a first replacement that makes the
second's `before` occur twice refuses the whole edit at the second. -/
theorem order_is_written (bound : Nat) (t : List α) (k : List Bool) (b1 a1 b2 a2 : List α)
    (t1 : List α) (k1 : List Bool) (seen : Option (List β)) (sg : Nat) (now : List β) (g : Nat)
    (hf : fresh seen sg now g = none) (hl : k.length = t.length)
    (h1 : stepOne bound t k b1 a1 = .done t1 k1)
    (hb2 : b2 ≠ []) (hs : ¬ a2.length > bound - t1.length)
    (x y : Nat) (rest : List Nat) (hm : hits t1 b2 = x :: y :: rest) :
    applyAll bound t k [(b1, a1), (b2, a2)] seen sg now g = .refused .ambiguous 1 := by
  unfold applyAll
  simp only [hf, hl, ne_eq, not_true_eq_false, ↓reduceIte, List.cons_ne_nil, run, h1]
  unfold stepOne
  simp [hb2, hs, hm]

/-- A unique occurrence that is not wholly within the returned bytes is
refused by the whole edit. -/
theorem outside_refused (bound : Nat) (t : List α) (k : List Bool) (b a : List α) (i : Nat)
    (seen : Option (List β)) (sg : Nat) (now : List β) (g : Nat)
    (hf : fresh seen sg now g = none) (hl : k.length = t.length)
    (hb : b ≠ []) (hs : ¬ a.length > bound - t.length) (hi : hits t b = [i])
    (hk : ¬ AllKnown k i b.length) :
    applyAll bound t k [(b, a)] seen sg now g = .refused .outside 0 := by
  unfold applyAll
  simp only [hf, hl, ne_eq, not_true_eq_false, ↓reduceIte, List.cons_ne_nil, run,
    outside_refused_step bound t k b a i hb hs hi hk]

/-- Each `before` occurs exactly once, and is non-empty, in the bytes it is
applied to (the bytes the earlier replacements left). -/
theorem each_unique_exact (bound : Nat) (text : List α) (known : List Bool)
    (edits : List (List α × List α)) (seen : Option (List β)) (sg : Nat) (now : List β) (g : Nat)
    (r : List α) (rk : List Bool)
    (h : applyAll bound text known edits seen sg now g = .applied r rk) :
    ∀ n e, edits[n]? = some e → ∃ t' k', Chain (edits.drop n) t' k' r rk ∧
      e.1 ≠ [] ∧ ∃ i, hits t' e.1 = [i] :=
  chain_unique_exact edits text known r rk ((all_or_nothing bound text known edits seen sg now g).1
    r rk h)

/-- A replacement changes only its occurrence: the bytes before it, then
`after`, then the bytes after it. -/
theorem complement_unchanged_all (bound : Nat) (text : List α) (known : List Bool)
    (b a : List α) (es : List (List α × List α)) (seen : Option (List β)) (sg : Nat)
    (now : List β) (g : Nat) (r : List α) (rk : List Bool)
    (h : applyAll bound text known ((b, a) :: es) seen sg now g = .applied r rk) :
    ∃ i, OccursAt text b i ∧ text = text.take i ++ b ++ text.drop (i + b.length) ∧
      Chain es (text.take i ++ a ++ text.drop (i + b.length))
        (knownAfter known i b.length a.length) r rk :=
  chain_complement b a es text known r rk
    ((all_or_nothing bound text known ((b, a) :: es) seen sg now g).1 r rk h)

/-- An occurrence is replaced only if every byte of it was returned to the
session: a partial read licenses the lines it returned and no others. -/
theorem within_read (bound : Nat) (text : List α) (known : List Bool) (b a : List α)
    (es : List (List α × List α)) (seen : Option (List β)) (sg : Nat) (now : List β) (g : Nat)
    (r : List α) (rk : List Bool)
    (h : applyAll bound text known ((b, a) :: es) seen sg now g = .applied r rk) :
    ∃ i, hits text b = [i] ∧ AllKnown known i b.length ∧
      ∀ j, j < b.length → known[i + j]? = some true :=
  chain_within_read b a es text known r rk
    ((all_or_nothing bound text known ((b, a) :: es) seen sg now g).1 r rk h)

/-! ## A new file -/

/-- What a create answers. -/
inductive Made (α : Type) where
  | created (bytes : List α)
  | exists_

/-- A new file's bytes are `after`, and only when there is no file. -/
def create (present : Bool) (after : List α) : Made α :=
  if present then .exists_ else .created after

omit [DecidableEq α] in
/-- A create never overwrites: it applies only when the path is absent. -/
theorem create_needs_absent (present : Bool) (after r : List α)
    (h : create present after = .created r) : present = false := by
  unfold create at h
  split at h
  · cases h
  · rename_i hp; simpa using hp

omit [DecidableEq α] in
/-- The new file's bytes are exactly `after`. -/
theorem create_exact (present : Bool) (after r : List α)
    (h : create present after = .created r) : r = after := by
  unfold create at h
  split at h
  · cases h
  · cases h; rfl


end Calculus.Splice
