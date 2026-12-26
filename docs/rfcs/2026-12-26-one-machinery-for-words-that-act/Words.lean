/-!
# Words that act, and lists that filter: the draft laws

Draft for the RFC beside this file. Core Lean only. It checks alone and
is called by nothing.

Six decisions, each one total function:

1. `spans`: which words of a draft begin with a trigger. One pass, both
   triggers. The draft is given as the kind of each byte, so a folded
   paste is a kind and not a range.
2. `acts`: which of those words act when the draft is sent. The marks
   in the prompt and the effects at the send are two columns of this
   one list.
3. `pick`: what taking a row does to the draft.
4. `cls` and `sub`: whether a candidate matches the letters, and how
   well.
5. `shown`: the rows of a list, in order, within its bound.
6. `enter`: which row Enter takes.
-/

namespace Calculus.Words

/-! ## 1. The words of a draft -/

inductive Trigger where
  | slash
  | mention
  deriving DecidableEq, Repr

/-- What a byte of the draft is to the tokenizer. -/
inductive Kind where
  /-- A blank: it ends every word, and a word may begin after it. -/
  | blank
  /-- An opening bracket: a word may begin after it. -/
  | opens
  /-- A quote: a word may begin after it, and a word may end before it. -/
  | quote
  /-- `,;!?)]}`: a word may end before it. -/
  | closes
  /-- `/` -/
  | slash
  /-- `@` -/
  | atsign
  /-- A letter of every word: letters, digits, `-_.:`, bytes from 0x80. -/
  | letter
  /-- Any other byte: a letter of an `@` word only. -/
  | mark
  /-- A byte of a folded paste: it ends every word, is in none, and a
  word may begin after it. -/
  | fold
  /-- A byte of a pick the editor holds, after its opener: a letter of
  its word whatever it is, so a path with a blank is one word. -/
  | held
  deriving DecidableEq, Repr

structure Span where
  trigger : Trigger
  /-- The opener's byte. -/
  beg : Nat
  /-- The byte after the last letter. -/
  stop : Nat
  deriving DecidableEq, Repr

/-- The trigger a byte opens. -/
def opener : Kind → Option Trigger
  | .slash => some .slash
  | .atsign => some .mention
  | .blank => none
  | .opens => none
  | .quote => none
  | .closes => none
  | .letter => none
  | .mark => none
  | .fold => none
  | .held => none

/-- Whether a word may begin after this byte. -/
def frees : Kind → Bool
  | .blank => true
  | .opens => true
  | .quote => true
  | .fold => true
  | .closes => false
  | .slash => false
  | .atsign => false
  | .letter => false
  | .mark => false
  | .held => false

/-- A byte that is in no word and ends every word. -/
def sep : Kind → Bool
  | .blank => true
  | .fold => true
  | .opens => false
  | .quote => false
  | .closes => false
  | .slash => false
  | .atsign => false
  | .letter => false
  | .mark => false
  | .held => false

/-- Whether a byte goes on a word of this trigger. -/
def letter : Trigger → Kind → Bool
  | .slash, .letter => true
  | .slash, .blank => false
  | .slash, .opens => false
  | .slash, .quote => false
  | .slash, .closes => false
  | .slash, .slash => false
  | .slash, .atsign => false
  | .slash, .mark => false
  | .slash, .fold => false
  | .slash, .held => true
  | .mention, .blank => false
  | .mention, .fold => false
  | .mention, .opens => true
  | .mention, .quote => true
  | .mention, .closes => true
  | .mention, .slash => true
  | .mention, .atsign => true
  | .mention, .letter => true
  | .mention, .mark => true
  | .mention, .held => true

/-- The word that is open, closed at byte `i`. -/
def close (cur : Option (Trigger × Nat)) (i : Nat) : List Span :=
  match cur with
  | some (t, a) => [⟨t, a, i⟩]
  | none => []

/-- The trigger of the word that begins at this byte, if one does. A `/`
begins none inside an `@` word: a path may hold `(/`. -/
def begins (k : Kind) (free : Bool) (cur : Option (Trigger × Nat)) : Option Trigger :=
  match opener k, free, cur with
  | some .slash, true, some (.mention, _) => none
  | some t, true, _ => some t
  | _, _, _ => none

/-- One byte of the pass, at byte `i`. `free`: a word may begin here.
`cur`: the word that is open, and where it began. It gives the word
that ends here, if one does, and what the next byte finds. -/
def step (k : Kind) (i : Nat) (free : Bool) (cur : Option (Trigger × Nat)) :
    List Span × Bool × Option (Trigger × Nat) :=
  match begins k free cur with
  | some t => (close cur i, false, some (t, i))
  | none =>
    match cur with
    | some (t, a) =>
      if letter t k then ([], frees k, some (t, a)) else ([⟨t, a, i⟩], frees k, none)
    | none => ([], frees k, none)

/-- One pass over the kinds from byte `i`. -/
def scan : List Kind → Nat → Bool → Option (Trigger × Nat) → List Span
  | [], i, _, cur => close cur i
  | k :: rest, i, free, cur =>
    (step k i free cur).1 ++ scan rest (i + 1) (step k i free cur).2.1 (step k i free cur).2.2

/-- The words of a draft. -/
def spans (ks : List Kind) : List Span := scan ks 0 true none

/-- Spans in order: each begins at or after `lo`, holds at least its
opener, and the next begins at or after its end. -/
def Apart : Nat → List Span → Prop
  | _, [] => True
  | lo, s :: rest => lo ≤ s.beg ∧ s.beg < s.stop ∧ Apart s.stop rest

theorem apart_mono {lo lo' : Nat} (h : lo' ≤ lo) : ∀ {l : List Span}, Apart lo l → Apart lo' l
  | [], _ => trivial
  | _ :: _, ⟨a, b, c⟩ => ⟨Nat.le_trans h a, b, c⟩

/-- Where the spans of a scan begin at the earliest. -/
def low (cur : Option (Trigger × Nat)) (i : Nat) : Nat :=
  match cur with
  | some (_, a) => a
  | none => i

/-- The open word began before the byte the scan is at. -/
def Before (cur : Option (Trigger × Nat)) (i : Nat) : Prop :=
  match cur with
  | some (_, a) => a < i
  | none => True

/-- What one byte gives: no word, and the next begins no earlier; or
the open word, closed here, and the next begins here or later. -/
theorem step_facts (k : Kind) (i : Nat) (free : Bool) (cur : Option (Trigger × Nat))
    (h : Before cur i) :
    Before (step k i free cur).2.2 (i + 1) ∧
      (((step k i free cur).1 = [] ∧ low cur i ≤ low (step k i free cur).2.2 (i + 1)) ∨
        (∃ t a, a < i ∧ low cur i = a ∧ (step k i free cur).1 = [⟨t, a, i⟩]
          ∧ i ≤ low (step k i free cur).2.2 (i + 1))) := by
  cases hb : begins k free cur with
  | some t =>
    have e : step k i free cur = (close cur i, false, some (t, i)) := by simp [step, hb]
    rw [e]
    cases cur with
    | none => exact ⟨Nat.lt_succ_self i, Or.inl ⟨rfl, Nat.le_refl i⟩⟩
    | some p =>
      obtain ⟨t0, a⟩ := p
      exact ⟨Nat.lt_succ_self i, Or.inr ⟨t0, a, h, rfl, rfl, Nat.le_refl i⟩⟩
  | none =>
    cases cur with
    | none =>
      have e : step k i free none = ([], frees k, none) := by simp [step, hb]
      rw [e]
      exact ⟨trivial, Or.inl ⟨rfl, Nat.le_succ i⟩⟩
    | some p =>
      obtain ⟨t0, a⟩ := p
      by_cases hl : letter t0 k = true
      · have e : step k i free (some (t0, a)) = ([], frees k, some (t0, a)) := by simp [step, hb, hl]
        rw [e]
        exact ⟨Nat.lt_succ_of_lt h, Or.inl ⟨rfl, Nat.le_refl a⟩⟩
      · have e : step k i free (some (t0, a)) = ([⟨t0, a, i⟩], frees k, none) := by
          simp [step, hb, hl]
        rw [e]
        exact ⟨trivial, Or.inr ⟨t0, a, h, rfl, rfl, Nat.le_succ i⟩⟩

theorem scan_apart : ∀ (ks : List Kind) (i : Nat) (free : Bool) (cur : Option (Trigger × Nat)),
    Before cur i → Apart (low cur i) (scan ks i free cur) := by
  intro ks
  induction ks with
  | nil =>
    intro i free cur h
    cases cur with
    | none => exact trivial
    | some p => exact ⟨Nat.le_refl _, h, trivial⟩
  | cons k rest ih =>
    intro i free cur h
    have facts := step_facts k i free cur h
    have tail := ih (i + 1) (step k i free cur).2.1 (step k i free cur).2.2 facts.1
    unfold scan
    cases facts.2 with
    | inl none_ =>
      rw [none_.1]
      exact apart_mono none_.2 tail
    | inr one =>
      obtain ⟨t, a, lt, lo, e, next⟩ := one
      rw [e, lo]
      exact ⟨Nat.le_refl a, lt, apart_mono next tail⟩

/-- **The words never overlap,** each holds its opener, and they stand
in the draft's order. -/
theorem spans_apart (ks : List Kind) : Apart 0 (spans ks) :=
  scan_apart ks 0 true none trivial

theorem step_stop (k : Kind) (i : Nat) (free : Bool) (cur : Option (Trigger × Nat)) :
    ∀ s ∈ (step k i free cur).1, s.stop = i := by
  intro s hs
  unfold step at hs
  cases hb : begins k free cur with
  | some t =>
    simp only [hb] at hs
    cases cur with
    | none => simp [close] at hs
    | some p => simp [close] at hs; simp [hs]
  | none =>
    simp only [hb] at hs
    cases cur with
    | none => simp at hs
    | some p =>
      obtain ⟨t0, a⟩ := p
      by_cases hl : letter t0 k = true
      · simp [hl] at hs
      · simp [hl] at hs; simp [hs]

theorem scan_within : ∀ (ks : List Kind) (i : Nat) (free : Bool) (cur : Option (Trigger × Nat)),
    ∀ s ∈ scan ks i free cur, s.stop ≤ i + ks.length := by
  intro ks
  induction ks with
  | nil =>
    intro i free cur s hs
    cases cur with
    | none => simp [scan, close] at hs
    | some p => simp [scan, close] at hs; simp [hs]
  | cons k rest ih =>
    intro i free cur s hs
    unfold scan at hs
    simp only [List.length_cons]
    cases List.mem_append.mp hs with
    | inl here => have := step_stop k i free cur s here; omega
    | inr later => have := ih (i + 1) _ _ s later; omega

/-- **Every word ends inside the draft.** -/
theorem spans_within (ks : List Kind) : ∀ s ∈ spans ks, s.stop ≤ ks.length := by
  intro s hs
  have := scan_within ks 0 true none s hs
  omega

/-- A span moved `d` bytes to the right. -/
def shift (d : Nat) (s : Span) : Span := ⟨s.trigger, s.beg + d, s.stop + d⟩

def shiftCur (d : Nat) : Option (Trigger × Nat) → Option (Trigger × Nat)
  | some (t, a) => some (t, a + d)
  | none => none

theorem close_shift (d : Nat) (cur : Option (Trigger × Nat)) (i : Nat) :
    close (shiftCur d cur) (i + d) = (close cur i).map (shift d) := by
  cases cur with
  | none => rfl
  | some p => rfl

theorem begins_shift (d : Nat) (k : Kind) (free : Bool) (cur : Option (Trigger × Nat)) :
    begins k free (shiftCur d cur) = begins k free cur := by
  cases cur with
  | none => rfl
  | some p =>
    obtain ⟨t, a⟩ := p
    cases t <;> cases k <;> cases free <;> rfl

/-- One byte does not look at where it stands. -/
theorem step_shift (d : Nat) (k : Kind) (i : Nat) (free : Bool) (cur : Option (Trigger × Nat)) :
    step k (i + d) free (shiftCur d cur)
      = (((step k i free cur).1).map (shift d), (step k i free cur).2.1,
          shiftCur d (step k i free cur).2.2) := by
  unfold step
  rw [begins_shift]
  cases hb : begins k free cur with
  | some t => simp only [close_shift]; rfl
  | none =>
    cases cur with
    | none => rfl
    | some p =>
      obtain ⟨t0, a⟩ := p
      simp only [shiftCur]
      by_cases hl : letter t0 k = true
      · simp only [hl, ite_true]; rfl
      · simp only [hl]; rfl

/-- The scan does not look at where it stands: begun `d` bytes later,
it finds the same words `d` bytes later. -/
theorem scan_shift (d : Nat) : ∀ (ks : List Kind) (i : Nat) (free : Bool)
    (cur : Option (Trigger × Nat)),
    scan ks (i + d) free (shiftCur d cur) = (scan ks i free cur).map (shift d) := by
  intro ks
  induction ks with
  | nil => intro i free cur; simp [scan, close_shift]
  | cons k rest ih =>
    intro i free cur
    have e : i + d + 1 = i + 1 + d := by omega
    unfold scan
    rw [step_shift, List.map_append, e, ih]

theorem sep_no_begin {k : Kind} (h : sep k = true) (free : Bool) (cur : Option (Trigger × Nat)) :
    begins k free cur = none := by
  cases k <;> simp [sep] at h <;> rfl

theorem sep_no_letter {k : Kind} (h : sep k = true) (t : Trigger) : letter t k = false := by
  cases k <;> cases t <;> simp [sep] at h <;> rfl

theorem sep_frees {k : Kind} (h : sep k = true) : frees k = true := by
  cases k <;> simp [sep] at h <;> rfl

/-- At a blank or a fold the open word is closed and nothing is open. -/
theorem step_sep {k : Kind} (hk : sep k = true) (i : Nat) (free : Bool)
    (cur : Option (Trigger × Nat)) : step k i free cur = (close cur i, true, none) := by
  unfold step
  rw [sep_no_begin hk]
  cases cur with
  | none => simp [close, sep_frees hk]
  | some p =>
    obtain ⟨t, a⟩ := p
    simp [close, sep_no_letter hk t, sep_frees hk]

/-- At a blank or a fold the scan closes what is open and begins anew. -/
theorem scan_split {k : Kind} (hk : sep k = true) (b : List Kind) :
    ∀ (a : List Kind) (i : Nat) (free : Bool) (cur : Option (Trigger × Nat)),
    scan (a ++ k :: b) i free cur = scan a i free cur ++ scan b (i + a.length + 1) true none := by
  intro a
  induction a with
  | nil =>
    intro i free cur
    simp only [List.nil_append, List.length_nil, Nat.add_zero]
    have e : scan (k :: b) i free cur
        = (step k i free cur).1 ++ scan b (i + 1) (step k i free cur).2.1 (step k i free cur).2.2 := rfl
    rw [e, step_sep hk]
    rfl
  | cons x rest ih =>
    intro i free cur
    have e : i + (x :: rest).length + 1 = i + 1 + rest.length + 1 := by
      simp only [List.length_cons]; omega
    have unfolded : ∀ (l : List Kind), scan (x :: l) i free cur
        = (step x i free cur).1 ++ scan l (i + 1) (step x i free cur).2.1 (step x i free cur).2.2 :=
      fun _ => rfl
    rw [e, List.cons_append, unfolded, unfolded, ih, List.append_assoc]

/-- **A blank or a fold divides the draft:** the words are those of what
stands before it, then those of what stands after it, moved. -/
theorem spans_split {k : Kind} (hk : sep k = true) (a b : List Kind) :
    spans (a ++ k :: b) = spans a ++ (spans b).map (shift (a.length + 1)) := by
  unfold spans
  rw [scan_split hk b a 0 true none]
  have := scan_shift (a.length + 1) b 0 true none
  simp only [shiftCur, Nat.zero_add] at this
  rw [← this]
  simp

/-- **An edit after a blank or a fold leaves the words before it as they
were.** -/
theorem edit_right_keeps_left {k : Kind} (hk : sep k = true) (a b : List Kind) :
    (spans (a ++ k :: b)).take (spans a).length = spans a := by
  rw [spans_split hk]
  simp

/-- **An edit before a blank or a fold moves the words after it by the
bytes it added or took, and changes nothing else of them.** -/
theorem edit_left_moves_right {k : Kind} (hk : sep k = true) (a b : List Kind) :
    (spans (a ++ k :: b)).drop (spans a).length = (spans b).map (shift (a.length + 1)) := by
  rw [spans_split hk]
  simp

/-- **No word holds a blank or a byte of a folded paste.** Every word
of the draft ends at or before it, or begins after it. -/
theorem sep_in_no_word {k : Kind} (hk : sep k = true) (a b : List Kind) :
    ∀ s ∈ spans (a ++ k :: b), s.stop ≤ a.length ∨ a.length < s.beg := by
  intro s hs
  rw [spans_split hk] at hs
  cases List.mem_append.mp hs with
  | inl l => exact Or.inl (spans_within a s l)
  | inr r =>
    obtain ⟨t, _, e⟩ := List.mem_map.mp r
    right
    rw [← e]
    simp only [shift]
    omega

/-- A byte of a held pick goes on the word that is open. -/
theorem held_goes_on (rest : List Kind) (i : Nat) (free : Bool) (t : Trigger) (a : Nat) :
    scan (.held :: rest) i free (some (t, a)) = scan rest (i + 1) false (some (t, a)) := by
  cases t <;> cases free <;> rfl

theorem held_run (t : Trigger) (a : Nat) : ∀ (n i : Nat) (free : Bool),
    scan (List.replicate n .held) i free (some (t, a)) = [⟨t, a, i + n⟩] := by
  intro n
  induction n with
  | zero => intro i free; rfl
  | succ n ih =>
    intro i free
    rw [List.replicate_succ, held_goes_on, ih]
    have : i + 1 + n = i + (n + 1) := by omega
    rw [this]

/-- **A pick is one word, whatever its bytes:** its opener and every
byte the editor holds after it, a blank or a bracket among them. -/
theorem pick_is_one_word (n : Nat) :
    spans (.atsign :: List.replicate n .held) = [⟨.mention, 0, n + 1⟩] := by
  have h := held_run .mention 0 n 1 false
  have e : 1 + n = n + 1 := by omega
  rw [e] at h
  show scan (.atsign :: List.replicate n .held) 0 true none = _
  unfold scan
  exact h

/-! ## 2. The words that act -/

/-- A word that acts, and what it names. -/
structure Act where
  span : Span
  id : Nat
  deriving DecidableEq, Repr

/-- Whether a range of bytes reaches into a word. -/
def touches (r : Nat × Nat) (s : Span) : Bool := decide (r.1 < s.stop) && decide (s.beg < r.2)

/-- **A range reaches into a word exactly when they share a byte.** -/
theorem touches_shares_a_byte (r : Nat × Nat) (s : Span) (hr : r.1 < r.2) (hs : s.beg < s.stop) :
    touches r s = true ↔ ∃ j, r.1 ≤ j ∧ j < r.2 ∧ s.beg ≤ j ∧ j < s.stop := by
  unfold touches
  simp only [Bool.and_eq_true, decide_eq_true_eq]
  constructor
  · intro ⟨h1, h2⟩
    by_cases c : r.1 ≤ s.beg
    · exact ⟨s.beg, c, h2, Nat.le_refl _, hs⟩
    · exact ⟨r.1, Nat.le_refl _, hr, by omega, h1⟩
  · intro ⟨j, h1, h2, h3, h4⟩
    omega

/-- Every byte of the word came from a key. -/
def typed (inert : List (Nat × Nat)) (s : Span) : Bool := !inert.any (fun r => touches r s)

/-- Whether a byte may stand after a word that acts. -/
def stops : Kind → Bool
  | .blank => true
  | .fold => true
  | .quote => true
  | .closes => true
  | .opens => false
  | .slash => false
  | .atsign => false
  | .letter => false
  | .mark => false
  | .held => false

/-- What follows the word ends a word: `/review/x` names no skill. -/
def ended (ks : List Kind) (s : Span) : Bool :=
  match ks[s.stop]? with
  | none => true
  | some k => stops k

/-- A file a word names: a pick the editor holds for exactly its bytes. -/
def taken (held : List ((Nat × Nat) × Nat)) (s : Span) : Option Nat :=
  (held.find? (fun h => h.1 == (s.beg, s.stop))).map (·.2)

/-- What the decision reads beside the words. -/
structure Facts where
  /-- The kind of each byte. -/
  ks : List Kind
  /-- The bytes no key typed. -/
  inert : List (Nat × Nat)
  /-- The picks the editor holds: a range and what was picked. -/
  held : List ((Nat × Nat) × Nat)
  /-- What a word names by its letters: a skill, a command. -/
  byLetters : Span → Option Nat

/-- Whether one word acts, and as what. A pick acts as picked. A word
acts by its letters when keys typed all of it and it ends as a word.
Whether Esc closed its list is not among the facts: Esc changes nothing
that acts. -/
def act (f : Facts) (s : Span) : Option Act :=
  match taken f.held s with
  | some id => some ⟨s, id⟩
  | none =>
    if typed f.inert s && ended f.ks s then (f.byLetters s).map (fun id => ⟨s, id⟩) else none

/-- The words that act when the draft is sent. -/
def acts (f : Facts) (ss : List Span) : List Act := ss.filterMap (act f)

/-- What is marked in the prompt and on the sent row. -/
def marks (as : List Act) : List Span := as.map (·.span)

/-- What the send does. -/
def effects (as : List Act) : List Nat := as.map (·.id)

theorem act_some (f : Facts) (s : Span) (a : Act) :
    act f s = some a ↔
      a.span = s ∧
        (taken f.held s = some a.id ∨
          (taken f.held s = none ∧ typed f.inert s = true ∧ ended f.ks s = true
            ∧ f.byLetters s = some a.id)) := by
  obtain ⟨sp, i⟩ := a
  unfold act
  cases ht : taken f.held s with
  | some id =>
    constructor
    · intro h
      injection h with h
      injection h with h1 h2
      exact ⟨h1.symm, Or.inl (by rw [h2])⟩
    · intro ⟨e1, e2⟩
      cases e2 with
      | inl e =>
        injection e with e
        have e1' : sp = s := e1
        rw [e1', e]
      | inr e => cases e.1
  | none =>
    cases hty : typed f.inert s with
    | false =>
      constructor
      · intro h; simp at h
      · intro ⟨_, e2⟩
        cases e2 with
        | inl e => cases e
        | inr e => cases e.2.1
    | true =>
      cases he : ended f.ks s with
      | false =>
        constructor
        · intro h; simp at h
        · intro ⟨_, e2⟩
          cases e2 with
          | inl e => cases e
          | inr e => cases e.2.2.1
      | true =>
        cases hb : f.byLetters s with
        | none =>
          constructor
          · intro h; simp at h
          · intro ⟨_, e2⟩
            cases e2 with
            | inl e => cases e
            | inr e => cases e.2.2.2
        | some id =>
          constructor
          · intro h
            simp only [Bool.and_self, ite_true, Option.map_some] at h
            injection h with h
            injection h with h1 h2
            exact ⟨h1.symm, Or.inr ⟨rfl, rfl, rfl, by rw [h2]⟩⟩
          · intro ⟨e1, e2⟩
            cases e2 with
            | inl e => cases e
            | inr e =>
              have e3 := e.2.2.2
              injection e3 with e3
              have e1' : sp = s := e1
              simp only [Bool.and_self, ite_true, Option.map_some]
              rw [e1', e3]

theorem mem_acts (f : Facts) (ss : List Span) (a : Act) :
    a ∈ acts f ss ↔ a.span ∈ ss ∧ act f a.span = some a := by
  unfold acts
  rw [List.mem_filterMap]
  constructor
  · intro ⟨s, hs, h⟩
    have e := ((act_some f s a).mp h).1
    rw [e]; exact ⟨hs, h⟩
  · intro ⟨hs, h⟩
    exact ⟨a.span, hs, h⟩

/-- **A word is marked if and only if it acts:** it is a word of the
draft, and it is a pick or names something by letters that keys typed. -/
theorem marked_iff_acts (f : Facts) (ss : List Span) (s : Span) :
    s ∈ marks (acts f ss) ↔ s ∈ ss ∧ (act f s).isSome = true := by
  unfold marks
  rw [List.mem_map]
  constructor
  · intro ⟨a, ha, e⟩
    have := (mem_acts f ss a).mp ha
    rw [e] at this
    exact ⟨this.1, by simp [this.2]⟩
  · intro ⟨hs, hn⟩
    cases h : act f s with
    | none => simp [h] at hn
    | some a =>
      have e := ((act_some f s a).mp h).1
      exact ⟨a, (mem_acts f ss a).mpr ⟨by rw [e]; exact hs, by rw [e]; exact h⟩, e⟩

/-- **There is one effect for each mark, in the same order.** -/
theorem effects_beside_marks (as : List Act) :
    (marks as).zip (effects as) = as.map (fun a => (a.span, a.id)) := by
  unfold effects marks
  induction as with
  | nil => rfl
  | cons a rest ih => simp [ih]

/-- **Nothing a paste reaches into acts by its letters.** It acts only
as a pick the editor holds for exactly its bytes. -/
theorem inert_acts_only_by_pick (f : Facts) (ss : List Span) (a : Act) (ha : a ∈ acts f ss)
    (r : Nat × Nat) (hr : r ∈ f.inert) (reach : touches r a.span = true) :
    taken f.held a.span = some a.id := by
  have h := (act_some f a.span a).mp ((mem_acts f ss a).mp ha).2
  cases h.2 with
  | inl p => exact p
  | inr q =>
    have ht := q.2.1
    unfold typed at ht
    have : f.inert.any (fun r => touches r a.span) = true := List.any_eq_true.mpr ⟨r, hr, reach⟩
    simp [this] at ht

/-- **A word that does not end as a word acts only as a pick.** -/
theorem unended_acts_only_by_pick (f : Facts) (ss : List Span) (a : Act) (ha : a ∈ acts f ss)
    (open_ : ended f.ks a.span = false) : taken f.held a.span = some a.id := by
  have h := (act_some f a.span a).mp ((mem_acts f ss a).mp ha).2
  cases h.2 with
  | inl p => exact p
  | inr q => rw [open_] at q; cases q.2.2.1

/-- **What acts names what the facts say it names.** -/
theorem acts_as_named (f : Facts) (ss : List Span) (a : Act) (ha : a ∈ acts f ss) :
    taken f.held a.span = some a.id ∨ f.byLetters a.span = some a.id := by
  have h := (act_some f a.span a).mp ((mem_acts f ss a).mp ha).2
  cases h.2 with
  | inl p => exact Or.inl p
  | inr q => exact Or.inr q.2.2.2

/-- **A pick names a word only while it covers exactly that word.** -/
theorem taken_is_exact (held : List ((Nat × Nat) × Nat)) (s : Span) (id : Nat)
    (h : taken held s = some id) : ((s.beg, s.stop), id) ∈ held := by
  unfold taken at h
  cases hf : held.find? (fun h => h.1 == (s.beg, s.stop)) with
  | none => simp [hf] at h
  | some e =>
    simp only [hf, Option.map_some, Option.some.injEq] at h
    have hm := List.mem_of_find?_eq_some hf
    have hp := List.find?_some hf
    simp only [beq_iff_eq] at hp
    obtain ⟨r, i⟩ := e
    simp only at hp h
    rw [← hp, ← h]; exact hm

/-- The word a list is for: the cursor stands in it or at its end, a key
typed some of it, and it is not the word as it stood when Esc closed its
list. `closed` is that word's bytes; the editor forgets it when the
word is changed or the cursor leaves it. -/
def listed (ss : List Span) (cursor : Nat) (inert : List (Nat × Nat)) (closed : Option (Nat × Nat)) :
    Option Span :=
  ss.find? fun s =>
    decide (s.beg < cursor) && decide (cursor ≤ s.stop)
      && !inert.any (fun r => decide (r.1 ≤ s.beg) && decide (s.stop ≤ r.2))
      && !(closed == some (s.beg, s.stop))

/-- **The word whose list Esc closed lists nothing while it stands as
it stood.** -/
theorem shut_never_lists (ss : List Span) (cursor : Nat) (inert : List (Nat × Nat))
    (closed : Option (Nat × Nat)) (s : Span) (h : listed ss cursor inert closed = some s) :
    closed ≠ some (s.beg, s.stop) := by
  unfold listed at h
  have hp := List.find?_some h
  intro e
  simp [e] at hp

/-- **A word that was changed lists again:** the list is closed for the
word as it stood, not for what is typed on. -/
theorem changed_word_lists_again (s : Span) (cursor : Nat) (closed : Option (Nat × Nat))
    (h1 : s.beg < cursor) (h2 : cursor ≤ s.stop) (hc : closed ≠ some (s.beg, s.stop)) :
    listed [s] cursor [] closed = some s := by
  simp [listed, h1, h2, hc]

/-- **The word a list is for holds the cursor.** -/
theorem listed_holds_cursor (ss : List Span) (cursor : Nat) (inert : List (Nat × Nat))
    (closed : Option (Nat × Nat)) (s : Span) (h : listed ss cursor inert closed = some s) :
    s ∈ ss ∧ s.beg < cursor ∧ cursor ≤ s.stop := by
  unfold listed at h
  have hp := List.find?_some h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hp
  exact ⟨List.mem_of_find?_eq_some h, hp.1.1.1, hp.1.1.2⟩

/-! ## 3. A pick -/

/-- The draft after the row `row` is taken for the word `s`. -/
def pick (text : List Nat) (s : Span) (row : List Nat) : List Nat :=
  text.take s.beg ++ row ++ text.drop s.stop

/-- **A pick leaves what stands before the word.** -/
theorem pick_keeps_before (text : List Nat) (s : Span) (row : List Nat) (h : s.beg ≤ text.length) :
    (pick text s row).take s.beg = text.take s.beg := by
  unfold pick
  rw [List.append_assoc, List.take_append_of_le_length (by rw [List.length_take]; omega)]
  rw [List.take_take]
  simp

/-- **A pick leaves what stands after the word.** -/
theorem pick_keeps_after (text : List Nat) (s : Span) (row : List Nat) (h : s.beg ≤ text.length) :
    (pick text s row).drop (s.beg + row.length) = text.drop s.stop := by
  unfold pick
  have : (text.take s.beg ++ row).length = s.beg + row.length := by
    rw [List.length_append, List.length_take]; omega
  rw [← this, List.drop_left]

/-- **A pick changes the draft's length by the row's less the word's.** -/
theorem pick_length (text : List Nat) (s : Span) (row : List Nat)
    (h : s.beg ≤ s.stop) (hs : s.stop ≤ text.length) :
    (pick text s row).length + (s.stop - s.beg) = text.length + row.length := by
  unfold pick
  simp only [List.length_append, List.length_take, List.length_drop]
  omega

/-! ## 4. Matching -/

/-- Whether `hay` holds the letters of `n` in order. Both are folded
letters: one number a character. -/
def sub : List Nat → List Nat → Bool
  | [], _ => true
  | _ :: _, [] => false
  | n :: ns, h :: hs => if n == h then sub ns hs else sub (n :: ns) hs

/-- Whether `hay` begins with `n`. -/
def pre : List Nat → List Nat → Bool
  | [], _ => true
  | _ :: _, [] => false
  | n :: ns, h :: hs => n == h && pre ns hs

/-- Whether `hay` holds `n` as one run. -/
def run (n : List Nat) : List Nat → Bool
  | [] => n.isEmpty
  | h :: hs => pre n (h :: hs) || run n hs

/-- How a source matches: its letters in order, or only as one run. -/
inductive Mode where
  | inOrder
  | runs
  deriving DecidableEq, Repr

def holds : Mode → List Nat → List Nat → Bool
  | .inOrder, n, hay => sub n hay
  | .runs, n, hay => run n hay

theorem sub_narrow (m : List Nat) : ∀ (hay n : List Nat), sub (n ++ m) hay = true → sub n hay = true := by
  intro hay
  induction hay with
  | nil =>
    intro n h
    cases n with
    | nil => rfl
    | cons a as => simp [sub] at h
  | cons x xs ih =>
    intro n h
    cases n with
    | nil => rfl
    | cons a as =>
      simp only [List.cons_append] at h
      unfold sub at h ⊢
      by_cases e : (a == x) = true
      · simp only [e, ite_true] at h ⊢
        exact ih as h
      · simp only [e] at h ⊢
        exact ih (a :: as) h

theorem pre_nil (hay : List Nat) : pre [] hay = true := by
  cases hay <;> rfl

theorem pre_narrow (m : List Nat) : ∀ (n hay : List Nat), pre (n ++ m) hay = true → pre n hay = true := by
  intro n
  induction n with
  | nil => intro hay _; exact pre_nil hay
  | cons a as ih =>
    intro hay h
    cases hay with
    | nil => simp [pre] at h
    | cons x xs =>
      simp only [List.cons_append] at h
      unfold pre at h ⊢
      simp only [Bool.and_eq_true] at h ⊢
      exact ⟨h.1, ih xs h.2⟩

theorem run_narrow (m : List Nat) (n : List Nat) : ∀ (hay : List Nat), run (n ++ m) hay = true → run n hay = true := by
  intro hay
  induction hay with
  | nil =>
    intro h
    cases n with
    | nil => rfl
    | cons a as => simp [run] at h
  | cons x xs ih =>
    intro h
    unfold run at h ⊢
    simp only [Bool.or_eq_true] at h ⊢
    cases h with
    | inl p => exact Or.inl (pre_narrow m n _ p)
    | inr r => exact Or.inr (ih r)

/-- **Typing a letter never brings in what did not match before.** What
holds the longer letters holds the shorter ones, in either mode. -/
theorem narrowing (mode : Mode) (n m hay : List Nat) (h : holds mode (n ++ m) hay = true) :
    holds mode n hay = true := by
  cases mode with
  | inOrder => exact sub_narrow m hay n h
  | runs => exact run_narrow m n hay h

/-- A cheap look before the match: every letter wanted stands somewhere
in `hay`. The shipped function asks it of a set of letters kept with
each candidate, so a candidate that lacks one is passed over unread. -/
def quick (n hay : List Nat) : Bool := n.all (fun c => decide (c ∈ hay))

theorem quick_iff (n hay : List Nat) : quick n hay = true ↔ ∀ c, c ∈ n → c ∈ hay := by
  simp [quick, List.all_eq_true]

theorem sub_quick : ∀ (hay n : List Nat), sub n hay = true → quick n hay = true := by
  intro hay
  induction hay with
  | nil =>
    intro n h
    cases n with
    | nil => rfl
    | cons a as => simp [sub] at h
  | cons x xs ih =>
    intro n h
    cases n with
    | nil => rfl
    | cons a as =>
      rw [quick_iff]
      unfold sub at h
      by_cases e : (a == x) = true
      · simp only [e, ite_true] at h
        have q := (quick_iff as xs).mp (ih as h)
        intro c hc
        cases hc with
        | head => simp only [beq_iff_eq] at e; rw [e]; exact List.mem_cons_self
        | tail _ hc => exact List.mem_cons_of_mem _ (q c hc)
      · simp only [e] at h
        have q := (quick_iff (a :: as) xs).mp (ih (a :: as) h)
        intro c hc
        exact List.mem_cons_of_mem _ (q c hc)

theorem pre_quick : ∀ (n hay : List Nat), pre n hay = true → quick n hay = true := by
  intro n
  induction n with
  | nil => intro hay _; rfl
  | cons a as ih =>
    intro hay h
    cases hay with
    | nil => simp [pre] at h
    | cons x xs =>
      simp only [pre, Bool.and_eq_true, beq_iff_eq] at h
      rw [quick_iff]
      have q := (quick_iff as xs).mp (ih xs h.2)
      intro c hc
      cases hc with
      | head => rw [h.1]; exact List.mem_cons_self
      | tail _ hc => exact List.mem_cons_of_mem _ (q c hc)

theorem run_quick (n : List Nat) : ∀ (hay : List Nat), run n hay = true → quick n hay = true := by
  intro hay
  induction hay with
  | nil =>
    intro h
    cases n with
    | nil => rfl
    | cons a as => simp [run] at h
  | cons x xs ih =>
    intro h
    simp only [run, Bool.or_eq_true] at h
    cases h with
    | inl h => exact pre_quick n (x :: xs) h
    | inr h =>
      rw [quick_iff]
      have q := (quick_iff n xs).mp (ih h)
      intro c hc
      exact List.mem_cons_of_mem _ (q c hc)

/-- **The cheap look never says no to a match:** a candidate it passes
over would not have matched. -/
theorem quick_no_is_no (mode : Mode) (n hay : List Nat) (h : holds mode n hay = true) :
    quick n hay = true := by
  cases mode with
  | inOrder => exact sub_quick hay n h
  | runs => exact run_quick n hay h

/-- How well a candidate matches. In this order. -/
inductive Class where
  /-- Its name is the letters. -/
  | exact
  /-- Its name begins with them. -/
  | first
  /-- Its name holds them as one run. -/
  | nameRun
  /-- Its path begins with them. -/
  | pathFirst
  /-- Its path holds them as one run. -/
  | pathRun
  /-- Its name holds them in order. -/
  | nameOrder
  /-- Its path does. -/
  | pathOrder
  deriving DecidableEq, Repr

def Class.rank : Class → Nat
  | .exact => 0
  | .first => 1
  | .nameRun => 2
  | .pathFirst => 3
  | .pathRun => 4
  | .nameOrder => 5
  | .pathOrder => 6

/-- A candidate: the folder part of its path, its name, and its place in
its source's own order. -/
structure Cand where
  id : Nat
  dir : List Nat
  name : List Nat
  order : Nat
  deriving DecidableEq, Repr

def Cand.path (c : Cand) : List Nat := c.dir ++ c.name

/-- The class of a candidate for the letters `n`; none when it does not
hold them as its source's mode asks. -/
def cls (mode : Mode) (n : List Nat) (c : Cand) : Option Class :=
  if !holds mode n c.path then none
  else if n == c.name then some .exact
  else if pre n c.name then some .first
  else if run n c.name then some .nameRun
  else if pre n c.path then some .pathFirst
  else if run n c.path then some .pathRun
  else if sub n c.name then some .nameOrder
  else some .pathOrder

def hits (mode : Mode) (n : List Nat) (c : Cand) : Bool := (cls mode n c).isSome

/-- **A candidate has a class if and only if it holds the letters as
its source asks.** -/
theorem hits_iff (mode : Mode) (n : List Nat) (c : Cand) :
    hits mode n c = true ↔ holds mode n c.path = true := by
  unfold hits cls
  cases h : holds mode n c.path with
  | false => simp
  | true =>
    simp only [Bool.not_true, Bool.false_eq_true, ite_false, iff_true]
    by_cases e1 : (n == c.name) = true
    · simp [e1]
    · by_cases e2 : pre n c.name = true
      · simp [e1, e2]
      · by_cases e3 : run n c.name = true
        · simp [e1, e2, e3]
        · by_cases e6 : pre n c.path = true
          · simp [e1, e2, e3, e6]
          · by_cases e4 : run n c.path = true
            · simp [e1, e2, e3, e4, e6]
            · by_cases e5 : sub n c.name = true
              · simp [e1, e2, e3, e4, e5, e6]
              · simp [e1, e2, e3, e4, e5, e6]

/-- **A candidate that matches after a letter was typed matched before
it.** -/
theorem hits_narrow (mode : Mode) (n m : List Nat) (c : Cand) (h : hits mode (n ++ m) c = true) :
    hits mode n c = true :=
  (hits_iff mode n c).mpr (narrowing mode n m c.path ((hits_iff mode (n ++ m) c).mp h))

/-- **A name typed in full is of the first class,** and only that is. -/
theorem exact_iff (mode : Mode) (n : List Nat) (c : Cand) :
    cls mode n c = some .exact ↔ holds mode n c.path = true ∧ n = c.name := by
  unfold cls
  cases h : holds mode n c.path with
  | false => simp
  | true =>
    simp only [Bool.not_true, Bool.false_eq_true, ite_false, true_and]
    by_cases e1 : (n == c.name) = true
    · simp only [e1, ite_true, true_iff]; exact eq_of_beq e1
    · have ne : ¬ n = c.name := fun eq => e1 (by simp [eq])
      by_cases e2 : pre n c.name = true
      · simp [e1, e2, ne]
      · by_cases e3 : run n c.name = true
        · simp [e1, e2, e3, ne]
        · by_cases e6 : pre n c.path = true
          · simp [e1, e2, e3, e6, ne]
          · by_cases e4 : run n c.path = true
            · simp [e1, e2, e3, e4, e6, ne]
            · by_cases e5 : sub n c.name = true
              · simp [e1, e2, e3, e4, e5, e6, ne]
              · simp [e1, e2, e3, e4, e5, e6, ne]

/-- **A source that matches runs only has no class of letters that only
stand in order:** `/tmp` does not name the skill `tidy-map`. -/
theorem runs_have_no_order_class (n : List Nat) (c : Cand) (k : Class)
    (h : cls .runs n c = some k) : k.rank ≤ 4 := by
  unfold cls at h
  cases hh : holds .runs n c.path with
  | false => simp [hh] at h
  | true =>
    have hr : run n c.path = true := hh
    simp only [hh, Bool.not_true, Bool.false_eq_true, ite_false] at h
    by_cases e1 : (n == c.name) = true
    · simp only [e1, ite_true, Option.some.injEq] at h; rw [← h]; decide
    · by_cases e2 : pre n c.name = true
      · simp only [e1, e2, ite_true, Bool.false_eq_true, ite_false, Option.some.injEq] at h; rw [← h]; decide
      · by_cases e3 : run n c.name = true
        · simp only [e1, e2, e3, ite_true, Bool.false_eq_true, ite_false, Option.some.injEq] at h
          rw [← h]; decide
        · by_cases e6 : pre n c.path = true
          · simp only [e1, e2, e3, e6, ite_true, Bool.false_eq_true, ite_false, Option.some.injEq] at h
            rw [← h]; decide
          · simp only [e1, e2, e3, e6, hr, ite_true, Bool.false_eq_true, ite_false, Option.some.injEq] at h
            rw [← h]; decide

/-- **A path that begins with the letters is of a class of its own,**
before a path that only holds them: `crates/a` finds what is under
`crates/a` before `vendor/crates/a`. -/
theorem at_the_start_means_it (mode : Mode) (n : List Nat) (c : Cand)
    (h : cls mode n c = some .pathFirst) : pre n c.path = true := by
  unfold cls at h
  cases hh : holds mode n c.path with
  | false => simp [hh] at h
  | true =>
    simp only [hh, Bool.not_true, Bool.false_eq_true, ite_false] at h
    by_cases e1 : (n == c.name) = true
    · simp [e1] at h
    · by_cases e2 : pre n c.name = true
      · simp [e1, e2] at h
      · by_cases e3 : run n c.name = true
        · simp [e1, e2, e3] at h
        · by_cases e6 : pre n c.path = true
          · exact e6
          · by_cases e4 : run n c.path = true
            · simp [e1, e2, e3, e4, e6] at h
            · by_cases e5 : sub n c.name = true
              · simp [e1, e2, e3, e4, e5, e6] at h
              · simp [e1, e2, e3, e4, e5, e6] at h

theorem at_the_start_before_inside : Class.rank .pathFirst < Class.rank .pathRun := by decide

/-! ## 5. The order, and the rows shown -/

/-- A source of candidates: how it matches, and whether in one class the
shorter stands first. A source whose own order is the point, as the
commands' is, says no. -/
structure Source where
  mode : Mode
  short : Bool

/-- What the rows are ordered by: the class, the path's length, the
place in the source's own order. With no letters the length does not
count: the source's own order stands alone. -/
def key (src : Source) (n : List Nat) (c : Cand) : Nat × Nat × Nat :=
  (match cls src.mode n c with
    | some k => k.rank
    | none => 7, if src.short && !n.isEmpty then c.path.length else 0, c.order)

/-- The order of two keys. -/
def le (a b : Nat × Nat × Nat) : Bool :=
  decide (a.1 < b.1) || (decide (a.1 = b.1) && (decide (a.2.1 < b.2.1) || (decide (a.2.1 = b.2.1) && decide (a.2.2 ≤ b.2.2))))

/-- **The order is total.** -/
theorem le_total (a b : Nat × Nat × Nat) : le a b = true ∨ le b a = true := by
  unfold le
  simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]
  omega

theorem le_trans (a b c : Nat × Nat × Nat) (h1 : le a b = true) (h2 : le b c = true) : le a c = true := by
  unfold le at *
  simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq] at *
  omega

/-- **No two keys stand each before the other.** -/
theorem le_antisymm (a b : Nat × Nat × Nat) (h1 : le a b = true) (h2 : le b a = true) : a = b := by
  unfold le at *
  simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq] at *
  obtain ⟨a1, a2, a3⟩ := a
  obtain ⟨b1, b2, b3⟩ := b
  simp only at h1 h2
  have e1 : a1 = b1 := by omega
  have e2 : a2 = b2 := by omega
  have e3 : a3 = b3 := by omega
  rw [e1, e2, e3]

/-- **In one class the shorter path stands first, and among paths of one
length the source's own order decides.** -/
theorem shorter_then_source_order (a b : Nat × Nat × Nat) (same : a.1 = b.1) :
    (a.2.1 < b.2.1 → le a b = true ∧ le b a = false)
      ∧ (a.2.1 = b.2.1 → a.2.2 < b.2.2 → le a b = true ∧ le b a = false) := by
  unfold le
  constructor
  · intro h
    constructor
    · simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]; omega
    · simp only [Bool.or_eq_false_iff, Bool.and_eq_false_iff, decide_eq_false_iff_not]; omega
  · intro h1 h2
    constructor
    · simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]; omega
    · simp only [Bool.or_eq_false_iff, Bool.and_eq_false_iff, decide_eq_false_iff_not]; omega

/-- **Two candidates with different places in their source never have
one key,** so the order leaves nothing to the order of arrival. -/
theorem key_tells_apart (src : Source) (n : List Nat) (a b : Cand) (h : a.order ≠ b.order) :
    key src n a ≠ key src n b := by
  intro e
  unfold key at e
  injection e with _ e
  injection e with _ e
  exact h e

/-- **A source that keeps its own order keeps it in every class:** the
length of a name decides nothing there. -/
theorem own_order_alone (src : Source) (n : List Nat) (c : Cand) (h : src.short = false) :
    (key src n c).2.1 = 0 := by
  simp [key, h]

/-- **With no letters the source's own order stands alone,** whatever
the source: `/` by itself lists what only shows something first. -/
theorem no_letters_own_order (src : Source) (c : Cand) : (key src [] c).2.1 = 0 := by
  simp [key]

/-- With no letters every candidate that has a name is of one class. -/
theorem no_letters_one_class (mode : Mode) (c : Cand) (h : c.name ≠ []) :
    cls mode [] c = some .first := by
  have hh : holds mode [] c.path = true := by
    cases mode with
    | inOrder => simp [holds, sub]
    | runs => cases hp : c.path <;> simp [holds, run, pre]
  have hn : (([] : List Nat) == c.name) = false := by
    cases hc : c.name with
    | nil => exact absurd hc h
    | cons a as => rfl
  unfold cls
  simp [hh, hn, pre_nil]

/-- **An exact name stands before a name that begins so, and that before
every other class.** -/
theorem exact_then_first :
    Class.rank .exact < Class.rank .first
      ∧ ∀ k : Class, k ≠ .exact → k ≠ .first → Class.rank .first < k.rank := by
  constructor
  · decide
  · intro k h1 h2
    cases k with
    | exact => exact absurd rfl h1
    | first => exact absurd rfl h2
    | nameRun => decide
    | pathFirst => decide
    | pathRun => decide
    | nameOrder => decide
    | pathOrder => decide

def before (src : Source) (n : List Nat) (a b : Cand) : Bool := le (key src n a) (key src n b)

/-- `x` put into its place in a list that is in order. -/
def ins (src : Source) (n : List Nat) (x : Cand) : List Cand → List Cand
  | [] => [x]
  | y :: ys => if before src n x y then x :: y :: ys else y :: ins src n x ys

def sorted (src : Source) (n : List Nat) : List Cand → List Cand
  | [] => []
  | x :: xs => ins src n x (sorted src n xs)

/-- The rows of a list: the candidates that match, in order, `kept` at
most. -/
def shown (src : Source) (kept : Nat) (n : List Nat) (cs : List Cand) : List Cand :=
  (sorted src n (cs.filter (hits src.mode n))).take kept

/-- How many match in all: what the count row says. -/
def all (src : Source) (n : List Nat) (cs : List Cand) : Nat := (cs.filter (hits src.mode n)).length

theorem mem_ins (src : Source) (n : List Nat) (x y : Cand) :
    ∀ (l : List Cand), y ∈ ins src n x l ↔ y = x ∨ y ∈ l := by
  intro l
  induction l with
  | nil => simp [ins]
  | cons z zs ih =>
    unfold ins
    by_cases h : before src n x z = true
    · simp [h]
    · simp only [h, Bool.false_eq_true, ite_false, List.mem_cons, ih]
      constructor
      · intro g
        cases g with
        | inl e => exact Or.inr (Or.inl e)
        | inr r =>
          cases r with
          | inl e => exact Or.inl e
          | inr m => exact Or.inr (Or.inr m)
      · intro g
        cases g with
        | inl e => exact Or.inr (Or.inl e)
        | inr r =>
          cases r with
          | inl e => exact Or.inl e
          | inr m => exact Or.inr (Or.inr m)

theorem mem_sorted (src : Source) (n : List Nat) (y : Cand) :
    ∀ (l : List Cand), y ∈ sorted src n l ↔ y ∈ l := by
  intro l
  induction l with
  | nil => simp [sorted]
  | cons x xs ih => simp [sorted, mem_ins, ih]

theorem length_ins (src : Source) (n : List Nat) (x : Cand) :
    ∀ (l : List Cand), (ins src n x l).length = l.length + 1 := by
  intro l
  induction l with
  | nil => rfl
  | cons z zs ih =>
    unfold ins
    by_cases h : before src n x z = true
    · simp [h]
    · simp [h, ih]

theorem length_sorted (src : Source) (n : List Nat) :
    ∀ (l : List Cand), (sorted src n l).length = l.length := by
  intro l
  induction l with
  | nil => rfl
  | cons x xs ih => simp [sorted, length_ins, ih]

/-- In order: each stands before all that follow. -/
def Ordered (src : Source) (n : List Nat) : List Cand → Prop
  | [] => True
  | x :: xs => (∀ y ∈ xs, before src n x y = true) ∧ Ordered src n xs

theorem ins_ordered (src : Source) (n : List Nat) (x : Cand) :
    ∀ (l : List Cand), Ordered src n l → Ordered src n (ins src n x l) := by
  intro l
  induction l with
  | nil => intro _; exact ⟨by simp, trivial⟩
  | cons z zs ih =>
    intro ⟨hz, hzs⟩
    unfold ins
    by_cases h : before src n x z = true
    · simp only [h, ite_true]
      refine ⟨?_, hz, hzs⟩
      intro y hy
      cases List.mem_cons.mp hy with
      | inl e => rw [e]; exact h
      | inr m => exact le_trans _ _ _ h (hz y m)
    · simp only [h, Bool.false_eq_true, ite_false]
      refine ⟨?_, ih hzs⟩
      intro y hy
      cases (mem_ins src n x y zs).mp hy with
      | inl e =>
        rw [e]
        cases le_total (key src n z) (key src n x) with
        | inl g => exact g
        | inr g => exact absurd g h
      | inr m => exact hz y m

theorem sorted_ordered (src : Source) (n : List Nat) : ∀ (l : List Cand), Ordered src n (sorted src n l) := by
  intro l
  induction l with
  | nil => exact trivial
  | cons x xs ih => exact ins_ordered src n x _ ih

/-- In a list that is in order, what is taken stands before what is
left. -/
theorem take_before_drop (src : Source) (n : List Nat) : ∀ (k : Nat) (l : List Cand), Ordered src n l →
    ∀ x ∈ l.take k, ∀ y ∈ l.drop k, before src n x y = true := by
  intro k
  induction k with
  | zero => intro l _ x hx; simp at hx
  | succ k ih =>
    intro l ho x hx y hy
    cases l with
    | nil => simp at hx
    | cons z zs =>
      simp only [List.take_succ_cons, List.mem_cons] at hx
      simp only [List.drop_succ_cons] at hy
      cases hx with
      | inl e => rw [e]; exact ho.1 y (List.mem_of_mem_drop hy)
      | inr m => exact ih zs ho.2 x m y hy

/-- **Every row shown matches the letters,** and is a candidate. -/
theorem shown_matches (src : Source) (kept : Nat) (n : List Nat) (cs : List Cand) :
    ∀ c ∈ shown src kept n cs, c ∈ cs ∧ hits src.mode n c = true := by
  intro c hc
  unfold shown at hc
  have := (mem_sorted src n c _).mp (List.mem_of_mem_take hc)
  exact List.mem_filter.mp this

/-- **As many rows as match, up to the bound; the count says how many
match.** -/
theorem shown_length (src : Source) (kept : Nat) (n : List Nat) (cs : List Cand) :
    (shown src kept n cs).length = min kept (all src n cs) := by
  unfold shown all
  rw [List.length_take, length_sorted]

/-- **Within the bound no candidate that matches is lost.** -/
theorem nothing_lost_within_bound (src : Source) (kept : Nat) (n : List Nat) (cs : List Cand)
    (h : all src n cs ≤ kept) : ∀ c ∈ cs, hits src.mode n c = true → c ∈ shown src kept n cs := by
  intro c hc hh
  unfold shown
  unfold all at h
  rw [List.take_of_length_le (by rw [length_sorted]; exact h)]
  exact (mem_sorted src n c _).mpr (List.mem_filter.mpr ⟨hc, hh⟩)

/-- **Past the bound only the last are lost:** a candidate that matches
and is not shown stands after every row that is. -/
theorem lost_only_behind (src : Source) (kept : Nat) (n : List Nat) (cs : List Cand) (c : Cand)
    (hc : c ∈ cs) (hh : hits src.mode n c = true) (out : c ∉ shown src kept n cs) :
    ∀ s ∈ shown src kept n cs, before src n s c = true := by
  intro s hs
  unfold shown at hs out
  have mem : c ∈ sorted src n (cs.filter (hits src.mode n)) :=
    (mem_sorted src n c _).mpr (List.mem_filter.mpr ⟨hc, hh⟩)
  rw [← List.take_append_drop kept (sorted src n (cs.filter (hits src.mode n)))] at mem
  cases List.mem_append.mp mem with
  | inl t => exact absurd t out
  | inr d => exact take_before_drop src n kept _ (sorted_ordered src n _) s hs c d

/-- **The matching set only shrinks while one types on.** -/
theorem typing_on_only_narrows (src : Source) (n m : List Nat) (cs : List Cand) :
    ∀ c ∈ cs.filter (hits src.mode (n ++ m)), c ∈ cs.filter (hits src.mode n) := by
  intro c hc
  have := List.mem_filter.mp hc
  exact List.mem_filter.mpr ⟨this.1, hits_narrow src.mode n m c this.2⟩

/-- Two lists in order that hold the same candidates are one list, when
no two candidates have one key. -/
theorem ordered_unique (src : Source) (n : List Nat) : ∀ (l1 l2 : List Cand),
    Ordered src n l1 → Ordered src n l2 → l1.Perm l2 →
    (∀ a ∈ l1, ∀ b ∈ l1, key src n a = key src n b → a = b) → l1 = l2 := by
  intro l1
  induction l1 with
  | nil =>
    intro l2 _ _ p _
    exact (List.Perm.nil_eq p)
  | cons a t1 ih =>
    intro l2 o1 o2 p inj
    cases l2 with
    | nil => exact absurd (List.Perm.eq_nil p) (by simp)
    | cons b t2 =>
      have ha : a ∈ b :: t2 := p.mem_iff.mp List.mem_cons_self
      have hb : b ∈ a :: t1 := p.mem_iff.mpr List.mem_cons_self
      have refl : ∀ x : Cand, before src n x x = true := fun x => by
        cases le_total (key src n x) (key src n x) with
        | inl g => exact g
        | inr g => exact g
      have ab : before src n a b = true := by
        cases List.mem_cons.mp hb with
        | inl e => rw [e]; exact refl a
        | inr m => exact o1.1 b m
      have ba : before src n b a = true := by
        cases List.mem_cons.mp ha with
        | inl e => rw [e]; exact refl b
        | inr m => exact o2.1 a m
      have e : a = b := inj a List.mem_cons_self b hb (le_antisymm _ _ ab ba)
      subst e
      have pt : t1.Perm t2 := List.Perm.cons_inv p
      rw [ih t2 o1.2 o2.2 pt
        (fun x hx y hy => inj x (List.mem_cons_of_mem _ hx) y (List.mem_cons_of_mem _ hy))]

theorem ins_perm (src : Source) (n : List Nat) (x : Cand) :
    ∀ (l : List Cand), (ins src n x l).Perm (x :: l) := by
  intro l
  induction l with
  | nil => exact List.Perm.refl _
  | cons z zs ih =>
    unfold ins
    by_cases h : before src n x z = true
    · simp only [h, ite_true]; exact List.Perm.refl _
    · simp only [h, Bool.false_eq_true, ite_false]
      exact (List.Perm.cons z ih).trans (List.Perm.swap x z zs)

theorem sorted_perm (src : Source) (n : List Nat) : ∀ (l : List Cand), (sorted src n l).Perm l := by
  intro l
  induction l with
  | nil => exact List.Perm.refl _
  | cons x xs ih => exact (ins_perm src n x _).trans (List.Perm.cons x ih)

/-- **The rows do not depend on the order in which the candidates
came.** A scan that finds the same files in another order shows the
same rows, when no two candidates have one place in their source. -/
theorem shown_whatever_the_arrival (src : Source) (kept : Nat) (n : List Nat) (cs cs' : List Cand)
    (p : cs.Perm cs') (once : ∀ a ∈ cs, ∀ b ∈ cs, key src n a = key src n b → a = b) :
    shown src kept n cs = shown src kept n cs' := by
  unfold shown
  have pf : (cs.filter (hits src.mode n)).Perm (cs'.filter (hits src.mode n)) := p.filter _
  have ps : (sorted src n (cs.filter (hits src.mode n))).Perm (sorted src n (cs'.filter (hits src.mode n))) :=
    (sorted_perm src n _).trans (pf.trans (sorted_perm src n _).symm)
  have inj : ∀ a ∈ sorted src n (cs.filter (hits src.mode n)),
      ∀ b ∈ sorted src n (cs.filter (hits src.mode n)), key src n a = key src n b → a = b := by
    intro a ha b hb e
    exact once a (List.mem_filter.mp ((mem_sorted src n a _).mp ha)).1 b
      (List.mem_filter.mp ((mem_sorted src n b _).mp hb)).1 e
  rw [ordered_unique src n _ _ (sorted_ordered src n _) (sorted_ordered src n _) ps inj]

/-! ## 6. Enter, and the focus -/

/-- The word a list is for, as it stands: its trigger, where it begins,
its letters, and how many times it was changed. A letter typed or
removed makes it another word to the list: rows and frames for the word
as it was count for nothing. -/
structure Query where
  trigger : Trigger
  beg : Nat
  letters : List Nat
  change : Nat
  deriving DecidableEq, Repr

/-- The rows a source answered with: for which word, the rows that can
be picked, best first, and whether the source has finished. -/
structure Rows where
  word : Query
  ids : List Nat
  complete : Bool
  deriving DecidableEq, Repr

/-- A frame that was drawn: for which word, and the row it showed in
focus. -/
structure Frame where
  word : Query
  focus : Option Nat
  deriving DecidableEq, Repr

/-- What the last frame showed for the word as it stands: nothing when
it was drawn for another word or not at all; else its focus, which is
none when it drew no row. -/
def shownFocus (now : Query) (painted : Option Frame) : Option (Option Nat) :=
  match painted with
  | some f => if f.word = now then some f.focus else none
  | none => none

/-- The row a key moved to, while it is among the rows. -/
def movedTo (moved : Option Nat) (r : Rows) : Option Nat :=
  match moved with
  | some to => if to ∈ r.ids then some to else none
  | none => none

/-- The focus a frame draws on the rows for the word as it stands: the
row a key moved to; else the row the last frame for this word showed,
while it is among the rows; else the first row. -/
def focus (now : Query) (moved : Option Nat) (last : Option Frame) (r : Rows) : Option Nat :=
  match movedTo moved r with
  | some to => some to
  | none =>
    match shownFocus now last with
    | some (some id) => if id ∈ r.ids then some id else r.ids.head?
    | some none => r.ids.head?
    | none => r.ids.head?

/-- What Enter does. -/
inductive Out where
  /-- The row replaces the word. -/
  | take (id : Nat)
  /-- Enter is the prompt's: the draft is sent. -/
  | send
  /-- Nothing yet: the pick waits for the rows, and no key is read. -/
  | wait
  /-- Nothing: no row is taken and the draft is not sent. -/
  | stay
  deriving DecidableEq, Repr

/-- A row is taken, unless it is what the word names already: then the
word is named to its end and Enter sends. -/
def pickOr (named : Option Nat) (id : Nat) : Out := if named = some id then .send else .take id

/-- Typed ahead of the screen: no frame was drawn for the word as it
stands. A source that has finished gives its first row, or with none
there is no list and Enter sends. One that has not finished is waited
for: its first row so far depends on the walk. -/
def ahead (named : Option Nat) (r : Rows) : Out :=
  if r.complete then
    match r.ids.head? with
    | some id => pickOr named id
    | none => .send
  else .wait

/-- No key moved the focus. -/
def unmoved (now : Query) (named : Option Nat) (painted : Option Frame) (r : Rows) : Out :=
  match shownFocus now painted with
  | none => ahead named r
  | some none =>
    if r.ids.isEmpty then (if r.complete then .send else .wait) else .stay
  | some (some id) => if id ∈ r.ids then pickOr named id else .stay

/-- What Enter does under a word whose list is open. `now`: the word as
it stands. `named`: what it names already. `moved`: the row a key moved
to since it changed. `painted`: the last frame when the key was pressed.
`rows`: the rows there are. -/
def enter (now : Query) (named moved : Option Nat) (painted : Option Frame) (rows : Option Rows) :
    Out :=
  match rows with
  | none => .wait
  | some r =>
    if r.word ≠ now then .wait
    else
      match movedTo moved r with
      | some to => pickOr named to
      | none => unmoved now named painted r

theorem head_mem (l : List Nat) (id : Nat) (h : l.head? = some id) : id ∈ l := by
  cases l with
  | nil => cases h
  | cons x xs =>
    simp only [List.head?_cons, Option.some.injEq] at h
    rw [← h]; exact List.mem_cons_self

theorem movedTo_mem (moved : Option Nat) (r : Rows) (to : Nat) (h : movedTo moved r = some to) :
    to ∈ r.ids ∧ moved = some to := by
  unfold movedTo at h
  split at h
  · split at h
    · injection h with h; rw [← h]; exact ⟨by assumption, rfl⟩
    · cases h
  · cases h

theorem pickOr_take (named : Option Nat) (id x : Nat) (h : pickOr named id = .take x) :
    x = id ∧ named ≠ some id := by
  unfold pickOr at h
  split at h
  · cases h
  · injection h with h; exact ⟨h.symm, by assumption⟩

theorem pickOr_send (named : Option Nat) (id : Nat) (h : pickOr named id = .send) : named = some id := by
  unfold pickOr at h
  split at h
  · assumption
  · cases h

theorem ahead_take (named : Option Nat) (r : Rows) (x : Nat) (h : ahead named r = .take x) :
    x ∈ r.ids ∧ named ≠ some x := by
  unfold ahead at h
  split at h
  · split at h
    · rename_i id hd
      have e := pickOr_take named id x h
      rw [e.1]; exact ⟨head_mem _ _ hd, e.2⟩
    · cases h
  · cases h

theorem ahead_send (named : Option Nat) (r : Rows) (h : ahead named r = .send) :
    (r.ids = [] ∧ r.complete = true) ∨ ∃ id, id ∈ r.ids ∧ named = some id := by
  unfold ahead at h
  split at h
  · rename_i hc
    split at h
    · rename_i id hd
      exact Or.inr ⟨id, head_mem _ _ hd, pickOr_send named id h⟩
    · rename_i hd
      refine Or.inl ⟨?_, hc⟩
      cases hl : r.ids with
      | nil => rfl
      | cons a as => rw [hl] at hd; cases hd
  · cases h

theorem unmoved_take (now : Query) (named : Option Nat) (painted : Option Frame) (r : Rows) (x : Nat)
    (h : unmoved now named painted r = .take x) : x ∈ r.ids ∧ named ≠ some x := by
  unfold unmoved at h
  split at h
  · exact ahead_take named r x h
  · split at h
    · split at h <;> cases h
    · cases h
  · rename_i id _
    split at h
    · have e := pickOr_take named id x h
      rw [e.1]; exact ⟨by assumption, e.2⟩
    · cases h

theorem unmoved_send (now : Query) (named : Option Nat) (painted : Option Frame) (r : Rows)
    (h : unmoved now named painted r = .send) :
    (r.ids = [] ∧ r.complete = true) ∨ ∃ id, id ∈ r.ids ∧ named = some id := by
  unfold unmoved at h
  split at h
  · exact ahead_send named r h
  · split at h
    · rename_i he
      split at h
      · rename_i hc
        exact Or.inl ⟨List.isEmpty_iff.mp he, hc⟩
      · cases h
    · cases h
  · rename_i id _
    split at h
    · exact Or.inr ⟨id, by assumption, pickOr_send named id h⟩
    · cases h

/-- **Enter takes a row only from the rows for the word as it stands,**
and never the row the word names already. -/
theorem enter_takes_from_rows (now : Query) (named moved : Option Nat) (painted : Option Frame)
    (rows : Option Rows) (id : Nat) (h : enter now named moved painted rows = .take id) :
    ∃ r, rows = some r ∧ r.word = now ∧ id ∈ r.ids ∧ named ≠ some id := by
  unfold enter at h
  split at h
  · cases h
  · rename_i r
    split at h
    · cases h
    · rename_i e
      refine ⟨r, rfl, Classical.not_not.mp e, ?_⟩
      split at h
      · rename_i to hm
        have e2 := pickOr_take named to id h
        rw [e2.1]; exact ⟨(movedTo_mem moved r to hm).1, e2.2⟩
      · exact unmoved_take now named painted r id h

/-- **Enter sends only when no list is open for the word, or the word
is named to its end:** the rows for the word as it stands are there,
and either the source has finished with none, or the word already names
the very row in focus, the one Enter is for. -/
theorem enter_sends_only_when (now : Query) (named moved : Option Nat) (painted : Option Frame)
    (rows : Option Rows) (h : enter now named moved painted rows = .send) :
    ∃ r, rows = some r ∧ r.word = now ∧
      ((r.ids = [] ∧ r.complete = true) ∨
        ∃ id, named = some id ∧ focus now moved painted r = some id) := by
  unfold enter at h
  split at h
  · cases h
  · rename_i r
    split at h
    · cases h
    · rename_i e
      refine ⟨r, rfl, Classical.not_not.mp e, ?_⟩
      split at h
      · rename_i to hm
        exact Or.inr ⟨to, pickOr_send named to h, by simp [focus, hm]⟩
      · rename_i hm
        unfold unmoved at h
        split at h
        · rename_i hs
          unfold ahead at h
          split at h
          · rename_i hc
            split at h
            · rename_i id hd
              exact Or.inr ⟨id, pickOr_send named id h, by simp [focus, hm, hs, hd]⟩
            · rename_i hd
              refine Or.inl ⟨?_, hc⟩
              cases hl : r.ids with
              | nil => rfl
              | cons a as => rw [hl] at hd; cases hd
          · cases h
        · split at h
          · rename_i he
            split at h
            · rename_i hc
              exact Or.inl ⟨List.isEmpty_iff.mp he, hc⟩
            · cases h
          · cases h
        · rename_i id hs
          split at h
          · rename_i hin
            exact Or.inr ⟨id, pickOr_send named id h, by simp [focus, hm, hs, hin]⟩
          · cases h

/-- **A half-typed prompt is never sent because rows are late.** A word
that names nothing is sent only when its source has finished and has no
row for it. -/
theorem half_typed_is_never_sent (now : Query) (moved : Option Nat) (painted : Option Frame)
    (rows : Option Rows) (h : enter now none moved painted rows = .send) :
    ∃ r, rows = some r ∧ r.word = now ∧ r.ids = [] ∧ r.complete = true := by
  obtain ⟨r, e1, e2, e3⟩ := enter_sends_only_when now none moved painted rows h
  cases e3 with
  | inl e => exact ⟨r, e1, e2, e.1, e.2⟩
  | inr e => obtain ⟨_, e, _⟩ := e; cases e

/-- **After a key moved the focus, Enter is for the row moved to.** -/
theorem enter_is_the_row_moved_to (now : Query) (named : Option Nat) (to : Nat)
    (painted : Option Frame) (r : Rows) (mine : r.word = now) (there : to ∈ r.ids) :
    enter now named (some to) painted (some r) = pickOr named to := by
  simp [enter, movedTo, mine, there]

/-- **Where a frame was drawn for the word as it stands and no key
moved the focus, Enter is for the row that frame showed.** -/
theorem enter_is_the_focus_shown (now : Query) (named : Option Nat) (f : Frame) (r : Rows) (id : Nat)
    (same : f.word = now) (showed : f.focus = some id) (mine : r.word = now) (there : id ∈ r.ids) :
    enter now named none (some f) (some r) = pickOr named id := by
  simp [enter, movedTo, unmoved, shownFocus, mine, same, showed, there]

/-- **Rows that arrive after the frame change nothing that Enter does:**
whatever the rows, as long as the row shown is among them. -/
theorem late_rows_change_nothing (now : Query) (named : Option Nat) (f : Frame) (r r' : Rows) (id : Nat)
    (same : f.word = now) (showed : f.focus = some id) (mine : r.word = now) (mine' : r'.word = now)
    (there : id ∈ r.ids) (there' : id ∈ r'.ids) :
    enter now named none (some f) (some r) = enter now named none (some f) (some r') := by
  rw [enter_is_the_focus_shown now named f r id same showed mine there,
    enter_is_the_focus_shown now named f r' id same showed mine' there']

/-- **A list that is drawn and shows no row to take is never sent
past:** rows have come since, and Enter does nothing. -/
theorem shown_none_stays (now : Query) (named : Option Nat) (f : Frame) (r : Rows)
    (same : f.word = now) (showed : f.focus = none) (mine : r.word = now) (some_ : r.ids ≠ []) :
    enter now named none (some f) (some r) = .stay := by
  have e : r.ids.isEmpty = false := by
    cases hl : r.ids with
    | nil => exact absurd hl some_
    | cons a as => rfl
  simp [enter, movedTo, unmoved, shownFocus, mine, same, showed, e]

/-- **With no rows for the word as it stands, Enter waits.** -/
theorem enter_waits_for_rows (now : Query) (named moved : Option Nat) (painted : Option Frame) :
    enter now named moved painted none = .wait := rfl

theorem enter_waits_for_its_rows (now : Query) (named moved : Option Nat) (painted : Option Frame)
    (r : Rows) (other : r.word ≠ now) : enter now named moved painted (some r) = .wait := by
  simp [enter, other]

/-- **Typed ahead of the screen with a source that has finished, Enter
is for the first row:** the same keys take the same row, however fast
they came. -/
theorem typed_ahead_takes_first (now : Query) (named : Option Nat) (f : Frame) (r : Rows) (id : Nat)
    (aheadOf : f.word ≠ now) (mine : r.word = now) (done : r.complete = true)
    (first : r.ids.head? = some id) :
    enter now named none (some f) (some r) = pickOr named id := by
  simp [enter, movedTo, unmoved, shownFocus, ahead, mine, aheadOf, done, first]

/-- **Typed ahead with a source that has not finished, Enter waits:**
the first row so far is not what the same keys take the next time. -/
theorem typed_ahead_waits_unfinished (now : Query) (named : Option Nat) (f : Frame) (r : Rows)
    (aheadOf : f.word ≠ now) (mine : r.word = now) (going : r.complete = false) :
    enter now named none (some f) (some r) = .wait := by
  simp [enter, movedTo, unmoved, shownFocus, ahead, mine, aheadOf, going]

/-- The focus is a row of the rows. -/
theorem focus_in_rows (now : Query) (moved : Option Nat) (last : Option Frame) (r : Rows) (id : Nat)
    (h : focus now moved last r = some id) : id ∈ r.ids := by
  unfold focus at h
  split at h
  · rename_i to hm
    injection h with h; rw [← h]; exact (movedTo_mem moved r to hm).1
  · split at h
    · split at h
      · injection h with h; rw [← h]; assumption
      · exact head_mem _ _ h
    · exact head_mem _ _ h
    · exact head_mem _ _ h

/-- **The focus once shown is held:** a row that arrives later, also a
better one, goes in without moving it. -/
theorem focus_held (now : Query) (f : Frame) (r : Rows) (id : Nat)
    (same : f.word = now) (showed : f.focus = some id) (there : id ∈ r.ids) :
    focus now none (some f) r = some id := by
  simp [focus, movedTo, shownFocus, same, showed, there]

/-- **A key moves the focus.** -/
theorem focus_follows_a_move (now : Query) (to : Nat) (last : Option Frame) (r : Rows)
    (there : to ∈ r.ids) : focus now (some to) last r = some to := by
  simp [focus, movedTo, there]

/-- **A word that was changed starts the focus anew at the first row.** -/
theorem focus_starts_first (now : Query) (f : Frame) (r : Rows) (other : f.word ≠ now) :
    focus now none (some f) r = r.ids.head? := by
  simp [focus, movedTo, shownFocus, other]

/-- **What the next frame draws in focus is what Enter is for,** when
no key comes between: the screen and the key agree. -/
theorem enter_is_the_focus_drawn (now : Query) (named moved : Option Nat) (last : Option Frame)
    (r : Rows) (id : Nat) (mine : r.word = now) (drawn : focus now moved last r = some id) :
    enter now named none (some ⟨now, some id⟩) (some r) = pickOr named id := by
  exact enter_is_the_focus_shown now named ⟨now, some id⟩ r id rfl rfl mine
    (focus_in_rows now moved last r id drawn)

/-! ## Instances -/

/-- `see /re "@a(@b ` then a folded paste and `/x`:
`s e e _ / r e _ " @ a ( @ b _ F F / x`. -/
def draft : List Kind :=
  [.letter, .letter, .letter, .blank, .slash, .letter, .letter, .blank, .quote, .atsign, .letter,
   .opens, .atsign, .letter, .blank, .fold, .fold, .slash, .letter]

example : spans draft = [⟨.slash, 4, 7⟩, ⟨.mention, 9, 12⟩, ⟨.mention, 12, 14⟩, ⟨.slash, 17, 19⟩] := by decide
-- A `/` inside a word begins nothing, and an `@` word holds it.
example : spans [.letter, .slash, .letter] = [] := by decide
example : spans [.atsign, .letter, .slash, .letter] = [⟨.mention, 0, 4⟩] := by decide
-- A `/` word ends at a mark; an `@` word does not.
example : spans [.slash, .letter, .mark, .letter] = [⟨.slash, 0, 2⟩] := by decide
example : spans [.atsign, .letter, .mark, .letter] = [⟨.mention, 0, 4⟩] := by decide
-- An opener alone is a word with no letters.
example : spans [.slash] = [⟨.slash, 0, 1⟩] := by decide
-- After a bracket a `/` begins a word, but not inside an `@` word: a path may hold `(/`.
example : spans [.opens, .slash, .letter] = [⟨.slash, 1, 3⟩] := by decide
example : spans [.atsign, .opens, .slash, .letter] = [⟨.mention, 0, 4⟩] := by decide
example : spans [.slash, .letter, .quote, .atsign, .letter] = [⟨.slash, 0, 2⟩, ⟨.mention, 3, 5⟩] := by decide
-- A fold is in no word and a word may begin after it.
example : spans [.atsign, .letter, .fold, .atsign, .letter] = [⟨.mention, 0, 2⟩, ⟨.mention, 3, 5⟩] := by decide
example : spans [.letter, .atsign, .letter] = [] := by decide
-- The same words wherever they stand in the draft.
example : spans (List.replicate 9 .blank ++ [.slash, .letter, .quote, .slash, .letter])
    = [⟨.slash, 9, 11⟩, ⟨.slash, 12, 14⟩] := by decide

def skill (s : Span) : Option Nat :=
  if s == ⟨.slash, 4, 7⟩ then some 70 else if s == ⟨.slash, 17, 19⟩ then some 71
  else if s == ⟨.slash, 0, 2⟩ then some 72 else none

def facts : Facts := ⟨draft, [], [], skill⟩

example : acts facts (spans draft) = [⟨⟨.slash, 4, 7⟩, 70⟩, ⟨⟨.slash, 17, 19⟩, 71⟩] := by decide
example : marks (acts facts (spans draft)) = [⟨.slash, 4, 7⟩, ⟨.slash, 17, 19⟩] := by decide
example : effects (acts facts (spans draft)) = [70, 71] := by decide
-- A paste that reaches into a word by one byte takes it out.
example : acts { facts with inert := [(6, 7)] } (spans draft) = [⟨⟨.slash, 17, 19⟩, 71⟩] := by decide
example : acts { facts with inert := [(0, 4)] } (spans draft)
    = [⟨⟨.slash, 4, 7⟩, 70⟩, ⟨⟨.slash, 17, 19⟩, 71⟩] := by decide
example : acts { facts with inert := [(0, 19)] } (spans draft) = [] := by decide
-- A paste that ends where a word begins, or begins where it ends, leaves it.
example : acts { facts with inert := [(7, 9)] } (spans draft)
    = [⟨⟨.slash, 4, 7⟩, 70⟩, ⟨⟨.slash, 17, 19⟩, 71⟩] := by decide
-- A pick names the word it covers exactly, and no other.
example : taken [((9, 12), 5)] ⟨.mention, 9, 12⟩ = some 5 := by decide
example : taken [((9, 12), 5)] ⟨.mention, 9, 11⟩ = none := by decide
example : acts { facts with held := [((9, 12), 5)] } (spans draft)
    = [⟨⟨.slash, 4, 7⟩, 70⟩, ⟨⟨.mention, 9, 12⟩, 5⟩, ⟨⟨.slash, 17, 19⟩, 71⟩] := by decide
-- A pick stands though its bytes came back by a paste; a word by letters does not.
example : acts { facts with held := [((9, 12), 5)], inert := [(0, 19)] } (spans draft)
    = [⟨⟨.mention, 9, 12⟩, 5⟩] := by decide
-- A picked path with a blank and a bracket in it is one word, and acts: `@docs/my file (v2).md`,
-- four of its bytes shown. Typed, the same bytes are two words and a bracket.
example : spans [.letter, .blank, .atsign, .held, .held, .held, .held, .blank, .letter]
    = [⟨.mention, 2, 7⟩] := by decide
example : spans [.letter, .blank, .atsign, .letter, .blank, .opens, .letter, .blank, .letter]
    = [⟨.mention, 2, 4⟩] := by decide
example : acts ⟨[.letter, .blank, .atsign, .held, .held, .held, .held, .blank, .letter], [], [((2, 7), 5)], skill⟩
    (spans [.letter, .blank, .atsign, .held, .held, .held, .held, .blank, .letter])
    = [⟨⟨.mention, 2, 7⟩, 5⟩] := by decide
-- A letter typed straight after the pick makes the word longer than the pick: it is no pick then.
example : acts ⟨[.atsign, .held, .held, .letter], [], [((0, 3), 5)], skill⟩
    (spans [.atsign, .held, .held, .letter]) = [] := by decide
-- `/re/x`: the word `/re` does not end as a word.
example : spans [.slash, .letter, .slash, .letter] = [⟨.slash, 0, 2⟩] := by decide
example : acts { facts with ks := [.slash, .letter, .slash, .letter] } [⟨.slash, 0, 2⟩] = [] := by decide
example : acts { facts with ks := [.slash, .letter, .closes] } [⟨.slash, 0, 2⟩]
    = [⟨⟨.slash, 0, 2⟩, 72⟩] := by decide
example : acts { facts with ks := [.slash, .letter] } [⟨.slash, 0, 2⟩] = [⟨⟨.slash, 0, 2⟩, 72⟩] := by decide

example : listed (spans draft) 6 [] none = some ⟨.slash, 4, 7⟩ := by decide
example : listed (spans draft) 7 [] none = some ⟨.slash, 4, 7⟩ := by decide
example : listed (spans draft) 4 [] none = none := by decide
example : listed (spans draft) 8 [] none = none := by decide
-- Part of it pasted: it still lists. All of it pasted: it does not.
example : listed (spans draft) 6 [(5, 7)] none = some ⟨.slash, 4, 7⟩ := by decide
example : listed (spans draft) 6 [(4, 7)] none = none := by decide
-- Esc closed the list of `/re`: no list while the word stands so. It still acts.
example : listed (spans draft) 6 [] (some (4, 7)) = none := by decide
example : acts facts (spans draft) = [⟨⟨.slash, 4, 7⟩, 70⟩, ⟨⟨.slash, 17, 19⟩, 71⟩] := by decide
example : listed (spans draft) 13 [] (some (4, 7)) = some ⟨.mention, 12, 14⟩ := by decide
-- `/rev`, Esc, then a letter: the word is another, and its list opens again.
example : listed (spans [.slash, .letter, .letter, .letter]) 4 [] (some (0, 3)) = some ⟨.slash, 0, 4⟩ := by decide

example : pick [1, 2, 3, 4, 5, 6] ⟨.mention, 2, 4⟩ [9, 9, 9] = [1, 2, 9, 9, 9, 5, 6] := by decide
example : pick [1, 2, 3, 4] ⟨.mention, 0, 4⟩ [] = [] := by decide

example : le (1, 2, 3) (1, 2, 3) = true := by decide
example : le (1, 2, 3) (1, 3, 0) = true := by decide
example : le (2, 0, 0) (1, 9, 9) = false := by decide
example : sub [1, 3] [1, 2, 3] = true := by decide
example : quick [3, 1] [1, 2, 3] = true := by decide
example : quick [3, 4] [1, 2, 3] = false := by decide
example : quick [1, 2, 3] [1, 2, 3] = true := by decide
example : quick [3, 3] [1, 2, 3] = true ∧ sub [3, 3] [1, 2, 3] = false := by decide
example : sub [3, 1] [1, 2, 3] = false := by decide
example : sub [] [] = true := by decide
example : sub [1] [] = false := by decide
example : sub [1, 1] [1] = false := by decide
example : run [2, 3] [1, 2, 3] = true := by decide
example : run [1, 3] [1, 2, 3] = false := by decide
example : pre [1, 2] [1, 2, 3] = true := by decide
example : pre [2] [1, 2, 3] = false := by decide

/-- `src/` is 1 2 3 9; names: `ma` 4 5, `mai` 4 5 6, `oma` 7 4 5,
`m-a` 4 8 5; a file in a folder `m/` whose name begins with `a`; a file
whose folder is `ma/`. -/
def cMain : Cand := ⟨1, [1, 2, 3, 9], [4, 5], 0⟩
def cMainly : Cand := ⟨2, [1, 2, 3, 9], [4, 5, 6], 1⟩
def cDomain : Cand := ⟨3, [1, 2, 3, 9], [7, 4, 5], 2⟩
def cSplit : Cand := ⟨4, [1, 2, 3, 9], [4, 8, 5], 3⟩
def cFolder : Cand := ⟨5, [4, 9], [5, 7], 4⟩
def cOther : Cand := ⟨6, [1, 9], [7, 7], 5⟩
def cPathRun : Cand := ⟨7, [4, 5, 9], [7], 6⟩
def tree : List Cand := [cOther, cPathRun, cFolder, cSplit, cDomain, cMainly, cMain]
/-- A file under a folder `ma/`, and a file under `x/ma/`: the letters
`ma` begin the first path and stand inside the second, which is the
shorter and the earlier of the two. -/
def cStart : Cand := ⟨9, [4, 5, 9, 9], [7], 9⟩
def cInside : Cand := ⟨8, [1, 4, 5], [7], 0⟩
def files : Source := ⟨.inOrder, true⟩
def skills : Source := ⟨.runs, true⟩
/-- The commands: a run only, and their own order in every class. -/
def commands : Source := ⟨.runs, false⟩

example : cls .inOrder [4, 5] cMain = some .exact := by decide
example : cls .inOrder [4, 5] cMainly = some .first := by decide
example : cls .inOrder [4, 5] cDomain = some .nameRun := by decide
example : cls .inOrder [4, 5] cPathRun = some .pathFirst := by decide
example : cls .inOrder [4, 5] cInside = some .pathRun := by decide
-- A match at the path's start stands before one inside it, though that one is shorter and earlier.
example : (shown files 8 [4, 5] [cInside, cStart]).map (·.id) = [9, 8] := by decide
example : cls .inOrder [4, 5] cSplit = some .nameOrder := by decide
example : cls .inOrder [4, 5] cFolder = some .pathOrder := by decide
example : cls .inOrder [4, 5] cOther = none := by decide
example : cls .runs [4, 5] cSplit = none := by decide
example : cls .runs [4, 5] cFolder = none := by decide
example : cls .runs [4, 5] cPathRun = some .pathFirst := by decide
example : cls .runs [4, 5] cInside = some .pathRun := by decide
example : cls .inOrder [] cOther = some .first := by decide
example : (shown files 8 [4, 5] tree).map (·.id) = [1, 2, 3, 7, 4, 5] := by decide
example : (shown files 8 [4, 5] tree.reverse).map (·.id) = [1, 2, 3, 7, 4, 5] := by decide
example : (shown skills 8 [4, 5] tree).map (·.id) = [1, 2, 3, 7] := by decide
example : (shown files 2 [4, 5] tree).map (·.id) = [1, 2] := by decide
example : all files [4, 5] tree = 6 := by decide
-- The commands keep their own order where the letters only begin them: the
-- longer name that only shows something stands before the shorter one.
example : (shown commands 8 [4] [⟨1, [], [4, 5, 6, 7], 0⟩, ⟨2, [], [4, 5], 1⟩, ⟨3, [], [9, 4], 2⟩]).map (·.id)
    = [1, 2, 3] := by decide
example : (shown skills 8 [4] [⟨1, [], [4, 5, 6, 7], 0⟩, ⟨2, [], [4, 5], 1⟩, ⟨3, [], [9, 4], 2⟩]).map (·.id)
    = [2, 1, 3] := by decide
-- The whole name typed stands first, whatever the commands' order.
example : (shown commands 8 [4, 5] [⟨1, [], [4, 5, 6, 7], 0⟩, ⟨2, [], [4, 5], 1⟩]).map (·.id) = [2, 1] := by decide
example : all skills [4, 5] tree = 4 := by decide
example : (shown files 8 [4, 5, 6] tree).map (·.id) = [2] := by decide
example : (shown files 8 [4, 5, 6] [⟨8, [], [7, 4, 5, 6], 0⟩, ⟨9, [1, 9], [4, 5, 6], 1⟩]).map (·.id)
    = [9, 8] := by decide
-- With no letters the source's own order stands alone, whatever the lengths.
example : (shown files 3 [] [⟨1, [], [7], 2⟩, ⟨2, [], [8], 0⟩, ⟨3, [], [9], 1⟩]).map (·.id) = [2, 3, 1] := by decide
example : (shown skills 3 [] [⟨1, [], [7, 7, 7], 0⟩, ⟨2, [], [8], 1⟩]).map (·.id) = [1, 2] := by decide
example : (shown skills 3 [7] [⟨1, [], [7, 7, 7], 0⟩, ⟨2, [], [7, 8], 1⟩]).map (·.id) = [2, 1] := by decide

/-- `/re` at byte 4, changed twice. -/
def q : Query := ⟨.slash, 4, [4, 5], 2⟩
def rowsNow : Rows := ⟨q, [1, 2, 3], true⟩
example : enter q none none (some ⟨q, some 2⟩) (some rowsNow) = .take 2 := by decide
-- Rows that came after the frame put another row first: Enter still takes the row shown,
-- and the next frame still shows it.
example : enter q none none (some ⟨q, some 2⟩) (some ⟨q, [9, 1, 2, 3], false⟩) = .take 2 := by decide
example : focus q none (some ⟨q, some 2⟩) ⟨q, [9, 1, 2, 3], false⟩ = some 2 := by decide
-- The frame showed no row and rows have come: nothing, and the draft is not sent.
example : enter q none none (some ⟨q, none⟩) (some rowsNow) = .stay := by decide
-- The row shown is gone.
example : enter q none none (some ⟨q, some 7⟩) (some rowsNow) = .stay := by decide
example : focus q none (some ⟨q, some 7⟩) rowsNow = some 1 := by decide
-- The frame is for the word as it was: typed ahead. A finished source gives its first row;
-- one that has not finished is waited for.
example : enter q none none (some ⟨{ q with change := 1 }, some 3⟩) (some rowsNow) = .take 1 := by decide
example : enter q none none none (some rowsNow) = .take 1 := by decide
example : enter q none none none (some ⟨q, [1, 2, 3], false⟩) = .wait := by decide
-- The same letters under another trigger, or typed again after a change, are another word.
example : enter q none none (some ⟨{ q with trigger := .mention }, some 3⟩) (some rowsNow) = .take 1 := by decide
example : enter q none none (some ⟨q, some 3⟩) (some ⟨{ q with change := 3 }, [1, 2, 3], true⟩) = .wait := by decide
-- The rows are for another word, or not there.
example : enter q none none (some ⟨q, some 2⟩) none = .wait := by decide
-- No row for the word: a source that has finished has no list, and Enter sends; one that
-- has not is waited for, whatever the frame showed.
example : enter q none none (some ⟨q, none⟩) (some ⟨q, [], true⟩) = .send := by decide
example : enter q none none (some ⟨q, none⟩) (some ⟨q, [], false⟩) = .wait := by decide
example : enter q none none none (some ⟨q, [], true⟩) = .send := by decide
example : enter q none none none (some ⟨q, [], false⟩) = .wait := by decide
-- The word names the row Enter is for: it is named to its end, and Enter sends.
example : enter q (some 2) none (some ⟨q, some 2⟩) (some rowsNow) = .send := by decide
example : enter q (some 1) none none (some rowsNow) = .send := by decide
-- It names a row, and the focus is on another: that one is taken.
example : enter q (some 1) none (some ⟨q, some 2⟩) (some rowsNow) = .take 2 := by decide
example : enter q (some 1) (some 3) (some ⟨q, some 1⟩) (some rowsNow) = .take 3 := by decide
-- A key moved the focus: that row, whatever a frame showed; when it is gone, what the frame showed.
example : enter q none (some 3) (some ⟨q, some 2⟩) (some rowsNow) = .take 3 := by decide
example : enter q none (some 3) none (some rowsNow) = .take 3 := by decide
example : enter q none (some 7) (some ⟨q, some 2⟩) (some rowsNow) = .take 2 := by decide
example : focus q (some 3) (some ⟨q, some 2⟩) rowsNow = some 3 := by decide
example : focus q (some 7) (some ⟨q, some 2⟩) rowsNow = some 2 := by decide
example : focus q none none rowsNow = some 1 := by decide
example : focus q none (some ⟨q, none⟩) ⟨q, [], false⟩ = none := by decide

end Calculus.Words
