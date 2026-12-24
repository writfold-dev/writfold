import Writfold.GateAbout
import Calculus.About

/-!
# What a gate run is about, linked (#1214)

`gate.subject.same` is `Calculus.sameAbout` and `gate.subject.bound` is
`Calculus.aboutBound`; `gate.subject.fresh` is `Calculus.aboutFresh`;
`gate.subject.withdrawn` is `Calculus.aboutWithdrawn`; `gate.subject.answer` is
`Calculus.everySubject`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- One translated subject as the calculus reads it. -/
def aboutStandingOf (s : gate.subject.Subject) : Calculus.AboutStanding :=
  { met := s.met, withdrawn := s.withdrawn }

/-- The translated answer as the calculus says it. -/
def aboutAnswerOf : gate.subject.Answer → Calculus.AboutAnswer
  | .Met => .met
  | .Unmet i => .unmet i.val
  | .NoneYet => .noneYet
  | .AllWithdrawn => .allWithdrawn

/-- A file as the calculus reads it: its name and digest. -/
def aboutFileOf (f : gate.subject.File) : List U8 × List U8 := (f.name.val, f.digest.val)

theorem gate_about_same_implements (r w : Slice U8) :
    gate.subject.same r w ⦃ b => b = Calculus.sameAbout r.val w.val ⦄ := by
  apply WP.spec_mono (Core.GateAbout.same_spec r w)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.same_about_iff]
  exact ⟨fun h => ⟨h.1, h.2.2⟩, fun h => ⟨h.1, h.2 ▸ h.1, h.2⟩⟩

theorem gate_about_bound_implements (sr ss d intact : Bool) (r w : Slice U8) :
    gate.subject.bound sr ss d r w intact ⦃ b =>
      b = Calculus.aboutBound sr ss d r.val w.val intact ⦄ := by
  apply WP.spec_mono (Core.GateAbout.about_bound_iff sr ss d intact r w)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.about_bound_iff]

theorem gate_about_fresh_implements (recorded offered : Slice gate.subject.File) :
    gate.subject.fresh recorded offered ⦃ b =>
      b = Calculus.aboutFresh (recorded.val.map aboutFileOf) (offered.val.map aboutFileOf) ⦄ := by
  apply WP.spec_mono (Core.GateAbout.fresh_spec recorded offered)
  intro b hb
  rw [Bool.eq_iff_iff, hb]
  simp [Calculus.aboutFresh, aboutFileOf, Core.GateAbout.Holds, List.all_eq_true,
    List.any_eq_true]
  refine forall_congr' (fun g => imp_congr_right (fun _ => ?_))
  constructor
  · rintro ⟨⟨x, hx, e⟩, hd, he⟩
    refine ⟨⟨x, hx, decide_eq_true e⟩, fun r hr => ?_, he⟩
    by_cases e' : r.name.val = g.name.val
    · exact Or.inr (decide_eq_true (hd r hr e'))
    · exact Or.inl (decide_eq_false e')
  · rintro ⟨⟨x, hx, e⟩, hd, he⟩
    exact ⟨⟨x, hx, of_decide_eq_true e⟩, fun r hr e' =>
      of_decide_eq_true ((hd r hr).resolve_left (fun n => of_decide_eq_false n e')), he⟩

theorem gate_about_withdrawn_implements (sr ss intact : Bool) (r w : Slice U8)
    (seen receipts : Slice (alloc.vec.Vec U8)) :
    gate.subject.withdrawn sr ss r w intact seen receipts ⦃ b =>
      b = Calculus.aboutWithdrawn (Calculus.aboutBound sr ss true r.val w.val intact)
        (seen.val.map (·.val)) (receipts.val.map (·.val)) ⦄ := by
  apply WP.spec_mono (Core.GateAbout.withdrawn_spec sr ss intact r w seen receipts)
  intro b hb
  rw [Bool.eq_iff_iff, hb]
  simp only [Calculus.aboutWithdrawn, Bool.and_eq_true, Calculus.about_bound_iff, ↓reduceIte,
    List.all_map, List.all_eq_true, Function.comp_def, decide_eq_true_eq, Bool.not_eq_true',
    List.isEmpty_eq_false_iff, List.mem_map, Core.GateAbout.Seen]

theorem gate_about_answer_implements (named : Option Usize) (ss : Slice gate.subject.Subject) :
    gate.subject.answer named ss ⦃ a =>
      aboutAnswerOf a
        = Calculus.everySubject (named.map (·.val)) (ss.val.map aboutStandingOf) ⦄ := by
  apply WP.spec_mono (Core.GateAbout.answer_spec named ss)
  intro a ha
  cases named with
  | some i =>
    simp only at ha
    rw [ha]
    cases h : ss.val[i.val]? with
    | none => simp [Calculus.everySubject, h, aboutAnswerOf]
    | some s =>
      cases hm : s.met <;>
        simp [Calculus.everySubject, h, hm, aboutStandingOf, aboutAnswerOf]
  | none =>
    simp only [Option.map_none] at ha ⊢
    rcases ha with ⟨k, rfl, hk, hu, hlater⟩ | ⟨hnone, hrest⟩
    · have hk' : (ss.val.map aboutStandingOf)[k.val]? = some (aboutStandingOf ss.val[k.val]) := by
        simp [hk]
      cases hn : Calculus.newestOwed (ss.val.map aboutStandingOf) with
      | none =>
        have := (Calculus.newestOwed_none _).mp hn _ (List.mem_of_getElem? hk') hu.1
        simp [aboutStandingOf, hu.2] at this
      | some m =>
        obtain ⟨t, ht, htw, htm, hn'⟩ := Calculus.newestOwed_some hn
        have hm : m < ss.val.length := by
          have := (List.getElem?_eq_some_iff.mp ht).1
          simpa using this
        have ht' : t = aboutStandingOf ss.val[m] := by
          simpa [hm] using ht.symm
        have e : m = k.val := by
          rcases Nat.lt_trichotomy m k.val with h | h | h
          · have := hn' k.val _ h hk' hu.1
            simp [aboutStandingOf, hu.2] at this
          · exact h
          · exact absurd ⟨by simpa [ht', aboutStandingOf] using htw,
              by simpa [ht', aboutStandingOf] using htm⟩ (hlater m hm h)
        simp [Calculus.everySubject, hn, e, aboutAnswerOf]
    · have hn : Calculus.newestOwed (ss.val.map aboutStandingOf) = none := by
        rw [Calculus.newestOwed_none]
        intro s hs hw
        obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hs
        cases hm : x.met
        · exact absurd ⟨hw, hm⟩ (hnone x hx)
        · exact hm
      rcases hrest with ⟨rfl, x, hx, hw⟩ | ⟨rfl, hnil⟩ | ⟨rfl, hne, hall⟩
      · have : (ss.val.map aboutStandingOf).any (fun s => !s.withdrawn) = true :=
          List.any_eq_true.mpr ⟨_, List.mem_map_of_mem hx, by simp [aboutStandingOf, hw]⟩
        simp [Calculus.everySubject, hn, this, aboutAnswerOf]
      · simp [Calculus.everySubject, hnil, Calculus.newestOwed, aboutAnswerOf]
      · have : (ss.val.map aboutStandingOf).any (fun s => !s.withdrawn) = false := by
          rw [List.any_eq_false]
          intro s hs
          obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hs
          simp [aboutStandingOf, hall x hx]
        have he : (ss.val.map aboutStandingOf).isEmpty = false := by
          simpa using hne
        simp [Calculus.everySubject, hn, this, he, aboutAnswerOf]

end Writfold.Core.Conform
