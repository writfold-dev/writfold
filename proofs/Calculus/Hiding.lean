import Calculus.Where
/-!
# Hiding declarations never flips a judgment (#1660)

When some files in the vocabulary directories did not read, the vocabulary
that read (`v''`) is a sub-vocabulary of the fuller vocabulary (`v'`), with
any directory that lost a declaration marked not whole (`Hides v'' v'`).
Under unique names in `v'`, hiding never flips any judgment:

- `check_hiding`: `Ontology.check` adds no fault when declarations are hidden.
- `assetPlaces_no_new_misfit`, `assetPlaces_misfit_leaves_unknown`,
  `assetPlaces_no_new_fits_or_free`, `fit_hiding`: every asset place and
  the asset's fit stay equal or move to `untyped`.
- `linkPlaces_no_new_misfit`, `linkPlaces_misfit_leaves_unknown`,
  `linkPlaces_no_new_fits_or_free`, `linkFit_hiding`: the same for a
  relationship.
- `listedEnd_hiding`, `hasAtom_hiding`, `outAtom_hiding`, `inAtom_hiding`,
  `fitAtom_hiding` (`w ≠ .untyped`): every query atom stays equal or moves
  to `unknown`.
-/
namespace Calculus.Instance

open Calculus.Ontology

/-- `v'' ⊑ v'`: each directory's read declarations are a sublist of `v'`'s,
any directory that lost one has its `whole` flag false, flags only go down,
and `v'` has unique names in each directory (#1660). -/
structure Hides (v'' v' : Vocabulary) : Prop where
  kinds : v''.kinds.Sublist v'.kinds
  relations : v''.relations.Sublist v'.relations
  lifecycles : v''.lifecycles.Sublist v'.lifecycles
  kindsWhole : v''.kindsWhole = true → v'.kindsWhole = true ∧ v''.kinds = v'.kinds
  relationsWhole : v''.relationsWhole = true → v'.relationsWhole = true ∧ v''.relations = v'.relations
  lifecyclesWhole : v''.lifecyclesWhole = true → v'.lifecyclesWhole = true ∧ v''.lifecycles = v'.lifecycles
  unique : (v'.kinds.map (·.name)).Nodup ∧ (v'.relations.map (·.name)).Nodup ∧
    (v'.lifecycles.map (·.name)).Nodup

/-! ## Lookup and climb under hiding -/

private theorem find?_eq_of_mem_nodup {α : Type} {f : α → String} {l : List α} {x : α}
    (hnd : (l.map f).Nodup) (hx : x ∈ l) : l.find? (fun d => f d = f x) = some x := by
  induction l with
  | nil => cases hx
  | cons a rest ih =>
    simp only [List.map_cons, List.nodup_cons] at hnd
    simp only [List.find?_cons]
    rcases List.mem_cons.mp hx with rfl | hmem
    · simp
    · have hne : f a ≠ f x := fun h => hnd.1 (h ▸ List.mem_map_of_mem hmem)
      simp [hne, ih hnd.2 hmem]

private theorem find?_of_sublist_nodup {α : Type} {f : α → String} {l1 l2 : List α} {k : String}
    {d : α} (hsub : l1.Sublist l2) (hnd : (l2.map f).Nodup)
    (hf : l1.find? (fun x => f x = k) = some d) :
    l2.find? (fun x => f x = k) = some d := by
  have hmem : d ∈ l2 := hsub.subset (List.mem_of_find?_eq_some hf)
  have hfk : f d = k := by simpa using List.find?_some hf
  rw [← hfk]
  exact find?_eq_of_mem_nodup hnd hmem

private theorem kindDecl_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') {k : Name} {d : KindDecl}
    (h : v''.kindDecl k = some d) : v'.kindDecl k = some d :=
  find?_of_sublist_nodup hh.kinds hh.unique.1 h

private theorem relationDecl_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') {r : Name} {d : RelationDecl}
    (h : v''.relationDecl r = some d) : v'.relationDecl r = some d :=
  find?_of_sublist_nodup hh.relations hh.unique.2.1 h

private theorem lifeDecl_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') {l : Name} {d : LifeDecl}
    (h : v''.lifeDecl l = some d) : v'.lifeDecl l = some d :=
  find?_of_sublist_nodup hh.lifecycles hh.unique.2.2 h

private theorem up_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (k : Name) :
    v''.up k = v'.up k ∨ v''.up k = .unread := by
  unfold Vocabulary.up
  cases hk : v''.kinds.find? (fun d => d.name = k) with
  | none => exact Or.inr rfl
  | some d =>
    have hk' := kindDecl_hiding hh hk
    unfold Vocabulary.kindDecl at hk'
    rw [hk']
    exact Or.inl rfl

private theorem climb_head {α : Type} (up : α → Up α) :
    ∀ n k, ∃ tail, (climb up n k).1 = k :: tail
  | 0, _ => ⟨[], rfl⟩
  | n + 1, k => by
    unfold climb
    cases up k <;> simp

private theorem climb_hiding_aux {v'' v' : Vocabulary} (hh : Hides v'' v') :
    ∀ (n m : Nat), n ≤ m → ∀ (k : Name),
      (climb v''.up n k).1 <+: (climb v'.up m k).1 ∧
      ((climb v''.up n k).1.filterMap v''.kindDecl <+: (climb v'.up m k).1.filterMap v'.kindDecl) ∧
      ((climb v''.up n k).2 = true →
        climb v''.up n k = climb v'.up m k ∧
        (climb v''.up n k).1.filterMap v''.kindDecl = (climb v'.up m k).1.filterMap v'.kindDecl)
  | 0, m, _, k => by
    obtain ⟨tail, ht⟩ := climb_head v'.up m k
    refine ⟨?_, ?_, by simp [climb]⟩
    · simp only [climb, ht]; exact ⟨tail, rfl⟩
    · simp only [climb, ht, List.filterMap_cons, List.filterMap_nil]
      cases hk : v''.kindDecl k with
      | none => exact List.nil_prefix
      | some d =>
        rw [kindDecl_hiding hh hk]
        exact List.cons_prefix_cons.mpr ⟨rfl, List.nil_prefix⟩
  | n + 1, m, hle, k => by
    obtain ⟨m', rfl⟩ : ∃ m', m = m' + 1 := ⟨m - 1, by omega⟩
    have hle' : n ≤ m' := by omega
    cases hk : v''.kindDecl k with
    | none =>
      have hu : v''.up k = .unread := by unfold Vocabulary.up Vocabulary.kindDecl at *; rw [hk]
      obtain ⟨tail, ht⟩ := climb_head v'.up (m' + 1) k
      refine ⟨?_, ?_, by simp [climb, hu]⟩
      · rw [show (climb v''.up (n + 1) k).1 = [k] by simp [climb, hu], ht]
        exact ⟨tail, rfl⟩
      · simp [climb, hu, hk]
    | some d =>
      have hk' := kindDecl_hiding hh hk
      have hu'' : v''.up k = match d.parent with | none => Up.root | some p => Up.parent p := by
        unfold Vocabulary.up
        change (match v''.kindDecl k with
          | none => Up.unread
          | some d => match d.parent with | none => Up.root | some p => Up.parent p) = _
        rw [hk]
      have hu' : v'.up k = match d.parent with | none => Up.root | some p => Up.parent p := by
        unfold Vocabulary.up
        change (match v'.kindDecl k with
          | none => Up.unread
          | some d => match d.parent with | none => Up.root | some p => Up.parent p) = _
        rw [hk']
      cases hp : d.parent with
      | none =>
        rw [hp] at hu'' hu'
        simp [climb, hu'', hu', hk, hk']
      | some p =>
        rw [hp] at hu'' hu'
        have ih := climb_hiding_aux hh n m' hle' p
        simp only [climb, hu'', hu', List.filterMap_cons, hk, hk']
        refine ⟨List.cons_prefix_cons.mpr ⟨rfl, ih.1⟩,
          List.cons_prefix_cons.mpr ⟨rfl, ih.2.1⟩, fun hw => ?_⟩
        obtain ⟨heq, hfm⟩ := ih.2.2 hw
        exact ⟨by rw [heq], by rw [hfm]⟩

private theorem chain_prefix {v'' v' : Vocabulary} (hh : Hides v'' v') (k : Name) :
    v''.chain k <+: v'.chain k :=
  (climb_hiding_aux hh v''.kinds.length v'.kinds.length hh.kinds.length_le k).1

private theorem chainDecls_prefix {v'' v' : Vocabulary} (hh : Hides v'' v') (k : Name) :
    v''.chainDecls k <+: v'.chainDecls k :=
  (climb_hiding_aux hh v''.kinds.length v'.kinds.length hh.kinds.length_le k).2.1

private theorem climb_whole_eq {v'' v' : Vocabulary} (hh : Hides v'' v') (k : Name)
    (hw : (climb v''.up v''.kinds.length k).2 = true) :
    climb v''.up v''.kinds.length k = climb v'.up v'.kinds.length k ∧
    v''.chainDecls k = v'.chainDecls k :=
  (climb_hiding_aux hh v''.kinds.length v'.kinds.length hh.kinds.length_le k).2.2 hw

/-! ## Faults under hiding -/

private theorem count_sublist_le {α : Type} [BEq α] [LawfulBEq α] {l1 l2 : List α}
    (hsub : l1.Sublist l2) (x : α) : l1.count x ≤ l2.count x := by
  induction hsub with
  | slnil => exact Nat.le_refl _
  | cons a _ ih =>
    simp only [List.count_cons]
    split <;> omega
  | cons_cons a _ ih =>
    simp only [List.count_cons]
    split <;> omega

/-- **Hiding declarations adds no fault**: every fault reported by
`Ontology.check` on `v''` is already reported on `v'` (#1660). -/
theorem check_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (f : Fault)
    (hf : f ∈ Ontology.check v'') : f ∈ Ontology.check v' := by
  unfold Ontology.check at hf ⊢
  obtain ⟨hcand, hbad⟩ := List.mem_filter.mp hf
  refine List.mem_filter.mpr ⟨?_, ?_⟩
  · simp only [candidates, List.mem_append, List.mem_flatMap] at hcand ⊢
    rcases hcand with (⟨d, hd, hkd⟩ | ⟨d, hd, hrd⟩) | ⟨d, hd, hld⟩
    · refine Or.inl (Or.inl ⟨d, hh.kinds.subset hd, ?_⟩)
      simp only [kindCandidates, List.mem_append, List.mem_map, List.mem_flatMap] at hkd ⊢
      rcases hkd with (((h | h) | h) | ⟨a, ha, rfl⟩) | h
      · exact Or.inl (Or.inl (Or.inl (Or.inl h)))
      · exact Or.inl (Or.inl (Or.inl (Or.inr h)))
      · exact Or.inl (Or.inl (Or.inr h))
      · exact Or.inl (Or.inr ⟨a, hh.kinds.subset ha, rfl⟩)
      · exact Or.inr h
    · exact Or.inl (Or.inr ⟨d, hh.relations.subset hd, hrd⟩)
    · exact Or.inr ⟨d, hh.lifecycles.subset hd, hld⟩
  · cases f <;> simp only [Fault.bad] at hbad ⊢
    · have hnd := List.nodup_iff_count.mp hh.unique.1 ‹_›
      have hle := count_sublist_le (hh.kinds.map (·.name)) ‹_›
      simp at hbad; omega
    · have hnd := List.nodup_iff_count.mp hh.unique.2.1 ‹_›
      have hle := count_sublist_le (hh.relations.map (·.name)) ‹_›
      simp at hbad; omega
    · have hnd := List.nodup_iff_count.mp hh.unique.2.2 ‹_›
      have hle := count_sublist_le (hh.lifecycles.map (·.name)) ‹_›
      simp at hbad; omega
    · simp only [Bool.and_eq_true, List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨⟨hwk, ⟨d, hd, hdn, hdp⟩⟩, hnp⟩ := hbad
      obtain ⟨hwk', heq⟩ := hh.kindsWhole hwk
      rw [heq] at hd
      exact ⟨⟨hwk', ⟨d, hd, hdn, hdp⟩⟩, by simpa [Vocabulary.kindNames, heq] using hnp⟩
    · simp only [Bool.and_eq_true, List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨hwk, ⟨d, hd, hdn, hcb⟩⟩ := hbad
      obtain ⟨hwk', heq⟩ := hh.kindsWhole hwk
      refine ⟨hwk', ⟨d, hh.kinds.subset hd, hdn, ?_⟩⟩
      have hup : v''.up = v'.up := by funext x; simp [Vocabulary.up, heq]
      rw [← hup, ← heq]; exact hcb
    · simp only [Bool.and_eq_true, List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨⟨hwl, ⟨d, hd, hdn, hdl⟩⟩, hnl⟩ := hbad
      obtain ⟨hwl', heq⟩ := hh.lifecyclesWhole hwl
      exact ⟨⟨hwl', ⟨d, hh.kinds.subset hd, hdn, hdl⟩⟩, by simpa [Vocabulary.lifeNames, heq] using hnl⟩
    · simp only [Bool.and_eq_true, List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨⟨hwl, ⟨d, hd, hdn, hdl⟩⟩, hnl⟩ := hbad
      obtain ⟨hwl', heq⟩ := hh.lifecyclesWhole hwl
      exact ⟨⟨hwl', ⟨d, hh.relations.subset hd, hdn, hdl⟩⟩, by simpa [Vocabulary.lifeNames, heq] using hnl⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.relations.subset hd, hrest⟩
    · simp only [Bool.and_eq_true, List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨⟨hwk, ⟨d, hd, hrest⟩⟩, hnk⟩ := hbad
      obtain ⟨hwk', heq⟩ := hh.kindsWhole hwk
      exact ⟨⟨hwk', ⟨d, hh.relations.subset hd, hrest⟩⟩, by simpa [Vocabulary.kindNames, heq] using hnk⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.relations.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.kinds.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.kinds.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.kinds.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.kinds.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hdn, e, he, hen, hch, hrest⟩ := hbad
      exact ⟨d, hh.kinds.subset hd, hdn, e, hh.kinds.subset he, hen,
        (chain_prefix hh _).subset hch, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩
    · simp only [List.any_eq_true, decide_eq_true_eq] at hbad ⊢
      obtain ⟨d, hd, hrest⟩ := hbad; exact ⟨d, hh.lifecycles.subset hd, hrest⟩

/-! ## Component monotonicity helpers -/

private theorem search_hiding {w'' w' p'' p' : Bool}
    (hw : w'' = true → w' = true ∧ p'' = p') (hp : p'' = true → p' = true) :
    search w'' p'' = search w' p' ∨ search w'' p'' = .unknown := by
  cases p''
  · cases w''
    · exact Or.inr rfl
    · obtain ⟨hw', hpe⟩ := hw rfl
      rw [hw', ← hpe]; exact Or.inl rfl
  · rw [hp rfl]; exact Or.inl (by simp [search])

private theorem placed_hiding {d'' d' l'' l' : Tri}
    (hd : d'' = d' ∨ d'' = .unknown) (hl : l'' = l' ∨ l'' = .unknown) :
    placed d'' l'' = placed d' l' ∨ placed d'' l'' = .untyped := by
  rcases hd with rfl | rfl <;> rcases hl with rfl | rfl
  · exact Or.inl rfl
  · cases d'' <;> simp [placed]
  · simp [placed]
  · simp [placed]

private theorem findSome?_prefix {α β : Type} {f : α → Option β} {l1 l2 : List α} {b : β}
    (hp : l1 <+: l2) (h : l1.findSome? f = some b) : l2.findSome? f = some b := by
  obtain ⟨t, rfl⟩ := hp
  induction l1 with
  | nil => simp at h
  | cons x xs ih =>
    simp only [List.cons_append, List.findSome?_cons] at h ⊢
    cases hx : f x with
    | some y => rw [hx] at h; exact h
    | none => rw [hx] at h; exact ih h

/-- A named lifecycle's table stays equal or becomes unread under hiding (#1660). -/
theorem table_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (n : Option Name) :
    Table.of v'' n = Table.of v' n ∨ Table.of v'' n = .unread := by
  cases n with
  | none => exact Or.inl rfl
  | some l =>
    simp only [Table.of]
    cases h : v''.lifeDecl l with
    | none => exact Or.inr rfl
    | some d => rw [lifeDecl_hiding hh h]; exact Or.inl rfl

/-- An asset's lifecycle table stays equal or becomes unread under hiding (#1660). -/
theorem assetTable_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (a : Asset) :
    assetTable v'' a = assetTable v' a ∨ assetTable v'' a = .unread := by
  unfold assetTable
  cases a.kind with
  | none => exact Or.inl rfl
  | some w =>
    dsimp only
    cases hk : v''.kindDecl w with
    | none =>
      cases hwk : v''.kindsWhole with
      | false => exact Or.inr rfl
      | true =>
        obtain ⟨hwk', heq⟩ := hh.kindsWhole hwk
        have hk' : v'.kindDecl w = none := by unfold Vocabulary.kindDecl at *; rw [← heq]; exact hk
        rw [hk', hwk']; exact Or.inl rfl
    | some d =>
      rw [kindDecl_hiding hh hk]
      dsimp only
      cases hfs : (v''.chainDecls w).findSome? (·.lifecycle) with
      | some l =>
        rw [findSome?_prefix (chainDecls_prefix hh w) hfs]
        exact table_hiding hh (some l)
      | none =>
        cases hcw : (climb v''.up v''.kinds.length w).2 with
        | false => exact Or.inr rfl
        | true =>
          obtain ⟨hceq, hdeq⟩ := climb_whole_eq hh w hcw
          rw [← hdeq, hfs, ← hceq, hcw]
          exact Or.inl rfl

/-- A link's lifecycle table stays equal or becomes unread under hiding (#1660). -/
theorem linkTable_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (rel : Name) :
    linkTable v'' (v''.relationDecl rel) = linkTable v' (v'.relationDecl rel) ∨
    linkTable v'' (v''.relationDecl rel) = .unread := by
  unfold linkTable
  cases hr : v''.relationDecl rel with
  | some r =>
    rw [relationDecl_hiding hh hr]
    exact table_hiding hh r.lifecycle
  | none =>
    cases hwr : v''.relationsWhole with
    | false => exact Or.inr rfl
    | true =>
      obtain ⟨hwr', heq⟩ := hh.relationsWhole hwr
      have hr' : v'.relationDecl rel = none := by
        unfold Vocabulary.relationDecl at *; rw [← heq]; exact hr
      rw [hr', hwr']; exact Or.inl rfl

/-- Whether an end's kind is listed never flips under hiding (#1660). -/
theorem listedEnd_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (ws : List Name) (k : Name) :
    listedEnd v'' ws k = listedEnd v' ws k ∨ listedEnd v'' ws k = .unknown := by
  unfold listedEnd
  by_cases hk'' : k ∈ v''.kindNames
  · have hk' : k ∈ v'.kindNames := (hh.kinds.map (·.name)).subset hk''
    rw [if_pos hk'', if_pos hk']
    unfold isA
    apply search_hiding
    · intro hw
      obtain ⟨hceq, _⟩ := climb_whole_eq hh k hw
      have hch : (climb v''.up v''.kinds.length k).1 = (climb v'.up v'.kinds.length k).1 := by
        rw [hceq]
      have hwh : (climb v'.up v'.kinds.length k).2 = true := by rw [← hceq, hw]
      exact ⟨hwh, by rw [hch]⟩
    · intro ha
      simp only [List.any_eq_true, decide_eq_true_eq] at ha ⊢
      obtain ⟨x, hx, hxw⟩ := ha
      exact ⟨x, (chain_prefix hh k).subset hx, hxw⟩
  · rw [if_neg hk'']
    by_cases hk' : k ∈ v'.kindNames
    · rw [if_pos hk']
      cases hwk : v''.kindsWhole with
      | true =>
        obtain ⟨_, heq⟩ := hh.kindsWhole hwk
        exact absurd (by simpa [Vocabulary.kindNames, heq] using hk') hk''
      | false =>
        by_cases hkw : k ∈ ws
        · left
          have hmem : k ∈ (climb v'.up v'.kinds.length k).1 := by
            obtain ⟨t, ht⟩ := climb_head v'.up v'.kinds.length k
            rw [ht]; exact List.mem_cons_self
          have hany : (climb v'.up v'.kinds.length k).1.any (fun x => decide (x ∈ ws)) = true :=
            List.any_eq_true.mpr ⟨k, hmem, by simpa using hkw⟩
          simp [search, hkw, isA, hany]
        · right; simp [search, hkw]
    · rw [if_neg hk']
      apply search_hiding
      · intro hwk; exact ⟨(hh.kindsWhole hwk).1, rfl⟩
      · intro h; exact h

/-- Whether a relation's `from` takes an asset never flips under hiding (#1660). -/
theorem takes_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (r : RelationDecl)
    (kind : Option Name) :
    v''.takes r kind = v'.takes r kind ∨ v''.takes r kind = .unknown := by
  unfold Vocabulary.takes
  cases r.src <;> cases kind
  · exact Or.inl rfl
  · exact Or.inl rfl
  · exact Or.inl rfl
  · exact listedEnd_hiding hh _ _

/-- Key presence never flips when ancestor fields are hidden (#1660). -/
theorem presence_hiding (a : Asset) {ts'' ts' : List String} {w'' w' : Bool}
    (hsub : ∀ k ∈ ts'', k ∈ ts') (hw : w'' = true → w' = true ∧ ts'' = ts') (key : String) :
    a.presence ts'' w'' key = a.presence ts' w' key ∨ a.presence ts'' w'' key = .unknown := by
  unfold Asset.presence Held.presence
  cases hh : a.held key <;> try (simp [Held.present]; done)
  -- Only `.bool` depends on `typed` and `whole`!
  by_cases ht'' : key ∈ ts''
  · have ht' := hsub key ht''
    simp [Held.present, ht'', ht']
  · cases w''
    · right; simp [Held.present, ht'']
    · obtain ⟨hw', hteq⟩ := hw rfl
      rw [hw', ← hteq]
      left; rfl

/-- An asset's kind place never flips when kind files are hidden (#1660). -/
theorem kindPlace_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (a : Asset) :
    kindPlace v'' a = kindPlace v' a ∨ kindPlace v'' a = .untyped := by
  unfold kindPlace
  apply placed_hiding
  · apply search_hiding
    · intro hw; obtain ⟨hw', heq⟩ := hh.kindsWhole hw; exact ⟨hw', by rw [heq]⟩
    · intro hne
      simp only [Bool.not_eq_true', List.isEmpty_eq_false_iff_exists_mem] at hne ⊢
      obtain ⟨d, hd⟩ := hne; exact ⟨d, hh.kinds.subset hd⟩
  · cases a.kind with
    | none => exact Or.inr rfl
    | some w =>
      apply search_hiding
      · intro hw; obtain ⟨hw', heq⟩ := hh.kindsWhole hw; exact ⟨hw', by simp [Vocabulary.kindNames, heq]⟩
      · intro hm
        simp only [decide_eq_true_eq] at hm ⊢
        exact (hh.kinds.map (·.name)).subset hm

private theorem live_unread_le (t' : Table) (l : Link) :
    l.live .unread = l.live t' ∨ l.live .unread = .unknown := by
  unfold Link.live Table.finals live
  by_cases hc : l.state.getD "" ∈ closedWords
  · simp [hc]
  · right; simp [hc]

private theorem endsOf_table_hiding (v'' v' : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (ht : Table.of v'' r.lifecycle = Table.of v' r.lifecycle ∨ Table.of v'' r.lifecycle = .unread)
    (ask : Ask) :
    counted ask (endsOf v'' kb a r).2 (endsOf v'' kb a r).1 =
      counted ask (endsOf v' kb a r).2 (endsOf v' kb a r).1 ∨
    counted ask (endsOf v'' kb a r).2 (endsOf v'' kb a r).1 = .unknown := by
  rcases ht with heq | hun
  · left; simp [endsOf, heq]
  · -- When `Table.of v'' r.lifecycle = .unread`, no link is `.yes` under `.unread`!
    have hno_yes : ∀ l : Link, l.live .unread ≠ .yes := by
      intro l
      unfold Link.live Table.finals live
      by_cases hc : l.state.getD "" ∈ closedWords <;> simp [hc]
    have hempty : (endsOf v'' kb a r).1 = [] := by
      simp only [endsOf, hun, List.filterMap_eq_nil_iff, List.mem_filter, decide_eq_true_eq]
      rintro l ⟨_, hy⟩; exact absurd hy (hno_yes l)
    cases hw'' : (endsOf v'' kb a r).2 with
    | false =>
      right
      rw [hempty]
      cases ask <;> simp [counted, atLeastOne, atMostOne, differ, search, Tri.and]
    | true =>
      -- If `(endsOf v'' kb a r).2 = true`, then EVERY link in `ls` and `maybe` is `.no`
      -- under `.unread`, which means its state is in `closedWords`, so it is `.no` under `v'` too!
      have hclosed : ∀ l : Link, l.live .unread = .no → l.live (Table.of v' r.lifecycle) = .no := by
        intro l hno
        unfold Link.live Table.finals live at hno ⊢
        by_cases hc : l.state.getD "" ∈ closedWords
        · simp [hc]
        · simp [hc] at hno
      have hls_no : ∀ l ∈ kb.links, kb.fromIs l.src a.id = .yes → l.rel = r.name →
          l.live (Table.of v' r.lifecycle) = .no := by
        intro l hl hf hrel
        simp only [endsOf, hun, Bool.and_eq_true, List.all_eq_true, List.mem_filter,
          decide_eq_true_eq] at hw''
        have hne := hw''.1.1.2 l ⟨hl, hf, hrel⟩
        cases hu : l.live .unread with
        | no => exact hclosed l hu
        | yes => exact absurd hu (hno_yes l)
        | unknown => exact absurd hu hne
      have hmaybe_no : ∀ l ∈ kb.links, kb.fromIs l.src a.id = .unknown → l.rel = r.name →
          l.live (Table.of v' r.lifecycle) = .no := by
        intro l hl hf hrel
        simp only [endsOf, hun, Bool.and_eq_true, List.all_eq_true, List.mem_filter,
          decide_eq_true_eq] at hw''
        exact hclosed l (hw''.2 l ⟨hl, hf, hrel⟩)
      have hempty' : (endsOf v' kb a r).1 = [] := by
        simp only [endsOf, List.filterMap_eq_nil_iff, List.mem_filter, decide_eq_true_eq]
        rintro l ⟨⟨hl, hf, hrel⟩, hy⟩
        rw [hls_no l hl hf hrel] at hy; cases hy
      have hw' : (endsOf v' kb a r).2 = true := by
        simp only [endsOf, Bool.and_eq_true, List.all_eq_true, List.mem_filter,
          decide_eq_true_eq] at hw'' ⊢
        refine ⟨⟨⟨hw''.1.1.1, fun l ⟨hl, hf, hrel⟩ => by rw [hls_no l hl hf hrel]; simp⟩,
          fun l ⟨⟨hl, hf, hrel⟩, hy⟩ => by rw [hls_no l hl hf hrel] at hy; cases hy⟩,
          fun l ⟨hl, hf, hrel⟩ => hmaybe_no l hl hf hrel⟩
      left
      rw [hempty, hempty', hw']

/-! ## Per-place and Fit hiding laws (#1660) -/

private theorem statePlace_hiding (st : Option String) {t'' t' : Table}
    (ht : t'' = t' ∨ t'' = .unread) :
    (∀ p ∈ statePlace st t'', p = .misfit → .misfit ∈ statePlace st t') ∧
    (.misfit ∈ statePlace st t' → .misfit ∈ statePlace st t'' ∨ .untyped ∈ statePlace st t'') ∧
    (∀ p ∈ statePlace st t'', p = .fits → .fits ∈ statePlace st t') ∧
    (.fits ∈ statePlace st t' → .fits ∈ statePlace st t'' ∨ .untyped ∈ statePlace st t'') := by
  rcases ht with rfl | rfl
  · exact ⟨fun _ hp hm => hm ▸ hp, Or.inl, fun _ hp hf => hf ▸ hp, Or.inl⟩
  · cases st with
    | none => simp [statePlace]
    | some s =>
      simp only [statePlace, placed, List.mem_singleton]
      refine ⟨?_, ?_, ?_, ?_⟩
      · intro _ hp hm; rw [hp] at hm; cases hm
      · intro _; exact Or.inr (by simp)
      · intro _ hp hf; rw [hp] at hf; cases hf
      · intro _; exact Or.inr (by simp)

/-- Per-place hiding for asset places: no new misfit is introduced (#1660). -/
theorem assetPlaces_no_new_misfit {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (a : Asset)
    (hm : .misfit ∈ assetPlaces v'' kb a) : .misfit ∈ assetPlaces v' kb a := by
  unfold assetPlaces at hm ⊢
  simp only [List.mem_append, List.mem_singleton] at hm ⊢
  rcases hm with ((hkp | hkind) | hst) | hcnt
  · rcases kindPlace_hiding hh a with heq | hu
    · exact Or.inl (Or.inl (Or.inl (hkp.trans heq)))
    · rw [hu] at hkp; cases hkp
  · refine Or.inl (Or.inl (Or.inr ?_))
    cases ha : a.kind with
    | none => simp [ha] at hkind
    | some w =>
      simp only [ha] at hkind ⊢
      unfold kindPlaces at hkind ⊢
      cases hk : v''.kindDecl w with
      | none => rw [hk] at hkind; cases hkind
      | some d =>
        rw [hk] at hkind
        rw [kindDecl_hiding hh hk]
        simp only [List.mem_append] at hkind ⊢
        rcases hkind with (hreq | hfld) | hch
        · refine Or.inl (Or.inl ?_)
          unfold requiredPlaces at hreq ⊢
          obtain ⟨e, he, hmem⟩ := List.mem_flatMap.mp hreq
          obtain ⟨key, hkey, hfit⟩ := List.mem_map.mp hmem
          have hsub_t : ∀ k ∈ (v''.chainDecls w).flatMap (fun e => e.fields.map (·.key)),
              k ∈ (v'.chainDecls w).flatMap (fun e => e.fields.map (·.key)) := by
            intro k hk'
            obtain ⟨x, hx, hkx⟩ := List.mem_flatMap.mp hk'
            exact List.mem_flatMap.mpr ⟨x, (chainDecls_prefix hh w).subset hx, hkx⟩
          have hcw : (climb v''.up v''.kinds.length w).2 = true →
              (climb v'.up v'.kinds.length w).2 = true ∧
              (v''.chainDecls w).flatMap (fun e => e.fields.map (·.key)) =
                (v'.chainDecls w).flatMap (fun e => e.fields.map (·.key)) := by
            intro hw
            obtain ⟨hceq, hdeq⟩ := climb_whole_eq hh w hw
            exact ⟨by rw [← hceq, hw], by rw [hdeq]⟩
          rcases presence_hiding a hsub_t hcw key with heq | hu
          · rw [heq] at hfit
            exact List.mem_flatMap.mpr ⟨e, (chainDecls_prefix hh w).subset he,
              List.mem_map.mpr ⟨key, hkey, hfit⟩⟩
          · rw [hu] at hfit; simp [placed] at hfit
        · refine Or.inl (Or.inr ?_)
          unfold fieldPlaces at hfld ⊢
          obtain ⟨e, he, hmem⟩ := List.mem_flatMap.mp hfld
          exact List.mem_flatMap.mpr ⟨e, (chainDecls_prefix hh w).subset he, hmem⟩
        · unfold chainPlace at hch
          split at hch
          · cases hch
          · simp [placed] at hch
  · exact Or.inl (Or.inr ((statePlace_hiding a.state (assetTable_hiding hh a)).1 .misfit hst rfl))
  · refine Or.inr ?_
    unfold countPlaces at hcnt ⊢
    simp only [List.mem_append] at hcnt ⊢
    rcases hcnt with hun | hrel
    · split at hun
      · cases hun
      · simp [placed] at hun
    · refine Or.inr ?_
      obtain ⟨r, hr, hfm⟩ := List.mem_filterMap.mp hrel
      refine List.mem_filterMap.mpr ⟨r, hh.relations.subset hr, ?_⟩
      cases heach : r.each with
      | none => simp [heach] at hfm
      | some ask =>
        simp only [heach] at hfm ⊢
        cases ht : v''.takes r a.kind with
        | no => simp [ht] at hfm
        | unknown => simp [ht, countFit] at hfm
        | yes =>
          simp only [ht] at hfm
          rcases takes_hiding hh r a.kind with hteq | htu
          · rw [← hteq, ht]
            simp only [Option.some.injEq] at hfm ⊢
            rcases endsOf_table_hiding v'' v' kb a r (table_hiding hh r.lifecycle) ask with hce | hcu
            · rw [← hce]; exact hfm
            · rw [hcu] at hfm; simp [countFit, placed] at hfm
          · rw [ht] at htu; cases htu

/-- Per-place hiding for asset places: a misfit of `v'` stays a misfit or
leaves an untyped place in `v''` (#1660). -/
theorem assetPlaces_misfit_leaves_unknown {v'' v' : Vocabulary} (hh : Hides v'' v')
    (kb : KB) (a : Asset) (hm : .misfit ∈ assetPlaces v' kb a) :
    .misfit ∈ assetPlaces v'' kb a ∨ .untyped ∈ assetPlaces v'' kb a := by
  unfold assetPlaces at hm ⊢
  simp only [List.mem_append, List.mem_singleton] at hm ⊢
  rcases hm with ((hkp | hkind) | hst) | hcnt
  · rcases kindPlace_hiding hh a with heq | hu
    · exact Or.inl (Or.inl (Or.inl (Or.inl (hkp.trans heq.symm))))
    · exact Or.inr (Or.inl (Or.inl (Or.inl hu.symm)))
  · cases ha : a.kind with
    | none => simp [ha] at hkind
    | some w =>
      simp only [ha] at hkind ⊢
      unfold kindPlaces at hkind ⊢
      cases hk' : v'.kindDecl w with
      | none => rw [hk'] at hkind; cases hkind
      | some d' =>
        rw [hk'] at hkind
        cases hk'' : v''.kindDecl w with
        | none =>
          -- `w` is declared in `v'` and hidden in `v''`, so `v''.kindsWhole = false`
          -- and `kindPlace v'' a = .untyped`!
          have hnotw : v''.kindsWhole = false := by
            cases hwk : v''.kindsWhole
            · rfl
            · obtain ⟨_, heq⟩ := hh.kindsWhole hwk
              unfold Vocabulary.kindDecl at hk' hk''
              rw [heq] at hk''; rw [hk'] at hk''; cases hk''
          have hu : kindPlace v'' a = .untyped := by
            unfold kindPlace
            rw [ha, hnotw]
            have hnm : w ∉ v''.kindNames := by
              intro hmem
              obtain ⟨x, hx, hxn⟩ := List.mem_map.mp hmem
              have := List.find?_eq_none.mp hk'' x hx
              simp [hxn] at this
            cases hne : v''.kinds.isEmpty <;> simp [hnm, hne, search, placed]
          exact Or.inr (Or.inl (Or.inl (Or.inl hu.symm)))
        | some d'' =>
          cases hcw : (climb v''.up v''.kinds.length w).2 with
          | false =>
            refine Or.inr (Or.inl (Or.inl (Or.inr ?_)))
            dsimp only
            simp only [List.mem_append]
            exact Or.inr (by simp [chainPlace, hcw, placed])
          | true =>
            obtain ⟨hceq, hdeq⟩ := climb_whole_eq hh w hcw
            refine Or.inl (Or.inl (Or.inl (Or.inr ?_)))
            dsimp only
            simp only [List.mem_append] at hkind ⊢
            rcases hkind with (hreq | hfld) | hch
            · left; left
              unfold requiredPlaces at hreq ⊢
              rw [hdeq, hceq]; exact hreq
            · left; right
              rw [hdeq]; exact hfld
            · unfold chainPlace at hch
              rw [← hceq, hcw] at hch; cases hch
  · rcases (statePlace_hiding a.state (assetTable_hiding hh a)).2.1 hst with h | h
    · exact Or.inl (Or.inl (Or.inr h))
    · exact Or.inr (Or.inl (Or.inr h))
  · unfold countPlaces at hcnt ⊢
    cases hwr : v''.relationsWhole with
    | false =>
      exact Or.inr (Or.inr (List.mem_append.mpr (Or.inl (by simp [hwr, placed]))))
    | true =>
      obtain ⟨hwr', hreq⟩ := hh.relationsWhole hwr
      simp only [hwr', if_true, List.nil_append] at hcnt
      simp only [hwr, if_true, List.nil_append]
      obtain ⟨r, hr, hfm⟩ := List.mem_filterMap.mp hcnt
      have hr'' : r ∈ v''.relations := by rw [hreq]; exact hr
      cases heach : r.each with
      | none => rw [heach] at hfm; cases hfm
      | some ask =>
        rw [heach] at hfm
        dsimp only at hfm
        cases ht' : v'.takes r a.kind with
        | no => rw [ht'] at hfm; cases hfm
        | unknown => rw [ht'] at hfm; simp [countFit] at hfm
        | yes =>
          rw [ht'] at hfm
          simp only [Option.some.injEq] at hfm
          rcases takes_hiding hh r a.kind with hteq | htu
          · rw [ht'] at hteq
            rcases endsOf_table_hiding v'' v' kb a r (table_hiding hh r.lifecycle) ask with hce | hcu
            · left; right
              refine List.mem_filterMap.mpr ⟨r, hr'', ?_⟩
              rw [heach, hteq]; dsimp only; rw [hce]; exact congrArg some hfm
            · right; right
              refine List.mem_filterMap.mpr ⟨r, hr'', ?_⟩
              rw [heach, hteq]; dsimp only; rw [hcu]; simp [countFit, placed]
          · right; right
            refine List.mem_filterMap.mpr ⟨r, hr'', ?_⟩
            rw [heach, htu]; simp [countFit]

/-- Asset places: if `v''` has no untyped place, every `.fits` of `v''` is
`.fits` of `v'` and vice versa (#1660). -/
theorem assetPlaces_fits_iff {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB)
    (a : Asset) (hnu : .untyped ∉ assetPlaces v'' kb a) :
    .fits ∈ assetPlaces v'' kb a ↔ .fits ∈ assetPlaces v' kb a := by
  have hnu_kp : kindPlace v'' a ≠ .untyped := fun h => hnu (by
    unfold assetPlaces; simp [h])
  have hnu_kind : ∀ w, a.kind = some w → .untyped ∉ kindPlaces v'' a w := by
    intro w hw h; apply hnu; unfold assetPlaces; simp [hw, h]
  have hnu_st : .untyped ∉ statePlace a.state (assetTable v'' a) := by
    intro h; apply hnu; unfold assetPlaces; simp [h]
  have hnu_cnt : .untyped ∉ countPlaces v'' kb a := by
    intro h; apply hnu; unfold assetPlaces; simp [h]
  have hkp_eq : kindPlace v'' a = kindPlace v' a := by
    rcases kindPlace_hiding hh a with heq | hu
    · exact heq
    · exact absurd hu hnu_kp
  have hst_iff : .fits ∈ statePlace a.state (assetTable v'' a) ↔
      .fits ∈ statePlace a.state (assetTable v' a) := by
    have hs := statePlace_hiding a.state (assetTable_hiding hh a)
    exact ⟨fun h => hs.2.2.1 .fits h rfl, fun h => (hs.2.2.2 h).resolve_right hnu_st⟩
  have hkind_iff : (match a.kind with | none => [] | some w => kindPlaces v'' a w).contains .fits =
      (match a.kind with | none => [] | some w => kindPlaces v' a w).contains .fits := by
    cases ha : a.kind with
    | none => rfl
    | some w =>
      have hnuw := hnu_kind w ha
      cases hk'' : v''.kindDecl w with
      | none =>
        cases hwk : v''.kindsWhole with
        | true =>
          obtain ⟨_, heq⟩ := hh.kindsWhole hwk
          have hk' : v'.kindDecl w = none := by unfold Vocabulary.kindDecl at *; rw [← heq]; exact hk''
          simp [kindPlaces, hk'', hk']
        | false =>
          exfalso
          apply hnu_kp
          unfold kindPlace
          rw [ha, hwk]
          have hnm : w ∉ v''.kindNames := by
            intro hm; obtain ⟨x, hx, hxn⟩ := List.mem_map.mp hm
            have := List.find?_eq_none.mp hk'' x hx; simp [hxn] at this
          cases v''.kinds.isEmpty <;> simp [hnm, search, placed]
      | some d =>
        have hk' := kindDecl_hiding hh hk''
        cases hcw : (climb v''.up v''.kinds.length w).2 with
        | false =>
          exfalso; apply hnuw
          unfold kindPlaces; rw [hk'']
          simp [chainPlace, hcw, placed]
        | true =>
          obtain ⟨hceq, hdeq⟩ := climb_whole_eq hh w hcw
          have heq : kindPlaces v'' a w = kindPlaces v' a w := by
            unfold kindPlaces requiredPlaces chainPlace
            rw [hk'', hk', hdeq, hceq]
          simp [heq]
  have hcnt_iff : .fits ∈ countPlaces v'' kb a ↔ .fits ∈ countPlaces v' kb a := by
    cases hwr : v''.relationsWhole with
    | false =>
      exfalso; apply hnu_cnt
      unfold countPlaces; simp [hwr, placed]
    | true =>
      obtain ⟨hwr', hreq⟩ := hh.relationsWhole hwr
      unfold countPlaces
      rw [hwr, hwr']
      simp only [if_true, List.nil_append, List.mem_filterMap]
      constructor
      · rintro ⟨r, hr, hfm⟩
        refine ⟨r, by rw [← hreq]; exact hr, ?_⟩
        cases heach : r.each with
        | none => simp [heach] at hfm
        | some ask =>
          simp only [heach] at hfm ⊢
          cases ht'' : v''.takes r a.kind with
          | no => simp [ht''] at hfm
          | unknown => simp [ht'', countFit] at hfm
          | yes =>
            simp only [ht''] at hfm
            have ht' : v'.takes r a.kind = .yes := by
              rcases takes_hiding hh r a.kind with he | hu
              · rw [← he, ht'']
              · rw [ht''] at hu; cases hu
            rw [ht']
            simp only [Option.some.injEq] at hfm ⊢
            rcases endsOf_table_hiding v'' v' kb a r (table_hiding hh r.lifecycle) ask with he | hu
            · rw [← he]; exact hfm
            · rw [hu] at hfm; simp [countFit, placed] at hfm
      · rintro ⟨r, hr, hfm⟩
        have hr'' : r ∈ v''.relations := by rw [hreq]; exact hr
        refine ⟨r, hr'', ?_⟩
        cases heach : r.each with
        | none => simp [heach] at hfm
        | some ask =>
          simp only [heach] at hfm ⊢
          cases ht' : v'.takes r a.kind with
          | no => simp [ht'] at hfm
          | unknown => simp [ht', countFit] at hfm
          | yes =>
            simp only [ht'] at hfm
            simp only [Option.some.injEq] at hfm
            cases ht'' : v''.takes r a.kind with
            | no =>
              rcases takes_hiding hh r a.kind with he | hu
              · rw [ht'', ht'] at he; cases he
              · rw [ht''] at hu; cases hu
            | unknown =>
              exfalso; apply hnu_cnt
              unfold countPlaces; rw [hwr]
              simp only [if_true, List.nil_append, List.mem_filterMap]
              exact ⟨r, hr'', by simp [heach, ht'', countFit]⟩
            | yes =>
              simp only [Option.some.injEq]
              rcases endsOf_table_hiding v'' v' kb a r (table_hiding hh r.lifecycle) ask with he | hu
              · rw [he]; exact hfm
              · exfalso; apply hnu_cnt
                unfold countPlaces; rw [hwr]
                simp only [if_true, List.nil_append, List.mem_filterMap]
                exact ⟨r, hr'', by simp [heach, ht'', hu, countFit, placed]⟩
  unfold assetPlaces
  simp only [List.mem_append, List.mem_singleton]
  have hkind_mem : (Fit.fits ∈ match a.kind with | none => [] | some w => kindPlaces v'' a w) ↔
      (Fit.fits ∈ match a.kind with | none => [] | some w => kindPlaces v' a w) := by
    simpa [List.contains_iff_mem] using congrArg (· = true) hkind_iff
  rw [hkp_eq, hst_iff, hcnt_iff]
  exact ⟨fun h => by rcases h with ((h | h) | h) | h; exact Or.inl (Or.inl (Or.inl h)); exact Or.inl (Or.inl (Or.inr (hkind_mem.mp h))); exact Or.inl (Or.inr h); exact Or.inr h,
    fun h => by rcases h with ((h | h) | h) | h; exact Or.inl (Or.inl (Or.inl h)); exact Or.inl (Or.inl (Or.inr (hkind_mem.mpr h))); exact Or.inl (Or.inr h); exact Or.inr h⟩

/-- Per-place hiding for asset places: if `fit v''` is `fits` or `free`, it
equals `fit v'` (#1660). -/
theorem assetPlaces_no_new_fits_or_free {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB)
    (a : Asset) (h : fit v'' kb a = .fits ∨ fit v'' kb a = .free) :
    fit v'' kb a = fit v' kb a := by
  have hnm'' : .misfit ∉ assetPlaces v'' kb a := by
    intro hm; have := Fit.misfit_is_witness _ hm; rcases h with h | h <;> rw [fit, this] at h <;> cases h
  have hnu'' : .untyped ∉ assetPlaces v'' kb a := by
    intro hu
    have : fit v'' kb a = .untyped := by unfold fit Fit.all; simp [hnm'', hu]
    rcases h with h | h <;> rw [this] at h <;> cases h
  have hnm' : .misfit ∉ assetPlaces v' kb a := by
    intro hm
    rcases assetPlaces_misfit_leaves_unknown hh kb a hm with hm'' | hu''
    · exact hnm'' hm''
    · exact hnu'' hu''
  -- Does `v'` have an untyped place? Only if `v''` also had one (since `v''` is whole wherever `v'` could be untyped)!
  -- Wait: what if `v'` has an untyped place (e.g. `a.kind = none`, or `values = none`, or `v'` itself is not whole)?
  -- Check: if `a.kind = none`, `kindPlace v'' a = placed (search v''.kindsWhole (!v''.kinds.isEmpty)) .unknown`!
  -- If `v''.kinds.isEmpty` and `v''.kindsWhole = true`, then `v'.kinds = v''.kinds = []` and `v'.kindsWhole = true`, so `kindPlace v' a = .free` too!
  -- Let's prove `hnu' : .untyped ∉ assetPlaces v' kb a` directly!
  have hnu' : .untyped ∉ assetPlaces v' kb a := by
    intro hu'
    unfold assetPlaces at hu'
    simp only [List.mem_append, List.mem_singleton] at hu'
    rcases hu' with ((hkp | hkind) | hst) | hcnt
    · rcases kindPlace_hiding hh a with heq | hu
      · exact hnu'' (by unfold assetPlaces; simp [heq, hkp.symm])
      · exact hnu'' (by unfold assetPlaces; simp [hu])
    · cases ha : a.kind with
      | none => rw [ha] at hkind; cases hkind
      | some w =>
        rw [ha] at hkind
        cases hk'' : v''.kindDecl w with
        | none =>
          cases hwk : v''.kindsWhole with
          | true =>
            obtain ⟨_, heq⟩ := hh.kindsWhole hwk
            have hk' : v'.kindDecl w = none := by unfold Vocabulary.kindDecl at *; rw [← heq]; exact hk''
            simp [kindPlaces, hk'] at hkind
          | false =>
            apply hnu''; unfold assetPlaces; simp only [List.mem_append, List.mem_singleton]
            left; left; left
            unfold kindPlace; rw [ha, hwk]
            have hnm : w ∉ v''.kindNames := by
              intro hm; obtain ⟨x, hx, hxn⟩ := List.mem_map.mp hm
              have := List.find?_eq_none.mp hk'' x hx; simp [hxn] at this
            cases v''.kinds.isEmpty <;> simp [hnm, search, placed]
        | some d =>
          have hk' := kindDecl_hiding hh hk''
          cases hcw : (climb v''.up v''.kinds.length w).2 with
          | false =>
            apply hnu''; unfold assetPlaces; simp [ha, kindPlaces, hk'', chainPlace, hcw, placed]
          | true =>
            obtain ⟨hceq, hdeq⟩ := climb_whole_eq hh w hcw
            have heq : kindPlaces v'' a w = kindPlaces v' a w := by
              unfold kindPlaces requiredPlaces chainPlace; rw [hk'', hk', hdeq, hceq]
            apply hnu''; unfold assetPlaces; simp [ha, heq, hkind]
    · rcases assetTable_hiding hh a with heq | hu
      · apply hnu''; unfold assetPlaces; simp [heq, hst]
      · cases hs : a.state with
        | none => simp [hs, statePlace] at hst
        | some s => apply hnu''; unfold assetPlaces; simp [hu, hs, statePlace, placed]
    · cases hwr : v''.relationsWhole with
      | false => apply hnu''; unfold assetPlaces; simp [countPlaces, hwr, placed]
      | true =>
        obtain ⟨hwr', hreq⟩ := hh.relationsWhole hwr
        unfold countPlaces at hcnt
        rw [hwr'] at hcnt
        simp only [if_true, List.nil_append, List.mem_filterMap] at hcnt
        obtain ⟨r, hr, hfm⟩ := hcnt
        have hr'' : r ∈ v''.relations := by rw [hreq]; exact hr
        cases heach : r.each with
        | none => rw [heach] at hfm; cases hfm
        | some ask =>
          rw [heach] at hfm; dsimp only at hfm
          cases ht'' : v''.takes r a.kind with
          | unknown =>
            apply hnu''; unfold assetPlaces; simp only [List.mem_append]
            right; unfold countPlaces; rw [hwr]; simp only [if_true, List.nil_append, List.mem_filterMap]
            exact ⟨r, hr'', by rw [heach, ht'']; simp [countFit]⟩
          | no =>
            rcases takes_hiding hh r a.kind with he | hu
            · rw [ht''] at he; rw [← he] at hfm; cases hfm
            · rw [ht''] at hu; cases hu
          | yes =>
            rcases takes_hiding hh r a.kind with he | hu
            · rw [ht''] at he; rw [← he] at hfm
              simp only [Option.some.injEq] at hfm
              rcases endsOf_table_hiding v'' v' kb a r (table_hiding hh r.lifecycle) ask with hce | hcu
              · apply hnu''; unfold assetPlaces; simp only [List.mem_append]
                right; unfold countPlaces; rw [hwr]; simp only [if_true, List.nil_append, List.mem_filterMap]
                exact ⟨r, hr'', by rw [heach, ht'']; dsimp only; rw [hce]; exact congrArg some hfm⟩
              · apply hnu''; unfold assetPlaces; simp only [List.mem_append]
                right; unfold countPlaces; rw [hwr]; simp only [if_true, List.nil_append, List.mem_filterMap]
                exact ⟨r, hr'', by rw [heach, ht'']; dsimp only; rw [hcu]; simp [countFit, placed]⟩
            · rw [ht''] at hu; cases hu
  have hfits := assetPlaces_fits_iff hh kb a hnu''
  unfold fit Fit.all
  by_cases hf : .fits ∈ assetPlaces v'' kb a
  · simp [hnm'', hnu'', hnm', hnu', hf, hfits.mp hf]
  · simp [hnm'', hnu'', hnm', hnu', hf, mt hfits.mpr hf]

/-- **An asset's fit never flips when declarations are hidden** (#1660). -/
theorem fit_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (a : Asset) :
    fit v'' kb a = fit v' kb a ∨ fit v'' kb a = .untyped := by
  cases hf : fit v'' kb a with
  | untyped => exact Or.inr rfl
  | fits => exact Or.inl (by rw [← hf]; exact assetPlaces_no_new_fits_or_free hh kb a (Or.inl hf))
  | free => exact Or.inl (by rw [← hf]; exact assetPlaces_no_new_fits_or_free hh kb a (Or.inr hf))
  | misfit =>
    left
    have hm'' : .misfit ∈ assetPlaces v'' kb a := by
      refine Classical.byContradiction fun h => ?_
      unfold fit Fit.all at hf
      by_cases hu : .untyped ∈ assetPlaces v'' kb a <;>
        by_cases hfi : .fits ∈ assetPlaces v'' kb a <;> simp [h, hu, hfi] at hf
    exact (Fit.misfit_is_witness _ (assetPlaces_no_new_misfit hh kb a hm'')).symm

/-! ## Relationship places and `linkFit` under hiding -/

/-- A link's type place never flips when relation files are hidden (#1660). -/
theorem typePlace_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (l : Link) :
    typePlace v'' kb l = typePlace v' kb l ∨ typePlace v'' kb l = .untyped := by
  unfold typePlace
  apply placed_hiding
  · apply search_hiding
    · intro hw; obtain ⟨hw', heq⟩ := hh.relationsWhole hw; exact ⟨hw', by rw [heq]⟩
    · intro hne
      simp only [Bool.not_eq_true', List.isEmpty_eq_false_iff_exists_mem] at hne ⊢
      obtain ⟨d, hd⟩ := hne; exact ⟨d, hh.relations.subset hd⟩
  · by_cases hb : l.rel ∈ kb.builtin
    · simp [hb]
    · simp only [hb, if_false]
      apply search_hiding
      · intro hw; obtain ⟨hw', heq⟩ := hh.relationsWhole hw
        exact ⟨hw', by simp [Vocabulary.relationNames, heq]⟩
      · intro hm
        simp only [decide_eq_true_eq] at hm ⊢
        exact (hh.relations.map (·.name)).subset hm

private theorem endPlace_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB)
    (rel : Name) (words : RelationDecl → Option (List Name)) (id : String) :
    endPlace v'' kb (v''.relationDecl rel) words id =
      endPlace v' kb (v'.relationDecl rel) words id ∨
    endPlace v'' kb (v''.relationDecl rel) words id = .untyped := by
  unfold endPlace
  cases hr : v''.relationDecl rel with
  | some r =>
    rw [relationDecl_hiding hh hr]
    apply placed_hiding (Or.inl rfl)
    simp only [Option.bind_some]
    cases kb.endKindOf id <;> cases words r
    · exact Or.inr rfl
    · exact Or.inr rfl
    · exact Or.inr rfl
    · exact listedEnd_hiding hh _ _
  | none =>
    cases hwr : v''.relationsWhole with
    | false => right; simp [search, placed]
    | true =>
      obtain ⟨hwr', heq⟩ := hh.relationsWhole hwr
      have hr' : v'.relationDecl rel = none := by
        unfold Vocabulary.relationDecl at *; rw [← heq]; exact hr
      rw [hr', hwr']; left; rfl

/-- Per-place hiding for relationship places: no new misfit (#1660). -/
theorem linkPlaces_no_new_misfit {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (l : Link)
    (hm : .misfit ∈ linkPlaces v'' kb l) : .misfit ∈ linkPlaces v' kb l := by
  unfold linkPlaces at hm ⊢
  simp only [List.mem_append, List.mem_cons, List.not_mem_nil, or_false] at hm ⊢
  rcases hm with (h1 | h2 | h3) | h4
  · rcases typePlace_hiding hh kb l with he | hu
    · exact Or.inl (Or.inl (h1.trans he))
    · rw [hu] at h1; cases h1
  · rcases endPlace_hiding hh kb l.rel (·.src) l.src with he | hu
    · exact Or.inl (Or.inr (Or.inl (h2.trans he)))
    · rw [hu] at h2; cases h2
  · rcases endPlace_hiding hh kb l.rel (·.dst) l.dst with he | hu
    · exact Or.inl (Or.inr (Or.inr (h3.trans he)))
    · rw [hu] at h3; cases h3
  · exact Or.inr ((statePlace_hiding l.state (linkTable_hiding hh l.rel)).1 .misfit h4 rfl)

/-- Per-place hiding for relationship places: a misfit of `v'` stays or leaves
an untyped place (#1660). -/
theorem linkPlaces_misfit_leaves_unknown {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB)
    (l : Link) (hm : .misfit ∈ linkPlaces v' kb l) :
    .misfit ∈ linkPlaces v'' kb l ∨ .untyped ∈ linkPlaces v'' kb l := by
  unfold linkPlaces at hm ⊢
  simp only [List.mem_append, List.mem_cons, List.not_mem_nil, or_false] at hm ⊢
  rcases hm with (h1 | h2 | h3) | h4
  · rcases typePlace_hiding hh kb l with he | hu
    · exact Or.inl (Or.inl (Or.inl (h1.trans he.symm)))
    · exact Or.inr (Or.inl (Or.inl hu.symm))
  · rcases endPlace_hiding hh kb l.rel (·.src) l.src with he | hu
    · exact Or.inl (Or.inl (Or.inr (Or.inl (h2.trans he.symm))))
    · exact Or.inr (Or.inl (Or.inr (Or.inl hu.symm)))
  · rcases endPlace_hiding hh kb l.rel (·.dst) l.dst with he | hu
    · exact Or.inl (Or.inl (Or.inr (Or.inr (h3.trans he.symm))))
    · exact Or.inr (Or.inl (Or.inr (Or.inr hu.symm)))
  · rcases (statePlace_hiding l.state (linkTable_hiding hh l.rel)).2.1 h4 with h | h
    · exact Or.inl (Or.inr h)
    · exact Or.inr (Or.inr h)

/-- Per-place hiding for relationship places: if `linkFit v''` is `fits` or
`free`, it equals `linkFit v'` (#1660). -/
theorem linkPlaces_no_new_fits_or_free {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB)
    (l : Link) (h : linkFit v'' kb l = .fits ∨ linkFit v'' kb l = .free) :
    linkFit v'' kb l = linkFit v' kb l := by
  have hnm'' : .misfit ∉ linkPlaces v'' kb l := by
    intro hm; have := Fit.misfit_is_witness _ hm; rcases h with h | h <;> rw [linkFit, this] at h <;> cases h
  have hnu'' : .untyped ∉ linkPlaces v'' kb l := by
    intro hu
    have : linkFit v'' kb l = .untyped := by unfold linkFit Fit.all; simp [hnm'', hu]
    rcases h with h | h <;> rw [this] at h <;> cases h
  have h1 : typePlace v'' kb l = typePlace v' kb l :=
    (typePlace_hiding hh kb l).resolve_right (fun hu => hnu'' (by unfold linkPlaces; simp [hu]))
  have h2 : endPlace v'' kb (v''.relationDecl l.rel) (·.src) l.src =
      endPlace v' kb (v'.relationDecl l.rel) (·.src) l.src :=
    (endPlace_hiding hh kb l.rel (·.src) l.src).resolve_right
      (fun hu => hnu'' (by unfold linkPlaces; simp [hu]))
  have h3 : endPlace v'' kb (v''.relationDecl l.rel) (·.dst) l.dst =
      endPlace v' kb (v'.relationDecl l.rel) (·.dst) l.dst :=
    (endPlace_hiding hh kb l.rel (·.dst) l.dst).resolve_right
      (fun hu => hnu'' (by unfold linkPlaces; simp [hu]))
  have h4 : statePlace l.state (linkTable v'' (v''.relationDecl l.rel)) =
      statePlace l.state (linkTable v' (v'.relationDecl l.rel)) := by
    rcases linkTable_hiding hh l.rel with he | hu
    · rw [he]
    · cases hs : l.state with
      | none => simp [statePlace]
      | some s => exfalso; apply hnu''; unfold linkPlaces; simp [hu, hs, statePlace, placed]
  have heq : linkPlaces v'' kb l = linkPlaces v' kb l := by
    unfold linkPlaces; dsimp only; rw [h1, h2, h3, h4]
  unfold linkFit; rw [heq]

/-- **A relationship's fit never flips when declarations are hidden** (#1660). -/
theorem linkFit_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (l : Link) :
    linkFit v'' kb l = linkFit v' kb l ∨ linkFit v'' kb l = .untyped := by
  cases hf : linkFit v'' kb l with
  | untyped => exact Or.inr rfl
  | fits => exact Or.inl (by rw [← hf]; exact linkPlaces_no_new_fits_or_free hh kb l (Or.inl hf))
  | free => exact Or.inl (by rw [← hf]; exact linkPlaces_no_new_fits_or_free hh kb l (Or.inr hf))
  | misfit =>
    left
    have hm'' : .misfit ∈ linkPlaces v'' kb l := by
      refine Classical.byContradiction fun h => ?_
      unfold linkFit Fit.all at hf
      by_cases hu : .untyped ∈ linkPlaces v'' kb l <;>
        by_cases hfi : .fits ∈ linkPlaces v'' kb l <;> simp [h, hu, hfi] at hf
    exact (Fit.misfit_is_witness _ (linkPlaces_no_new_misfit hh kb l hm'')).symm

/-! ## Query atoms under hiding (`has:`, `out:`, `in:`, `fit:`) -/

/-- **`has:K` never flips when declarations are hidden** (#1660). -/
theorem hasAtom_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (a : Asset) (key : String) :
    hasAtom v'' a key = hasAtom v' a key ∨ hasAtom v'' a key = .unknown := by
  unfold hasAtom
  cases a.values with
  | none => exact Or.inr rfl
  | some _ =>
    dsimp only
    apply presence_hiding
    · intro k hk
      unfold typedOf at hk ⊢
      cases ha : a.kind with
      | none => simp [ha] at hk
      | some w =>
        simp only [ha] at hk ⊢
        obtain ⟨d, hd, hdk⟩ := List.mem_flatMap.mp hk
        exact List.mem_flatMap.mpr ⟨d, (chainDecls_prefix hh w).subset hd, hdk⟩
    · intro hcw
      unfold chainWholeOf at hcw ⊢
      unfold typedOf
      cases ha : a.kind with
      | none => simp [ha]
      | some w =>
        simp only [ha] at hcw ⊢
        cases hk'' : v''.kindDecl w with
        | some d =>
          simp only [hk''] at hcw
          rw [kindDecl_hiding hh hk'']
          obtain ⟨hceq, hdeq⟩ := climb_whole_eq hh w hcw
          exact ⟨by rw [← hceq, hcw], by unfold Vocabulary.typedKeys; rw [hdeq]⟩
        | none =>
          simp only [hk''] at hcw
          obtain ⟨hwk', heq⟩ := hh.kindsWhole hcw
          have hk' : v'.kindDecl w = none := by unfold Vocabulary.kindDecl at *; rw [← heq]; exact hk''
          rw [hk']
          exact ⟨hwk', by
            have hup : v''.up = v'.up := by funext x; simp [Vocabulary.up, heq]
            unfold Vocabulary.typedKeys Vocabulary.chainDecls Vocabulary.chain Vocabulary.kindDecl
            rw [hup, heq]⟩

/-- **`out:R` never flips when declarations are hidden** (#1660). -/
theorem outAtom_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (a : Asset)
    (rel : Name) (to : Option String) :
    outAtom v'' kb a rel to = outAtom v' kb a rel to ∨ outAtom v'' kb a rel to = .unknown := by
  rcases linkTable_hiding hh rel with heq | hun
  · left; simp [outAtom, heq]
  · unfold outAtom
    dsimp only
    rw [hun]
    have hno_yes : ∀ l : Link, l.live .unread ≠ .yes := by
      intro l; unfold Link.live Table.finals live
      by_cases hc : l.state.getD "" ∈ closedWords <;> simp [hc]
    have hany_false : (kb.links.filter (fun l =>
        kb.fromIs l.src a.id = .yes ∧ l.rel = rel ∧ aims to l.target = true)).any
        (fun l => decide (l.live .unread = .yes) && l.target.isSome) = false := by
      simp only [List.any_eq_false, Bool.and_eq_true, decide_eq_true_eq]
      rintro l _ ⟨hy, _⟩; exact hno_yes l hy
    rw [hany_false]
    cases hw'' : (kb.whole &&
        (kb.links.filter (fun l => kb.fromIs l.src a.id = .yes ∧ l.rel = rel ∧ aims to l.target = true)).all
          (fun l => decide (l.live .unread ≠ .unknown) && (decide (l.live .unread ≠ .yes) || l.target.isSome)) &&
        (kb.links.filter (fun l => kb.fromIs l.src a.id = .unknown ∧ l.rel = rel ∧ aims to l.target = true)).all
          (fun l => decide (l.live .unread = .no))) with
    | false => exact Or.inr rfl
    | true =>
      left
      have hclosed : ∀ l : Link, l.live .unread ≠ .unknown →
          l.live (linkTable v' (v'.relationDecl rel)) = .no := by
        intro l hne
        unfold Link.live Table.finals live at hne ⊢
        by_cases hc : l.state.getD "" ∈ closedWords
        · simp [hc]
        · simp [hc] at hne
      simp only [Bool.and_eq_true, List.all_eq_true, List.mem_filter, decide_eq_true_eq] at hw''
      have hany' : (kb.links.filter (fun l =>
          kb.fromIs l.src a.id = .yes ∧ l.rel = rel ∧ aims to l.target = true)).any
          (fun l => decide (l.live (linkTable v' (v'.relationDecl rel)) = .yes) && l.target.isSome) = false := by
        simp only [List.any_eq_false, List.mem_filter, Bool.and_eq_true, decide_eq_true_eq]
        rintro l hl ⟨hy, _⟩
        rw [hclosed l (hw''.1.2 l hl).1] at hy; cases hy
      have hall' : (kb.whole &&
          (kb.links.filter (fun l => kb.fromIs l.src a.id = .yes ∧ l.rel = rel ∧ aims to l.target = true)).all
            (fun l => decide (l.live (linkTable v' (v'.relationDecl rel)) ≠ .unknown) &&
              (decide (l.live (linkTable v' (v'.relationDecl rel)) ≠ .yes) || l.target.isSome)) &&
          (kb.links.filter (fun l => kb.fromIs l.src a.id = .unknown ∧ l.rel = rel ∧ aims to l.target = true)).all
            (fun l => decide (l.live (linkTable v' (v'.relationDecl rel)) = .no))) = true := by
        simp only [Bool.and_eq_true, List.all_eq_true, List.mem_filter, decide_eq_true_eq, Bool.or_eq_true]
        refine ⟨⟨hw''.1.1, fun l hl => ?_⟩, fun l hl => ?_⟩
        · rw [hclosed l (hw''.1.2 l hl).1]; simp
        · exact hclosed l (by rw [hw''.2 l hl]; simp)
      rw [hany', hall']

/-- **`in:R` never flips when declarations are hidden** (#1660). -/
theorem inAtom_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (a : Asset)
    (rel : Name) (src : Option String) :
    inAtom v'' kb a rel src = inAtom v' kb a rel src ∨ inAtom v'' kb a rel src = .unknown := by
  rcases linkTable_hiding hh rel with heq | hun
  · left; simp [inAtom, heq]
  · unfold inAtom
    dsimp only
    rw [hun]
    have hno_yes : ∀ l : Link, l.live .unread ≠ .yes := by
      intro l; unfold Link.live Table.finals live
      by_cases hc : l.state.getD "" ∈ closedWords <;> simp [hc]
    have hany_false : ((kb.links.filter (fun l => l.target = some a.id ∧ l.rel = rel)).filter
        (fun l => src.all (fun s => decide (kb.fromIs l.src s = .yes)))).any
        (fun l => decide (l.live .unread = .yes)) = false := by
      simp only [List.any_eq_false, decide_eq_true_eq]
      intro l _; exact hno_yes l
    rw [hany_false]
    cases hw'' : (kb.whole &&
        ((kb.links.filter (fun l => l.target = some a.id ∧ l.rel = rel)).filter
          (fun l => src.all (fun s => decide (kb.fromIs l.src s = .yes)))).all
          (fun l => decide (l.live .unread ≠ .unknown)) &&
        ((kb.links.filter (fun l => l.target = some a.id ∧ l.rel = rel)).filter
          (fun l => src.any (fun s => decide (kb.fromIs l.src s = .unknown)))).all
          (fun l => decide (l.live .unread = .no))) with
    | false => exact Or.inr rfl
    | true =>
      left
      have hclosed : ∀ l : Link, l.live .unread ≠ .unknown →
          l.live (linkTable v' (v'.relationDecl rel)) = .no := by
        intro l hne
        unfold Link.live Table.finals live at hne ⊢
        by_cases hc : l.state.getD "" ∈ closedWords
        · simp [hc]
        · simp [hc] at hne
      simp only [Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at hw''
      have hany' : ((kb.links.filter (fun l => l.target = some a.id ∧ l.rel = rel)).filter
          (fun l => src.all (fun s => decide (kb.fromIs l.src s = .yes)))).any
          (fun l => decide (l.live (linkTable v' (v'.relationDecl rel)) = .yes)) = false := by
        simp only [List.any_eq_false, decide_eq_true_eq]
        intro l hl hy
        rw [hclosed l (hw''.1.2 l hl)] at hy; cases hy
      have hall' : (kb.whole &&
          ((kb.links.filter (fun l => l.target = some a.id ∧ l.rel = rel)).filter
            (fun l => src.all (fun s => decide (kb.fromIs l.src s = .yes)))).all
            (fun l => decide (l.live (linkTable v' (v'.relationDecl rel)) ≠ .unknown)) &&
          ((kb.links.filter (fun l => l.target = some a.id ∧ l.rel = rel)).filter
            (fun l => src.any (fun s => decide (kb.fromIs l.src s = .unknown)))).all
            (fun l => decide (l.live (linkTable v' (v'.relationDecl rel)) = .no))) = true := by
        simp only [Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq]
        refine ⟨⟨hw''.1.1, fun l hl => ?_⟩, fun l hl => ?_⟩
        · rw [hclosed l (hw''.1.2 l hl)]; simp
        · exact hclosed l (by rw [hw''.2 l hl]; simp)
      rw [hany', hall']

/-- **`fit:W` (for `W ≠ untyped`) never flips when declarations are hidden** (#1660). -/
theorem fitAtom_hiding {v'' v' : Vocabulary} (hh : Hides v'' v') (kb : KB) (a : Asset)
    (w : Fit) (hw : w ≠ .untyped) :
    fitAtom v'' kb a w = fitAtom v' kb a w ∨ fitAtom v'' kb a w = .unknown := by
  rw [fit_atom_eq_fit, fit_atom_eq_fit]
  rcases fit_hiding hh kb a with heq | hu
  · exact Or.inl (by rw [heq])
  · right; rw [hu]; simp [fitIs, hw.symm]

end Calculus.Instance
