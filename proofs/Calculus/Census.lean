import Calculus.Listing
/-!
# The census of hook sites (#708)

A guard that did not run must not look like a guard that passed. A session's
marks imply other marks; an implied mark that nobody left is a hole. This is
law U over a listing (`owedOf`): the implied marks are the listing, the
present marks the cover. The universe is the sessions that left at least one
mark; a session in which no hook ran is declared out (nothing local can see
it; the self-test before the session is what covers it).
-/
namespace Calculus.Census

/-- What a mark is about. -/
inductive Kind where
  | site | pre | post
  deriving DecidableEq

/-- One mark a session left: a site, or a `pre` or `post` of one tool. -/
structure Mark where
  kind : Kind
  id : Nat
  deriving DecidableEq

/-- `session-start`. -/
def sessionStart : Mark := ⟨.site, 0⟩

/-- What one present mark implies besides the session start. -/
def impliedBy : Mark → Option Mark
  | ⟨.post, t⟩ => some ⟨.pre, t⟩
  | ⟨.site, 2⟩ => some ⟨.site, 1⟩
  | ⟨.site, 4⟩ => some ⟨.site, 3⟩
  | _ => none

/-- The marks the present ones imply (each as often as it is implied): the
session start when any mark is present, and what each present mark implies. -/
def implied (present : List Mark) : List Mark :=
  (if present = [] then [] else [sessionStart]) ++ present.filterMap impliedBy

/-- The holes: the implied marks no present mark covers, each once. -/
def holes (present : List Mark) : List Mark :=
  ((implied present).filter (· ∉ present)).eraseDups

/-- What the table implies of the first `i` present marks. -/
def impliedPrefix (present : List Mark) (i : Nat) : List Mark :=
  (present.take i).filterMap impliedBy

/-- The implied marks: the session start of a session with a mark, and what
the table says of a present mark. -/
theorem mem_implied (present : List Mark) (m : Mark) :
    m ∈ implied present ↔ (present ≠ [] ∧ m = sessionStart) ∨ m ∈ impliedPrefix present present.length := by
  simp only [implied, impliedPrefix, List.take_length, List.mem_append]
  by_cases h : present = []
  · simp [h]
  · simp [h]

/-- A mark is a hole exactly when it is implied and nobody left it. -/
theorem holes_mem_iff (present : List Mark) (m : Mark) :
    m ∈ holes present ↔ m ∈ implied present ∧ m ∉ present := by
  simp [holes, List.mem_eraseDups, List.mem_filter]

/-- The table implies nothing from an empty session, and every implied mark
is the session start of a session with a mark or is implied by a mark that
is present. -/
theorem implied_is_closed (present : List Mark) :
    implied [] = [] ∧ ∀ m ∈ implied present,
      (present ≠ [] ∧ m = sessionStart) ∨ ∃ p ∈ present, impliedBy p = some m := by
  refine ⟨by simp [implied], fun m hm => ?_⟩
  simp only [implied, List.mem_append, List.mem_filterMap] at hm
  rcases hm with h | ⟨p, hp, hpm⟩
  · by_cases hn : present = []
    · simp [hn] at h
    · simp only [hn, if_false, List.mem_singleton] at h
      exact Or.inl ⟨hn, h⟩
  · exact Or.inr ⟨p, hp, hpm⟩

/-- The holes are the remainder of the account of the implied marks:
no hole exactly when the listing is whole. -/
theorem holes_none_iff_whole (present : List Mark) :
    holes present = [] ↔ whole (owedOf (implied present) present) = true := by
  rw [owed_whole_iff]
  constructor
  · intro h m hm
    refine Classical.byContradiction fun hc => ?_
    have : m ∈ holes present := (holes_mem_iff present m).mpr ⟨hm, hc⟩
    simp [h] at this
  · intro h
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro m hm
    have := (holes_mem_iff present m).mp hm
    exact this.2 (h m this.1)

/-- How a caller names the session whose census it asks for. -/
inductive Session where
  | named | unnamed | noAgent
  deriving DecidableEq

/-- Whether the marks of the session were read. -/
inductive Looked where
  | no | failed | read
  deriving DecidableEq

/-- `sites.whole`: for a named session whose marks were read, met exactly when
the start mark is there and no mark is a hole; unmet otherwise; unknown when
the marks were not read whole or an agent's shell names no session; met, as
nothing was owed a site, when no agent host is here. -/
def wholeFact (s : Session) (marks : Looked) (started : Bool) (holes : Nat) : Tri :=
  match s with
  | .noAgent => .yes
  | .unnamed => .unknown
  | .named =>
    match marks with
    | .read => if started && holes == 0 then .yes else .no
    | .failed => .unknown
    | .no => .unknown

/-- For a named session whose marks were read, the fact is met exactly when
the start mark is present and the account of the implied marks is whole
(`owed_whole_iff`). -/
theorem whole_iff_no_hole (present : List Mark) :
    wholeFact .named .read (decide (sessionStart ∈ present)) (holes present).length = .yes ↔
      sessionStart ∈ present ∧ whole (owedOf (implied present) present) = true := by
  rw [← holes_none_iff_whole]
  unfold wholeFact
  by_cases hs : sessionStart ∈ present <;> by_cases hh : holes present = [] <;>
    simp [hs, hh, List.length_eq_zero_iff]

/-- A present hole is never met (unless no agent host is here). -/
theorem hole_never_whole (s : Session) (marks : Looked) (started : Bool) (holes : Nat)
    (hs : s ≠ .noAgent) (hh : 0 < holes) : wholeFact s marks started holes ≠ .yes := by
  cases s <;> cases marks <;> cases started <;>
    simp_all [wholeFact] <;> omega

/-- Marks without a session-start mark are never met. -/
theorem no_start_never_whole (s : Session) (marks : Looked) (holes : Nat)
    (hs : s ≠ .noAgent) : wholeFact s marks false holes ≠ .yes := by
  cases s <;> cases marks <;> simp_all [wholeFact]

/-- A session with marks and no start mark has a hole: the start is implied. -/
theorem no_start_is_a_hole (present : List Mark) (hp : present ≠ [])
    (hs : sessionStart ∉ present) : sessionStart ∈ holes present :=
  (holes_mem_iff present sessionStart).mpr ⟨(mem_implied present sessionStart).mpr (Or.inl ⟨hp, rfl⟩), hs⟩

/-- Marks that were not read whole give unknown, which no rule's requirement
admits; a hole is an absence, so it is not claimed from a partial read. -/
theorem unread_marks_unknown (started : Bool) (holes : Nat) (marks : Looked)
    (hm : marks ≠ .read) : wholeFact .named marks started holes = .unknown := by
  cases marks <;> simp_all [wholeFact]

/-- An agent's shell that names no session is never met. -/
theorem unnamed_never_whole (marks : Looked) (started : Bool) (holes : Nat) :
    wholeFact .unnamed marks started holes = .unknown := rfl

/-- The one permissive branch: with no session named and nothing saying an
agent host is here, nothing was owed a site, whatever else was given. -/
theorem no_agent_not_asked (marks : Looked) (started : Bool) (holes : Nat) :
    wholeFact .noAgent marks started holes = .yes := rfl

end Calculus.Census
