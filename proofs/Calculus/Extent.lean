import Calculus.Word
import Calculus.Account
/-!
# What a remembered event covered of its subject (law U at an event)

RFC 2026-12-04-read-extent (#371) and the cut of a shell subject (#387).
A remembered read is a witness of its subject at the bytes its line
recorded; how much of the subject it returned is an account of the
subject's lines, which only a requirement for the whole asks for. Reads in
the ledger's order make a chain. A shell line the ledger cut holds a last
command that ran past the cut: a prefix of a command, not a command.

In its own file, not `Site.lean` or `Account.lean`, so that the import
cones of the mutants over those files do not move (#362).
-/
namespace Calculus

/-- What a reporter said a read returned of its subject: an account of the
subject's lines (`judged` returned, `remainder` not returned), or no
account at all. -/
abbrev Coverage := Option (List Member)

/-- Law U at an event: a read covered its subject only over an account
with nothing left over. With no account it is not told. -/
def covered : Coverage → Tri
  | none => .unknown
  | some ms => if whole ms then .yes else .no

/-- A read covered its subject exactly when its reporter accounted for
every line. -/
theorem covered_yes_iff (c : Coverage) :
    covered c = .yes ↔ ∃ ms, c = some ms ∧ Member.remainder ∉ ms := by
  cases c with
  | none => simp [covered]
  | some ms =>
    constructor
    · intro hc
      refine ⟨ms, rfl, (whole_iff_no_remainder ms).mp ?_⟩
      cases h : whole ms
      · simp [covered, h] at hc
      · rfl
    · rintro ⟨ms', hs, hn⟩
      cases hs
      simp [covered, (whole_iff_no_remainder _).mpr hn]

/-- A read with no account of its extent is never whole. -/
theorem unaccounted_never_covered : covered none ≠ .yes := by
  simp [covered]

/-- A read that left a line out is not whole, whatever else it returned. -/
theorem part_never_covered {ms : List Member} (h : Member.remainder ∈ ms) :
    covered (some ms) = .no := by
  have hw : whole ms = false := by
    cases hw : whole ms
    · rfl
    · exact absurd h ((whole_iff_no_remainder ms).mp hw)
  simp [covered, hw]

/-- What a remembered read is a witness of. `same`: the subject has now
the bytes the line recorded (`unknown` when either could not be read). A
requirement that does not ask for the whole says nothing of the extent. -/
def witnessed (asksWhole : Bool) (same : Tri) (c : Coverage) : Tri :=
  if asksWhole then Tri.and same (covered c) else same

/-- Law S: the plain word is met by a read of any extent. -/
theorem plain_read_any_extent (same : Tri) (c : Coverage) :
    witnessed false same c = same := rfl

/-- A whole read needs the same bytes and an account with nothing left. -/
theorem whole_read_needs_account (same : Tri) (c : Coverage) :
    witnessed true same c = .yes ↔ same = .yes ∧ covered c = .yes := by
  simp only [witnessed, ↓reduceIte]
  exact Tri.and_eq_yes

/-- A subject that could not be read, then or now, is never witnessed. -/
theorem unread_never_witnessed (w : Bool) (c : Coverage) :
    witnessed w .unknown c ≠ .yes := by
  cases w
  · simp [witnessed]
  · intro h
    have := ((whole_read_needs_account .unknown c).mp h).1
    cases this

/-- Asking for the whole only withholds. -/
theorem asking_whole_only_withholds (same : Tri) (c : Coverage)
    (h : witnessed true same c = .yes) : witnessed false same c = .yes :=
  ((whole_read_needs_account same c).mp h).1

/-! ## Reads in order -/

/-- The lines one reported read returned: `returned` of them, from line
`first`. -/
structure Span where
  first : Nat
  returned : Nat
  deriving DecidableEq, Repr

/-- One read taken after a reach: it extends the reach to its last line
only when it starts at or before the line after it. -/
def Span.extend (r : Nat) (s : Span) : Nat :=
  if 1 ≤ s.first ∧ s.first ≤ r + 1 then max r (s.first + s.returned - 1) else r

/-- How far reads taken in order reach from line 1. A read that starts
past the line after the reach leaves a gap and adds nothing. -/
def reach (ss : List Span) : Nat :=
  ss.foldl Span.extend 0

/-- The account reads in order give of a subject of `total` lines. -/
def chained (total : Nat) (ss : List Span) : List Member :=
  Member.counts (min (reach ss) total) 0 (total - reach ss)

/-- A read never shortens the reach. -/
theorem reach_step_ge (r : Nat) (s : Span) : r ≤ Span.extend r s := by
  unfold Span.extend; split <;> omega

/-- A longer reach before a read is a longer reach after it. -/
theorem reach_step_mono {r r' : Nat} (h : r ≤ r') (s : Span) :
    Span.extend r s ≤ Span.extend r' s := by
  unfold Span.extend; split <;> split <;> omega

/-- A line past `r` that the reads reach from `r` was returned by one of them. -/
theorem reach_returned_from (r : Nat) (ss : List Span) (n : Nat) (h1 : 1 ≤ n) (hr : r < n)
    (hn : n ≤ ss.foldl Span.extend r) :
    ∃ s ∈ ss, s.first ≤ n ∧ n < s.first + s.returned := by
  induction ss generalizing r with
  | nil => simp at hn; omega
  | cons s rest ih =>
    simp only [List.foldl_cons] at hn
    by_cases hs : n ≤ Span.extend r s
    · refine ⟨s, List.mem_cons_self .., ?_⟩
      unfold Span.extend at hs
      split at hs <;> omega
    · obtain ⟨t, ht, h⟩ := ih (Span.extend r s) (by omega) hn
      exact ⟨t, List.mem_cons_of_mem _ ht, h⟩

/-- Soundness: every line the chain reaches was returned by one of its
reads. It holds for the reads in any order. -/
theorem reach_is_returned (ss : List Span) (n : Nat) (h1 : 1 ≤ n) (hn : n ≤ reach ss) :
    ∃ s ∈ ss, s.first ≤ n ∧ n < s.first + s.returned :=
  reach_returned_from 0 ss n h1 (by omega) hn

/-- Reads in order are whole exactly when they reach the last line. -/
theorem chained_whole_iff (total : Nat) (ss : List Span) :
    whole (chained total ss) = true ↔ total ≤ reach ss := by
  rw [chained, whole_counts]; omega

/-- A read that starts past the line after the reach adds nothing. -/
theorem gap_adds_nothing (ss : List Span) (s : Span) (h : reach ss + 1 < s.first) :
    reach (ss ++ [s]) = reach ss := by
  simp only [reach, List.foldl_append, List.foldl_cons, List.foldl_nil] at h ⊢
  generalize List.foldl Span.extend 0 ss = r at h ⊢
  unfold Span.extend
  split <;> omega

/-- Fewer reads from a shorter reach reach no further. -/
theorem reach_foldl_sublist {ss ts : List Span} (h : ss.Sublist ts) :
    ∀ {r r' : Nat}, r ≤ r' → ss.foldl Span.extend r ≤ ts.foldl Span.extend r' := by
  induction h with
  | slnil => intro r r' hr; simpa using hr
  | cons a _ ih =>
    intro r r' hr
    simp only [List.foldl_cons]
    exact ih (Nat.le_trans hr (reach_step_ge r' a))
  | cons_cons a _ ih =>
    intro r r' hr
    simp only [List.foldl_cons]
    exact ih (reach_step_mono hr a)

/-- Leaving a read out never reaches further: a gatherer that drops a
line of the ledger can only withhold. -/
theorem reach_sublist (ss ts : List Span) (h : ss.Sublist ts) : reach ss ≤ reach ts :=
  reach_foldl_sublist h (Nat.le_refl 0)

/-- One read is the chain of one: the rule of the first slice. -/
theorem chained_one (total : Nat) (s : Span) (h : s.returned ≤ total) :
    whole (chained total [s]) = true ↔ total = 0 ∨ (s.first = 1 ∧ s.returned = total) := by
  rw [chained_whole_iff]
  simp only [reach, List.foldl_cons, List.foldl_nil, Span.extend]
  split <;> omega

/-! ## A cut shell line (#387) -/

/-- The commands a remembered shell line may witness, as its reader found
them, in order. A line the ledger cut ran past its last command: what is
left of that command is a prefix of its words, not its words (a word cut
short, a `--help` cut to `--hel`), so it is not told. Every command before
it ended before the cut. -/
def toldCommands {α : Type} (cut : Bool) (cs : List α) : List α :=
  if cut then cs.dropLast else cs

/-- Law S at a cut line: a pattern is witnessed by a told command it
names. -/
def lineWitness {α : Type} (names : α → Bool) (cut : Bool) (cs : List α) : Bool :=
  (toldCommands cut cs).any names

/-- A line that was not cut is read as before. -/
theorem uncut_line_unchanged {α : Type} (names : α → Bool) (cs : List α) :
    lineWitness names false cs = cs.any names := rfl

/-- The last command of a cut line is never a witness, whatever its words. -/
theorem cut_last_never_witnesses {α : Type} (names : α → Bool) (cs : List α) (c : α) :
    lineWitness names true (cs ++ [c]) = cs.any names := by
  simp [lineWitness, toldCommands]

/-- Cutting a line only withholds. -/
theorem cut_only_withholds {α : Type} (names : α → Bool) (cs : List α)
    (h : lineWitness names true cs = true) : lineWitness names false cs = true := by
  simp only [lineWitness, toldCommands, ↓reduceIte, List.any_eq_true] at h ⊢
  obtain ⟨c, hc, hn⟩ := h
  exact ⟨c, List.dropLast_subset _ hc, hn⟩

/-- Soundness: when every command before the cut is a command of the whole
line (the reader agrees on the prefix), a cut line's witness is a witness
of the whole line. -/
theorem cut_witness_is_whole {α : Type} (names : α → Bool) (cs ws : List α)
    (h : ∀ c ∈ cs.dropLast, c ∈ ws) (hw : lineWitness names true cs = true) :
    ws.any names = true := by
  simp only [lineWitness, toldCommands, ↓reduceIte, List.any_eq_true] at hw ⊢
  obtain ⟨c, hc, hn⟩ := hw
  exact ⟨c, h c hc, hn⟩

end Calculus
