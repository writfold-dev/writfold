import Writfold.Conform.Words
import Writfold.Vocab
import Calculus.Where
import Writfold.Conform.WordsVocab

/-!
# The words the readers share: `vocab.live`, `vocab.link_end`, `vocab.present`, `vocab.fit_is` linked (#340, #343)

`live_implements`: the kernel is `Calculus.Instance.live` once the caller has
said whether the status is a closed word and whether it is a final state, so
the count and `out:`/`in:` read one liveness. `present_implements`: the kernel
is `Calculus.Instance.Held.present`, read by a `required` place and by
`has:`. `fit_is_implements`: `fit:W` is `Calculus.Instance.fitIs`.
`link_end_implements`: the kernel is `Calculus.Instance.KB.endOf`, which asset
a link's `from` names, read by the count and by `out:`/`in:`. Each is
derived from the kernel's spec theorem.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- How a record holds a value, as a word of the calculus. -/
def heldOf : vocab.Held → Calculus.Instance.Held
  | .Absent => .absent
  | .Null => .null
  | .Blank => .blank
  | .Text => .text
  | .Number => .number
  | .Bool => .bool
  | .List t => .list t
  | .Object => .object

theorem heldOf_onto (h : Calculus.Instance.Held) : ∃ x, heldOf x = h := by
  cases h
  · exact ⟨.Absent, rfl⟩
  · exact ⟨.Null, rfl⟩
  · exact ⟨.Blank, rfl⟩
  · exact ⟨.Text, rfl⟩
  · exact ⟨.Number, rfl⟩
  · exact ⟨.Bool, rfl⟩
  · rename_i t; exact ⟨.List t, rfl⟩
  · exact ⟨.Object, rfl⟩

theorem live_implements (c t l : Bool) (finals : List String) (s : String)
    (hc : c = decide (s ∈ Calculus.Instance.closedWords)) (hl : l = decide (s ∈ finals)) :
    vocab.live c t l ⦃ r => factTri r = Calculus.Instance.live finals t s ⦄ := by
  apply WP.spec_mono (Core.Vocab.live_spec c t l)
  intro r hr; subst hr hc hl
  unfold Core.Vocab.liveOf Calculus.Instance.live
  by_cases h1 : s ∈ Calculus.Instance.closedWords <;> by_cases h2 : s ∈ finals <;>
    cases t <;> simp [h1, h2, factTri]

theorem present_implements (h : vocab.Held) (t : Bool) :
    vocab.present h t ⦃ r => r = Calculus.Instance.Held.present (heldOf h) t ⦄ := by
  apply WP.spec_mono (Core.Vocab.present_spec h t)
  intro r hr; subst hr
  cases h <;> rfl

theorem presence_implements (h : vocab.Held) (t w : Bool) :
    vocab.presence h t w ⦃ r => factTri r = Calculus.Instance.Held.presence (heldOf h) t w ⦄ := by
  apply WP.spec_mono (Core.Vocab.presence_spec h t w)
  intro r hr; subst hr
  cases h with
  | List b =>
    cases b <;> cases t <;> cases w <;>
      simp [Core.Vocab.presenceOf, Core.Vocab.presentOf, heldOf, Calculus.Instance.Held.presence,
        Calculus.Instance.Held.present, Calculus.search, factTri]
  | _ =>
    cases t <;> cases w <;>
      simp [Core.Vocab.presenceOf, Core.Vocab.presentOf, heldOf, Calculus.Instance.Held.presence,
        Calculus.Instance.Held.present, Calculus.search, factTri]

theorem count_fit_implements (takes count : guard.Fact) :
    vocab.count_fit takes count ⦃ r =>
      fitOf r = Calculus.Instance.countFit (factTri takes) (factTri count) ⦄ := by
  apply WP.spec_mono (Core.Vocab.count_fit_spec takes count)
  intro r hr; subst hr
  cases takes <;> cases count <;>
    simp [Core.Vocab.countFitOf, Core.Vocab.placedOf, fitOf, factTri,
      Calculus.Instance.countFit, Calculus.placed]

/-- `link_end` is `Calculus.Instance.KB.endOf` once the caller has said
whether an asset has the text as its ID (`id`) and counted the distinct
assets it is another name of (`named`: none, one, or more), so the count
and `out:`/`in:` resolve a link's `from` alike (#343). -/
theorem link_end_implements (kb : Calculus.Instance.KB) (text : String) (id : Bool)
    (named : Usize) (hid : id = kb.assets.any (fun a => a.id = text))
    (h0 : named.val = 0 ↔ ∀ n ∈ kb.names, n.1 ≠ text)
    (h1 : named.val = 1 ↔ ∃ x, (text, x) ∈ kb.names ∧ ∀ n ∈ kb.names, n.1 = text → n.2 = x) :
    vocab.link_end id named ⦃ e =>
      (e = .Id → Calculus.Instance.KB.endOf kb text = .one text) ∧
      (e = .Name → ∃ x, Calculus.Instance.KB.endOf kb text = .one x) ∧
      (e = .Ambiguous ↔ Calculus.Instance.KB.endOf kb text = .ambiguous) ∧
      (e = .Missing ↔ Calculus.Instance.KB.endOf kb text = .none) ⦄ := by
  apply WP.spec_mono (Core.Vocab.link_end_spec id named)
  intro e he; subst he
  unfold Core.Vocab.linkEndOf
  cases id with
  | true =>
    obtain ⟨a, ha, hat⟩ : ∃ a ∈ kb.assets, a.id = text := by simpa using hid.symm
    have hend := Calculus.Instance.endOf_id kb a ha
    rw [hat] at hend
    simp [hend]
  | false =>
    have hno : ∀ a ∈ kb.assets, a.id ≠ text := by
      intro a ha h
      have := hid.symm
      simp only [List.any_eq_false, decide_eq_true_eq] at this
      exact this a ha h
    by_cases hz : named.val = 0
    · have hnil : kb.byName text = [] := by
        simp only [Calculus.Instance.KB.byName, List.map_eq_nil_iff, List.filter_eq_nil_iff,
          decide_eq_true_eq]
        exact h0.mp hz
      have hend : kb.endOf text = .none := by
        rw [Calculus.Instance.endOf_no_id kb text hno, hnil]; rfl
      simp [hz, hend]
    · by_cases ho : named.val = 1
      · obtain ⟨x, hx, hu⟩ := h1.mp ho
        have hend := Calculus.Instance.endOf_name kb text x hno hx hu
        simp [ho, hend]
      · have hgt : named.val > 1 := by omega
        obtain ⟨n, hn, hnt⟩ : ∃ n ∈ kb.names, n.1 = text :=
          Classical.byContradiction fun hc => hz (h0.mpr fun n hn ht => hc ⟨n, hn, ht⟩)
        have hn' : (text, n.2) ∈ kb.names := by rw [← hnt]; exact hn
        obtain ⟨m, hm, hmt, hmx⟩ : ∃ m ∈ kb.names, m.1 = text ∧ m.2 ≠ n.2 :=
          Classical.byContradiction fun hc => ho (h1.mpr ⟨n.2, hn', fun k hk ht =>
            Classical.byContradiction fun hk2 => hc ⟨k, hk, ht, hk2⟩⟩)
        have hm' : (text, m.2) ∈ kb.names := by rw [← hmt]; exact hm
        have hend := Calculus.Instance.endOf_two_names kb text n.2 m.2 hno hn' hm' (Ne.symm hmx)
        simp [hz, ho, hgt, hend]

theorem link_end_told_implements (kb : Calculus.Instance.KB) (claimed : String → Bool)
    (text : String) (c w id : Bool) (named : Usize)
    (hc : c = claimed text) (hw : w = kb.whole)
    (hid : id = kb.assets.any (fun a => a.id = text))
    (h0 : named.val = 0 ↔ ∀ n ∈ kb.names, n.1 ≠ text)
    (h1 : named.val = 1 ↔ ∃ x, (text, x) ∈ kb.names ∧ ∀ n ∈ kb.names, n.1 = text → n.2 = x) :
    vocab.link_end_told c w id named ⦃ e =>
      (e = .Id → Calculus.Instance.KB.endTold kb claimed text = .one text) ∧
      (e = .Name → ∃ x, Calculus.Instance.KB.endTold kb claimed text = .one x) ∧
      (e = .Ambiguous ↔ Calculus.Instance.KB.endTold kb claimed text = .ambiguous) ∧
      (e = .Missing ↔ Calculus.Instance.KB.endTold kb claimed text = .none) ⦄ := by
  apply WP.spec_mono (Core.Vocab.link_end_told_spec c w id named)
  intro e he; subst he
  unfold Core.Vocab.linkEndToldOf
  cases hc' : c with
  | true =>
    have hct : claimed text = true := by rw [← hc, hc']
    simp [Calculus.Instance.endTold_claimed_ambiguous kb claimed text hct]
  | false =>
    have hct : claimed text = false := by rw [← hc, hc']
    simp only [Bool.false_eq_true, ↓reduceIte]
    cases hid' : id with
    | true =>
      obtain ⟨a, ha, hat⟩ : ∃ a ∈ kb.assets, a.id = text := by
        simpa [hid'] using hid.symm
      have hend := Calculus.Instance.endTold_id_decides kb claimed a ha (by rw [hat]; exact hct)
      rw [hat] at hend
      simp [hend]
    | false =>
      have hno : ∀ a ∈ kb.assets, a.id ≠ text := by
        intro a ha h
        have := hid.symm
        rw [hid'] at this
        simp only [List.any_eq_false, decide_eq_true_eq] at this
        exact this a ha h
      simp only [Bool.false_eq_true, ↓reduceIte]
      cases hw' : w with
      | false =>
        have hwf : kb.whole = false := by rw [← hw, hw']
        simp [Calculus.Instance.endTold_partial_ambiguous kb claimed text hwf hno]
      | true =>
        have hwt : kb.whole = true := by rw [← hw, hw']
        have heq := Calculus.Instance.endTold_whole_eq_endOf kb claimed text hct hwt
        rw [heq]
        unfold Core.Vocab.linkEndOf
        by_cases hz : named.val = 0
        · have hnil : kb.byName text = [] := by
            simp only [Calculus.Instance.KB.byName, List.map_eq_nil_iff, List.filter_eq_nil_iff,
              decide_eq_true_eq]
            exact h0.mp hz
          have hend : kb.endOf text = .none := by
            rw [Calculus.Instance.endOf_no_id kb text hno, hnil]; rfl
          simp [hz, hend]
        · by_cases ho : named.val = 1
          · obtain ⟨x, hx, hu⟩ := h1.mp ho
            have hend := Calculus.Instance.endOf_name kb text x hno hx hu
            simp [ho, hend]
          · have hgt : named.val > 1 := by omega
            obtain ⟨n, hn, hnt⟩ : ∃ n ∈ kb.names, n.1 = text :=
              Classical.byContradiction fun hc => hz (h0.mpr fun n hn ht => hc ⟨n, hn, ht⟩)
            have hn' : (text, n.2) ∈ kb.names := by rw [← hnt]; exact hn
            obtain ⟨m, hm, hmt, hmx⟩ : ∃ m ∈ kb.names, m.1 = text ∧ m.2 ≠ n.2 :=
              Classical.byContradiction fun hc => ho (h1.mpr ⟨n.2, hn', fun k hk ht =>
                Classical.byContradiction fun hk2 => hc ⟨k, hk, ht, hk2⟩⟩)
            have hm' : (text, m.2) ∈ kb.names := by rw [← hmt]; exact hm
            have hend := Calculus.Instance.endOf_two_names kb text n.2 m.2 hno hn' hm' (Ne.symm hmx)
            simp [hz, ho, hgt, hend]

theorem fit_is_implements (f w : vocab.Fit) :
    vocab.fit_is f w ⦃ r => factTri r = Calculus.Instance.fitIs (fitOf f) (fitOf w) ⦄ := by
  apply WP.spec_mono (Core.Vocab.fit_is_spec f w)
  intro r hr; subst hr
  cases f <;> cases w <;> rfl

end Writfold.Core.Conform
