import Extracted.WritfoldCore.Query
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Query.Types
import Extracted.WritfoldCore.Vocab.Types
import Writfold.Account

/-!
# A query as kernels (#310)

`holds_spec`, `negate_spec`, `matched_spec`, `any_spec`: each kernel is its
table. From them: `holds_unread_unknown` (an unread value is never told),
`holds_text_is_no_integer` (nothing converts), `matched_unmet_decides` and
`matched_met_only_all` (a conjunction is met only when every clause is),
`any_unmet_needs_whole` ("none" needs a whole scan with nothing undecided).
`expect_spec`: an expectation is the scan's word, negated for none;
`expect_none_met_needs_whole`: "none" met needs a whole scan, nothing
undecided and no row.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Query

/-- The table of `compare`. -/
def compareOf : query.Op → Int → Int → Bool
  | .Eq, v, b => decide (v = b)
  | .Le, v, b => decide (v ≤ b)
  | .Ge, v, b => decide (b ≤ v)
  | .Lt, v, b => decide (v < b)
  | .Gt, v, b => decide (b < v)

theorem compare_spec (op : query.Op) (v b : Std.I64) :
    query.compare op v b ⦃ r => r = compareOf op v.val b.val ⦄ := by
  unfold query.compare
  cases op <;> simp [compareOf, IScalar.le_equiv, IScalar.lt_equiv, IScalar.eq_equiv]

/-- The table of `holds`. -/
def holdsOf : vocab.Seen → query.Op → query.Lit → Bool → guard.Fact
  | .Unread, _, _, _ => .Unknown
  | .Int v, op, .Int b, _ => if compareOf op v.val b.val then .Met else .Unmet
  | .Text, .Eq, .Text, s => if s then .Met else .Unmet
  | _, _, _, _ => .Unmet

theorem holds_spec (seen : vocab.Seen) (op : query.Op) (lit : query.Lit) (same : Bool) :
    query.holds seen op lit same ⦃ r => r = holdsOf seen op lit same ⦄ := by
  unfold query.holds
  cases seen with
  | Int v =>
    cases lit with
    | Int b =>
      step with compare_spec as ⟨ r, hr ⟩
      subst hr
      cases h : compareOf op v.val b.val <;> simp [holdsOf, h]
    | Text => simp [holdsOf]
  | Text =>
    cases lit with
    | Int b => simp [holdsOf]
    | Text => cases op <;> cases same <;> simp [holdsOf]
  | Bool => cases lit <;> simp [holdsOf]
  | Null => cases lit <;> simp [holdsOf]
  | Other => cases lit <;> simp [holdsOf]
  | Unread => cases lit <;> simp [holdsOf]

/-- An unread value is never told, against any literal. -/
theorem holds_unread_unknown (op : query.Op) (lit : query.Lit) (same : Bool) :
    query.holds .Unread op lit same ⦃ r => r = .Unknown ⦄ := by
  unfold query.holds; simp

/-- A text is no integer and an integer is no text: nothing converts. -/
theorem holds_text_is_no_integer (op : query.Op) (i : Std.I64) (b : Std.I64) (same : Bool) :
    query.holds .Text op (.Int b) same ⦃ r => r = .Unmet ⦄ ∧
      query.holds (.Int i) op .Text same ⦃ r => r = .Unmet ⦄ := by
  constructor <;> (unfold query.holds; simp)

/-- The table of `negate`. -/
def negateOf : guard.Fact → guard.Fact
  | .Met => .Unmet
  | .Unmet => .Met
  | .Unknown => .Unknown

theorem negate_spec (c : guard.Fact) : query.negate c ⦃ r => r = negateOf c ⦄ := by
  unfold query.negate
  cases c <;> simp [negateOf]

/-- The table of `matched`: `doubt` is whether an unknown clause was seen. -/
def matchedOf (doubt : Bool) : List guard.Fact → guard.Fact
  | [] => if doubt then .Unknown else .Met
  | .Unmet :: _ => .Unmet
  | .Unknown :: cs => matchedOf true cs
  | .Met :: cs => matchedOf doubt cs

theorem matched_loop_spec (clauses : Slice guard.Fact) (doubt : Bool) (i : Usize)
    (hi : i.val ≤ clauses.val.length) :
    query.matched_loop clauses doubt i ⦃ r => r = matchedOf doubt (clauses.val.drop i.val) ⦄ := by
  unfold query.matched_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => clauses.val.length - x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ clauses.val.length ∧
      matchedOf x.1 (clauses.val.drop x.2.val) = matchedOf doubt (clauses.val.drop i.val))
  · rintro ⟨d, j⟩ ⟨hj, hinv⟩
    dsimp only at hj hinv ⊢
    unfold query.matched_loop.body
    dsimp only
    split
    · rename_i hlt
      have hlt' : j.val < clauses.val.length := by scalar_tac
      step as ⟨ c, hc ⟩
      have hdrop : clauses.val.drop j.val = c :: clauses.val.drop (j.val + 1) := by
        rw [List.drop_eq_getElem_cons hlt', ← hc]
      cases c with
      | Met =>
        step as ⟨ j', hj' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [← hinv, hdrop, matchedOf]
        simp [hj']
      | Unmet =>
        simp only [WP.spec_ok]
        rw [← hinv, hdrop, matchedOf]
      | Unknown =>
        step as ⟨ j', hj' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [← hinv, hdrop, matchedOf]
        simp [hj']
    · rename_i hge
      have hge' : clauses.val.length ≤ j.val := by scalar_tac
      rw [← hinv, List.drop_eq_nil_of_le hge']
      split <;> simp_all [matchedOf]
  · exact ⟨hi, rfl⟩

theorem matched_spec (clauses : Slice guard.Fact) :
    query.matched clauses ⦃ r => r = matchedOf false clauses.val ⦄ := by
  unfold query.matched
  have := matched_loop_spec clauses false 0#usize (by simp)
  simpa using this

/-- One clause that is unmet decides the conjunction. -/
theorem matched_unmet_decides (clauses : Slice guard.Fact) (h : guard.Fact.Unmet ∈ clauses.val) :
    query.matched clauses ⦃ r => r = .Unmet ⦄ := by
  apply WP.spec_mono (matched_spec clauses)
  intro r hr; subst hr
  have gen : ∀ (d : Bool) (cs : List guard.Fact), guard.Fact.Unmet ∈ cs → matchedOf d cs = .Unmet := by
    intro d cs
    induction cs generalizing d with
    | nil => simp
    | cons c cs ih =>
      intro hm
      cases c with
      | Met => simp only [matchedOf]; exact ih d (by simpa using hm)
      | Unmet => simp [matchedOf]
      | Unknown => simp only [matchedOf]; exact ih true (by simpa using hm)
  exact gen false _ h

/-- A conjunction is met only when every clause is. -/
theorem matched_met_only_all (clauses : Slice guard.Fact) :
    query.matched clauses ⦃ r => r = .Met → ∀ c ∈ clauses.val, c = .Met ⦄ := by
  apply WP.spec_mono (matched_spec clauses)
  intro r hr; subst hr
  have doubt_never_met : ∀ cs : List guard.Fact, matchedOf true cs ≠ .Met := by
    intro cs
    induction cs with
    | nil => simp [matchedOf]
    | cons c cs ih => cases c <;> simp [matchedOf, ih]
  have gen : ∀ (d : Bool) (cs : List guard.Fact), matchedOf d cs = .Met → ∀ c ∈ cs, c = .Met := by
    intro d cs
    induction cs generalizing d with
    | nil => simp
    | cons c cs ih =>
      intro hm c' hc'
      cases c with
      | Met =>
        simp only [matchedOf] at hm
        rcases List.mem_cons.mp hc' with rfl | hc'
        · rfl
        · exact ih d hm c' hc'
      | Unmet => simp [matchedOf] at hm
      | Unknown =>
        simp only [matchedOf] at hm
        exact absurd hm (doubt_never_met cs)
  exact gen false _

/-- The table of `any`. -/
def anyOf (rows undecided : Nat) (whole : Bool) : guard.Fact :=
  Account.searchF (whole && decide (undecided = 0)) (decide (rows ≠ 0))

theorem any_spec (rows undecided : Usize) (whole : Bool) :
    query.any rows undecided whole ⦃ r => r = anyOf rows.val undecided.val whole ⦄ := by
  unfold query.any anyOf
  have hrows : (rows != 0#usize) = decide (rows.val ≠ 0) := by
    by_cases h : rows = 0#usize
    · subst h; simp
    · have h' : rows.val ≠ 0 := fun e => h (UScalar.eq_of_val_eq (by simpa using e))
      simp [h, h']
  have hund : decide (undecided = 0#usize) = decide (undecided.val = 0) := by
    by_cases h : undecided = 0#usize
    · subst h; simp
    · have h' : undecided.val ≠ 0 := fun e => h (UScalar.eq_of_val_eq (by simpa using e))
      simp [h, h']
  cases whole
  · simp only [Bool.false_eq_true, ↓reduceIte]
    step with Core.Account.search_spec as ⟨ r, hr ⟩
    simp [hr, hrows]
  · simp only [↓reduceIte]
    step with Core.Account.search_spec as ⟨ r, hr ⟩
    simp [hr, hrows, hund]

/-- "None" needs a whole scan with nothing undecided: a scan that is not
whole, or that left a record undecided, never says unmet. -/
theorem any_unmet_needs_whole (rows undecided : Usize) (whole : Bool) :
    query.any rows undecided whole ⦃ r => r = .Unmet → whole = true ∧ undecided.val = 0 ⦄ := by
  apply WP.spec_mono (any_spec rows undecided whole)
  intro r hr; subst hr
  cases whole <;> by_cases h : undecided.val = 0 <;> by_cases h' : rows.val = 0 <;>
    simp [anyOf, Account.searchF, h, h']

/-- The table of `expect`. -/
def expectOf (e : query.Expect) (rows undecided : Nat) (whole : Bool) : guard.Fact :=
  match e with
  | .None => negateOf (anyOf rows undecided whole)
  | .Some => anyOf rows undecided whole

theorem expect_spec (e : query.Expect) (rows undecided : Usize) (whole : Bool) :
    query.expect e rows undecided whole ⦃ r => r = expectOf e rows.val undecided.val whole ⦄ := by
  unfold query.expect
  step with any_spec as ⟨ f, hf ⟩
  subst hf
  cases e
  · simp only [expectOf]
    step with negate_spec as ⟨ r, r_post ⟩
    exact r_post
  · simp [expectOf]

/-- "None" met needs a whole scan, nothing undecided and no row. -/
theorem expect_none_met_needs_whole (rows undecided : Usize) (whole : Bool) :
    query.expect .None rows undecided whole ⦃ r =>
      r = .Met → whole = true ∧ undecided.val = 0 ∧ rows.val = 0 ⦄ := by
  apply WP.spec_mono (expect_spec .None rows undecided whole)
  intro r hr; subst hr
  cases whole <;> by_cases h : undecided.val = 0 <;> by_cases h' : rows.val = 0 <;>
    simp [expectOf, anyOf, negateOf, Account.searchF, h, h']

end Writfold.Core.Query
