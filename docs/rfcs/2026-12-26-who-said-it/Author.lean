/-!
# Who said it: the draft laws (law W)
(docs/rfcs/2026-12-26-who-said-it.md)

A draft. It checks alone, with Lean's core and nothing else, so that the
statements can be seen to be true before any kernel is written. When the
kernel lands this joins `proofs/Calculus/Author.lean` over
`crates/writfold-core/src/author.rs`.

Three decisions:

1. `author`: whose word a record is, from who vouches for it and from
   nothing else. No text is an input: what `--by` says is in no definition
   here.
2. `takes`, `defaultTakes`: whether a policy takes an author's word, for a
   word that meets an obligation and for one that sets it aside.
3. `counted`, `skipCounts`: the standing that counts, in front of
   `policy::met` and `plan::skipped`, which are restated here as they are in
   the Rust so that the file checks alone.

The facts are inputs: that a harness made the call, that an operator
answered a box showing this text, that a session's marker was in the
environment. That a host tells the truth about them is not proved here; the
model `HarnessAsk` holds the one that matters (an answer belongs to its
call).
-/
namespace Calculus.Author

/-! ## 1. The author -/

/-- Who vouches for the act of filing one record. -/
inductive Witness where
  | harness | answer | marker | none
  deriving DecidableEq

/-- Whose word the record is. -/
inductive Author where
  | model | operator | unwitnessed
  deriving DecidableEq

/-- The author a record gets, from who vouches and nothing else. -/
def author : Witness → Author
  | .harness => .model
  | .answer => .operator
  | .marker => .model
  | .none => .unwitnessed

/-- Law W: no witness is never the operator. Only an answer is. -/
theorem no_witness_never_operator (w : Witness) : author w = .operator ↔ w = .answer := by
  cases w <;> decide

/-- A session's marker, and a harness's own call, are a model's. -/
theorem marker_is_a_model (w : Witness) : author w = .model ↔ (w = .marker ∨ w = .harness) := by
  cases w <;> decide

/-- With nobody vouching the record is unwitnessed: not the operator's and
not a model's. -/
theorem none_is_unwitnessed (w : Witness) : author w = .unwitnessed ↔ w = .none := by
  cases w <;> decide

/-! ## 2. Whose word a policy takes -/

/-- What a word does to an obligation. -/
inductive Class where
  | meets | setsAside
  deriving DecidableEq

/-- The authors a policy takes. -/
structure Takes where
  model : Bool
  operator : Bool
  unwitnessed : Bool
  deriving DecidableEq

/-- With no key written. -/
def defaultTakes : Class → Takes
  | .meets => ⟨true, true, true⟩
  | .setsAside => ⟨false, true, true⟩

/-- Whether the policy takes this author's word. -/
def takes (a : Author) (t : Takes) : Bool :=
  match a with
  | .model => t.model
  | .operator => t.operator
  | .unwitnessed => t.unwitnessed

/-- `takes` reads the policy and nothing else. -/
theorem takes_reads_policy (t : Takes) :
    takes .model t = t.model ∧ takes .operator t = t.operator ∧ takes .unwitnessed t = t.unwitnessed := by
  exact ⟨rfl, rfl, rfl⟩

/-- By default a model's word sets nothing aside. -/
theorem default_model_sets_nothing_aside : takes .model (defaultTakes .setsAside) = false := by
  decide

/-- By default a model's statement on an attested gate counts. -/
theorem default_model_statement_counts : takes .model (defaultTakes .meets) = true := by
  decide

/-- By default a person's word counts as it does today, witnessed or not. -/
theorem default_keeps_today_for_a_person (c : Class) :
    takes .operator (defaultTakes c) = true ∧ takes .unwitnessed (defaultTakes c) = true := by
  cases c <;> decide

/-! ## 3. The standing that counts -/

/-- A gate's obligation on one subject, as `gate::State`. -/
inductive State where
  | opened | satisfied | stale | failed | unknown
  deriving DecidableEq

/-- How the obligation stands, as `gate::Standing`. -/
inductive Standing where
  | checked (s : State)
  | attested
  | waived
  deriving DecidableEq

/-- A gate's `accept`, as `policy::Accept`. -/
structure Accept where
  satisfied : Bool
  attested : Bool
  waived : Bool

/-- `policy::met`, as it is. -/
def met (s : Standing) (acc : Accept) : Bool :=
  match s with
  | .checked st => decide (st = .satisfied) && acc.satisfied
  | .attested => acc.attested
  | .waived => acc.waived

/-- The standing that counts: a statement or a waiver whose author the
policy does not take falls back to the standing that stood before it. -/
def counted (said before : Standing) (a : Author) (t : Takes) : Standing :=
  match said with
  | .checked st => .checked st
  | .attested => if takes a t then .attested else before
  | .waived => if takes a t then .waived else before

/-- A word that is not taken counts for nothing: what stood before stands. -/
theorem untaken_falls_back (s b : Standing) (a : Author) (t : Takes)
    (h : takes a t = false) (hs : s = .attested ∨ s = .waived) : counted s b a t = b := by
  cases hs with
  | inl e => subst e; simp [counted, h]
  | inr e => subst e; simp [counted, h]

/-- A word that is taken stands as it was said. -/
theorem taken_stands (s b : Standing) (a : Author) (t : Takes)
    (h : takes a t = true) : counted s b a t = s := by
  cases s <;> simp [counted, h]

/-- An author never changes what a check said. -/
theorem check_unmoved (st : State) (b : Standing) (a : Author) (t : Takes) :
    counted (.checked st) b a t = .checked st := by
  rfl

/-- Knowing the author adds no pass: what is met after it was met by the
word as said, or by what stood before it. -/
theorem author_adds_no_pass (s b : Standing) (a : Author) (t : Takes) (acc : Accept)
    (h : met (counted s b a t) acc = true) : met s acc = true ∨ met b acc = true := by
  cases s with
  | checked st => exact Or.inl (by simpa [counted] using h)
  | attested =>
    cases ht : takes a t with
    | true => exact Or.inl (by simpa [counted, ht] using h)
    | false => exact Or.inr (by simpa [counted, ht] using h)
  | waived =>
    cases ht : takes a t with
    | true => exact Or.inl (by simpa [counted, ht] using h)
    | false => exact Or.inr (by simpa [counted, ht] using h)

/-- The run of the RFC, as a law: under the default, a waiver that a model
filed (through a harness or inside a marked session) leaves the gate as it
stood, whatever `accept` says. -/
theorem model_waiver_is_owed (w : Witness) (b : Standing) (hw : w = .harness ∨ w = .marker) :
    counted .waived b (author w) (defaultTakes .setsAside) = b := by
  cases hw with
  | inl e => subst e; rfl
  | inr e => subst e; rfl

/-- And the operator's waiver, and an unwitnessed one, stand. -/
theorem person_waiver_stands (w : Witness) (b : Standing) (hw : w = .answer ∨ w = .none) :
    counted .waived b (author w) (defaultTakes .setsAside) = .waived := by
  cases hw with
  | inl e => subst e; rfl
  | inr e => subst e; rfl

/-- `plan::skipped`, as it is: a recorded skip of a step that is not locked. -/
def skipped (recorded locked : Bool) : Bool :=
  recorded && !locked

/-- Whether a recorded skip closes its step: only when its author is taken. -/
def skipCounts (recorded locked : Bool) (a : Author) (t : Takes) : Bool :=
  skipped (recorded && takes a t) locked

/-- A skip whose author is not taken closes nothing. -/
theorem untaken_skip_closes_nothing (recorded locked : Bool) (a : Author) (t : Takes)
    (h : takes a t = false) : skipCounts recorded locked a t = false := by
  simp [skipCounts, skipped, h]

/-- The author closes no step that the skip alone did not close. -/
theorem author_closes_no_step (recorded locked : Bool) (a : Author) (t : Takes)
    (h : skipCounts recorded locked a t = true) : skipped recorded locked = true := by
  cases recorded <;> cases locked <;> simp_all [skipCounts, skipped]

/-! ## Instances: ground cases, so that a changed definition fails here too -/

def strict : Accept := ⟨true, false, false⟩
def lax : Accept := ⟨true, true, true⟩
def failedCheck : Standing := .checked .failed

example : author .none ≠ .operator := by decide
example : author .harness = .model := by decide
example : author .answer = .operator := by decide
example : met (counted .waived failedCheck (author .answer) ⟨false, true, false⟩) lax = true := by decide
example : met (counted .waived failedCheck (author .none) ⟨false, true, false⟩) lax = false := by decide
example : met (counted .waived failedCheck (author .harness) (defaultTakes .setsAside)) lax = false := by decide
example : met (counted .waived failedCheck (author .marker) (defaultTakes .setsAside)) lax = false := by decide
example : met (counted .waived failedCheck (author .answer) (defaultTakes .setsAside)) lax = true := by decide
example : met (counted .waived failedCheck (author .none) (defaultTakes .setsAside)) lax = true := by decide
example : met (counted .waived failedCheck (author .answer) (defaultTakes .setsAside)) strict = false := by decide
example : met (counted .attested (.checked .opened) (author .harness) (defaultTakes .meets)) lax = true := by decide
example : met (counted .attested (.checked .opened) (author .harness) ⟨false, true, false⟩) lax = false := by decide
example : counted (.checked .satisfied) .waived (author .harness) ⟨false, false, false⟩ = .checked .satisfied := by decide
example : skipCounts true false (author .marker) (defaultTakes .setsAside) = false := by decide
example : skipCounts true false (author .answer) (defaultTakes .setsAside) = true := by decide
example : skipCounts true true (author .answer) (defaultTakes .setsAside) = false := by decide

end Calculus.Author
