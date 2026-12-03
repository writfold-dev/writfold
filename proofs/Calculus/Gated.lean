import Calculus.Life
/-!
# Law T over law L's policy, and a gate on a KB record
(docs/rfcs/2026-12-01-vocabulary-expressiveness.md, #294, #295)

An edge of a lifecycle may name requirements. Law L's `pass` composes them
and law T's table takes what it allows: `Life.gated`. `owed` is how many
requirements an edge names against how many facts were judged, so a list
that lost facts is never read as a shorter policy.

A gate run may also name a KB record as its subject. A receipt is about
that record only in the id and the bytes it recorded; the record a gate is
judged for, in the state it has now, is the only one it decides for.
-/
namespace Calculus

namespace Life

variable {S : Type}

/-- Law T over law L's policy: a change along an edge that names
requirements is the table's take on `pass`. -/
def gated (l : Life S) (policy : Option (List Tri)) (s t : S) (past reasoned : Bool) : Passage :=
  l.change s t (pass policy past reasoned)

/-- A gated change is clean exactly when its edge is taken cleanly, no way
past was asked for, and every requirement a policy names holds. -/
theorem gated_clean_iff (l : Life S) (policy : Option (List Tri)) (s t : S)
    (past reasoned : Bool) :
    l.gated policy s t past reasoned = .clean ↔
      (l.way s t = .clean ∨ l.way s t = .either) ∧ past = false ∧
        ∀ reqs, policy = some reqs → ∀ r ∈ reqs, r = .yes := by
  have h := pass_clean_iff policy past reasoned
  unfold gated change
  cases hw : l.way s t <;> cases ha : pass policy past reasoned <;>
    simp_all [Way.take] <;> exact h.2

/-- Asking only withholds: a change that is clean under a policy is clean
under none, so naming requirements never makes a change possible. -/
theorem asking_only_withholds (l : Life S) (reqs : List Tri) (s t : S) (past reasoned : Bool)
    (h : l.gated (some reqs) s t past reasoned = .clean) :
    l.gated none s t past reasoned = .clean := by
  rw [gated_clean_iff] at h ⊢
  exact ⟨h.1, h.2.1, by simp⟩

/-- On an edge taken only cleanly, a requirement that does not hold refuses
the change, whatever way past is asked for and with whatever reason. -/
theorem clean_edge_unmet_refused (l : Life S) {s t : S} (hw : l.way s t = .clean)
    {reqs : List Tri} {r : Tri} (hr : r ∈ reqs) (hne : r ≠ .yes) (past reasoned : Bool) :
    l.gated (some reqs) s t past reasoned = .refused := by
  have h := pass_clean_iff (some reqs) past reasoned
  unfold gated change
  rw [hw]
  cases ha : pass (some reqs) past reasoned
  · exact absurd (((h.mp ha).2 reqs rfl) r hr) hne
  · simp [Way.take]
  · simp [Way.take]

/-- Nothing is written after a final state, gated or not. -/
theorem gated_final_stays (l : Life S) {s : S} (h : l.final s = true) (t : S)
    (policy : Option (List Tri)) (past reasoned : Bool) :
    l.gated policy s t past reasoned = .refused :=
  final_stays l h t _

end Life

/-- The policy an edge names, judged: no names is no policy; as many facts
as names is the facts; any other number is one requirement that could not
be told. -/
def owed (names : Nat) (facts : List Tri) : Option (List Tri) :=
  if names = 0 then none else if facts.length = names then some facts else some [.unknown]

/-- An edge that names nothing asks nothing, and only such an edge. -/
theorem owed_none_iff (names : Nat) (facts : List Tri) : owed names facts = none ↔ names = 0 := by
  unfold owed
  split <;> simp_all <;> split <;> simp

/-- With as many facts as names, the policy is the facts. -/
theorem owed_counted (names : Nat) (facts : List Tri) (h0 : names ≠ 0)
    (h : facts.length = names) : owed names facts = some facts := by
  simp [owed, h0, h]

/-- A list of facts that lost some, or gained some, for an edge that names
requirements is never clean: law L's `pass` over an empty list of
requirements is clean, and a miscounted list must not reach it. -/
theorem miscounted_never_clean (names : Nat) (facts : List Tri) (h0 : names ≠ 0)
    (h : facts.length ≠ names) (reasoned : Bool) :
    pass (owed names facts) false reasoned ≠ .clean := by
  have : owed names facts = some [.unknown] := by simp [owed, h0, h]
  rw [this]
  exact unknown_never_clean (by simp) false reasoned

/-- A change along an edge that names requirements is clean exactly when
its edge is taken cleanly, no way past was asked for, and, when it names
any, as many facts were judged as it names and every one holds. -/
theorem gated_owed_clean_iff {S : Type} (l : Life S) (names : Nat) (facts : List Tri) (s t : S)
    (past reasoned : Bool) :
    l.gated (owed names facts) s t past reasoned = .clean ↔
      (l.way s t = .clean ∨ l.way s t = .either) ∧ past = false ∧
        (names ≠ 0 → facts.length = names ∧ ∀ r ∈ facts, r = .yes) := by
  rw [Life.gated_clean_iff]
  unfold owed
  by_cases h0 : names = 0 <;> by_cases hl : facts.length = names <;> simp [h0, hl]

/-! ## A gate whose subject is a KB record -/

variable {α : Type} [DecidableEq α]

/-- Whether a receipt is about the KB record a gate is judged for: the id
and the digest of the record's bytes it recorded are the present ones, and
the present ones could be read (neither is empty). -/
def sameRecord (recId recDigest id digest : List α) : Bool :=
  !id.isEmpty && !digest.isEmpty && decide (recId = id) && decide (recDigest = digest)

/-- Whether a receipt for a record is bound: filed in this run, about this
record in these bytes, and intact. -/
def recordBound (sameRun : Bool) (recId recDigest id digest : List α) (intact : Bool) : Bool :=
  sameRun && sameRecord recId recDigest id digest && intact

/-- Whether a receipt for a record decides: bound, and about the current
definition and the current content in scope. -/
def recordCurrent (sameRun : Bool) (recId recDigest id digest : List α)
    (intact sameDefinition sameScope : Bool) : Bool :=
  recordBound sameRun recId recDigest id digest intact && sameDefinition && sameScope

/-- A receipt taken for another record is never bound to this one. -/
theorem record_receipt_other_never_bound (sameRun intact : Bool) {recId recDigest id digest : List α}
    (h : recId ≠ id) : recordBound sameRun recId recDigest id digest intact = false := by
  simp [recordBound, sameRecord, h]

/-- A receipt taken for another record is never bound and never current,
whatever its definition and scope say. -/
theorem record_receipt_other_never_current (sameRun intact sameDefinition sameScope : Bool)
    {recId recDigest id digest : List α} (h : recId ≠ id) :
    recordBound sameRun recId recDigest id digest intact = false ∧
      recordCurrent sameRun recId recDigest id digest intact sameDefinition sameScope = false := by
  simp [recordCurrent, record_receipt_other_never_bound sameRun intact h]

/-- A receipt taken for the same record in other bytes is never bound and
never current. -/
theorem record_receipt_moved_never_current (sameRun intact sameDefinition sameScope : Bool)
    {recId recDigest id digest : List α} (h : recDigest ≠ digest) :
    recordBound sameRun recId recDigest id digest intact = false ∧
      recordCurrent sameRun recId recDigest id digest intact sameDefinition sameScope = false := by
  simp [recordCurrent, recordBound, sameRecord, h]

/-- A record that could not be read (no id, or no digest) is never the
subject of a bound or current receipt. -/
theorem record_unread_never_current (sameRun intact sameDefinition sameScope : Bool)
    {recId recDigest id digest : List α} (h : id = [] ∨ digest = []) :
    recordBound sameRun recId recDigest id digest intact = false ∧
      recordCurrent sameRun recId recDigest id digest intact sameDefinition sameScope = false := by
  rcases h with rfl | rfl <;> simp [recordCurrent, recordBound, sameRecord]

/-- For the same record in the same bytes, a receipt is bound as for any
other subject: filed in this run and intact. The old subjects' `bound`
(the third fact true) is the case. -/
theorem record_bound_same (sameRun intact : Bool) {id digest : List α}
    (hi : id ≠ []) (hd : digest ≠ []) :
    recordBound sameRun id digest id digest intact = (sameRun && true && intact) := by
  have h1 : id.isEmpty = false := by cases id <;> simp_all
  have h2 : digest.isEmpty = false := by cases digest <;> simp_all
  simp [recordBound, sameRecord, h1, h2]

/-! ## A gate's premises (#326) -/

/-- Whether a gate's receipt decides under the KB records its definition
declares as premises: it decides without them (`decides`: bound to the run
and subject, about the current definition and the current content), it
recorded exactly the premise set the definition declares now (`sameSet`),
and every pin, one per declared premise beside any time pin, is `yes`
(`Tri.all`). A premise that moved is `no`; one that does not resolve is
`unknown`. -/
def premised (decides sameSet : Bool) (pins : List Tri) : Bool :=
  decides && sameSet && (Tri.all pins).admits

/-- A receipt decides under its premises exactly when it decides without
them, it recorded the declared set, and every pin holds. -/
theorem premised_iff (decides sameSet : Bool) (pins : List Tri) :
    premised decides sameSet pins = true ↔
      decides = true ∧ sameSet = true ∧ ∀ t ∈ pins, t = .yes := by
  simp [premised, Tri.admits_iff, Tri.all_eq_yes, and_assoc]

/-- Premises only withhold: a receipt that decides under its premises
decides without them, so a premise never stands in for the subject, the
run, the definition or the content. -/
theorem premises_only_withhold {decides sameSet : Bool} {pins : List Tri}
    (h : premised decides sameSet pins = true) : decides = true := by
  unfold premised at h
  cases decides <;> simp_all

/-- A premise that does not hold (moved: `no`; unresolved: `unknown`) is
enough: the receipt does not decide. -/
theorem premise_unheld_never_decides (decides sameSet : Bool) {pins : List Tri} {t : Tri}
    (ht : t ∈ pins) (hne : t ≠ .yes) : premised decides sameSet pins = false := by
  unfold premised
  have : (Tri.all pins).admits = false := by
    cases h : (Tri.all pins).admits
    · rfl
    · exact absurd ((Tri.all_eq_yes pins).mp ((Tri.admits_iff _).mp h) t ht) hne
  simp [this]

/-- A premise that does not resolve is never held (law R): it is
`unknown`, and the receipt does not decide. -/
theorem premise_unresolved_never_decides (decides sameSet : Bool) {pins : List Tri}
    (h : Tri.unknown ∈ pins) : premised decides sameSet pins = false := by
  unfold premised
  have : (Tri.all pins).admits = false := by
    cases ha : (Tri.all pins).admits
    · rfl
    · exact absurd ((Tri.all_eq_yes pins).mp ((Tri.admits_iff _).mp ha) _ h) (by decide)
  simp [this]

/-- A receipt that recorded another premise set than the one declared now
(a premise added or removed since) never decides, whatever its pins. -/
theorem premise_set_bound (decides : Bool) (pins : List Tri) :
    premised decides false pins = false := by
  simp [premised]

/-- A gate that declares no premise decides as before premises existed. -/
theorem no_premises_refines (decides : Bool) : premised decides true [] = decides := by
  simp [premised, Tri.all, Tri.admits]

end Calculus
