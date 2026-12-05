import Calculus.Account
/-!
# Defaults in view (#394; law U over the places a default can be closed)

Every opt-in key of a policy (`unclassified`, `takes`, `evidence`,
`close_requires`, …) was proved, when it landed, to change nothing while
absent (`default_unchanged`, `takes_all_unchanged`, …). Read the other way,
each such theorem states what gets through while the key is absent. These
say what "nothing is left open" means over the places a default can be
closed: a place that is open is the remainder of law U, a place that
soaks (judges and records, does not decide) is on the record, and "none
open" is a claim of absence, said only when every policy file was read.
-/
namespace Calculus

/-- How a policy stands at one place a default can be closed (a key of
the KB, or of one gate, checklist or mode). -/
inductive Stand where
  /-- Written with a value that withholds. -/
  | closed
  /-- Written, judging and recording, not deciding (`mode = "audit"`,
  `unclassified = "log"`, a stop rule's nudge). -/
  | soaking
  /-- Absent, or written with the value absence has. -/
  | open
  deriving DecidableEq, Repr

/-- The account of a policy's defaults. A soaking place is judged: it is on
the record and named. Only an open place is left over. -/
def Stand.member : Stand → Member
  | .closed => .judged
  | .soaking => .judged
  | .open => .remainder

/-- "Nothing is left open" holds exactly when no place stands open. An
instance of `whole_iff_no_remainder`. -/
theorem none_open_iff (ss : List Stand) :
    whole (ss.map Stand.member) = true ↔ Stand.open ∉ ss := by
  rw [whole_iff_no_remainder]
  simp only [List.mem_map, not_exists, not_and]
  constructor
  · intro h ho
    exact h _ ho rfl
  · intro h s hs he
    cases s <;> first | exact absurd hs h | cases he

/-- Whether some place is left open, over the places of the policy files
that were read (`read`: every one of them was). -/
def leftOpen (read : Bool) (ss : List Stand) : Tri :=
  search read (ss.contains .open)

/-- "None left open" (`left_open=0`) needs every policy file read: a file
that does not parse makes it unknown, never no. -/
theorem none_open_needs_read (read : Bool) (ss : List Stand)
    (h : leftOpen read ss = .no) : read = true :=
  absence_needs_whole _ _ h

/-- An open place is a witness whatever was not read. -/
theorem open_place_is_witness (read : Bool) (ss : List Stand)
    (h : Stand.open ∈ ss) : leftOpen read ss = .yes := by
  unfold leftOpen
  rw [search_yes_iff]
  simpa using h

/-- Over files that all read, "none left open" is exactly the whole account. -/
theorem none_open_read_iff (ss : List Stand) :
    leftOpen true ss = .no ↔ whole (ss.map Stand.member) = true := by
  rw [none_open_iff]
  unfold leftOpen search
  cases h : ss.contains .open <;> simp_all

end Calculus
