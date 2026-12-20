import Extracted.WritfoldCore.Rulescope
import Writfold.Account
import Writfold.Guard

/-!
# A rule's scope, told or doubted (#397)

Theorems over the Aeneas translation of `writfold_core::rulescope`
(`docs/rfcs/2026-12-04-rule-scope-words-and-patterns.md`).

- `begins_spec`: `begins head upto word` holds exactly when `upto` is
  within both and their first `upto` bytes agree.
- `word_names_spec`, `word_names_iff`: a listed word names a word that is
  it, or it followed by `=` and a value (`among_spec` of the RFC, `listed_word_spec` here).
- `listed_names_spec`, `any_listed_spec`: some listed word names some word
  of the command, every word looked at (`among_first_word_only` is the
  mutant that looks at one).
- `word_fact_spec`: the answer is `account::search` over the read words;
  `word_fact_unread_never_unmet`: a word that did not read never makes it
  unmet.
- `in_word_scope_spec`, `words_applies`: the rule judges the command as
  `guard::applies` says of the two answers, an absent key being `Met` for
  `command_has` and `Unmet` for `command_lacks`; `in_word_scope_doubt`
  (a doubt keeps the rule), `in_word_scope_no_keys` (no keys: as before).
- `pattern_takes_spec` (the table), `takes_exact` (a name with no trailing
  `*` decides as `==`), `takes_only_adds` (appending `*` takes every name
  the name took).

Each named theorem unfolds the function it is about, so a mutant of that
function breaks the theorem itself (`proofs/mutants.py`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.RuleScope

theorem vec_deref_val {γ : Type} (v : alloc.vec.Vec γ) : (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref, Slice.from_val]

/-- The first `k` bytes of `h` are those of `w`, `k` being within both. -/
def Begins (h w : List U8) (k : Nat) : Prop :=
  k ≤ h.length ∧ k ≤ w.length ∧ ∀ j, j < k → h[j]? = w[j]?

theorem begins_loop_spec (head word : Slice U8) (upto i : Usize)
    (hu : upto.val ≤ head.val.length) (hw : upto.val ≤ word.val.length) (hi : i.val ≤ upto.val)
    (hp : ∀ j, j < i.val → head.val[j]? = word.val[j]?) :
    rulescope.begins_loop head upto word i ⦃ r => r = true ↔
      ∀ j, j < upto.val → head.val[j]? = word.val[j]? ⦄ := by
  unfold rulescope.begins_loop
  apply loop.spec_decr_nat (fun i : Usize => upto.val - i.val)
    (fun i : Usize => i.val ≤ upto.val ∧ ∀ j, j < i.val → head.val[j]? = word.val[j]?)
  · intro i ⟨hi, hp⟩
    unfold rulescope.begins_loop.body
    split_ifs with hlt
    · step as ⟨ x, hx ⟩
      step as ⟨ y, hy ⟩
      split_ifs with hne
      · simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
        intro hall
        rw [bne_iff_ne] at hne
        apply hne
        have := hall i.val (by scalar_tac)
        rw [List.getElem?_eq_getElem (by scalar_tac), List.getElem?_eq_getElem (by scalar_tac)]
          at this
        simp only [Option.some.injEq] at this
        rw [hx, hy, this]
      · rw [bne_iff_ne, not_not] at hne
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj
        by_cases hji : j < i.val
        · exact hp j hji
        · have : j = i.val := by scalar_tac
          subst this
          rw [List.getElem?_eq_getElem (by scalar_tac), List.getElem?_eq_getElem (by scalar_tac),
            ← hx, ← hy, hne]
    · simp only [WP.spec_ok, true_iff]
      intro j hj
      exact hp j (by scalar_tac)
  · exact ⟨hi, hp⟩

/-- `begins` is `Begins`. -/
theorem begins_spec (head : Slice U8) (upto : Usize) (word : Slice U8) :
    rulescope.begins head upto word ⦃ r => r = true ↔ Begins head.val word.val upto.val ⦄ := by
  unfold rulescope.begins
  dsimp only
  split_ifs with h1 h2
  · simp only [WP.spec_ok, Bool.false_eq_true, false_iff, Begins]
    intro ⟨hh, _, _⟩; scalar_tac
  · simp only [WP.spec_ok, Bool.false_eq_true, false_iff, Begins]
    intro ⟨_, hw, _⟩; scalar_tac
  · apply WP.spec_mono (begins_loop_spec head word upto 0#usize (by scalar_tac) (by scalar_tac)
      (by simp) (fun j hj => by simp at hj))
    intro r hr
    rw [hr]
    exact ⟨fun h => ⟨by scalar_tac, by scalar_tac, h⟩, fun h => h.2.2⟩

/-- `begins` never fails, for any input. -/
theorem begins_total (head : Slice U8) (upto : Usize) (word : Slice U8) :
    rulescope.begins head upto word ⦃ _ => True ⦄ :=
  WP.spec_mono (begins_spec head upto word) (fun _ _ => trivial)

/-- A listed word names a word: exactly (`valued` false), or followed by
`=` and a value (`valued` true). -/
def namesB (valued : Bool) (l w : List U8) : Bool :=
  if valued then
    w.take l.length == l && decide (l.length < w.length) && w[l.length]? == some 61#u8
  else w.length == l.length && w.take l.length == l

/-- The first `l.length` bytes of `w` are `l`. -/
theorem begins_full_iff (l w : List U8) :
    Begins l w l.length ↔ w.take l.length = l := by
  constructor
  · rintro ⟨_, hw, h⟩
    apply List.ext_getElem?
    intro j
    rw [List.getElem?_take]
    split
    · rename_i hj; exact (h j hj).symm
    · rename_i hj; exact (List.getElem?_eq_none (by omega)).symm
  · intro h
    have hw : l.length ≤ w.length := by
      have := congrArg List.length h
      simp only [List.length_take] at this
      omega
    refine ⟨le_refl _, hw, fun j hj => ?_⟩
    rw [← h, List.getElem?_take]
    simp [hj]

theorem word_names_spec (listed word : Slice U8) (valued : Bool) :
    rulescope.word_names listed word valued ⦃ r => r = namesB valued listed.val word.val ⦄ := by
  unfold rulescope.word_names
  dsimp only
  step with begins_spec as ⟨ b, hb ⟩
  have hb' : b = true ↔ word.val.take listed.val.length = listed.val := by
    rw [hb, ← begins_full_iff]
    simp [Slice.len]
  split
  · rename_i hbt
    have htake := hb'.mp hbt
    cases valued
    · simp only [Bool.false_eq_true, if_false, WP.spec_ok, namesB, htake, beq_self_eq_true,
        Bool.and_true]
      apply Bool.eq_iff_iff.mpr
      simp [Slice.len, UScalar.eq_equiv]
    · simp only [if_true]
      split
      · rename_i hlt
        have hlt' : listed.val.length < word.val.length := by simp [Slice.len] at hlt; scalar_tac
        step as ⟨ x, hx ⟩
        simp only [WP.spec_ok, namesB, htake, beq_self_eq_true, Bool.true_and, if_true,
          List.getElem?_eq_getElem hlt', hlt', decide_true]
        simp only [Slice.len] at hx
        rw [hx]
        by_cases h61 : word.val[listed.val.length] = 61#u8 <;> simp [h61]
      · rename_i hlt
        have hlt' : ¬ listed.val.length < word.val.length := by
          intro h; apply hlt; simp [Slice.len]; scalar_tac
        simp [WP.spec_ok, namesB, hlt']
  · rename_i hbf
    have : (word.val.take listed.val.length == listed.val) = false := by
      simp only [beq_eq_false_iff_ne, ne_eq]
      intro h; exact hbf (hb'.mpr h)
    cases valued <;> simp [WP.spec_ok, namesB, this]

/-- A listed word names a word exactly when the word is it. -/
theorem word_names_exact_iff (l w : List U8) : namesB false l w = true ↔ w = l := by
  unfold namesB
  simp only [Bool.false_eq_true, if_false, Bool.and_eq_true, beq_iff_eq]
  constructor
  · rintro ⟨hl, ht⟩
    rw [← ht]; exact (List.take_of_length_le (by omega)).symm
  · rintro rfl; simp

/-- A listed word names a word with a value when the word is it followed by
`=` and something. -/
theorem word_names_valued_iff (l w : List U8) :
    namesB true l w = true ↔ ∃ v, w = l ++ 61#u8 :: v := by
  unfold namesB
  simp only [if_true, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq]
  constructor
  · rintro ⟨⟨htake, hlt⟩, hat⟩
    have hsplit := (List.take_append_drop l.length w).symm
    rw [htake] at hsplit
    rw [hsplit] at hat
    simp only [List.getElem?_append_right (le_refl _), Nat.sub_self] at hat
    cases hd : w.drop l.length with
    | nil => rw [hd] at hat; simp at hat
    | cons a v =>
      rw [hd] at hat
      simp only [List.getElem?_cons_zero, Option.some.injEq] at hat
      subst hat
      exact ⟨v, by rw [hsplit, hd]⟩
  · rintro ⟨v, rfl⟩
    simp

theorem word_names_total (listed word : Slice U8) (valued : Bool) :
    rulescope.word_names listed word valued ⦃ _ => True ⦄ :=
  WP.spec_mono (word_names_spec listed word valued) (fun _ _ => trivial)

/-- Some listed word names `w`. -/
def namedBy (valued : Bool) (listed : List (alloc.vec.Vec U8)) (w : List U8) : Bool :=
  listed.any fun l => namesB valued l.val w

theorem listed_names_loop_spec (listed : Slice (alloc.vec.Vec U8)) (word : Slice U8) (valued : Bool) (i : Usize)
    (hi : i.val ≤ listed.val.length)
    (hno : ∀ j (hj : j < listed.val.length), j < i.val → namesB valued listed.val[j].val word.val = false) :
    rulescope.listed_names_loop listed word valued i ⦃ r => r = namedBy valued listed.val word.val ⦄ := by
  unfold rulescope.listed_names_loop
  apply loop.spec_decr_nat (fun i : Usize => listed.val.length - i.val)
    (fun i : Usize => i.val ≤ listed.val.length ∧
      ∀ j (hj : j < listed.val.length), j < i.val → namesB valued listed.val[j].val word.val = false)
  · intro i ⟨hi, hno⟩
    unfold rulescope.listed_names_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ v, hv ⟩
      step with word_names_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        simp only [WP.spec_ok]
        symm
        simp only [namedBy, List.any_eq_true]
        refine ⟨v, by rw [hv]; exact List.getElem_mem _, ?_⟩
        rw [← hbt, hb, vec_deref_val]
      · rename_i hbf
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hji
        by_cases hje : j = i.val
        · subst hje
          rw [← hv, ← vec_deref_val v, ← hb]
          simpa using hbf
        · exact hno j hj (by scalar_tac)
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      simp only [namedBy, List.any_eq_false]
      intro l hl
      obtain ⟨j, hj, he⟩ := List.getElem_of_mem hl
      subst he
      simpa using hno j hj (by scalar_tac)
  · exact ⟨hi, hno⟩

theorem listed_names_spec (listed : Slice (alloc.vec.Vec U8)) (word : Slice U8) (valued : Bool) :
    rulescope.listed_names listed word valued ⦃ r => r = namedBy valued listed.val word.val ⦄ := by
  unfold rulescope.listed_names
  exact listed_names_loop_spec listed word valued 0#usize (by simp) (fun j _ hj => by simp at hj)

theorem listed_names_total (listed : Slice (alloc.vec.Vec U8)) (word : Slice U8) (valued : Bool) :
    rulescope.listed_names listed word valued ⦃ _ => True ⦄ :=
  WP.spec_mono (listed_names_spec listed word valued) (fun _ _ => trivial)

/-- Some listed word names some word of `words`. -/
def anyListed (valued : Bool) (listed words : List (alloc.vec.Vec U8)) : Bool :=
  words.any fun w => namedBy valued listed w.val

theorem any_listed_loop_spec (listed words : Slice (alloc.vec.Vec U8)) (valued : Bool) (i : Usize)
    (hi : i.val ≤ words.val.length)
    (hno : ∀ j (hj : j < words.val.length), j < i.val → namedBy valued listed.val words.val[j].val = false) :
    rulescope.any_listed_loop listed words valued i ⦃ r => r = anyListed valued listed.val words.val ⦄ := by
  unfold rulescope.any_listed_loop
  apply loop.spec_decr_nat (fun i : Usize => words.val.length - i.val)
    (fun i : Usize => i.val ≤ words.val.length ∧
      ∀ j (hj : j < words.val.length), j < i.val → namedBy valued listed.val words.val[j].val = false)
  · intro i ⟨hi, hno⟩
    unfold rulescope.any_listed_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ v, hv ⟩
      step with listed_names_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        simp only [WP.spec_ok]
        symm
        simp only [anyListed, List.any_eq_true]
        refine ⟨v, by rw [hv]; exact List.getElem_mem _, ?_⟩
        rw [← hbt, hb, vec_deref_val]
      · rename_i hbf
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hji
        by_cases hje : j = i.val
        · subst hje
          rw [← hv, ← vec_deref_val v, ← hb]
          simpa using hbf
        · exact hno j hj (by scalar_tac)
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      simp only [anyListed, List.any_eq_false]
      intro w hw
      obtain ⟨j, hj, he⟩ := List.getElem_of_mem hw
      subst he
      simpa using hno j hj (by scalar_tac)
  · exact ⟨hi, hno⟩

/-- Every word of the command is looked at: some listed word names some
word of it. -/
theorem any_listed_spec (listed words : Slice (alloc.vec.Vec U8)) (valued : Bool) :
    rulescope.any_listed listed words valued ⦃ r => r = anyListed valued listed.val words.val ⦄ := by
  unfold rulescope.any_listed
  exact any_listed_loop_spec listed words valued 0#usize (by simp) (fun j _ hj => by simp at hj)

theorem any_listed_total (listed words : Slice (alloc.vec.Vec U8)) (valued : Bool) :
    rulescope.any_listed listed words valued ⦃ _ => True ⦄ :=
  WP.spec_mono (any_listed_spec listed words valued) (fun _ _ => trivial)

/-- The RFC's `among_spec`, exact: true exactly when some word is a listed
word. -/
theorem listed_word_spec (listed words : Slice (alloc.vec.Vec U8)) :
    rulescope.any_listed listed words false ⦃ r => r = true ↔ ∃ w ∈ words.val, ∃ l ∈ listed.val,
      w.val = l.val ⦄ := by
  apply WP.spec_mono (any_listed_spec listed words false)
  intro r hr
  subst hr
  simp only [anyListed, namedBy, List.any_eq_true, word_names_exact_iff]

/-- A valued word: true exactly when some word is a listed word followed by
`=` and a value. -/
theorem valued_word_spec (listed words : Slice (alloc.vec.Vec U8)) :
    rulescope.any_listed listed words true ⦃ r => r = true ↔ ∃ w ∈ words.val, ∃ l ∈ listed.val,
      ∃ v, w.val = l.val ++ 61#u8 :: v ⦄ := by
  apply WP.spec_mono (any_listed_spec listed words true)
  intro r hr
  subst hr
  simp only [anyListed, namedBy, List.any_eq_true, word_names_valued_iff]

/-- What a listed key says of a command's words: an exact word is met, a
valued word a doubt, else `search` over the read words. -/
def wordFactF (listed words : List (alloc.vec.Vec U8)) (allRead : Bool) : guard.Fact :=
  if anyListed false listed words then .Met
  else if anyListed true listed words then .Unknown
  else Account.searchF allRead false

theorem word_fact_spec (listed words : Slice (alloc.vec.Vec U8)) (allRead : Bool) :
    rulescope.word_fact listed words allRead ⦃ f =>
      f = wordFactF listed.val words.val allRead ⦄ := by
  unfold rulescope.word_fact
  step with any_listed_spec as ⟨ b, hb ⟩
  split
  · rename_i hbt
    simp only [WP.spec_ok, wordFactF, ← hb, hbt, if_true]
  · rename_i hbf
    have hbf' : b = false := by simpa using hbf
    step with any_listed_spec as ⟨ b1, hb1 ⟩
    split
    · rename_i h1
      simp only [WP.spec_ok, wordFactF, ← hb, ← hb1, hbf', h1, if_true, Bool.false_eq_true,
        if_false]
    · rename_i h1
      have h1' : b1 = false := by simpa using h1
      apply WP.spec_mono (Account.search_spec allRead false)
      intro f hf
      simp only [wordFactF, ← hb, ← hb1, hbf', h1', Bool.false_eq_true, if_false, hf]

theorem word_fact_total (listed words : Slice (alloc.vec.Vec U8)) (allRead : Bool) :
    rulescope.word_fact listed words allRead ⦃ _ => True ⦄ :=
  WP.spec_mono (word_fact_spec listed words allRead) (fun _ _ => trivial)

/-- A word that did not read never makes a listed key unmet. -/
theorem word_fact_unread_never_unmet (listed words : Slice (alloc.vec.Vec U8)) :
    rulescope.word_fact listed words false ⦃ f => f ≠ .Unmet ⦄ := by
  apply WP.spec_mono (word_fact_spec listed words false)
  intro f hf
  subst hf
  unfold wordFactF
  split <;> try simp
  split <;> simp [Account.searchF]

/-- A listed word written with a value is a doubt: no exact word, a valued
one, and the key is neither met nor unmet, however many words read. -/
theorem valued_word_is_doubt (listed words : Slice (alloc.vec.Vec U8)) (allRead : Bool)
    (hn : anyListed false listed.val words.val = false)
    (hv : anyListed true listed.val words.val = true) :
    rulescope.word_fact listed words allRead ⦃ f => f = .Unknown ⦄ := by
  apply WP.spec_mono (word_fact_spec listed words allRead)
  intro f hf
  simp [hf, wordFactF, hn, hv]

/-- An exact listed word is met, as it was before valued words were told
apart. -/
theorem exact_word_unchanged (listed words : Slice (alloc.vec.Vec U8)) (allRead : Bool)
    (h : anyListed false listed.val words.val = true) :
    rulescope.word_fact listed words allRead ⦃ f => f = .Met ⦄ := by
  apply WP.spec_mono (word_fact_spec listed words allRead)
  intro f hf
  simp [hf, wordFactF, h]

/-- What `command_has` says: an absent key is `Met`. -/
def includedF (has words : List (alloc.vec.Vec U8)) (allRead : Bool) : guard.Fact :=
  if has.isEmpty then .Met else wordFactF has words allRead

/-- What `command_lacks` says: an absent key is `Unmet`. -/
def excludedF (lacks words : List (alloc.vec.Vec U8)) (allRead : Bool) : guard.Fact :=
  if lacks.isEmpty then .Unmet else wordFactF lacks words allRead

/-- The rule judges the command as `guard::applies` says of the two
answers. -/
theorem in_word_scope_spec (has lacks words : Slice (alloc.vec.Vec U8)) (allRead : Bool) :
    rulescope.in_word_scope has lacks words allRead ⦃ b =>
      b = Guard.appliesB (includedF has.val words.val allRead)
        (excludedF lacks.val words.val allRead) ⦄ := by
  unfold rulescope.in_word_scope
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  have hi : (if e then ok guard.Fact.Met else rulescope.word_fact has words allRead) ⦃ f =>
      f = includedF has.val words.val allRead ⦄ := by
    split
    · rename_i het
      simp only [WP.spec_ok, includedF]
      have : has.val = [] := by
        have := he.mp het; simpa [Slice.len, List.length_eq_zero_iff] using this
      simp [this]
    · rename_i hef
      apply WP.spec_mono (word_fact_spec has words allRead)
      intro f hf
      have : has.val ≠ [] := by
        intro h0; apply hef; apply he.mpr; simp [Slice.len, h0]
      simp [includedF, this, hf]
  apply WP.spec_bind hi
  intro inc hinc
  step with core.slice.Slice.is_empty_spec as ⟨ e1, he1 ⟩
  have hx : (if e1 then ok guard.Fact.Unmet else rulescope.word_fact lacks words allRead) ⦃ f =>
      f = excludedF lacks.val words.val allRead ⦄ := by
    split
    · rename_i het
      simp only [WP.spec_ok, excludedF]
      have : lacks.val = [] := by
        have := he1.mp het; simpa [Slice.len, List.length_eq_zero_iff] using this
      simp [this]
    · rename_i hef
      apply WP.spec_mono (word_fact_spec lacks words allRead)
      intro f hf
      have : lacks.val ≠ [] := by
        intro h0; apply hef; apply he1.mpr; simp [Slice.len, h0]
      simp [excludedF, this, hf]
  apply WP.spec_bind hx
  intro exc hexc
  apply WP.spec_mono (Guard.applies_spec inc exc)
  intro b hb
  rw [hb, hinc, hexc]

theorem in_word_scope_total (has lacks words : Slice (alloc.vec.Vec U8)) (allRead : Bool) :
    rulescope.in_word_scope has lacks words allRead ⦃ _ => True ⦄ :=
  WP.spec_mono (in_word_scope_spec has lacks words allRead) (fun _ _ => trivial)

/-- A command whose words did not all read keeps the rule, unless a
`command_lacks` word is plainly there. -/
theorem wordFactF_unread (listed words : List (alloc.vec.Vec U8)) :
    wordFactF listed words false ≠ .Unmet := by
  unfold wordFactF
  split <;> try simp
  split <;> simp [Account.searchF]

theorem in_word_scope_doubt (has lacks words : Slice (alloc.vec.Vec U8))
    (hl : anyListed false lacks.val words.val = false) :
    rulescope.in_word_scope has lacks words false ⦃ b => b = true ⦄ := by
  apply WP.spec_mono (in_word_scope_spec has lacks words false)
  intro b hb
  rw [hb]
  have h1 : includedF has.val words.val false ≠ .Unmet := by
    unfold includedF; split
    · simp
    · exact wordFactF_unread _ _
  have h2 : excludedF lacks.val words.val false ≠ .Met := by
    unfold excludedF; split
    · simp
    · unfold wordFactF; simp [hl]; split <;> simp [Account.searchF]
  generalize includedF has.val words.val false = i at *
  generalize excludedF lacks.val words.val false = e at *
  cases i <;> cases e <;> simp_all [Guard.appliesB]

/-- A rule without word keys judges every command it names, as before. -/
theorem in_word_scope_no_keys (has lacks words : Slice (alloc.vec.Vec U8)) (allRead : Bool)
    (hh : has.val = []) (hl : lacks.val = []) :
    rulescope.in_word_scope has lacks words allRead ⦃ b => b = true ⦄ := by
  apply WP.spec_mono (in_word_scope_spec has lacks words allRead)
  intro b hb
  rw [hb]
  simp [includedF, excludedF, hh, hl, Guard.appliesB]

/-- A listed `command_lacks` word that is there leaves the rule out,
whatever did not read. -/
theorem in_word_scope_told_lacks (has lacks words : Slice (alloc.vec.Vec U8)) (allRead : Bool)
    (hl : anyListed false lacks.val words.val = true) :
    rulescope.in_word_scope has lacks words allRead ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (in_word_scope_spec has lacks words allRead)
  intro b hb
  rw [hb]
  have hne : lacks.val ≠ [] := by
    intro h0; simp [anyListed, namedBy, h0] at hl
  have : excludedF lacks.val words.val allRead = .Met := by
    simp [excludedF, wordFactF, hne, hl]
  rw [this]
  cases includedF has.val words.val allRead <;> rfl

/-! ## Tool-name patterns -/

/-- A pattern ends in `*`. -/
def EndsStar (p : List U8) : Prop := p[p.length - 1]? = some 42#u8

instance (p : List U8) : Decidable (EndsStar p) := by
  unfold EndsStar; infer_instance

/-- The table: a pattern that ends in `*` takes a tool that begins with the
rest of it; any other pattern takes only itself. -/
def patternTakes (p w : List U8) : Prop :=
  if EndsStar p then Begins p w (p.length - 1) else w = p

theorem begins_len_eq (p w : List U8) (h : w.length = p.length) :
    Begins p w p.length ↔ w = p := by
  rw [begins_full_iff, List.take_of_length_le (by omega)]

theorem pattern_takes_spec (pattern tool : Slice U8) :
    rulescope.pattern_takes pattern tool ⦃ b => b = true ↔ patternTakes pattern.val tool.val ⦄ := by
  unfold rulescope.pattern_takes
  dsimp only
  split
  · rename_i hn
    step as ⟨ k, hk ⟩
    step as ⟨ x, hx ⟩
    have hst : EndsStar pattern.val ↔ x = 42#u8 := by
      unfold EndsStar
      have hk' : k.val = pattern.val.length - 1 := by scalar_tac
      rw [← hk', List.getElem?_eq_getElem (by scalar_tac), ← hx]
      simp
    split
    · rename_i hx42
      apply WP.spec_mono (begins_spec pattern k tool)
      intro r hr
      rw [hr]
      unfold patternTakes
      rw [if_pos (hst.mpr hx42)]
      have hk' : k.val = pattern.val.length - 1 := by scalar_tac
      rw [hk']
    · rename_i hx42
      have hs : ¬ EndsStar pattern.val := fun h => hx42 (hst.mp h)
      split
      · rename_i heq
        apply WP.spec_mono (begins_spec pattern _ tool)
        intro r hr
        rw [hr]
        unfold patternTakes
        rw [if_neg hs]
        have hl : tool.val.length = pattern.val.length := by scalar_tac
        have : (Slice.len pattern).val = pattern.val.length := by scalar_tac
        rw [this]
        exact begins_len_eq _ _ hl
      · rename_i hne
        simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
        unfold patternTakes
        rw [if_neg hs]
        intro h
        apply hne
        have hl : tool.val.length = pattern.val.length := by rw [h]
        apply UScalar.eq_of_val_eq
        scalar_tac
  · rename_i hn
    have hs : ¬ EndsStar pattern.val := by
      unfold EndsStar
      have : pattern.val.length = 0 := by scalar_tac
      simp [this]
    split
    · rename_i heq
      apply WP.spec_mono (begins_spec pattern _ tool)
      intro r hr
      rw [hr]
      unfold patternTakes
      rw [if_neg hs]
      have hl : tool.val.length = pattern.val.length := by scalar_tac
      have : (Slice.len pattern).val = pattern.val.length := by scalar_tac
      rw [this]
      exact begins_len_eq _ _ hl
    · rename_i hne
      simp only [WP.spec_ok, Bool.false_eq_true, false_iff]
      unfold patternTakes
      rw [if_neg hs]
      intro h
      apply hne
      have hl : tool.val.length = pattern.val.length := by rw [h]
      apply UScalar.eq_of_val_eq
      scalar_tac

theorem pattern_takes_total (pattern tool : Slice U8) :
    rulescope.pattern_takes pattern tool ⦃ _ => True ⦄ :=
  WP.spec_mono (pattern_takes_spec pattern tool) (fun _ _ => trivial)

/-- A tool that does not end in `*` decides as `==` did: every list written
before patterns decides as it did. -/
theorem takes_exact (pattern tool : Slice U8) (hs : pattern.val.getLast? ≠ some 42#u8) :
    rulescope.pattern_takes pattern tool ⦃ b => b = true ↔ tool.val = pattern.val ⦄ := by
  apply WP.spec_mono (pattern_takes_spec pattern tool)
  intro b hb
  rw [hb]
  unfold patternTakes
  rw [if_neg]
  unfold EndsStar
  rwa [List.getLast?_eq_getElem?] at hs

/-- A tool an exact entry takes, the entry with a `*` appended takes. -/
theorem takes_only_adds (pattern star tool : Slice U8) (hstar : star.val = pattern.val ++ [42#u8])
    (hn : tool.val = pattern.val) :
    rulescope.pattern_takes star tool ⦃ b => b = true ⦄ := by
  apply WP.spec_mono (pattern_takes_spec star tool)
  intro b hb
  rw [hb]
  unfold patternTakes
  have hs : EndsStar star.val := by
    unfold EndsStar
    rw [hstar]
    simp
  rw [if_pos hs, hstar, hn]
  refine ⟨by simp, by simp, fun j hj => ?_⟩
  simp only [List.length_append, List.length_singleton, Nat.add_sub_cancel] at hj
  rw [List.getElem?_append_left hj]

/-- A `*` pattern takes a tool exactly when the tool begins with the rest:
`mcp__forge__*` takes `mcp__forge__post` and not `mcp__forgery`. -/
theorem star_takes_prefix (pattern tool : Slice U8) (hs : pattern.val.getLast? = some 42#u8) :
    rulescope.pattern_takes pattern tool ⦃ b => b = true ↔
      tool.val.take (pattern.val.length - 1) = pattern.val.dropLast ⦄ := by
  apply WP.spec_mono (pattern_takes_spec pattern tool)
  intro b hb
  rw [hb]
  unfold patternTakes
  have he : EndsStar pattern.val := by
    unfold EndsStar; rwa [List.getLast?_eq_getElem?] at hs
  rw [if_pos he, List.dropLast_eq_take]
  constructor
  · rintro ⟨_, hw, h⟩
    apply List.ext_getElem?
    intro j
    rw [List.getElem?_take, List.getElem?_take]
    split
    · rename_i hj; exact (h j hj).symm
    · rfl
  · intro h
    have hw : pattern.val.length - 1 ≤ tool.val.length := by
      have := congrArg List.length h
      simp only [List.length_take] at this
      omega
    refine ⟨by omega, hw, fun j hj => ?_⟩
    have := congrArg (·[j]?) h
    simp only [List.getElem?_take, hj, if_true] at this
    exact this.symm

end Writfold.Core.RuleScope
