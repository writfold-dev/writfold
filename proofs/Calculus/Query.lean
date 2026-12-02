import Calculus.Word
import Calculus.Account
import Calculus.Life
import Calculus.Kinds
/-!
# A query in the vocabulary's words (law U, law V, law T; docs/rfcs/2026-12-02-kb-queries-in-ontology-terms.md, #309)

A question put to the KB in the words of its ontology ("which databases",
"what depends on this", "what may I do with this record next") is honest
in the way a place is. A row that is shown is a witness: every clause of it
holds. "None" needs the whole: a partial index, an unread relationship file
or a record with an undecided clause says unknown, never none. A path that
is printed is a list of hops, each an edge that was read. A next step is an
edge of the record's lifecycle that a table writes.

`holds` compares one value with one literal, with no coercion; `matched` is
a conjunction of clauses; `Scan.any` is a search over the rows; `Chain` is a
path; `Life.next` is the edges out of a state.
-/
namespace Calculus

/-! ## Negation -/

/-- A clause negated: a yes is a no, a no is a yes, and a doubt stays one. -/
def Tri.not : Tri → Tri
  | .yes => .no
  | .no => .yes
  | .unknown => .unknown

/-- Negation never settles a doubt, and never raises one. -/
theorem not_keeps_unknown (t : Tri) : t.not = .unknown ↔ t = .unknown := by
  cases t <;> simp [Tri.not]

/-- A negated search is an absence: it says yes only over a whole universe
(`!out:owned-by` is yes only when no link was found and every file was read). -/
theorem lacks_needs_whole (w f : Bool) (h : (search w f).not = .yes) : w = true := by
  cases w <;> cases f <;> simp [search, Tri.not] at h ⊢

/-! ## A value against a literal -/

/-- The comparisons of a query, on integers. -/
inductive Op where
  | eq
  | le
  | ge
  | lt
  | gt
  deriving DecidableEq, Repr

/-- The comparison, a value on the left and the literal on the right. -/
def Op.on : Op → Int → Int → Bool
  | .eq, i, j => decide (i = j)
  | .le, i, j => decide (i ≤ j)
  | .ge, i, j => decide (j ≤ i)
  | .lt, i, j => decide (i < j)
  | .gt, i, j => decide (j < i)

/-- What a query compares a value with: an integer, or a text the caller
compares (`same`). -/
inductive Lit where
  | int (i : Int)
  | text
  deriving DecidableEq, Repr

/-- Does a value hold against a literal. An unread value is never told.
Nothing converts: a text is no integer, an integer is no text, and a text
only equals. `same`: for a text literal, whether the value's text is it. -/
def holds (seen : Seen) (op : Op) (lit : Lit) (same : Bool) : Tri :=
  match seen, lit with
  | .unread, _ => .unknown
  | .int i, .int j => if op.on i j then .yes else .no
  | .text, .text =>
    match op with
    | .eq => if same then .yes else .no
    | _ => .no
  | _, _ => .no

/-- A text against an integer literal, and an integer against a text
literal, are no, whatever the comparison: `"250"` does not match `<=250`. -/
theorem holds_no_coercion (op : Op) (i j : Int) (s : Bool) :
    holds .text op (.int j) s = .no ∧ holds (.int i) op .text s = .no := by
  simp [holds]

/-- A value that could not be read is unknown against any literal. -/
theorem holds_unread_unknown (op : Op) (lit : Lit) (s : Bool) :
    holds .unread op lit s = .unknown := by
  cases lit <;> rfl

/-! ## A conjunction, and a scan -/

/-- A record matches when every clause of it holds: a miss decides, then a
doubt. -/
def matched (clauses : List Tri) : Tri := Tri.all clauses

/-- A row that matches is a witness: every clause of it is yes. -/
theorem shown_is_witness (cs : List Tri) (h : matched cs = .yes) : ∀ c ∈ cs, c = .yes :=
  (Tri.all_eq_yes cs).mp h

/-- A scan of rows: how many matched, how many could not be told, and
whether the universe it ran over was whole. -/
structure Scan where
  rows : Nat
  undecided : Nat
  whole : Bool

/-- Did the scan find a row. A row is a witness; "none" needs a whole
universe and nothing undecided. -/
def Scan.any (s : Scan) : Tri := search (s.whole && s.undecided == 0) (s.rows != 0)

/-- Law U: "none" needs the whole, and nothing in it undecided. -/
theorem none_needs_whole (s : Scan) (h : s.any = .no) : s.whole = true ∧ s.undecided = 0 := by
  have := absence_needs_whole _ _ h
  simpa using this

/-- The records a listing shows: those whose clauses all hold. -/
def shown (rs : List (List Tri)) : List (List Tri) :=
  rs.filter fun cs => decide (matched cs = .yes)

/-- How many records could not be told. -/
def undecidedIn (rs : List (List Tri)) : Nat :=
  rs.countP fun cs => decide (matched cs = .unknown)

/-- The scan a listing makes of records, over a universe that was `whole` or not. -/
def Scan.ofRows (rs : List (List Tri)) (whole : Bool) : Scan :=
  ⟨(shown rs).length, undecidedIn rs, whole⟩

/-- With nothing undecided, a record is shown exactly when it matches, and
one that is not shown does not: it is no, never silently dropped on a doubt. -/
theorem listing_complete (rs : List (List Tri)) (w : Bool)
    (h : (Scan.ofRows rs w).undecided = 0) :
    ∀ cs ∈ rs, (cs ∈ shown rs ↔ matched cs = .yes) ∧ (cs ∉ shown rs → matched cs = .no) := by
  intro cs hcs
  have hn : matched cs ≠ .unknown := by
    simp only [Scan.ofRows, undecidedIn, List.countP_eq_zero, decide_eq_true_eq] at h
    exact h cs hcs
  have hs : cs ∈ shown rs ↔ matched cs = .yes := by simp [shown, hcs]
  refine ⟨hs, fun hno => ?_⟩
  have hy : matched cs ≠ .yes := fun e => hno (hs.mpr e)
  generalize matched cs = t at hn hy
  cases t <;> simp_all

/-- "None" from a whole scan with nothing undecided: no record matches, and
every one is a no. -/
theorem none_means_no_row_matches (rs : List (List Tri))
    (h : (Scan.ofRows rs true).any = .no) : ∀ cs ∈ rs, matched cs = .no := by
  intro cs hcs
  have hw := none_needs_whole _ h
  have hl := listing_complete rs true hw.2 cs hcs
  refine hl.2 ?_
  intro hm
  have h0 : (Scan.ofRows rs true).rows = 0 := by
    revert h; simp only [Scan.any, search]
    split <;> simp_all
  simp only [Scan.ofRows, List.length_eq_zero_iff] at h0
  rw [h0] at hm
  simp at hm

/-! ## An expectation -/

/-- What a guardrail expects of a query: that it finds nothing, or something. -/
inductive Expect where
  | none
  | some
  deriving DecidableEq, Repr

/-- Whether a scan meets an expectation. "None" is the negated search, so it
holds only over a whole scan with nothing undecided; "some" is the search,
so a witness holds it in any universe. -/
def expect (e : Expect) (s : Scan) : Tri :=
  match e with
  | .none => s.any.not
  | .some => s.any

/-- "None" held means the scan was whole, nothing in it was undecided, and no
row matched. -/
theorem expect_none_needs_whole (s : Scan) (h : expect .none s = .yes) :
    s.whole = true ∧ s.undecided = 0 ∧ s.rows = 0 := by
  simp only [expect, Scan.any, search] at h
  cases hw : s.whole <;> cases hr : s.rows <;> cases hu : s.undecided <;>
    simp_all [Tri.not]

/-- A row that matched refutes "none", whatever is unread elsewhere. -/
theorem expect_none_refuted_by_witness (s : Scan) (h : s.rows ≠ 0) :
    expect .none s = .no := by
  simp [expect, Scan.any, search, h, Tri.not]

/-- "Some" holds exactly when a row matched, in any universe. -/
theorem expect_some_is_witness (s : Scan) : expect .some s = .yes ↔ s.rows ≠ 0 := by
  simp only [expect, Scan.any, search_yes_iff]
  simp

/-- A doubt about an expectation is never a pass: unknown does not admit. -/
theorem expect_unknown_never_passes (e : Expect) (s : Scan) (h : expect e s = .unknown) :
    (expect e s).admits = false := by
  rw [h]; rfl

/-! ## A path -/

/-- A path as a list of hops: from `a`, each node of the list is reached
over an edge from the one before, and the last is `c`. -/
inductive Chain {α : Type} (E : α → α → Prop) : α → List α → α → Prop where
  | nil (a : α) : Chain E a [] a
  | cons {a b c : α} {ps : List α} : E a b → Chain E b ps c → Chain E a (b :: ps) c

/-- The checker of a path over listed edges. -/
def chain (es : List (Nat × Nat)) : Nat → List Nat → Nat → Bool
  | a, [], b => a == b
  | a, p :: ps, b => decide ((a, p) ∈ es) && chain es p ps b

/-- The checker accepts exactly the paths. -/
theorem chain_spec (es : List (Nat × Nat)) (a : Nat) (ps : List Nat) (b : Nat) :
    chain es a ps b = true ↔ Chain (fun x y => (x, y) ∈ es) a ps b := by
  induction ps generalizing a with
  | nil =>
    simp only [chain, beq_iff_eq]
    constructor
    · rintro rfl; exact .nil _
    · intro h; cases h; rfl
  | cons p ps ih =>
    simp only [chain, Bool.and_eq_true, decide_eq_true_eq, ih]
    constructor
    · rintro ⟨h1, h2⟩; exact .cons h1 h2
    · intro h; cases h with
      | cons h1 h2 => exact ⟨h1, h2⟩

/-- "No path": a search over the walk, found or not, `complete` or not. -/
def unreachable (complete found : Bool) : Tri := search complete found

/-- Law U said of a walk: "no path" needs the walk to have been complete
within its limits. -/
theorem unreachable_needs_complete (complete found : Bool)
    (h : unreachable complete found = .no) : complete = true :=
  absence_needs_whole _ _ h

/-- A path that passes the checker is a witness, in a walk of any extent. -/
theorem path_witness (c : Bool) (es : List (Nat × Nat)) (a : Nat) (ps : List Nat) (b : Nat)
    (h : chain es a ps b = true) : unreachable c (chain es a ps b) = .yes := by
  rw [h]; simp [unreachable, search]

/-! ## The next steps of a record -/

namespace Life

variable {S : Type}

/-- The states a record may move to from `s`, each with its `Way`: the
edges of the table that Writfold writes. -/
def next (l : Life S) (states : List S) (s : S) : List (S × Way) :=
  (states.filter fun t => decide (l.way s t ≠ .none)).map fun t => (t, l.way s t)

/-- Law T: an edge is listed exactly when the table writes it, with its way. -/
theorem next_complete (l : Life S) (states : List S) (s t : S) (w : Way) (ht : t ∈ states) :
    (t, w) ∈ l.next states s ↔ l.way s t = w ∧ w ≠ .none := by
  simp only [next, List.mem_map, List.mem_filter, decide_eq_true_eq, Prod.mk.injEq]
  constructor
  · rintro ⟨t', ⟨_, hne⟩, rfl, rfl⟩; exact ⟨rfl, hne⟩
  · rintro ⟨rfl, hne⟩; exact ⟨t, ⟨ht, hne⟩, rfl, rfl⟩

/-- Nothing leaves a final state: no step is listed. -/
theorem next_final_empty (l : Life S) (states : List S) (s : S) (h : l.final s = true) :
    l.next states s = [] := by
  simp only [next, List.map_eq_nil_iff, List.filter_eq_nil_iff, decide_eq_true_eq]
  intro t _ hne
  exact hne (l.final_absorbs s t h)

end Life

end Calculus
