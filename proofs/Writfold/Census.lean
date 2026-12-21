import Extracted.WritfoldCore.Census
import Calculus.Census

/-!
# The census of hook sites (#708)

Theorems over the Aeneas translation of `writfold_core::census`
(`docs/rfcs/2026-12-19-site-census.md`): the marks a session left, the marks
they imply, and the holes.

- `same_spec`, `implied_by_spec`: equality of marks, and the implication table.
- `has_spec`: a mark is among the marks exactly when some mark is it.
- `implied_spec`: the implied marks are the session start (when any mark is
  present) and what the table says of each present mark, each once.
- `holes_spec`: the holes are the implied marks no present mark covers, each
  once.

A session's length is below `Usize.max - 1` (`hlen`): a list that long is
not held in memory.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Census

/-- The calculus's kind. -/
def kindOf : census.Kind → Calculus.Census.Kind
  | .Site => .site
  | .Pre => .pre
  | .Post => .post

/-- The calculus's mark. -/
def markOf (m : census.Mark) : Calculus.Census.Mark := ⟨kindOf m.kind, m.id.val⟩

theorem same_spec (a b : census.Mark) :
    census.same a b ⦃ r => r = true ↔ markOf a = markOf b ⦄ := by
  unfold census.same
  rcases a with ⟨ka, ia⟩
  rcases b with ⟨kb, ib⟩
  cases ka <;> cases kb <;>
    simp [WP.spec_ok, markOf, kindOf, UScalar.eq_equiv, Calculus.Census.Mark.mk.injEq]

/-- The implication table. -/
theorem implied_by_spec (p : census.Mark) :
    census.implied_by p ⦃ r => r.map markOf = Calculus.Census.impliedBy (markOf p) ⦄ := by
  unfold census.implied_by
  rcases p with ⟨k, i⟩
  cases k
  · simp only [markOf, kindOf]
    split
    · rename_i h
      have : i.val = 2 := by
        simp only [census.SITE_POST_COMPACT] at h; scalar_tac
      simp [WP.spec_ok, this, Calculus.Census.impliedBy, markOf, kindOf, census.SITE_PRE_COMPACT]
    · rename_i h
      split
      · rename_i h2
        have : i.val = 4 := by
          simp only [census.SITE_SUBAGENT_STOP] at h2; scalar_tac
        simp [WP.spec_ok, this, Calculus.Census.impliedBy, markOf, kindOf,
          census.SITE_SUBAGENT_START]
      · rename_i h2
        have h2' : i.val ≠ 2 := by
          intro e; apply h; simp only [census.SITE_POST_COMPACT]; scalar_tac
        have h4' : i.val ≠ 4 := by
          intro e; apply h2; simp only [census.SITE_SUBAGENT_STOP]; scalar_tac
        have : ∀ n : Nat, n ≠ 2 → n ≠ 4 →
            Calculus.Census.impliedBy ⟨.site, n⟩ = none := by
          intro n a b
          unfold Calculus.Census.impliedBy
          split <;> simp_all
        simp [WP.spec_ok, this _ h2' h4']
  · simp [WP.spec_ok, Calculus.Census.impliedBy, markOf, kindOf]
  · simp [WP.spec_ok, Calculus.Census.impliedBy, markOf, kindOf]

theorem vec_deref_val {γ : Type} (v : alloc.vec.Vec γ) : (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref, Slice.from_val]

/-- Some mark of the list is `m`. -/
def hasB (marks : List census.Mark) (m : census.Mark) : Bool :=
  marks.any fun x => decide (markOf x = markOf m)

theorem has_loop_spec (marks : Slice census.Mark) (m : census.Mark) (i : Usize)
    (hi : i.val ≤ marks.val.length)
    (hno : ∀ j (hj : j < marks.val.length), j < i.val → markOf marks.val[j] ≠ markOf m) :
    census.has_loop marks m i ⦃ r => r = hasB marks.val m ⦄ := by
  unfold census.has_loop
  apply loop.spec_decr_nat (fun i : Usize => marks.val.length - i.val)
    (fun i : Usize => i.val ≤ marks.val.length ∧
      ∀ j (hj : j < marks.val.length), j < i.val → markOf marks.val[j] ≠ markOf m)
  · intro i ⟨hi, hno⟩
    unfold census.has_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ x, hx ⟩
      step with same_spec as ⟨ b, hb ⟩
      split
      · rename_i hbt
        simp only [WP.spec_ok]
        symm
        simp only [hasB, List.any_eq_true, decide_eq_true_eq]
        refine ⟨x, by rw [hx]; exact List.getElem_mem _, ?_⟩
        exact hb.mp hbt
      · rename_i hbf
        step as ⟨ i2, hi2 ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hji
        by_cases hje : j = i.val
        · subst hje
          intro hc
          apply hbf
          apply hb.mpr
          rw [hx]; exact hc
        · exact hno j hj (by scalar_tac)
    · rename_i hge
      simp only [WP.spec_ok]
      symm
      simp only [hasB, List.any_eq_false, decide_eq_true_eq]
      intro x hx
      obtain ⟨j, hj, he⟩ := List.getElem_of_mem hx
      subst he
      exact hno j hj (by scalar_tac)
  · exact ⟨hi, hno⟩

/-- `has` says whether a mark is among the marks. -/
theorem has_spec (marks : Slice census.Mark) (m : census.Mark) :
    census.has marks m ⦃ r => r = true ↔ markOf m ∈ marks.val.map markOf ⦄ := by
  unfold census.has
  apply WP.spec_mono (has_loop_spec marks m 0#usize (by simp) (fun j _ hj => by simp at hj))
  intro r hr
  rw [hr]
  simp only [hasB, List.any_eq_true, decide_eq_true_eq, List.mem_map]


open Calculus.Census (impliedPrefix impliedBy sessionStart) in
theorem implied_loop_spec (present : Slice census.Mark) (out : alloc.vec.Vec census.Mark) (i : Usize)
    (hlen : present.val.length < Usize.max) (hi : i.val ≤ present.val.length)
    (hmem : ∀ m, m ∈ out.val.map markOf ↔
      (present.val ≠ [] ∧ m = sessionStart) ∨ m ∈ impliedPrefix (present.val.map markOf) i.val)
    (hnd : (out.val.map markOf).Nodup) (hout : out.val.length ≤ 1 + i.val) :
    census.implied_loop present out i ⦃ r =>
      (∀ m, m ∈ r.val.map markOf ↔
        (present.val ≠ [] ∧ m = sessionStart) ∨
          m ∈ impliedPrefix (present.val.map markOf) present.val.length) ∧
      (r.val.map markOf).Nodup ⦄ := by
  unfold census.implied_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec census.Mark × Usize => present.val.length - p.2.val)
    (fun p : alloc.vec.Vec census.Mark × Usize =>
      p.2.val ≤ present.val.length ∧
      (∀ m, m ∈ p.1.val.map markOf ↔
        (present.val ≠ [] ∧ m = sessionStart) ∨ m ∈ impliedPrefix (present.val.map markOf) p.2.val) ∧
      (p.1.val.map markOf).Nodup ∧ p.1.val.length ≤ 1 + p.2.val)
  · intro ⟨out, i⟩ ⟨hi, hmem, hnd, hout⟩
    dsimp only at hi hmem hnd hout
    unfold census.implied_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < present.val.length := by scalar_tac
      step as ⟨ x, hx ⟩
      step with implied_by_spec as ⟨ o, ho ⟩
      have hstep : impliedPrefix (present.val.map markOf) (i.val + 1) =
          impliedPrefix (present.val.map markOf) i.val ++ (impliedBy (markOf x)).toList := by
        unfold impliedPrefix
        rw [List.take_succ, List.filterMap_append]
        have hx' : (present.val.map markOf)[i.val]? = some (markOf x) := by
          simp [List.getElem?_map, List.getElem?_eq_getElem hil, hx]
        rw [hx']
        simp only [Option.toList, List.filterMap_cons, List.filterMap_nil]
        rcases h : impliedBy (markOf x) with _ | v <;> simp
      cases o with
      | none =>
        simp only [Option.map_none] at ho
        have hn : impliedBy (markOf x) = none := ho.symm
        simp only
        step as ⟨ i2, hi2 ⟩
        have hi2' : i2.val = i.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, hnd, by scalar_tac, by scalar_tac⟩
        intro m
        rw [hmem m, hi2', hstep, hn]; simp
      | some mark =>
        simp only [Option.map_some] at ho
        have hs : impliedBy (markOf x) = some (markOf mark) := ho.symm
        simp only
        step with has_spec as ⟨ b, hb ⟩
        split
        · rename_i hbt
          step as ⟨ i2, hi2 ⟩
          have hi2' : i2.val = i.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, hnd, by scalar_tac, by scalar_tac⟩
          intro m
          rw [hmem m, hi2', hstep, hs]
          have hin : markOf mark ∈ out.val.map markOf := by
            rw [vec_deref_val] at hb
            exact hb.mp hbt
          have := (hmem (markOf mark)).mp hin
          simp only [Option.toList, List.mem_append, List.mem_singleton]
          constructor
          · rintro (h | h)
            · exact Or.inl h
            · exact Or.inr (Or.inl h)
          · rintro (h | h | h)
            · exact Or.inl h
            · exact Or.inr h
            · subst h; exact this
        · rename_i hbf
          have hnin : markOf mark ∉ out.val.map markOf := by
            rw [vec_deref_val] at hb
            intro h; exact hbf (hb.mpr h)
          have hmax : out.val.length < Usize.max := by scalar_tac
          apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hmax)
          intro out1 hout1
          step as ⟨ i2, hi2 ⟩
          have hi2' : i2.val = i.val + 1 := by scalar_tac
          refine ⟨by scalar_tac, ?_, ?_, by scalar_tac, by scalar_tac⟩
          · intro m
            rw [hout1, hi2', hstep, hs]
            simp only [List.map_append, List.map_cons, List.map_nil, List.mem_append,
              List.mem_singleton, Option.toList]
            rw [hmem m]
            constructor
            · rintro ((h | h) | h)
              · exact Or.inl h
              · exact Or.inr (Or.inl h)
              · exact Or.inr (Or.inr h)
            · rintro (h | h | h)
              · exact Or.inl (Or.inl h)
              · exact Or.inl (Or.inr h)
              · exact Or.inr h
          · rw [hout1]
            simp only [List.map_append, List.map_cons, List.map_nil]
            exact List.Nodup.append hnd (List.nodup_singleton _) (by simpa using hnin)
    · rename_i hge
      have : i.val = present.val.length := by scalar_tac
      simp only [WP.spec_ok]
      subst_vars
      exact ⟨by simpa [this] using hmem, hnd⟩
  · exact ⟨hi, hmem, hnd, hout⟩


/-- A slice's length is the maximum exactly when it is not below it. -/
theorem len_is_max_iff {α : Type} (s : Slice α) :
    Slice.len s = core.num.Usize.MAX ↔ ¬ s.val.length < Usize.max := by
  have hv : (Slice.len s).val = s.val.length := by simp [Slice.len]
  have hmax : core.num.Usize.MAX.val = Usize.max := UScalar.ofNatCore_val_eq _
  have hle : s.val.length ≤ Usize.max := s.property
  constructor
  · intro h
    have := congrArg (fun x => x.val) h
    simp only [hv, hmax] at this
    omega
  · intro h
    apply UScalar.eq_of_val_eq
    rw [hv, hmax]
    omega


open Calculus.Census (sessionStart) in
/-- The implied marks are those of `Calculus.Census.implied`, each once. -/
theorem implied_spec (present : Slice census.Mark) (hlen : present.val.length < Usize.max) :
    census.implied present ⦃ r =>
      (∀ m, m ∈ r.val.map markOf ↔ m ∈ Calculus.Census.implied (present.val.map markOf)) ∧
        (r.val.map markOf).Nodup ⦄ := by
  unfold census.implied
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  split
  · rename_i het
    have : present.val = [] := by
      have := he.mp het; simpa [Slice.len, List.length_eq_zero_iff] using this
    simp [WP.spec_ok, this, alloc.vec.Vec.new, Calculus.Census.implied]
  · rename_i hef
    have hne : present.val ≠ [] := by
      intro h0; apply hef; apply he.mpr; simp [Slice.len, h0]
    have hnm : ¬ (Slice.len present = core.num.Usize.MAX) := fun h =>
      (len_is_max_iff present).mp h hlen
    simp only [hnm, if_false]
    have hmax : (alloc.vec.Vec.new census.Mark).val.length < Usize.max := by
      simp [alloc.vec.Vec.new]; scalar_tac
    apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hmax)
    intro out hout
    apply WP.spec_mono (implied_loop_spec present out 0#usize hlen (by simp) ?_ ?_ ?_)
    · intro r ⟨hm, hn⟩
      refine ⟨fun m => ?_, hn⟩
      rw [hm m, Calculus.Census.mem_implied]
      simp [hne]
    · intro m
      rw [hout]
      simp [alloc.vec.Vec.new, Calculus.Census.impliedPrefix, markOf, kindOf, hne,
        Calculus.Census.sessionStart, census.SITE_SESSION_START, eq_comm]
    · rw [hout]; simp [alloc.vec.Vec.new]
    · rw [hout]; simp [alloc.vec.Vec.new]

theorem holes_loop_spec (present : Slice census.Mark) (listed out : alloc.vec.Vec census.Mark)
    (i : Usize) (hi : i.val ≤ listed.val.length)
    (hnl : (listed.val.map markOf).Nodup)
    (hmem : ∀ m, m ∈ out.val.map markOf ↔
      m ∈ (listed.val.take i.val).map markOf ∧ m ∉ present.val.map markOf)
    (hnd : (out.val.map markOf).Nodup) (hout : out.val.length ≤ i.val) :
    census.holes_loop present listed out i ⦃ r =>
      (∀ m, m ∈ r.val.map markOf ↔ m ∈ listed.val.map markOf ∧ m ∉ present.val.map markOf) ∧
        (r.val.map markOf).Nodup ⦄ := by
  unfold census.holes_loop
  apply loop.spec_decr_nat (fun p : alloc.vec.Vec census.Mark × Usize => listed.val.length - p.2.val)
    (fun p : alloc.vec.Vec census.Mark × Usize =>
      p.2.val ≤ listed.val.length ∧
      (∀ m, m ∈ p.1.val.map markOf ↔
        m ∈ (listed.val.take p.2.val).map markOf ∧ m ∉ present.val.map markOf) ∧
      (p.1.val.map markOf).Nodup ∧ p.1.val.length ≤ p.2.val)
  · intro ⟨out, i⟩ ⟨hi, hmem, hnd, hout⟩
    dsimp only at hi hmem hnd hout
    unfold census.holes_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < listed.val.length := by
        simp only [alloc.vec.Vec.len] at hlt; scalar_tac
      step as ⟨ x, hx ⟩
      step with has_spec as ⟨ b, hb ⟩
      have htake : (listed.val.take (i.val + 1)).map markOf =
          (listed.val.take i.val).map markOf ++ [markOf x] := by
        rw [List.take_succ, List.map_append]
        simp [List.getElem?_eq_getElem hil, hx]
      split
      · rename_i hbt
        step as ⟨ i2, hi2 ⟩
        have hi2' : i2.val = i.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, hnd, by scalar_tac, by scalar_tac⟩
        intro m
        rw [hmem m, hi2', htake]
        have hin : markOf x ∈ present.val.map markOf := hb.mp hbt
        simp only [List.mem_append, List.mem_singleton]
        constructor
        · rintro ⟨h, h2⟩; exact ⟨Or.inl h, h2⟩
        · rintro ⟨h | h, h2⟩
          · exact ⟨h, h2⟩
          · subst h; exact absurd hin h2
      · rename_i hbf
        have hnin : markOf x ∉ present.val.map markOf := fun h => hbf (hb.mpr h)
        have hnx : markOf x ∉ out.val.map markOf := by
          intro h
          have := (hmem _).mp h
          have hlt' : markOf x ∈ (listed.val.take i.val).map markOf := this.1
          rw [List.mem_map] at hlt'
          obtain ⟨y, hy, hyx⟩ := hlt'
          obtain ⟨j, hj, hjy⟩ := List.getElem_of_mem hy
          have hjlt : j < i.val := by
            simp only [List.length_take] at hj; omega
          have hj2 : j < listed.val.length := by simp only [List.length_take] at hj; omega
          rw [List.getElem_take] at hjy
          have hxx := hnl
          rw [List.nodup_iff_injective_get] at hxx
          have heq : (⟨j, by simp [hj2]⟩ : Fin (listed.val.map markOf).length) =
              ⟨i.val, by simp [hil]⟩ := by
            apply hxx
            simp only [List.get_eq_getElem, List.getElem_map]
            rw [hjy, hyx, ← hx]
          have := congrArg Fin.val heq
          simp at this; omega
        have hmax : out.val.length < Usize.max := by scalar_tac
        apply WP.spec_bind (alloc.vec.Vec.push_spec _ _ hmax)
        intro out1 hout1
        step as ⟨ i2, hi2 ⟩
        have hi2' : i2.val = i.val + 1 := by scalar_tac
        refine ⟨by scalar_tac, ?_, ?_, by simp [hout1]; scalar_tac, by scalar_tac⟩
        · intro m
          rw [hout1, hi2', htake]
          simp only [List.map_append, List.map_cons, List.map_nil, List.mem_append,
            List.mem_singleton]
          rw [hmem m]
          constructor
          · rintro (⟨h, h2⟩ | h)
            · exact ⟨Or.inl h, h2⟩
            · subst h; exact ⟨Or.inr rfl, hnin⟩
          · rintro ⟨h | h, h2⟩
            · exact Or.inl ⟨h, h2⟩
            · subst h; exact Or.inr rfl
        · rw [hout1]
          simp only [List.map_append, List.map_cons, List.map_nil]
          exact List.Nodup.append hnd (List.nodup_singleton _) (by simpa using hnx)
    · rename_i hge
      have : i.val = listed.val.length := by simp only [alloc.vec.Vec.len] at hge; scalar_tac
      simp only [WP.spec_ok]
      refine ⟨fun m => ?_, hnd⟩
      rw [hmem m, this, List.take_length]
  · exact ⟨hi, hmem, hnd, hout⟩


/-- The holes: the implied marks no present mark covers, each once. -/
theorem holes_spec (present : Slice census.Mark) (hlen : present.val.length < Usize.max) :
    census.holes present ⦃ r =>
      (∀ m, m ∈ r.val.map markOf ↔ m ∈ Calculus.Census.holes (present.val.map markOf)) ∧
        (r.val.map markOf).Nodup ⦄ := by
  unfold census.holes
  step with implied_spec present hlen as ⟨ listed, hl, hln ⟩
  apply WP.spec_mono (holes_loop_spec present listed (alloc.vec.Vec.new census.Mark) 0#usize
    (by simp) hln ?_ (by simp [alloc.vec.Vec.new]) (by simp [alloc.vec.Vec.new]))
  · intro r ⟨hm, hn⟩
    refine ⟨fun m => ?_, hn⟩
    rw [hm m, Calculus.Census.holes_mem_iff, hl m]
  · intro m
    simp [alloc.vec.Vec.new]

/-- With the length at the maximum `implied` returns nothing. -/
theorem implied_at_max (present : Slice census.Mark) (h : ¬ present.val.length < Usize.max) :
    census.implied present ⦃ r => r = alloc.vec.Vec.new census.Mark ⦄ := by
  unfold census.implied
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  split
  · simp [WP.spec_ok]
  · have hnm := (len_is_max_iff present).mpr h
    simp [hnm, WP.spec_ok]

/-- `implied` never fails. -/
theorem implied_total (present : Slice census.Mark) : census.implied present ⦃ _ => True ⦄ := by
  by_cases h : present.val.length < Usize.max
  · exact WP.spec_mono (implied_spec present h) (fun _ _ => trivial)
  · exact WP.spec_mono (implied_at_max present h) (fun _ _ => trivial)

/-- `holes` never fails. -/
theorem holes_total (present : Slice census.Mark) : census.holes present ⦃ _ => True ⦄ := by
  by_cases h : present.val.length < Usize.max
  · exact WP.spec_mono (holes_spec present h) (fun _ _ => trivial)
  · unfold census.holes
    step with implied_at_max present h as ⟨ listed, hl ⟩
    subst hl
    apply WP.spec_mono (holes_loop_spec present (alloc.vec.Vec.new census.Mark)
      (alloc.vec.Vec.new census.Mark) 0#usize (by simp [alloc.vec.Vec.new]) (by simp [alloc.vec.Vec.new])
      (fun m => by simp [alloc.vec.Vec.new]) (by simp [alloc.vec.Vec.new]) (by simp [alloc.vec.Vec.new]))
    intro r _; trivial

/-- `has` never fails. -/
theorem has_total (marks : Slice census.Mark) (m : census.Mark) :
    census.has marks m ⦃ _ => True ⦄ :=
  WP.spec_mono (has_spec marks m) (fun _ _ => trivial)

end Writfold.Core.Census
