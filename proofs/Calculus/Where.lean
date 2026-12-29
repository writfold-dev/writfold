import Calculus.Instance
import Calculus.Query
import Calculus.Counted
/-!
# What a `--where` atom reads of a record (#340, RFC 2026-12-02-kb-queries-in-ontology-terms)

`Query.lean` starts once each clause has been judged. This file says what
`out:`, `in:`, `has:` and `fit:` judge, over the record model of
`Instance.lean`, with the same two words the vocabulary reads: `live` (a link
that counts) and `present` (a key that is there). So a guardrail and a
constraint put to the same record agree:

- `out_is_count`: `out:R` is `atLeastOne` over the ends the count of `R`
  finds, so `!out:R` holds exactly when `each_from` finds no end
  (`out_agrees_with_count`), and on a partial input it is never told no.
- `in_iff_live_end`: `in:R` holds exactly when a live link of `R` reaches the
  record.
- `has_iff_present`: `has:K` holds exactly when a `required` `K` is present.
- `fit_atom_eq_fit`: the `fit:` atom is `Instance.fit`, counted places
  included.
- `out_alias_witness`, `out_ambiguous_never_no`, `out_ambiguous_no_witness`,
  `in_ambiguous_never_no`, `count_ambiguous_never_missing` (#343): `out:`,
  `in:` and the count read a link's `from` through one resolution
  (`KB.endOf`, law R), so a link written from another name of an asset is
  its link, and one written from a name of two assets is neither a match nor
  a miss for either.

Finding the links and reading raw JSON stay tested IO.
-/
namespace Calculus.Instance

open Calculus.Ontology

/-! ## `out:` and `in:` -/

/-- Whether a link may be the one a target names: a resolved end must be
it; an end that did not resolve may be. With no target, any end. -/
def aims (to : Option String) (target : Option String) : Bool :=
  match target with
  | none => true
  | some x => to.all (fun e => decide (e = x))

/-- `out:R` and `out:R=T`: a search over the links of type `R` whose
`from` resolves to the record (`KB.fromIs`, as the count reads it, #343).
A live, resolved link is a witness; "none" needs every relationship file
read, every link's liveness told, every live link resolved, and no link
whose `from` is ambiguous and may be the record live or untold. -/
def outAtom (v : Vocabulary) (kb : KB) (a : Asset) (rel : Name) (to : Option String) : Tri :=
  let t := linkTable v (v.relationDecl rel)
  let ls := kb.links.filter (fun l =>
    kb.fromIs l.src a.id = .yes ∧ l.rel = rel ∧ aims to l.target = true)
  let maybe := kb.links.filter (fun l =>
    kb.fromIs l.src a.id = .unknown ∧ l.rel = rel ∧ aims to l.target = true)
  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown) &&
      (decide (l.live t ≠ .yes) || l.target.isSome)) && maybe.all (fun l => decide (l.live t = .no)))
    (ls.any (fun l => decide (l.live t = .yes) && l.target.isSome))

/-- `in:R` and `in:R=S`: a search over the links of type `R` that resolved
to the record, from `S` as `KB.fromIs` resolves it. A live one is a
witness; "none" needs every relationship file read, every such link's
liveness told, and no live or untold link whose `from` may be `S`. -/
def inAtom (v : Vocabulary) (kb : KB) (a : Asset) (rel : Name) (src : Option String) : Tri :=
  let t := linkTable v (v.relationDecl rel)
  let to := kb.links.filter (fun l => l.target = some a.id ∧ l.rel = rel)
  let ls := to.filter (fun l => src.all (fun s => decide (kb.fromIs l.src s = .yes)))
  let maybe := to.filter (fun l => src.any (fun s => decide (kb.fromIs l.src s = .unknown)))
  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown)) &&
      maybe.all (fun l => decide (l.live t = .no)))
    (ls.any (fun l => decide (l.live t = .yes)))

/-- A live, resolved link is found exactly when the live links' targets are
not empty. -/
theorem any_live_resolved (t : Table) (ls : List Link) :
    ls.any (fun l => decide (l.live t = .yes) && l.target.isSome) =
      !((ls.filter (fun l => decide (l.live t = .yes))).filterMap (·.target)).isEmpty := by
  induction ls with
  | nil => rfl
  | cons l r ih =>
    simp only [List.any_cons, List.filter_cons]
    by_cases hy : l.live t = .yes
    · cases ht : l.target <;> simp [hy, ht, ih]
    · simp [hy, ih]

/-- Every link told and every live one resolved, read link by link or as
two passes. -/
theorem all_live_resolved (t : Table) (ls : List Link) :
    ls.all (fun l => decide (l.live t ≠ .unknown) && (decide (l.live t ≠ .yes) || l.target.isSome)) =
      (ls.all (fun l => decide (l.live t ≠ .unknown)) &&
        (ls.filter (fun l => decide (l.live t = .yes))).all (fun l => l.target.isSome)) := by
  apply Bool.eq_iff_iff.mpr
  simp only [List.all_eq_true, Bool.and_eq_true, List.mem_filter, decide_eq_true_eq,
    Bool.or_eq_true, ne_eq]
  constructor
  · intro h
    refine ⟨fun l hl => (h l hl).1, fun l ⟨hl, hy⟩ => ?_⟩
    rcases (h l hl).2 with hn | hs
    · exact absurd hy (by simpa using hn)
    · exact hs
  · rintro ⟨h1, h2⟩ l hl
    refine ⟨h1 l hl, ?_⟩
    by_cases hy : l.live t = .yes
    · exact Or.inr (h2 l ⟨hl, by simpa using hy⟩)
    · exact Or.inl (by simpa using hy)

/-- `out:R` is the count's search for one end: over the ends `endsOf`
finds, the targets of the live links from the record, and the same
account of what was read. -/
theorem out_is_count (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (hr : v.relationDecl r.name = some r) :
    outAtom v kb a r.name none = atLeastOne (endsOf v kb a r).2 (endsOf v kb a r).1 := by
  have ha : ∀ x : Option String, aims none x = true := by
    intro x; cases x <;> rfl
  simp only [outAtom, endsOf, atLeastOne, hr, linkTable, ha, and_true]
  rw [any_live_resolved, all_live_resolved]
  simp only [Bool.and_assoc]

/-- `out:R` holds exactly when the count of `R` finds an end from the
record, in any universe: a live, resolved link is a witness. -/
theorem out_iff_live_end (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (hr : v.relationDecl r.name = some r) :
    outAtom v kb a r.name none = .yes ↔ (endsOf v kb a r).1 ≠ [] := by
  rw [out_is_count v kb a r hr, atLeastOne, search_yes_iff]
  simp

/-- `!out:R` holds exactly when `each_from` asking for some end finds none,
so a guardrail "no service is without an owner" and the count agree. -/
theorem out_agrees_with_count (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (hr : v.relationDecl r.name = some r) :
    (outAtom v kb a r.name none).not = .yes ↔
      counted .some (endsOf v kb a r).2 (endsOf v kb a r).1 = .no := by
  rw [out_is_count v kb a r hr]
  simp only [counted]
  cases atLeastOne (endsOf v kb a r).2 (endsOf v kb a r).1 <;> simp [Tri.not]

/-- On a partial input `out:` is never told no (law U). -/
theorem out_no_needs_whole (v : Vocabulary) (kb : KB) (a : Asset) (rel : Name)
    (to : Option String) (h : outAtom v kb a rel to = .no) : kb.whole = true := by
  have := absence_needs_whole _ _ h
  simp only [Bool.and_eq_true] at this
  exact this.1.1

/-- A closed link is never a witness of `out:`. -/
theorem out_closed_never_counts (v : Vocabulary) (a : Asset) (l : Link) (rel : Name)
    (hs : l.src = a.id) (hrel : l.rel = rel) (hc : l.state.getD "" ∈ closedWords) :
    outAtom v { assets := [], links := [l] } a rel none = .no := by
  have hl : l.live (linkTable v (v.relationDecl rel)) = .no := by
    unfold Link.live
    exact live_closed_never_counts _ _ _ hc
  have ha : aims none l.target = true := by cases l.target <;> rfl
  simp [outAtom, KB.fromIs, KB.endOf, «scoped», scopedRes, KB.byId, KB.byName, resolve_nil,
    hs, hrel, ha, hl, search]

/-- `in:R` holds exactly when a live link of `R` resolved to the record. -/
theorem in_iff_live_end (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (hr : v.relationDecl r.name = some r) :
    inAtom v kb a r.name none = .yes ↔
      ∃ l ∈ kb.links, l.rel = r.name ∧ l.target = some a.id ∧
        l.live (Table.of v r.lifecycle) = .yes := by
  simp only [inAtom, hr, linkTable, search_yes_iff, List.any_eq_true, List.mem_filter,
    decide_eq_true_eq, Option.all_none, and_true]
  constructor
  · rintro ⟨l, ⟨hl, ht, hrel⟩, hy⟩
    exact ⟨l, hl, hrel, ht, hy⟩
  · rintro ⟨l, hl, hrel, ht, hy⟩
    exact ⟨l, ⟨hl, ht, hrel⟩, hy⟩

/-- On a partial input `in:` is never told no (law U). -/
theorem in_no_needs_whole (v : Vocabulary) (kb : KB) (a : Asset) (rel : Name)
    (src : Option String) (h : inAtom v kb a rel src = .no) : kb.whole = true := by
  have := absence_needs_whole _ _ h
  simp only [Bool.and_eq_true] at this
  exact this.1.1

/-! ## A query's written target (law R, #380) -/

/-- An atom over a query's written target (`out:R=T`, `in:R=S`), read as a
link's end is read (`KB.endOf`): an ID or another name of one asset is that
asset; text nothing answers to is matched as written; another name of two
assets is "no" only when the atom is "no" of every asset it may name, and a
doubt otherwise: never a silent miss, and never a match, since which asset
is meant cannot be told. -/
def overTarget (kb : KB) (f : Option String → Tri) : Option String → Tri
  | none => f none
  | some t => match kb.endOf t with
    | .one x => f (some x)
    | .none => f (some t)
    | .ambiguous =>
      if ((kb.byId t ++ kb.byName t).filterMap (·.referent)).all (fun x => decide (f (some x) = .no))
      then .no else .unknown

/-- A target that is another name of two assets is never "no" while the
atom is not "no" of one of them (#380). -/
theorem target_ambiguous_never_no (kb : KB) (f : Option String → Tri) (t x : String)
    (ha : kb.endOf t = .ambiguous) (hn : (t, x) ∈ kb.names) (hf : f (some x) ≠ .no) :
    overTarget kb f (some t) ≠ .no := by
  simp only [overTarget, ha]
  have hx : x ∈ (kb.byId t ++ kb.byName t).filterMap (·.referent) := by
    refine List.mem_filterMap.mpr ⟨⟨0, some x⟩, List.mem_append.mpr (Or.inr ?_), rfl⟩
    simp only [KB.byName, List.mem_map, List.mem_filter, decide_eq_true_eq]
    exact ⟨_, ⟨hn, rfl⟩, rfl⟩
  have hall : (((kb.byId t ++ kb.byName t).filterMap (·.referent)).all
      (fun x => decide (f (some x) = .no))) = false := by
    rw [List.all_eq_false]
    exact ⟨x, hx, by simpa using hf⟩
  rw [hall]
  simp

/-- Nor is an ambiguous target ever a match: which asset it means cannot
be told. -/
theorem target_ambiguous_never_yes (kb : KB) (f : Option String → Tri) (t : String)
    (ha : kb.endOf t = .ambiguous) : overTarget kb f (some t) ≠ .yes := by
  simp only [overTarget, ha]
  split <;> simp

/-- A target that names one asset is that asset, for the atom as for a
link's end. -/
theorem target_one (kb : KB) (f : Option String → Tri) (t x : String)
    (h : kb.endOf t = .one x) : overTarget kb f (some t) = f (some x) := by
  simp [overTarget, h]

/-! ## A link written from another name (law R, #343) -/

/-- `out:R` holds of an asset through a live, resolved link written from
another name of it: the name is the asset, for `out:` as for the count
(`out_is_count`), so `out_agrees_with_count` holds on an alias `from`. -/
theorem out_alias_witness (v : Vocabulary) (kb : KB) (a : Asset) (l : Link) (rel : Name)
    (hl : l ∈ kb.links) (hid : ∀ b ∈ kb.assets, b.id ≠ l.src)
    (hn : (l.src, a.id) ∈ kb.names) (hone : ∀ n ∈ kb.names, n.1 = l.src → n.2 = a.id)
    (hrel : l.rel = rel) (hy : l.live (linkTable v (v.relationDecl rel)) = .yes)
    (ht : l.target.isSome) : outAtom v kb a rel none = .yes := by
  have hf : kb.fromIs l.src a.id = .yes := by
    simp [KB.fromIs, endOf_name kb l.src a.id hid hn hone]
  have ha : aims none l.target = true := by cases l.target <;> rfl
  simp only [outAtom, search_yes_iff, List.any_eq_true, List.mem_filter, decide_eq_true_eq,
    Bool.and_eq_true]
  exact ⟨l, ⟨hl, hf, hrel, ha⟩, hy, ht⟩

/-- A link whose `from` is another name of two assets is never a miss for
an asset it may name: while it is live or untold, `!out:R` is not told. -/
theorem out_ambiguous_never_no (v : Vocabulary) (kb : KB) (a : Asset) (l : Link) (rel : Name)
    (hl : l ∈ kb.links) (ha : kb.endOf l.src = .ambiguous) (hn : (l.src, a.id) ∈ kb.names)
    (hrel : l.rel = rel) (hlive : l.live (linkTable v (v.relationDecl rel)) ≠ .no) :
    outAtom v kb a rel none ≠ .no := by
  intro h
  have hw := absence_needs_whole _ _ h
  simp only [Bool.and_eq_true, List.all_eq_true, List.mem_filter, decide_eq_true_eq] at hw
  have haim : aims none l.target = true := by cases l.target <;> rfl
  exact hlive (hw.2 l ⟨hl, fromIs_ambiguous kb _ _ ha hn, hrel, haim⟩)

/-- Nor is it a match: links whose `from` is ambiguous are no witness. -/
theorem out_ambiguous_no_witness (v : Vocabulary) (kb : KB) (a : Asset) (rel : Name)
    (h : ∀ l ∈ kb.links, l.rel = rel → kb.endOf l.src = .ambiguous) :
    outAtom v kb a rel none ≠ .yes := by
  intro hy
  simp only [outAtom, search_yes_iff, List.any_eq_true, List.mem_filter, decide_eq_true_eq] at hy
  obtain ⟨l, ⟨hl, hf, hrel, _⟩, _⟩ := hy
  have hne : kb.fromIs l.src a.id ≠ .yes := by
    unfold KB.fromIs; rw [h l hl hrel]; dsimp only; split <;> simp
  exact hne hf

/-- From the other end: `in:R=S` is never told no of a record a live link
reaches whose `from` is a name of two assets, one of them `S`. -/
theorem in_ambiguous_never_no (v : Vocabulary) (kb : KB) (a : Asset) (l : Link) (rel : Name)
    (s : String) (hl : l ∈ kb.links) (ha : kb.endOf l.src = .ambiguous)
    (hn : (l.src, s) ∈ kb.names) (ht : l.target = some a.id) (hrel : l.rel = rel)
    (hlive : l.live (linkTable v (v.relationDecl rel)) ≠ .no) :
    inAtom v kb a rel (some s) ≠ .no := by
  intro h
  have hw := absence_needs_whole _ _ h
  simp only [Bool.and_eq_true, List.all_eq_true, List.mem_filter, decide_eq_true_eq,
    Option.any_some] at hw
  exact hlive (hw.2 l ⟨⟨hl, ht, hrel⟩, fromIs_ambiguous kb _ _ ha hn⟩)

/-- The count says the same of an ambiguous `from`: a subject it may name
is never told it has no end (`out_agrees_with_count`). -/
theorem count_ambiguous_never_missing (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (hr : v.relationDecl r.name = some r) (l : Link) (hl : l ∈ kb.links)
    (ha : kb.endOf l.src = .ambiguous) (hn : (l.src, a.id) ∈ kb.names) (hrel : l.rel = r.name)
    (hlive : l.live (Table.of v r.lifecycle) ≠ .no) :
    counted .some (endsOf v kb a r).2 (endsOf v kb a r).1 ≠ .no := by
  intro hc
  have hl' : l.live (linkTable v (v.relationDecl r.name)) ≠ .no := by
    simpa [linkTable, hr] using hlive
  have := (out_agrees_with_count v kb a r hr).mpr hc
  apply out_ambiguous_never_no v kb a l r.name hl ha hn hrel hl'
  cases ho : outAtom v kb a r.name none <;> simp_all [Tri.not]

/-! ## `has:` -/

/-- The keys a field of the record's kind chain declares. -/
def typedOf (v : Vocabulary) (a : Asset) : List String :=
  match a.kind with
  | none => []
  | some w => v.typedKeys w

/-- Whether the record's kind chain read whole: `true` for an asset with no
kind, the chain's whole flag for a declared kind, and `v.kindsWhole` for a
kind that did not read (#1660). -/
def chainWholeOf (v : Vocabulary) (a : Asset) : Bool :=
  match a.kind with
  | none => true
  | some w => match v.kindDecl w with
    | some _ => (climb v.up v.kinds.length w).2
    | none => v.kindsWhole

/-- `has:K`: whether the record holds a value for the key, read as a
`required` place reads it; unknown when the raw JSON did not parse or when
an untyped boolean may be typed by an unread kind (#1660). -/
def hasAtom (v : Vocabulary) (a : Asset) (key : String) : Tri :=
  match a.values with
  | none => .unknown
  | some _ => a.presence (typedOf v a) (chainWholeOf v a) key

/-- `has:K` holds exactly when a `required` `K` is present: the place
`ancestor_speaks` finds for it fits. -/
theorem has_iff_present (v : Vocabulary) (a : Asset) (w : Name) (hw : a.kind = some w)
    (d : KindDecl) (hd : v.kindDecl w = some d) (key : String) :
    hasAtom v a key = .yes ↔
      placed .yes (a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key) = .fits := by
  simp only [hasAtom, typedOf, chainWholeOf, hw, hd]
  cases hv : a.values with
  | none =>
    simp only [Asset.presence, Asset.held, Asset.reading, hv]
    simp [Held.presence, Held.present, placed, search]
  | some _ =>
    cases a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key <;> simp [placed]

/-- With the raw JSON read, `!has:K` holds exactly when a `required` `K`
is a misfit. -/
theorem has_no_iff_required_misfit (v : Vocabulary) (a : Asset) (w : Name) (hw : a.kind = some w)
    (d : KindDecl) (hd : v.kindDecl w = some d) (vs : List Reading) (hv : a.values = some vs)
    (key : String) :
    (hasAtom v a key).not = .yes ↔
      placed .yes (a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key) = .misfit := by
  simp only [hasAtom, typedOf, chainWholeOf, hw, hd, hv]
  cases a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key <;> simp [placed, Tri.not]

/-! ## `fit:` -/

/-- `fit:W`: whether a record's fit is the word named. An untyped record
is a doubt: it is refused no other word. -/
def fitIs (f w : Fit) : Tri :=
  if f = w then .yes else if f = .untyped then .unknown else .no

/-- The `fit:W` atom as a query reads it: the places `judge` finds and the
counted ones, rolled up by law V. -/
def fitAtom (v : Vocabulary) (kb : KB) (a : Asset) (w : Fit) : Tri :=
  fitIs (Fit.all ([kindPlace v a] ++ (match a.kind with | none => [] | some k => kindPlaces v a k) ++
    statePlace a.state (assetTable v a) ++ countPlaces v kb a)) w

/-- The `fit:` atom is the record's fit, counted places included. -/
theorem fit_atom_eq_fit (v : Vocabulary) (kb : KB) (a : Asset) (w : Fit) :
    fitAtom v kb a w = fitIs (fit v kb a) w := rfl

/-- `fit:W` holds exactly when the record's fit is `W`; an untyped record
is never told no. -/
theorem fit_is_iff (f w : Fit) : (fitIs f w = .yes ↔ f = w) ∧ (f = .untyped → fitIs f w ≠ .no) := by
  constructor
  · unfold fitIs
    by_cases h : f = w <;> simp [h]
    split <;> simp
  · intro hu
    subst hu
    unfold fitIs
    split <;> simp

/-- A record `vocab check` calls a misfit for its count is matched by
`fit:misfit`. -/
theorem count_misfit_matches (v : Vocabulary) (kb : KB) (a : Asset)
    (h : fit v kb a = .misfit) : fitAtom v kb a .misfit = .yes := by
  rw [fit_atom_eq_fit, h]
  simp [fitIs]

end Calculus.Instance
