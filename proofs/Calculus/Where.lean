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

/-- `out:R` and `out:R=T`: a search over the links of type `R` from the
record. A live, resolved link is a witness; "none" needs every
relationship file read, every link's liveness told and every live link
resolved. -/
def outAtom (v : Vocabulary) (kb : KB) (a : Asset) (rel : Name) (to : Option String) : Tri :=
  let t := linkTable v (v.relationDecl rel)
  let ls := kb.links.filter (fun l => l.src = a.id ∧ l.rel = rel ∧ aims to l.target = true)
  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown) &&
      (decide (l.live t ≠ .yes) || l.target.isSome)))
    (ls.any (fun l => decide (l.live t = .yes) && l.target.isSome))

/-- `in:R` and `in:R=S`: a search over the links of type `R` that resolved
to the record. A live one is a witness; "none" needs every relationship
file read and every such link's liveness told. -/
def inAtom (v : Vocabulary) (kb : KB) (a : Asset) (rel : Name) (src : Option String) : Tri :=
  let t := linkTable v (v.relationDecl rel)
  let ls := kb.links.filter (fun l =>
    l.target = some a.id ∧ l.rel = rel ∧ src.all (fun s => decide (s = l.src)) = true)
  search (kb.whole && ls.all (fun l => decide (l.live t ≠ .unknown)))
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
  rw [any_live_resolved, all_live_resolved, Bool.and_assoc]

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
  exact this.1

/-- A closed link is never a witness of `out:`. -/
theorem out_closed_never_counts (v : Vocabulary) (a : Asset) (l : Link) (rel : Name)
    (hs : l.src = a.id) (hrel : l.rel = rel) (hc : l.state.getD "" ∈ closedWords) :
    outAtom v { assets := [], links := [l] } a rel none = .no := by
  have hl : l.live (linkTable v (v.relationDecl rel)) = .no := by
    unfold Link.live
    exact live_closed_never_counts _ _ _ hc
  have ha : aims none l.target = true := by cases l.target <;> rfl
  simp [outAtom, hs, hrel, ha, hl, search]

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
  exact this.1

/-! ## `has:` -/

/-- The keys a field of the record's kind chain declares. -/
def typedOf (v : Vocabulary) (a : Asset) : List String :=
  match a.kind with
  | none => []
  | some w => v.typedKeys w

/-- `has:K`: whether the record holds a value for the key, read as a
`required` place reads it; unknown when the raw JSON did not parse. -/
def hasAtom (v : Vocabulary) (a : Asset) (key : String) : Tri :=
  match a.values with
  | none => .unknown
  | some _ => search true (a.present (typedOf v a) key)

/-- `has:K` holds exactly when a `required` `K` is present: the place
`ancestor_speaks` finds for it fits. -/
theorem has_iff_present (v : Vocabulary) (a : Asset) (w : Name) (hw : a.kind = some w)
    (key : String) :
    hasAtom v a key = .yes ↔ placed .yes (search true (a.present (v.typedKeys w) key)) = .fits := by
  unfold hasAtom typedOf
  rw [hw]
  cases hv : a.values with
  | none =>
    simp only [Asset.present, Asset.held, Asset.reading, hv]
    simp [Held.present, placed, search]
  | some _ =>
    cases a.present (v.typedKeys w) key <;> simp [placed, search]

/-- With the raw JSON read, `!has:K` holds exactly when a `required` `K`
is a misfit. -/
theorem has_no_iff_required_misfit (v : Vocabulary) (a : Asset) (w : Name) (hw : a.kind = some w)
    (vs : List Reading) (hv : a.values = some vs) (key : String) :
    (hasAtom v a key).not = .yes ↔
      placed .yes (search true (a.present (v.typedKeys w) key)) = .misfit := by
  unfold hasAtom typedOf
  rw [hw, hv]
  cases a.present (v.typedKeys w) key <;> simp [placed, search, Tri.not]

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
