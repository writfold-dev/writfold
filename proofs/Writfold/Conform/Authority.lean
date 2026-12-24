import Calculus.Authority
import Extracted.WritfoldCore.Native.Authority
import Extracted.WritfoldCore.Native.Authority.Decide
import Writfold.Conform.Approval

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
  | .Call c => .call c.val

def authorityScopeOf (s : native.authority.Scope) : Calculus.Authority.Scope :=
  ⟨s.act.map actOfKernel, farOf s.lo, farOf s.hi, nameOf s.name⟩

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
    simp_all [WP.spec_ok, saidOf, saidWordOf, byOf, approvalModeOf, farOf,
      Calculus.Authority.mode, Calculus.Authority.modeHi]

/-- The operator's answer as a statement. -/
theorem authority_answer_implements (request : U64) (e : native.authority.Effect)
    (session : Option native.authority.Scope) :
    native.authority.answer request e session ⦃ r =>
      saidOf r = Calculus.Authority.answer request.val (effectOfKernel e)
        (session.map authorityScopeOf) ⦄ := by
  unfold native.authority.answer
  rcases session with _ | s
  · simp [WP.spec_ok, saidOf, saidWordOf, byOf, authorityScopeOf, nameOf, farOf, effectOfKernel,
      Calculus.Authority.answer]
  · simp only
    step with authority_clip_implements as ⟨c, hc⟩
    simp [saidOf, saidWordOf, byOf, Calculus.Authority.answer, hc, farOf]

theorem authority_holds_loop_spec (acts : Slice native.authority.Act) (a : native.authority.Act) :
    native.authority.holds_loop acts a false 0#usize ⦃ r =>
      r = decide (actOfKernel a ∈ acts.val.map actOfKernel) ⦄ := by
  unfold native.authority.holds_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => acts.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 || decide (actOfKernel a ∈ (acts.val.map actOfKernel).drop p.2.val)) =
      decide (actOfKernel a ∈ acts.val.map actOfKernel))
  · rintro ⟨c, i⟩ inv
    unfold native.authority.holds_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < acts.val.length := by scalar_tac
      step as ⟨x, hx⟩
      step with authority_number_implements as ⟨m, hm⟩
      step with authority_number_implements as ⟨n, hn⟩
      have hmn := authority_number_same x a m n hm hn
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hx, List.map_cons,
        List.map_drop] at inv
      split
      · rename_i h
        have hs : actOfKernel x = actOfKernel a := hmn.1 h
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj, hs] using inv
      · rename_i h
        have hs : ¬ actOfKernel a = actOfKernel x := fun e => h (hmn.2 e.symm)
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj, hs] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- What one missing act is said as. -/
def lacked (a : Calculus.Authority.Act) : Calculus.Authority.Said :=
  ⟨.no, .parent, Calculus.Authority.across (some a) .within .reserved⟩

theorem authority_attenuate_loop_spec (lacks : Slice native.authority.Act)
    (h : lacks.val.length < Usize.max) :
    native.authority.attenuate_loop lacks (alloc.vec.Vec.new native.authority.Said) 0#usize
      ⦃ r => r.val.map saidOf = (lacks.val.map actOfKernel).map lacked ∧
        r.val.length = lacks.val.length ⦄ := by
  unfold native.authority.attenuate_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec native.authority.Said × Usize => lacks.val.length - p.2.val)
    (fun p : alloc.vec.Vec native.authority.Said × Usize =>
      p.2.val ≤ lacks.val.length ∧ p.1.val.length = p.2.val ∧
      p.1.val.map saidOf = ((lacks.val.take p.2.val).map actOfKernel).map lacked)
  · rintro ⟨v, i⟩ ⟨hle, hlen, inv⟩
    unfold native.authority.attenuate_loop.body
    dsimp only at hle hlen inv ⊢
    split
    · have hil : i.val < lacks.val.length := by scalar_tac
      step as ⟨x, hx⟩
      step with authority_across_implements as ⟨s, hs⟩
      step as ⟨v1, hv1⟩
      step as ⟨j, hj⟩
      refine ⟨by scalar_tac, by simp [hv1, hlen, hj], ?_, by scalar_tac⟩
      rw [hv1, hj, List.take_succ_eq_append_getElem hil, ← hx]
      simp [inv, saidOf, saidWordOf, byOf, lacked, hs, farOf]
    · have he : i.val = lacks.val.length := by scalar_tac
      rw [he, List.take_length] at inv
      simp [WP.spec_ok, inv, hlen, he]
  · simp

/-- A child's missing rights as statements, for every list that leaves room
for one more. -/
theorem authority_attenuate_implements (lacks : Slice native.authority.Act)
    (h : lacks.val.length < Usize.max) :
    native.authority.attenuate lacks ⦃ r =>
      r.val.map saidOf = Calculus.Authority.attenuate (lacks.val.map actOfKernel) ⦄ := by
  unfold native.authority.attenuate
  step with authority_attenuate_loop_spec as ⟨v, hv, hl⟩
  unfold native.authority.holds
  step with authority_holds_loop_spec as ⟨w, hw⟩
  step with authority_holds_loop_spec as ⟨n, hn⟩
  have hw' : w = decide (Calculus.Authority.Act.write ∈ lacks.val.map actOfKernel) := hw
  have hn' : n = decide (Calculus.Authority.Act.reach ∈ lacks.val.map actOfKernel) := hn
  have base : (lacks.val.map actOfKernel).map lacked =
      (lacks.val.map actOfKernel).map (fun a =>
        (⟨.no, .parent, Calculus.Authority.across (some a) .within .reserved⟩ :
          Calculus.Authority.Said)) := rfl
  unfold Calculus.Authority.attenuate
  rw [← base, ← hv]
  have either : (w || n) = true ↔
      (Calculus.Authority.Act.write ∈ lacks.val.map actOfKernel ∨
        Calculus.Authority.Act.reach ∈ lacks.val.map actOfKernel) := by
    rw [hw', hn']; simp
  have room : v.val.length < Usize.max := by omega
  cases w <;> cases n <;> simp only [Bool.false_eq_true, ↓reduceIte]
  case false.false =>
    rw [if_neg (fun h => by simpa using either.2 h)]
    simp [WP.spec_ok]
  all_goals
    rw [if_pos (either.1 rfl)]
    step with authority_across_implements as ⟨s, hs⟩
    step as ⟨v1, hv1⟩
    simp [hv1, saidOf, saidWordOf, byOf, hs, farOf, actOfKernel]

/-! ## The decision -/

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
        let b ← native.authority.decide.about s.act e.act
        if b
        then
          let i ← native.authority.rank s.lo
          if i <= reach
          then
            let i1 ← native.authority.rank s.hi
            if reach <= i1
            then ok named
            else ok false
          else ok false
        else ok false) ⦃ b => b = Calculus.Authority.covers (authorityScopeOf s) (effectOfKernel e) ⦄ := by
    intro X hX
    step with hX as ⟨named, hn⟩
    step with authority_about_implements as ⟨b, hb⟩
    have hb' : Calculus.Authority.covers (authorityScopeOf s) (effectOfKernel e) =
        (b && decide ((authorityScopeOf s).lo.rank ≤ (effectOfKernel e).far.rank) &&
          decide ((effectOfKernel e).far.rank ≤ (authorityScopeOf s).hi.rank) && named) := by
      rw [hn, hb]; unfold Calculus.Authority.covers authorityScopeOf effectOfKernel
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
          simp [WP.spec_ok, h1, h2]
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
    unfold native.authority.decide.none_of
    apply WP.spec_mono (authority_none_of_loop_spec _ _)
    intro n h
    simpa [authorityScopeOf, hn, nameOf, Calculus.Authority.named, effectOfKernel, listOf,
      alloc.vec.Vec.deref] using h
  | Call c =>
    simp only [WP.spec_ok, authorityScopeOf, hn, nameOf, Calculus.Authority.named, effectOfKernel]
    by_cases h : c = e.call
    · simp [h]
    · have : c.val ≠ e.call.val := fun x => h (UScalar.eq_of_val_eq x)
      simp [h, this]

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

/-- The decision about one effect, for every list of statements. -/
@[step]
theorem authority_decide_implements (said : Slice native.authority.Said)
    (e : native.authority.Effect) (p m : Bool) :
    native.authority.decide.decide said e p m ⦃ d =>
      decidedOf d = Calculus.Authority.decide' (said.val.map saidOf) (effectOfKernel e) p m ⦄ := by
  unfold native.authority.decide.decide
  step with authority_strongest_implements as ⟨d, hd⟩
  apply WP.spec_mono (authority_settled_implements d p m)
  intro r hr
  unfold Calculus.Authority.decide'
  rw [← hd]; exact hr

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
    (hd : base.dropped = []) (room : held.val.length + would.val.length ≤ Usize.max) :
    native.authority.decide.permit_loop1 said would held
      (alloc.vec.Vec.new native.authority.decide.Named) 0#usize
      ⦃ r => after' base r.1 r.2 =
        (would.val.map effectOfKernel).zipIdx.foldl
          (Calculus.Authority.wouldStep (said.val.map saidOf)) base ⦄ := by
  unfold native.authority.decide.permit_loop1
  apply loop.spec_decr_nat
    (fun q : alloc.vec.Vec native.authority.decide.Named ×
      alloc.vec.Vec native.authority.decide.Named × Usize => would.val.length - q.2.2.val)
    (fun q : alloc.vec.Vec native.authority.decide.Named ×
      alloc.vec.Vec native.authority.decide.Named × Usize =>
      q.2.2.val ≤ would.val.length ∧ q.1.val.length ≤ held.val.length + q.2.2.val ∧
      q.2.1.val.length ≤ q.2.2.val ∧
      ((would.val.map effectOfKernel).zipIdx.drop q.2.2.val).foldl
        (Calculus.Authority.wouldStep (said.val.map saidOf)) (after' base q.1 q.2.1) =
      (would.val.map effectOfKernel).zipIdx.foldl
        (Calculus.Authority.wouldStep (said.val.map saidOf)) base)
  · rintro ⟨h, dr, i⟩ ⟨hle, hh, hdl, inv⟩
    unfold native.authority.decide.permit_loop1.body
    dsimp only at hle hh hdl inv ⊢
    split
    · have hil : i.val < would.val.length := by scalar_tac
      step as ⟨e, he⟩
      step with authority_strongest_implements as ⟨d, hds⟩
      have hz : i.val < (would.val.map effectOfKernel).zipIdx.length := by simpa using hil
      have hcons : (would.val.map effectOfKernel).zipIdx.drop i.val =
          (effectOfKernel e, i.val) :: (would.val.map effectOfKernel).zipIdx.drop (i.val + 1) := by
        rw [List.drop_eq_getElem_cons hz]
        congr 1
        simp [List.getElem_zipIdx, he]
      rw [hcons, List.foldl_cons] at inv
      have hdw : (Calculus.Authority.strongest (said.val.map saidOf) (effectOfKernel e)).word
          = decisionOf d.word := by rw [← hds]; rfl
      have hdb : (Calculus.Authority.strongest (said.val.map saidOf) (effectOfKernel e)).by_
          = byOf d.by := by rw [← hds]; rfl
      cases hdc : d.word
      · simp only
        step as ⟨h1, hh1⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by simp [hh1, hj]; omega, by scalar_tac, ?_, by scalar_tac⟩
        have : Calculus.Authority.wouldStep (said.val.map saidOf) (after' base h dr)
            (effectOfKernel e, i.val) = after' base h1 dr := by
          unfold Calculus.Authority.wouldStep
          simp only [hdw, hdb, hdc, decisionOf]
          simp [after', hh1, authorityNamedOf]
        rw [this] at inv
        simpa [hj] using inv
      · simp only
        step as ⟨dr1, hdr⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by scalar_tac, by simp [hdr, hj]; omega, ?_, by scalar_tac⟩
        have : Calculus.Authority.wouldStep (said.val.map saidOf) (after' base h dr)
            (effectOfKernel e, i.val) = after' base h dr1 := by
          unfold Calculus.Authority.wouldStep
          simp only [hdw, hdb, hdc, decisionOf]
          simp [after', hdr, authorityNamedOf]
        rw [this] at inv
        simpa [hj] using inv
      · simp only [bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
        have : Calculus.Authority.wouldStep (said.val.map saidOf) (after' base h dr)
            (effectOfKernel e, i.val) = after' base h dr := by
          unfold Calculus.Authority.wouldStep
          simp only [hdw, hdc, decisionOf]
        rw [this] at inv
        simpa [hj] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · have : after' base held (alloc.vec.Vec.new native.authority.decide.Named) = base := by
      cases base; simp_all [after']
    simp [this]

/-- The decision about a call, for every list and every call whose effects
can all be named. -/
theorem authority_permit_implements (said : Slice native.authority.Said)
    (must would : Slice native.authority.Effect) (p m : Bool)
    (room : must.val.length + would.val.length ≤ Usize.max) :
    native.authority.decide.permit said must would p m ⦃ r =>
      permittedOf r = Calculus.Authority.permit (said.val.map saidOf)
        (must.val.map effectOfKernel) (would.val.map effectOfKernel) p m ⦄ := by
  unfold native.authority.decide.permit
  step with authority_must_loop_spec as ⟨w, held, asks, refused, h0, hlen⟩
  step with authority_would_loop_spec said would held (sofar w held asks refused) rfl rfl
    (by omega) as ⟨held1, dropped, h1⟩
  unfold Calculus.Authority.permit
  rw [← h0, ← h1]
  rfl

end Writfold.Core.Conform
