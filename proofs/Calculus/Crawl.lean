/-!
# What a crawler does with one seed (#408,
docs/rfcs/2026-12-19-crawl-in-the-monorepo.md)

A crawler reuses an unexpired stored copy by the citation rule, fetches
otherwise unless it is offline, writes a body only to an absent path, reports
a reused copy at the time it was fetched, and ends 0 only when every seed was
kept or reused. The facts (the clock, what a path holds, whether digests
agree) are inputs: that equal SHA-256 digests mean equal bytes is an
assumption in the claims register, never an axiom here.
-/
namespace Calculus.Crawl

/-- A lifetime as `verdict::Lifetime` states it. -/
inductive Life where
  | immutable | never | token (ttl : Int) | default (ttl : Int)
  deriving DecidableEq

/-- A timed citation has expired when `now - seen > ttl` (`verdict::expired`). -/
def expired (now seen ttl : Int) : Bool := decide (now - seen > ttl)

/-- A stored copy seen at `seen` is within its lifetime at `now`. -/
def unexpired (seen : Int) (life : Life) (now : Int) : Bool :=
  match life with
  | .immutable => true
  | .never => true
  | .token ttl => !expired now seen ttl
  | .default ttl => !expired now seen ttl

/-- What to do about a seed. -/
inductive Action where
  | reuse | fetch | miss
  deriving DecidableEq

/-- Reuse an unexpired stored copy; else fetch, unless offline. -/
def action (offline : Bool) (stored : Option Int) (life : Life) (now : Int) : Action :=
  let reusable := match stored with
    | some seen => unexpired seen life now
    | none => false
  if reusable = true then .reuse
  else if offline = true then .miss
  else .fetch

/-- A copy is reused exactly when it exists and has not expired. -/
theorem reuse_iff_unexpired (offline : Bool) (stored : Option Int) (life : Life) (now : Int) :
    action offline stored life now = .reuse ↔
      ∃ seen, stored = some seen ∧ unexpired seen life now = true := by
  unfold action
  rcases stored with _ | seen <;> cases offline <;> simp <;> split <;> simp_all

/-- Under a timed lifetime the boundary is the citation's: fresh up to and
including `ttl` seconds. -/
theorem unexpired_token (seen ttl now : Int) :
    unexpired seen (.token ttl) now = true ↔ now - seen ≤ ttl := by
  simp [unexpired, expired]

/-- The default lifetime has the same boundary as the token's. -/
theorem unexpired_default (seen ttl now : Int) :
    unexpired seen (.default ttl) now = true ↔ now - seen ≤ ttl := by
  simp [unexpired, expired]

/-- Offline, a seed is never fetched. -/
theorem offline_never_fetches (stored : Option Int) (life : Life) (now : Int) :
    action true stored life now ≠ .fetch := by
  unfold action
  dsimp only
  by_cases h : (match stored with | some seen => unexpired seen life now | none => false) = true
  · simp [h]
  · simp [h]

/-- The time a seed reports. -/
def seen (act : Action) (stored : Option Int) (now : Int) : Option Int :=
  match act with
  | .reuse => stored
  | .fetch => some now
  | .miss => none

/-- A reused copy reports the time it was fetched, never the run's clock. -/
theorem reuse_keeps_seen (offline : Bool) (stored : Option Int) (life : Life) (now s : Int)
    (h : action offline stored life now = .reuse) (hs : stored = some s) :
    seen (action offline stored life now) stored now = some s := by
  rw [h, hs]; rfl

/-- A reuse names a time a stored copy had, and a fetch the run's clock. -/
theorem seen_of_action (offline : Bool) (stored : Option Int) (life : Life) (now : Int) :
    (action offline stored life now = .reuse → seen (action offline stored life now) stored now = stored) ∧
    (action offline stored life now = .fetch → seen (action offline stored life now) stored now = some now) := by
  constructor <;> intro h <;> rw [h] <;> rfl

/-- What the path a body would be written to holds, against the fetched digest. -/
inductive Held where
  | absent | same | other
  deriving DecidableEq

/-- What to do with the path. -/
inductive Publish where
  | write | keep | conflict
  deriving DecidableEq

/-- Create new only. -/
def publish (held : Held) : Publish :=
  match held with
  | .absent => .write
  | .same => .keep
  | .other => .conflict

/-- Create new only: write exactly to an absent path, keep the same bytes,
refuse other bytes without writing. -/
theorem publish_never_replaces (held : Held) :
    (publish held = .write ↔ held = .absent) ∧
    (publish held = .keep ↔ held = .same) ∧
    (publish held = .conflict ↔ held = .other) := by
  cases held <;> simp [publish]

/-- How one seed ended. -/
inductive Outcome where
  | kept | reused | confirmed | withheld | unavailable | denied | gone | notExamined | error
  deriving DecidableEq

/-- A fetched body's outcome. -/
def stored (recordSame : Bool) (held : Held) : Outcome :=
  if recordSame = false then .error
  else match publish held with
    | .write => .kept
    | .keep => .kept
    | .conflict => .error

/-- An item reads kept only when its record names the digest fetched and the
path holds those bytes or is written with them: never over other bytes. -/
theorem kept_names_fetched (recordSame : Bool) (held : Held) :
    stored recordSame held = .kept ↔ recordSame = true ∧ held ≠ .other := by
  cases recordSame <;> cases held <;> simp [stored, publish]

/-- The pin rule of `store::pinned` as far as a crawl needs it: a citation
reads fresh when the commit is anchored and the path holds the cited bytes. -/
def readsFresh (anchored atCited : Bool) : Bool := anchored && atCited

/-- A kept item whose snapshot is recorded (`store::snapshot` records only
with an anchored commit and the cited bytes at the pin) has a citation that
reads fresh, and the digest at the pin is the digest fetched. -/
theorem cite_resolves_to_fetched (recordSame : Bool) (held : Held) (anchored atCited : Bool)
    (hk : stored recordSame held = .kept) (hrec : anchored = true ∧ atCited = true) :
    readsFresh anchored atCited = true ∧ recordSame = true ∧ held ≠ .other := by
  obtain ⟨h1, h2⟩ := hrec
  subst h1; subst h2
  exact ⟨rfl, (kept_names_fetched recordSame held).mp hk⟩

/-- How a run ended. -/
inductive Exit where
  | whole | incomplete | error
  deriving DecidableEq

/-- One more seed folded into the run's exit. -/
def worse (acc : Exit) (o : Outcome) : Exit :=
  match acc with
  | .error => .error
  | _ => match o with
    | .error => .error
    | .kept => acc
    | .reused => acc
    | .confirmed => acc
    | _ => .incomplete

/-- The run's exit. -/
def exit (l : List Outcome) : Exit := l.foldl worse .whole

/-- Folding one outcome stays whole only from whole, on a kept, reused or confirmed one. -/
theorem worse_whole (acc : Exit) (o : Outcome) :
    worse acc o = .whole ↔ acc = .whole ∧ (o = .kept ∨ o = .reused ∨ o = .confirmed) := by
  cases acc <;> cases o <;> simp [worse]

/-- Folding one outcome is an error exactly when either was. -/
theorem worse_error (acc : Exit) (o : Outcome) :
    worse acc o = .error ↔ acc = .error ∨ o = .error := by
  cases acc <;> cases o <;> simp [worse]

/-- Folding a list from any start is whole exactly when the start is and every seed is kept, reused or confirmed. -/
theorem fold_whole (l : List Outcome) (acc : Exit) :
    l.foldl worse acc = .whole ↔ acc = .whole ∧ ∀ o ∈ l, o = .kept ∨ o = .reused ∨ o = .confirmed := by
  induction l generalizing acc with
  | nil => simp
  | cons x t ih =>
    rw [List.foldl_cons, ih, worse_whole]
    simp only [List.mem_cons, forall_eq_or_imp]
    constructor
    · rintro ⟨⟨a, b⟩, c⟩; exact ⟨a, b, c⟩
    · rintro ⟨a, b, c⟩; exact ⟨⟨a, b⟩, c⟩

/-- Folding a list from any start is an error exactly when the start is or some seed is. -/
theorem fold_error (l : List Outcome) (acc : Exit) :
    l.foldl worse acc = .error ↔ acc = .error ∨ ∃ o ∈ l, o = .error := by
  induction l generalizing acc with
  | nil => simp
  | cons x t ih =>
    rw [List.foldl_cons, ih, worse_error]
    simp only [List.mem_cons, exists_eq_or_imp]
    constructor
    · rintro ((a | b) | c)
      · exact Or.inl a
      · exact Or.inr (Or.inl b)
      · exact Or.inr (Or.inr c)
    · rintro (a | b | c)
      · exact Or.inl (Or.inl a)
      · exact Or.inl (Or.inr b)
      · exact Or.inr c

/-- A run ends whole exactly when every seed was kept, reused or confirmed. -/
theorem exit_zero_iff_whole (l : List Outcome) :
    exit l = .whole ↔ ∀ o ∈ l, o = .kept ∨ o = .reused ∨ o = .confirmed := by
  unfold exit
  rw [fold_whole]; simp

/-- A run ends in error exactly when some seed did. -/
theorem exit_error_iff (l : List Outcome) :
    exit l = .error ↔ ∃ o ∈ l, o = .error := by
  unfold exit
  rw [fold_error]; simp

/-- What an origin's `robots.txt` said about a seed's path. -/
inductive Robots where
  | allows | forbids | missing | failed
  deriving DecidableEq

/-- Whether a fetch may go ahead: none to go, or the outcome the seed ends
with unfetched. -/
def robots (r : Robots) : Option Outcome :=
  match r with
  | .allows => none
  | .missing => none
  | .forbids => some .denied
  | .failed => some .unavailable

/-- A fetch goes ahead exactly when robots.txt allows the path or there is none. -/
theorem robots_go_iff (r : Robots) : robots r = none ↔ r = .allows ∨ r = .missing := by
  cases r <;> simp [robots]

/-- A seed stopped by robots.txt is never kept or reused. -/
theorem robots_stop_unfetched (r : Robots) (o : Outcome) (h : robots r = some o) :
    o ≠ .kept ∧ o ≠ .reused := by
  cases r <;> simp [robots] at h <;> subst h <;> simp

/-- A seed stopped by robots.txt makes a whole run incomplete, never whole. -/
theorem robots_stop_incomplete (r : Robots) (o : Outcome) (h : robots r = some o) :
    worse .whole o = .incomplete := by
  cases r <;> simp [robots] at h <;> subst h <;> rfl

/-- Follow a redirect only to a listed origin, within the hop budget. -/
def follow (listed : Bool) (hops max : Nat) : Bool := listed && decide (hops < max)

/-- A redirect is followed exactly when its origin is listed and a hop remains. -/
theorem follow_iff (listed : Bool) (hops max : Nat) :
    follow listed hops max = true ↔ listed = true ∧ hops < max := by
  simp [follow]

/-- A followed redirect stays inside the budget: a chain of them ends. -/
theorem follow_bounded (listed : Bool) (hops max : Nat) (h : follow listed hops max = true) :
    hops + 1 ≤ max := by
  have := (follow_iff listed hops max).mp h
  omega

/-- A body is kept up to the cap. -/
def within (len cap : Nat) : Bool := decide (len ≤ cap)

/-- A body is within the cap exactly when its length is at most the cap. -/
theorem within_iff (len cap : Nat) : within len cap = true ↔ len ≤ cap := by
  simp [within]

/-! ## The crawl border (#1619, docs/rfcs/2026-12-26-crawl-border.md) -/

/-- The item was read from its source, or a stored copy stands for it. -/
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

/-- One row of a report with what the check read about it. -/
structure Item where
  key : Nat
  outcome : Outcome
  /-- A committed record beside the file names the row's digest and key. -/
  named : Bool
  /-- The committed file's bytes hash to that digest. -/
  bytes : Bool
  /-- The row's time is a record's time, is not after the check's clock, and
  for a fetch or a confirmation lies inside the run. -/
  dated : Bool
  /-- At the check's clock the copy is within the lifetime the KB declares
  for its kind (`Calculus.Crawl.unexpired`). -/
  fresh : Bool
  /-- The locator and the record hold nothing a record may never hold. -/
  bare : Bool

/-- A row says nothing the store does not bear out. -/
def sound (i : Item) : Bool :=
  i.bare && (!copies i.outcome || (i.named && i.bytes && i.dated))

/-- A row counts toward a whole report: examined, a copy only while fresh,
a withheld body only where the gate allows one. -/
def counts (may : Bool) (i : Item) : Bool :=
  examined i.outcome && (!copies i.outcome || i.fresh) && (decide (i.outcome ≠ .withheld) || may)

/-- Some key occurs twice. -/
def dups : List Nat → Bool
  | [] => false
  | k :: t => t.contains k || dups t

/-- Why the run ended. -/
inductive Stop where
  | done | budget | cut
  deriving DecidableEq

/-- What a report amounts to. -/
inductive Verdict where
  | whole | incomplete | gone | violated | error
  deriving DecidableEq

/-- A report as the check holds it. -/
structure Report where
  /-- The keys the gate owes, from the list the gate binds. Not the tool's. -/
  owed : List Nat
  /-- The gate allows a withheld body. Not the tool's. -/
  may : Bool
  items : List Item
  /-- How many keys the run knew of and did not take up. -/
  left : Nat
  stop : Stop
  /-- Findings the tool says must fail. -/
  blocking : Nat
  /-- The verdict the tool wrote. -/
  claimed : Verdict
  /-- The report is the one the check was to read: every name in its folder
  begins with a time, and the chosen report's `started` is its name's. -/
  titled : Bool

/-- A row is unsound or in error, or a key has two rows. -/
def broken (r : Report) : Bool :=
  dups (r.items.map (·.key)) || r.items.any (fun i => !sound i || decide (i.outcome = .error))

/-- Some source said the item is not there. -/
def anyGone (r : Report) : Bool := r.items.any (fun i => decide (i.outcome = .gone))

/-- The run ended by itself and left nothing; the owed list is not empty and
each of its keys has a row; every row counts. -/
def complete (r : Report) : Bool :=
  decide (r.stop = .done) && decide (r.left = 0) && !r.owed.isEmpty &&
  r.owed.all (fun k => r.items.any (fun i => decide (i.key = k))) &&
  r.items.all (counts r.may)

/-- The verdict, from the list, the report and the store, never from the claim. -/
def derive (r : Report) : Verdict :=
  if !r.titled then .error
  else if broken r then .error
  else if 0 < r.blocking then .violated
  else if anyGone r then .gone
  else if complete r then .whole
  else .incomplete

/-- What a gate reads. -/
inductive Gate where
  | pass | unknown | fail
  deriving DecidableEq

/-- A gate passes only a whole report that also says it is whole. A source
that is gone fails: a second run changes nothing. -/
def gate (r : Report) : Gate :=
  match derive r with
  | .error => .fail
  | .violated => .fail
  | .gone => .fail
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

/-- A row counts exactly when it was examined, its copy if it says one is
fresh, and a withheld body is allowed. -/
theorem counts_iff (may : Bool) (i : Item) :
    counts may i = true ↔
      examined i.outcome = true ∧ (copies i.outcome = true → i.fresh = true) ∧
      (i.outcome = .withheld → may = true) := by
  unfold counts
  cases i.outcome <;> cases i.fresh <;> cases may <;> simp [examined, copies]

/-- A counting row is neither in error nor gone. -/
theorem counts_not_error_gone (may : Bool) (i : Item) (h : counts may i = true) :
    i.outcome ≠ .error ∧ i.outcome ≠ .gone := by
  have he := ((counts_iff may i).mp h).1
  cases ho : i.outcome <;> simp [ho, examined] at he <;> simp

/-- A report is unbroken exactly when no key repeats and every row is sound and not in error. -/
theorem not_broken_iff (r : Report) :
    broken r = false ↔
      dups (r.items.map (·.key)) = false ∧ ∀ i ∈ r.items, sound i = true ∧ i.outcome ≠ .error := by
  unfold broken
  constructor
  · intro h
    have h' := h
    rw [Bool.or_eq_false_iff] at h'
    refine ⟨h'.1, fun i hi => ?_⟩
    have hn : ¬ (r.items.any (fun i => !sound i || decide (i.outcome = .error)) = true) := by
      simp [h'.2]
    rw [List.any_eq_true] at hn
    have hi' : ¬ ((!sound i || decide (i.outcome = .error)) = true) := fun hx => hn ⟨i, hi, hx⟩
    cases hs : sound i <;> simp [hs] at hi' ⊢
    exact hi'
  · rintro ⟨hd, h⟩
    rw [Bool.or_eq_false_iff]
    refine ⟨hd, ?_⟩
    cases hb : r.items.any (fun i => !sound i || decide (i.outcome = .error))
    · rfl
    · rw [List.any_eq_true] at hb
      obtain ⟨i, hi, hx⟩ := hb
      obtain ⟨hs, he⟩ := h i hi
      simp [hs, he] at hx

/-- A report is complete exactly when it stopped cleanly, left nothing, owes at least one key, answers every owed key, and every row counts. -/
theorem complete_iff (r : Report) :
    complete r = true ↔
      r.stop = .done ∧ r.left = 0 ∧ r.owed ≠ [] ∧
      (∀ k ∈ r.owed, ∃ i ∈ r.items, i.key = k) ∧ ∀ i ∈ r.items, counts r.may i = true := by
  simp [complete, List.all_eq_true, List.any_eq_true, and_assoc]

/-- When every row counts, no row is gone. -/
theorem not_gone_of_counts (r : Report) (h : ∀ i ∈ r.items, counts r.may i = true) :
    anyGone r = false := by
  cases hg : anyGone r
  · rfl
  · unfold anyGone at hg
    rw [List.any_eq_true] at hg
    obtain ⟨i, hi, hx⟩ := hg
    have := (counts_not_error_gone r.may i (h i hi)).2
    simp [this] at hx

/-- A report is whole exactly when the run ended by itself and left nothing,
nothing must fail, the owed list is not empty and each of its keys has
exactly one row, and every row counts and is borne out by the store.
Law U: the universe is whole and every member holds. -/
theorem derive_whole_iff (r : Report) :
    derive r = .whole ↔
      r.titled = true ∧
      r.stop = .done ∧ r.left = 0 ∧ r.blocking = 0 ∧ r.owed ≠ [] ∧
      (∀ k ∈ r.owed, ∃ i ∈ r.items, i.key = k) ∧ dups (r.items.map (·.key)) = false ∧
      ∀ i ∈ r.items, counts r.may i = true ∧ sound i = true := by
  unfold derive
  constructor
  · intro h
    cases ht : r.titled
    · simp [ht] at h
    · simp only [ht] at h
      refine ⟨rfl, ?_⟩
      by_cases hb : broken r = true
      · simp [hb] at h
      · have hb' : broken r = false := by simpa using hb
        by_cases hf : 0 < r.blocking
        · simp [hb', hf] at h
        · by_cases hg : anyGone r = true
          · simp [hb', hf, hg] at h
          · by_cases hc : complete r = true
            · obtain ⟨h1, h2, h3, h4, h5⟩ := (complete_iff r).mp hc
              obtain ⟨hd, hs⟩ := (not_broken_iff r).mp hb'
              exact ⟨h1, h2, by omega, h3, h4, hd, fun i hi => ⟨h5 i hi, (hs i hi).1⟩⟩
            · simp [hb', hf, hg, hc] at h
  · rintro ⟨ht, h1, h2, h3, h4, h5, h6, h7⟩
    have hb : broken r = false :=
      (not_broken_iff r).mpr ⟨h6, fun i hi =>
        ⟨(h7 i hi).2, (counts_not_error_gone r.may i (h7 i hi).1).1⟩⟩
    have hg : anyGone r = false := not_gone_of_counts r fun i hi => (h7 i hi).1
    have hc : complete r = true :=
      (complete_iff r).mpr ⟨h1, h2, h4, h5, fun i hi => (h7 i hi).1⟩
    have hf : ¬ 0 < r.blocking := by omega
    simp [ht, hb, hf, hg, hc]

/-- A gate passes exactly a whole report that says it is whole. -/
theorem pass_iff (r : Report) :
    gate r = .pass ↔ r.claimed = .whole ∧ derive r = .whole := by
  unfold gate
  cases hd : derive r <;> simp

/-- A run that stopped on a budget, or was cut, is never a pass. -/
theorem stop_never_pass (r : Report) (h : r.stop ≠ .done) : gate r ≠ .pass := by
  intro hp
  exact h ((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.1

/-- A run that left something it knew of is never a pass. -/
theorem left_never_pass (r : Report) (h : r.left ≠ 0) : gate r ≠ .pass := by
  intro hp
  exact h ((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.2.1

/-- No list, or an empty one, is never a pass. -/
theorem empty_never_pass (r : Report) (h : r.owed = []) : gate r ≠ .pass := by
  intro hp
  exact ((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.2.2.2.1 h

/-- An owed key the report has no row for is never a pass: a report cannot
pass by leaving out what it failed on. -/
theorem owed_unanswered_never_pass (r : Report) (k : Nat) (hk : k ∈ r.owed)
    (h : ∀ i ∈ r.items, i.key ≠ k) : gate r ≠ .pass := by
  intro hp
  obtain ⟨i, hi, hkey⟩ := ((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.2.2.2.2.1 k hk
  exact h i hi hkey

/-- Nothing unexamined is reported clean. -/
theorem unexamined_never_pass (r : Report) (i : Item) (hi : i ∈ r.items)
    (h : examined i.outcome = false) : gate r ≠ .pass := by
  intro hp
  have hc := (((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.2.2.2.2.2.2 i hi).1
  have := ((counts_iff r.may i).mp hc).1
  simp [h] at this

/-- Reuse only while fresh: a copy past the KB's lifetime at the check's
clock is never a pass, whatever the row calls it. -/
theorem stale_never_pass (r : Report) (i : Item) (hi : i ∈ r.items)
    (hc : copies i.outcome = true) (h : i.fresh = false) : gate r ≠ .pass := by
  intro hp
  have hx := (((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.2.2.2.2.2.2 i hi).1
  have := ((counts_iff r.may i).mp hx).2.1 hc
  simp [h] at this

/-- A withheld body passes only where the gate allows one. -/
theorem withheld_needs_leave (r : Report) (i : Item) (hi : i ∈ r.items)
    (hw : i.outcome = .withheld) (h : r.may = false) : gate r ≠ .pass := by
  intro hp
  have hx := (((derive_whole_iff r).mp ((pass_iff r).mp hp).2).2.2.2.2.2.2.2 i hi).1
  have := ((counts_iff r.may i).mp hx).2.2 hw
  simp [h] at this

/-- A gate fails exactly when the report is not the one to read, a row is
unsound or in error or doubled, a finding must fail, or a source is gone. -/
theorem fail_iff (r : Report) :
    gate r = .fail ↔
      r.titled = false ∨ broken r = true ∨ 0 < r.blocking ∨ anyGone r = true := by
  unfold gate derive
  cases ht : r.titled
  · simp
  · by_cases hb : broken r = true
    · simp [hb]
    · have hb' : broken r = false := by simpa using hb
      by_cases hf : 0 < r.blocking
      · simp [hb', hf]
      · by_cases hg : anyGone r = true
        · simp [hb', hf, hg]
        · by_cases hc : complete r = true
          · by_cases hw : r.claimed = .whole <;> simp [hb', hf, hg, hc, hw]
          · simp [hb', hf, hg, hc]

/-- A report under another name is never read as the newest: a folder that
holds a name of another form, or a report whose `started` is not its
name's, fails the gate, whatever the report says. -/
theorem mistitled_fails (r : Report) (h : r.titled = false) : gate r = .fail :=
  (fail_iff r).mpr (Or.inl h)

/-- A finding is never lost: with one that must fail, the gate fails. -/
theorem finding_never_lost (r : Report) (h : 0 < r.blocking) : gate r = .fail :=
  (fail_iff r).mpr (Or.inr (Or.inr (Or.inl h)))

/-- A source that is gone fails the gate. -/
theorem gone_fails (r : Report) (i : Item) (hi : i ∈ r.items) (h : i.outcome = .gone) :
    gate r = .fail := by
  refine (fail_iff r).mpr (Or.inr (Or.inr (Or.inr ?_)))
  unfold anyGone
  rw [List.any_eq_true]
  exact ⟨i, hi, by simp [h]⟩

/-- A copy the store does not bear out fails the gate. -/
theorem unsound_fails (r : Report) (i : Item) (hi : i ∈ r.items) (h : sound i = false) :
    gate r = .fail := by
  refine (fail_iff r).mpr (Or.inr (Or.inl ?_))
  unfold broken
  rw [Bool.or_eq_true]
  refine Or.inr ?_
  rw [List.any_eq_true]
  exact ⟨i, hi, by simp [h]⟩

/-- Two rows for one key fail the gate. -/
theorem dup_fails (r : Report) (h : dups (r.items.map (·.key)) = true) : gate r = .fail := by
  refine (fail_iff r).mpr (Or.inr (Or.inl ?_))
  unfold broken
  simp [h]

/-- A snapshot is what its digest says: a row that says a copy is stored is
sound only when a record names its digest, the bytes hash to it, and its
time is a record's and not after the clock. -/
theorem copy_is_its_digest (i : Item) (hs : sound i = true) (hc : copies i.outcome = true) :
    i.named = true ∧ i.bytes = true ∧ i.dated = true := by
  unfold sound at hs
  simp [hc] at hs
  exact ⟨hs.2.1.1, hs.2.1.2, hs.2.2⟩

/-- A locator or record that holds what it may never hold is unsound. -/
theorem laden_is_unsound (i : Item) (h : i.bare = false) : sound i = false := by
  simp [sound, h]

/-- The tool's word cannot change the verdict. -/
theorem derive_ignores_claim (r : Report) (c : Verdict) :
    derive { r with claimed := c } = derive r := rfl

/-- The tool's word cannot raise the gate. -/
theorem claim_cannot_raise (r : Report) (c : Verdict)
    (h : gate { r with claimed := c } = .pass) : gate { r with claimed := .whole } = .pass := by
  have hd := ((pass_iff _).mp h).2
  rw [derive_ignores_claim] at hd
  exact (pass_iff _).mpr ⟨rfl, by rw [derive_ignores_claim]; exact hd⟩

/-! ## A stored copy the source was asked about again (#1619) -/

/-- What the source answered about a copy already stored. -/
inductive Contact where
  | none
  | notModified (same : Bool)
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

/-- A copy the source was not asked about keeps the time it was fetched. -/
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

/-- The time the row of this run reports. -/
def rowSeen (stored : Int) (c : Contact) (now : Int) : Option Int :=
  match c with
  | .none => some stored
  | .notModified true => some now
  | .notModified false => none
  | .body _ => some now

/-- A row reports the run's clock exactly when the source answered with a
body or confirmed; `seenAfter` is about the old copy, which a new body
leaves at its own time. -/
theorem row_now_iff (stored now : Int) (c : Contact) (h : stored ≠ now) :
    rowSeen stored c now = some now ↔ after c = .kept ∨ after c = .confirmed := by
  cases c with
  | none => simp [rowSeen, after, h]
  | notModified s => cases s <;> simp [rowSeen, after]
  | body s => cases s <;> simp [rowSeen, after]

/-- A confirmed copy is examined, and says a copy is stored. -/
theorem confirmed_is_examined : examined .confirmed = true ∧ copies .confirmed = true := by
  simp [examined, copies]

/-- A withheld body is examined and says no copy is stored. -/
theorem withheld_has_no_copy : examined .withheld = true ∧ copies .withheld = false := by
  simp [examined, copies]

/-- A stored copy's freshness flag in `Item` is `unexpired` at the check's
clock and the KB's declared lifetime. -/
theorem copy_fresh_iff_unexpired (i : Item) (seen now : Int) (life : Life)
    (hf : i.fresh = unexpired seen life now) :
    i.fresh = true ↔ unexpired seen life now = true := by
  rw [hf]

end Calculus.Crawl
