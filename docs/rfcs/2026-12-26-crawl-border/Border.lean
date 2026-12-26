/-!
# The crawl border: the draft laws
(docs/rfcs/2026-12-26-crawl-border.md)

A draft. It checks alone, with Lean's core and nothing else, so that the
statements can be seen to be true before any kernel is written. When the
kernels land this joins `proofs/Calculus/Crawl.lean` over
`crates/writfold-core/src/crawl.rs`.

Three decisions:

1. `derive`, `gate`: what a crawler's report is worth to a gate, from what
   the report says and what the checker read in the store. The crawler's own
   word (`claimed`) can lower the answer and never raise it.
2. `confirms`, `after`, `seenAfter`: what a stored copy reports after the
   source was asked again and answered "the same".
3. `continues`: when a second run took up what a first one left.

The facts are inputs: whether a file's bytes hash to the digest its record
names, whether a validator matched, whether a locator is bare. That equal
SHA-256 digests mean equal bytes stays an assumption in the claims register.
-/
namespace Calculus.Border

/-! ## 1. What a report is worth -/

/-- How one item ended. `confirmed` and `withheld` are new: a stored copy the
source said is still current, and a body that was read and not stored. -/
inductive Outcome where
  | kept | reused | confirmed | withheld
  | unavailable | denied | gone | notExamined | error
  deriving DecidableEq

/-- The item was read from its source, or a copy within its lifetime stands
for it. -/
def examined : Outcome → Bool
  | .kept => true
  | .reused => true
  | .confirmed => true
  | .withheld => true
  | .unavailable => false
  | .denied => false
  | .gone => false
  | .notExamined => false
  | .error => false

/-- The outcome says a copy is in the store. -/
def copies : Outcome → Bool
  | .kept => true
  | .reused => true
  | .confirmed => true
  | .withheld => false
  | .unavailable => false
  | .denied => false
  | .gone => false
  | .notExamined => false
  | .error => false

/-- One item of a report with what the checker read about it. -/
structure Item where
  key : Nat
  outcome : Outcome
  /-- A record beside the file names the report's digest, locator and time. -/
  named : Bool
  /-- The file's bytes hash to that digest. -/
  bytes : Bool
  /-- The locator and the record hold nothing a record may never hold. -/
  bare : Bool

/-- An item says nothing the store does not bear out. -/
def sound (i : Item) : Bool :=
  i.bare && (!copies i.outcome || (i.named && i.bytes))

/-- Why the run ended. -/
inductive Stop where
  | done | budget | cut
  deriving DecidableEq

/-- What a report amounts to. -/
inductive Verdict where
  | whole | incomplete | violated | error
  deriving DecidableEq

/-- A report as the checker holds it. -/
structure Report where
  items : List Item
  /-- Keys the run knew of and did not examine: the frontier at a stop. -/
  left : List Nat
  stop : Stop
  /-- Findings the run's own config says must fail. -/
  blocking : Nat
  /-- The verdict the crawler wrote. -/
  claimed : Verdict

/-- Some item is unsound or ended in an error. -/
def broken (r : Report) : Bool :=
  r.items.any (fun i => !sound i || decide (i.outcome = .error))

/-- The run ended by itself, left nothing, and examined every item. -/
def complete (r : Report) : Bool :=
  decide (r.stop = .done) && decide (r.left = []) && r.items.all (fun i => examined i.outcome)

/-- The verdict, from the report and the store, never from the claim. -/
def derive (r : Report) : Verdict :=
  if broken r then .error
  else if 0 < r.blocking then .violated
  else if complete r then .whole
  else .incomplete

/-- What a gate reads. -/
inductive Gate where
  | pass | unknown | fail
  deriving DecidableEq

/-- A gate passes only a whole report that also says it is whole. -/
def gate (r : Report) : Gate :=
  match derive r with
  | .error => .fail
  | .violated => .fail
  | .incomplete => .unknown
  | .whole => if r.claimed = .whole then .pass else .unknown

/-- Exactly four outcomes count as examined. -/
theorem examined_iff (o : Outcome) :
    examined o = true ↔ o = .kept ∨ o = .reused ∨ o = .confirmed ∨ o = .withheld := by
  cases o <;> simp [examined]

/-- Exactly three outcomes say a copy is stored. -/
theorem copies_iff (o : Outcome) :
    copies o = true ↔ o = .kept ∨ o = .reused ∨ o = .confirmed := by
  cases o <;> simp [copies]

theorem examined_not_error (o : Outcome) (h : examined o = true) : o ≠ .error := by
  cases o <;> simp [examined] at h <;> simp

theorem not_broken_iff (r : Report) :
    broken r = false ↔ ∀ i ∈ r.items, sound i = true ∧ i.outcome ≠ .error := by
  unfold broken
  constructor
  · intro h i hi
    have hn : ¬ (r.items.any (fun i => !sound i || decide (i.outcome = .error)) = true) := by
      simp [h]
    rw [List.any_eq_true] at hn
    have hi' : ¬ ((!sound i || decide (i.outcome = .error)) = true) := fun hx => hn ⟨i, hi, hx⟩
    cases hs : sound i <;> simp [hs] at hi' ⊢
    exact hi'
  · intro h
    cases hb : r.items.any (fun i => !sound i || decide (i.outcome = .error))
    · rfl
    · rw [List.any_eq_true] at hb
      obtain ⟨i, hi, hx⟩ := hb
      obtain ⟨hs, he⟩ := h i hi
      simp [hs, he] at hx

theorem complete_iff (r : Report) :
    complete r = true ↔
      r.stop = .done ∧ r.left = [] ∧ ∀ i ∈ r.items, examined i.outcome = true := by
  simp [complete, List.all_eq_true, and_assoc]

/-- A report is whole exactly when the run ended by itself, left nothing,
found nothing that must fail, and every item was examined and is borne out
by the store. Law U: the universe is whole and every member holds. -/
theorem derive_whole_iff (r : Report) :
    derive r = .whole ↔
      r.stop = .done ∧ r.left = [] ∧ r.blocking = 0 ∧
      ∀ i ∈ r.items, examined i.outcome = true ∧ sound i = true := by
  unfold derive
  constructor
  · intro h
    by_cases hb : broken r = true
    · simp [hb] at h
    · have hb' : broken r = false := by simpa using hb
      by_cases hf : 0 < r.blocking
      · simp [hb', hf] at h
      · by_cases hc : complete r = true
        · obtain ⟨h1, h2, h3⟩ := (complete_iff r).mp hc
          have hs := (not_broken_iff r).mp hb'
          exact ⟨h1, h2, by omega, fun i hi => ⟨h3 i hi, (hs i hi).1⟩⟩
        · simp [hb', hf, hc] at h
  · rintro ⟨h1, h2, h3, h4⟩
    have hb : broken r = false :=
      (not_broken_iff r).mpr fun i hi => ⟨(h4 i hi).2, examined_not_error _ (h4 i hi).1⟩
    have hc : complete r = true := (complete_iff r).mpr ⟨h1, h2, fun i hi => (h4 i hi).1⟩
    have hf : ¬ 0 < r.blocking := by omega
    simp [hb, hf, hc]

/-- A gate passes exactly a whole report that says it is whole. -/
theorem pass_iff (r : Report) :
    gate r = .pass ↔ r.claimed = .whole ∧ derive r = .whole := by
  unfold gate
  cases hd : derive r <;> simp

/-- A run that stopped on a budget, or was cut, is never a pass. -/
theorem stop_never_pass (r : Report) (h : r.stop ≠ .done) : gate r ≠ .pass := by
  intro hp
  exact h ((derive_whole_iff r).mp ((pass_iff r).mp hp).2).1

/-- A run that left something it knew of is never a pass. -/
theorem left_never_pass (r : Report) (h : r.left ≠ []) : gate r ≠ .pass := by
  intro hp
  exact h ((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.1

/-- Nothing unexamined is reported clean: one item that was not examined
keeps the gate from passing. -/
theorem unexamined_never_pass (r : Report) (i : Item) (hi : i ∈ r.items)
    (h : examined i.outcome = false) : gate r ≠ .pass := by
  intro hp
  have := ((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.2.2 i hi
  simp [h] at this

/-- A gate fails exactly when an item is unsound or in error, or a finding
must fail. -/
theorem fail_iff (r : Report) :
    gate r = .fail ↔ broken r = true ∨ 0 < r.blocking := by
  unfold gate derive
  by_cases hb : broken r = true
  · simp [hb]
  · have hb' : broken r = false := by simpa using hb
    by_cases hf : 0 < r.blocking
    · simp [hb', hf]
    · by_cases hc : complete r = true
      · by_cases hw : r.claimed = .whole <;> simp [hb', hf, hc, hw]
      · simp [hb', hf, hc]

/-- A finding is never lost: with one that must fail, the gate fails,
whatever else the report holds and whatever it claims. -/
theorem finding_never_lost (r : Report) (h : 0 < r.blocking) : gate r = .fail :=
  (fail_iff r).mpr (Or.inr h)

/-- A copy the store does not bear out fails the gate. -/
theorem unsound_fails (r : Report) (i : Item) (hi : i ∈ r.items) (h : sound i = false) :
    gate r = .fail := by
  refine (fail_iff r).mpr (Or.inl ?_)
  unfold broken
  rw [List.any_eq_true]
  exact ⟨i, hi, by simp [h]⟩

/-- A snapshot is what its digest says: an item that says a copy is stored
is sound only when a record names the report's digest and the file's bytes
hash to it. -/
theorem copy_is_its_digest (i : Item) (hs : sound i = true) (hc : copies i.outcome = true) :
    i.named = true ∧ i.bytes = true := by
  unfold sound at hs
  simp [hc] at hs
  exact hs.2

/-- A locator or record that holds what it may never hold is unsound,
whatever the outcome. -/
theorem laden_is_unsound (i : Item) (h : i.bare = false) : sound i = false := by
  simp [sound, h]

/-- The crawler's word cannot change the verdict. -/
theorem derive_ignores_claim (r : Report) (c : Verdict) :
    derive { r with claimed := c } = derive r := rfl

/-- The crawler's word cannot raise the gate: a report that passes with any
claim passes with the claim `whole`, and a report that does not pass with
the claim `whole` passes with none. -/
theorem claim_cannot_raise (r : Report) (c : Verdict)
    (h : gate { r with claimed := c } = .pass) : gate { r with claimed := .whole } = .pass := by
  have hd := ((pass_iff _).mp h).2
  rw [derive_ignores_claim] at hd
  exact (pass_iff _).mpr ⟨rfl, by rw [derive_ignores_claim]; exact hd⟩

/-! ## 2. A stored copy the source was asked about again -/

/-- What the source answered about a copy already stored. -/
inductive Contact where
  /-- The source was not asked: the copy is within its lifetime. -/
  | none
  /-- A 304. `same`: the validator sent is the stored one and came back. -/
  | notModified (same : Bool)
  /-- A 200. `same`: the body's digest is the stored copy's. -/
  | body (same : Bool)
  deriving DecidableEq

/-- The source said the stored bytes are still its bytes. -/
def confirms : Contact → Bool
  | .none => false
  | .notModified same => same
  | .body same => same

/-- How the item ends. -/
def after : Contact → Outcome
  | .none => .reused
  | .notModified true => .confirmed
  | .notModified false => .error
  | .body true => .confirmed
  | .body false => .kept

/-- The time the stored copy reports after the run. -/
def seenAfter (stored : Int) (c : Contact) (now : Int) : Int :=
  if confirms c then now else stored

/-- A copy is confirmed exactly when the source said the same bytes. -/
theorem confirmed_iff (c : Contact) : after c = .confirmed ↔ confirms c = true := by
  cases c with
  | none => simp [after, confirms]
  | notModified s => cases s <;> simp [after, confirms]
  | body s => cases s <;> simp [after, confirms]

/-- A confirmed copy reports the time the source was asked. -/
theorem confirmed_seen_is_contact (stored now : Int) (c : Contact) (h : after c = .confirmed) :
    seenAfter stored c now = now := by
  have := (confirmed_iff c).mp h
  simp [seenAfter, this]

/-- A copy the source was not asked about keeps the time it was fetched
(`Calculus.Crawl.reuse_keeps_seen`). -/
theorem unasked_keeps_seen (stored now : Int) : seenAfter stored .none now = stored := by
  simp [seenAfter, confirms]

/-- Only a confirmation moves a copy's time: without one it keeps its own. -/
theorem seen_moves_only_confirmed (stored now : Int) (c : Contact)
    (h : seenAfter stored c now ≠ stored) : after c = .confirmed := by
  apply (confirmed_iff c).mpr
  cases hc : confirms c
  · simp [seenAfter, hc] at h
  · rfl

/-- A 304 for a validator that is not the stored one confirms nothing. -/
theorem mismatch_confirms_nothing (stored now : Int) :
    after (.notModified false) = .error ∧ seenAfter stored (.notModified false) now = stored := by
  simp [after, seenAfter, confirms]

/-- A confirmed copy is examined, and says a copy is stored. -/
theorem confirmed_is_examined : examined .confirmed = true ∧ copies .confirmed = true := by
  simp [examined, copies]

/-- A withheld body is examined and says no copy is stored. -/
theorem withheld_has_no_copy : examined .withheld = true ∧ copies .withheld = false := by
  simp [examined, copies]

/-! ## 3. A second run that takes up what the first left -/

/-- Every key a report knows of. -/
def known (r : Report) : List Nat := r.items.map (·.key) ++ r.left

/-- `b` knows of every key `a` left. -/
def continues (a b : Report) : Bool := a.left.all (fun k => (known b).contains k)

/-- A continuation loses nothing: every key the first run left is a key of
the second. -/
theorem resume_loses_nothing (a b : Report) (h : continues a b = true) :
    ∀ k ∈ a.left, k ∈ known b := by
  intro k hk
  unfold continues at h
  rw [List.all_eq_true] at h
  simpa using h k hk

/-- A continuation that is whole examined everything the first run left. -/
theorem whole_resume_examined_the_rest (a b : Report) (h : continues a b = true)
    (hw : derive b = .whole) :
    ∀ k ∈ a.left, ∃ i ∈ b.items, i.key = k ∧ examined i.outcome = true := by
  intro k hk
  obtain ⟨_, hl, _, hall⟩ := (derive_whole_iff b).mp hw
  have hu := resume_loses_nothing a b h k hk
  unfold known at hu
  rw [hl] at hu
  simp at hu
  obtain ⟨i, hi, hkey⟩ := hu
  exact ⟨i, hi, hkey, (hall i hi).1⟩

/-! ## Instances: ground cases, so that a changed definition fails here too -/

def ok (k : Nat) (o : Outcome) : Item := ⟨k, o, true, true, true⟩

example : gate ⟨[ok 1 .kept, ok 2 .reused, ok 3 .confirmed, ok 4 .withheld], [], .done, 0, .whole⟩ = .pass := by decide
example : gate ⟨[ok 1 .kept], [], .budget, 0, .whole⟩ = .unknown := by decide
example : gate ⟨[ok 1 .kept], [], .cut, 0, .whole⟩ = .unknown := by decide
example : gate ⟨[ok 1 .kept], [7], .done, 0, .whole⟩ = .unknown := by decide
example : gate ⟨[ok 1 .kept, ok 2 .notExamined], [], .done, 0, .whole⟩ = .unknown := by decide
example : gate ⟨[ok 1 .kept, ok 2 .gone], [], .done, 0, .whole⟩ = .unknown := by decide
example : gate ⟨[ok 1 .kept], [], .done, 0, .incomplete⟩ = .unknown := by decide
example : gate ⟨[ok 1 .kept], [7], .budget, 1, .whole⟩ = .fail := by decide
example : gate ⟨[ok 1 .kept, ok 2 .unavailable], [], .done, 1, .incomplete⟩ = .fail := by decide
example : gate ⟨[ok 1 .kept], [], .done, 1, .whole⟩ = .fail := by decide
example : gate ⟨[⟨1, .kept, true, false, true⟩], [], .done, 0, .whole⟩ = .fail := by decide
example : gate ⟨[⟨1, .reused, false, true, true⟩], [], .done, 0, .whole⟩ = .fail := by decide
example : gate ⟨[⟨1, .withheld, false, false, true⟩], [], .done, 0, .whole⟩ = .pass := by decide
example : gate ⟨[⟨1, .withheld, false, false, false⟩], [], .done, 0, .whole⟩ = .fail := by decide
example : gate ⟨[ok 1 .error], [], .done, 0, .whole⟩ = .fail := by decide
example : after (.notModified true) = .confirmed ∧ seenAfter 9 (.notModified true) 16 = 16 := by decide
example : after (.body true) = .confirmed ∧ seenAfter 9 (.body true) 15 = 15 := by decide
example : after (.body false) = .kept ∧ seenAfter 9 (.body false) 15 = 9 := by decide
example : after .none = .reused ∧ seenAfter 9 .none 16 = 9 := by decide
example : after (.notModified false) = .error ∧ seenAfter 9 (.notModified false) 16 = 9 := by decide
example : continues ⟨[ok 1 .kept], [2, 3], .budget, 0, .incomplete⟩ ⟨[ok 2 .kept], [3], .budget, 0, .incomplete⟩ = true := by decide
example : continues ⟨[ok 1 .kept], [2, 3], .budget, 0, .incomplete⟩ ⟨[ok 2 .kept], [], .done, 0, .whole⟩ = false := by decide

end Calculus.Border
