import Calculus.Word
import Calculus.Evidence
/-!
# Law T: transitions (docs/rfcs/2026-11-30-entity-specification-and-lifecycles.md, #269)

Law L answers one change. Law T says which changes exist for a sort,
what a sequence of them can never undo, and how a whole remembers the
manner of its parts. A lifecycle is a table of edges, each taken by the
passages it allows, and a set of final states nothing leaves.
-/
namespace Calculus

/-- Which passages an edge takes. -/
inductive Way where
  /-- Writfold never writes this change. -/
  | none
  /-- Only when every requirement holds. -/
  | clean
  /-- Only by the named way past, with its reason. -/
  | past
  /-- Either passage. -/
  | either
  deriving DecidableEq, Repr

/-- What an edge makes of law L's answer: off the table, refused; an edge
taken only cleanly refuses the way past; an edge taken only by the way
past refuses a clean answer; otherwise law L's answer stands. -/
def Way.take : Way → Passage → Passage
  | .none, _ => .refused
  | .clean, .onRecord => .refused
  | .past, .clean => .refused
  | _, a => a

/-- A lifecycle: the states one sort moves through and the changes
Writfold writes. Nothing leaves a final state. -/
structure Life (S : Type) where
  way : S → S → Way
  final : S → Bool
  final_absorbs : ∀ s t, final s = true → way s t = .none

namespace Life

variable {S : Type}

/-- Law T: a state changes only along an edge of its table, and only by a
passage that edge takes. `answer` is law L's answer for this change. -/
def change (l : Life S) (s t : S) (answer : Passage) : Passage :=
  (l.way s t).take answer

/-- A set of states no written change leaves. -/
def Kept (l : Life S) (p : S → Bool) : Prop :=
  ∀ s t, p s = true → l.way s t ≠ .none → p t = true

/-- A sequence of written changes from one state to another. -/
inductive Along (l : Life S) : S → S → Prop where
  | refl (s : S) : Along l s s
  | step {s t u : S} : l.way s t ≠ .none → Along l t u → Along l s u

/-- The first place in a list whose state is not final: the cursor of an
ordered plan; `none` when every place is final. -/
def firstOpen (l : Life S) : List S → Option Nat
  | [] => none
  | x :: xs => if l.final x then (firstOpen l xs).map (· + 1) else some 0

/-- A change off the table is refused, whatever holds and whatever way
past is asked for. -/
theorem off_table_refused (l : Life S) {s t : S} (h : l.way s t = .none) (a : Passage) :
    l.change s t a = .refused := by
  simp [change, h, Way.take]

/-- A table takes answers away; it never makes one: a change is law L's
answer or refused. -/
theorem change_only_withholds (l : Life S) (s t : S) (a : Passage) :
    l.change s t a = a ∨ l.change s t a = .refused := by
  unfold change
  cases l.way s t <;> cases a <;> simp [Way.take]

/-- An edge taken only by the way past is never clean. -/
theorem past_edge_never_clean (l : Life S) {s t : S} (h : l.way s t = .past) (a : Passage) :
    l.change s t a ≠ .clean := by
  unfold change; rw [h]; cases a <;> simp [Way.take]

/-- An edge taken only cleanly has no way past. -/
theorem clean_edge_never_past (l : Life S) {s t : S} (h : l.way s t = .clean) (a : Passage) :
    l.change s t a ≠ .onRecord := by
  unfold change; rw [h]; cases a <;> simp [Way.take]

/-- A change that is not refused is on the table. -/
theorem written_on_table (l : Life S) {s t : S} {a : Passage}
    (h : l.change s t a ≠ .refused) : l.way s t ≠ .none := by
  intro hn; exact h (off_table_refused l hn a)

/-- Nothing is written after a final state. -/
theorem final_stays (l : Life S) {s : S} (h : l.final s = true) (t : S) (a : Passage) :
    l.change s t a = .refused :=
  off_table_refused l (l.final_absorbs s t h) a

/-- A kept set, once entered, is never left by any sequence of written
changes. -/
theorem kept_along (l : Life S) {p : S → Bool} (hk : l.Kept p) {s t : S}
    (h : Along l s t) (hp : p s = true) : p t = true := by
  induction h with
  | refl => exact hp
  | step hw _ ih => exact ih (hk _ _ hp hw)

/-- No sequence of written changes leaves a final state. -/
theorem final_along (l : Life S) {s t : S} (h : Along l s t) (hf : l.final s = true) :
    t = s := by
  induction h with
  | refl => rfl
  | step hw _ _ => exact absurd (l.final_absorbs _ _ hf) hw

/-- The cursor names a place that is not final, after places that all
are. -/
theorem firstOpen_some {l : Life S} {xs : List S} {i : Nat} (h : l.firstOpen xs = some i) :
    ∃ hi : i < xs.length, l.final xs[i] = false ∧ ∀ j (hj : j < i), l.final (xs[j]'(by omega)) = true := by
  induction xs generalizing i with
  | nil => simp [firstOpen] at h
  | cons x xs ih =>
    unfold firstOpen at h
    by_cases hx : l.final x = true
    · simp only [hx, ↓reduceIte, Option.map_eq_some_iff] at h
      obtain ⟨k, hk, rfl⟩ := h
      obtain ⟨hlt, hfin, hbefore⟩ := ih hk
      refine ⟨by simp; omega, by simpa using hfin, ?_⟩
      intro j hj
      cases j with
      | zero => simpa using hx
      | succ j => simpa using hbefore j (by omega)
    · simp only [hx, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
      subst h
      exact ⟨by simp, by simpa using hx, fun j hj => absurd hj (by omega)⟩

/-- With no cursor, every place is final. -/
theorem firstOpen_none {l : Life S} {xs : List S} (h : l.firstOpen xs = none) :
    ∀ x ∈ xs, l.final x = true := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    unfold firstOpen at h
    by_cases hx : l.final x = true
    · simp only [hx, ↓reduceIte, Option.map_eq_none_iff] at h
      intro y hy
      simp only [List.mem_cons] at hy
      rcases hy with rfl | hy
      · exact hx
      · exact ih h y hy
    · simp [hx] at h

/-- The cursor is before or at any place that is not final. -/
theorem firstOpen_le {l : Life S} {xs : List S} {j : Nat} (hj : j < xs.length)
    (hf : l.final xs[j] = false) : ∃ i, l.firstOpen xs = some i ∧ i ≤ j := by
  induction xs generalizing j with
  | nil => simp at hj
  | cons x xs ih =>
    unfold firstOpen
    by_cases hx : l.final x = true
    · cases j with
      | zero => simp_all
      | succ j =>
        obtain ⟨i, hi, hle⟩ := ih (j := j) (by simp at hj; omega) (by simpa using hf)
        exact ⟨i + 1, by simp [hx, hi], by omega⟩
    · exact ⟨0, by simp [hx], by omega⟩

/-- When every final state stays final, the first open place never moves
back: each place moved only along written changes, the cursor of the
later list is at or after that of the earlier, and a list with no open
place keeps none. -/
theorem cursor_never_back (l : Life S) {xs ys : List S} (hlen : xs.length = ys.length)
    (hat : ∀ k (hk : k < xs.length), Along l xs[k] (ys[k]'(by omega))) :
    (l.firstOpen xs = none → l.firstOpen ys = none) ∧
      (∀ i j, l.firstOpen xs = some i → l.firstOpen ys = some j → i ≤ j) := by
  have keep : ∀ k (hk : k < xs.length), l.final xs[k] = true → l.final (ys[k]'(by omega)) = true := by
    intro k hk hf
    rw [final_along l (hat k hk) hf]; exact hf
  constructor
  · intro hn
    cases hy : l.firstOpen ys with
    | none => rfl
    | some j =>
      obtain ⟨hj, hfj, _⟩ := firstOpen_some hy
      have hjx : j < xs.length := by omega
      have := keep j hjx (firstOpen_none hn _ (List.getElem_mem hjx))
      simp_all
  · intro i j hi hj
    obtain ⟨hjy, hfj, _⟩ := firstOpen_some hj
    have hjx : j < xs.length := by omega
    cases hfx : l.final xs[j] with
    | true => have := keep j hjx hfx; simp_all
    | false =>
      obtain ⟨i', hi', hle⟩ := firstOpen_le hjx hfx
      rw [hi] at hi'; cases hi'; exact hle

end Life

/-! ## Manner: how a closed thing was closed -/

/-- How a closed thing was closed: on evidence of a class, or by the way
past. A chain: checked, attested, waived, reported, past. -/
inductive Manner where
  | on (c : Class)
  | past
  deriving DecidableEq, Repr

namespace Manner

/-- The place of a manner in the chain; the higher, the weaker. -/
def rank : Manner → Nat
  | on .checked => 0
  | on .attested => 1
  | on .waived => 2
  | on .reported => 3
  | past => 4

/-- Two manners at one place in the chain are one manner. -/
theorem rank_inj {a b : Manner} (h : a.rank = b.rank) : a = b := by
  cases a with
  | on c => cases b with
    | on d => cases c <;> cases d <;> simp_all [rank]
    | past => cases c <;> simp_all [rank]
  | past => cases b with
    | on d => cases d <;> simp_all [rank]
    | past => rfl

/-- The weaker of two. -/
def join (a b : Manner) : Manner := if a.rank < b.rank then b else a

/-- The manner of a whole: the weakest of its parts; over none, checked. -/
def joinAll : List Manner → Manner
  | [] => on .checked
  | m :: ms => join m (joinAll ms)

/-- Only a close on checked evidence is clean. -/
def clean : Manner → Bool
  | on .checked => true
  | _ => false

/-- Clean is the strongest place in the chain. -/
theorem clean_iff_rank (m : Manner) : m.clean = true ↔ m.rank = 0 := by
  cases m with
  | on c => cases c <;> simp [clean, rank]
  | past => simp [clean, rank]

/-- The join sits at the weaker of the two places. -/
theorem rank_join (a b : Manner) : (join a b).rank = max a.rank b.rank := by
  unfold join; split <;> omega

/-- Every part sits at or above the whole's place. -/
theorem rank_joinAll (ms : List Manner) (m : Manner) (h : m ∈ ms) :
    m.rank ≤ (joinAll ms).rank := by
  induction ms with
  | nil => simp at h
  | cons x xs ih =>
    simp only [joinAll, rank_join]
    rcases List.mem_cons.mp h with rfl | h
    · omega
    · have := ih h; omega

/-- The manner of a whole is never stronger than that of any part. -/
theorem never_promoted (ms : List Manner) (m : Manner) (h : m ∈ ms) :
    m.rank ≤ (joinAll ms).rank :=
  rank_joinAll ms m h

/-- A whole closed cleanly exactly when every part did. -/
theorem join_clean_iff (ms : List Manner) :
    (joinAll ms).clean = true ↔ ∀ m ∈ ms, m.clean = true := by
  induction ms with
  | nil => simp [joinAll, clean]
  | cons x xs ih =>
    simp only [joinAll, List.mem_cons, forall_eq_or_imp, clean_iff_rank, rank_join] at ih ⊢
    rw [← ih]
    constructor
    · intro h; constructor <;> omega
    · rintro ⟨h1, h2⟩; omega

/-- One part closed by the way past, and the whole reads as closed by the
way past. -/
theorem past_absorbs (ms : List Manner) (h : past ∈ ms) : joinAll ms = past := by
  apply rank_inj
  have hle := rank_joinAll ms past h
  have hmax : ∀ m : Manner, m.rank ≤ 4 := by
    intro m
    cases m with
    | on c => cases c <;> simp [rank]
    | past => simp [rank]
  have h4 : past.rank = 4 := rfl
  have := hmax (joinAll ms)
  omega

end Manner

/-! ## Reading: a record's state against the present -/

/-- What a reader says of one record: its state and manner, from the
records; and whether that still holds of the present. -/
structure Reading (S : Type) where
  state : S
  manner : Option Manner
  current : Tri

/-- Judge a reading against the present. -/
def Reading.refresh {S : Type} (r : Reading S) (now : Tri) : Reading S :=
  { r with current := now }

/-- Judging a record against the present changes whether it is current,
never its state or its manner. -/
theorem Reading.refresh_keeps {S : Type} (r : Reading S) (now : Tri) :
    (r.refresh now).state = r.state ∧ (r.refresh now).manner = r.manner ∧
      (r.refresh now).current = now :=
  ⟨rfl, rfl, rfl⟩

/-! ## Writfold's own lifecycles -/

/-- A decision's eleven words. -/
inductive DecisionState where
  | draft | proposed | accepted | deferred | rejected | landing | applied | verified
  | regressed | superseded | other
  deriving DecidableEq, Repr

/-- The decision table: every edge clean (each needs what it needs). A
decision is superseded from any state but superseded; `landing`,
`regressed` and `other` have no other edge in or out. -/
def decisionWay : DecisionState → DecisionState → Way
  | .superseded, .superseded => .none
  | _, .superseded => .clean
  | .draft, .proposed => .clean
  | .proposed, .draft => .clean
  | .proposed, .accepted => .clean
  | .proposed, .rejected => .clean
  | .accepted, .deferred => .clean
  | .accepted, .applied => .clean
  | .applied, .verified => .clean
  | _, _ => .none

def decisionFinal : DecisionState → Bool
  | .superseded => true
  | _ => false

def Life.decision : Life DecisionState where
  way := decisionWay
  final := decisionFinal
  final_absorbs := by
    intro s t h; cases s <;> simp [decisionFinal] at h; cases t <;> rfl

/-- Decided: neither draft nor proposed. -/
def decided : DecisionState → Bool
  | .draft | .proposed => false
  | _ => true

/-- A decided decision is never undecided. -/
theorem Life.decided_kept : Life.decision.Kept decided := by
  intro s t hs hw
  cases s <;> cases t <;> simp_all [Life.decision, decisionWay, decided]

/-- No edge of the decision table is taken by the way past. -/
theorem Life.decision_never_past (s t : DecisionState) : Life.decision.way s t ≠ .past := by
  cases s <;> cases t <;> simp [Life.decision, decisionWay]

/-- A report draft (#878): kept on this machine, then being sent, opened in
the browser for the operator to post, sent, found already on the tracker, or
dropped. -/
inductive ReportState where
  | draft | sending | opened | sent | known | dropped
  deriving DecidableEq, Repr

def reportWay : ReportState → ReportState → Way
  | .draft, .sending => .clean
  | .sending, .sent => .clean
  | .sending, .draft => .clean
  | .draft, .opened => .clean
  | .draft, .known => .clean
  | .draft, .dropped => .clean
  | .opened, .sending => .clean
  | .opened, .sent => .clean
  | .opened, .known => .clean
  | _, _ => .none

def reportFinal : ReportState → Bool
  | .sent | .known | .dropped => true
  | _ => false

/-- The moves of a report draft; nothing leaves `sent`, `known` or
`dropped`. -/
def Life.report : Life ReportState where
  way := reportWay
  final := reportFinal
  final_absorbs := by
    intro s t h; cases s <;> simp [reportFinal] at h <;> cases t <;> rfl

/-- A draft is found already on the tracker only while it is not being sent:
one being sent ends sent or back. -/
theorem Life.report_known_only_unsent (s : ReportState) :
    Life.report.way s .known = .clean ↔ s = .draft ∨ s = .opened := by
  cases s <;> simp [Life.report, reportWay]

/-- A plan step: open, then done on its gates or skipped by the way past. -/
inductive StepState where
  | open | done | skipped
  deriving DecidableEq, Repr

def Life.step : Life StepState where
  way
    | .open, .done => .clean
    | .open, .skipped => .past
    | _, _ => .none
  final
    | .open => false
    | _ => true
  final_absorbs := by intro s t h; cases s <;> cases t <;> simp_all

/-- A delivery candidate: open, then bound cleanly or withdrawn by the
way past. -/
inductive CandidateState where
  | open | bound | withdrawn
  deriving DecidableEq, Repr

def Life.candidate : Life CandidateState where
  way
    | .open, .bound => .clean
    | .open, .withdrawn => .past
    | _, _ => .none
  final
    | .open => false
    | _ => true
  final_absorbs := by intro s t h; cases s <;> cases t <;> simp_all

/-- A run: open, closed, or a word Writfold does not know. -/
inductive RunState where
  | open | closed | other
  deriving DecidableEq, Repr

/-- A run closes either way and reopens only by the way past; no change
goes to the state it has or to a word Writfold does not know. No state is
final. Linked in #270. -/
def Life.run : Life RunState where
  way
    | .open, .closed => .either
    | .closed, .open => .past
    | .other, .closed => .either
    | .other, .open => .past
    | _, _ => .none
  final _ := false
  final_absorbs := by intro s t h; simp at h

/-- A reopened run is never clean. -/
theorem Life.reopen_never_clean (s : RunState) (a : Passage) :
    Life.run.change s .open a ≠ .clean := by
  cases s
  · simp [Life.change, Life.run, Way.take]
  · exact Life.past_edge_never_clean _ rfl a
  · exact Life.past_edge_never_clean _ rfl a

/-! ## A user's table (law T over data, #275) -/

/-- A lifecycle from a table of data: the edges a file lists, those it
lists as taken only on the record, and the states it calls final. A final
state has no edge out and no state has an edge to itself, whatever the
file lists. -/
def Life.ofTable {S : Type} [DecidableEq S] (listed past : S → S → Bool) (final : S → Bool) :
    Life S where
  way s t :=
    if final s || decide (s = t) then .none
    else match listed s t, past s t with
      | true, true => .either
      | true, false => .clean
      | false, true => .past
      | false, false => .none
  final := final
  final_absorbs := by intro s t h; simp [h]

/-- An edge a table does not list is never written. -/
theorem Life.ofTable_unlisted {S : Type} [DecidableEq S] (listed past : S → S → Bool)
    (final : S → Bool) {s t : S} (h : listed s t = false) (hp : past s t = false) (a : Passage) :
    (Life.ofTable listed past final).change s t a = .refused := by
  apply Life.off_table_refused
  simp only [Life.ofTable, h, hp]
  split <;> rfl

/-- Whatever a table lists, nothing leaves a state it calls final. -/
theorem Life.ofTable_final {S : Type} [DecidableEq S] (listed past : S → S → Bool)
    (final : S → Bool) {s : S} (h : final s = true) (t : S) (a : Passage) :
    (Life.ofTable listed past final).change s t a = .refused :=
  Life.final_stays _ h t a

/-- A change to the state a record has is not a change. -/
theorem Life.ofTable_same {S : Type} [DecidableEq S] (listed past : S → S → Bool)
    (final : S → Bool) (s : S) (a : Passage) :
    (Life.ofTable listed past final).change s s a = .refused := by
  apply Life.off_table_refused
  simp [Life.ofTable]

/-- An edge a table lists only as on the record is never clean. -/
theorem Life.ofTable_past {S : Type} [DecidableEq S] (listed past : S → S → Bool)
    (final : S → Bool) {s t : S} (h : listed s t = false) (a : Passage) :
    (Life.ofTable listed past final).change s t a ≠ .clean := by
  unfold Life.change
  simp only [Life.ofTable, h]
  split
  · simp [Way.take]
  · cases past s t <;> cases a <;> simp [Way.take]

end Calculus
