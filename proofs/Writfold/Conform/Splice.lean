import Calculus.Splice
import Extracted.WritfoldCore.Native.Splice
import Writfold.Bytes

/-!
# One exact edit (#455)

`native::splice::apply` implements `Calculus.Splice.apply` at the host's
bound `Usize.max`, for every text, needle, replacement, read and
generation: the occurrence search (`occurs`, `locate`), the freshness of
the read (`fresh`) and the three copies that build the result (`copy`) are
each specified here and used by `apply_implements`. Reading the file,
hashing it, keeping the write generation and writing the result are the
host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

open Calculus.Splice (OccursAt hits)

/-- The comparison loop from position `i`, given that the needle fits and
agrees before `i`. -/
theorem splice_occurs_loop_spec (text before : Slice U8) (at0 i : Usize)
    (hfit : at0.val + before.val.length ≤ text.val.length) (hi : i.val ≤ before.val.length)
    (hpre : ∀ k, k < i.val → text.val[at0.val + k]? = before.val[k]?) :
    native.splice.occurs_loop text before at0 i ⦃ b =>
      b = decide (OccursAt text.val before.val at0.val) ⦄ := by
  unfold native.splice.occurs_loop
  apply loop.spec_decr_nat (fun i : Usize => before.val.length - i.val)
    (fun i : Usize => i.val ≤ before.val.length ∧
      ∀ k, k < i.val → text.val[at0.val + k]? = before.val[k]?)
  · rintro i ⟨hi, hpre⟩
    unfold native.splice.occurs_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < before.val.length := by scalar_tac
      step as ⟨j, hj⟩
      step as ⟨x, hx⟩
      step as ⟨y, hy⟩
      split
      · rename_i hne
        simp only [WP.spec_ok]
        symm
        rw [decide_eq_false_iff_not]
        rintro ⟨_, hk⟩
        rw [bne_iff_ne] at hne
        apply hne
        have h := hk i.val hil
        rw [List.getElem?_eq_getElem (by scalar_tac), List.getElem?_eq_getElem (by scalar_tac)] at h
        simp only [Option.some.injEq] at h
        rw [hx, hy]
        simp only [hj, h]
      · rename_i heq
        rw [bne_iff_ne, not_not] at heq
        step as ⟨i', hi'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro k hk
        by_cases hki : k < i.val
        · exact hpre k hki
        · have : k = i.val := by scalar_tac
          subst this
          rw [List.getElem?_eq_getElem (by scalar_tac), List.getElem?_eq_getElem (by scalar_tac)]
          simp only [Option.some.injEq]
          have hjv : j.val = at0.val + i.val := by scalar_tac
          simp only [← hjv]
          rw [← hx, ← hy, heq]
    · simp only [WP.spec_ok]
      symm
      rw [decide_eq_true_eq]
      refine ⟨hfit, fun k hk => hpre k (by scalar_tac)⟩
  · exact ⟨hi, hpre⟩

/-- `occurs` is exactly the calculus's `OccursAt`. -/
theorem splice_occurs_spec (text before : Slice U8) (at0 : Usize) :
    native.splice.occurs text before at0 ⦃ b =>
      b = decide (OccursAt text.val before.val at0.val) ⦄ := by
  unfold native.splice.occurs
  dsimp only
  split
  · rename_i hgt
    simp only [WP.spec_ok]
    symm
    rw [decide_eq_false_iff_not]
    rintro ⟨h, _⟩
    simp only [Slice.len] at hgt
    scalar_tac
  · step as ⟨r, hr⟩
    split
    · rename_i hgt
      simp only [WP.spec_ok]
      symm
      rw [decide_eq_false_iff_not]
      rintro ⟨h, _⟩
      scalar_tac
    · apply splice_occurs_loop_spec
      · scalar_tac
      · simp
      · intro k hk; simp at hk

/-- The positions below `n`, in order, where the needle occurs. -/
def hitsBelow (text before : List U8) (n : Nat) : List Nat :=
  (List.range n).filter (fun i => decide (OccursAt text before i))

theorem hitsBelow_succ (text before : List U8) (n : Nat) :
    hitsBelow text before (n + 1) =
      hitsBelow text before n ++ (if OccursAt text before n then [n] else []) := by
  unfold hitsBelow
  rw [List.range_succ, List.filter_append]
  by_cases h : OccursAt text before n <;> simp [h]

/-- The hits are those below `n`, then those from `n` on. -/
theorem hits_split (text before : List U8) (n : Nat) (hn : n ≤ text.length) :
    hits text before = hitsBelow text before n ++
      (List.range' n (text.length - n)).filter (fun i => decide (OccursAt text before i)) := by
  unfold hits hitsBelow
  rw [List.range_eq_range', List.range_eq_range', ← List.filter_append]
  congr 1
  have := @List.range'_append 0 n (text.length - n) 1
  simp only [Nat.zero_add, Nat.one_mul] at this
  rw [this, Nat.add_sub_cancel' hn]

/-- What `locate` says of a list of hits. -/
def foundOf (l : List Nat) : native.splice.Hits → Prop
  | .Absent => l = []
  | .One a => l = [a.val]
  | .Many => ∃ a b rest, l = a :: b :: rest

theorem splice_locate_spec (text before : Slice U8) :
    native.splice.locate text before ⦃ r => foundOf (hits text.val before.val) r ⦄ := by
  unfold native.splice.locate native.splice.locate_loop
  apply loop.spec_decr_nat (fun p : native.splice.Hits × Usize => text.val.length - p.2.val)
    (fun p : native.splice.Hits × Usize => p.2.val ≤ text.val.length ∧
      match p.1 with
      | .Absent => hitsBelow text.val before.val p.2.val = []
      | .One a => hitsBelow text.val before.val p.2.val = [a.val]
      | .Many => False)
  · rintro ⟨first, i⟩ ⟨hi, hf⟩
    unfold native.splice.locate_loop.body
    dsimp only at hf ⊢
    split
    · rename_i hlt
      have hil : i.val < text.val.length := by scalar_tac
      step with splice_occurs_spec as ⟨b, hb⟩
      have hs := hitsBelow_succ text.val before.val i.val
      split
      · rename_i hbt
        rw [hbt, eq_comm, decide_eq_true_eq] at hb
        simp only [hb, ite_true] at hs
        cases first with
        | Absent =>
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          have : j.val = i.val + 1 := by scalar_tac
          simp only [this, hs, hf, List.nil_append]
        | One a =>
          simp only [WP.spec_ok, foundOf]
          rw [hits_split text.val before.val (i.val + 1) (by omega), hs, hf]
          exact ⟨a.val, i.val, _, rfl⟩
        | Many => exact hf.elim
      · rename_i hbf
        have hn : ¬ OccursAt text.val before.val i.val := by
          intro h; apply hbf; rw [hb]; simp [h]
        simp only [hn, ite_false, List.append_nil] at hs
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have : j.val = i.val + 1 := by scalar_tac
        cases first <;> simp_all
    · have hie : i.val = text.val.length := by scalar_tac
      have hall : hits text.val before.val = hitsBelow text.val before.val i.val := by
        rw [hits_split text.val before.val i.val (by omega), hie]; simp
      simp only [WP.spec_ok]
      cases first <;> simp_all [foundOf]
  · simp [hitsBelow]

/-- The copy loop: `out` then `src[from..to]`, clamped to `src`, given room
for every byte (`apply`'s size check), so the full-vector stop never
fires. -/
theorem splice_copy_spec (out : alloc.vec.Vec U8) (src : Slice U8) (fr upto : Usize)
    (hcap : out.val.length + (src.val.length - fr.val) ≤ Usize.max) :
    native.splice.copy out src fr upto ⦃ r =>
      r.val = out.val ++ (src.val.drop fr.val).take (upto.val - fr.val) ⦄ := by
  unfold native.splice.copy native.splice.copy_loop
  have hmax : core.num.Usize.MAX.val = Usize.max := UScalar.ofNatCore_val_eq _
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec U8 × Usize => src.val.length + 1 - p.2.val)
    (fun p : alloc.vec.Vec U8 × Usize => fr.val ≤ p.2.val ∧
      (p.2.val ≤ upto.val ∨ p.2.val = fr.val) ∧ (p.2.val ≤ src.val.length ∨ p.2.val = fr.val) ∧
      p.1.val = out.val ++ (src.val.drop fr.val).take (p.2.val - fr.val))
  · rintro ⟨o, i⟩ ⟨hfi, hto, hsrc, ho⟩
    unfold native.splice.copy_loop.body
    dsimp only at hfi hto hsrc ho ⊢
    split
    · rename_i hlt
      split
      · rename_i hls
        have hil : i.val < src.val.length := by scalar_tac
        have hlen : o.val.length < Usize.max := by
          rw [ho]; simp only [List.length_append, List.length_take, List.length_drop]
          omega
        split
        · step as ⟨x, hx⟩
          apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hlen)
          intro o' ho'
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
          have hj' : j.val - fr.val = (i.val - fr.val) + 1 := by scalar_tac
          rw [ho', ho, hj', List.append_assoc]
          congr 1
          rw [List.take_add_one, List.getElem?_drop, Nat.add_sub_cancel' hfi,
            List.getElem?_eq_getElem hil, hx]
          rfl
        · rename_i hfull
          exfalso; apply hfull
          simp only [alloc.vec.Vec.len] at *
          scalar_tac
      · rename_i hge
        simp only [WP.spec_ok]
        rw [ho]
        congr 1
        rw [List.take_of_length_le (by simp; scalar_tac), List.take_of_length_le (by
          simp only [List.length_drop]; rcases hto with h | h <;> rcases hsrc with h' | h' <;> scalar_tac)]
    · rename_i hge
      simp only [WP.spec_ok]
      rw [ho]
      have : i.val - fr.val = upto.val - fr.val := by
        rcases hto with h | h <;> scalar_tac
      rw [this]
  · refine ⟨le_refl _, Or.inr rfl, Or.inr rfl, by simp⟩

/-- `copy` never fails, for every input: it stops at a full vector. -/
theorem splice_copy_total (out : alloc.vec.Vec U8) (src : Slice U8) (fr upto : Usize) :
    native.splice.copy out src fr upto ⦃ _ => True ⦄ := by
  unfold native.splice.copy native.splice.copy_loop
  have hmax : core.num.Usize.MAX.val = Usize.max := UScalar.ofNatCore_val_eq _
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec U8 × Usize => src.val.length + 1 - p.2.val)
    (fun _ : alloc.vec.Vec U8 × Usize => True)
  · rintro ⟨o, i⟩ -
    unfold native.splice.copy_loop.body
    dsimp only
    split
    · split
      · split
        · rename_i _ hls hroom
          step as ⟨x, hx⟩
          have hlen : o.val.length < Usize.max := by
            simp only [alloc.vec.Vec.len] at hroom; scalar_tac
          apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hlen)
          intro o' _
          step as ⟨j, hj⟩
          first | exact ⟨trivial, by scalar_tac⟩ | scalar_tac
        · simp
      · simp
    · simp
  · trivial

def balkOf : native.splice.Balk → Calculus.Splice.Balk
  | .Unread => .unread
  | .Stale => .stale
  | .Empty => .empty
  | .Size => .size
  | .Absent => .absent
  | .Ambiguous => .ambiguous
  | .Outside => .outside
  | .Nothing => .nothing

theorem splice_fresh_spec (seen : Option (Slice U8)) (sg : U64) (now : Slice U8) (g : U64) :
    native.splice.fresh seen sg now g ⦃ r =>
      r.map balkOf = Calculus.Splice.fresh (seen.map (·.val)) sg.val now.val g.val ⦄ := by
  unfold native.splice.fresh
  cases seen with
  | none => simp [Calculus.Splice.fresh, balkOf]
  | some d =>
    simp only [Calculus.Splice.fresh, Option.map_some]
    step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
    split
    · rename_i h
      have : d.val = [] := by simpa [h, Slice.length] using he.symm
      simp [WP.spec_ok, balkOf, this]
    · rename_i h
      have hd : d.val ≠ [] := by intro h'; apply h; simpa [Slice.length, h'] using he
      step with core.slice.Slice.is_empty_spec as ⟨e', he'⟩
      split
      · rename_i h2
        have : now.val = [] := by simpa [h2, Slice.length] using he'.symm
        simp [WP.spec_ok, balkOf, this]
      · rename_i h2
        have hn : now.val ≠ [] := by intro h'; apply h2; simpa [Slice.length, h'] using he'
        step with same_spec as ⟨s, hs⟩
        split
        · rename_i hst
          have hdn : d.val = now.val := hs.mp hst
          split
          · rename_i hg
            rw [bne_iff_ne] at hg
            have : sg.val ≠ g.val := fun h => hg (UScalar.eq_of_val_eq h)
            simp [WP.spec_ok, balkOf, this]
          · rename_i hg
            rw [bne_iff_ne, not_not] at hg
            simp [WP.spec_ok, hd, hn, hdn, hg]
        · rename_i hst
          have : d.val ≠ now.val := fun h => hst (hs.mpr h)
          simp [WP.spec_ok, balkOf, this]

def spliceOf : native.splice.Splice → Calculus.Splice.Outcome U8
  | .Applied v => .applied v.val
  | .Refused b => .refused (balkOf b)

/-- The edit kernel implements the calculus at the host's bound. -/
theorem apply_implements (text before after : Slice U8) (seen : Option (Slice U8)) (sg : U64)
    (now : Slice U8) (g : U64) :
    native.splice.apply text before after seen sg now g ⦃ r =>
      spliceOf r = Calculus.Splice.apply Usize.max text.val before.val after.val
        (seen.map (·.val)) sg.val now.val g.val ⦄ := by
  unfold native.splice.apply
  step with splice_fresh_spec as ⟨o, ho⟩
  unfold Calculus.Splice.apply
  cases o with
  | some why =>
    simp only [Option.map_some] at ho
    simp [← ho, WP.spec_ok, spliceOf]
  | none =>
    simp only [Option.map_none] at ho
    simp only [← ho]
    step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
    split
    · rename_i h
      have : before.val = [] := by simpa [h, Slice.length] using he.symm
      simp [WP.spec_ok, spliceOf, balkOf, this]
    · rename_i h
      have hb : before.val ≠ [] := by intro h'; apply h; simpa [Slice.length, h'] using he
      simp only [hb, ite_false]
      have htl : text.val.length ≤ Usize.max := by scalar_tac
      step as ⟨m, hm⟩
      have hmax : core.num.Usize.MAX.val = Usize.max := UScalar.ofNatCore_val_eq _
      have hmv : m.val = Usize.max - text.val.length := by scalar_tac
      split
      · rename_i hgt
        have : after.val.length > Usize.max - text.val.length := by scalar_tac
        simp [WP.spec_ok, spliceOf, balkOf, this]
      · rename_i hgt
        have hfit : ¬ after.val.length > Usize.max - text.val.length := by scalar_tac
        simp only [hfit, ite_false]
        step with splice_locate_spec as ⟨f, hf⟩
        cases f with
        | Absent => simp [foundOf] at hf; simp [WP.spec_ok, spliceOf, balkOf, hf]
        | Many =>
          obtain ⟨a, b, rest, hab⟩ := hf
          simp [WP.spec_ok, spliceOf, balkOf, hab]
        | One at0 =>
          simp only [foundOf] at hf
          have hm : at0.val ∈ hits text.val before.val := by rw [hf]; simp
          have ⟨⟨hfits, _⟩, _⟩ := Calculus.Splice.mem_hits.mp hm
          step with splice_copy_spec as ⟨o1, ho1⟩
          have hl1 : o1.val.length = at0.val := by rw [ho1]; simp; scalar_tac
          step with splice_copy_spec as ⟨o2, ho2⟩
          have hl2 : o2.val.length = at0.val + after.val.length := by rw [ho2]; simp; scalar_tac
          step as ⟨k, hk⟩
          step with splice_copy_spec as ⟨o3, ho3⟩
          simp only [WP.spec_ok, spliceOf, hf]
          rw [ho3, ho2, ho1, hk]
          simp [List.take_of_length_le, List.append_assoc]

end Writfold.Core.Conform
