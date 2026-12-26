/-!
# An edit of the bytes it names: the draft laws
(docs/rfcs/2026-12-18-harness-effect-kernels.md, amendment of 26 December 2026)

A draft. It checks alone, with Lean's core and nothing else. When the kernel
lands this replaces the definitions and statements of
`proofs/Calculus/Splice.lean` over `crates/writfold-core/src/native/splice.rs`
and `splice/batch.rs`.

What changes. An edit needed a read of the file first, and its `before`
had to lie within the lines read. It needs neither now. An edit replaces
the single occurrence of `before` in the file's present bytes by `after`:
the bytes it removes are the bytes the call names, at the only place they
stand, and no other byte moves. That was proved before and is proved here
unchanged.

What stays is the other half of the old rule. An agent that holds a view
of the file (it read it, wrote it, or its own command was reported to have
changed it) edits only the file of that view: the same digest and the same
write generation. An agent with no view is answered exactly as one whose
view is current (`no_view_as_current`): a read is no longer a ticket.

No view is now the answer that permits, so the kernel is not told it by an
absence. The view has three values. `none`: the harness has told this
agent nothing about the file. `lost`: the harness is not sure what the
agent holds (after a resume, after a rewind, when its record cannot be
read), and that is never current. `had`: the digest and the write
generation of the file the agent was told about. And a file whose present
digest could not be taken is refused whatever the view.

Gone with the ticket: the flags of which bytes a read returned (`known`),
`Balk.unread`, `Balk.outside`, and the laws `within_read` and
`outside_refused`. `create` is as it was and is not repeated here.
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
  | stale | lost | empty | size | absent | ambiguous | nothing
  deriving DecidableEq

/-- What the harness holds of an agent's view of a file. -/
inductive View (β : Type) where
  /-- The harness has told this agent nothing about the file. -/
  | none
  /-- The harness is not sure what the agent holds. -/
  | lost
  /-- The file the agent was told about: its digest and write generation. -/
  | had (digest : List β) (generation : Nat)
  deriving DecidableEq

/-- Whether the edit may go on: `now` is the file's present digest (empty
when it could not be taken) and `gen` its write generation. A file with no
digest is refused whatever the view. A lost view is refused. A view that
is held must be of the present file. No view is no refusal. -/
def current {β : Type} [DecidableEq β] (view : View β) (now : List β) (gen : Nat) :
    Option Balk :=
  if now = [] then some .stale
  else match view with
    | .none => none
    | .lost => some .lost
    | .had d g => if d ≠ now ∨ g ≠ gen then some .stale else none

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

/-- One replacement's answer. -/
inductive Stepped (α : Type) where
  | done (text : List α)
  | balked (why : Balk)

/-- One replacement of the one occurrence. -/
def stepOne (bound : Nat) (text before after : List α) : Stepped α :=
  if before = [] then .balked .empty
  else if after.length > bound - text.length then .balked .size
  else match hits text before with
    | [] => .balked .absent
    | [i] => .done (text.take i ++ after ++ text.drop (i + before.length))
    | _ :: _ :: _ => .balked .ambiguous

/-- A batch's answer: the new bytes, or why not and at which replacement
(0-based; 0 for a refusal before any). -/
inductive Batch (α : Type) where
  | applied (text : List α)
  | refused (why : Balk) (at_ : Nat)
  deriving DecidableEq

/-- The replacements in the order written, each to what the earlier left. -/
def run (bound : Nat) : List (List α × List α) → Nat → List α → Batch α
  | [], _, text => .applied text
  | (b, a) :: es, n, text =>
    match stepOne bound text b a with
    | .done text' => run bound es (n + 1) text'
    | .balked why => .refused why n

/-- Several replacements as one edit. -/
def applyAll (bound : Nat) (text : List α) (edits : List (List α × List α))
    (view : View β) (now : List β) (gen : Nat) : Batch α :=
  match current view now gen with
  | some why => .refused why 0
  | none => if edits = [] then .refused .nothing 0 else run bound edits 0 text

/-- What the file holds after the host acts on a batch's answer. -/
def writtenAll (text : List α) : Batch α → List α
  | .applied b => b
  | .refused _ _ => text

/-- The replacements as they applied: each `before` occurred once, and the
next replacement starts from the result. -/
inductive Chain : List (List α × List α) → List α → List α → Prop where
  | nil (t : List α) : Chain [] t t
  | cons (b a : List α) (es : List (List α × List α)) (t r : List α) (i : Nat) :
      b ≠ [] → hits t b = [i] →
      Chain es (t.take i ++ a ++ t.drop (i + b.length)) r →
      Chain ((b, a) :: es) t r

/-! ## The view -/

/-- An edit that applied for an agent with a view was of the file of that
view: the same digest, not empty, and the same write generation. -/
theorem view_is_current (bound : Nat) (text : List α) (edits : List (List α × List α))
    (d : List β) (vg : Nat) (now : List β) (g : Nat) (r : List α)
    (h : applyAll bound text edits (.had d vg) now g = .applied r) :
    d ≠ [] ∧ d = now ∧ vg = g := by
  unfold applyAll current at h
  by_cases hn : now = []
  · simp [hn] at h
  · by_cases hs : d ≠ now ∨ vg ≠ g
    · simp [hn, hs] at h
    · simp only [not_or, ne_eq, Decidable.not_not] at hs
      exact ⟨by rw [hs.1]; exact hn, hs.1, hs.2⟩

/-- A file that is not the one of the agent's view is refused, whatever the
replacements: a `before` that occurs once does not help. Bytes another
writer changed since the view are never edited. -/
theorem stale_never_applies (bound : Nat) (text : List α) (edits : List (List α × List α))
    (d : List β) (vg : Nat) (now : List β) (g : Nat) (h : d ≠ now ∨ vg ≠ g) :
    applyAll bound text edits (.had d vg) now g = .refused .stale 0 := by
  unfold applyAll current
  by_cases hn : now = []
  · simp [hn]
  · simp [hn, h]

/-- A lost view never applies, whatever the file and the replacements. -/
theorem lost_never_applies (bound : Nat) (text : List α) (edits : List (List α × List α))
    (now : List β) (g : Nat) (r : List α) :
    applyAll bound text edits (.lost : View β) now g ≠ .applied r := by
  unfold applyAll current
  by_cases hn : now = []
  · simp [hn]
  · simp [hn]

/-- A lost view is told as lost, and not as a file that changed: nothing
says that it did. -/
theorem lost_says_lost (bound : Nat) (text : List α) (edits : List (List α × List α))
    (now : List β) (g : Nat) (hn : now ≠ []) :
    applyAll bound text edits (.lost : View β) now g = .refused .lost 0 := by
  unfold applyAll current
  simp [hn]

/-- A file whose present digest could not be taken is refused whatever the
view, with no view too: the answer that permits needs a file that was
read. -/
theorem no_digest_never_applies (bound : Nat) (text : List α) (edits : List (List α × List α))
    (view : View β) (g : Nat) :
    applyAll bound text edits view ([] : List β) g = .refused .stale 0 := by
  unfold applyAll current
  simp

/-- An agent with no view is answered exactly as one whose view is current:
a read is no ticket, and adds nothing to what an edit may do. No premise:
with no digest both are refused. -/
theorem no_view_as_current (bound : Nat) (text : List α) (edits : List (List α × List α))
    (now : List β) (g : Nat) :
    applyAll bound text edits (.none : View β) now g
      = applyAll bound text edits (.had now g) now g := by
  unfold applyAll current
  by_cases hn : now = []
  · simp [hn]
  · simp [hn]

/-- An edit with no replacement in it is refused. -/
theorem empty_batch_refused (bound : Nat) (text : List α) (view : View β) (now : List β) (g : Nat)
    (hc : current view now g = none) :
    applyAll bound text ([] : List (List α × List α)) view now g = .refused .nothing 0 := by
  unfold applyAll
  simp [hc]

/-! ## The bytes -/

/-- A replacement that is done is the one occurrence replaced. -/
theorem stepOne_done (bound : Nat) (text before after t' : List α)
    (h : stepOne bound text before after = .done t') :
    ∃ i, before ≠ [] ∧ hits text before = [i] ∧
      t' = text.take i ++ after ++ text.drop (i + before.length) := by
  unfold stepOne at h
  split at h
  · cases h
  · split at h
    · cases h
    · rename_i hb _
      split at h
      · cases h
      · rename_i i hi
        cases h
        exact ⟨i, hb, hi, rfl⟩
      · cases h

/-- The run's answer is a chain: if it applies, every step was one. -/
theorem run_applied (bound : Nat) (edits : List (List α × List α)) (n : Nat) (text r : List α)
    (h : run bound edits n text = .applied r) : Chain edits text r := by
  induction edits generalizing n text with
  | nil => simp only [run, Batch.applied.injEq] at h; subst h; exact .nil _
  | cons e es ih =>
    obtain ⟨b, a⟩ := e
    simp only [run] at h
    split at h
    · rename_i t' hs
      obtain ⟨i, hb, hi, rfl⟩ := stepOne_done _ _ _ _ _ hs
      exact .cons b a es _ r i hb hi (ih _ _ h)
    · cases h

/-- A batch changes the file only if every replacement applied, in order;
otherwise the file's bytes are as they were. -/
theorem all_or_nothing (bound : Nat) (text : List α) (edits : List (List α × List α))
    (view : View β) (now : List β) (g : Nat) :
    (∀ r, applyAll bound text edits view now g = .applied r → Chain edits text r) ∧
    (∀ why n, applyAll bound text edits view now g = .refused why n →
      writtenAll text (applyAll bound text edits view now g) = text) := by
  refine ⟨fun r h => ?_, fun why n h => by rw [h]; rfl⟩
  unfold applyAll at h
  split at h
  · cases h
  · split at h
    · cases h
    · exact run_applied _ _ _ _ _ h

/-- Each `before` occurs exactly once, and is non-empty, in the bytes it is
applied to (the bytes the earlier replacements left). -/
theorem chain_unique_exact (edits : List (List α × List α)) (t r : List α)
    (h : Chain edits t r) :
    ∀ n e, edits[n]? = some e → ∃ t', Chain (edits.drop n) t' r ∧
      e.1 ≠ [] ∧ ∃ i, hits t' e.1 = [i] := by
  induction h with
  | nil => intro n e he; simp at he
  | cons b a es t r i hb hi _ ih =>
    intro n e he
    cases n with
    | zero =>
      simp only [List.getElem?_cons_zero, Option.some.injEq] at he
      subst he
      exact ⟨t, .cons b a es t r i hb hi ‹_›, hb, i, hi⟩
    | succ n =>
      simp only [List.getElem?_cons_succ] at he
      exact ih n e he

/-- A replacement changes only its occurrence: the bytes before it, then
`after`, then the bytes after it. -/
theorem chain_complement (b a : List α) (es : List (List α × List α)) (t r : List α)
    (h : Chain ((b, a) :: es) t r) :
    ∃ i, hits t b = [i] ∧ t = t.take i ++ b ++ t.drop (i + b.length) ∧
      Chain es (t.take i ++ a ++ t.drop (i + b.length)) r := by
  cases h with
  | cons _ _ _ _ _ i hb hi hc =>
    have hm : i ∈ hits t b := by rw [hi]; simp
    have ⟨⟨hl, hkk⟩, _⟩ := mem_hits.mp hm
    refine ⟨i, hi, ?_, hc⟩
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

/-- Each `before` occurs exactly once, and is non-empty, in the bytes it is
applied to. -/
theorem each_unique_exact (bound : Nat) (text : List α) (edits : List (List α × List α))
    (view : View β) (now : List β) (g : Nat) (r : List α)
    (h : applyAll bound text edits view now g = .applied r) :
    ∀ n e, edits[n]? = some e → ∃ t', Chain (edits.drop n) t' r ∧
      e.1 ≠ [] ∧ ∃ i, hits t' e.1 = [i] :=
  chain_unique_exact edits text r ((all_or_nothing bound text edits view now g).1 r h)

/-- A replacement changes only its occurrence. -/
theorem complement_unchanged_all (bound : Nat) (text : List α) (b a : List α)
    (es : List (List α × List α)) (view : View β) (now : List β) (g : Nat)
    (r : List α) (h : applyAll bound text ((b, a) :: es) view now g = .applied r) :
    ∃ i, hits text b = [i] ∧ text = text.take i ++ b ++ text.drop (i + b.length) ∧
      Chain es (text.take i ++ a ++ text.drop (i + b.length)) r :=
  chain_complement b a es text r
    ((all_or_nothing bound text ((b, a) :: es) view now g).1 r h)

/-- What an edit of one replacement proves, read or not: the bytes it
removed are the bytes the call named, they stood at the one place where
they occur in the file, and every other byte is as it was. -/
theorem removed_is_named (bound : Nat) (text b a : List α) (view : View β)
    (now : List β) (g : Nat) (r : List α)
    (h : applyAll bound text [(b, a)] view now g = .applied r) :
    b ≠ [] ∧ ∃ i, hits text b = [i] ∧
      text = text.take i ++ b ++ text.drop (i + b.length) ∧
      r = text.take i ++ a ++ text.drop (i + b.length) := by
  unfold applyAll at h
  split at h
  · cases h
  · simp only [List.cons_ne_nil, ↓reduceIte, run] at h
    split at h
    · rename_i t' hs
      obtain ⟨i, hb, hi, rfl⟩ := stepOne_done _ _ _ _ _ hs
      simp only [Batch.applied.injEq] at h
      obtain ⟨j, hj, ht, _⟩ := chain_complement b a [] text _ (.cons b a [] text _ i hb hi (.nil _))
      have : j = i := by rw [hi] at hj; simpa using hj.symm
      subst this
      exact ⟨hb, j, hi, ht, h.symm⟩
    · cases h

/-- Replacements are applied in the order written: the second is judged
against the bytes the first left, so a first replacement that makes the
second's `before` occur twice refuses the whole edit at the second. -/
theorem order_is_written (bound : Nat) (t b1 a1 b2 a2 t1 : List α)
    (view : View β) (now : List β) (g : Nat)
    (hf : current view now g = none)
    (h1 : stepOne bound t b1 a1 = .done t1)
    (hb2 : b2 ≠ []) (hs : ¬ a2.length > bound - t1.length)
    (x y : Nat) (rest : List Nat) (hm : hits t1 b2 = x :: y :: rest) :
    applyAll bound t [(b1, a1), (b2, a2)] view now g = .refused .ambiguous 1 := by
  unfold applyAll
  simp only [hf, List.cons_ne_nil, ↓reduceIte, run, h1]
  unfold stepOne
  simp [hb2, hs, hm]

/-! ## Instances

Ground cases, each decided by evaluation: no law above holds only because
its premise is never true, and a mutant that fails only a proof script, and
no instance, has not been shown to change anything. The file is `[1, 2, 3]`
and its digest `[7]`. -/

section Instances

def no : View Nat := .none

-- No view: the edit applies, on the one occurrence.
example : applyAll 100 [1, 2, 3] [([2], [9])] no [7] 0 = .applied [1, 9, 3] := by decide
-- A current view: the same answer.
example : applyAll 100 [1, 2, 3] [([2], [9])] (.had [7] 4) [7] 4 = .applied [1, 9, 3] := by decide
-- A view of other bytes: refused, though `before` occurs once.
example : applyAll 100 [1, 2, 3] [([2], [9])] (.had [6] 0) [7] 0 = .refused .stale 0 := by decide
-- A view from before a write of this session: refused, though the bytes are the same.
example : applyAll 100 [1, 2, 3] [([2], [9])] (.had [7] 0) [7] 1 = .refused .stale 0 := by decide
-- A lost view: refused, and told as lost.
example : applyAll 100 [1, 2, 3] [([2], [9])] (.lost : View Nat) [7] 0 = .refused .lost 0 := by
  decide
-- No digest of the file: refused, with no view, a lost one and a held one.
example : applyAll 100 [1, 2, 3] [([2], [9])] no [] 0 = .refused .stale 0 := by decide
example : applyAll 100 [1, 2, 3] [([2], [9])] (.lost : View Nat) [] 0 = .refused .stale 0 := by
  decide
example : applyAll 100 [1, 2, 3] [([2], [9])] (.had [] 0 : View Nat) [] 0 = .refused .stale 0 := by
  decide
-- More than one occurrence, overlapping ones too, and none.
example : applyAll 100 [1, 2, 2] [([2], [9])] no [7] 0 = .refused .ambiguous 0 := by decide
example : applyAll 100 [1, 1, 1] [([1, 1], [9])] no [7] 0 = .refused .ambiguous 0 := by decide
example : applyAll 100 [1, 2, 3] [([5], [9])] no [7] 0 = .refused .absent 0 := by decide
example : applyAll 100 [1, 2, 3] [([], [9])] no [7] 0 = .refused .empty 0 := by decide
example : applyAll 4 [1, 2, 3] [([2], [9, 9])] no [7] 0 = .refused .size 0 := by decide
example : applyAll 100 [1, 2, 3] ([] : List (List Nat × List Nat)) no [7] 0 = .refused .nothing 0 := by
  decide
-- In the order written: the first makes the second's `before` occur twice.
example : applyAll 100 [1, 2, 3] [([2], [3]), ([3], [4])] no [7] 0 = .refused .ambiguous 1 := by
  decide
-- All applied, each to what the earlier left.
example : applyAll 100 [1, 2, 3] [([1], [5]), ([3], [6])] no [7] 0 = .applied [5, 2, 6] := by
  decide
example : applyAll 100 [1, 2, 3] [([2], [3, 3]), ([3, 3, 3], [])] no [7] 0 = .applied [1] := by
  decide
-- A longer `before`, replaced whole.
example : applyAll 100 [1, 2, 3, 4] [([2, 3], [])] no [7] 0 = .applied [1, 4] := by decide

end Instances

end Calculus.Splice
