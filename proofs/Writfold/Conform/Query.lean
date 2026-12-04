import Writfold.Conform.Words
import Writfold.Query
import Writfold.Walk
import Writfold.Life
import Calculus.Query
import Writfold.Conform.Search
import Writfold.Conform.WordsLife
import Writfold.Conform.WordsVocab

/-!
# A query in the vocabulary's words: the kernels linked (#310)

`holds_implements`: `query::holds` is `Calculus.holds`, so a text is no
integer and an unread value is unknown of it. `negate_implements`:
`query::negate` is `Calculus.Tri.not`. `matched_implements`: `query::matched`
is `Calculus.matched` (`Tri.all`), so a row that matches is a witness.
`any_implements`: `query::any` is `Calculus.Scan.any`, so "none" needs the
whole. `chain_implements`: `walk::chain` is `Calculus.chain`, the checker of a
path. `life_takes_implements`: `life::takes` is membership in `Calculus.Life.next`.
Each is derived from the kernel's spec theorem.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- A comparison as a word of the calculus. -/
def opOf : query.Op → Calculus.Op
  | .Eq => .eq
  | .Le => .le
  | .Ge => .ge
  | .Lt => .lt
  | .Gt => .gt

/-- An expectation as a word of the calculus. -/
def expectOf : query.Expect → Calculus.Expect
  | .None => .none
  | .Some => .some

theorem expectOf_onto (e : Calculus.Expect) : ∃ x, expectOf x = e := by
  cases e
  · exact ⟨.None, rfl⟩
  · exact ⟨.Some, rfl⟩

theorem opOf_onto (o : Calculus.Op) : ∃ x, opOf x = o := by
  cases o
  · exact ⟨.Eq, rfl⟩
  · exact ⟨.Le, rfl⟩
  · exact ⟨.Ge, rfl⟩
  · exact ⟨.Lt, rfl⟩
  · exact ⟨.Gt, rfl⟩

/-- A literal as the calculus's: an integer within 64 bits, or a text. -/
def litOf : query.Lit → Calculus.Lit
  | .Int i => .int i.val
  | .Text => .text

theorem compareOf_on (op : query.Op) (v b : Int) :
    Core.Query.compareOf op v b = (opOf op).on v b := by
  cases op <;> rfl

theorem holds_implements (s : vocab.Seen) (op : query.Op) (lit : query.Lit) (same : Bool) :
    query.holds s op lit same ⦃ r =>
      factTri r = Calculus.holds (seenOf s) (opOf op) (litOf lit) same ⦄ := by
  apply WP.spec_mono (Core.Query.holds_spec s op lit same)
  intro r hr; subst hr
  cases s <;> cases lit <;> try (cases op <;> cases same <;>
    simp [Core.Query.holdsOf, seenOf, litOf, opOf, Calculus.holds, factTri] <;> done)
  next v b =>
    simp only [Core.Query.holdsOf, seenOf, litOf, Calculus.holds, compareOf_on]
    cases (opOf op).on v.val b.val <;> simp [factTri]

theorem negate_implements (c : guard.Fact) :
    query.negate c ⦃ r => factTri r = Calculus.Tri.not (factTri c) ⦄ := by
  apply WP.spec_mono (Core.Query.negate_spec c)
  intro r hr; subst hr
  cases c <;> rfl

theorem matched_all (d : Bool) (xs : List guard.Fact) :
    factTri (Core.Query.matchedOf d xs) =
      Calculus.Tri.and (if d then .unknown else .yes) (Calculus.Tri.all (xs.map factTri)) := by
  induction xs generalizing d with
  | nil => cases d <;> simp [Core.Query.matchedOf, Calculus.Tri.all, factTri] <;> rfl
  | cons c cs ih =>
    have h0 := ih false
    have h1 := ih true
    have hall : ∀ (x : Calculus.Tri) xs,
        Calculus.Tri.all (x :: xs) = Calculus.Tri.and x (Calculus.Tri.all xs) := fun _ _ => rfl
    simp only [List.map_cons, hall, Bool.false_eq_true, ↓reduceIte] at h0 h1 ⊢
    generalize Calculus.Tri.all (cs.map factTri) = T at h0 h1 ⊢
    cases c <;> cases d <;> simp only [Core.Query.matchedOf, Bool.false_eq_true, ↓reduceIte]
    all_goals first | rw [h0] | rw [h1] | skip
    all_goals (cases T <;> rfl)

theorem matched_implements (clauses : Slice guard.Fact) :
    query.matched clauses ⦃ r => factTri r = Calculus.matched (clauses.val.map factTri) ⦄ := by
  apply WP.spec_mono (Core.Query.matched_spec clauses)
  intro r hr; subst hr
  rw [matched_all]
  simp [Calculus.matched, Calculus.Tri.and_yes]

theorem anyOf_tri (rows undecided : Nat) (whole : Bool) :
    factTri (Core.Query.anyOf rows undecided whole) =
      Calculus.Scan.any ⟨rows, undecided, whole⟩ := by
  unfold Core.Query.anyOf Calculus.Scan.any
  rw [searchF_tri]
  have e1 : (undecided == 0) = decide (undecided = 0) := by
    rw [Bool.eq_iff_iff]; simp
  have e2 : (rows != 0) = !decide (rows = 0) := by
    rw [Bool.eq_iff_iff]; simp
  simp [e1, e2]

theorem any_implements (rows undecided : Usize) (whole : Bool) :
    query.any rows undecided whole ⦃ r =>
      factTri r = Calculus.Scan.any ⟨rows.val, undecided.val, whole⟩ ⦄ := by
  apply WP.spec_mono (Core.Query.any_spec rows undecided whole)
  intro r hr; subst hr
  exact anyOf_tri _ _ _

theorem expect_implements (e : query.Expect) (rows undecided : Usize) (whole : Bool) :
    query.expect e rows undecided whole ⦃ r =>
      factTri r = Calculus.expect (expectOf e) ⟨rows.val, undecided.val, whole⟩ ⦄ := by
  apply WP.spec_mono (Core.Query.expect_spec e rows undecided whole)
  intro r hr; subst hr
  have ha := anyOf_tri rows.val undecided.val whole
  cases e <;> simp [Core.Query.expectOf, expectOf, Calculus.expect, ← ha]
  cases Core.Query.anyOf rows.val undecided.val whole <;> rfl

def edgesOf (es : List (Usize × Usize)) : List (Nat × Nat) :=
  es.map fun e => (e.1.val, e.2.val)

theorem mem_edgesOf (es : List (Usize × Usize)) (a b : Usize) :
    (a.val, b.val) ∈ edgesOf es ↔ (a, b) ∈ es := by
  simp only [edgesOf, List.mem_map, Prod.mk.injEq]
  constructor
  · rintro ⟨e, he, h1, h2⟩
    have : e = (a, b) := Prod.ext (UScalar.eq_of_val_eq h1) (UScalar.eq_of_val_eq h2)
    rw [← this]; exact he
  · intro h; exact ⟨(a, b), h, rfl, rfl⟩

theorem chainOf_chain (es : List (Usize × Usize)) :
    ∀ (ps : List Usize) (a b : Usize),
      Core.Walk.chainOf es a ps b = Calculus.chain (edgesOf es) a.val (ps.map (·.val)) b.val := by
  intro ps
  induction ps with
  | nil =>
    intro a b
    simp only [Core.Walk.chainOf, Calculus.chain, List.map_nil]
    by_cases h : a = b
    · subst h; simp
    · have : a.val ≠ b.val := fun e => h (UScalar.eq_of_val_eq e)
      simp [h, this]
  | cons p ps ih =>
    intro a b
    simp only [Core.Walk.chainOf, Calculus.chain, List.map_cons, ih, mem_edgesOf]

theorem chain_implements (es : Slice (Usize × Usize)) (f : Usize) (path : Slice Usize) (t : Usize) :
    walk.chain es f path t ⦃ b =>
      b = Calculus.chain (edgesOf es.val) f.val (path.val.map (·.val)) t.val ⦄ := by
  apply WP.spec_mono (Core.Walk.chain_spec es f path t)
  intro r hr; subst hr
  exact chainOf_chain es.val path.val f t

theorem life_takes_implements {S : Type} (w : life.Way) (l : Calculus.Life S) (states : List S)
    (s t : S) (ht : t ∈ states) (hw : l.way s t = lifeWayOf w) :
    life.takes w ⦃ b => b = true ↔ (t, lifeWayOf w) ∈ Calculus.Life.next l states s ⦄ := by
  apply WP.spec_mono (Core.Life.takes_spec w)
  intro b hb
  rw [hb, Calculus.Life.next_complete l states s t _ ht]
  cases w <;> simp [hw, lifeWayOf]

end Writfold.Core.Conform
