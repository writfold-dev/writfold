import Calculus.Authority
import Extracted.WritfoldCore.Native.Authority
import Extracted.WritfoldCore.Native.Authority.Again
import Extracted.WritfoldCore.Native.Authority.Answer
import Extracted.WritfoldCore.Native.Authority.Binds
import Extracted.WritfoldCore.Native.Authority.Child
import Extracted.WritfoldCore.Native.Authority.Decide
import Extracted.WritfoldCore.Native.Authority.Free
import Writfold.Conform.Approval
import Writfold.Conform.Grants

/-!
# One authority (#1291)

`native::authority` implements `Calculus.Authority` for every act, place,
statement list and effect. Naming a target's words by numbers, classifying
an effect and reading the files are the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def actOfKernel : native.authority.Act → Calculus.Authority.Act
  | .Read => .read
  | .Write => .write
  | .Run => .run
  | .Reach => .reach
  | .Fetch => .fetch
  | .Send => .send
  | .Commit => .commit
  | .Push => .push
  | .Publish => .publish
  | .Deliver => .deliver
  | .Report => .report
  | .Kb => .kb
  | .Gate => .gate
  | .Plan => .plan
  | .Skill => .skill
  | .Spawn => .spawn
  | .Mail => .mail
  | .Ask => .ask

def authorityPlaceOf : native.authority.At → Calculus.Authority.At
  | .Tree => .tree
  | .Reserved => .reserved
  | .Beyond => .beyond
  | .Guarded => .guarded

def farOf : native.authority.Far → Calculus.Authority.Far
  | .Within => .within
  | .Change => .change
  | .Commit => .commit
  | .Beyond => .beyond
  | .Guarded => .guarded
  | .Reserved => .reserved

def nameOf : native.authority.Name → Calculus.Authority.Name
  | .Any => .any
  | .Under w => .under (w.val.map (·.val))
  | .But l => .but (l.val.map fun w => w.val.map (·.val))

def authorityScopeOf (s : native.authority.Scope) : Calculus.Authority.Scope :=
  ⟨s.act.map actOfKernel, farOf s.lo, farOf s.hi, nameOf s.name, s.call.map (·.val)⟩

def saidWordOf : native.authority.Word → Calculus.Authority.Word
  | .No => .no
  | .Ask => .ask
  | .Hold => .hold

def byOf : native.authority.By → Calculus.Authority.By
  | .Rule i => .rule i.val
  | .OwnFile => .ownFile
  | .Project => .project
  | .Parent => .parent
  | .Reserved => .reserved
  | .Mode m => .mode (approvalModeOf m)
  | .Answer r => .answer r.val
  | .NoOperator => .noOperator
  | .Nobody => .nobody

def saidOf (s : native.authority.Said) : Calculus.Authority.Said :=
  ⟨saidWordOf s.word, byOf s.by, authorityScopeOf s.scope⟩

def effectOfKernel (e : native.authority.Effect) : Calculus.Authority.Effect :=
  ⟨actOfKernel e.act, authorityPlaceOf e.«at», e.«name».val.map (·.val), e.call.val⟩

def decidedOf (d : native.authority.decide.Decided) : Calculus.Authority.Decided :=
  ⟨decisionOf d.word, byOf d.by⟩

def authorityNamedOf (n : native.authority.decide.Named) : Calculus.Authority.Named :=
  ⟨n.would, n.at.val, byOf n.by⟩

def permittedOf (p : native.authority.decide.Permitted) : Calculus.Authority.Permitted :=
  ⟨decisionOf p.word, p.held.val.map authorityNamedOf, p.asks.val.map (·.val), p.refused.map authorityNamedOf,
    p.dropped.val.map authorityNamedOf⟩

@[step]
theorem authority_rank_implements (f : native.authority.Far) :
    native.authority.rank f ⦃ r => r.val = (farOf f).rank ⦄ := by
  cases f <;> simp [native.authority.rank, WP.spec_ok, farOf, Calculus.Authority.Far.rank]

@[step]
theorem authority_far_implements (a : native.authority.Act) (t : native.authority.At) :
    native.authority.far a t ⦃ r =>
      farOf r = Calculus.Authority.far (actOfKernel a) (authorityPlaceOf t) ⦄ := by
  unfold native.authority.far
  cases a <;> cases t <;>
    simp [WP.spec_ok, farOf, actOfKernel, authorityPlaceOf, Calculus.Authority.far]

def actNumber : Calculus.Authority.Act → Nat
  | .read => 0
  | .write => 1
  | .run => 2
  | .reach => 3
  | .commit => 4
  | .push => 5
  | .publish => 6
  | .deliver => 7
  | .report => 8
  | .kb => 9
  | .gate => 10
  | .plan => 11
  | .skill => 12
  | .spawn => 13
  | .mail => 14
  | .ask => 15
  | .fetch => 16
  | .send => 17

theorem actNumber_iff (a b : Calculus.Authority.Act) : actNumber a = actNumber b ↔ a = b := by
  cases a <;> cases b <;> simp [actNumber]

@[step]
theorem authority_number_implements (a : native.authority.Act) :
    native.authority.number a ⦃ n => n.val = actNumber (actOfKernel a) ⦄ := by
  cases a <;> simp [native.authority.number, WP.spec_ok, actOfKernel, actNumber]

theorem authority_number_same (a b : native.authority.Act) (m n : U8)
    (hm : m.val = actNumber (actOfKernel a)) (hn : n.val = actNumber (actOfKernel b)) :
    m = n ↔ actOfKernel a = actOfKernel b := by
  rw [← actNumber_iff, ← hm, ← hn]
  exact ⟨fun h => by rw [h], fun h => UScalar.eq_of_val_eq h⟩

theorem authority_act_of_implements (g : native.grants.Effect) :
    native.authority.act_of g ⦃ a =>
      actOfKernel a = Calculus.Authority.actOf (effectOf g) ⦄ := by
  unfold native.authority.act_of
  cases g <;> simp [WP.spec_ok, actOfKernel, effectOf, Calculus.Authority.actOf]

theorem authority_word_implements (s : native.authority.Said) :
    native.authority.Said.impl.word s ⦃ w => saidWordOf w = (saidOf s).word ⦄ := by
  simp [native.authority.Said.impl.word, WP.spec_ok, saidOf]

theorem authority_by_implements (s : native.authority.Said) :
    native.authority.Said.impl.by s ⦃ b => byOf b = (saidOf s).by_ ⦄ := by
  simp [native.authority.Said.impl.by, WP.spec_ok, saidOf]

theorem authority_scope_implements (s : native.authority.Said) :
    native.authority.Said.impl.scope s ⦃ c => authorityScopeOf c = (saidOf s).scope ⦄ := by
  simp [native.authority.Said.impl.scope, WP.spec_ok, saidOf]

@[step]
theorem authority_clip_implements (s : native.authority.Scope) (most : native.authority.Far) :
    native.authority.clip s most ⦃ r =>
      authorityScopeOf r = Calculus.Authority.clip (authorityScopeOf s) (farOf most) ⦄ := by
  unfold native.authority.clip
  step with authority_rank_implements as ⟨i, hi⟩
  step with authority_rank_implements as ⟨j, hj⟩
  have : (j.val < i.val) = ((farOf most).rank < (authorityScopeOf s).hi.rank) := by
    rw [hi, hj]; rfl
  unfold Calculus.Authority.clip
  by_cases h : i > j
  · have h' : (farOf most).rank < (authorityScopeOf s).hi.rank := by rw [← this]; scalar_tac
    simp only [h, ↓reduceIte, WP.spec_ok, if_pos h']
    rfl
  · have h' : ¬ (farOf most).rank < (authorityScopeOf s).hi.rank := by rw [← this]; scalar_tac
    simp [h, WP.spec_ok, if_neg h']

@[step]
theorem authority_across_implements (a : Option native.authority.Act)
    (lo hi : native.authority.Far) :
    native.authority.across a lo hi ⦃ r =>
      authorityScopeOf r = Calculus.Authority.across (a.map actOfKernel) (farOf lo) (farOf hi) ⦄ := by
  simp [native.authority.across, WP.spec_ok, authorityScopeOf, nameOf, Calculus.Authority.across]

/-- The operator's own file as a statement. -/
theorem authority_own_file_implements (w : native.authority.Word) (s : native.authority.Scope) :
    native.authority.own_file w s ⦃ r =>
      saidOf r = Calculus.Authority.ownFile (saidWordOf w) (authorityScopeOf s) ⦄ := by
  unfold native.authority.own_file
  cases w
  case Hold =>
    step with authority_clip_implements as ⟨c, hc⟩
    simp [saidOf, saidWordOf, byOf, Calculus.Authority.ownFile, hc, farOf]
  all_goals simp [WP.spec_ok, saidOf, saidWordOf, byOf, Calculus.Authority.ownFile]

/-- A project's statement: none that holds. -/
theorem authority_project_implements (w : native.authority.Word) (s : native.authority.Scope) :
    native.authority.project w s ⦃ r =>
      r.map saidOf = Calculus.Authority.project (saidWordOf w) (authorityScopeOf s) ⦄ := by
  unfold native.authority.project
  cases w <;> simp [WP.spec_ok, saidOf, saidWordOf, byOf, Calculus.Authority.project]

theorem authority_rule_implements (id : U64) (deny : Bool) (call : U64) :
    native.authority.rule id deny call ⦃ r =>
      saidOf r = Calculus.Authority.rule id.val deny call.val ⦄ := by
  unfold native.authority.rule
  cases deny <;> simp [WP.spec_ok, saidOf, saidWordOf, byOf, authorityScopeOf, nameOf, farOf,
    Calculus.Authority.rule]

theorem authority_reserved_implements :
    native.authority.reserved ⦃ r => saidOf r = Calculus.Authority.reserved ⦄ := by
  unfold native.authority.reserved
  step with authority_across_implements as ⟨s, hs⟩
  simp [saidOf, saidWordOf, byOf, Calculus.Authority.reserved, hs, farOf]

/-- What each mode says, for the four modes. -/
theorem authority_mode_implements (m : native.approval.Mode) :
    native.authority.mode m ⦃ r =>
      r.val.map saidOf = Calculus.Authority.mode (approvalModeOf m) ⦄ := by
  unfold native.authority.mode
  cases m <;>
    simp only [bind_tc_ok] <;>
    (step with authority_across_implements as ⟨s, hs⟩) <;>
    (step as ⟨v, hv⟩) <;>
    (try (step with authority_across_implements as ⟨s1, hs1⟩)) <;>
    (try (step as ⟨v1, hv1⟩)) <;>
    (try (step with authority_across_implements as ⟨s2, hs2⟩)) <;>
    (try (step as ⟨v2, hv2⟩)) <;>
    simp_all [WP.spec_ok, saidOf, saidWordOf, byOf, approvalModeOf, farOf,
      actOfKernel, Calculus.Authority.mode, Calculus.Authority.modeHi]

/-- The operator's answer as a statement. -/
theorem authority_first_loop_spec (words : Slice U64) (count : Usize) :
    native.authority.answer.first_loop words count (alloc.vec.Vec.new U64) 0#usize ⦃ r =>
      r.val = words.val.take count.val ⦄ := by
  unfold native.authority.answer.first_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec U64 × Usize => words.val.length - p.2.val)
    (fun p : alloc.vec.Vec U64 × Usize =>
      p.2.val ≤ words.val.length ∧ p.2.val ≤ count.val ∧ p.1.val = words.val.take p.2.val)
  · rintro ⟨v, i⟩ ⟨hle, hc, inv⟩
    unfold native.authority.answer.first_loop.body
    dsimp only at hle hc inv ⊢
    split
    · have hil : i.val < words.val.length := by scalar_tac
      split
      · have hic : i.val < count.val := by scalar_tac
        have room : v.val.length < Usize.max := by
          rw [inv, List.length_take]; scalar_tac
        step as ⟨x, hx⟩
        step as ⟨v1, hv1⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
        rw [hv1, hj, List.take_succ_eq_append_getElem hil, ← hx, inv]
      · have he : i.val = count.val := by scalar_tac
        simp [WP.spec_ok, inv, he]
    · have he : i.val = words.val.length := by scalar_tac
      have all : words.val.length ≤ count.val := by omega
      simp [WP.spec_ok, inv, he, List.take_of_length_le all]
  · simp

@[step]
theorem authority_first_implements (words : Slice U64) (count : Usize) :
    native.authority.answer.first words count ⦃ r => r.val = words.val.take count.val ⦄ := by
  unfold native.authority.answer.first
  exact authority_first_loop_spec words count

@[step]
theorem authority_beginning_implements (words : alloc.vec.Vec U64) :
    native.authority.answer.beginning words ⦃ n =>
      nameOf n = Calculus.Authority.beginning (words.val.map (·.val)) ⦄ := by
  unfold native.authority.answer.beginning alloc.vec.Vec.is_empty
  cases h : words.val <;> simp [h, WP.spec_ok, nameOf, Calculus.Authority.beginning]

theorem authority_yes_spec (request : U64) (e : native.authority.Effect)
    (nm : native.authority.Name) (call : Option U64) :
    native.authority.answer.yes request e nm call ⦃ s =>
      saidOf s = ⟨.hold, .answer request.val,
        ⟨some (actOfKernel e.act), (effectOfKernel e).far, (effectOfKernel e).far,
          nameOf nm, call.map (·.val)⟩⟩ ⦄ := by
  unfold native.authority.answer.yes
  step with authority_far_implements as ⟨f, hf⟩
  have far : (effectOfKernel e).far = farOf f := by rw [hf]; rfl
  simp only [WP.spec_ok, far]
  simp [saidOf, saidWordOf, byOf, authorityScopeOf]

theorem authority_never_kept_spec (e : native.authority.Effect) :
    native.authority.answer.never_kept e ⦃ b =>
      b = decide (Calculus.Authority.Far.beyond.rank < (effectOfKernel e).far.rank) ⦄ := by
  unfold native.authority.answer.never_kept
  step with authority_far_implements as ⟨f, hf⟩
  have far : (effectOfKernel e).far = farOf f := by rw [hf]; rfl
  step with authority_rank_implements as ⟨i, hi⟩
  step with authority_rank_implements as ⟨i1, hi1⟩
  have beyond : i1.val = 3 := by simpa [farOf, Calculus.Authority.Far.rank] using hi1
  have at' : Calculus.Authority.Far.beyond.rank = 3 := rfl
  simp only [WP.spec_ok, far, at']
  apply decide_eq_decide.mpr
  constructor
  · intro h
    have : i1.val < i.val := by scalar_tac
    omega
  · intro h
    scalar_tac

/-- The yes to a question, for every effect and every width. -/
theorem authority_answer_implements (request : U64) (e : native.authority.Effect)
    (wide : Option Usize) :
    native.authority.answer.answer request e wide ⦃ r =>
      r.map saidOf = Calculus.Authority.answer request.val (effectOfKernel e)
        (wide.map (·.val)) ⦄ := by
  unfold native.authority.answer.answer
  cases wide with
  | none =>
    simp only
    step with authority_first_implements as ⟨v, hv⟩
    step with authority_beginning_implements as ⟨n, hn⟩
    step with authority_yes_spec as ⟨s, hs⟩
    have whole : v.val = e.name.val := by
      rw [hv]; simp [alloc.vec.Vec.deref]
    rw [whole] at hn
    simp only [WP.spec_ok, Option.map_some, Option.map_none, Calculus.Authority.answer, hs, hn]
    simp [effectOfKernel]
  | some c =>
    simp only
    step with authority_never_kept_spec as ⟨b, hb⟩
    split
    · rename_i kept
      have high : Calculus.Authority.Far.beyond.rank < (effectOfKernel e).far.rank := by
        rw [hb] at kept; simpa using kept
      simp [WP.spec_ok, Calculus.Authority.answer, high]
    · rename_i kept
      have low : ¬ Calculus.Authority.Far.beyond.rank < (effectOfKernel e).far.rank := by
        rw [hb] at kept; simpa using kept
      step with authority_first_implements as ⟨v, hv⟩
      have some' : v.val.map (·.val) = (effectOfKernel e).name.take c.val := by
        rw [hv]; simp [alloc.vec.Vec.deref, effectOfKernel, List.map_take]
      unfold alloc.vec.Vec.is_empty
      by_cases hw : v.val = []
      · have none' : (effectOfKernel e).name.take c.val = [] := by rw [← some', hw]; rfl
        simp [hw, WP.spec_ok, Calculus.Authority.answer, none']
      · have worded : (effectOfKernel e).name.take c.val ≠ [] := by
          rw [← some']; simpa using hw
        have len : ¬v.length = 0 := fun h => hw (List.length_eq_zero_iff.1 h)
        simp [decide_eq_false len, -alloc.vec.Vec.length]
        rw [if_neg hw]
        step with authority_yes_spec as ⟨s, hs⟩
        have said : nameOf (.Under v) = .under ((effectOfKernel e).name.take c.val) := by
          rw [← some']; rfl
        simp only [WP.spec_ok, Option.map_some, Option.map_none, Calculus.Authority.answer,
          if_neg low, if_neg worded, hs, said]
        simp [effectOfKernel]

/-- The answer to the whole act, for every effect. -/
theorem authority_answer_whole_implements (request : U64) (e : native.authority.Effect) :
    native.authority.answer.answer_whole request e ⦃ r =>
      r.map saidOf = Calculus.Authority.answerWhole request.val (effectOfKernel e) ⦄ := by
  unfold native.authority.answer.answer_whole
  step with authority_never_kept_spec as ⟨b, hb⟩
  split
  · rename_i kept
    have high : Calculus.Authority.Far.beyond.rank < (effectOfKernel e).far.rank := by
      rw [hb] at kept; simpa using kept
    simp [WP.spec_ok, Calculus.Authority.answerWhole, high]
  · rename_i kept
    have low : ¬ Calculus.Authority.Far.beyond.rank < (effectOfKernel e).far.rank := by
      rw [hb] at kept; simpa using kept
    step with authority_yes_spec as ⟨s, hs⟩
    simp only [WP.spec_ok, Option.map_some, Option.map_none, Calculus.Authority.answerWhole,
      if_neg low, hs]
    simp [effectOfKernel, nameOf]

theorem authority_under_loop_spec (words nm : Slice U64)
    (h : words.val.length ≤ nm.val.length) :
    native.authority.decide.under_loop words nm true 0#usize ⦃ r =>
      r = Calculus.Approval.isPrefix (words.val.map (·.val)) (nm.val.map (·.val)) ⦄ := by
  unfold native.authority.decide.under_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => words.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 && Calculus.Approval.isPrefix ((words.val.drop p.2.val).map (·.val))
        ((nm.val.drop p.2.val).map (·.val))) =
      Calculus.Approval.isPrefix (words.val.map (·.val)) (nm.val.map (·.val)))
  · rintro ⟨c, i⟩ inv
    unfold native.authority.decide.under_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < words.val.length := by scalar_tac
      have hia : i.val < nm.val.length := by scalar_tac
      step as ⟨x, hx⟩
      step as ⟨y, hy⟩
      rw [List.drop_eq_getElem_cons hil, List.drop_eq_getElem_cons hia, ← hx, ← hy,
        List.map_cons, List.map_cons] at inv
      simp only [Calculus.Approval.isPrefix] at inv
      by_cases hxy : x = y
      · subst hxy
        simp only [bne_self_eq_false, Bool.false_eq_true, ↓reduceIte, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj] using inv
      · have hne : (x != y) = true := by simpa [bne_iff_ne] using hxy
        have hv : x.val ≠ y.val := by
          intro e
          apply hxy
          exact UScalar.eq_of_val_eq e
        simp only [hne, ↓reduceIte, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simp [hj, ← inv, hv]
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok, Calculus.Approval.isPrefix] using inv
  · simp

@[step]
theorem authority_under_implements (words nm : Slice U64) :
    native.authority.decide.under words nm ⦃ b =>
      b = Calculus.Authority.under (words.val.map (·.val)) (nm.val.map (·.val)) ⦄ := by
  unfold native.authority.decide.under
  step as ⟨e, he⟩
  cases hem : e
  · have hne : words.val ≠ [] := by
      intro h; simp_all
    simp only [Bool.false_eq_true, ↓reduceIte]
    split
    · have : ¬ words.val.length ≤ nm.val.length := by scalar_tac
      have hf : Calculus.Approval.isPrefix (words.val.map (·.val)) (nm.val.map (·.val))
          = false := by
        by_contra hc
        have := isPrefix_length _ _ (by simpa using hc)
        simp at this
        exact absurd this ‹_›
      simp [WP.spec_ok, Calculus.Authority.under, hf]
    · have hl : words.val.length ≤ nm.val.length := by scalar_tac
      apply WP.spec_mono (authority_under_loop_spec words nm hl)
      intro r hr
      simp [Calculus.Authority.under, hne, hr]
  · have hnil : words.val = [] := by simpa [he] using hem
    simp [WP.spec_ok, Calculus.Authority.under, hnil]

def listOf (list : Slice (alloc.vec.Vec U64)) : List (List Nat) :=
  list.val.map fun w => w.val.map (·.val)

theorem authority_none_of_loop_spec (list : Slice (alloc.vec.Vec U64)) (nm : Slice U64) :
    native.authority.decide.none_of_loop list nm true 0#usize ⦃ r =>
      r = (listOf list).all
        (fun w => !Calculus.Authority.under w (nm.val.map (·.val))) ⦄ := by
  unfold native.authority.decide.none_of_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => list.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 && ((listOf list).drop p.2.val).all
        (fun w => !Calculus.Authority.under w (nm.val.map (·.val)))) =
      (listOf list).all (fun w => !Calculus.Authority.under w (nm.val.map (·.val))))
  · rintro ⟨c, i⟩ inv
    unfold native.authority.decide.none_of_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < list.val.length := by scalar_tac
      step as ⟨v, hv⟩
      step with authority_under_implements as ⟨b, hb⟩
      have hd : (listOf list).drop i.val = (v.val.map (·.val)) :: (listOf list).drop (i.val + 1) := by
        rw [hv]; unfold listOf
        rw [← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil, List.map_cons]
      have hb' : b = Calculus.Authority.under (v.val.map (·.val)) (nm.val.map (·.val)) := by
        simpa [alloc.vec.Vec.deref] using hb
      rw [hd, List.all_cons, ← hb'] at inv
      cases b <;> simp only [Bool.false_eq_true, ↓reduceIte, bind_tc_ok] <;>
        step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;> simpa [hj] using inv
    · rw [List.drop_of_length_le (by simp [listOf]; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

theorem authority_none_of_implements (list : Slice (alloc.vec.Vec U64)) (nm : Slice U64) :
    native.authority.decide.none_of list nm ⦃ r =>
      r = (listOf list).all
        (fun w => !Calculus.Authority.under w (nm.val.map (·.val))) ⦄ := by
  unfold native.authority.decide.none_of
  exact authority_none_of_loop_spec list nm

@[step]
theorem authority_about_implements (a : Option native.authority.Act) (of : native.authority.Act) :
    native.authority.decide.about a of ⦃ b =>
      b = (match a.map actOfKernel with
        | none => true
        | some x => decide (x = actOfKernel of)) ⦄ := by
  unfold native.authority.decide.about
  rcases a with _ | a
  · simp [WP.spec_ok]
  · simp only
    step with authority_number_implements as ⟨m, hm⟩
    step with authority_number_implements as ⟨n, hn⟩
    have := authority_number_same a of m n hm hn
    simp [this]

/-- Whether a scope is about an effect. -/
@[step]
theorem authority_covers_implements (s : native.authority.Scope) (e : native.authority.Effect) :
    native.authority.decide.covers s e ⦃ b =>
      b = Calculus.Authority.covers (authorityScopeOf s) (effectOfKernel e) ⦄ := by
  unfold native.authority.decide.covers
  step with authority_far_implements as ⟨f, hf⟩
  step with authority_rank_implements as ⟨reach, hr⟩
  have hreach : reach.val = (effectOfKernel e).far.rank := by
    rw [hr, hf]; rfl
  have key : ∀ X : Result Bool,
      X ⦃ n => n = Calculus.Authority.named (authorityScopeOf s).name (effectOfKernel e) ⦄ →
      (do
        let named ← X
        let here ←
          match s.call with
          | none => ok true
          | some call => ok (decide (call = e.call))
        let b ← native.authority.decide.about s.act e.act
        if b
        then
          let i ← native.authority.rank s.lo
          if i <= reach
          then
            let i1 ← native.authority.rank s.hi
            if reach <= i1
            then if here
                 then ok named
                 else ok false
            else ok false
          else ok false
        else ok false) ⦃ b => b = Calculus.Authority.covers (authorityScopeOf s) (effectOfKernel e) ⦄ := by
    intro X hX
    step with hX as ⟨named, hn⟩
    have at_call : (match s.call with
          | none => (ok true : Result Bool)
          | some call => ok (decide (call = e.call))) ⦃ h =>
        h = (match (authorityScopeOf s).call with
          | none => true
          | some c => decide (c = (effectOfKernel e).call)) ⦄ := by
      unfold authorityScopeOf effectOfKernel
      cases s.call with
      | none => simp [WP.spec_ok]
      | some c =>
        by_cases h : c = e.call
        · simp [WP.spec_ok, h]
        · have : c.val ≠ e.call.val := fun x => h (UScalar.eq_of_val_eq x)
          simp [WP.spec_ok, h, this]
    step with at_call as ⟨here, hh⟩
    step with authority_about_implements as ⟨b, hb⟩
    have hb' : Calculus.Authority.covers (authorityScopeOf s) (effectOfKernel e) =
        (b && decide ((authorityScopeOf s).lo.rank ≤ (effectOfKernel e).far.rank) &&
          decide ((effectOfKernel e).far.rank ≤ (authorityScopeOf s).hi.rank) && here && named) := by
      rw [hn, hb, hh]; unfold Calculus.Authority.covers authorityScopeOf effectOfKernel
      cases s.act <;> rfl
    rw [hb']
    cases b
    · simp [WP.spec_ok]
    · simp only [↓reduceIte, Bool.true_and]
      step with authority_rank_implements as ⟨i, hi⟩
      have hlo : (i <= reach) = ((authorityScopeOf s).lo.rank ≤ (effectOfKernel e).far.rank) := by
        rw [← hreach]; show _ = ((farOf s.lo).rank ≤ reach.val); rw [← hi]; rfl
      split
      · rename_i h1
        rw [hlo] at h1
        step with authority_rank_implements as ⟨i1, hi1⟩
        have hhi : (reach <= i1) = ((effectOfKernel e).far.rank ≤ (authorityScopeOf s).hi.rank) := by
          rw [← hreach]; show _ = (reach.val ≤ (farOf s.hi).rank); rw [← hi1]; rfl
        split
        · rename_i h2
          rw [hhi] at h2
          cases here <;> simp [WP.spec_ok, h1, h2]
        · rename_i h2
          rw [hhi] at h2
          simp [WP.spec_ok, h2]
      · rename_i h1
        rw [hlo] at h1
        simp [WP.spec_ok, h1]
  apply key
  cases hn : s.name with
  | Any => simp [WP.spec_ok, authorityScopeOf, hn, nameOf, Calculus.Authority.named]
  | Under words =>
    simp only
    apply WP.spec_mono (authority_under_implements _ _)
    intro n h
    simpa [authorityScopeOf, hn, nameOf, Calculus.Authority.named, effectOfKernel,
      alloc.vec.Vec.deref] using h
  | But list =>
    simp only
    apply WP.spec_mono (authority_none_of_implements _ _)
    intro n h
    simpa [authorityScopeOf, hn, nameOf, Calculus.Authority.named, effectOfKernel, listOf,
      alloc.vec.Vec.deref] using h

@[step]
theorem authority_strength_implements (s : native.authority.Said) :
    native.authority.decide.strength s ⦃ r =>
      r.val = Calculus.Authority.strength (saidOf s) ⦄ := by
  unfold native.authority.decide.strength
  rcases s with ⟨w, b, sc⟩
  cases w <;> cases b <;> (try (rename_i m; cases m)) <;>
    simp [WP.spec_ok, saidOf, saidWordOf, byOf, approvalModeOf, Calculus.Authority.strength]

@[step]
theorem authority_word_of_implements (w : native.authority.Word) :
    native.authority.decide.word_of w ⦃ d =>
      decisionOf d = Calculus.Authority.wordOf (saidWordOf w) ⦄ := by
  cases w <;> simp [native.authority.decide.word_of, WP.spec_ok, decisionOf, saidWordOf,
    Calculus.Authority.wordOf]

def bestOf (b : native.authority.decide.Best) : Calculus.Authority.Best :=
  (b.strong.val, decidedOf b.decided)

@[step]
theorem authority_step_implements (b : native.authority.decide.Best) (s : native.authority.Said)
    (e : native.authority.Effect) :
    native.authority.decide.step b s e ⦃ r =>
      bestOf r = Calculus.Authority.step (effectOfKernel e) (bestOf b) (saidOf s) ⦄ := by
  unfold native.authority.decide.step
  step with authority_covers_implements as ⟨c, hc⟩
  have hc' : c = Calculus.Authority.covers (saidOf s).scope (effectOfKernel e) := hc
  unfold Calculus.Authority.step
  rw [← hc']
  cases c
  · simp [WP.spec_ok]
  · simp only [↓reduceIte, true_and]
    step with authority_strength_implements as ⟨strong, hs⟩
    have hlt : (strong > b.strong) = ((bestOf b).1 < Calculus.Authority.strength (saidOf s)) := by
      rw [← hs]; rfl
    split
    · rename_i h
      rw [hlt] at h
      step with authority_word_of_implements as ⟨d, hd⟩
      rw [if_pos h]
      simp [bestOf, decidedOf, hs, hd, saidOf]
    · rename_i h
      rw [hlt] at h
      simp [WP.spec_ok, h]

theorem authority_strongest_loop_spec (said : Slice native.authority.Said)
    (e : native.authority.Effect) (b : native.authority.decide.Best) :
    native.authority.decide.strongest_loop said e b 0#usize ⦃ r =>
      bestOf r = (said.val.map saidOf).foldl (Calculus.Authority.step (effectOfKernel e))
        (bestOf b) ⦄ := by
  unfold native.authority.decide.strongest_loop
  apply loop.spec_decr_nat
    (fun p : native.authority.decide.Best × Usize => said.val.length - p.2.val)
    (fun p : native.authority.decide.Best × Usize =>
      ((said.val.map saidOf).drop p.2.val).foldl
        (Calculus.Authority.step (effectOfKernel e)) (bestOf p.1) =
      (said.val.map saidOf).foldl (Calculus.Authority.step (effectOfKernel e)) (bestOf b))
  · rintro ⟨c, i⟩ inv
    unfold native.authority.decide.strongest_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < said.val.length := by scalar_tac
      step as ⟨s, hs⟩
      step with authority_step_implements as ⟨c1, hc1⟩
      step as ⟨j, hj⟩
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hs, List.map_cons, List.foldl_cons,
        List.map_drop] at inv
      refine ⟨?_, by scalar_tac⟩
      simpa [hj, hc1] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

@[step]
theorem authority_strongest_implements (said : Slice native.authority.Said)
    (e : native.authority.Effect) :
    native.authority.decide.strongest said e ⦃ d =>
      decidedOf d = Calculus.Authority.strongest (said.val.map saidOf) (effectOfKernel e) ⦄ := by
  unfold native.authority.decide.strongest
  step with authority_strongest_loop_spec as ⟨best, hb⟩
  have : bestOf best = (said.val.map saidOf).foldl
      (Calculus.Authority.step (effectOfKernel e)) Calculus.Authority.nothing := hb
  unfold Calculus.Authority.strongest
  rw [← this]; rfl

@[step]
theorem authority_settled_implements (d : native.authority.decide.Decided) (p m : Bool) :
    native.authority.decide.settled d p m ⦃ r =>
      decidedOf r = Calculus.Authority.settled (decidedOf d) p m ⦄ := by
  unfold native.authority.decide.settled
  rcases d with ⟨w, b⟩
  cases w <;> cases p <;> cases m <;>
    simp [WP.spec_ok, decidedOf, decisionOf, byOf, Calculus.Authority.settled]

/-! ## The free run -/

@[step]
theorem authority_free_run_implements (a : native.authority.Act) (t : native.authority.At) :
    native.authority.free.free_run a t ⦃ b =>
      b = Calculus.Authority.freeRun (actOfKernel a) (authorityPlaceOf t) ⦄ := by
  unfold native.authority.free.free_run
  step with authority_number_implements as ⟨m, hm⟩
  step with authority_number_implements as ⟨n, hn⟩
  have same := authority_number_same a .Run m n hm hn
  unfold Calculus.Authority.freeRun
  split
  · rename_i h
    step with authority_far_implements as ⟨f, hf⟩
    step with authority_rank_implements as ⟨i, hi⟩
    step with authority_rank_implements as ⟨j, hj⟩
    have eq : (i = j) = (i.val = j.val) :=
      propext ⟨fun h => by rw [h], UScalar.eq_of_val_eq⟩
    have run : actOfKernel a = .run := same.1 h
    have four : j.val = 4 := by simpa [farOf, Calculus.Authority.Far.rank] using hj
    have guarded : Calculus.Authority.Far.guarded.rank = 4 := rfl
    rw [run] at hf
    rw [run, ← hf, guarded]
    simp [eq, hi, four]
  · rename_i h
    have : ¬ actOfKernel a = .run := fun e => h (same.2 (by simpa [actOfKernel] using e))
    simp [WP.spec_ok, this]

@[step]
theorem authority_might_implements (s : native.authority.Scope) (a : native.authority.Act)
    (t : native.authority.At) (call : U64) :
    native.authority.free.might s a t call ⦃ b =>
      b = Calculus.Authority.might (authorityScopeOf s) (actOfKernel a) (authorityPlaceOf t)
        call.val ⦄ := by
  unfold native.authority.free.might
  step with authority_far_implements as ⟨f, hf⟩
  step with authority_rank_implements as ⟨reach, hr⟩
  have hreach : reach.val =
      (Calculus.Authority.far (actOfKernel a) (authorityPlaceOf t)).rank := by rw [hr, hf]
  have about : (match s.act with
        | none => (ok true : Result Bool)
        | some of => do
          let i ← native.authority.number of
          let i1 ← native.authority.number a
          ok (decide (i = i1))) ⦃ b =>
      b = (match s.act.map actOfKernel with
        | none => true
        | some x => decide (x = actOfKernel a)) ⦄ := by
    cases s.act with
    | none => simp [WP.spec_ok]
    | some of =>
      simp only [Option.map_some]
      step with authority_number_implements as ⟨m, hm⟩
      step with authority_number_implements as ⟨n, hn⟩
      have := authority_number_same of a m n hm hn
      simp [this]
  step with about as ⟨b, hb⟩
  have at_call : (match s.call with
        | none => (ok true : Result Bool)
        | some of => ok (decide (of = call))) ⦃ h =>
      h = (match s.call.map (·.val) with
        | none => true
        | some c => decide (c = call.val)) ⦄ := by
    cases s.call with
    | none => simp [WP.spec_ok]
    | some c =>
      by_cases h : c = call
      · simp [WP.spec_ok, h]
      · have : c.val ≠ call.val := fun x => h (UScalar.eq_of_val_eq x)
        simp [WP.spec_ok, h, this]
  step with at_call as ⟨here, hh⟩
  have whole : Calculus.Authority.might (authorityScopeOf s) (actOfKernel a) (authorityPlaceOf t)
      call.val = (b && decide ((farOf s.lo).rank ≤ reach.val) &&
        decide (reach.val ≤ (farOf s.hi).rank) && here) := by
    rw [hb, hh, hreach]; unfold Calculus.Authority.might authorityScopeOf
    cases s.act <;> rfl
  rw [whole]
  cases b
  · simp [WP.spec_ok]
  · simp only [↓reduceIte, Bool.true_and]
    step with authority_rank_implements as ⟨i, hi⟩
    have hlo : (i <= reach) = ((farOf s.lo).rank ≤ reach.val) := by rw [← hi]; rfl
    split
    · rename_i h1
      rw [hlo] at h1
      step with authority_rank_implements as ⟨i1, hi1⟩
      have hhi : (reach <= i1) = (reach.val ≤ (farOf s.hi).rank) := by rw [← hi1]; rfl
      split
      · rename_i h2
        rw [hhi] at h2
        simp [WP.spec_ok, h1, h2]
      · rename_i h2
        rw [hhi] at h2
        simp [WP.spec_ok, h2]
    · rename_i h1
      rw [hlo] at h1
      simp [WP.spec_ok, h1]

def impliedOf (x : native.authority.Act × native.authority.At) :
    Calculus.Authority.Act × Calculus.Authority.At :=
  (actOfKernel x.1, authorityPlaceOf x.2)

theorem authority_implied_implements :
    native.authority.free.IMPLIED.val.map impliedOf = Calculus.Authority.implied := by
  simp [global_simps, native.authority.free.IMPLIED, impliedOf, actOfKernel, authorityPlaceOf,
    Calculus.Authority.implied, Array.make]

/-! ## A child's missing rights -/

theorem authority_among_loop_spec (acts : Slice native.authority.Act) (act : native.authority.Act) :
    native.authority.child.among_loop acts act false 0#usize ⦃ b =>
      b = decide (actOfKernel act ∈ acts.val.map actOfKernel) ⦄ := by
  unfold native.authority.child.among_loop
  apply loop.spec_decr_nat
    (fun p : Bool × Usize => acts.val.length - p.2.val)
    (fun p : Bool × Usize => p.2.val ≤ acts.val.length ∧
      p.1 = decide (actOfKernel act ∈ (acts.val.take p.2.val).map actOfKernel))
  · rintro ⟨found, i⟩ ⟨hle, inv⟩
    unfold native.authority.child.among_loop.body
    dsimp only at hle inv ⊢
    split
    · have hil : i.val < acts.val.length := by scalar_tac
      step as ⟨x, hx⟩
      step with authority_number_implements as ⟨n, hn⟩
      step with authority_number_implements as ⟨n', hn'⟩
      have same : (n = n') ↔ actOfKernel x = actOfKernel act := by
        exact authority_number_same _ _ _ _ hn hn'
      split <;> rename_i h <;> step as ⟨j, hj⟩ <;>
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩ <;>
        rw [hj, List.take_succ_eq_append_getElem hil, ← hx]
      · simp [← same.1 h]
      · have ne : ¬ actOfKernel act = actOfKernel x := fun e => h (same.2 e.symm)
        simp [inv, ne]
    · have he : i.val = acts.val.length := by scalar_tac
      rw [he, List.take_length] at inv
      simp [WP.spec_ok, inv]
  · simp

@[step]
theorem authority_among_implements (acts : Slice native.authority.Act) (act : native.authority.Act) :
    native.authority.child.among acts act ⦃ b =>
      b = decide (actOfKernel act ∈ acts.val.map actOfKernel) ⦄ := by
  unfold native.authority.child.among
  exact authority_among_loop_spec acts act

theorem authority_implied_act_loop_spec (act : native.authority.Act) :
    native.authority.free.implied_act_loop act false 0#usize ⦃ r =>
      r = Calculus.Authority.impliedAct (actOfKernel act) ⦄ := by
  have table := authority_implied_implements
  have size : native.authority.free.IMPLIED.val.length = 27 := by
    have := congrArg List.length table
    simpa [Calculus.Authority.implied] using this
  unfold native.authority.free.implied_act_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => 27 - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 || (Calculus.Authority.implied.drop p.2.val).any
        (fun x => decide (x.1 = actOfKernel act))) =
      Calculus.Authority.impliedAct (actOfKernel act))
  · rintro ⟨c, i⟩ inv
    unfold native.authority.free.implied_act_loop.body
    dsimp only at inv ⊢
    step as ⟨sl, hsl⟩
    have len : (Slice.len sl).val = 27 := by simp [hsl, Array.to_slice, size]
    split
    · have hil : i.val < native.authority.free.IMPLIED.val.length := by scalar_tac
      step as ⟨xa, xt, hx⟩
      step with authority_number_implements as ⟨n, hn⟩
      step with authority_number_implements as ⟨n', hn'⟩
      have same : (n = n') ↔ actOfKernel xa = actOfKernel act := by
        exact authority_number_same _ _ _ _ hn hn'
      have hd : Calculus.Authority.implied.drop i.val =
          impliedOf (xa, xt) :: Calculus.Authority.implied.drop (i.val + 1) := by
        rw [← table, ← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil,
          List.map_cons, hx]
      rw [hd, List.any_cons] at inv
      simp only [impliedOf] at inv
      split <;> rename_i h <;> step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩
      · have e := same.1 h
        simp only [e, decide_true, Bool.true_or, Bool.or_true] at inv
        simp [← inv]
      · have ne : ¬ actOfKernel xa = actOfKernel act := fun e => h (same.2 e)
        simpa [hj, ne] using inv
    · rw [List.drop_of_length_le (by simp [Calculus.Authority.implied]; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp [Calculus.Authority.impliedAct]

@[step]
theorem authority_implied_act_implements (act : native.authority.Act) :
    native.authority.free.implied_act act ⦃ r =>
      r = Calculus.Authority.impliedAct (actOfKernel act) ⦄ := by
  unfold native.authority.free.implied_act
  exact authority_implied_act_loop_spec act

/-- What the kernel says of one missing act. -/
def childSaid (askable : List Calculus.Authority.Act) (lends : Bool)
    (a : Calculus.Authority.Act) : List Calculus.Authority.Said :=
  if lends = true ∧ a ∈ askable then
    Calculus.Authority.asked a ::
      (if Calculus.Authority.impliedAct a = true then [Calculus.Authority.unfree] else [])
  else [Calculus.Authority.lack a]

theorem childSaid_length (askable : List Calculus.Authority.Act) (lends : Bool)
    (acts : List Calculus.Authority.Act) :
    (acts.flatMap (childSaid askable lends)).length ≤ 2 * acts.length := by
  induction acts with
  | nil => simp
  | cons a acts ih =>
    have : (childSaid askable lends a).length ≤ 2 := by
      unfold childSaid; split
      · split <;> simp
      · simp
    simp only [List.flatMap_cons, List.length_append, List.length_cons]
    omega

@[step]
theorem authority_fits_twice_implements (count : Usize) :
    native.authority.child.fits_twice count ⦃ b => b = decide (2 * count.val ≤ Usize.max) ⦄ := by
  unfold native.authority.child.fits_twice
  step as ⟨half, hh⟩
  have : half.val = Usize.max / 2 := by simp [hh]
  simp only [decide_eq_decide]
  scalar_tac

theorem childSaid_length_unlent (askable : List Calculus.Authority.Act)
    (acts : List Calculus.Authority.Act) :
    (acts.flatMap (childSaid askable false)).length = acts.length := by
  induction acts with
  | nil => simp
  | cons a acts ih =>
    have : (childSaid askable false a).length = 1 := by simp [childSaid]
    simp only [List.flatMap_cons, List.length_append, List.length_cons, this, ih]
    omega

theorem authority_attenuate_loop_spec (lacks askable : Slice native.authority.Act) (lends : Bool)
    (short : lends = true → 2 * lacks.val.length ≤ Usize.max) :
    native.authority.child.attenuate_loop lacks askable lends
        (alloc.vec.Vec.new native.authority.Said) 0#usize
      ⦃ r => r.val.map saidOf =
        (lacks.val.map actOfKernel).flatMap
          (childSaid (askable.val.map actOfKernel) lends) ⦄ := by
  unfold native.authority.child.attenuate_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec native.authority.Said × Usize => lacks.val.length - p.2.val)
    (fun p : alloc.vec.Vec native.authority.Said × Usize =>
      p.2.val ≤ lacks.val.length ∧
      p.1.val.map saidOf = ((lacks.val.take p.2.val).map actOfKernel).flatMap
        (childSaid (askable.val.map actOfKernel) lends))
  · rintro ⟨v, i⟩ ⟨hle, inv⟩
    unfold native.authority.child.attenuate_loop.body
    dsimp only at hle inv ⊢
    split
    · have hil : i.val < lacks.val.length := by scalar_tac
      have fits : lacks.val.length ≤ Usize.max := by scalar_tac
      have room : v.val.length + (if lends = true then 2 else 1) ≤ Usize.max := by
        cases lends
        · have h1 := childSaid_length_unlent (askable.val.map actOfKernel)
            ((lacks.val.take i.val).map actOfKernel)
          rw [← inv] at h1
          simp only [List.length_map, List.length_take] at h1
          simp only [Bool.false_eq_true, ↓reduceIte]
          omega
        · have h1 := childSaid_length (askable.val.map actOfKernel) true
            ((lacks.val.take i.val).map actOfKernel)
          rw [← inv] at h1
          simp only [List.length_map, List.length_take] at h1
          have := short rfl
          simp only [↓reduceIte]
          omega
      step as ⟨x, hx⟩
      have next : ((lacks.val.take (i.val + 1)).map actOfKernel).flatMap
            (childSaid (askable.val.map actOfKernel) lends) =
          v.val.map saidOf ++ childSaid (askable.val.map actOfKernel) lends (actOfKernel x) := by
        rw [List.take_succ_eq_append_getElem hil, ← hx, inv]
        simp
      cases lends
      · simp only [Bool.false_eq_true, ↓reduceIte] at room ⊢
        step with authority_across_implements as ⟨s, hs⟩
        step as ⟨v1, hv1⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hj, next, hv1]
        simp [childSaid, saidOf, saidWordOf, byOf, Calculus.Authority.lack, hs, farOf]
      · simp only [↓reduceIte] at room ⊢
        step with authority_among_implements as ⟨b, hb⟩
        by_cases lent : actOfKernel x ∈ askable.val.map actOfKernel
        · have bt : b = true := by rw [hb]; simpa using lent
          simp only [bt, ↓reduceIte]
          step with authority_across_implements as ⟨s, hs⟩
          step as ⟨v1, hv1⟩
          step with authority_implied_act_implements as ⟨b1, hb1⟩
          by_cases imp : Calculus.Authority.impliedAct (actOfKernel x) = true
          · have b1t : b1 = true := by rw [hb1]; exact imp
            simp only [b1t, ↓reduceIte]
            step with authority_across_implements as ⟨s1, hs1⟩
            have room1 : v1.val.length < Usize.max := by rw [hv1]; simp; omega
            step as ⟨v2, hv2⟩
            step as ⟨j, hj⟩
            refine ⟨by scalar_tac, ?_, by scalar_tac⟩
            rw [hj, next, hv2, hv1]
            have run : actOfKernel native.authority.Act.Run = .run := rfl
            simp [childSaid, lent, imp, saidOf, saidWordOf, byOf, run,
              Calculus.Authority.asked, Calculus.Authority.unfree, hs, hs1, farOf]
          · have b1f : b1 = false := by rw [hb1]; simpa using imp
            simp only [b1f, Bool.false_eq_true, ↓reduceIte, bind_tc_ok]
            step as ⟨j, hj⟩
            have said : childSaid (askable.val.map actOfKernel) true (actOfKernel x) =
                [Calculus.Authority.asked (actOfKernel x)] := by
              unfold childSaid
              rw [if_pos (And.intro rfl lent), if_neg imp]
            refine ⟨by omega, ?_, by omega⟩
            rw [hj, next, hv1, said]
            simp [saidOf, saidWordOf, byOf, Calculus.Authority.asked, hs, farOf]
        · have bf : b = false := by rw [hb]; simpa using lent
          simp only [bf, Bool.false_eq_true, ↓reduceIte]
          step with authority_across_implements as ⟨s, hs⟩
          step as ⟨v1, hv1⟩
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hj, next, hv1]
          simp [childSaid, lent, saidOf, saidWordOf, byOf, Calculus.Authority.lack, hs, farOf]
    · have he : i.val = lacks.val.length := by scalar_tac
      rw [he, List.take_length] at inv
      simp [WP.spec_ok, inv]
  · simp

/-- A child's missing rights as statements, for every list. One too long to be
said twice over is lent nothing. -/
theorem authority_attenuate_implements (lacks askable : Slice native.authority.Act)
    (mode : native.approval.Mode) :
    native.authority.child.attenuate lacks askable mode ⦃ r =>
      r.val.map saidOf = Calculus.Authority.attenuate (lacks.val.map actOfKernel)
        (if 2 * lacks.val.length ≤ Usize.max then askable.val.map actOfKernel else [])
        (approvalModeOf mode) ⦄ := by
  unfold native.authority.child.attenuate
  have model : ∀ lends : Bool,
      (lends = true ↔ approvalModeOf mode ≠ .open ∧ 2 * lacks.val.length ≤ Usize.max) →
      (lacks.val.map actOfKernel).flatMap (childSaid (askable.val.map actOfKernel) lends) =
        Calculus.Authority.attenuate (lacks.val.map actOfKernel)
          (if 2 * lacks.val.length ≤ Usize.max then askable.val.map actOfKernel else [])
          (approvalModeOf mode) := by
    intro lends h
    unfold Calculus.Authority.attenuate
    congr 1
    funext a
    by_cases short : 2 * lacks.val.length ≤ Usize.max
    · simp only [childSaid, h, short, and_true, ↓reduceIte]
    · have : lends = false := by
        cases lends
        · rfl
        · exact absurd (h.1 rfl).2 short
      simp [childSaid, this, short]
  have runs : ∀ lends : Bool,
      (lends = true ↔ approvalModeOf mode ≠ .open ∧ 2 * lacks.val.length ≤ Usize.max) →
      native.authority.child.attenuate_loop lacks askable lends
          (alloc.vec.Vec.new native.authority.Said) 0#usize ⦃ r =>
        r.val.map saidOf = Calculus.Authority.attenuate (lacks.val.map actOfKernel)
          (if 2 * lacks.val.length ≤ Usize.max then askable.val.map actOfKernel else [])
          (approvalModeOf mode) ⦄ := by
    intro lends h
    apply WP.spec_mono (authority_attenuate_loop_spec lacks askable lends fun t => (h.1 t).2)
    intro r hr
    rw [hr]; exact model lends h
  cases mode
  case Open =>
    simp only [Std.bind_ok]
    exact runs false (by simp [approvalModeOf])
  all_goals
    step with authority_fits_twice_implements as ⟨short, hs⟩
    refine runs short ?_
    simp [hs, approvalModeOf, Slice.len]

theorem authority_implies_loop_spec (s : native.authority.Scope) (call : U64) :
    native.authority.free.implies_loop s call false 0#usize ⦃ r =>
      r = Calculus.Authority.implies (authorityScopeOf s) call.val ⦄ := by
  have table := authority_implied_implements
  have size : native.authority.free.IMPLIED.val.length = 27 := by
    have := congrArg List.length table
    simpa [Calculus.Authority.implied] using this
  unfold native.authority.free.implies_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => 27 - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 || (Calculus.Authority.implied.drop p.2.val).any
        (fun x => Calculus.Authority.might (authorityScopeOf s) x.1 x.2 call.val)) =
      Calculus.Authority.implies (authorityScopeOf s) call.val)
  · rintro ⟨c, i⟩ inv
    unfold native.authority.free.implies_loop.body
    dsimp only at inv ⊢
    step as ⟨sl, hsl⟩
    have len : (Slice.len sl).val = 27 := by simp [hsl, Array.to_slice, size]
    split
    · have hil : i.val < native.authority.free.IMPLIED.val.length := by scalar_tac
      step as ⟨x, hx⟩
      obtain ⟨xa, xt⟩ := x
      step with authority_might_implements as ⟨b, hb⟩
      have hd : Calculus.Authority.implied.drop i.val =
          impliedOf (xa, xt) :: Calculus.Authority.implied.drop (i.val + 1) := by
        rw [← table, ← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil,
          List.map_cons, hx]
      rw [hd, List.any_cons] at inv
      simp only [impliedOf, ← hb] at inv
      cases b <;> simp only [Bool.false_eq_true, ↓reduceIte, bind_tc_ok] <;>
        step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;> simpa [hj] using inv
    · rw [List.drop_of_length_le (by simp [Calculus.Authority.implied]; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp [Calculus.Authority.implies]

@[step]
theorem authority_implies_implements (s : native.authority.Scope) (call : U64) :
    native.authority.free.implies s call ⦃ r =>
      r = Calculus.Authority.implies (authorityScopeOf s) call.val ⦄ := by
  unfold native.authority.free.implies
  exact authority_implies_loop_spec s call

/-- What `implies` returns, as an equation, to rewrite it where it is nested. -/
theorem authority_implies_eq (s : native.authority.Scope) (call : U64) :
    native.authority.free.implies s call =
      ok (Calculus.Authority.implies (authorityScopeOf s) call.val) := by
  have h := authority_implies_implements s call
  cases hm : native.authority.free.implies s call with
  | ret y => rw [hm, WP.spec_ok] at h; rw [h]
  | vis e k => rw [hm, WP.spec_vis] at h; exact h.elim
  | div => rw [hm, WP.spec_div] at h; exact h.elim

theorem authority_bars_loop_spec (said : Slice native.authority.Said) (call : U64) :
    native.authority.free.bars_loop said call none 0#usize ⦃ r =>
      r.map byOf = Calculus.Authority.bars (said.val.map saidOf) call.val ⦄ := by
  unfold native.authority.free.bars_loop
  apply loop.spec_decr_nat (fun p : Option native.authority.By × Usize => said.val.length - p.2.val)
    (fun p : Option native.authority.By × Usize =>
      (p.1.map byOf).or
        (Calculus.Authority.bars ((said.val.map saidOf).drop p.2.val) call.val) =
      Calculus.Authority.bars (said.val.map saidOf) call.val)
  · rintro ⟨found, i⟩ inv
    unfold native.authority.free.bars_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < said.val.length := by scalar_tac
      step as ⟨one, hone⟩
      have hd : (said.val.map saidOf).drop i.val =
          saidOf one :: (said.val.map saidOf).drop (i.val + 1) := by
        rw [← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil, List.map_cons, ← hone]
      rw [hd] at inv
      rcases one with ⟨w, b, sc⟩
      cases found with
      | some who =>
        cases w <;>
          simp only [core.option.Option.is_none, Option.isNone_some, Bool.false_eq_true,
            ↓reduceIte, bind_tc_ok] <;>
          (try split) <;> (try contradiction) <;>
          step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;>
          simp only [Option.map_some, Option.some_or] at inv ⊢ <;> exact inv
      | none =>
        simp only [Option.map_none, Option.none_or] at inv
        cases w
        case No =>
          simp only [core.option.Option.is_none, Option.isNone_none, ↓reduceIte, if_true,
            bind_tc_ok, bind_assoc_eq]
          rw [authority_implies_eq]
          generalize hyes : Calculus.Authority.implies (authorityScopeOf sc) call.val = yes
          cases yes <;> simp [core.option.Option.is_none] <;>
            step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;>
            (rw [hj]; simpa [Calculus.Authority.bars, List.find?_cons, Calculus.Authority.bar,
              saidOf, saidWordOf, ← hyes] using inv)
        all_goals
          simp [core.option.Option.is_none]
          step as ⟨j, hj⟩
          refine ⟨?_, by scalar_tac⟩
          rw [hj]
          simpa [Calculus.Authority.bars, List.find?_cons, Calculus.Authority.bar, saidOf,
            saidWordOf] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok, Calculus.Authority.bars] using inv
  · simp

@[step]
theorem authority_bars_implements (said : Slice native.authority.Said) (call : U64) :
    native.authority.free.bars said call ⦃ r =>
      r.map byOf = Calculus.Authority.bars (said.val.map saidOf) call.val ⦄ := by
  unfold native.authority.free.bars
  exact authority_bars_loop_spec said call

/-- What `barred` does past the word it was given, when that is no refusal. -/
theorem authority_barred_tail (said : Slice native.authority.Said)
    (e : native.authority.Effect) (d : native.authority.decide.Decided)
    (kept : (decidedOf d).word ≠ .deny) :
    (do
      let b1 ← native.authority.free.free_run e.act e.at
      if b1 = true then do
        let o ← native.authority.free.bars said e.call
        match o with
          | none => ok d
          | some who => ok { word := guard.Decision.Deny, «by» := who }
      else ok d) ⦃ r =>
      decidedOf r = Calculus.Authority.barred (said.val.map saidOf) (effectOfKernel e)
        (decidedOf d) ⦄ := by
  have keep : Calculus.Authority.freeRun (effectOfKernel e).act (effectOfKernel e).place
      = Calculus.Authority.freeRun (actOfKernel e.act) (authorityPlaceOf e.at) := rfl
  unfold Calculus.Authority.barred
  step with authority_free_run_implements as ⟨f, hf⟩
  rw [keep, ← hf]
  cases f
  · simp [WP.spec_ok]
  · simp only [↓reduceIte]
    step with authority_bars_implements as ⟨o, ho⟩
    have : (effectOfKernel e).call = e.call.val := rfl
    rw [this, ← ho]
    cases o <;> simp only [WP.spec_ok, Option.map_none, Option.map_some] <;>
      rw [if_pos kept] <;> simp [decidedOf, decisionOf]

@[step]
theorem authority_barred_implements (said : Slice native.authority.Said)
    (e : native.authority.Effect) (d : native.authority.decide.Decided) :
    native.authority.decide.barred said e d ⦃ r =>
      decidedOf r = Calculus.Authority.barred (said.val.map saidOf) (effectOfKernel e)
        (decidedOf d) ⦄ := by
  unfold native.authority.decide.barred
  rcases d with ⟨w, b⟩
  cases w
  case Deny => simp [WP.spec_ok, decidedOf, decisionOf, Calculus.Authority.barred]
  all_goals
    simp [bind_tc_ok, Std.bind_ok]
    exact authority_barred_tail said e _ (by simp [decidedOf, decisionOf])


/-- The decision about one effect, for every list of statements. -/
@[step]
theorem authority_decide_implements (said : Slice native.authority.Said)
    (e : native.authority.Effect) (p m : Bool) :
    native.authority.decide.decide said e p m ⦃ d =>
      decidedOf d = Calculus.Authority.decide' (said.val.map saidOf) (effectOfKernel e) p m ⦄ := by
  unfold native.authority.decide.decide
  step with authority_strongest_implements as ⟨d, hd⟩
  step with authority_barred_implements as ⟨f, hf⟩
  apply WP.spec_mono (authority_settled_implements f p m)
  intro r hr
  unfold Calculus.Authority.decide' Calculus.Authority.found
  rw [← hd, ← hf]; exact hr

/-- What the first loop of a permit has so far. -/
def sofar (w : guard.Decision) (held : alloc.vec.Vec native.authority.decide.Named)
    (asks : alloc.vec.Vec Usize) (refused : Option native.authority.decide.Named) :
    Calculus.Authority.Permitted :=
  ⟨decisionOf w, held.val.map authorityNamedOf, asks.val.map (·.val), refused.map authorityNamedOf, []⟩

theorem authority_must_loop_spec (said : Slice native.authority.Said)
    (must : Slice native.authority.Effect) (p m : Bool) :
    native.authority.decide.permit_loop0 said must p m .Pass
      (alloc.vec.Vec.new native.authority.decide.Named) (alloc.vec.Vec.new Usize) none 0#usize
      ⦃ r => sofar r.1 r.2.1 r.2.2.1 r.2.2.2 =
        (must.val.map effectOfKernel).zipIdx.foldl
          (Calculus.Authority.mustStep (said.val.map saidOf) p m) ⟨.pass, [], [], none, []⟩ ∧
        r.2.1.val.length ≤ must.val.length ⦄ := by
  unfold native.authority.decide.permit_loop0
  apply loop.spec_decr_nat
    (fun q : guard.Decision × alloc.vec.Vec native.authority.decide.Named ×
      alloc.vec.Vec Usize × Option native.authority.decide.Named × Usize =>
      must.val.length - q.2.2.2.2.val)
    (fun q : guard.Decision × alloc.vec.Vec native.authority.decide.Named ×
      alloc.vec.Vec Usize × Option native.authority.decide.Named × Usize =>
      q.2.2.2.2.val ≤ must.val.length ∧ q.2.1.val.length ≤ q.2.2.2.2.val ∧
      q.2.2.1.val.length ≤ q.2.2.2.2.val ∧
      ((must.val.map effectOfKernel).zipIdx.drop q.2.2.2.2.val).foldl
        (Calculus.Authority.mustStep (said.val.map saidOf) p m)
        (sofar q.1 q.2.1 q.2.2.1 q.2.2.2.1) =
      (must.val.map effectOfKernel).zipIdx.foldl
        (Calculus.Authority.mustStep (said.val.map saidOf) p m) ⟨.pass, [], [], none, []⟩)
  · rintro ⟨w, held, asks, refused, i⟩ ⟨hle, hh, ha, inv⟩
    unfold native.authority.decide.permit_loop0.body
    dsimp only at hle hh ha inv ⊢
    split
    · have hil : i.val < must.val.length := by scalar_tac
      step as ⟨e, he⟩
      step with authority_decide_implements as ⟨d, hd⟩
      step with Core.Guard.combine_spec as ⟨w1, hw1⟩
      have hz : i.val < (must.val.map effectOfKernel).zipIdx.length := by simpa using hil
      have hcons : (must.val.map effectOfKernel).zipIdx.drop i.val =
          (effectOfKernel e, i.val) :: (must.val.map effectOfKernel).zipIdx.drop (i.val + 1) := by
        rw [List.drop_eq_getElem_cons hz]
        congr 1
        simp [List.getElem_zipIdx, he]
      rw [hcons, List.foldl_cons] at inv
      have hword : decisionOf w1 =
          Calculus.Decision.join (decisionOf w) (decisionOf d.word) := by
        rw [hw1, approval_combine_join]
      have hdw : (Calculus.Authority.decide' (said.val.map saidOf) (effectOfKernel e) p m).word
          = decisionOf d.word := by rw [← hd]; rfl
      have hdb : (Calculus.Authority.decide' (said.val.map saidOf) (effectOfKernel e) p m).by_
          = byOf d.by := by rw [← hd]; rfl
      cases hdc : d.word
      · simp only
        step as ⟨held1, hh1⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by simp [hh1, hj]; omega, by scalar_tac, ?_, by scalar_tac⟩
        have : Calculus.Authority.mustStep (said.val.map saidOf) p m (sofar w held asks refused)
            (effectOfKernel e, i.val) = sofar w1 held1 asks refused := by
          unfold Calculus.Authority.mustStep
          simp only [sofar, hword, hdw, hdb, hdc]
          simp [decisionOf, hh1, authorityNamedOf]
        rw [this] at inv
        simpa [hj] using inv
      · simp only
        have : Calculus.Authority.mustStep (said.val.map saidOf) p m (sofar w held asks refused)
            (effectOfKernel e, i.val) = sofar w1 held asks
              (if core.option.Option.is_none refused then
                some ⟨false, i, d.by⟩ else refused) := by
          unfold Calculus.Authority.mustStep
          simp only [sofar, hword, hdw, hdb, hdc]
          cases refused <;> simp [decisionOf, authorityNamedOf, core.option.Option.is_none]
        rw [this] at inv
        cases refused <;>
          simp only [core.option.Option.is_none, Option.isNone_none, Option.isNone_some,
            Bool.false_eq_true, ↓reduceIte, bind_tc_ok] at inv ⊢ <;>
          step as ⟨j, hj⟩ <;>
          refine ⟨by scalar_tac, by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩ <;>
          simpa [hj] using inv
      · simp only
        step as ⟨asks1, ha1⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by scalar_tac, by simp [ha1, hj]; omega, ?_, by scalar_tac⟩
        have : Calculus.Authority.mustStep (said.val.map saidOf) p m (sofar w held asks refused)
            (effectOfKernel e, i.val) = sofar w1 held asks1 refused := by
          unfold Calculus.Authority.mustStep
          simp only [sofar, hword, hdw, hdb, hdc]
          simp [decisionOf, ha1]
        rw [this] at inv
        simpa [hj] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simp only [List.foldl_nil] at inv
      simp only [WP.spec_ok]
      exact ⟨inv, by scalar_tac⟩
  · simp [sofar, decisionOf]

/-- What the second loop of a permit has so far. -/
def after' (base : Calculus.Authority.Permitted)
    (held dropped : alloc.vec.Vec native.authority.decide.Named) : Calculus.Authority.Permitted :=
  { base with held := held.val.map authorityNamedOf, dropped := dropped.val.map authorityNamedOf }

theorem authority_would_loop_spec (said : Slice native.authority.Said)
    (would : Slice native.authority.Effect) (held : alloc.vec.Vec native.authority.decide.Named)
    (base : Calculus.Authority.Permitted) (hb : base.held = held.val.map authorityNamedOf)
    (hd : base.dropped = []) :
    native.authority.decide.permit_loop1 said would held
      (alloc.vec.Vec.new native.authority.decide.Named) 0#usize
      ⦃ r => held.val.length + would.val.length ≤ Usize.max → after' base r.1 r.2 =
        (would.val.map effectOfKernel).zipIdx.foldl
          (Calculus.Authority.wouldStep (said.val.map saidOf)) base ⦄ := by
  unfold native.authority.decide.permit_loop1
  apply loop.spec_decr_nat
    (fun q : alloc.vec.Vec native.authority.decide.Named ×
      alloc.vec.Vec native.authority.decide.Named × Usize => would.val.length - q.2.2.val)
    (fun q : alloc.vec.Vec native.authority.decide.Named ×
      alloc.vec.Vec native.authority.decide.Named × Usize =>
      q.2.2.val ≤ would.val.length ∧ q.2.1.val.length ≤ q.2.2.val ∧
      (held.val.length + would.val.length ≤ Usize.max →
        q.1.val.length ≤ held.val.length + q.2.2.val ∧
        ((would.val.map effectOfKernel).zipIdx.drop q.2.2.val).foldl
          (Calculus.Authority.wouldStep (said.val.map saidOf)) (after' base q.1 q.2.1) =
        (would.val.map effectOfKernel).zipIdx.foldl
          (Calculus.Authority.wouldStep (said.val.map saidOf)) base))
  · rintro ⟨h, dr, i⟩ ⟨hle, hdl, inv⟩
    unfold native.authority.decide.permit_loop1.body
    dsimp only at hle hdl inv ⊢
    split
    · have hil : i.val < would.val.length := by scalar_tac
      step as ⟨e, he⟩
      step with authority_strongest_implements as ⟨d0, hds0⟩
      step with authority_barred_implements as ⟨d, hds⟩
      have hz : i.val < (would.val.map effectOfKernel).zipIdx.length := by simpa using hil
      have hcons : (would.val.map effectOfKernel).zipIdx.drop i.val =
          (effectOfKernel e, i.val) :: (would.val.map effectOfKernel).zipIdx.drop (i.val + 1) := by
        rw [List.drop_eq_getElem_cons hz]
        congr 1
        simp [List.getElem_zipIdx, he]
      rw [hcons, List.foldl_cons] at inv
      have found : decidedOf d =
          Calculus.Authority.found (said.val.map saidOf) (effectOfKernel e) := by
        rw [hds, hds0]; rfl
      have hdw : (Calculus.Authority.found (said.val.map saidOf) (effectOfKernel e)).word
          = decisionOf d.word := by rw [← found]; rfl
      have hdb : (Calculus.Authority.found (said.val.map saidOf) (effectOfKernel e)).by_
          = byOf d.by := by rw [← found]; rfl
      cases hdc : d.word
      · simp only
        split
        · step as ⟨h1, hh1⟩
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
          intro room
          obtain ⟨hh, eq⟩ := inv room
          have : Calculus.Authority.wouldStep (said.val.map saidOf) (after' base h dr)
              (effectOfKernel e, i.val) = after' base h1 dr := by
            unfold Calculus.Authority.wouldStep
            simp only [hdw, hdb, hdc, decisionOf]
            simp [after', hh1, authorityNamedOf]
          rw [this] at eq
          exact ⟨by simp [hh1, hj]; omega, by simpa [hj] using eq⟩
        · rename_i full
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
          intro room
          have := (inv room).1
          exact absurd (show h.val.length < Usize.max by omega) (by scalar_tac)
      · simp only
        step as ⟨dr1, hdr⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by simp [hdr, hj]; omega, ?_, by scalar_tac⟩
        intro room
        obtain ⟨hh, eq⟩ := inv room
        have : Calculus.Authority.wouldStep (said.val.map saidOf) (after' base h dr)
            (effectOfKernel e, i.val) = after' base h dr1 := by
          unfold Calculus.Authority.wouldStep
          simp only [hdw, hdb, hdc, decisionOf]
          simp [after', hdr, authorityNamedOf]
        rw [this] at eq
        exact ⟨by scalar_tac, by simpa [hj] using eq⟩
      · simp only [bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
        intro room
        obtain ⟨hh, eq⟩ := inv room
        have : Calculus.Authority.wouldStep (said.val.map saidOf) (after' base h dr)
            (effectOfKernel e, i.val) = after' base h dr := by
          unfold Calculus.Authority.wouldStep
          simp only [hdw, hdc, decisionOf]
        rw [this] at eq
        exact ⟨by scalar_tac, by simpa [hj] using eq⟩
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simp only [WP.spec_ok]
      exact fun room => by simpa using (inv room).2
  · have : after' base held (alloc.vec.Vec.new native.authority.decide.Named) = base := by
      cases base; simp_all [after']
    simp [this]

/-- The decision about a call, for every list and every call whose effects
can all be named. -/
theorem authority_permit_implements (said : Slice native.authority.Said)
    (must would : Slice native.authority.Effect) (p m : Bool) :
    native.authority.decide.permit said must would p m ⦃ r =>
      must.val.length + would.val.length ≤ Usize.max → permittedOf r = Calculus.Authority.permit (said.val.map saidOf)
        (must.val.map effectOfKernel) (would.val.map effectOfKernel) p m ⦄ := by
  unfold native.authority.decide.permit
  step with authority_must_loop_spec as ⟨w, held, asks, refused, h0, hlen⟩
  step with authority_would_loop_spec said would held (sofar w held asks refused) rfl rfl
    as ⟨held1, dropped, h1⟩
  intro room
  unfold Calculus.Authority.permit
  rw [← h0, ← h1 (by omega)]
  rfl

/-! ## A session yes to a run past the sandbox (#1351) -/

def bindOf (b : native.authority.again.Bind) : Calculus.Authority.Bind :=
  { path := b.path.val.map (·.val), write := b.write }

def runOf (r : native.authority.again.Run) : Calculus.Authority.Run :=
  { words := r.words.val.map (·.val), folder := r.folder.val.map (·.val)
    network := r.network, binds := r.binds.val.map bindOf }

/-- Two lists differ nowhere from `i` on exactly when what is left of them is
the same. -/
theorem authority_same_words_spec (a b : Slice U64) :
    native.authority.again.same_words a b ⦃ r =>
      r = decide (a.val.map (·.val) = b.val.map (·.val)) ⦄ := by
  unfold native.authority.again.same_words
  have ha : (Slice.len a).val = a.val.length := by simp [Slice.len]
  have hb : (Slice.len b).val = b.val.length := by simp [Slice.len]
  by_cases hl : Slice.len a = Slice.len b
  swap
  · have : a.val.length ≠ b.val.length := fun h => hl (by scalar_tac)
    have ne : a.val.map (·.val) ≠ b.val.map (·.val) := fun h => this (by
      simpa using congrArg List.length h)
    simp [hl, ne, WP.spec_ok]
  · have len : a.val.length = b.val.length := by
      have h2 : (Slice.len a).val = (Slice.len b).val := by rw [hl]
      omega
    simp only [hl, bne_self_eq_false, Bool.false_eq_true, ite_false]
    unfold native.authority.again.same_words_loop
    apply loop.spec_decr_nat (fun p : Bool × Usize => a.val.length - p.2.val)
      (fun p : Bool × Usize => p.2.val ≤ a.val.length ∧
        p.1 = decide ((a.val.take p.2.val).map (·.val) = (b.val.take p.2.val).map (·.val)))
    · rintro ⟨same, i⟩ ⟨hi, inv⟩
      dsimp only at hi inv
      unfold native.authority.again.same_words_loop.body
      dsimp only
      by_cases hlt : i < Slice.len a
      · have hia : i.val < a.val.length := by scalar_tac
        have hib : i.val < b.val.length := by omega
        simp only [hlt, ite_true]
        step as ⟨x, hx⟩
        step as ⟨y, hy⟩
        have next : decide ((a.val.take (i.val + 1)).map (·.val)
              = (b.val.take (i.val + 1)).map (·.val))
            = (same && decide (x.val = y.val)) := by
          rw [List.take_succ_eq_append_getElem hia, List.take_succ_eq_append_getElem hib,
            List.map_append, List.map_append, inv, ← hx, ← hy, ← Bool.decide_and]
          apply decide_eq_decide.mpr
          constructor
          · intro h
            obtain ⟨h1, h2⟩ := List.append_inj h (by simp; omega)
            exact ⟨h1, by simpa using h2⟩
          · rintro ⟨h1, h2⟩
            simp [h1, h2]
        by_cases hne : x = y
        · simp only [hne, bne_self_eq_false, Bool.false_eq_true, ite_false, bind_tc_ok]
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hj, next, hne]; simp
        · have hv : x.val ≠ y.val := fun h => hne (by scalar_tac)
          have hb' : (x != y) = true := by simp [hne]
          simp only [hb', ite_true, bind_tc_ok]
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hj, next]; simp [hv]
      · have he : i.val = a.val.length := by scalar_tac
        simp only [hlt, ite_false, WP.spec_ok]
        rw [inv, he, List.take_length, len, List.take_length]
    · simp

theorem authority_same_bind_spec (a b : native.authority.again.Bind) :
    native.authority.again.same_bind a b ⦃ r => r = decide (bindOf a = bindOf b) ⦄ := by
  unfold native.authority.again.same_bind
  step with authority_same_words_spec as ⟨path, hp⟩
  have eq : (bindOf a = bindOf b) ↔
      (a.path.val.map (·.val) = b.path.val.map (·.val) ∧ a.write = b.write) := by
    simp [bindOf]
  have hp' : path = decide (a.path.val.map (·.val) = b.path.val.map (·.val)) := by
    simpa [alloc.vec.Vec.deref] using hp
  by_cases h : a.path.val.map (·.val) = b.path.val.map (·.val)
  · have : path = true := by simp [hp', h]
    simp [this, WP.spec_ok, decide_eq_decide.mpr eq, h]
  · have : path = false := by simp [hp', h]
    simp [this, WP.spec_ok, decide_eq_decide.mpr eq, h]

theorem authority_same_binds_spec (a b : Slice native.authority.again.Bind) :
    native.authority.again.same_binds a b ⦃ r =>
      r = decide (a.val.map bindOf = b.val.map bindOf) ⦄ := by
  unfold native.authority.again.same_binds
  have ha : (Slice.len a).val = a.val.length := by simp [Slice.len]
  have hb : (Slice.len b).val = b.val.length := by simp [Slice.len]
  by_cases hl : Slice.len a = Slice.len b
  swap
  · have : a.val.length ≠ b.val.length := fun h => hl (by scalar_tac)
    have ne : a.val.map bindOf ≠ b.val.map bindOf := fun h => this (by
      simpa using congrArg List.length h)
    simp [hl, ne, WP.spec_ok]
  · have len : a.val.length = b.val.length := by
      have h2 : (Slice.len a).val = (Slice.len b).val := by rw [hl]
      omega
    simp only [hl, bne_self_eq_false, Bool.false_eq_true, ite_false]
    unfold native.authority.again.same_binds_loop
    apply loop.spec_decr_nat (fun p : Bool × Usize => a.val.length - p.2.val)
      (fun p : Bool × Usize => p.2.val ≤ a.val.length ∧
        p.1 = decide ((a.val.take p.2.val).map bindOf = (b.val.take p.2.val).map bindOf))
    · rintro ⟨same, i⟩ ⟨hi, inv⟩
      dsimp only at hi inv
      unfold native.authority.again.same_binds_loop.body
      dsimp only
      by_cases hlt : i < Slice.len a
      · have hia : i.val < a.val.length := by scalar_tac
        have hib : i.val < b.val.length := by omega
        simp only [hlt, ite_true]
        step as ⟨x, hx⟩
        step as ⟨y, hy⟩
        step with authority_same_bind_spec as ⟨one, ho⟩
        have next : decide ((a.val.take (i.val + 1)).map bindOf
              = (b.val.take (i.val + 1)).map bindOf)
            = (same && decide (bindOf x = bindOf y)) := by
          rw [List.take_succ_eq_append_getElem hia, List.take_succ_eq_append_getElem hib,
            List.map_append, List.map_append, inv, ← hx, ← hy, ← Bool.decide_and]
          apply decide_eq_decide.mpr
          constructor
          · intro h
            obtain ⟨h1, h2⟩ := List.append_inj h (by simp; omega)
            exact ⟨h1, by simpa using h2⟩
          · rintro ⟨h1, h2⟩
            simp [h1, h2]
        by_cases h : bindOf x = bindOf y
        · have : one = true := by simp [ho, h]
          simp only [this, ite_true, bind_tc_ok]
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hj, next]; simp [h]
        · have : one = false := by simp [ho, h]
          simp only [this, Bool.false_eq_true, ite_false, bind_tc_ok]
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hj, next]; simp [h]
      · have he : i.val = a.val.length := by scalar_tac
        simp only [hlt, ite_false, WP.spec_ok]
        rw [inv, he, List.take_length, len, List.take_length]
    · simp

theorem authority_same_run_implements (shown now : native.authority.again.Run) :
    native.authority.again.same_run shown now ⦃ r =>
      r = Calculus.Authority.sameRun (runOf shown) (runOf now) ⦄ := by
  unfold native.authority.again.same_run
  step with authority_same_words_spec as ⟨b, hb⟩
  have hb' : b = decide ((runOf shown).words = (runOf now).words) := by
    rw [hb]; exact decide_eq_decide.mpr (by simp [runOf, alloc.vec.Vec.deref])
  unfold Calculus.Authority.sameRun
  rw [← hb']
  cases b
  · simp [WP.spec_ok]
  · simp only [ite_true, Bool.true_and]
    step with authority_same_words_spec as ⟨b1, h1⟩
    have h1' : b1 = decide ((runOf shown).folder = (runOf now).folder) := by
      rw [h1]; exact decide_eq_decide.mpr (by simp [runOf, alloc.vec.Vec.deref])
    rw [← h1']
    cases b1
    · simp [WP.spec_ok]
    · simp only [ite_true, Bool.true_and]
      have hn : (runOf shown).network = shown.network := rfl
      have hm : (runOf now).network = now.network := rfl
      by_cases h : shown.network = now.network
      · simp only [h, ite_true, hn, hm, decide_true, Bool.true_and]
        refine WP.spec_mono (authority_same_binds_spec _ _) (fun r hr => ?_)
        rw [hr]; exact decide_eq_decide.mpr (by simp [runOf, alloc.vec.Vec.deref])
      · simp [h, hn, hm, WP.spec_ok]

/-- A session yes says of the later call what the model says. -/
theorem authority_again_implements (request : U64) (shown now : native.authority.again.Run)
    (e : native.authority.Effect) :
    native.authority.again.again request shown now e ⦃ r =>
      r.map saidOf = Calculus.Authority.again request.val (runOf shown) (runOf now)
        (effectOfKernel e) ⦄ := by
  unfold native.authority.again.again Calculus.Authority.again
  have hact : (effectOfKernel e).act = actOfKernel e.act := rfl
  have hfar : (effectOfKernel e).far
      = Calculus.Authority.far (actOfKernel e.act) (authorityPlaceOf e.«at») := rfl
  have whole : ({ e with act := e.act } : native.authority.Effect) = e := by cases e; rfl
  have arm : (match e.act with
        | native.authority.Act.Read => ok (native.authority.Act.Read, false)
        | native.authority.Act.Write => ok (native.authority.Act.Write, false)
        | native.authority.Act.Run => ok (native.authority.Act.Run, true)
        | native.authority.Act.Reach => ok (native.authority.Act.Reach, false)
        | native.authority.Act.Fetch => ok (native.authority.Act.Fetch, false)
        | native.authority.Act.Send => ok (native.authority.Act.Send, false)
        | native.authority.Act.Commit => ok (native.authority.Act.Commit, false)
        | native.authority.Act.Push => ok (native.authority.Act.Push, false)
        | native.authority.Act.Publish => ok (native.authority.Act.Publish, false)
        | native.authority.Act.Deliver => ok (native.authority.Act.Deliver, false)
        | native.authority.Act.Report => ok (native.authority.Act.Report, false)
        | native.authority.Act.Kb => ok (native.authority.Act.Kb, false)
        | native.authority.Act.Gate => ok (native.authority.Act.Gate, false)
        | native.authority.Act.Plan => ok (native.authority.Act.Plan, false)
        | native.authority.Act.Skill => ok (native.authority.Act.Skill, false)
        | native.authority.Act.Spawn => ok (native.authority.Act.Spawn, false)
        | native.authority.Act.Mail => ok (native.authority.Act.Mail, false)
        | native.authority.Act.Ask => ok (native.authority.Act.Ask, false) :
          Result (native.authority.Act × Bool))
      ⦃ p => p = (e.act, decide (actOfKernel e.act = .run)) ⦄ := by
    cases e.act <;> simp [WP.spec_ok, actOfKernel]
  refine WP.spec_bind arm (fun p hp => ?_)
  subst hp
  try dsimp only
  by_cases hr : e.act = .Run
  swap
  · have : actOfKernel e.act ≠ .run := by
      intro c; apply hr
      cases h : e.act <;> simp [h, actOfKernel] at c ⊢
    have no : decide ((effectOfKernel e).act = .run) = false := by simp [hact, this]
    have no' : decide (actOfKernel e.act = .run) = false := by simp [this]
    simp only [no', Bool.false_eq_true, ite_false, no, Bool.false_and]
    refine WP.spec_bind (Pₘ := fun free => free = false) (by simp) (fun free hf => ?_)
    subst hf
    simp
  · have hrun : (effectOfKernel e).act = .run := by rw [hact, hr]; rfl
    have yes : decide (actOfKernel e.act = .run) = true := by simp [hr, actOfKernel]
    simp only [yes, ite_true, hrun, decide_true, Bool.true_and]
    have g : Calculus.Authority.Far.guarded.rank = 4 := rfl
    refine WP.spec_bind (Pₘ := fun free =>
        free = decide ((effectOfKernel e).far.rank = Calculus.Authority.Far.guarded.rank)) ?_
      (fun free hf => ?_)
    · simp only [ite_true]
      step with authority_far_implements as ⟨f, hf⟩
      step with authority_rank_implements as ⟨i, hi⟩
      step with authority_rank_implements as ⟨i1, hi1⟩
      have far : (effectOfKernel e).far = farOf f := by rw [hfar, hf, hr]
      have g' : i1.val = Calculus.Authority.Far.guarded.rank := by simpa [farOf] using hi1
      simp only [far, ← hi, ← g']
      apply decide_eq_decide.mpr
      constructor
      · intro h; rw [h]
      · intro h; scalar_tac
    · rw [← hf]
      cases free
      · simp [WP.spec_ok]
      · simp only [ite_true, Bool.true_and]
        step with authority_same_run_implements as ⟨b1, h1⟩
        rw [← h1]
        cases b1
        · simp [WP.spec_ok]
        · simp only [ite_true]
          refine WP.spec_mono (authority_answer_implements request e none) (fun r hr => ?_)
          simpa using hr

def bindsNoStartOf : native.authority.binds.NoStart → Calculus.Authority.NoStart
  | .NotHeld => .notHeld
  | .Uncontained => .uncontained

def bindsStartOf : native.authority.binds.Start → Calculus.Authority.Start
  | .Free => .free
  | .Contained w n bs => .contained w n (bs.val.map bindOf)
  | .Refused r => .refused (bindsNoStartOf r)

/-- Copying a slice of words produces the same list of numbers. -/
theorem authority_copy_words_loop_spec (words : Slice U64) (out : alloc.vec.Vec U64) (i : Usize)
    (hi : i.val ≤ words.val.length)
    (hout : out.val = words.val.take i.val) :
    native.authority.binds.copy_words_loop words out i ⦃ r =>
      r.val = words.val ⦄ := by
  unfold native.authority.binds.copy_words_loop
  apply loop.spec_decr_nat
    (fun s : alloc.vec.Vec U64 × Usize => words.val.length - s.2.val)
    (fun s : alloc.vec.Vec U64 × Usize => s.2.val ≤ words.val.length ∧
      s.1.val = words.val.take s.2.val)
  · rintro ⟨acc, idx⟩ ⟨hidx, hacc⟩
    dsimp only at hidx hacc
    unfold native.authority.binds.copy_words_loop.body
    dsimp only
    split
    · have hil : idx.val < words.val.length := by scalar_tac
      step as ⟨w, hw⟩
      step as ⟨acc1, hacc1⟩
      step as ⟨idx1, hidx1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hacc1, hacc, hidx1, List.take_succ_eq_append_getElem hil, hw]
    · have hlen : idx.val = words.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hacc, hlen, List.take_length]
  · exact ⟨hi, hout⟩

/-- Copying a slice of words preserves it exactly. -/
theorem authority_copy_words_spec (words : Slice U64) :
    native.authority.binds.copy_words words ⦃ r => r.val = words.val ⦄ := by
  unfold native.authority.binds.copy_words
  exact authority_copy_words_loop_spec words (alloc.vec.Vec.new U64) 0#usize (by simp) (by simp)

/-- `folder_bind` implements `Calculus.Authority.folderBind`. -/
theorem authority_folder_bind_spec (e : native.authority.Effect) :
    native.authority.binds.folder_bind e ⦃ r =>
      r.map bindOf = Calculus.Authority.folderBind (effectOfKernel e) ⦄ := by
  unfold native.authority.binds.folder_bind Calculus.Authority.folderBind
  rcases e with ⟨act, pl, nm, call⟩
  cases pl with
  | Tree => simp [WP.spec_ok, effectOfKernel, authorityPlaceOf]
  | Reserved => simp [WP.spec_ok, effectOfKernel, authorityPlaceOf]
  | Beyond =>
    simp only [Std.bind_ok, ↓reduceIte, effectOfKernel, authorityPlaceOf, true_or]
    cases act <;> try (simp [WP.spec_ok, actOfKernel]; done)
    · step with authority_copy_words_spec as ⟨v, hv⟩
      simp [bindOf, actOfKernel, hv, alloc.vec.Vec.deref]
    · step with authority_copy_words_spec as ⟨v, hv⟩
      simp [bindOf, actOfKernel, hv, alloc.vec.Vec.deref]
  | Guarded =>
    simp only [Std.bind_ok, ↓reduceIte, effectOfKernel, authorityPlaceOf, or_true]
    cases act <;> try (simp [WP.spec_ok, actOfKernel]; done)
    · step with authority_copy_words_spec as ⟨v, hv⟩
      simp [bindOf, actOfKernel, hv, alloc.vec.Vec.deref]
    · step with authority_copy_words_spec as ⟨v, hv⟩
      simp [bindOf, actOfKernel, hv, alloc.vec.Vec.deref]

/-- The loop of `binds` computes the four flags and the folder binds over the
prefix of held effects. -/
theorem authority_binds_loop_spec (held : Slice native.authority.Effect) :
    native.authority.binds.binds_loop held false false false false
      (alloc.vec.Vec.new native.authority.again.Bind) 0#usize ⦃ r =>
      let es := held.val.map effectOfKernel
      r.1 = es.any (fun e => decide (e.act = .run ∨ e.act = .gate)) ∧
      r.2.1 = es.any (fun e => decide (e.act = .run ∧ e.place = .guarded)) ∧
      r.2.2.1 = es.any (fun e => decide (e.act = .write ∧ e.place = .tree)) ∧
      r.2.2.2.1 = es.any (fun e => decide (e.act = .reach)) ∧
      r.2.2.2.2.val.map bindOf = es.filterMap Calculus.Authority.folderBind ⦄ := by
  unfold native.authority.binds.binds_loop
  let pref := fun n => (held.val.map effectOfKernel).take n
  let pRun : Calculus.Authority.Effect → Bool :=
    fun x => decide (x.act = .run ∨ x.act = .gate)
  let pFree : Calculus.Authority.Effect → Bool :=
    fun x => decide (x.act = .run ∧ x.place = .guarded)
  let pWrite : Calculus.Authority.Effect → Bool :=
    fun x => decide (x.act = .write ∧ x.place = .tree)
  let pNet : Calculus.Authority.Effect → Bool :=
    fun x => decide (x.act = .reach)
  let inv : Bool × Bool × Bool × Bool × alloc.vec.Vec native.authority.again.Bind × Usize → Prop :=
    fun s =>
      let n := s.2.2.2.2.2.val
      n ≤ held.val.length ∧
      s.2.2.2.2.1.val.length ≤ n ∧
      s.1 = (pref n).any pRun ∧
      s.2.1 = (pref n).any pFree ∧
      s.2.2.1 = (pref n).any pWrite ∧
      s.2.2.2.1 = (pref n).any pNet ∧
      s.2.2.2.2.1.val.map bindOf = (pref n).filterMap Calculus.Authority.folderBind
  apply loop.spec_decr_nat
    (fun s : Bool × Bool × Bool × Bool × alloc.vec.Vec native.authority.again.Bind × Usize =>
      held.val.length - s.2.2.2.2.2.val)
    inv
  · rintro ⟨cr, fr, wr, nw, fs, idx⟩ ⟨hidx, hfl, hcr, hfr, hwr, hnw, hfs⟩
    dsimp only at hidx hfl hcr hfr hwr hnw hfs
    unfold native.authority.binds.binds_loop.body
    dsimp only
    split
    · have hil : idx.val < held.val.length := by scalar_tac
      have hil' : idx.val < (held.val.map effectOfKernel).length := by simpa using hil
      step as ⟨e, he⟩
      have hstep : pref (idx.val + 1) = pref idx.val ++ [effectOfKernel e] := by
        simp only [pref, List.take_succ_eq_append_getElem hil', List.getElem_map, he]
      rcases e with ⟨act, pl, nm, call⟩
      refine WP.spec_bind (Pₘ := fun p =>
        p.1 = (cr || pRun (effectOfKernel ⟨act, pl, nm, call⟩)) ∧
        p.2.1 = (fr || pFree (effectOfKernel ⟨act, pl, nm, call⟩)) ∧
        p.2.2.1 = (wr || pWrite (effectOfKernel ⟨act, pl, nm, call⟩)) ∧
        p.2.2.2.1 = (nw || pNet (effectOfKernel ⟨act, pl, nm, call⟩)) ∧
        p.2.2.2.2.1 = act ∧ p.2.2.2.2.2 = pl) ?_ ?_
      · cases act <;> cases pl <;>
          simp [WP.spec_ok, Std.bind_ok, pRun, pFree, pWrite, pNet, effectOfKernel, actOfKernel, authorityPlaceOf]
      · rintro ⟨cr1, fr1, wr1, nw1, a, a1⟩ ⟨h1, h2, h3, h4, ha, ha1⟩
        dsimp only at h1 h2 h3 h4 ha ha1
        subst ha ha1
        step with authority_folder_bind_spec as ⟨o, ho⟩
        cases o with
        | none =>
          simp only [Option.map_none] at ho
          simp only [Std.bind_ok]
          step as ⟨idx1, hidx1⟩
          refine ⟨⟨by scalar_tac, by scalar_tac, ?_, ?_, ?_, ?_, ?_⟩, by scalar_tac⟩
          · rw [hidx1, hstep, List.any_append, ← hcr]; simpa using h1
          · rw [hidx1, hstep, List.any_append, ← hfr]; simpa using h2
          · rw [hidx1, hstep, List.any_append, ← hwr]; simpa using h3
          · rw [hidx1, hstep, List.any_append, ← hnw]; simpa using h4
          · rw [hidx1, hstep, List.filterMap_append, ← hfs]; simp [← ho]
        | some b =>
          simp only [Option.map_some] at ho
          have hroom : fs.val.length < Usize.max := by scalar_tac
          step as ⟨fs1, hfs1⟩
          step as ⟨idx1, hidx1⟩
          refine ⟨⟨by scalar_tac, ?_, ?_, ?_, ?_, ?_, ?_⟩, by scalar_tac⟩
          · rw [hfs1, List.length_append, hidx1]; simp; omega
          · rw [hidx1, hstep, List.any_append, ← hcr]; simpa using h1
          · rw [hidx1, hstep, List.any_append, ← hfr]; simpa using h2
          · rw [hidx1, hstep, List.any_append, ← hwr]; simpa using h3
          · rw [hidx1, hstep, List.any_append, ← hnw]; simpa using h4
          · rw [hidx1, hstep, List.filterMap_append, hfs1, List.map_append, hfs]; simp [← ho]
    · have hlen : idx.val = held.val.length := by scalar_tac
      have hall : pref idx.val = held.val.map effectOfKernel := by
        simp [pref, hlen]
      simp only [WP.spec_ok]
      rw [← hall]
      exact ⟨hcr, hfr, hwr, hnw, hfs⟩
  · simp [inv, pref]

/-- Starting a command from its held effects implements `Calculus.Authority.binds`. -/
theorem authority_binds_implements (held : Slice native.authority.Effect) (contained : guard.Fact) :
    native.authority.binds.binds held contained ⦃ s =>
      bindsStartOf s = Calculus.Authority.binds (held.val.map effectOfKernel) (factTri contained) ⦄ := by
  unfold native.authority.binds.binds Calculus.Authority.binds
  step with authority_binds_loop_spec as ⟨cr, fr, wr, nw, fs, hcr, hfr, hwr, hnw, hfs⟩
  rw [← hcr, ← hfr, ← hwr, ← hnw, ← hfs]
  cases fr
  · cases cr
    · simp [WP.spec_ok, bindsStartOf, bindsNoStartOf]
    · cases contained <;> simp [WP.spec_ok, bindsStartOf, bindsNoStartOf, factTri]
  · simp [WP.spec_ok, bindsStartOf]

end Writfold.Core.Conform
