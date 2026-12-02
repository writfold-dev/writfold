import Calculus.Vocabulary
import Calculus.Referent
/-!
# Law V over a count (docs/rfcs/2026-12-01-vocabulary-expressiveness.md, #293)

How many ends a subject's links of one relation reach is two searches over
the resolved targets: is there one, and are there two that differ. `w` means
every relationship file was parsed and every matching end resolved. An
excess is a witness, so it holds in any universe; a missing end and a single
end each need the whole one. The place a count judges is
`placed .yes (counted ask w es)`, so law V's roll-ups are untouched.
-/
namespace Calculus

variable {ρ : Type} [DecidableEq ρ]

/-- Whether two of the ends are different. A repeated end counts once. -/
def differ : List ρ → Bool
  | [] => false
  | a :: r => r.any (fun b => decide (b ≠ a))

/-- At least one end: a search for a witness. -/
def atLeastOne (w : Bool) (es : List ρ) : Tri := search w (!es.isEmpty)

/-- No two different ends: the negation of a search for two that differ. -/
def atMostOne (w : Bool) (es : List ρ) : Tri :=
  match search w (differ es) with
  | .yes => .no
  | .no => .yes
  | .unknown => .unknown

/-- What a counted relation is asked of the ends a subject has. -/
inductive Ask where
  | some
  | atMostOne
  | one
  deriving DecidableEq, Repr

/-- The answer to a count; `one` is both `atLeastOne` and `atMostOne`. -/
def counted : Ask → Bool → List ρ → Tri
  | .some, w, es => atLeastOne w es
  | .atMostOne, w, es => atMostOne w es
  | .one, w, es => (atLeastOne w es).and (atMostOne w es)

/-- Two ends differ exactly when two members of the list are unequal. -/
theorem differ_iff (es : List ρ) :
    differ es = true ↔ ∃ a ∈ es, ∃ b ∈ es, a ≠ b := by
  cases es with
  | nil => simp [differ]
  | cons a r =>
    simp only [differ, List.any_eq_true, decide_eq_true_eq]
    constructor
    · rintro ⟨b, hb, hne⟩
      exact ⟨b, List.mem_cons_of_mem _ hb, a, List.mem_cons_self, hne⟩
    · rintro ⟨x, hx, y, hy, hxy⟩
      by_cases hxa : x = a
      · subst hxa
        rcases List.mem_cons.mp hy with h | h
        · exact absurd h.symm hxy
        · exact ⟨y, h, fun h' => hxy h'.symm⟩
      · rcases List.mem_cons.mp hx with h | h
        · exact absurd h hxa
        · exact ⟨x, h, hxa⟩

/-- Two distinct ends are a witness of an excess, whole universe or not:
a count that forbids two answers no, whatever `w` says. -/
theorem excess_is_witness (ask : Ask) (hask : ask ≠ .some) (w : Bool) {es : List ρ} {a b : ρ}
    (ha : a ∈ es) (hb : b ∈ es) (hab : a ≠ b) : counted ask w es = .no := by
  have h : differ es = true := (differ_iff es).mpr ⟨a, ha, b, hb, hab⟩
  cases ask
  · exact absurd rfl hask
  · simp [counted, atMostOne, search, h]
  · simp [counted, atMostOne, search, h]
    cases atLeastOne w es <;> rfl

/-- Saying a subject has no end needs every relationship file read. -/
theorem missing_needs_whole (w : Bool) (es : List ρ) (h : counted .some w es = .no) :
    w = true := absence_needs_whole w _ h

/-- Saying a subject has at most one end, or exactly one, needs every
relationship file read. -/
theorem single_needs_whole (ask : Ask) (hask : ask ≠ .some) (w : Bool) (es : List ρ)
    (h : counted ask w es = .yes) : w = true := by
  revert h
  cases ask
  · exact absurd rfl hask
  · cases w <;> cases hd : differ es <;> simp [counted, atMostOne, search, hd]
  · cases w <;> cases hd : differ es <;> cases he : es.isEmpty <;>
      simp [counted, atLeastOne, atMostOne, search, hd, he, Tri.and]

/-- A relation written twice to the same end is one end: with every file
read, at most one holds, however often the end repeats. -/
theorem repeat_counts_once (w : Bool) {es : List ρ} {a : ρ} (h : ∀ x ∈ es, x = a) :
    counted .atMostOne w es = (if w then .yes else .unknown) := by
  have hd : differ es = false := by
    cases hd : differ es
    · rfl
    · obtain ⟨x, hx, y, hy, hxy⟩ := (differ_iff es).mp hd
      exact absurd ((h x hx).trans (h y hy).symm) hxy
  cases w <;> simp [counted, atMostOne, search, hd]

/-- Whether two lists hold the same ends decides `differ`. -/
theorem differ_perm {es es' : List ρ} (h : es.Perm es') : differ es = differ es' := by
  have hm : ∀ x, x ∈ es ↔ x ∈ es' := fun x => h.mem_iff
  rw [Bool.eq_iff_iff, differ_iff, differ_iff]
  constructor
  · rintro ⟨a, ha, b, hb, hab⟩; exact ⟨a, (hm a).mp ha, b, (hm b).mp hb, hab⟩
  · rintro ⟨a, ha, b, hb, hab⟩; exact ⟨a, (hm a).mpr ha, b, (hm b).mpr hb, hab⟩

omit [DecidableEq ρ] in
/-- Whether there is any end is unchanged by order. -/
theorem isEmpty_perm {es es' : List ρ} (h : es.Perm es') : es.isEmpty = es'.isEmpty := by
  rw [Bool.eq_iff_iff, List.isEmpty_iff, List.isEmpty_iff]
  constructor
  · intro h0; subst h0; exact h.nil_eq.symm
  · intro h0; subst h0; exact h.eq_nil

/-- The order the ends were found in changes no answer. -/
theorem counted_order_free (ask : Ask) (w : Bool) {es es' : List ρ} (h : es.Perm es') :
    counted ask w es = counted ask w es' := by
  have hd := differ_perm h
  have he := isEmpty_perm h
  cases ask <;> simp [counted, atLeastOne, atMostOne, hd, he]

/-- A count holds exactly when one end is named and no other: law R's
`resolve`, over candidates of one level, finds one referent. -/
theorem one_is_resolve (es : List ρ) :
    counted .one true es = .yes ↔
      ∃ r, resolve (es.map (fun e => (⟨0, some e⟩ : Candidate ρ))) = .one r := by
  constructor
  · intro h
    cases es with
    | nil => simp [counted, atLeastOne, atMostOne, search, differ, Tri.and] at h
    | cons a r =>
      have hd : differ (a :: r) = false := by
        cases hd : differ (a :: r) <;> simp_all [counted, atLeastOne, atMostOne, search, Tri.and]
      have hall : ∀ x ∈ a :: r, x = a := by
        intro x hx
        by_cases hxa : x = a
        · exact hxa
        · have := (differ_iff (a :: r)).mpr ⟨x, hx, a, List.mem_cons_self, hxa⟩
          simp_all
      refine ⟨a, ?_⟩
      have hr : ∀ x ∈ r, x = a := fun x hx => hall x (List.mem_cons_of_mem _ hx)
      simp [resolve, Candidate.top, List.all_eq_true]
      exact hr
  · rintro ⟨r, h⟩
    have hmem := resolve_one_mem h
    obtain ⟨c, hc, _, hcr⟩ := hmem
    obtain ⟨e, he, rfl⟩ := List.mem_map.mp hc
    have hall : ∀ x ∈ es, x = r := by
      intro x hx
      have hag := resolve_one_agree h (List.mem_map_of_mem (f := fun e => (⟨0, some e⟩ : Candidate ρ)) hx)
        (by simp [Candidate.top])
      simpa using hag
    have hne : (!es.isEmpty) = true := by
      cases es with
      | nil => simp at he
      | cons _ _ => rfl
    have hd : differ es = false := by
      cases hd : differ es
      · rfl
      · obtain ⟨x, hx, y, hy, hxy⟩ := (differ_iff es).mp hd
        exact absurd ((hall x hx).trans (hall y hy).symm) hxy
    simp [counted, atLeastOne, atMostOne, search, hd, hne, Tri.and]

/-- A count is judged, never free: the place `placed .yes (counted ask w es)`
reads as the count itself, so a counted relation adds a place to a record
and changes neither `Fit.all` nor `conforms`. -/
theorem counted_place (ask : Ask) (w : Bool) (es : List ρ) :
    (placed .yes (counted ask w es)).tri = counted ask w es ∧
      placed .yes (counted ask w es) ≠ .free := by
  cases h : counted ask w es <;> simp [placed, Fit.tri]

end Calculus
