/-!
# Folds over the union of several machines' records (#1818)

Promoted from `docs/rfcs/2026-12-26-many-writers-one-kb/Union.lean`, plain
Lean (core only).

A clone holds records in the order they arrived, and a merge appends what
the other side has. Every fold here takes the records as a membership
predicate and nothing else, so it cannot read an order. `union_comm`,
`union_idem` and `union_grows` say what a merge is to such a fold: the
same in either direction, the same when repeated, and never smaller.
They are what `++` and `∈` are, and claim nothing about a fold; the laws
after them say what each fold may never answer.
-/
namespace Calculus.Union

/-! ## A merge, to a fold that reads membership -/

/-- Either order of a merge holds the same records. -/
theorem union_comm {α : Type} (a b : List α) :
    (fun x => x ∈ a ++ b) = (fun x => x ∈ b ++ a) := by
  funext x
  apply propext
  simp only [List.mem_append]
  exact Or.comm

/-- Merging the same records again changes nothing. -/
theorem union_idem {α : Type} (a : List α) :
    (fun x => x ∈ a ++ a) = (fun x => x ∈ a) := by
  funext x
  apply propext
  simp only [List.mem_append]
  exact ⟨fun h => h.elim id id, Or.inl⟩

/-- Nothing recorded is lost by a merge. -/
theorem union_grows {α : Type} (a b : List α) (x : α) (h : x ∈ a) : x ∈ a ++ b :=
  List.mem_append.mpr (Or.inl h)

/-! ## Steps: a step is done when some record says so, and counts once -/

/-- A `done` record: the step it closes. Its writer and its evidence are
in the file and are not read by this fold. -/
structure Done where
  step : Nat

/-- A step is done when some `done` record names it. -/
def StepDone (has : Done → Prop) (step : Nat) : Prop := ∃ d, has d ∧ d.step = step

/-- More records never undo a step. -/
theorem done_stays (has more : Done → Prop) (step : Nat)
    (h : ∀ d, has d → more d) : StepDone has step → StepDone more step :=
  fun ⟨d, hd, hs⟩ => ⟨d, h d hd, hs⟩

/-- The steps done: those of the plan that some record names. -/
def count (steps : List Nat) (recs : List Done) : Nat :=
  (steps.filter (fun s => recs.any (fun d => d.step == s))).length

/-- The count is a function of the set of steps named: a second `done`
for a step that has one changes nothing. -/
theorem second_done_counts_nothing (steps : List Nat) (recs : List Done) (d e : Done)
    (hd : d ∈ recs) (he : e.step = d.step) : count steps (e :: recs) = count steps recs := by
  unfold count
  congr 1
  apply List.filter_congr
  intro s _
  simp only [List.any_cons]
  cases h : (e.step == s) with
  | false => simp
  | true =>
    simp only [Bool.true_or]
    apply Eq.symm
    apply List.any_eq_true.mpr
    exact ⟨d, hd, by rw [← he]; exact h⟩

/-! ## What decides: the records nobody saw, and among them the one that withholds most

One law and one function for a gate's receipts, a checklist's cover rows
and an obligation's statements. A record names the records of its
question that its writer had and nobody had named yet (`saw`), and says
how much it withholds (`rank`): 0 grants. No count and no clock enters:
a record has no `seq` here. -/

/-- A record about one question and the present bytes. -/
structure Rec where
  id : Nat
  saw : Nat → Prop
  rank : Nat

/-- A record no record saw. Two writers that did not see each other each
have one. -/
def Head (has : Rec → Prop) (r : Rec) : Prop := has r ∧ ∀ q, has q → ¬ q.saw r.id

/-- The answer withholds at least `n` when a head does. -/
def Withheld (has : Rec → Prop) (n : Nat) : Prop := ∃ r, Head has r ∧ n ≤ r.rank

/-- The answer grants when there is a head and every head grants. -/
def Granted (has : Rec → Prop) : Prop := (∃ r, Head has r) ∧ ∀ r, Head has r → r.rank = 0

/-- A record that withholds and that nobody answered is never read as
granted, whatever another writer recorded beside it. -/
theorem nothing_hidden (has : Rec → Prop) : Withheld has 1 → ¬ Granted has := by
  intro ⟨r, hr, hn⟩ ⟨_, hall⟩
  have h0 := hall r hr
  rw [h0] at hn
  exact absurd hn (by decide)

/-- A record whose writer saw every head is the only one that decides:
one more run where all are present answers them all. -/
theorem later_decides (has : Rec → Prop) (r : Rec)
    (hfresh : ∀ q, has q → ¬ q.saw r.id) (hself : ¬ r.saw r.id)
    (hsaw : ∀ q, Head has q → r.saw q.id) :
    Head (fun x => has x ∨ x = r) r ∧ ∀ q, Head (fun x => has x ∨ x = r) q → q = r := by
  refine ⟨⟨Or.inr rfl, ?_⟩, ?_⟩
  · intro q hq
    cases hq with
    | inl hq => exact hfresh q hq
    | inr hq => rw [hq]; exact hself
  · intro q ⟨hq, hnone⟩
    cases hq with
    | inr hq => exact hq
    | inl hq =>
      have hhead : Head has q := ⟨hq, fun d hd => hnone d (Or.inl hd)⟩
      exact absurd (hsaw q hhead) (hnone r (Or.inr rfl))

/-- Losing another record never grants: a head that withholds is still a
head when another file is gone, so a name in `saw` that is not in the
tree answers nothing and hides nothing. Losing the head that withholds
is another matter and is not claimed: where an older pass stands behind
it, that pass decides again. -/
theorem loss_never_grants (has : Rec → Prop) (x f : Rec) (n : Nat)
    (hf : Head has f) (hn : n ≤ f.rank) (hx : f ≠ x) :
    Withheld (fun r => has r ∧ r ≠ x) n :=
  ⟨f, ⟨⟨hf.1, hx⟩, fun q hq => hf.2 q hq.1⟩, hn⟩

/-- What a receipt records, and how much each outcome withholds. -/
inductive Out where
  | pass
  | unknown
  | fail
  deriving DecidableEq

/-- How much a receipt outcome withholds: 0 for pass, 1 for unknown, 2 for fail. -/
def Out.rank : Out → Nat
  | Out.pass => 0
  | Out.unknown => 1
  | Out.fail => 2

/-- Only a pass grants: a file that did not read is `unknown`. -/
theorem only_pass_grants (o : Out) : o.rank = 0 → o = Out.pass := by
  cases o <;> simp [Out.rank]

/-- A statement, by what it does: an attestation or a waiver grants, a
withdrawal withholds. A cover row the same: covered, or not. -/
inductive Said where
  | allows
  | withdraws
  deriving DecidableEq

/-- How much a statement withholds: 0 for allows, 1 for withdraws. -/
def Said.rank : Said → Nat
  | Said.allows => 0
  | Said.withdraws => 1

/-- A withdrawal that an allowance did not see stands. -/
theorem withdrawal_stands (has : Rec → Prop) (w : Rec)
    (hw : Head has w) (hr : w.rank = Said.withdraws.rank) : ¬ Granted has :=
  nothing_hidden has ⟨w, hw, by rw [hr]; exact Nat.le_refl 1⟩

/-! ## The run's state: the changes nothing saw decide, and a close covers what it saw -/

/-- A change of a run's state: closed or opened, and the records and
changes its writer had when it made it. -/
structure Change where
  id : Nat
  closes : Bool
  saw : Nat → Prop

/-- A change no other change saw. -/
def CHead (has : Change → Prop) (c : Change) : Prop := has c ∧ ∀ d, has d → ¬ d.saw c.id

/-- Open: no change at all, or a deciding change that opens. -/
def RunOpen (has : Change → Prop) : Prop :=
  (¬ ∃ c, has c) ∨ ∃ c, CHead has c ∧ c.closes = false

/-- Closed: some change decides, every deciding change closes, and every
deciding close saw every record of the run. -/
def RunClosed (has : Change → Prop) (record : Nat → Prop) : Prop :=
  (∃ c, CHead has c) ∧ (∀ c, CHead has c → c.closes = true) ∧
    ∀ c, CHead has c → ∀ i, record i → c.saw i

/-- A run is never both. -/
theorem closed_not_open (has : Change → Prop) (record : Nat → Prop) :
    RunClosed has record → ¬ RunOpen has := by
  intro ⟨⟨c, hc⟩, hall, _⟩ hopen
  cases hopen with
  | inl hnone => exact hnone ⟨c, hc.1⟩
  | inr hsome =>
    obtain ⟨d, hd, hf⟩ := hsome
    have ht := hall d hd
    rw [hf] at ht
    exact Bool.noConfusion ht

/-- A record that one deciding close did not see keeps the run from
reading closed, though another deciding close saw it: a run closed on one
machine while another went on is not closed over that work. -/
theorem unseen_record_not_closed (has : Change → Prop) (record : Nat → Prop)
    (c : Change) (i : Nat) (hc : CHead has c) (hi : record i) (hunseen : ¬ c.saw i) :
    ¬ RunClosed has record := by
  intro ⟨_, _, hcov⟩
  exact hunseen (hcov c hc i hi)

/-- An opening nothing saw opens the run, whatever closes arrived beside it. -/
theorem unseen_opening_opens (has : Change → Prop) (c : Change)
    (hc : has c) (ho : c.closes = false) (hunseen : ∀ d, has d → ¬ d.saw c.id) : RunOpen has :=
  Or.inr ⟨c, ⟨hc, hunseen⟩, ho⟩

/-- What a run reads as. -/
inductive Reads where
  | isOpen
  | closed
  | closedUnseen
  deriving DecidableEq

/-- A run's key is free for a new run only when the run reads closed. -/
def freesKey (r : Reads) : Bool := r == Reads.closed

/-- A run closed without a look at all of its records keeps its key: no
second run is opened beside work that somebody went on with. -/
theorem unseen_keeps_key : freesKey Reads.closedUnseen = false := by decide

/-! ## Records written before `saw`: what a number says

A receipt's number is one more than the highest number among the receipts
of its gate that its writer had (same run, same repository, any bytes).
So the writer of number `n` had a receipt numbered `n - 1`. Where the
series holds exactly one receipt with that number, it had that one. -/

/-- A record without `saw`: its number, and (known to no reader) the
records its writer had. -/
structure Old where
  id : Nat
  seq : Nat
  had : List Nat

/-- How a number is given: above every record the writer had, and just
above one of them. -/
def Numbered (all : List Old) (r : Old) : Prop :=
  (∀ q ∈ all, q.id ∈ r.had → q.seq < r.seq) ∧
  (∀ n, n + 1 = r.seq → 0 < n → ∃ q ∈ all, q.id ∈ r.had ∧ q.seq = n)

/-- The only record of the series with its number. -/
def Alone (all : List Old) (q : Old) : Prop := ∀ p ∈ all, p.seq = q.seq → p.id = q.id

/-- What a reader takes a record without `saw` to have seen: the record
numbered just below it, where that record is alone with its number. -/
def OldSaw (all : List Old) (r q : Old) : Prop := q.seq + 1 = r.seq ∧ Alone all q

/-- The series a reader asks: every readable receipt of the gate, the
repository and the run, whatever bytes it is about (`about` says which
are about the present bytes, and does not enter). -/
def Series (all : List Old) (about : Old → Bool) : List Old := all

/-- What the reader takes as seen was seen. -/
theorem old_saw_is_true (all : List Old) (about : Old → Bool) (r q : Old)
    (hr : Numbered all r) (h0 : 0 < q.seq)
    (h : OldSaw (Series all about) r q) : q.id ∈ r.had := by
  obtain ⟨hs, ha⟩ := h
  obtain ⟨p, hp, hh, hn⟩ := hr.2 q.seq hs h0
  have hid := ha p hp hn
  rw [← hid]; exact hh

/-- A series written in one place reads as today: every record but the
last is answered by the next. -/
theorem old_series_last_decides (all : List Old) (q r : Old) (hr : r ∈ all)
    (hs : q.seq + 1 = r.seq) (ha : Alone all q) : ∃ p ∈ all, OldSaw all p q :=
  ⟨r, hr, hs, ha⟩

/-- Where a number occurs twice, neither record is taken as seen: both
decide, until a record that names them arrives. -/
theorem old_twice_both_decide (all : List Old) (q q' r : Old) (hq' : q' ∈ all)
    (hs : q'.seq = q.seq) (hne : q'.id ≠ q.id) : ¬ OldSaw all r q :=
  fun h => hne (h.2 q' hq' hs)

/-- A lower number alone is not sight: the fourth record below was
numbered by the rule, and its writer did not have the third. -/
theorem lower_number_is_not_sight :
    ¬ ∀ (all : List Old) (r q : Old), Numbered all r → q ∈ all → q.seq < r.seq → q.id ∈ r.had := by
  intro h
  have hd : Numbered [⟨1, 1, []⟩, ⟨2, 2, [1]⟩, ⟨3, 2, [1]⟩, ⟨4, 3, [1, 2]⟩] ⟨4, 3, [1, 2]⟩ := by
    constructor
    · intro q hq hin
      simp at hq
      rcases hq with rfl | rfl | rfl | rfl <;> simp at hin ⊢
    · intro n hn _
      have h2 : n = 2 := by simp at hn; omega
      exact ⟨⟨2, 2, [1]⟩, by simp, by simp, by simp [h2]⟩
  have := h [⟨1, 1, []⟩, ⟨2, 2, [1]⟩, ⟨3, 2, [1]⟩, ⟨4, 3, [1, 2]⟩] ⟨4, 3, [1, 2]⟩ ⟨3, 2, [1]⟩ hd
    (by simp) (by simp)
  simp at this

/-- The series cut to the present bytes is not enough: with the second
record (other bytes, id 3) left out, the first failure looks alone and
seen by the last record, whose writer had records 1 and 3 only. -/
theorem cut_series_is_not_sight :
    OldSaw [⟨1, 1, []⟩, ⟨2, 2, [1]⟩, ⟨4, 3, [1, 3]⟩] ⟨4, 3, [1, 3]⟩ ⟨2, 2, [1]⟩
      ∧ 2 ∉ ([1, 3] : List Nat) := by
  simp [OldSaw, Alone]

/-! ## Claims: a call has a record or has none -/

/-- The record a curator made of a call. -/
structure Made where
  call : Nat

/-- A call is recorded when some record is of it; how often it was
proposed, and by whom, does not enter. -/
def Recorded (has : Made → Prop) (call : Nat) : Prop := ∃ m, has m ∧ m.call = call

/-- More records never withdraw a call's record. -/
theorem recorded_stays (has more : Made → Prop) (call : Nat)
    (h : ∀ m, has m → more m) : Recorded has call → Recorded more call :=
  fun ⟨m, hm, hc⟩ => ⟨m, h m hm, hc⟩

/-! ## Step windows by `saw`, KB change across prior closes, unseen skips, and worst close word (#1775, #1776) -/

/-- Whether a record belongs to a step's `saw`-based window: for a closed step,
what its closing records saw and the previous step's closing records did not;
for an open step, everything the previous step's closing records did not see. -/
def windowMember (record : Nat) (prevSaw stepSaw : List Nat) (closed : Bool) : Bool :=
  if closed then stepSaw.contains record && !prevSaw.contains record
  else !prevSaw.contains record

/-- A record seen by the previous step's closing records is never in this step's window. -/
theorem window_excludes_prev (record : Nat) (prevSaw stepSaw : List Nat) (closed : Bool)
    (h : prevSaw.contains record = true) :
    windowMember record prevSaw stepSaw closed = false := by
  cases closed <;> simp [windowMember, List.contains_iff_mem.mp h]

/-- A record in a closed step's window was seen by that step's closing records. -/
theorem window_closed_needs_saw (record : Nat) (prevSaw stepSaw : List Nat)
    (h : windowMember record prevSaw stepSaw true = true) :
    stepSaw.contains record = true := by
  unfold windowMember at h
  cases hs : stepSaw.contains record with
  | true => rfl
  | false => rw [hs] at h; simp at h

/-- An open step's window holds every record not seen by the previous step's closes. -/
theorem window_open_takes_unseen (record : Nat) (prevSaw stepSaw : List Nat)
    (h : prevSaw.contains record = false) :
    windowMember record prevSaw stepSaw false = true := by
  have hnm : record ∉ prevSaw := by
    intro hm
    have ht : prevSaw.contains record = true := List.contains_iff_mem.mpr hm
    rw [h] at ht
    exact Bool.noConfusion ht
  simp [windowMember, hnm]

/-- Whether the KB changed since the step before closed: there is at least one
recorded prior digest and `present` differs from every one of them. -/
def kbChangedSince (present : Nat) (prevDigests : List Nat) : Bool :=
  !prevDigests.isEmpty && !prevDigests.contains present

/-- With no prior recorded digest, the KB is not reported changed. -/
theorem kb_changed_empty_false (present : Nat) :
    kbChangedSince present [] = false := by
  simp [kbChangedSince]

/-- The KB is changed iff at least one prior digest exists and `present` differs from all of them. -/
theorem kb_changed_differs_all (present : Nat) (prevDigests : List Nat) :
    kbChangedSince present prevDigests = true ↔
      prevDigests ≠ [] ∧ prevDigests.contains present = false := by
  cases prevDigests with
  | nil => simp [kbChangedSince]
  | cons d ds =>
    simp only [kbChangedSince, List.isEmpty_cons, Bool.not_false, Bool.true_and, ne_eq,
      reduceCtorEq, not_false_eq_true, true_and, Bool.not_eq_true']

/-- Whether a plan's summary remains plain `complete` once an unseen skip on a
merged step is accounted for: an unseen skip keeps `complete-with-exceptions`. -/
def unseenSkipComplete (baseComplete unseenSkip : Bool) : Bool :=
  baseComplete && !unseenSkip

/-- An unseen skip prevents the plan from reading plain `complete`. -/
theorem unseen_skip_not_complete (baseComplete : Bool) :
    unseenSkipComplete baseComplete true = false := by
  simp [unseenSkipComplete]

/-- Whether any deciding close marked the run incomplete (`incomplete` before `complete`). -/
def anyCloseIncomplete (has : Change → Prop) (incomplete : Change → Prop) : Prop :=
  ∃ c, CHead has c ∧ c.closes = true ∧ incomplete c

/-- One deciding incomplete close dominates any concurrent complete closes. -/
theorem incomplete_dominates_complete (has : Change → Prop) (incomplete : Change → Prop)
    (c : Change) (hc : CHead has c) (hcl : c.closes = true) (hinc : incomplete c) :
    anyCloseIncomplete has incomplete :=
  ⟨c, hc, hcl, hinc⟩

end Calculus.Union
