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
  | kept | reused | unavailable | denied | gone | notExamined | error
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
    | _ => .incomplete

/-- The run's exit. -/
def exit (l : List Outcome) : Exit := l.foldl worse .whole

/-- Folding one outcome stays whole only from whole, on a kept or reused one. -/
theorem worse_whole (acc : Exit) (o : Outcome) :
    worse acc o = .whole ↔ acc = .whole ∧ (o = .kept ∨ o = .reused) := by
  cases acc <;> cases o <;> simp [worse]

/-- Folding one outcome is an error exactly when either was. -/
theorem worse_error (acc : Exit) (o : Outcome) :
    worse acc o = .error ↔ acc = .error ∨ o = .error := by
  cases acc <;> cases o <;> simp [worse]

/-- Folding a list from any start is whole exactly when the start is and every seed is kept or reused. -/
theorem fold_whole (l : List Outcome) (acc : Exit) :
    l.foldl worse acc = .whole ↔ acc = .whole ∧ ∀ o ∈ l, o = .kept ∨ o = .reused := by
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

/-- A run ends whole exactly when every seed was kept or reused. -/
theorem exit_zero_iff_whole (l : List Outcome) :
    exit l = .whole ↔ ∀ o ∈ l, o = .kept ∨ o = .reused := by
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

end Calculus.Crawl
