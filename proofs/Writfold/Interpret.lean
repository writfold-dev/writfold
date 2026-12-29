import Calculus.Where

/-!
# One interpretation, read by two consumers (#357, RFC 2026-12-03-shared-record-semantics)

Plain Lean over the calculus, before and beside the kernel's link theorems
(`Writfold/Conform/Interpret.lean`): what the snapshot's coverage and the
two consumers (`kb vocab check`, `find --where`) may say of one KB.

- `interpret_invalid_is_remainder` (law U): a member that did not read, an
  ID claimed twice or a word of the wrong shape is a `remainder` member of
  the coverage, so the universe is not whole, no scan over it says "none"
  and no KB with it conforms: invalid input never becomes an empty success.
- `consume_same_facts` (laws P, V): where `vocab check` conforms, `fit:misfit`
  and `fit:untyped` are "no" of every asset, so `--expect none` of either
  holds over a whole scan.
- `out_none_is_count_misfit` (law V): `!out:R` and the count of a relation
  asking `some` say one thing of one asset, whatever was read.
- `interpret_order_free` (law R): two writings of one KB (assets, links and
  other names in another order) resolve every end alike and give every end,
  atom and fit alike; `resolve_perm`: `resolve` is order-free in every
  outcome.
-/

namespace Writfold.Core.Interpret

open Calculus Calculus.Ontology Calculus.Instance

/-- A member left over keeps the universe partial: no scan over it says
"none", and no KB with a record that could not be told conforms (#381,
#383). -/
theorem interpret_invalid_is_remainder (ms : List Member) (h : Member.remainder ∈ ms)
    (rows und : Nat) (rs : List Fit) :
    whole ms = false ∧ Scan.any ⟨rows, und, whole ms⟩ ≠ .no ∧
      conforms (rs ++ [.untyped]) ≠ .yes := by
  have hw : whole ms = false := by
    cases hw : whole ms with
    | false => rfl
    | true =>
      have := (whole_iff_no_remainder ms).mp hw
      exact absurd h this
  refine ⟨hw, ?_, conforms_needs_whole _ (by simp)⟩
  intro hn
  have := (none_needs_whole _ hn).1
  simp [hw] at this

/-- Where `vocab check` says the KB conforms, `fit:misfit` and `fit:untyped`
are "no" of every asset it judged (#357): the two consumers read one fit. -/
theorem consume_same_facts (v : Vocabulary) (kb : KB) (as : List Asset) (ls : List Link)
    (h : conforms (as.map (fit v kb) ++ ls.map (linkFit v kb)) = .yes) :
    ∀ a ∈ as, fitAtom v kb a .misfit = .no ∧ fitAtom v kb a .untyped = .no := by
  intro a ha
  have hm : fit v kb a ≠ .misfit := by
    intro hf
    have : Fit.misfit ∈ as.map (fit v kb) ++ ls.map (linkFit v kb) :=
      List.mem_append.mpr (Or.inl (List.mem_map.mpr ⟨a, ha, hf⟩))
    rw [misfit_never_conforms _ this] at h
    cases h
  have hu : fit v kb a ≠ .untyped := by
    intro hf
    have : Fit.untyped ∈ as.map (fit v kb) ++ ls.map (linkFit v kb) :=
      List.mem_append.mpr (Or.inl (List.mem_map.mpr ⟨a, ha, hf⟩))
    exact conforms_needs_whole _ this h
  rw [fit_atom_eq_fit, fit_atom_eq_fit]
  constructor <;> simp [fitIs, hm, hu] <;> intro h' <;> simp_all

/-- `!out:R` holds of an asset exactly when the count of a relation asking
`some` is a misfit for it, and each is unknown exactly when the other is
untyped (#381): one value, two readings. -/
theorem out_none_is_count_misfit (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (hr : v.relationDecl r.name = some r) :
    (outAtom v kb a r.name none = .no ↔
        placed .yes (counted .some (endsOf v kb a r).2 (endsOf v kb a r).1) = .misfit) ∧
      (outAtom v kb a r.name none = .unknown ↔
        placed .yes (counted .some (endsOf v kb a r).2 (endsOf v kb a r).1) = .untyped) := by
  rw [out_is_count v kb a r hr]
  simp only [counted]
  cases atLeastOne (endsOf v kb a r).2 (endsOf v kb a r).1 <;> simp [placed]


/-! ## Order (law R): `interpret_order_free` -/

section Order

variable {ρ : Type} [DecidableEq ρ]

/-- A list of candidates that is not empty has one at the top level. -/
theorem exists_top : ∀ (cs : List (Candidate ρ)), cs ≠ [] → ∃ c ∈ cs, Candidate.top cs c = true
  | [], h => absurd rfl h
  | [c], _ => ⟨c, List.mem_singleton_self c, by simp [Candidate.top]⟩
  | c :: d :: rest, _ => by
    obtain ⟨t, ht, htop⟩ := exists_top (d :: rest) (by simp)
    simp only [Candidate.top, List.all_eq_true, decide_eq_true_eq] at htop
    by_cases hle : c.level ≤ t.level
    · refine ⟨t, List.mem_cons_of_mem _ ht, ?_⟩
      simp only [Candidate.top, List.all_eq_true, decide_eq_true_eq, List.mem_cons]
      rintro x (rfl | hx)
      · exact hle
      · exact htop x (List.mem_cons.mpr hx)
    · refine ⟨c, List.mem_cons_self, ?_⟩
      simp only [Candidate.top, List.all_eq_true, decide_eq_true_eq, List.mem_cons]
      rintro x (rfl | hx)
      · exact Nat.le_refl _
      · exact Nat.le_trans (htop x (List.mem_cons.mpr hx)) (by omega)

/-- Candidates resolve to nothing exactly when there are none. -/
theorem resolve_none_iff (cs : List (Candidate ρ)) : resolve cs = .none ↔ cs = [] := by
  constructor
  · intro h
    refine Classical.byContradiction fun hne => ?_
    obtain ⟨c, hc, ht⟩ := exists_top cs hne
    have hm : c ∈ cs.filter (Candidate.top cs) := List.mem_filter.mpr ⟨hc, ht⟩
    unfold resolve at h
    split at h
    · rename_i hf; rw [hf] at hm; cases hm
    · split at h
      · cases h
      · split at h <;> cases h
  · rintro rfl; rfl

/-- Every candidate at the top level offering one referent resolves to it. -/
theorem resolve_of_agree (cs : List (Candidate ρ)) (r : ρ) (hne : cs ≠ [])
    (h : ∀ c ∈ cs, Candidate.top cs c = true → c.referent = some r) : resolve cs = .one r := by
  obtain ⟨c0, hc0, ht0⟩ := exists_top cs hne
  have hall : ∀ c ∈ cs.filter (Candidate.top cs), c.referent = some r := by
    intro c hc
    obtain ⟨hm, ht⟩ := List.mem_filter.mp hc
    exact h c hm ht
  unfold resolve
  cases hf : cs.filter (Candidate.top cs) with
  | nil =>
    have : c0 ∈ cs.filter (Candidate.top cs) := List.mem_filter.mpr ⟨hc0, ht0⟩
    rw [hf] at this; cases this
  | cons c rest =>
    rw [hf] at hall
    have hc : c.referent = some r := hall c List.mem_cons_self
    simp only [hc]
    have : rest.all (fun c' => c'.referent == some r) = true := by
      simp only [List.all_eq_true, beq_iff_eq]
      intro c' hc'; exact hall c' (List.mem_cons_of_mem _ hc')
    simp [this]

omit [DecidableEq ρ] in
theorem top_perm {cs ds : List (Candidate ρ)} (h : cs.Perm ds) (c : Candidate ρ) :
    Candidate.top cs c = Candidate.top ds c := by
  unfold Candidate.top
  exact h.all_eq

/-- `resolve` does not depend on the order its candidates were found in:
two listings of the same candidates resolve alike, in every outcome. -/
theorem resolve_perm {cs ds : List (Candidate ρ)} (h : cs.Perm ds) : resolve cs = resolve ds := by
  have one_of : ∀ {xs ys : List (Candidate ρ)}, xs.Perm ys → ∀ r, resolve xs = .one r →
      resolve ys = .one r := by
    intro xs ys hp r hr
    have hne : ys ≠ [] := by
      intro hy
      rw [hy] at hp
      have := hp.eq_nil
      rw [this] at hr
      cases hr
    apply resolve_of_agree ys r hne
    intro c hc ht
    exact resolve_one_agree hr (hp.mem_iff.mpr hc) (by rw [top_perm hp]; exact ht)
  cases hc : resolve cs with
  | one r => exact (one_of h r hc).symm
  | none =>
    have := (resolve_none_iff cs).mp hc
    rw [this] at h
    rw [← h.nil_eq]
    rfl
  | ambiguous =>
    cases hd : resolve ds with
    | ambiguous => rfl
    | one s => rw [one_of h.symm s hd] at hc; cases hc
    | none =>
      have := (resolve_none_iff ds).mp hd
      rw [this] at h
      rw [h.eq_nil] at hc
      cases hc

end Order


section KBOrder

/-- Two writings of one KB: the same assets, links and other names in
another order, and the same coverage and built-in types. -/
structure Reordered (kb kb' : KB) : Prop where
  assets : kb.assets.Perm kb'.assets
  links : kb.links.Perm kb'.links
  names : kb.names.Perm kb'.names
  whole : kb.whole = kb'.whole
  builtin : kb.builtin = kb'.builtin

theorem endOf_reordered {kb kb' : KB} (h : Reordered kb kb') (t : String) :
    kb.endOf t = kb'.endOf t := by
  unfold KB.endOf «scoped» scopedRes KB.byId KB.byName
  rw [resolve_perm ((h.assets.filter _).map _), resolve_perm ((h.names.filter _).map _)]

theorem fromIs_reordered {kb kb' : KB} (h : Reordered kb kb') : kb.fromIs = kb'.fromIs := by
  funext src id
  unfold KB.fromIs
  rw [endOf_reordered h]
  have hp : (kb.byId src ++ kb.byName src).Perm (kb'.byId src ++ kb'.byName src) :=
    ((h.assets.filter _).map _).append ((h.names.filter _).map _)
  rw [hp.any_eq]

/-- With distinct IDs, the first asset with an ID is the only one. -/
theorem find_id_unique : ∀ (l : List Asset), (l.map (·.id)).Nodup → ∀ a ∈ l,
    l.find? (fun b => decide (b.id = a.id)) = some a
  | [], _, a, ha => absurd ha (List.not_mem_nil)
  | b :: rest, hn, a, ha => by
    rw [List.map_cons, List.nodup_cons] at hn
    rw [List.find?_cons]
    by_cases hb : b.id = a.id
    · have : b = a := by
        rcases List.mem_cons.mp ha with rfl | har
        · rfl
        · exact absurd (hb ▸ List.mem_map_of_mem (f := (·.id)) har) hn.1
      simp [hb, this]
    · have har : a ∈ rest := by
        rcases List.mem_cons.mp ha with rfl | har
        · exact absurd rfl hb
        · exact har
      simp only [hb, decide_false]
      exact find_id_unique rest hn.2 a har

theorem endKind_reordered {kb kb' : KB} (h : Reordered kb kb')
    (hid : (kb.assets.map (·.id)).Nodup) (x : String) : kb.endKind x = kb'.endKind x := by
  have hid' : (kb'.assets.map (·.id)).Nodup := ((h.assets.map _).nodup_iff).mp hid
  unfold KB.endKind
  by_cases hx : ∃ a ∈ kb.assets, a.id = x
  · obtain ⟨a, ha, rfl⟩ := hx
    rw [find_id_unique _ hid a ha, find_id_unique _ hid' a (h.assets.mem_iff.mp ha)]
  · have h1 : kb.assets.find? (fun a => decide (a.id = x)) = none := by
      rw [List.find?_eq_none]; intro a ha; simpa using fun he => hx ⟨a, ha, he⟩
    have h2 : kb'.assets.find? (fun a => decide (a.id = x)) = none := by
      rw [List.find?_eq_none]; intro a ha
      simpa using fun he => hx ⟨a, h.assets.mem_iff.mpr ha, he⟩
    rw [h1, h2]

theorem endsOf_reordered {kb kb' : KB} (h : Reordered kb kb') (v : Vocabulary) (a : Asset)
    (r : RelationDecl) :
    (endsOf v kb a r).1.Perm (endsOf v kb' a r).1 ∧ (endsOf v kb a r).2 = (endsOf v kb' a r).2 := by
  have hf := fromIs_reordered h
  unfold endsOf
  simp only [hf, h.whole]
  refine ⟨((h.links.filter _).filter _).filterMap _, ?_⟩
  rw [(h.links.filter _).all_eq, ((h.links.filter _).filter _).all_eq, (h.links.filter _).all_eq]

/-- Law R over order: two writings of one KB whose asset IDs are distinct
resolve every end alike, find the same ends (in another order) and the
same account of what was read, and give every atom and every fit alike
(#357; the replay's `order` family checks it on the binary). -/
theorem interpret_order_free (v : Vocabulary) (kb kb' : KB) (h : Reordered kb kb')
    (hid : (kb.assets.map (·.id)).Nodup) (a : Asset) (r : RelationDecl) (l : Link) :
    kb.endOf = kb'.endOf ∧ (endsOf v kb a r).1.Perm (endsOf v kb' a r).1 ∧
      (endsOf v kb a r).2 = (endsOf v kb' a r).2 ∧
      (∀ rel to, outAtom v kb a rel to = outAtom v kb' a rel to) ∧
      fit v kb a = fit v kb' a ∧ linkFit v kb l = linkFit v kb' l := by
  have hf := fromIs_reordered h
  have hends := endsOf_reordered h v a
  refine ⟨funext (endOf_reordered h), (hends r).1, (hends r).2, ?_, ?_, ?_⟩
  · intro rel to
    unfold outAtom
    simp only [hf, h.whole]
    rw [(h.links.filter _).all_eq, (h.links.filter _).all_eq, (h.links.filter _).any_eq]
  · unfold fit assetPlaces countPlaces
    congr 2
    congr 1
    congr 1
    funext x
    split
    · rfl
    · rename_i ask _
      cases v.takes x a.kind <;> try rfl
      rw [(hends x).2, counted_order_free ask _ (hends x).1]
  · have hk : kb.endKindOf = kb'.endKindOf := by
      funext t
      unfold KB.endKindOf
      rw [endOf_reordered h]
      split <;> simp [endKind_reordered h hid]
    unfold linkFit linkPlaces typePlace endPlace
    simp only [hk, h.builtin]

end KBOrder

end Writfold.Core.Interpret
