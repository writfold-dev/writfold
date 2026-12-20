import Writfold.RuleScope
import Writfold.Conform.Words
import Writfold.Conform.Search
import Calculus.RuleScope

/-!
# A rule's scope, linked (#397)

`rulescope.any_listed` is `Calculus.listedIn`, `rulescope.word_fact` is
`Calculus.hasWord`, and `rulescope.in_word_scope` is
`Calculus.Site.appliesWords` over `Calculus.wordsIncluded` and
`Calculus.wordsExcluded`, each over the command's words as the calculus
takes them (`readWords`: every read word, then one `none` when some word
did not read) and the kernel's `namesB` as the relation by which a listed
word names a word. Each is derived from the kernel's spec theorem
(`WP.spec_mono`), so the kernel mutants calibrate unchanged.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.RuleScope (namesB namedBy anyListed includedF excludedF wordFactF)

namespace Writfold.Core.Conform

/-- A command's words as the calculus takes them: each read word, then
one `none` when some word did not read. -/
def readWords (ws : List (alloc.vec.Vec U8)) (allRead : Bool) : List (Option (List U8)) :=
  ws.map (fun w => some w.val) ++ (if allRead then [] else [none])

/-- The listed words' bytes. -/
def listedBytes (ls : List (alloc.vec.Vec U8)) : List (List U8) := ls.map (·.val)

theorem readWords_allRead (ws : List (alloc.vec.Vec U8)) (allRead : Bool) :
    Calculus.allRead (readWords ws allRead) = allRead := by
  cases allRead <;> simp [Calculus.allRead, readWords, List.all_map]

theorem readWords_listedIn (v : Bool) (ls ws : List (alloc.vec.Vec U8)) (allRead : Bool) :
    Calculus.listedIn (namesB v) (listedBytes ls) (readWords ws allRead) = anyListed v ls ws := by
  cases allRead <;>
    simp [Calculus.listedIn, readWords, listedBytes, anyListed, namedBy, List.any_map,
      Function.comp_def]

/-- The witness: some listed word names some read word. -/
theorem any_listed_implements (listed words : Slice (alloc.vec.Vec U8)) (v allRead : Bool) :
    rulescope.any_listed listed words v ⦃ b =>
      b = Calculus.listedIn (namesB v) (listedBytes listed.val) (readWords words.val allRead) ⦄ := by
  apply WP.spec_mono (RuleScope.any_listed_spec listed words v)
  intro b hb
  rw [hb, readWords_listedIn]

theorem wordFactF_tri (listed ws : List (alloc.vec.Vec U8)) (allRead : Bool) :
    factTri (wordFactF listed ws allRead) =
      Calculus.valuedWord (namesB false) (namesB true) (listedBytes listed) (readWords ws allRead) := by
  unfold wordFactF Calculus.valuedWord
  rw [readWords_listedIn, readWords_listedIn]
  split
  · simp [factTri]
  · split
    · simp [factTri]
    · rename_i hf hf'
      rw [searchF_tri, Calculus.hasWord, readWords_allRead, readWords_listedIn]
      simp only [Bool.not_eq_true] at hf
      simp [hf]

/-- `word_fact` is `Calculus.valuedWord` over the command's words: an exact
word is met, a valued one a doubt, else `Calculus.hasWord`. -/
theorem word_fact_implements (listed words : Slice (alloc.vec.Vec U8)) (allRead : Bool) :
    rulescope.word_fact listed words allRead ⦃ f =>
      factTri f = Calculus.valuedWord (namesB false) (namesB true) (listedBytes listed.val)
        (readWords words.val allRead) ⦄ := by
  apply WP.spec_mono (RuleScope.word_fact_spec listed words allRead)
  intro f hf
  rw [hf, wordFactF_tri]

/-- With no valued word `word_fact` is `Calculus.hasWord`, as it was. -/
theorem word_fact_exact_implements (listed words : Slice (alloc.vec.Vec U8)) (allRead : Bool)
    (h : anyListed true listed.val words.val = false) :
    rulescope.word_fact listed words allRead ⦃ f =>
      factTri f = Calculus.hasWord (namesB false) (listedBytes listed.val)
        (readWords words.val allRead) ⦄ := by
  apply WP.spec_mono (word_fact_implements listed words allRead)
  intro f hf
  rw [hf]
  apply Calculus.no_valued_word_unchanged
  rw [readWords_listedIn]
  exact h

theorem includedF_tri (has ws : List (alloc.vec.Vec U8)) (allRead : Bool) :
    factTri (includedF has ws allRead) =
      Calculus.wordsIncluded (namesB false) (namesB true) (listedBytes has) (readWords ws allRead) := by
  unfold includedF Calculus.wordsIncluded
  have he : (listedBytes has).isEmpty = has.isEmpty := by simp [listedBytes]
  rw [he]
  split
  · rfl
  · exact wordFactF_tri _ _ _

theorem excludedF_tri (lacks ws : List (alloc.vec.Vec U8)) (allRead : Bool) :
    factTri (excludedF lacks ws allRead) =
      Calculus.wordsExcluded (namesB false) (namesB true) (listedBytes lacks) (readWords ws allRead) := by
  unfold excludedF Calculus.wordsExcluded
  have he : (listedBytes lacks).isEmpty = lacks.isEmpty := by simp [listedBytes]
  rw [he]
  split
  · rfl
  · exact wordFactF_tri _ _ _

theorem appliesB_tri (i e : guard.Fact) :
    Guard.appliesB i e = Calculus.Site.appliesWords (factTri i) (factTri e) := by
  cases i <;> cases e <;> rfl

/-- `in_word_scope` is `Calculus.Site.appliesWords` over what the two keys
say of the command's words, through the linked `guard::applies`. -/
theorem in_word_scope_implements (has lacks words : Slice (alloc.vec.Vec U8)) (allRead : Bool) :
    rulescope.in_word_scope has lacks words allRead ⦃ b =>
      b = Calculus.Site.appliesWords
        (Calculus.wordsIncluded (namesB false) (namesB true) (listedBytes has.val)
          (readWords words.val allRead))
        (Calculus.wordsExcluded (namesB false) (namesB true) (listedBytes lacks.val)
          (readWords words.val allRead)) ⦄ := by
  apply WP.spec_mono (RuleScope.in_word_scope_spec has lacks words allRead)
  intro b hb
  rw [hb, appliesB_tri, includedF_tri, excludedF_tri]

/-- The RFC's `words_applies`: a command whose words did not all read keeps
a rule unless a `command_lacks` word is plainly there, in one step from the
law (`Calculus.word_doubt_keeps_rule`). -/
theorem words_applies (has lacks words : Slice (alloc.vec.Vec U8))
    (hl : Calculus.wordsExcluded (namesB false) (namesB true) (listedBytes lacks.val)
      (readWords words.val false) ≠ .yes) :
    rulescope.in_word_scope has lacks words false ⦃ b => b = true ⦄ := by
  apply WP.spec_mono (in_word_scope_implements has lacks words false)
  intro b hb
  rw [hb]
  apply Calculus.word_doubt_keeps_rule _ _ _ hl
  apply Calculus.unread_never_excludes_has
  simp [readWords]

end Writfold.Core.Conform
