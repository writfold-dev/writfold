import Calculus.Author
import Extracted.WritfoldCore.Author
import Writfold.Author
import Writfold.Bytes

/-! # Conformance of `writfold_core::author` to `Calculus.Author` (#1717) -/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std Result
open writfold_core

/-- Abstraction from Rust `author::Witness` to `Calculus.Author.Witness`. -/
def authorWitnessOf : author.Witness → Calculus.Author.Witness
  | .Harness => .harness
  | .Answer => .answer
  | .Typed => .typed
  | .Marker => .marker
  | .None => .none

/-- Abstraction from Rust `author::Author` to `Calculus.Author.Author`. -/
def authorAuthorOf : author.Author → Calculus.Author.Author
  | .Model => .model
  | .Operator => .operator
  | .Unwitnessed => .unwitnessed

/-- Abstraction from Rust `author::Class` to `Calculus.Author.Class`. -/
def authorClassOf : author.Class → Calculus.Author.Class
  | .Meets => .meets
  | .SetsAside => .setsAside
  | .Reopens => .reopens
  | .Decides => .decides
  | .Settles => .settles

/-- Abstraction from Rust `author::Act` to `Calculus.Author.Act`. -/
def authorActOf : author.Act → Calculus.Author.Act
  | .Attest => .attest
  | .CoverSupported => .coverSupported
  | .CoverNoneFound => .coverNoneFound
  | .Posted => .posted
  | .Prepared => .prepared
  | .Accept => .accept
  | .Waive => .waive
  | .CoverNotApplicable => .coverNotApplicable
  | .Skip => .skip
  | .SetAside => .setAside
  | .Repin => .repin
  | .Adopt => .adopt
  | .Withdraw => .withdraw
  | .Void => .void
  | .Reopen => .reopen
  | .LifecycleBack => .lifecycleBack
  | .CoverUnsupported => .coverUnsupported
  | .Revise => .revise
  | .Report => .report
  | .LifecycleOn => .lifecycleOn
  | .DecideOther => .decideOther
  | .Propose => .propose
  | .DropOwn => .dropOwn
  | .Settle => .settle
  | .Close => .close
  | .AllowSecretShape => .allowSecretShape
  | .Publish => .publish
  | .AllowPush => .allowPush

/-- Abstraction from Rust `author::Takes` to `Calculus.Author.Takes`. -/
def authorTakesOf (t : author.Takes) : Calculus.Author.Takes :=
  ⟨t.model, t.operator, t.unwitnessed⟩

/-- Abstraction from Rust `author::Policy` to `Calculus.Author.Class → Takes`. -/
def authorPolicyOf (p : author.Policy) : Calculus.Author.Class → Calculus.Author.Takes
  | .meets => authorTakesOf p.meets
  | .setsAside => authorTakesOf p.sets_aside
  | .reopens => authorTakesOf p.reopens
  | .decides => authorTakesOf p.decides
  | .settles => authorTakesOf p.settles

/-- Abstraction from a Rust `KeptEntry` list to `Calculus.Author.Kept (List U8)`. -/
def authorKeptOf (l : List author.KeptEntry) : Calculus.Author.Kept (List U8) :=
  l.map (fun e => (e.id.val, e.digest.val))

/-- Abstraction from Rust `author::Accepted` to `Calculus.Author.Decision (List U8)`. -/
def authorDecisionOf (d : author.Accepted) : Calculus.Author.Decision (List U8) :=
  ⟨d.id.val, d.digest.val, d.accepted, authorWitnessOf d.witness⟩

theorem authorWitnessOf_onto (w : Calculus.Author.Witness) :
    ∃ r : author.Witness, authorWitnessOf r = w := by
  cases w with
  | harness => exact ⟨.Harness, rfl⟩
  | answer => exact ⟨.Answer, rfl⟩
  | typed => exact ⟨.Typed, rfl⟩
  | marker => exact ⟨.Marker, rfl⟩
  | none => exact ⟨.None, rfl⟩

theorem authorAuthorOf_onto (a : Calculus.Author.Author) :
    ∃ r : author.Author, authorAuthorOf r = a := by
  cases a with
  | model => exact ⟨.Model, rfl⟩
  | operator => exact ⟨.Operator, rfl⟩
  | unwitnessed => exact ⟨.Unwitnessed, rfl⟩

theorem authorClassOf_onto (c : Calculus.Author.Class) :
    ∃ r : author.Class, authorClassOf r = c := by
  cases c with
  | meets => exact ⟨.Meets, rfl⟩
  | setsAside => exact ⟨.SetsAside, rfl⟩
  | reopens => exact ⟨.Reopens, rfl⟩
  | decides => exact ⟨.Decides, rfl⟩
  | settles => exact ⟨.Settles, rfl⟩

theorem authorActOf_onto (a : Calculus.Author.Act) :
    ∃ r : author.Act, authorActOf r = a := by
  cases a with
  | attest => exact ⟨.Attest, rfl⟩
  | coverSupported => exact ⟨.CoverSupported, rfl⟩
  | coverNoneFound => exact ⟨.CoverNoneFound, rfl⟩
  | posted => exact ⟨.Posted, rfl⟩
  | prepared => exact ⟨.Prepared, rfl⟩
  | accept => exact ⟨.Accept, rfl⟩
  | waive => exact ⟨.Waive, rfl⟩
  | coverNotApplicable => exact ⟨.CoverNotApplicable, rfl⟩
  | skip => exact ⟨.Skip, rfl⟩
  | setAside => exact ⟨.SetAside, rfl⟩
  | repin => exact ⟨.Repin, rfl⟩
  | adopt => exact ⟨.Adopt, rfl⟩
  | withdraw => exact ⟨.Withdraw, rfl⟩
  | void => exact ⟨.Void, rfl⟩
  | reopen => exact ⟨.Reopen, rfl⟩
  | lifecycleBack => exact ⟨.LifecycleBack, rfl⟩
  | coverUnsupported => exact ⟨.CoverUnsupported, rfl⟩
  | revise => exact ⟨.Revise, rfl⟩
  | report => exact ⟨.Report, rfl⟩
  | lifecycleOn => exact ⟨.LifecycleOn, rfl⟩
  | decideOther => exact ⟨.DecideOther, rfl⟩
  | propose => exact ⟨.Propose, rfl⟩
  | dropOwn => exact ⟨.DropOwn, rfl⟩
  | settle => exact ⟨.Settle, rfl⟩
  | close => exact ⟨.Close, rfl⟩
  | allowSecretShape => exact ⟨.AllowSecretShape, rfl⟩
  | publish => exact ⟨.Publish, rfl⟩
  | allowPush => exact ⟨.AllowPush, rfl⟩

theorem author_implements (w : author.Witness) :
    author.author w ⦃ a => authorAuthorOf a = Calculus.Author.author (authorWitnessOf w) ⦄ := by
  cases w <;> simp [author.author, authorAuthorOf, authorWitnessOf, Calculus.Author.author, WP.spec_ok]

theorem author_class_implements (act : author.Act) :
    author.class act ⦃ c => c.map authorClassOf = Calculus.Author.classOf (authorActOf act) ⦄ := by
  cases act <;> simp [author.class, authorClassOf, authorActOf, Calculus.Author.classOf, WP.spec_ok]

theorem default_takes_implements (c : author.Class) :
    author.default_takes c ⦃ t => authorTakesOf t = Calculus.Author.defaultTakes (authorClassOf c) ⦄ := by
  cases c <;> simp [author.default_takes, authorTakesOf, authorClassOf, Calculus.Author.defaultTakes, WP.spec_ok]

theorem has_key_implements (act : author.Act) :
    author.has_key act ⦃ b => b = Calculus.Author.hasKey (authorActOf act) ⦄ := by
  cases act <;> simp [author.has_key, authorActOf, Calculus.Author.hasKey, WP.spec_ok]

theorem closed_implements (c : author.Class) (t : author.Takes) :
    author.closed c t ⦃ r => authorTakesOf r = Calculus.Author.closed (authorClassOf c) (authorTakesOf t) ⦄ := by
  cases c <;> simp [author.closed, authorTakesOf, authorClassOf, Calculus.Author.closed, WP.spec_ok]

theorem policy_for_implements (p : author.Policy) (c : author.Class) :
    author.policy_for p c ⦃ t => authorTakesOf t = authorPolicyOf p (authorClassOf c) ⦄ := by
  cases c <;> simp [author.policy_for, authorPolicyOf, authorClassOf, WP.spec_ok]

theorem in_force_implements (p : author.Policy) (act : author.Act) (c : author.Class) :
    author.in_force p act c ⦃ t =>
      authorTakesOf t = Calculus.Author.inForce (authorPolicyOf p) (authorActOf act) (authorClassOf c) ⦄ := by
  unfold author.in_force
  step with has_key_implements act as ⟨ hk, hhk ⟩
  subst hhk
  cases h : Calculus.Author.hasKey (authorActOf act)
  · simp only [Bool.false_eq_true, ↓reduceIte]
    step with default_takes_implements c as ⟨ raw, hraw ⟩
    step with closed_implements c raw as ⟨ r, hr ⟩
    simpa [Calculus.Author.inForce, h, hraw] using hr
  · simp only [↓reduceIte]
    step with policy_for_implements p c as ⟨ raw, hraw ⟩
    step with closed_implements c raw as ⟨ r, hr ⟩
    simpa [Calculus.Author.inForce, h, hraw] using hr

theorem author_takes_implements (a : author.Author) (t : author.Takes) :
    author.takes a t ⦃ b => b = Calculus.Author.takes (authorAuthorOf a) (authorTakesOf t) ⦄ := by
  cases a <;> simp [author.takes, authorAuthorOf, authorTakesOf, Calculus.Author.takes, WP.spec_ok]

theorem counts_implements (p : author.Policy) (act : author.Act) (w : author.Witness) :
    author.counts p act w ⦃ b =>
      b = Calculus.Author.counts (authorPolicyOf p) (authorActOf act) (authorWitnessOf w) ⦄ := by
  unfold author.counts
  step with author_class_implements act as ⟨ oc, hoc ⟩
  cases oc with
  | none =>
    simp only [Option.map_none] at hoc
    change ok true ⦃ _ ⦄
    rw [WP.spec_ok]
    simp [Calculus.Author.counts, ← hoc]
  | some c =>
    simp only [Option.map_some] at hoc
    step with in_force_implements p act c as ⟨ t, ht ⟩
    step with author_implements w as ⟨ a, ha ⟩
    step with author_takes_implements a t as ⟨ b, hb ⟩
    simpa [Calculus.Author.counts, ← hoc, ha, ht] using hb

theorem is_kept_loop_spec (kept : Slice author.KeptEntry) (d : author.Accepted) (i : Usize)
    (hi : i.val ≤ kept.val.length) :
    author.is_kept_loop kept d i ⦃ b =>
      b = Calculus.Author.isKept ((authorKeptOf kept.val).drop i.val) (authorDecisionOf d) ⦄ := by
  unfold author.is_kept_loop
  apply loop.spec_decr_nat
    (fun k : Usize => kept.val.length - k.val)
    (fun k : Usize => k.val ≤ kept.val.length ∧
      Calculus.Author.isKept ((authorKeptOf kept.val).drop k.val) (authorDecisionOf d) =
      Calculus.Author.isKept ((authorKeptOf kept.val).drop i.val) (authorDecisionOf d))
  · intro k ⟨hk, heq⟩
    unfold author.is_kept_loop.body
    dsimp only at hk heq ⊢
    split
    · rename_i hlt
      have hkl : k.val < kept.val.length := by scalar_tac
      have hdrop : (authorKeptOf kept.val).drop k.val =
          (kept.val[k.val].id.val, kept.val[k.val].digest.val) ::
            (authorKeptOf kept.val).drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons (by simp [authorKeptOf, hkl])]
        simp [authorKeptOf]
      step as ⟨ ke, hke ⟩
      step with Writfold.Core.same_spec as ⟨ bid, hbid ⟩
      split
      · rename_i hsame
        have hid : ke.id.val = d.id.val := by
          have := hbid.mp hsame
          simpa [alloc.vec.Vec.deref] using this
        have hid' : kept.val[k.val].id.val = d.id.val := by rw [← hke]; exact hid
        step with Writfold.Core.same_spec as ⟨ bdig, hbdig ⟩
        rw [← heq, hdrop]
        unfold Calculus.Author.isKept authorDecisionOf
        simp only [List.lookup, hid', beq_self_eq_true]
        cases hbd : bdig
        · have hne : ke.digest.val ≠ d.digest.val := by
            intro h
            have ht : bdig = true := hbdig.mpr (by simpa [alloc.vec.Vec.deref] using h)
            rw [hbd] at ht; cases ht
          have hne' : kept.val[k.val].digest.val ≠ d.digest.val := by rw [← hke]; exact hne
          simp [hne']
        · have hdg : ke.digest.val = d.digest.val := by
            have := hbdig.mp hbd
            simpa [alloc.vec.Vec.deref] using this
          have hdg' : kept.val[k.val].digest.val = d.digest.val := by rw [← hke]; exact hdg
          simp [hdg']
      · rename_i hdiff
        have hne : ke.id.val ≠ d.id.val := by
          intro h; exact hdiff (hbid.mpr (by simpa [alloc.vec.Vec.deref] using h))
        have hne' : d.id.val ≠ kept.val[k.val].id.val := by rw [← hke]; exact Ne.symm hne
        step as ⟨ k1, hk1 ⟩
        have hk1v : k1.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        rw [← heq, hdrop, hk1v]
        unfold Calculus.Author.isKept authorDecisionOf
        simp [List.lookup, beq_false_of_ne hne']
    · rename_i hge
      have hlen : k.val = kept.val.length := by scalar_tac
      change ok (ControlFlow.done false) ⦃ _ ⦄
      rw [WP.spec_ok]
      rw [← heq]
      have hnil : (authorKeptOf kept.val).drop k.val = [] := by
        simp [authorKeptOf, hlen]
      simp [hnil, Calculus.Author.isKept]
  · exact ⟨hi, rfl⟩

theorem is_kept_implements (kept : Slice author.KeptEntry) (d : author.Accepted) :
    author.is_kept kept d ⦃ b =>
      b = Calculus.Author.isKept (authorKeptOf kept.val) (authorDecisionOf d) ⦄ := by
  simpa [author.is_kept] using is_kept_loop_spec kept d 0#usize (Nat.zero_le _)

theorem accepts_implements (p : author.Policy) (kept : Slice author.KeptEntry)
    (d : author.Accepted) :
    author.accepts p kept d ⦃ b =>
      b = Calculus.Author.accepts (authorPolicyOf p) (authorKeptOf kept.val) (authorDecisionOf d) ⦄ := by
  unfold author.accepts
  cases hacc : d.accepted
  · simp only [Bool.false_eq_true, ↓reduceIte]
    rw [WP.spec_ok]
    simp [Calculus.Author.accepts, authorDecisionOf, hacc]
  · simp only [↓reduceIte]
    step with counts_implements p author.Act.Accept d.witness as ⟨ bc, hbc ⟩
    cases bc
    · simp only [Bool.false_eq_true, ↓reduceIte]
      step with is_kept_implements kept d as ⟨ bk, hbk ⟩
      have hcnt : Calculus.Author.counts (authorPolicyOf p) .accept (authorWitnessOf d.witness) = false := by
        simpa [authorActOf] using hbc.symm
      simpa [Calculus.Author.accepts, authorDecisionOf, hacc, hcnt] using hbk
    · simp only [↓reduceIte]
      rw [WP.spec_ok]
      have hcnt : Calculus.Author.counts (authorPolicyOf p) .accept (authorWitnessOf d.witness) = true := by
        simpa [authorActOf] using hbc.symm
      simp [Calculus.Author.accepts, authorDecisionOf, hacc, hcnt]

end Writfold.Core.Conform
