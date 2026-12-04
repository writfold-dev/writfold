import Writfold.Conform.Where
import Writfold.Conform.Counted
import Writfold.Instance
import Writfold.Interpret

/-!
# One subject's facts over one relation, linked to the calculus (#357)

The kernel `writfold_core::instance` reads positions; the calculus reads a
`Calculus.Instance.KB`. What ties them is the gather, stated once as a
hypothesis and never proved here (the trusted reader, `vocab/snapshot.rs`;
RFC 2026-12-03-shared-record-semantics, amendment): `EndIs`, what an
end elaborated to says of the KB, and `LinkIs`, what the kernel is handed
for one link. Under it:

- `interpret_end_unique` (law R): an end elaborated to one position names
  exactly that asset, by its own ID or as the only asset the text is another
  name of; an ambiguity is never elaborated to one.
- `from_is_implements` (law R): `from_is` is `KB.fromIs`.
- `ends_of_implements`, `interpret_agrees` (law V): one call returns the
  model's `endsOf`, `out:R` is `outAtom … none` and the count is the
  counted place, both of that one value.
- `interpret_absence_needs_whole_kb` (law U): "no" for `out:R`, and a misfit
  for a missing end, each need the KB whole.
- `consume_same_facts_where` (laws P, V): the two consumers read one value:
  `out:R` is "no" exactly when the count of a relation asking `some` is a
  misfit, and unknown exactly when it is untyped.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Calculus Calculus.Ontology

namespace Writfold.Core.Conform

/-- An elaborated end as a word of the calculus: a resolution to a
position (law R). -/
def endpointOf : instance.Endpoint → Resolution Usize
  | .One i => .one i
  | .Ambiguous _ _ => .ambiguous
  | .Missing => .none

theorem endpointOf_onto (r : Resolution Usize) : ∃ e, endpointOf e = r := by
  cases r with
  | one i => exact ⟨.One i, rfl⟩
  | ambiguous => exact ⟨.Ambiguous 0#usize 0#usize, rfl⟩
  | none => exact ⟨.Missing, rfl⟩

/-- What an end elaborated to says of the KB, for the text it was written
as: one position is the asset `KB.endOf` names; an ambiguity is one in the
KB too, and the positions it lists are exactly the assets the text may
name, each inside `maybe`; a missing end names nothing. -/
def EndIs (kb : Calculus.Instance.KB) (id : Usize → String) (maybe : List Usize) :
    instance.Endpoint → String → Prop
  | .One i, text => kb.endOf text = .one (id i) ∧ ∃ a, kb.assets[i.val]? = some a ∧ a.id = id i
  | .Ambiguous start len, text => kb.endOf text = .ambiguous ∧
      (∀ k, k < len.val → (maybe[start.val + k]?).isSome) ∧
      ∀ x : Usize, (∃ k, k < len.val ∧ maybe[start.val + k]? = some x) ↔
        (kb.byId text ++ kb.byName text).any (fun c => decide (c.referent = some (id x))) = true
  | .Missing, text => kb.endOf text = .none

/-- What `KB.endOf` resolved to one asset was its ID or its only other
name. -/
theorem endOf_one_cases (kb : Calculus.Instance.KB) (text x : String)
    (h : kb.endOf text = .one x) :
    x = text ∨ ((∀ b ∈ kb.assets, b.id ≠ text) ∧ ∀ n ∈ kb.names, n.1 = text → n.2 = x) := by
  by_cases hid : ∃ b ∈ kb.assets, b.id = text
  · obtain ⟨b, hb, hbt⟩ := hid
    have := Calculus.Instance.endOf_id kb b hb
    rw [hbt, h] at this
    cases this
    exact Or.inl rfl
  · have hno : ∀ b ∈ kb.assets, b.id ≠ text := fun b hb hbt => hid ⟨b, hb, hbt⟩
    refine Or.inr ⟨hno, ?_⟩
    intro n hn hnt
    rw [Calculus.Instance.endOf_no_id kb text hno] at h
    have hc : (⟨0, some n.2⟩ : Candidate String) ∈ kb.byName text := by
      simp only [Calculus.Instance.KB.byName, List.mem_map, List.mem_filter, decide_eq_true_eq]
      exact ⟨n, ⟨hn, hnt⟩, rfl⟩
    have ht : Candidate.top (kb.byName text) ⟨0, some n.2⟩ = true := by
      simp only [Candidate.top, List.all_eq_true, decide_eq_true_eq]
      intro c hc'
      simp only [Calculus.Instance.KB.byName, List.mem_map] at hc'
      obtain ⟨_, _, rfl⟩ := hc'
      exact Nat.le_refl _
    have := resolve_one_agree h hc ht
    exact Option.some.inj this

/-- Law R: an end elaborated to one position names exactly the asset there,
by its own ID or as the only asset the text is another name of. -/
theorem interpret_end_unique (kb : Calculus.Instance.KB) (id : Usize → String)
    (maybe : List Usize) (text : String) (i : Usize) (he : EndIs kb id maybe (.One i) text) :
    ∃ a, kb.assets[i.val]? = some a ∧ kb.endOf text = .one a.id ∧
      (a.id = text ∨ ((∀ b ∈ kb.assets, b.id ≠ text) ∧
        ∀ n ∈ kb.names, n.1 = text → n.2 = a.id)) := by
  obtain ⟨hend, a, ha, hai⟩ := he
  rw [← hai] at hend
  exact ⟨a, ha, hend, endOf_one_cases kb text a.id hend⟩

/-- An ambiguous end is never elaborated to one position. -/
theorem end_ambiguous_never_one (kb : Calculus.Instance.KB) (id : Usize → String)
    (maybe : List Usize) (text : String) (i : Usize) (h : kb.endOf text = .ambiguous) :
    ¬ EndIs kb id maybe (.One i) text := by
  rintro ⟨he, _⟩
  rw [h] at he
  cases he

/-- `from_is` is `KB.fromIs` (law R): met for the asset the end names,
unknown for an asset an ambiguous end may name, unmet otherwise. -/
theorem from_is_implements (kb : Calculus.Instance.KB) (id : Usize → String)
    (hinj : ∀ i j, id i = id j → i = j) (maybe : Slice Usize) (e : instance.Endpoint)
    (text : String) (he : EndIs kb id maybe.val e text) (s : Usize)
    (a : Calculus.Instance.Asset) (ha : a ∈ kb.assets) (hs : a.id = id s) :
    instance.from_is e maybe s ⦃ r => factTri r = Calculus.Instance.KB.fromIs kb text (id s) ⦄ := by
  apply WP.spec_mono (Core.Instance.from_is_spec e maybe s)
  intro r hr; subst hr
  cases e with
  | One i =>
    obtain ⟨hend, _⟩ := he
    simp only [Core.Instance.fromIsF, Calculus.Instance.KB.fromIs, hend]
    by_cases h : i = s
    · subst h; simp [factTri]
    · have : id i ≠ id s := fun h' => h (hinj _ _ h')
      simp [h, this, factTri]
  | Ambiguous start len =>
    obtain ⟨hend, hin, hmem⟩ := he
    simp only [Core.Instance.fromIsF, Core.Instance.amongF, Core.Instance.amongB,
      Calculus.Instance.KB.fromIs, hend]
    have hiff : (List.range len.val).any (fun k => Core.Instance.hitsAt maybe.val s (start.val + k))
        = (kb.byId text ++ kb.byName text).any (fun c => decide (c.referent = some (id s))) := by
      apply Bool.eq_iff_iff.mpr
      rw [← hmem s, List.any_eq_true]
      constructor
      · rintro ⟨k, hk, hh⟩
        have hk' := List.mem_range.mp hk
        refine ⟨k, hk', ?_⟩
        have hs' := hin k hk'
        unfold Core.Instance.hitsAt at hh
        cases hm : maybe.val[start.val + k]? with
        | none => rw [hm] at hs'; cases hs'
        | some x => rw [hm] at hh; simp at hh; rw [hh]
      · rintro ⟨k, hk, hm⟩
        refine ⟨k, List.mem_range.mpr hk, ?_⟩
        simp [Core.Instance.hitsAt, hm]
    simp only [hiff]
    split <;> simp_all [factTri]
  | Missing =>
    have hend : kb.endOf text = .none := he
    simp only [Core.Instance.fromIsF, Calculus.Instance.KB.fromIs, hend]
    have : text ≠ id s := by
      intro h
      rw [h, ← hs, Calculus.Instance.endOf_id kb a ha] at hend
      cases hend
    simp [this, factTri]

/-- The node a resolved `to` names, as the calculus holds a link's target. -/
def targetOf (id : Usize → String) : instance.Endpoint → Option String
  | .One j => some (id j)
  | .Ambiguous _ _ => none
  | .Missing => none

/-- What the kernel is handed for one link of the KB (the gather, for a
subject at position `s` and the relation `rd` at position `rel`). -/
structure LinkIs (v : Vocabulary) (kb : Calculus.Instance.KB) (rd : RelationDecl)
    (id : Usize → String) (maybe : List Usize) (s rel : Usize) (lc : Bool)
    (pl : instance.Link) (l : Calculus.Instance.Link) : Prop where
  rel : pl.rel = rel ↔ l.rel = rd.name
  src : factTri (Core.Instance.fromIsF maybe s pl.from) = kb.fromIs l.src (id s)
  live : factTri (Core.Vocab.liveOf pl.closed lc pl.last) =
    l.live (Calculus.Instance.Table.of v rd.lifecycle)
  dst : targetOf id pl.to = l.target

/-- One link's targets, as the kernel adds them. -/
def kOne (maybe : List Usize) (s rel : Usize) (lc : Bool) (pl : instance.Link) : List Usize :=
  (Core.Instance.endsStep maybe s rel lc ([], true) pl).1

/-- Whether one link leaves the ends whole, as the kernel reads it. -/
def kWhole (maybe : List Usize) (s rel : Usize) (lc : Bool) (pl : instance.Link) : Bool :=
  (Core.Instance.endsStep maybe s rel lc ([], true) pl).2

theorem endsStep_split (maybe : List Usize) (s rel : Usize) (lc : Bool) (acc : List Usize)
    (w : Bool) (pl : instance.Link) :
    Core.Instance.endsStep maybe s rel lc (acc, w) pl =
      (acc ++ kOne maybe s rel lc pl, w && kWhole maybe s rel lc pl) := by
  unfold kOne kWhole Core.Instance.endsStep
  split
  · split <;> (try split) <;> simp
  · simp

theorem fold_split (maybe : List Usize) (s rel : Usize) (lc : Bool) :
    ∀ (pls : List instance.Link) (acc : List Usize) (w : Bool),
      pls.foldl (Core.Instance.endsStep maybe s rel lc) (acc, w) =
        (acc ++ pls.flatMap (kOne maybe s rel lc), w && pls.all (kWhole maybe s rel lc)) := by
  intro pls
  induction pls with
  | nil => intro acc w; simp
  | cons pl rest ih =>
    intro acc w
    rw [List.foldl_cons, endsStep_split, ih]
    simp [Bool.and_assoc]

/-- One link's target, as `endsOf` reads it. -/
def cOne (v : Vocabulary) (kb : Calculus.Instance.KB) (a : Calculus.Instance.Asset)
    (rd : RelationDecl) (l : Calculus.Instance.Link) : Option String :=
  if kb.fromIs l.src a.id = .yes ∧ l.rel = rd.name ∧
      l.live (Calculus.Instance.Table.of v rd.lifecycle) = .yes then l.target else none

/-- Whether one link leaves the ends whole, as `endsOf` reads it. -/
def cWhole (v : Vocabulary) (kb : Calculus.Instance.KB) (a : Calculus.Instance.Asset)
    (rd : RelationDecl) (l : Calculus.Instance.Link) : Bool :=
  let t := Calculus.Instance.Table.of v rd.lifecycle
  (!decide (kb.fromIs l.src a.id = .yes ∧ l.rel = rd.name) ||
      (decide (l.live t ≠ .unknown) && (!decide (l.live t = .yes) || l.target.isSome))) &&
    (!decide (kb.fromIs l.src a.id = .unknown ∧ l.rel = rd.name) || decide (l.live t = .no))

/-- `endsOf` read link by link. -/
theorem endsOf_split (v : Vocabulary) (kb : Calculus.Instance.KB) (a : Calculus.Instance.Asset)
    (rd : RelationDecl) :
    Calculus.Instance.endsOf v kb a rd =
      (kb.links.filterMap (cOne v kb a rd), kb.whole && kb.links.all (cWhole v kb a rd)) := by
  unfold Calculus.Instance.endsOf
  simp only
  congr 1
  · generalize kb.links = ls
    induction ls with
    | nil => rfl
    | cons l rest ih =>
      by_cases h1 : kb.fromIs l.src a.id = .yes ∧ l.rel = rd.name
      · rw [List.filter_cons_of_pos (by simpa using h1)]
        by_cases h2 : l.live (Calculus.Instance.Table.of v rd.lifecycle) = .yes
        · rw [List.filter_cons_of_pos (by simpa using h2), List.filterMap_cons,
            List.filterMap_cons, ih]
          have : cOne v kb a rd l = l.target := by unfold cOne; rw [if_pos ⟨h1.1, h1.2, h2⟩]
          rw [this]
        · rw [List.filter_cons_of_neg (by simpa using h2), ih, List.filterMap_cons]
          have : cOne v kb a rd l = none := by
            unfold cOne; rw [if_neg (fun h => h2 h.2.2)]
          rw [this]
      · rw [List.filter_cons_of_neg (by simpa using h1), ih, List.filterMap_cons]
        have : cOne v kb a rd l = none := by
          unfold cOne; rw [if_neg (fun h => h1 ⟨h.1, h.2.1⟩)]
        rw [this]
  · rw [Bool.and_assoc, Bool.and_assoc]
    congr 1
    apply Bool.eq_iff_iff.mpr
    simp only [Bool.and_eq_true, List.all_eq_true, List.mem_filter, decide_eq_true_eq, cWhole,
      Bool.or_eq_true, Bool.not_eq_true', decide_eq_false_iff_not, ne_eq]
    constructor
    · rintro ⟨h1, h2, h3⟩ l hl
      refine ⟨?_, ?_⟩
      · by_cases hp : kb.fromIs l.src a.id = .yes ∧ l.rel = rd.name
        · refine Or.inr ⟨by simpa using h1 l ⟨hl, by simpa using hp⟩, ?_⟩
          by_cases hy : l.live (Calculus.Instance.Table.of v rd.lifecycle) = .yes
          · exact Or.inr (by simpa using h2 l ⟨⟨hl, by simpa using hp⟩, by simpa using hy⟩)
          · exact Or.inl hy
        · exact Or.inl hp
      · by_cases hq : kb.fromIs l.src a.id = .unknown ∧ l.rel = rd.name
        · exact Or.inr (by simpa using h3 l ⟨hl, by simpa using hq⟩)
        · exact Or.inl hq
    · intro h
      refine ⟨?_, ?_, ?_⟩
      · rintro l ⟨hl, hp⟩
        rcases (h l hl).1 with hn | ⟨hk, _⟩
        · exact absurd (by simpa using hp) hn
        · simpa using hk
      · rintro l ⟨⟨hl, hp⟩, hy⟩
        rcases (h l hl).1 with hn | ⟨_, hr⟩
        · exact absurd (by simpa using hp) hn
        · rcases hr with hny | hs
          · exact absurd (by simpa using hy) hny
          · simpa using hs
      · rintro l ⟨hl, hq⟩
        rcases (h l hl).2 with hn | hno
        · exact absurd (by simpa using hq) hn
        · simpa using hno

/-- One link, read by the kernel and by the calculus, says the same. -/
theorem one_link_agrees (v : Vocabulary) (kb : Calculus.Instance.KB) (rd : RelationDecl)
    (id : Usize → String) (maybe : List Usize) (s rel : Usize) (lc : Bool)
    (a : Calculus.Instance.Asset) (ha : a.id = id s) (pl : instance.Link)
    (l : Calculus.Instance.Link) (h : LinkIs v kb rd id maybe s rel lc pl l) :
    (kOne maybe s rel lc pl).map id = (cOne v kb a rd l).toList ∧
      kWhole maybe s rel lc pl = cWhole v kb a rd l := by
  have hsrc := h.src
  have hlive := h.live
  have hto := h.dst
  rw [← ha] at hsrc
  unfold kOne kWhole Core.Instance.endsStep cOne cWhole
  by_cases hrel : pl.rel = rel
  · have hr : l.rel = rd.name := h.rel.mp hrel
    rw [if_pos hrel]
    cases hf : Core.Instance.fromIsF maybe s pl.from <;>
      cases hl : Core.Vocab.liveOf pl.closed lc pl.last <;>
      rw [hf] at hsrc <;> rw [hl] at hlive <;>
      simp only [factTri] at hsrc hlive <;>
      simp only [← hsrc, ← hlive, hr] <;>
      (try cases hpt : pl.to) <;>
      (try rw [hpt] at hto) <;>
      simp [targetOf] at hto <;> simp [← hto]
  · have hr : l.rel ≠ rd.name := fun h' => hrel (h.rel.mpr h')
    rw [if_neg hrel]
    simp [hr]

/-- The fold the kernel's loop is (`Core.Instance.endsF`), read as nodes, is
`endsOf` over the links the gather handed it. -/
theorem endsF_agrees (v : Vocabulary) (kb : Calculus.Instance.KB) (rd : RelationDecl)
    (a : Calculus.Instance.Asset) (pls : List instance.Link) (maybe : List Usize)
    (s rel : Usize) (t : instance.Told) (id : Usize → String) (ha : a.id = id s)
    (hl : List.Forall₂ (LinkIs v kb rd id maybe s rel t.lifecycle) pls kb.links)
    (hw : t.whole = kb.whole) :
    ((Core.Instance.endsF pls maybe s rel t).1.map id, (Core.Instance.endsF pls maybe s rel t).2) =
      Calculus.Instance.endsOf v kb a rd := by
  rw [endsOf_split]
  unfold Core.Instance.endsF
  rw [fold_split]
  simp only [List.nil_append, hw]
  have key : ∀ (pls : List instance.Link) (ls : List Calculus.Instance.Link),
      List.Forall₂ (LinkIs v kb rd id maybe s rel t.lifecycle) pls ls →
      (pls.flatMap (kOne maybe s rel t.lifecycle)).map id = ls.filterMap (cOne v kb a rd) ∧
        pls.all (kWhole maybe s rel t.lifecycle) = ls.all (cWhole v kb a rd) := by
    intro pls ls h
    induction h with
    | nil => simp
    | @cons x y xs ys hx _ ih =>
      obtain ⟨h1, h2⟩ := one_link_agrees v kb rd id maybe s rel t.lifecycle a ha x y hx
      refine ⟨?_, ?_⟩
      · rw [List.flatMap_cons, List.map_append, h1, ih.1, List.filterMap_cons]
        cases cOne v kb a rd y <;> simp
      · rw [List.all_cons, List.all_cons, h2, ih.2]
  obtain ⟨k1, k2⟩ := key _ _ hl
  rw [k1, k2]

/-- `ends_of` is `Calculus.Instance.endsOf` over the links the gather
handed it: the targets (read as the nodes they are) and whether they are
all of them. -/
theorem ends_of_implements (v : Vocabulary) (kb : Calculus.Instance.KB) (rd : RelationDecl)
    (a : Calculus.Instance.Asset) (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (t : instance.Told) (id : Usize → String) (ha : a.id = id s)
    (hl : List.Forall₂ (LinkIs v kb rd id maybe.val s rel t.lifecycle) links.val kb.links)
    (hw : t.whole = kb.whole) :
    instance.ends_of links maybe s rel t ⦃ r =>
      (r.ends.val.map id, r.whole) = Calculus.Instance.endsOf v kb a rd ⦄ := by
  apply WP.spec_mono (Core.Instance.ends_of_spec links maybe s rel t)
  intro r hr
  rw [← endsF_agrees v kb rd a links.val maybe.val s rel t id ha hl hw, ← hr]

/-- What `out:R` says, as a word of the calculus. -/
theorem searchF_is_search (w f : Bool) :
    factTri (Core.Account.searchF w f) = Calculus.search w f := by
  cases w <;> cases f <;> rfl

/-- `counted` over positions is `counted` over the nodes they are, when
distinct positions are distinct nodes. -/
theorem counted_nodes {ρ : Type} [DecidableEq ρ] (ask : vocab.Ask) (w : Bool) (es : List Usize)
    (id : Usize → ρ)
    (hinj : ∀ i j, id i = id j → i = j) (d : Bool)
    (hd : d = true ↔ ∃ x ∈ es, ∃ y ∈ es, x ≠ y) :
    fitOf (Core.Vocab.placedOf .Met (Core.Vocab.countedOf ask w (!es.isEmpty) d)) =
      placed .yes (Calculus.counted (askOf ask) w (es.map id)) := by
  have hdiff : Calculus.differ (es.map id) = d := by
    apply Bool.eq_iff_iff.mpr
    rw [Calculus.differ_iff, hd]
    constructor
    · rintro ⟨p, hp, q, hq, hpq⟩
      obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hp
      obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hq
      exact ⟨x, hx, y, hy, fun h => hpq (by rw [h])⟩
    · rintro ⟨x, hx, y, hy, hxy⟩
      exact ⟨id x, List.mem_map_of_mem hx, id y, List.mem_map_of_mem hy,
        fun h => hxy (hinj _ _ h)⟩
  have he : (es.map id).isEmpty = es.isEmpty := by simp
  cases ask <;> cases w <;> cases d <;> cases hn : es.isEmpty <;>
    simp [Core.Vocab.countedOf, Core.Account.searchF, Core.Vocab.notF, Core.Vocab.bothF,
      Core.Vocab.placedOf, Calculus.counted, Calculus.atLeastOne, Calculus.atMostOne,
      Calculus.search, Calculus.Tri.and, askOf, fitOf, placed, he, hn, hdiff]

/-- `out:R` over the ends is `atLeastOne` of them (`Calculus.Instance.out_is_count`). -/
theorem out_atom_implements (e : instance.Ends) :
    instance.out_atom e ⦃ r => factTri r = Calculus.atLeastOne e.whole e.ends.val ⦄ := by
  apply WP.spec_mono (Core.Instance.out_atom_spec e)
  intro r hr
  rw [hr, searchF_is_search]
  rfl

/-- The counted place is law V's `placed` over `Calculus.counted` of the
ends. -/
theorem count_place_implements (ask : vocab.Ask) (e : instance.Ends) :
    instance.count_place ask e ⦃ r =>
      fitOf r = placed .yes (Calculus.counted (askOf ask) e.whole (e.ends.val.map (·.val))) ⦄ := by
  apply WP.spec_mono (Core.Instance.count_place_spec ask e)
  intro r hr
  rw [hr (decide (∃ x ∈ e.ends.val, ∃ y ∈ e.ends.val, x ≠ y)) (by simp)]
  exact counted_nodes ask _ _ (·.val) (fun i j h => UScalar.eq_of_val_eq h) _ (by simp)

/-- Law V on the one value: `interpret` returns the model's `endsOf`, its
`out:R` is `outAtom … none` and its count the counted place, both read
from that same value. -/
theorem interpret_agrees (v : Vocabulary) (kb : Calculus.Instance.KB) (rd : RelationDecl)
    (hr : v.relationDecl rd.name = some rd) (a : Calculus.Instance.Asset)
    (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (ask : Option vocab.Ask) (t : instance.Told) (id : Usize → String)
    (hinj : ∀ i j, id i = id j → i = j) (ha : a.id = id s)
    (hl : List.Forall₂ (LinkIs v kb rd id maybe.val s rel t.lifecycle) links.val kb.links)
    (hw : t.whole = kb.whole) :
    instance.interpret links maybe s rel ask t ⦃ r =>
      (r.ends.ends.val.map id, r.ends.whole) = Calculus.Instance.endsOf v kb a rd ∧
      factTri r.out = Calculus.Instance.outAtom v kb a rd.name none ∧
      ∀ k, ask = some k → fitOf r.count =
        placed .yes (Calculus.counted (askOf k) (Calculus.Instance.endsOf v kb a rd).2
          (Calculus.Instance.endsOf v kb a rd).1) ⦄ := by
  have hE := endsF_agrees v kb rd a links.val maybe.val s rel t id ha hl hw
  apply WP.spec_mono (Core.Instance.interpret_spec links maybe s rel ask t)
  rintro r ⟨he, ho, _, hc⟩
  rw [← he] at hE
  refine ⟨hE, ?_, ?_⟩
  · rw [ho, searchF_is_search, Calculus.Instance.out_is_count v kb a rd hr, ← hE]
    simp [Calculus.atLeastOne]
  · intro k hk
    rw [← hE]
    rw [hc k hk (decide (∃ x ∈ r.ends.ends.val, ∃ y ∈ r.ends.ends.val, x ≠ y)) (by simp)]
    exact counted_nodes k _ _ id hinj _ (by simp)

/-- Law U on the one value, read in the KB: "no" for `out:R`, and a misfit
for a missing end, each need the KB whole. -/
theorem interpret_absence_needs_whole_kb (v : Vocabulary) (kb : Calculus.Instance.KB)
    (rd : RelationDecl) (a : Calculus.Instance.Asset) (links : Slice instance.Link)
    (maybe : Slice Usize) (s rel : Usize) (ask : Option vocab.Ask) (t : instance.Told)
    (id : Usize → String) (ha : a.id = id s)
    (hl : List.Forall₂ (LinkIs v kb rd id maybe.val s rel t.lifecycle) links.val kb.links)
    (hw : t.whole = kb.whole) :
    instance.interpret links maybe s rel ask t ⦃ r =>
      (r.out = .Unmet ∨ (r.count = .Misfit ∧ r.ends.ends.val = [])) →
        kb.whole = true ∧ r.ends.whole = true ⦄ := by
  have hE := endsF_agrees v kb rd a links.val maybe.val s rel t id ha hl hw
  apply WP.spec_mono (WP.spec_and (Core.Instance.interpret_spec links maybe s rel ask t)
    (Core.Instance.interpret_absence_needs_whole links maybe s rel ask t))
  rintro r ⟨⟨he, _⟩, habs⟩ h
  have hwr := habs h
  refine ⟨?_, hwr⟩
  rw [← he, endsOf_split] at hE
  have h2 := congrArg Prod.snd hE
  simp only at h2
  rw [hwr] at h2
  have h3 := h2.symm
  simp only [Bool.and_eq_true] at h3
  exact h3.1

/-- The two consumers read one value (#357, #381): over one call, `out:R`
is "no" exactly when the count of a relation asking `some` is a misfit, and
unknown exactly when it is untyped; no gather is assumed. -/
theorem consume_same_facts_where (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (t : instance.Told) :
    instance.interpret links maybe s rel (some .Some) t ⦃ r =>
      (r.out = .Unmet ↔ r.count = .Misfit) ∧ (r.out = .Unknown ↔ r.count = .Untyped) ⦄ := by
  apply WP.spec_mono (Core.Instance.interpret_spec links maybe s rel (some .Some) t)
  rintro r ⟨_, ho, _, hc⟩
  have hc' := hc .Some rfl (decide (∃ x ∈ r.ends.ends.val, ∃ y ∈ r.ends.ends.val, x ≠ y)) (by simp)
  rw [ho, hc']
  cases r.ends.whole <;> cases r.ends.ends.val.isEmpty <;>
    simp [Core.Account.searchF, Core.Vocab.countedOf, Core.Vocab.placedOf]

end Writfold.Core.Conform
