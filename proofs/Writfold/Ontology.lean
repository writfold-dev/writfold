import Extracted.WritfoldCore.Ontology
import Extracted.WritfoldCore.Ontology.Candidates
import Writfold.Account

/-!
# The vocabulary checker as kernels (#331)

Each function of `ontology` is its pure model over the translated types:
a count is `List.countP`, a search `List.any`, the climb up the parents a
recursion on the fuel, and a list of candidates is kept fault by fault
(`run`). `proofs/Writfold/Conform/Ontology.lean` carries the models through
an interning of names to `Calculus.Ontology.check`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Ontology

/-! ## Counts -/

theorem count_id_loop_spec (xs : Slice Usize) (x n i : Usize)
    (hi : i.val ≤ xs.val.length) (hn : n.val = (xs.val.take i.val).countP (· == x)) :
    ontology.search.count_id_loop xs x n i ⦃ r => r.val = xs.val.countP (· == x) ⦄ := by
  unfold ontology.search.count_id_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => xs.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = (xs.val.take p.2.val).countP (· == x))
  · rintro ⟨n, i⟩ ⟨hi, hn⟩
    unfold ontology.search.count_id_loop.body
    dsimp only at hi hn ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      have hc : (xs.val.take i.val).countP (· == x) ≤ i.val := by
        have := List.countP_le_length (p := (· == x)) (l := xs.val.take i.val)
        simp at this; omega
      step as ⟨y, hy⟩
      split
      · rename_i heq
        step as ⟨n1, hn1⟩
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn1, hn]
        simp [← hy, heq]
      · rename_i hne
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn]
        simp [← hy, hne]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hn, this, List.take_length]
  · exact ⟨hi, hn⟩

theorem count_id_spec (xs : Slice Usize) (x : Usize) :
    ontology.search.count_id xs x ⦃ r => r.val = xs.val.countP (· == x) ⦄ := by
  unfold ontology.search.count_id
  exact count_id_loop_spec xs x 0#usize 0#usize (by simp) (by simp)

/-- An edge as `count_pair` compares it. -/
def pairIs (a b : Usize) (p : Usize × Usize) : Bool := p.1 == a && p.2 == b

theorem count_pair_loop_spec (xs : Slice (Usize × Usize)) (a b n i : Usize)
    (hi : i.val ≤ xs.val.length) (hn : n.val = (xs.val.take i.val).countP (pairIs a b)) :
    ontology.search.count_pair_loop xs a b n i ⦃ r => r.val = xs.val.countP (pairIs a b) ⦄ := by
  unfold ontology.search.count_pair_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => xs.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = (xs.val.take p.2.val).countP (pairIs a b))
  · rintro ⟨n, i⟩ ⟨hi, hn⟩
    unfold ontology.search.count_pair_loop.body
    dsimp only at hi hn ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      have hc : (xs.val.take i.val).countP (pairIs a b) ≤ i.val := by
        have := List.countP_le_length (p := pairIs a b) (l := xs.val.take i.val)
        simp at this; omega
      step as ⟨y1, y2, hy⟩
      split
      · rename_i h1
        split
        · rename_i h2
          step as ⟨n1, hn1⟩
          step as ⟨i1, hi1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hi1, ht, List.countP_append, hn1, hn]
          simp [← hy, pairIs, h1, h2]
        · rename_i h2
          step as ⟨i1, hi1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hi1, ht, List.countP_append, hn]
          simp [← hy, pairIs, h2]
      · rename_i h1
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn]
        simp [← hy, pairIs, h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hn, this, List.take_length]
  · exact ⟨hi, hn⟩

theorem count_pair_spec (xs : Slice (Usize × Usize)) (a b : Usize) :
    ontology.search.count_pair xs a b ⦃ r => r.val = xs.val.countP (pairIs a b) ⦄ := by
  unfold ontology.search.count_pair
  exact count_pair_loop_spec xs a b 0#usize 0#usize (by simp) (by simp)

theorem count_keys_loop_spec (xs : Slice ontology.Field) (x n i : Usize)
    (hi : i.val ≤ xs.val.length) (hn : n.val = (xs.val.take i.val).countP (·.key == x)) :
    ontology.search.count_keys_loop xs x n i ⦃ r => r.val = xs.val.countP (·.key == x) ⦄ := by
  unfold ontology.search.count_keys_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => xs.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = (xs.val.take p.2.val).countP (·.key == x))
  · rintro ⟨n, i⟩ ⟨hi, hn⟩
    unfold ontology.search.count_keys_loop.body
    dsimp only at hi hn ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      have hc : (xs.val.take i.val).countP (·.key == x) ≤ i.val := by
        have := List.countP_le_length (p := (·.key == x)) (l := xs.val.take i.val)
        simp at this; omega
      step as ⟨y, hy⟩
      split
      · rename_i heq
        step as ⟨n1, hn1⟩
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn1, hn]
        simp [← hy, heq]
      · rename_i hne
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn]
        simp [← hy, hne]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hn, this, List.take_length]
  · exact ⟨hi, hn⟩

theorem count_keys_spec (xs : Slice ontology.Field) (x : Usize) :
    ontology.search.count_keys xs x ⦃ r => r.val = xs.val.countP (·.key == x) ⦄ := by
  unfold ontology.search.count_keys
  exact count_keys_loop_spec xs x 0#usize 0#usize (by simp) (by simp)

theorem count_kinds_loop_spec (v : ontology.Vocabulary) (x n i : Usize)
    (hi : i.val ≤ v.kinds.val.length)
    (hn : n.val = (v.kinds.val.take i.val).countP (·.name == x)) :
    ontology.search.count_kinds_loop v x n i ⦃ r =>
      r.val = v.kinds.val.countP (·.name == x) ⦄ := by
  unfold ontology.search.count_kinds_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => v.kinds.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ v.kinds.val.length ∧
      p.1.val = (v.kinds.val.take p.2.val).countP (·.name == x))
  · rintro ⟨n, i⟩ ⟨hi, hn⟩
    unfold ontology.search.count_kinds_loop.body
    dsimp only at hi hn ⊢
    split
    · rename_i hlt
      have hl : i.val < v.kinds.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      have hc : (v.kinds.val.take i.val).countP (·.name == x) ≤ i.val := by
        have := List.countP_le_length (p := (·.name == x)) (l := v.kinds.val.take i.val)
        simp at this; omega
      step as ⟨y, hy⟩
      split
      · rename_i heq
        step as ⟨n1, hn1⟩
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn1, hn]
        simp [← hy, heq]
      · rename_i hne
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn]
        simp [← hy, hne]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.kinds.val.length := by scalar_tac
      rw [hn, this, List.take_length]
  · exact ⟨hi, hn⟩

theorem count_kinds_spec (v : ontology.Vocabulary) (x : Usize) :
    ontology.search.count_kinds v x ⦃ r => r.val = v.kinds.val.countP (·.name == x) ⦄ := by
  unfold ontology.search.count_kinds
  exact count_kinds_loop_spec v x 0#usize 0#usize (by simp) (by simp)

theorem count_relations_loop_spec (v : ontology.Vocabulary) (x n i : Usize)
    (hi : i.val ≤ v.relations.val.length)
    (hn : n.val = (v.relations.val.take i.val).countP (·.name == x)) :
    ontology.search.count_relations_loop v x n i ⦃ r =>
      r.val = v.relations.val.countP (·.name == x) ⦄ := by
  unfold ontology.search.count_relations_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => v.relations.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ v.relations.val.length ∧
      p.1.val = (v.relations.val.take p.2.val).countP (·.name == x))
  · rintro ⟨n, i⟩ ⟨hi, hn⟩
    unfold ontology.search.count_relations_loop.body
    dsimp only at hi hn ⊢
    split
    · rename_i hlt
      have hl : i.val < v.relations.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      have hc : (v.relations.val.take i.val).countP (·.name == x) ≤ i.val := by
        have := List.countP_le_length (p := (·.name == x)) (l := v.relations.val.take i.val)
        simp at this; omega
      step as ⟨y, hy⟩
      split
      · rename_i heq
        step as ⟨n1, hn1⟩
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn1, hn]
        simp [← hy, heq]
      · rename_i hne
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn]
        simp [← hy, hne]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.relations.val.length := by scalar_tac
      rw [hn, this, List.take_length]
  · exact ⟨hi, hn⟩

theorem count_relations_spec (v : ontology.Vocabulary) (x : Usize) :
    ontology.search.count_relations v x ⦃ r => r.val = v.relations.val.countP (·.name == x) ⦄ := by
  unfold ontology.search.count_relations
  exact count_relations_loop_spec v x 0#usize 0#usize (by simp) (by simp)

theorem count_lifes_loop_spec (v : ontology.Vocabulary) (x n i : Usize)
    (hi : i.val ≤ v.lifecycles.val.length)
    (hn : n.val = (v.lifecycles.val.take i.val).countP (·.name == x)) :
    ontology.search.count_lifes_loop v x n i ⦃ r =>
      r.val = v.lifecycles.val.countP (·.name == x) ⦄ := by
  unfold ontology.search.count_lifes_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => v.lifecycles.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ v.lifecycles.val.length ∧
      p.1.val = (v.lifecycles.val.take p.2.val).countP (·.name == x))
  · rintro ⟨n, i⟩ ⟨hi, hn⟩
    unfold ontology.search.count_lifes_loop.body
    dsimp only at hi hn ⊢
    split
    · rename_i hlt
      have hl : i.val < v.lifecycles.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      have hc : (v.lifecycles.val.take i.val).countP (·.name == x) ≤ i.val := by
        have := List.countP_le_length (p := (·.name == x)) (l := v.lifecycles.val.take i.val)
        simp at this; omega
      step as ⟨y, hy⟩
      split
      · rename_i heq
        step as ⟨n1, hn1⟩
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn1, hn]
        simp [← hy, heq]
      · rename_i hne
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.countP_append, hn]
        simp [← hy, hne]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.lifecycles.val.length := by scalar_tac
      rw [hn, this, List.take_length]
  · exact ⟨hi, hn⟩

theorem count_lifes_spec (v : ontology.Vocabulary) (x : Usize) :
    ontology.search.count_lifes v x ⦃ r => r.val = v.lifecycles.val.countP (·.name == x) ⦄ := by
  unfold ontology.search.count_lifes
  exact count_lifes_loop_spec v x 0#usize 0#usize (by simp) (by simp)

/-! ## What one declaration witnesses -/

/-- A pair of bounds the wrong way round. -/
def invertedB : vocab.Shape → Bool
  | .Int (some lo) (some hi) => decide (hi < lo)
  | _ => false

theorem inverted_spec (s : vocab.Shape) : ontology.inverted s ⦃ b => b = invertedB s ⦄ := by
  unfold ontology.inverted
  rcases s with _ | ⟨lo, hi⟩ | _ | _ <;> simp [invertedB]
  rcases lo with _ | lo <;> rcases hi with _ | hi <;> simp

/-- Both name a lifecycle, and not the same. -/
def differB : Option Usize → Option Usize → Bool
  | some x, some y => x != y
  | _, _ => false

theorem differ_spec (a b : Option Usize) : ontology.differ a b ⦃ r => r = differB a b ⦄ := by
  unfold ontology.differ
  rcases a with _ | x <;> rcases b with _ | y <;> simp [differB]

/-- An enum's shape. -/
def isOneOf : vocab.Shape → Bool
  | .OneOf => true
  | _ => false

theorem deref_val {γ : Type} (v : alloc.vec.Vec γ) : (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref, Slice.from_val]

/-- What a field witnesses. -/
def fieldHit (g : ontology.Field) : ontology.Fault → Bool
  | .BoundsInverted _ key => g.key == key && invertedB g.shape
  | .EnumEmpty _ key => g.key == key && isOneOf g.shape && decide (g.words.val.length = 0)
  | .EnumTwice _ key w =>
    g.key == key && isOneOf g.shape && decide (1 < g.words.val.countP (· == w))
  | _ => false

theorem field_hit_spec (g : ontology.Field) (f : ontology.Fault) :
    ontology.field_hit g f ⦃ b => b = fieldHit g f ⦄ := by
  unfold ontology.field_hit
  cases f <;> simp only [fieldHit, WP.spec_ok]
  · rename_i _ key
    split
    · rename_i h
      apply WP.spec_mono (inverted_spec g.shape)
      intro b hb; simp [hb, h]
    · rename_i h
      simp [h]
  · rename_i _ key
    split
    · rename_i h
      rcases hs : g.shape <;> simp [isOneOf, h]
      step as ⟨b, hb⟩
      cases b <;> simp_all
    · rename_i h
      simp [h]
  · rename_i _ key w
    split
    · rename_i h
      rcases hs : g.shape <;> simp [isOneOf, h]
      step with count_id_spec as ⟨n, hn⟩
      simp [hn, deref_val]
    · rename_i h
      simp [h]

/-! ## Searches -/

theorem fields_any_loop_spec (xs : Slice ontology.Field) (f : ontology.Fault) (i : Usize)
    (hi : i.val ≤ xs.val.length) (hp : (xs.val.take i.val).any (fieldHit · f) = false) :
    ontology.search.fields_any_loop xs f i ⦃ b => b = xs.val.any (fieldHit · f) ⦄ := by
  unfold ontology.search.fields_any_loop
  apply loop.spec_decr_nat (fun i : Usize => xs.val.length - i.val)
    (fun i : Usize => i.val ≤ xs.val.length ∧ (xs.val.take i.val).any (fieldHit · f) = false)
  · rintro i ⟨hi, hp⟩
    unfold ontology.search.fields_any_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with field_hit_spec as ⟨b, hb⟩
      split
      · rename_i hb1
        simp only [WP.spec_ok]
        symm
        rw [List.any_eq_true]
        exact ⟨y, by rw [hy]; exact List.getElem_mem hl, by rw [← hb]; exact hb1⟩
      · rename_i hb1
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.any_append, hp]
        simp [← hy, ← hb, hb1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [this, List.take_length] at hp
      rw [hp]
  · exact ⟨hi, hp⟩

theorem fields_any_spec (xs : Slice ontology.Field) (f : ontology.Fault) :
    ontology.search.fields_any xs f ⦃ b => b = xs.val.any (fieldHit · f) ⦄ := by
  unfold ontology.search.fields_any
  exact fields_any_loop_spec xs f 0#usize (by simp) (by simp)

/-- The first of `l` that `p` holds of, when nothing before index `i` is one. -/
theorem find_at {α : Type} (l : List α) (p : α → Bool) (i : Nat) (hl : i < l.length)
    (hp : (l.take i).any p = false) (hi : p l[i] = true) : l.find? p = some l[i] := by
  have h1 : (l.take i).find? p = none := by
    rw [List.find?_eq_none]
    intro x hx
    have := List.any_eq_false.mp hp x hx
    simpa using this
  have h2 : (l.drop i).find? p = some l[i] := by
    rw [List.drop_eq_getElem_cons hl, List.find?_cons, hi]
  conv_lhs => rw [← List.take_append_drop i l]
  rw [List.find?_append, h1, h2]
  rfl

/-- What the first kind of a name says of its parent. -/
def upM (ks : List ontology.Kind) (k : Usize) : vocab.Up :=
  match ks.find? (·.name == k) with
  | none => .Unread
  | some d => match d.parent with
    | none => .Root
    | some p => .Parent p

theorem up_loop_spec (v : ontology.Vocabulary) (k i : Usize) (hi : i.val ≤ v.kinds.val.length)
    (hp : (v.kinds.val.take i.val).any (·.name == k) = false) :
    ontology.search.up_loop v k i ⦃ r => r = upM v.kinds.val k ⦄ := by
  unfold ontology.search.up_loop
  apply loop.spec_decr_nat (fun i : Usize => v.kinds.val.length - i.val)
    (fun i : Usize => i.val ≤ v.kinds.val.length ∧
      (v.kinds.val.take i.val).any (·.name == k) = false)
  · rintro i ⟨hi, hp⟩
    unfold ontology.search.up_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < v.kinds.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      split
      · rename_i heq
        have hf := find_at v.kinds.val (·.name == k) i.val hl hp (by simp [← hy, heq])
        rcases hpar : y.parent with _ | p <;> simp [upM, hf, ← hy, hpar]
      · rename_i hne
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.any_append, hp]
        simp [← hy, hne]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.kinds.val.length := by scalar_tac
      rw [this, List.take_length] at hp
      have hn : v.kinds.val.find? (·.name == k) = none := by
        rw [List.find?_eq_none]
        intro x hx
        simpa using List.any_eq_false.mp hp x hx
      simp [upM, hn]
  · exact ⟨hi, hp⟩

theorem up_spec (v : ontology.Vocabulary) (k : Usize) :
    ontology.search.up v k ⦃ r => r = upM v.kinds.val k ⦄ := by
  unfold ontology.search.up
  exact up_loop_spec v k 0#usize (by simp) (by simp)

/-- The climb from `cur` with `fuel`: whether it passed `a`, and whether it
was whole. -/
def climbM (ks : List ontology.Kind) (a : Usize) : Nat → Usize → Bool → Bool × Bool
  | 0, cur, found => (found || cur == a, false)
  | n + 1, cur, found =>
    match upM ks cur with
    | .Root => (found || cur == a, true)
    | .Unread => (found || cur == a, false)
    | .Parent p => climbM ks a n p (found || cur == a)

theorem climb_loop_spec (ks : alloc.vec.Vec ontology.Kind) (rs : alloc.vec.Vec ontology.Relation)
    (ls : alloc.vec.Vec ontology.Lifecycle) (wk wr wl : Bool) (a cur fuel : Usize) (found : Bool) :
    ontology.search.climb_loop ks rs ls wk wr wl a cur fuel found ⦃ r =>
      r = climbM ks.val a fuel.val cur found ⦄ := by
  unfold ontology.search.climb_loop
  apply loop.spec_decr_nat (fun x : Usize × Usize × Bool => x.2.1.val)
    (fun x : Usize × Usize × Bool =>
      climbM ks.val a x.2.1.val x.1 x.2.2 = climbM ks.val a fuel.val cur found)
  · rintro ⟨c1, f1, fd1⟩ hinv
    dsimp only at hinv ⊢
    rw [← hinv]
    unfold ontology.search.climb_loop.body
    have hup := up_spec
      { kinds := ks, relations := rs, lifecycles := ls,
        kinds_whole := wk, relations_whole := wr, lifecycles_whole := wl } c1
    split
    · rename_i hat
      subst hat
      split
      · rename_i h0
        have : f1.val = 0 := by scalar_tac
        simp [this, climbM]
      · rename_i h0
        obtain ⟨m, hm⟩ : ∃ m, f1.val = m + 1 := ⟨f1.val - 1, by scalar_tac⟩
        step with hup as ⟨st, hst⟩
        cases st with
        | Root => simp [hm, climbM, ← hst]
        | Unread => simp [hm, climbM, ← hst]
        | Parent p =>
          step as ⟨f2, hf2⟩
          have : f2.val = m := by scalar_tac
          simp [hm, climbM, ← hst, this]
    · rename_i hat
      have hca : (c1 == a) = false := by simp [hat]
      split
      · rename_i h0
        have : f1.val = 0 := by scalar_tac
        simp [this, climbM, hca]
      · rename_i h0
        obtain ⟨m, hm⟩ : ∃ m, f1.val = m + 1 := ⟨f1.val - 1, by scalar_tac⟩
        step with hup as ⟨st, hst⟩
        cases st with
        | Root => simp [hm, climbM, ← hst, hca]
        | Unread => simp [hm, climbM, ← hst, hca]
        | Parent p =>
          step as ⟨f2, hf2⟩
          have : f2.val = m := by scalar_tac
          simp [hm, climbM, ← hst, hca, this]
  · rfl

theorem climb_spec (v : ontology.Vocabulary) (k a : Usize) :
    ontology.search.climb v k a ⦃ r => r = climbM v.kinds.val a v.kinds.val.length k false ⦄ := by
  unfold ontology.search.climb
  apply WP.spec_mono (climb_loop_spec v.kinds v.relations v.lifecycles
    v.kinds_whole v.relations_whole v.lifecycles_whole a k
    (alloc.vec.Vec.len v.kinds) false)
  intro r hr
  simpa using hr

/-- A kind named `a`, in the chain of `k`, that names another lifecycle. -/
def conflictHit (ks : List ontology.Kind) (life : Option Usize) (k a : Usize)
    (e : ontology.Kind) : Bool :=
  e.name == a && differB life e.lifecycle && (climbM ks a ks.length k false).1

theorem conflict_any_loop_spec (v : ontology.Vocabulary) (life : Option Usize) (k a i : Usize)
    (hi : i.val ≤ v.kinds.val.length)
    (hp : (v.kinds.val.take i.val).any (conflictHit v.kinds.val life k a) = false) :
    ontology.search.conflict_any_loop v life k a i ⦃ b =>
      b = v.kinds.val.any (conflictHit v.kinds.val life k a) ⦄ := by
  unfold ontology.search.conflict_any_loop
  apply loop.spec_decr_nat (fun i : Usize => v.kinds.val.length - i.val)
    (fun i : Usize => i.val ≤ v.kinds.val.length ∧
      (v.kinds.val.take i.val).any (conflictHit v.kinds.val life k a) = false)
  · rintro i ⟨hi, hp⟩
    unfold ontology.search.conflict_any_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < v.kinds.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      have hyes : conflictHit v.kinds.val life k a v.kinds.val[i.val] = true →
          (true = v.kinds.val.any (conflictHit v.kinds.val life k a)) := by
        intro h; symm; rw [List.any_eq_true]; exact ⟨_, List.getElem_mem hl, h⟩
      have hno : conflictHit v.kinds.val life k a v.kinds.val[i.val] = false →
          (v.kinds.val.take (i.val + 1)).any (conflictHit v.kinds.val life k a) = false := by
        intro h; rw [ht, List.any_append, hp]; simp [h]
      step as ⟨e, he⟩
      split
      · rename_i hname
        step with differ_spec as ⟨b, hb⟩
        split
        · rename_i hd
          step with climb_spec as ⟨b1, b2, hc⟩
          split
          · rename_i h1
            simp only [WP.spec_ok]
            apply hyes
            simp [conflictHit, ← he, hname, ← hb, hd, ← hc, h1]
          · rename_i h1
            step as ⟨i1, hi1⟩
            refine ⟨by scalar_tac, ?_, by scalar_tac⟩
            rw [hi1]; apply hno
            simp [conflictHit, ← he, hname, ← hb, hd, ← hc, h1]
        · rename_i hd
          step as ⟨i1, hi1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hi1]; apply hno
          simp [conflictHit, ← he, ← hb, hd]
      · rename_i hname
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1]; apply hno
        simp [conflictHit, ← he, hname]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.kinds.val.length := by scalar_tac
      rw [this, List.take_length] at hp
      rw [hp]
  · exact ⟨hi, hp⟩

theorem conflict_any_spec (v : ontology.Vocabulary) (life : Option Usize) (k a : Usize) :
    ontology.search.conflict_any v life k a ⦃ b =>
      b = v.kinds.val.any (conflictHit v.kinds.val life k a) ⦄ := by
  unfold ontology.search.conflict_any
  exact conflict_any_loop_spec v life k a 0#usize (by simp) (by simp)

/-! ## What a kind, a relation or a lifecycle witnesses -/

/-- An optional name is this one. -/
def optIs (o : Option Usize) (x : Usize) : Bool :=
  match o with
  | some y => decide (y = x)
  | none => false

/-- What a kind witnesses. -/
def kindHit (v : ontology.Vocabulary) (d : ontology.Kind) : ontology.Fault → Bool
  | .ParentUndeclared k p => d.name == k && optIs d.parent p
  | .ChainBroken k => d.name == k && !(climbM v.kinds.val k v.kinds.val.length k false).2
  | .KindLifeUndeclared k l => d.name == k && optIs d.lifecycle l
  | .KeyTwice k key => d.name == k && decide (1 < d.fields.val.countP (·.key == key))
  | .BoundsInverted k key => d.name == k && d.fields.val.any (fieldHit · (.BoundsInverted k key))
  | .EnumEmpty k key => d.name == k && d.fields.val.any (fieldHit · (.EnumEmpty k key))
  | .EnumTwice k key w => d.name == k && d.fields.val.any (fieldHit · (.EnumTwice k key w))
  | .LifeConflict k a => d.name == k && v.kinds.val.any (conflictHit v.kinds.val d.lifecycle k a)
  | _ => false

theorem kind_hit_spec (v : ontology.Vocabulary) (d : ontology.Kind) (f : ontology.Fault) :
    ontology.kind_hit v d f ⦃ b => b = kindHit v d f ⦄ := by
  unfold ontology.kind_hit
  cases f <;> simp only [kindHit, WP.spec_ok]
  · rename_i k p
    split
    · rename_i h
      rcases hp : d.parent with _ | q <;> simp [h, optIs]
    · rename_i h
      simp [h]
  · rename_i k
    split
    · rename_i h
      step with climb_spec as ⟨b1, b2, hc⟩
      rw [← hc]
      simp [h]
    · rename_i h
      simp [h]
  · rename_i k l
    split
    · rename_i h
      rcases hp : d.lifecycle with _ | q <;> simp [h, optIs]
    · rename_i h
      simp [h]
  · rename_i k key
    split
    · rename_i h
      step with count_keys_spec as ⟨n, hn⟩
      simp [h, hn, deref_val]
    · rename_i h
      simp [h]
  · rename_i k key
    split
    · rename_i h
      apply WP.spec_mono (fields_any_spec (alloc.vec.Vec.deref d.fields) _)
      intro b hb
      rw [hb, deref_val]
      simp [h]
    · rename_i h
      simp [h]
  · rename_i k key
    split
    · rename_i h
      apply WP.spec_mono (fields_any_spec (alloc.vec.Vec.deref d.fields) _)
      intro b hb
      rw [hb, deref_val]
      simp [h]
    · rename_i h
      simp [h]
  · rename_i k key w
    split
    · rename_i h
      apply WP.spec_mono (fields_any_spec (alloc.vec.Vec.deref d.fields) _)
      intro b hb
      rw [hb, deref_val]
      simp [h]
    · rename_i h
      simp [h]
  · rename_i k a
    split
    · rename_i h
      apply WP.spec_mono (conflict_any_spec v d.lifecycle k a)
      intro b hb
      rw [hb]
      simp [h]
    · rename_i h
      simp [h]

/-- An end given and empty. -/
def endEmpty : Option (alloc.vec.Vec Usize) → Bool
  | none => false
  | some e => decide (e.val.length = 0)

/-- How many times an end lists a name; none for an end not given. -/
def endCount : Option (alloc.vec.Vec Usize) → Usize → Nat
  | none, _ => 0
  | some e, n => e.val.countP (· == n)

theorem end_empty_spec (e : Option (alloc.vec.Vec Usize)) :
    ontology.end_empty e ⦃ b => b = endEmpty e ⦄ := by
  unfold ontology.end_empty
  rcases e with _ | e
  · simp [endEmpty]
  · step as ⟨b, hb⟩
    cases b <;> simp_all [endEmpty]

theorem end_count_spec (e : Option (alloc.vec.Vec Usize)) (n : Usize) :
    ontology.end_count e n ⦃ r => r.val = endCount e n ⦄ := by
  unfold ontology.end_count
  rcases e with _ | e
  · simp [endCount]
  · step with count_id_spec as ⟨r, hr⟩
    simp [endCount, hr, deref_val]

/-- What a relation witnesses. -/
def relationHit (d : ontology.Relation) : ontology.Fault → Bool
  | .RelationLifeUndeclared r l => d.name == r && optIs d.lifecycle l
  | .EndEmpty r => d.name == r && (endEmpty d.src || endEmpty d.dst)
  | .EndUndeclared r n =>
    d.name == r && (decide (0 < endCount d.src n) || decide (0 < endCount d.dst n))
  | .EndTwice r n =>
    d.name == r && (decide (1 < endCount d.src n) || decide (1 < endCount d.dst n))
  | _ => false

theorem relation_hit_spec (d : ontology.Relation) (f : ontology.Fault) :
    ontology.relation_hit d f ⦃ b => b = relationHit d f ⦄ := by
  unfold ontology.relation_hit
  cases f <;> simp only [relationHit, WP.spec_ok]
  · rename_i r l
    split
    · rename_i h
      rcases hp : d.lifecycle with _ | q <;> simp [h, optIs]
    · rename_i h
      simp [h]
  · rename_i r
    split
    · rename_i h
      step with end_empty_spec as ⟨b, hb⟩
      split
      · rename_i h1
        simp [h, ← hb, h1]
      · rename_i h1
        apply WP.spec_mono (end_empty_spec _)
        intro c hc
        simp [h, ← hb, h1, hc]
    · rename_i h
      simp [h]
  · split
    · rename_i h
      step with end_count_spec as ⟨i, hi⟩
      split
      · rename_i h1
        have h1' : 0 < i.val := by scalar_tac
        simp [h, ← hi, h1']
      · rename_i h1
        have h1' : ¬ (0 < i.val) := by scalar_tac
        step with end_count_spec as ⟨i1, hi1⟩
        simp only [h, beq_self_eq_true, Bool.true_and, ← hi, ← hi1, h1', decide_false,
          Bool.false_or, decide_eq_decide]
        scalar_tac
    · rename_i h
      simp [h]
  · split
    · rename_i h
      step with end_count_spec as ⟨i, hi⟩
      split
      · rename_i h1
        have h1' : 1 < i.val := by scalar_tac
        simp [h, ← hi, h1']
      · rename_i h1
        have h1' : ¬ (1 < i.val) := by scalar_tac
        step with end_count_spec as ⟨i1, hi1⟩
        simp only [h, beq_self_eq_true, Bool.true_and, ← hi, ← hi1, h1', decide_false,
          Bool.false_or, decide_eq_decide]
        scalar_tac
    · rename_i h
      simp [h]

/-- How many times a name is among a list of names. -/
def cnt (xs : alloc.vec.Vec Usize) (x : Usize) : Nat := xs.val.countP (· == x)

/-- How many times an edge is among a list of edges. -/
def pcnt (xs : alloc.vec.Vec (Usize × Usize)) (a b : Usize) : Nat := xs.val.countP (pairIs a b)

/-- An edge is in `edges` or in `past`. -/
def listedB (d : ontology.Lifecycle) (a b : Usize) : Bool :=
  decide (0 < pcnt d.edges a b) || decide (0 < pcnt d.past a b)

theorem cnt_spec (xs : alloc.vec.Vec Usize) (x : Usize) :
    ontology.search.count_id (alloc.vec.Vec.deref xs) x ⦃ r => r.val = cnt xs x ⦄ := by
  apply WP.spec_mono (count_id_spec _ x)
  intro r hr; rw [hr, deref_val]; rfl

theorem pcnt_spec (xs : alloc.vec.Vec (Usize × Usize)) (a b : Usize) :
    ontology.search.count_pair (alloc.vec.Vec.deref xs) a b ⦃ r => r.val = pcnt xs a b ⦄ := by
  apply WP.spec_mono (count_pair_spec _ a b)
  intro r hr; rw [hr, deref_val]; rfl

theorem listed_spec (d : ontology.Lifecycle) (a b : Usize) :
    ontology.listed d a b ⦃ r => r = listedB d a b ⦄ := by
  unfold ontology.listed
  step with pcnt_spec as ⟨i, hi⟩
  split
  · rename_i h
    have h' : 0 < i.val := by scalar_tac
    simp [listedB, ← hi, h']
  · rename_i h
    have h' : ¬ (0 < i.val) := by scalar_tac
    step with pcnt_spec as ⟨i1, hi1⟩
    simp only [listedB, ← hi, ← hi1, h', decide_false, Bool.false_or, decide_eq_decide]
    scalar_tac

/-- What a lifecycle witnesses. -/
def lifeHit (d : ontology.Lifecycle) : ontology.Fault → Bool
  | .StatesEmpty l => d.name == l && decide (d.states.val.length = 0)
  | .StateTwice l s => d.name == l && decide (1 < cnt d.states s)
  | .EdgeUndeclared l a b =>
    d.name == l && listedB d a b && (decide (cnt d.states a = 0) || decide (cnt d.states b = 0))
  | .EdgeSelf l s => d.name == l && listedB d s s
  | .EdgeFromFinal l a b => d.name == l && listedB d a b && decide (0 < cnt d.finals a)
  | .EdgeTwice l a b =>
    d.name == l && (decide (1 < pcnt d.edges a b) || decide (1 < pcnt d.past a b))
  | .FinalUndeclared l s =>
    d.name == l && decide (0 < cnt d.finals s) && decide (cnt d.states s = 0)
  | .FinalTwice l s => d.name == l && decide (1 < cnt d.finals s)
  | .NeedsNotEdge l a b => d.name == l && decide (0 < pcnt d.needs a b) && !listedB d a b
  | _ => false

theorem life_hit_spec (d : ontology.Lifecycle) (f : ontology.Fault) :
    ontology.life_hit d f ⦃ b => b = lifeHit d f ⦄ := by
  unfold ontology.life_hit
  cases f <;> simp only [lifeHit, WP.spec_ok]
  -- StatesEmpty
  · split
    · rename_i h
      step as ⟨b, hb⟩
      cases b <;> simp_all
    · rename_i h; simp [h]
  -- StateTwice
  · split
    · rename_i h
      step with cnt_spec as ⟨i, hi⟩
      simp [h, ← hi]
    · rename_i h; simp [h]
  -- EdgeUndeclared
  · split
    · rename_i h
      step with listed_spec as ⟨b1, hb1⟩
      split
      · rename_i hl
        step with cnt_spec as ⟨i, hi⟩
        split
        · rename_i h0
          have h0' : i.val = 0 := by scalar_tac
          simp [h, ← hb1, hl, ← hi, h0']
        · rename_i h0
          have h0' : ¬ i.val = 0 := by scalar_tac
          step with cnt_spec as ⟨i1, hi1⟩
          simp only [h, beq_self_eq_true, Bool.true_and, ← hb1, hl, ← hi, ← hi1, h0',
            decide_false, Bool.false_or, decide_eq_decide]
          scalar_tac
      · rename_i hl
        simp [h, ← hb1, hl]
    · rename_i h; simp [h]
  -- EdgeSelf
  · split
    · rename_i h
      apply WP.spec_mono (listed_spec _ _ _)
      intro b hb; simp [h, hb]
    · rename_i h; simp [h]
  -- EdgeFromFinal
  · split
    · rename_i h
      step with listed_spec as ⟨b1, hb1⟩
      split
      · rename_i hl
        step with cnt_spec as ⟨i, hi⟩
        simp only [h, beq_self_eq_true, Bool.true_and, ← hb1, hl, ← hi, decide_eq_decide]
        scalar_tac
      · rename_i hl
        simp [h, ← hb1, hl]
    · rename_i h; simp [h]
  -- EdgeTwice
  · split
    · rename_i h
      step with pcnt_spec as ⟨i, hi⟩
      split
      · rename_i h1
        have h1' : 1 < i.val := by scalar_tac
        simp [h, ← hi, h1']
      · rename_i h1
        have h1' : ¬ (1 < i.val) := by scalar_tac
        step with pcnt_spec as ⟨i1, hi1⟩
        simp only [h, beq_self_eq_true, Bool.true_and, ← hi, ← hi1, h1', decide_false,
          Bool.false_or, decide_eq_decide]
        scalar_tac
    · rename_i h; simp [h]
  -- FinalUndeclared
  · split
    · rename_i h
      step with cnt_spec as ⟨i, hi⟩
      split
      · rename_i h1
        have h1' : 0 < i.val := by scalar_tac
        step with cnt_spec as ⟨i1, hi1⟩
        simp only [h, beq_self_eq_true, Bool.true_and, ← hi, ← hi1, h1', decide_true,
          decide_eq_decide]
        scalar_tac
      · rename_i h1
        have h1' : ¬ (0 < i.val) := by scalar_tac
        simp [h, ← hi, h1']
    · rename_i h; simp [h]
  -- FinalTwice
  · split
    · rename_i h
      step with cnt_spec as ⟨i, hi⟩
      simp [h, ← hi]
    · rename_i h; simp [h]
  -- NeedsNotEdge
  · split
    · rename_i h
      step with pcnt_spec as ⟨i, hi⟩
      split
      · rename_i h1
        have h1' : 0 < i.val := by scalar_tac
        step with listed_spec as ⟨b1, hb1⟩
        simp [h, ← hi, h1', ← hb1]
      · rename_i h1
        have h1' : ¬ (0 < i.val) := by scalar_tac
        simp [h, ← hi, h1']
    · rename_i h; simp [h]

/-! ## The searches over declarations -/

theorem kinds_any_loop_spec (v : ontology.Vocabulary) (f : ontology.Fault) (i : Usize)
    (hi : i.val ≤ v.kinds.val.length) (hp : (v.kinds.val.take i.val).any (kindHit v · f) = false) :
    ontology.search.kinds_any_loop v f i ⦃ b => b = v.kinds.val.any (kindHit v · f) ⦄ := by
  unfold ontology.search.kinds_any_loop
  apply loop.spec_decr_nat (fun i : Usize => v.kinds.val.length - i.val)
    (fun i : Usize => i.val ≤ v.kinds.val.length ∧ (v.kinds.val.take i.val).any (kindHit v · f) = false)
  · rintro i ⟨hi, hp⟩
    unfold ontology.search.kinds_any_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < v.kinds.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with kind_hit_spec as ⟨b, hb⟩
      split
      · rename_i hb1
        simp only [WP.spec_ok]
        symm
        rw [List.any_eq_true]
        exact ⟨y, by rw [hy]; exact List.getElem_mem hl, by rw [← hb]; exact hb1⟩
      · rename_i hb1
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.any_append, hp]
        simp [← hy, ← hb, hb1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.kinds.val.length := by scalar_tac
      rw [this, List.take_length] at hp
      rw [hp]
  · exact ⟨hi, hp⟩

theorem kinds_any_spec (v : ontology.Vocabulary) (f : ontology.Fault) :
    ontology.search.kinds_any v f ⦃ b => b = v.kinds.val.any (kindHit v · f) ⦄ := by
  unfold ontology.search.kinds_any
  exact kinds_any_loop_spec v f 0#usize (by simp) (by simp)

theorem relations_any_loop_spec (v : ontology.Vocabulary) (f : ontology.Fault) (i : Usize)
    (hi : i.val ≤ v.relations.val.length) (hp : (v.relations.val.take i.val).any (relationHit · f) = false) :
    ontology.search.relations_any_loop v f i ⦃ b => b = v.relations.val.any (relationHit · f) ⦄ := by
  unfold ontology.search.relations_any_loop
  apply loop.spec_decr_nat (fun i : Usize => v.relations.val.length - i.val)
    (fun i : Usize => i.val ≤ v.relations.val.length ∧ (v.relations.val.take i.val).any (relationHit · f) = false)
  · rintro i ⟨hi, hp⟩
    unfold ontology.search.relations_any_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < v.relations.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with relation_hit_spec as ⟨b, hb⟩
      split
      · rename_i hb1
        simp only [WP.spec_ok]
        symm
        rw [List.any_eq_true]
        exact ⟨y, by rw [hy]; exact List.getElem_mem hl, by rw [← hb]; exact hb1⟩
      · rename_i hb1
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.any_append, hp]
        simp [← hy, ← hb, hb1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.relations.val.length := by scalar_tac
      rw [this, List.take_length] at hp
      rw [hp]
  · exact ⟨hi, hp⟩

theorem relations_any_spec (v : ontology.Vocabulary) (f : ontology.Fault) :
    ontology.search.relations_any v f ⦃ b => b = v.relations.val.any (relationHit · f) ⦄ := by
  unfold ontology.search.relations_any
  exact relations_any_loop_spec v f 0#usize (by simp) (by simp)

theorem lifes_any_loop_spec (v : ontology.Vocabulary) (f : ontology.Fault) (i : Usize)
    (hi : i.val ≤ v.lifecycles.val.length) (hp : (v.lifecycles.val.take i.val).any (lifeHit · f) = false) :
    ontology.search.lifes_any_loop v f i ⦃ b => b = v.lifecycles.val.any (lifeHit · f) ⦄ := by
  unfold ontology.search.lifes_any_loop
  apply loop.spec_decr_nat (fun i : Usize => v.lifecycles.val.length - i.val)
    (fun i : Usize => i.val ≤ v.lifecycles.val.length ∧ (v.lifecycles.val.take i.val).any (lifeHit · f) = false)
  · rintro i ⟨hi, hp⟩
    unfold ontology.search.lifes_any_loop.body
    dsimp only
    split
    · rename_i hlt
      have hl : i.val < v.lifecycles.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with life_hit_spec as ⟨b, hb⟩
      split
      · rename_i hb1
        simp only [WP.spec_ok]
        symm
        rw [List.any_eq_true]
        exact ⟨y, by rw [hy]; exact List.getElem_mem hl, by rw [← hb]; exact hb1⟩
      · rename_i hb1
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hi1, ht, List.any_append, hp]
        simp [← hy, ← hb, hb1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.lifecycles.val.length := by scalar_tac
      rw [this, List.take_length] at hp
      rw [hp]
  · exact ⟨hi, hp⟩

theorem lifes_any_spec (v : ontology.Vocabulary) (f : ontology.Fault) :
    ontology.search.lifes_any v f ⦃ b => b = v.lifecycles.val.any (lifeHit · f) ⦄ := by
  unfold ontology.search.lifes_any
  exact lifes_any_loop_spec v f 0#usize (by simp) (by simp)

/-! ## Whether a fault holds -/

/-- `bad` as a table over the searches. -/
def badM (v : ontology.Vocabulary) (f : ontology.Fault) : Bool :=
  match f with
  | .KindTwice n => decide (1 < v.kinds.val.countP (·.name == n))
  | .RelationTwice n => decide (1 < v.relations.val.countP (·.name == n))
  | .LifecycleTwice n => decide (1 < v.lifecycles.val.countP (·.name == n))
  | .ParentUndeclared _ p =>
    v.kinds_whole && v.kinds.val.any (kindHit v · f) &&
      decide (v.kinds.val.countP (·.name == p) = 0)
  | .ChainBroken _ => v.kinds_whole && v.kinds.val.any (kindHit v · f)
  | .KindLifeUndeclared _ l =>
    v.lifecycles_whole && v.kinds.val.any (kindHit v · f) &&
      decide (v.lifecycles.val.countP (·.name == l) = 0)
  | .RelationLifeUndeclared _ l =>
    v.lifecycles_whole && v.relations.val.any (relationHit · f) &&
      decide (v.lifecycles.val.countP (·.name == l) = 0)
  | .EndUndeclared _ n =>
    v.kinds_whole && v.relations.val.any (relationHit · f) &&
      decide (v.kinds.val.countP (·.name == n) = 0)
  | .KeyTwice _ _ | .BoundsInverted _ _ | .EnumEmpty _ _ | .EnumTwice _ _ _
  | .LifeConflict _ _ => v.kinds.val.any (kindHit v · f)
  | .EndEmpty _ | .EndTwice _ _ => v.relations.val.any (relationHit · f)
  | _ => v.lifecycles.val.any (lifeHit · f)

theorem bad_spec (v : ontology.Vocabulary) (f : ontology.Fault) :
    ontology.bad v f ⦃ b => b = badM v f ⦄ := by
  unfold ontology.bad
  cases f
  case KindTwice n =>
    step with count_kinds_spec as ⟨i, hi⟩
    simp only [badM, ← hi, decide_eq_decide]
    scalar_tac
  case RelationTwice n =>
    step with count_relations_spec as ⟨i, hi⟩
    simp only [badM, ← hi, decide_eq_decide]
    scalar_tac
  case LifecycleTwice n =>
    step with count_lifes_spec as ⟨i, hi⟩
    simp only [badM, ← hi, decide_eq_decide]
    scalar_tac
  case ParentUndeclared k p =>
    cases hw : v.kinds_whole
    · simp [badM, hw]
    · simp only [hw, ite_true, badM, Bool.true_and]
      step with kinds_any_spec as ⟨b, hb⟩
      split
      · rename_i h
        step with count_kinds_spec as ⟨i, hi⟩
        simp only [← hb, h, ← hi, Bool.true_and, decide_eq_decide]
        scalar_tac
      · rename_i h
        simp [← hb, h]
  case KindLifeUndeclared k l =>
    cases hw : v.lifecycles_whole
    · simp [badM, hw]
    · simp only [hw, ite_true, badM, Bool.true_and]
      step with kinds_any_spec as ⟨b, hb⟩
      split
      · rename_i h
        step with count_lifes_spec as ⟨i, hi⟩
        simp only [← hb, h, ← hi, Bool.true_and, decide_eq_decide]
        scalar_tac
      · rename_i h
        simp [← hb, h]
  case RelationLifeUndeclared r l =>
    cases hw : v.lifecycles_whole
    · simp [badM, hw]
    · simp only [hw, ite_true, badM, Bool.true_and]
      step with relations_any_spec as ⟨b, hb⟩
      split
      · rename_i h
        step with count_lifes_spec as ⟨i, hi⟩
        simp only [← hb, h, ← hi, Bool.true_and, decide_eq_decide]
        scalar_tac
      · rename_i h
        simp [← hb, h]
  case EndUndeclared r n =>
    cases hw : v.kinds_whole
    · simp [badM, hw]
    · simp only [hw, ite_true, badM, Bool.true_and]
      step with relations_any_spec as ⟨b, hb⟩
      split
      · rename_i h
        step with count_kinds_spec as ⟨i, hi⟩
        simp only [← hb, h, ← hi, Bool.true_and, decide_eq_decide]
        scalar_tac
      · rename_i h
        simp [← hb, h]
  case ChainBroken =>
    cases hw : v.kinds_whole
    · simp [badM, hw]
    · simp only [hw, ite_true, badM, Bool.true_and]
      apply WP.spec_mono (kinds_any_spec v _)
      intro b hb
      exact hb
  case KeyTwice =>
    apply WP.spec_mono (kinds_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case BoundsInverted =>
    apply WP.spec_mono (kinds_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EnumEmpty =>
    apply WP.spec_mono (kinds_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EnumTwice =>
    apply WP.spec_mono (kinds_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case LifeConflict =>
    apply WP.spec_mono (kinds_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EndEmpty =>
    apply WP.spec_mono (relations_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EndTwice =>
    apply WP.spec_mono (relations_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case StatesEmpty =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case StateTwice =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EdgeUndeclared =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EdgeSelf =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EdgeFromFinal =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case EdgeTwice =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case FinalUndeclared =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case FinalTwice =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb
  case NeedsNotEdge =>
    apply WP.spec_mono (lifes_any_spec v _)
    intro b hb
    simp only [badM]
    exact hb

/-! ## Keeping a fault -/

/-- `out` with `f` after it when `f` holds, unless `out` is as long as a
list can be. -/
def keepM (B : ontology.Fault → Bool) (out : List ontology.Fault) (f : ontology.Fault) :
    List ontology.Fault :=
  if B f && decide (out.length < Usize.max) then out ++ [f] else out

/-- The candidates `cs` kept fault by fault after `out`. -/
def run (B : ontology.Fault → Bool) (out cs : List ontology.Fault) : List ontology.Fault :=
  cs.foldl (keepM B) out

theorem keep_spec (v : ontology.Vocabulary) (f : ontology.Fault)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.keep v f out ⦃ r => r.val = keepM (badM v) out.val f ⦄ := by
  unfold ontology.candidates.keep
  step with bad_spec as ⟨b, hb⟩
  split
  · rename_i h
    split
    · rename_i hl
      have hl' : out.val.length < Usize.max := by scalar_tac
      step as ⟨o1, ho1⟩
      simp [keepM, ← hb, h, hl', ho1]
    · rename_i hl
      have hl' : ¬ out.val.length < Usize.max := by scalar_tac
      simp [keepM, ← hb, h, hl']
  · rename_i h
    simp [keepM, ← hb, h]

/-! ## The candidates, kept -/

theorem words_faults_loop_spec (v : ontology.Vocabulary) (k key : Usize) (xs : Slice Usize)
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).map (fun w => .EnumTwice k key w))) :
    ontology.candidates.words_faults_loop v k key xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.map (fun w => .EnumTwice k key w)) ⦄ := by
  unfold ontology.candidates.words_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).map (fun w => .EnumTwice k key w)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.words_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.map_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem words_faults_spec (v : ontology.Vocabulary) (k key : Usize) (xs : Slice Usize)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.words_faults v k key xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.map (fun w => .EnumTwice k key w)) ⦄ := by
  unfold ontology.candidates.words_faults
  exact words_faults_loop_spec v k key xs out out 0#usize (by simp) (by simp [run])


theorem conflict_faults_loop_spec (v : ontology.Vocabulary) (k : Usize)
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ v.kinds.val.length)
    (hout : out.val = run (badM v) o0.val ((v.kinds.val.take i.val).map (fun e => .LifeConflict k e.name))) :
    ontology.candidates.conflict_faults_loop v k out i ⦃ res =>
      res.val = run (badM v) o0.val (v.kinds.val.map (fun e => .LifeConflict k e.name)) ⦄ := by
  unfold ontology.candidates.conflict_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => v.kinds.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ v.kinds.val.length ∧
      p.1.val = run (badM v) o0.val ((v.kinds.val.take p.2.val).map (fun e => .LifeConflict k e.name)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.conflict_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < v.kinds.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.map_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.kinds.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem conflict_faults_spec (v : ontology.Vocabulary) (k : Usize)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.conflict_faults v k out ⦃ res =>
      res.val = run (badM v) out.val (v.kinds.val.map (fun e => .LifeConflict k e.name)) ⦄ := by
  unfold ontology.candidates.conflict_faults
  exact conflict_faults_loop_spec v k out out 0#usize (by simp) (by simp [run])


theorem ends_faults_loop_spec (v : ontology.Vocabulary) (r : Usize) (xs : Slice Usize)
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).flatMap (fun n => [.EndUndeclared r n, .EndTwice r n]))) :
    ontology.candidates.ends_faults_loop v r xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.flatMap (fun n => [.EndUndeclared r n, .EndTwice r n])) ⦄ := by
  unfold ontology.candidates.ends_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).flatMap (fun n => [.EndUndeclared r n, .EndTwice r n])))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.ends_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step with keep_spec as ⟨o2, h2⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.flatMap_append]
      simp only [run, List.foldl_append] at hout h2 h1 ⊢
      rw [← hout, ← hy]
      simp [h2, h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem ends_faults_spec (v : ontology.Vocabulary) (r : Usize) (xs : Slice Usize)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.ends_faults v r xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.flatMap (fun n => [.EndUndeclared r n, .EndTwice r n])) ⦄ := by
  unfold ontology.candidates.ends_faults
  exact ends_faults_loop_spec v r xs out out 0#usize (by simp) (by simp [run])


theorem states_faults_loop_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice Usize)
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).map (fun s => .StateTwice l s))) :
    ontology.candidates.states_faults_loop v l xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.map (fun s => .StateTwice l s)) ⦄ := by
  unfold ontology.candidates.states_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).map (fun s => .StateTwice l s)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.states_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.map_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem states_faults_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice Usize)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.states_faults v l xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.map (fun s => .StateTwice l s)) ⦄ := by
  unfold ontology.candidates.states_faults
  exact states_faults_loop_spec v l xs out out 0#usize (by simp) (by simp [run])


theorem edges_faults_loop_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice (Usize × Usize))
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).flatMap (fun p => [.EdgeUndeclared l p.1 p.2, .EdgeFromFinal l p.1 p.2, .EdgeTwice l p.1 p.2]))) :
    ontology.candidates.edges_faults_loop v l xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.flatMap (fun p => [.EdgeUndeclared l p.1 p.2, .EdgeFromFinal l p.1 p.2, .EdgeTwice l p.1 p.2])) ⦄ := by
  unfold ontology.candidates.edges_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).flatMap (fun p => [.EdgeUndeclared l p.1 p.2, .EdgeFromFinal l p.1 p.2, .EdgeTwice l p.1 p.2])))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.edges_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y1, y2, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step with keep_spec as ⟨o2, h2⟩
      step with keep_spec as ⟨o3, h3⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.flatMap_append]
      simp only [run, List.foldl_append] at hout h3 h2 h1 ⊢
      rw [← hout, ← hy]
      simp [h3, h2, h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem edges_faults_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice (Usize × Usize))
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.edges_faults v l xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.flatMap (fun p => [.EdgeUndeclared l p.1 p.2, .EdgeFromFinal l p.1 p.2, .EdgeTwice l p.1 p.2])) ⦄ := by
  unfold ontology.candidates.edges_faults
  exact edges_faults_loop_spec v l xs out out 0#usize (by simp) (by simp [run])


theorem selfs_faults_loop_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice (Usize × Usize))
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).map (fun p => .EdgeSelf l p.1))) :
    ontology.candidates.selfs_faults_loop v l xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.map (fun p => .EdgeSelf l p.1)) ⦄ := by
  unfold ontology.candidates.selfs_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).map (fun p => .EdgeSelf l p.1)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.selfs_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y1, y2, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.map_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem selfs_faults_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice (Usize × Usize))
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.selfs_faults v l xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.map (fun p => .EdgeSelf l p.1)) ⦄ := by
  unfold ontology.candidates.selfs_faults
  exact selfs_faults_loop_spec v l xs out out 0#usize (by simp) (by simp [run])


theorem finals_faults_loop_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice Usize)
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).flatMap (fun s => [.FinalUndeclared l s, .FinalTwice l s]))) :
    ontology.candidates.finals_faults_loop v l xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.flatMap (fun s => [.FinalUndeclared l s, .FinalTwice l s])) ⦄ := by
  unfold ontology.candidates.finals_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).flatMap (fun s => [.FinalUndeclared l s, .FinalTwice l s])))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.finals_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step with keep_spec as ⟨o2, h2⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.flatMap_append]
      simp only [run, List.foldl_append] at hout h2 h1 ⊢
      rw [← hout, ← hy]
      simp [h2, h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem finals_faults_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice Usize)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.finals_faults v l xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.flatMap (fun s => [.FinalUndeclared l s, .FinalTwice l s])) ⦄ := by
  unfold ontology.candidates.finals_faults
  exact finals_faults_loop_spec v l xs out out 0#usize (by simp) (by simp [run])


theorem needs_faults_loop_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice (Usize × Usize))
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).map (fun p => .NeedsNotEdge l p.1 p.2))) :
    ontology.candidates.needs_faults_loop v l xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.map (fun p => .NeedsNotEdge l p.1 p.2)) ⦄ := by
  unfold ontology.candidates.needs_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).map (fun p => .NeedsNotEdge l p.1 p.2)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.needs_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y1, y2, hy⟩
      step with keep_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.map_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem needs_faults_spec (v : ontology.Vocabulary) (l : Usize) (xs : Slice (Usize × Usize))
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.needs_faults v l xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.map (fun p => .NeedsNotEdge l p.1 p.2)) ⦄ := by
  unfold ontology.candidates.needs_faults
  exact needs_faults_loop_spec v l xs out out 0#usize (by simp) (by simp [run])



/-- One field's candidates. -/
def fieldC (k : Usize) (g : ontology.Field) : List ontology.Fault :=
  [.KeyTwice k g.key, .BoundsInverted k g.key, .EnumEmpty k g.key] ++
    g.words.val.map (fun w => .EnumTwice k g.key w)

theorem field_faults_spec (v : ontology.Vocabulary) (k : Usize) (g : ontology.Field)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.field_faults v k g out ⦃ res =>
      res.val = run (badM v) out.val (fieldC k g) ⦄ := by
  unfold ontology.candidates.field_faults
  step with keep_spec as ⟨o1, h1⟩
  step with keep_spec as ⟨o2, h2⟩
  step with keep_spec as ⟨o3, h3⟩
  apply WP.spec_mono (words_faults_spec v k g.key (alloc.vec.Vec.deref g.words) o3)
  intro res hres
  rw [hres, deref_val, h3, h2, h1]
  simp [run, fieldC, List.foldl_append]

/-- One kind's candidates (`kindCandidates`). -/
def kindC (v : ontology.Vocabulary) (d : ontology.Kind) : List ontology.Fault :=
  [.KindTwice d.name, .ChainBroken d.name] ++ d.parent.toList.map (.ParentUndeclared d.name) ++
    d.lifecycle.toList.map (.KindLifeUndeclared d.name) ++
    v.kinds.val.map (fun e => .LifeConflict d.name e.name) ++
    d.fields.val.flatMap (fieldC d.name)

/-- An end's words; none for an end not given. -/
def optList : Option (alloc.vec.Vec Usize) → List Usize
  | none => []
  | some e => e.val

/-- One relation's candidates (`relationCandidates`). -/
def relC (d : ontology.Relation) : List ontology.Fault :=
  [.RelationTwice d.name, .EndEmpty d.name] ++
    d.lifecycle.toList.map (.RelationLifeUndeclared d.name) ++
    (optList d.src).flatMap (fun n => [.EndUndeclared d.name n, .EndTwice d.name n]) ++
    (optList d.dst).flatMap (fun n => [.EndUndeclared d.name n, .EndTwice d.name n])

/-- One lifecycle's candidates (`lifeCandidates`). -/
def lifeC (d : ontology.Lifecycle) : List ontology.Fault :=
  [.LifecycleTwice d.name, .StatesEmpty d.name] ++
    d.states.val.map (fun s => .StateTwice d.name s) ++
    d.edges.val.flatMap (fun p =>
      [.EdgeUndeclared d.name p.1 p.2, .EdgeFromFinal d.name p.1 p.2, .EdgeTwice d.name p.1 p.2]) ++
    d.past.val.flatMap (fun p =>
      [.EdgeUndeclared d.name p.1 p.2, .EdgeFromFinal d.name p.1 p.2, .EdgeTwice d.name p.1 p.2]) ++
    d.edges.val.map (fun p => .EdgeSelf d.name p.1) ++
    d.past.val.map (fun p => .EdgeSelf d.name p.1) ++
    d.finals.val.flatMap (fun s => [.FinalUndeclared d.name s, .FinalTwice d.name s]) ++
    d.needs.val.map (fun p => .NeedsNotEdge d.name p.1 p.2)

/-- Every candidate, in `check`'s order. -/
def candM (v : ontology.Vocabulary) : List ontology.Fault :=
  v.kinds.val.flatMap (kindC v) ++ v.relations.val.flatMap relC ++ v.lifecycles.val.flatMap lifeC

theorem life_faults_spec (v : ontology.Vocabulary) (d : ontology.Lifecycle)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.life_faults v d out ⦃ res =>
      res.val = run (badM v) out.val (lifeC d) ⦄ := by
  unfold ontology.candidates.life_faults
  step with keep_spec as ⟨o1, h1⟩
  step with keep_spec as ⟨o2, h2⟩
  step with states_faults_spec as ⟨o3, h3⟩
  step with edges_faults_spec as ⟨o4, h4⟩
  step with edges_faults_spec as ⟨o5, h5⟩
  step with selfs_faults_spec as ⟨o6, h6⟩
  step with selfs_faults_spec as ⟨o7, h7⟩
  step with finals_faults_spec as ⟨o8, h8⟩
  apply WP.spec_mono (needs_faults_spec v d.name (alloc.vec.Vec.deref d.needs) o8)
  intro res hres
  rw [hres, h8, h7, h6, h5, h4, h3, h2, h1]
  simp only [deref_val, run, lifeC, List.foldl_append, List.foldl_cons, List.foldl_nil]
theorem fields_faults_loop_spec (v : ontology.Vocabulary) (k : Usize) (xs : Slice ontology.Field)
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ xs.val.length)
    (hout : out.val = run (badM v) o0.val ((xs.val.take i.val).flatMap (fieldC k))) :
    ontology.candidates.fields_faults_loop v k xs out i ⦃ res =>
      res.val = run (badM v) o0.val (xs.val.flatMap (fieldC k)) ⦄ := by
  unfold ontology.candidates.fields_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => xs.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ xs.val.length ∧
      p.1.val = run (badM v) o0.val ((xs.val.take p.2.val).flatMap (fieldC k)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.fields_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < xs.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with field_faults_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.flatMap_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = xs.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem fields_faults_spec (v : ontology.Vocabulary) (k : Usize) (xs : Slice ontology.Field)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.fields_faults v k xs out ⦃ res =>
      res.val = run (badM v) out.val (xs.val.flatMap (fieldC k)) ⦄ := by
  unfold ontology.candidates.fields_faults
  exact fields_faults_loop_spec v k xs out out 0#usize (by simp) (by simp [run])



theorem kind_faults_spec (v : ontology.Vocabulary) (d : ontology.Kind)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.kind_faults v d out ⦃ res =>
      res.val = run (badM v) out.val (kindC v d) ⦄ := by
  unfold ontology.candidates.kind_faults
  step with keep_spec as ⟨o1, h1⟩
  step with keep_spec as ⟨o2, h2⟩
  rcases hp : d.parent with _ | p <;> rcases hl : d.lifecycle with _ | l <;> dsimp only
  · step with conflict_faults_spec as ⟨o5, h5⟩
    apply WP.spec_mono (fields_faults_spec v d.name (alloc.vec.Vec.deref d.fields) o5)
    intro res hres
    rw [hres, deref_val, h5, h2, h1]
    simp only [run, kindC, hp, hl, List.foldl_append, List.foldl_cons, List.foldl_nil,
      Option.toList, List.map_nil, List.nil_append, List.append_nil]
  · step with keep_spec as ⟨o4, h4⟩
    step with conflict_faults_spec as ⟨o5, h5⟩
    apply WP.spec_mono (fields_faults_spec v d.name (alloc.vec.Vec.deref d.fields) o5)
    intro res hres
    rw [hres, deref_val, h5, h4, h2, h1]
    simp only [run, kindC, hp, hl, List.foldl_append, List.foldl_cons, List.foldl_nil,
      Option.toList, List.map_nil, List.map_cons, List.nil_append, List.append_nil]
  · step with keep_spec as ⟨o3, h3⟩
    step with conflict_faults_spec as ⟨o5, h5⟩
    apply WP.spec_mono (fields_faults_spec v d.name (alloc.vec.Vec.deref d.fields) o5)
    intro res hres
    rw [hres, deref_val, h5, h3, h2, h1]
    simp only [run, kindC, hp, hl, List.foldl_append, List.foldl_cons, List.foldl_nil,
      Option.toList, List.map_nil, List.map_cons, List.nil_append, List.append_nil]
  · step with keep_spec as ⟨o3, h3⟩
    step with keep_spec as ⟨o4, h4⟩
    step with conflict_faults_spec as ⟨o5, h5⟩
    apply WP.spec_mono (fields_faults_spec v d.name (alloc.vec.Vec.deref d.fields) o5)
    intro res hres
    rw [hres, deref_val, h5, h4, h3, h2, h1]
    simp only [run, kindC, hp, hl, List.foldl_append, List.foldl_cons, List.foldl_nil,
      Option.toList, List.map_nil, List.map_cons, List.nil_append, List.append_nil]

theorem relation_faults_spec (v : ontology.Vocabulary) (d : ontology.Relation)
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.relation_faults v d out ⦃ res =>
      res.val = run (badM v) out.val (relC d) ⦄ := by
  unfold ontology.candidates.relation_faults
  step with keep_spec as ⟨o1, h1⟩
  step with keep_spec as ⟨o2, h2⟩
  have hlife : (match d.lifecycle with
      | none => ok o2
      | some l => ontology.candidates.keep v (ontology.Fault.RelationLifeUndeclared d.name l) o2)
      ⦃ o3 => o3.val = run (badM v) o2.val
        (d.lifecycle.toList.map (.RelationLifeUndeclared d.name)) ⦄ := by
    rcases d.lifecycle with _ | l
    · simp [run]
    · apply WP.spec_mono (keep_spec _ _ _)
      intro r hr
      simp [run, hr]
  step with hlife as ⟨o3, h3⟩
  have hend : ∀ (e : Option (alloc.vec.Vec Usize)) (o : alloc.vec.Vec ontology.Fault),
      (match e with
        | none => ok o
        | some ends => ontology.candidates.ends_faults v d.name (alloc.vec.Vec.deref ends) o)
      ⦃ o4 => o4.val = run (badM v) o.val
        ((optList e).flatMap (fun n => [.EndUndeclared d.name n, .EndTwice d.name n])) ⦄ := by
    intro e o
    rcases e with _ | e
    · simp [run, optList]
    · apply WP.spec_mono (ends_faults_spec v d.name (alloc.vec.Vec.deref e) o)
      intro r hr
      rw [hr, deref_val]
      rfl
  step with hend as ⟨o4, h4⟩
  apply WP.spec_mono (hend d.dst o4)
  intro res hres
  rw [hres, h4, h3, h2, h1]
  simp only [run, relC, List.foldl_append, List.foldl_cons, List.foldl_nil]

theorem kinds_faults_loop_spec (v : ontology.Vocabulary) 
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ v.kinds.val.length)
    (hout : out.val = run (badM v) o0.val ((v.kinds.val.take i.val).flatMap (kindC v))) :
    ontology.candidates.kinds_faults_loop v out i ⦃ res =>
      res.val = run (badM v) o0.val (v.kinds.val.flatMap (kindC v)) ⦄ := by
  unfold ontology.candidates.kinds_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => v.kinds.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ v.kinds.val.length ∧
      p.1.val = run (badM v) o0.val ((v.kinds.val.take p.2.val).flatMap (kindC v)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.kinds_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < v.kinds.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with kind_faults_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.flatMap_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.kinds.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem kinds_faults_spec (v : ontology.Vocabulary) 
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.kinds_faults v out ⦃ res =>
      res.val = run (badM v) out.val (v.kinds.val.flatMap (kindC v)) ⦄ := by
  unfold ontology.candidates.kinds_faults
  exact kinds_faults_loop_spec v out out 0#usize (by simp) (by simp [run])


theorem relations_faults_loop_spec (v : ontology.Vocabulary) 
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ v.relations.val.length)
    (hout : out.val = run (badM v) o0.val ((v.relations.val.take i.val).flatMap (relC))) :
    ontology.candidates.relations_faults_loop v out i ⦃ res =>
      res.val = run (badM v) o0.val (v.relations.val.flatMap (relC)) ⦄ := by
  unfold ontology.candidates.relations_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => v.relations.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ v.relations.val.length ∧
      p.1.val = run (badM v) o0.val ((v.relations.val.take p.2.val).flatMap (relC)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.relations_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < v.relations.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with relation_faults_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.flatMap_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.relations.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem relations_faults_spec (v : ontology.Vocabulary) 
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.relations_faults v out ⦃ res =>
      res.val = run (badM v) out.val (v.relations.val.flatMap (relC)) ⦄ := by
  unfold ontology.candidates.relations_faults
  exact relations_faults_loop_spec v out out 0#usize (by simp) (by simp [run])


theorem lifes_faults_loop_spec (v : ontology.Vocabulary) 
    (o0 out : alloc.vec.Vec ontology.Fault) (i : Usize) (hi : i.val ≤ v.lifecycles.val.length)
    (hout : out.val = run (badM v) o0.val ((v.lifecycles.val.take i.val).flatMap (lifeC))) :
    ontology.candidates.lifes_faults_loop v out i ⦃ res =>
      res.val = run (badM v) o0.val (v.lifecycles.val.flatMap (lifeC)) ⦄ := by
  unfold ontology.candidates.lifes_faults_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec ontology.Fault × Usize => v.lifecycles.val.length - p.2.val)
    (fun p : alloc.vec.Vec ontology.Fault × Usize => p.2.val ≤ v.lifecycles.val.length ∧
      p.1.val = run (badM v) o0.val ((v.lifecycles.val.take p.2.val).flatMap (lifeC)))
  · rintro ⟨out, i⟩ ⟨hi, hout⟩
    unfold ontology.candidates.lifes_faults_loop.body
    dsimp only at hi hout ⊢
    split
    · rename_i hlt
      have hl : i.val < v.lifecycles.val.length := by scalar_tac
      have ht := List.take_succ_eq_append_getElem hl
      step as ⟨y, hy⟩
      step with life_faults_spec as ⟨o1, h1⟩
      step as ⟨i1, hi1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi1, ht, List.flatMap_append]
      simp only [run, List.foldl_append] at hout h1 ⊢
      rw [← hout, ← hy]
      simp [h1]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = v.lifecycles.val.length := by scalar_tac
      rw [hout, this, List.take_length]
  · exact ⟨hi, hout⟩

theorem lifes_faults_spec (v : ontology.Vocabulary) 
    (out : alloc.vec.Vec ontology.Fault) :
    ontology.candidates.lifes_faults v out ⦃ res =>
      res.val = run (badM v) out.val (v.lifecycles.val.flatMap (lifeC)) ⦄ := by
  unfold ontology.candidates.lifes_faults
  exact lifes_faults_loop_spec v out out 0#usize (by simp) (by simp [run])


theorem check_spec (v : ontology.Vocabulary) :
    ontology.candidates.check v ⦃ res => res.val = run (badM v) [] (candM v) ⦄ := by
  unfold ontology.candidates.check
  step with kinds_faults_spec as ⟨o1, h1⟩
  step with relations_faults_spec as ⟨o2, h2⟩
  apply WP.spec_mono (lifes_faults_spec v o2)
  intro res hres
  rw [hres, h2, h1]
  simp [run, candM, List.foldl_append]

/-- `check` terminates and never fails, whatever the vocabulary. -/
theorem check_total (v : ontology.Vocabulary) :
    ontology.candidates.check v ⦃ _ => True ⦄ := by
  apply WP.spec_mono (check_spec v)
  intro _ _
  trivial

/-- The verdict: `Tri.not` of `search` over the faults. -/
def wellFormedOf (whole faulty : Bool) : guard.Fact :=
  if faulty then .Unmet else if whole then .Met else .Unknown

theorem well_formed_spec (whole faulty : Bool) :
    ontology.well_formed whole faulty ⦃ r => r = wellFormedOf whole faulty ⦄ := by
  unfold ontology.well_formed
  step with Core.Account.search_spec as ⟨f, hf⟩
  cases whole <;> cases faulty <;> simp_all [Core.Account.searchF, wellFormedOf]

/-- A vocabulary that did not read whole is never well formed: an
unsuccessful normalization is never an empty success. -/
theorem normalization_not_empty_success (faulty : Bool) :
    ontology.well_formed false faulty ⦃ r => r ≠ .Met ⦄ := by
  apply WP.spec_mono (well_formed_spec false faulty)
  intro r hr
  subst hr
  cases faulty <;> simp [wellFormedOf]


end Writfold.Core.Ontology
