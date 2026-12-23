import Calculus.Word
/-!
# A call stopped while it ran (#972)

The operator stops a turn while a call runs. A call that could change
something may or may not have done so: it is uncertain. A call bound
read-only cannot have changed the tree, so it is not: only its output is
unknown.
-/
namespace Calculus.Stopped

/-- Whether a stopped call is uncertain: it could write, ran outside the
sandbox, or could change something beyond the machine. -/
def uncertain (write outside beyond : Bool) : Bool := write || outside || beyond

/-- A call bound read-only is never uncertain about the tree: uncertainty
then is only about what it reached beyond the machine. -/
theorem read_only_never_uncertain (beyond : Bool) : uncertain false false beyond = beyond := by
  simp [uncertain]

/-- A call that could write, or ran outside, is never taken for certain. -/
theorem could_change_is_uncertain (write outside beyond : Bool)
    (h : write = true ∨ outside = true) : uncertain write outside beyond = true := by
  rcases h with h | h <;> simp [uncertain, h]

end Calculus.Stopped
