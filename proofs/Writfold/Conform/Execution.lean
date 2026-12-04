import Calculus.Execution
import Writfold.Conform.Search
import Writfold.Conform.Words
import Writfold.Instance

/-!
# A question of the execution view, linked to the calculus (#358)

`writfold kb agent view --from NODE --rel REL [--to NODE]` asks the one
judgment `find --where`'s `out:R` reads, `instance::interpret` (#357), over
the view's edges. What ties the two is the gather, stated once as a
hypothesis and never proved here (the trusted reader,
`crates/writfold-kb/src/execution/ask.rs`): `HopIs`, what the kernel is
handed for one edge. Each node and each relation is a position, distinct
names are distinct positions, a link is never closed and its lifecycle is
told (an edge of the view has none), and a target that did not resolve, or
resolved to two definitions, is `Missing`. Under it:

- `execution_ask_implements` (laws V, U): the ends `interpret` returns are
  `Calculus.Execution.askEnds` of the view's edges and `out:R` is
  `Calculus.Execution.ask`, so the question's theorems
  (`execution_ask_end_has_source`, `execution_ask_none_needs_whole`, ...)
  hold of the shipped answer.
- `execution_ask_to_implements`: a question about a named end is
  `Calculus.Execution.askTo` over the same value.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- What the kernel is handed for one edge of the view: the node it is from
as a position, its relation as a position, never closed and not over, and
the position of the definition it resolved to, or `Missing` when it did not
resolve to one. -/
def HopIs (node rn : Usize → String) (dn : Usize → Calculus.Execution.Def)
    (l : instance.Link) (h : Calculus.Execution.Hop) : Prop :=
  (∃ i, l.from = .One i ∧ node i = h.src) ∧ rn l.rel = h.rel ∧
  l.closed = false ∧ l.last = false ∧
  match h.target with
  | .one d => ∃ t, l.to = .One t ∧ dn t = d
  | .none => l.to = .Missing
  | .ambiguous => l.to = .Missing

/-- One link of `ends_of`'s loop is one step of the question's fold. -/
theorem hop_step (maybe : List Usize) (s rel : Usize) (node rn : Usize → String)
    (dn : Usize → Calculus.Execution.Def) (hnode : ∀ i j, node i = node j → i = j)
    (hrn : ∀ i j, rn i = rn j → i = j) (l : instance.Link) (h : Calculus.Execution.Hop)
    (hl : HopIs node rn dn l h) (acc : List Usize × Bool) :
    ((Core.Instance.endsStep maybe s rel true acc l).1.map dn,
      (Core.Instance.endsStep maybe s rel true acc l).2) =
      Calculus.Execution.askStep (node s) (rn rel) (acc.1.map dn, acc.2) h := by
  obtain ⟨⟨i, hf, hi⟩, hr, hc, hla, ht⟩ := hl
  unfold Core.Instance.endsStep Calculus.Execution.askStep
  by_cases hrel : l.rel = rel
  · have hr' : h.rel = rn rel := by rw [← hr, hrel]
    by_cases hs : i = s
    · subst hs
      have hsrc : h.src = node i := hi.symm
      rw [if_pos hrel, if_pos ⟨hsrc, hr'⟩, hf, hc, hla]
      simp only [Core.Instance.fromIsF, Core.Vocab.liveOf, ite_true, Bool.false_eq_true,
        ite_false]
      cases htg : h.target with
      | one d =>
        rw [htg] at ht
        obtain ⟨t, hto, hdt⟩ := ht
        rw [hto]
        simp [hdt]
      | none =>
        rw [htg] at ht
        rw [ht]
      | ambiguous =>
        rw [htg] at ht
        rw [ht]
    · have hn : ¬(h.src = node s ∧ h.rel = rn rel) := fun ⟨h1, _⟩ =>
        hs (hnode _ _ (hi.trans h1))
      rw [if_pos hrel, if_neg hn, hf]
      simp [Core.Instance.fromIsF, hs]
  · have hn : ¬(h.src = node s ∧ h.rel = rn rel) := fun ⟨_, h2⟩ =>
      hrel (hrn _ _ (hr.trans h2))
    rw [if_neg hrel, if_neg hn]

/-- `ends_of`'s loop over the view's links is the question's fold. -/
theorem hops_fold (maybe : List Usize) (s rel : Usize) (node rn : Usize → String)
    (dn : Usize → Calculus.Execution.Def) (hnode : ∀ i j, node i = node j → i = j)
    (hrn : ∀ i j, rn i = rn j → i = j) :
    ∀ (ls : List instance.Link) (hs : List Calculus.Execution.Hop),
      List.Forall₂ (HopIs node rn dn) ls hs → ∀ (acc : List Usize × Bool),
        ((ls.foldl (Core.Instance.endsStep maybe s rel true) acc).1.map dn,
          (ls.foldl (Core.Instance.endsStep maybe s rel true) acc).2) =
          hs.foldl (Calculus.Execution.askStep (node s) (rn rel)) (acc.1.map dn, acc.2)
  | [], [], .nil, _ => rfl
  | l :: ls, h :: hs, .cons hl hrest, acc => by
    rw [List.foldl_cons, List.foldl_cons, ← hop_step maybe s rel node rn dn hnode hrn l h hl acc]
    exact hops_fold maybe s rel node rn dn hnode hrn ls hs hrest _

/-- Laws V and U over the view: asked of a node and a relation, the one call
returns `askEnds` of the view's edges, and `out:R` is `ask`. -/
theorem execution_ask_implements (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (t : instance.Told) (hs : List Calculus.Execution.Hop)
    (node rn : Usize → String) (dn : Usize → Calculus.Execution.Def)
    (hnode : ∀ i j, node i = node j → i = j) (hrn : ∀ i j, rn i = rn j → i = j)
    (hl : List.Forall₂ (HopIs node rn dn) links.val hs) (hlc : t.lifecycle = true) :
    instance.interpret links maybe s rel none t ⦃ r =>
      (r.ends.ends.val.map dn, r.ends.whole) =
          Calculus.Execution.askEnds t.whole hs (node s) (rn rel) ∧
        factTri r.out = Calculus.Execution.ask t.whole hs (node s) (rn rel) ⦄ := by
  apply WP.spec_mono (Core.Instance.interpret_spec links maybe s rel none t)
  rintro r ⟨he, ho, _, _⟩
  have hf := hops_fold maybe.val s rel node rn dn hnode hrn links.val hs hl ([], t.whole)
  unfold Core.Instance.endsF at he
  rw [hlc] at he
  have h1 := congrArg Prod.fst he
  have h2 := congrArg Prod.snd he
  simp only at h1 h2
  have heq : (r.ends.ends.val.map dn, r.ends.whole) =
      Calculus.Execution.askEnds t.whole hs (node s) (rn rel) := by
    rw [h1, h2, hf]
    rfl
  refine ⟨heq, ?_⟩
  rw [ho, searchF_is_search, Calculus.Execution.ask, Calculus.atLeastOne, ← heq]
  simp

/-- A question about a named end: the search over the same value, when
distinct positions name distinct definitions. -/
theorem execution_ask_to_implements (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel tp : Usize) (t : instance.Told) (hs : List Calculus.Execution.Hop)
    (node rn : Usize → String) (dn : Usize → Calculus.Execution.Def)
    (hnode : ∀ i j, node i = node j → i = j) (hrn : ∀ i j, rn i = rn j → i = j)
    (hdn : ∀ i j, dn i = dn j → i = j)
    (hl : List.Forall₂ (HopIs node rn dn) links.val hs) (hlc : t.lifecycle = true) :
    instance.interpret links maybe s rel none t ⦃ r =>
      Calculus.search r.ends.whole (decide (tp ∈ r.ends.ends.val)) =
        Calculus.Execution.askTo t.whole hs (node s) (rn rel) (dn tp) ⦄ := by
  apply WP.spec_mono (execution_ask_implements links maybe s rel t hs node rn dn hnode hrn hl hlc)
  rintro r ⟨heq, _⟩
  rw [Calculus.Execution.askTo, ← heq]
  have hm : (tp ∈ r.ends.ends.val) ↔ (dn tp ∈ r.ends.ends.val.map dn) := by
    constructor
    · intro h; exact List.mem_map_of_mem h
    · intro h
      obtain ⟨x, hx, hxe⟩ := List.mem_map.mp h
      rw [← hdn _ _ hxe]; exact hx
  by_cases h : tp ∈ r.ends.ends.val
  · simp [h, hm.mp h]
  · have h' : dn tp ∉ r.ends.ends.val.map dn := fun h2 => h (hm.mpr h2)
    simp [h, h']

end Writfold.Core.Conform
