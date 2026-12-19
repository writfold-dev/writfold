/-!
# Attempts at a gate, counted outside the process (#456)

Core writes an attempt line before it runs a gate, tagged with the call and
naming the receipt it will file, and closes it with the filing. A session
killed between the gate's receipt and its own record of completion leaves a
call the journal can only call uncertain. Reconciling names the receipt of
the one attempt tagged with that call, when it exists and every ledger line
could be read, and otherwise leaves the call uncertain; the operator can close an
attempt by hand, as the one filing found or as failed. Nothing here runs a
gate: no outcome is a dispatch.
-/
namespace Calculus.Attempt

/-- What the ledger says of the receipt of an uncertain gate call. -/
inductive Named where
  | one | nothing | several
  deriving DecidableEq

/-- What the ledger says of one call: `candidates` the receipts that exist
among the attempts tagged with the call, `rivals` the ledger lines that
could not be read, any of which could be the call's own. -/
def found (candidates rivals : Nat) : Named :=
  if candidates = 0 then .nothing
  else if candidates = 1 ∧ rivals = 0 then .one
  else .several

/-- A filing is named only when exactly one candidate exists and no ledger
line is unreadable. -/
theorem found_exact (candidates rivals : Nat) :
    found candidates rivals = .one ↔ candidates = 1 ∧ rivals = 0 := by
  unfold found
  by_cases h0 : candidates = 0 <;> by_cases h1 : candidates = 1 <;> by_cases h2 : rivals = 0 <;>
    simp_all

/-- An unreadable line, or any count but one, names nothing. -/
theorem found_never_guesses (candidates rivals : Nat) (h : ¬ (candidates = 1 ∧ rivals = 0)) :
    found candidates rivals ≠ .one := by
  unfold found
  by_cases h0 : candidates = 0 <;> by_cases h1 : candidates = 1 <;> by_cases h2 : rivals = 0 <;>
    simp_all

/-- How the operator closes an attempt that did not reconcile. -/
inductive Settle where
  | reconcile | abandon
  deriving DecidableEq

/-- What closing an attempt came to. -/
inductive Closed where
  | filed | failed | refused
  deriving DecidableEq

def close (settle : Settle) (candidates rivals : Nat) : Closed :=
  match settle with
  | .abandon => .failed
  | .reconcile => if candidates = 1 ∧ rivals = 0 then .filed else .refused

/-- Closing an attempt as a filing needs exactly one candidate and no rival. -/
theorem reconcile_needs_one (settle : Settle) (candidates rivals : Nat)
    (h : close settle candidates rivals = .filed) :
    settle = .reconcile ∧ candidates = 1 ∧ rivals = 0 := by
  cases settle
  · simp [close] at h
    exact ⟨rfl, h⟩
  · simp [close] at h

/-- Reconciling files exactly where `found` names one. -/
theorem reconcile_is_found (candidates rivals : Nat) :
    close .reconcile candidates rivals = .filed ↔ found candidates rivals = .one := by
  rw [found_exact]
  simp [close]

/-- Abandoning is recorded as failed, whatever was found. -/
theorem abandon_never_files (candidates rivals : Nat) : close .abandon candidates rivals = .failed := by
  simp [close]

/-- Whether the session may continue: `open` attempts without a filing or a
closing (a torn last line included), whether the ledger exists and how many
attempts it holds, the gate intents the journal records for the run and the
gate calls it says returned. -/
def mayContinue (open_ : Nat) (present : Bool) (attempts intents returned : Nat) : Bool :=
  if open_ > 0 then false
  else if present = false then decide (intents = 0)
  else decide (returned ≤ attempts)

/-- An open attempt blocks continuation, whatever else holds. -/
theorem open_blocks (open_ attempts intents returned : Nat) (present : Bool) (h : open_ > 0) :
    mayContinue open_ present attempts intents returned = false := by
  simp [mayContinue, h]

/-- A missing ledger blocks exactly when the journal recorded a gate intent:
a repo that predates the ledger is clean until a gate is called. -/
theorem missing_is_a_gap_only_with_intent (attempts intents returned : Nat) :
    mayContinue 0 false attempts intents returned = true ↔ intents = 0 := by
  simp [mayContinue]

/-- Continuing needs nothing open and a ledger that holds every gate call the
journal says returned (or no gate intent at all with no ledger). -/
theorem continue_needs_all (open_ attempts intents returned : Nat) (present : Bool)
    (h : mayContinue open_ present attempts intents returned = true) :
    open_ = 0 ∧ (present = true → returned ≤ attempts) ∧ (present = false → intents = 0) := by
  cases present <;> simp [mayContinue] at h ⊢ <;> omega

end Calculus.Attempt
