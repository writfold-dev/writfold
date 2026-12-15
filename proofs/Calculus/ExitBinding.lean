import Calculus.Exits
/-!
# One requested exit, one pinned source (#429; laws R and P)

Identity keys are interned for the read. Zero and empty identity bytes are
invalid. The history supplies the expected boundary; the premise join supplies
`inputs`, with `some []` reserved for missing order, not an empty declaration.
-/
namespace Calculus

structure ExitBoundary (α : Type) where
  run : Nat
  parent : Nat
  round : Nat
  gate : Nat
  closure : Nat
  context : List α

structure ExitPin (α : Type) where
  reference : List α
  digest : Nat

structure ExitSplice (α : Type) where
  events : Nat
  items : Nat
  intact : Bool
  boundary : ExitBoundary α
  mechanical : Bool
  checked : Option Tri
  pin : ExitPin α
  repository : Nat
  scope : Nat
  definition : List α

structure ExitFiling (α : Type) where
  candidates : Nat
  intact : Bool
  retained : Bool
  run : Nat
  gate : Nat
  mechanical : Bool
  recordSubject : Bool
  crossRepoScope : Bool
  pin : ExitPin α
  repository : Nat
  scope : Nat
  definition : List α
  subject : List α
  inputs : Option (List α)
  outcome : Tri

variable {α : Type} [DecidableEq α]

/-- An actual body start in the requested history. -/
abbrev exitAt (w : ExitBoundary α) (e : ExitSplice α) (r : ExitFiling α) : Prop :=
  w.run ≠ 0 ∧ e.boundary.run = w.run ∧ r.run = w.run ∧
  w.parent ≠ 0 ∧ e.boundary.parent = w.parent ∧ 2 ≤ w.round ∧ e.boundary.round = w.round ∧
  w.gate ≠ 0 ∧ e.boundary.gate = w.gate ∧ r.gate = w.gate ∧
  w.closure ≠ 0 ∧ e.boundary.closure = w.closure

/-- Only a checked mechanical command on a repository subject. -/
abbrev exitChecked (e : ExitSplice α) (r : ExitFiling α) : Prop :=
  e.mechanical ∧ r.mechanical ∧ ¬r.recordSubject ∧ ¬r.crossRepoScope ∧ e.checked = some r.outcome

/-- The path and its content pin are independent requirements. -/
abbrev exitPinned (w : ExitBoundary α) (e : ExitSplice α) (r : ExitFiling α) : Prop :=
  e.repository ≠ 0 ∧ e.repository = r.repository ∧ e.scope ≠ 0 ∧ e.scope = r.scope ∧
  e.pin.digest ≠ 0 ∧ e.pin.digest = r.pin.digest ∧ r.subject ≠ [] ∧
  w.context ≠ [] ∧ w.context = e.boundary.context ∧
  e.definition ≠ [] ∧ e.definition = r.definition ∧
  e.pin.reference ≠ [] ∧ e.pin.reference = r.pin.reference

/-- Compare the other event's witness, not the result of reading its file. -/
def exitConsistent (pin : ExitPin α) : Option (ExitPin α) → Bool
  | none => true
  | some other => decide (pin.reference = other.reference → pin.digest = other.digest)

/-- Missing evidence is not a request to find a substitute. -/
def bindExit (want : Option (ExitBoundary α)) (e : ExitSplice α) (r : ExitFiling α)
    (peer : Option (ExitPin α)) : Option (ExitObservation α) :=
  match want, r.inputs with
  | some w, some inputs =>
    if e.events = 1 ∧ e.items = 1 ∧ r.candidates = 1 ∧ e.intact ∧ r.intact ∧ r.retained ∧
        exitAt w e r ∧ exitChecked e r ∧ exitPinned w e r ∧ exitConsistent e.pin peer then
      some ⟨e.boundary.round, e.boundary.context, e.pin.reference, r.subject, inputs,
        r.definition, r.outcome⟩
    else none
  | _, _ => none

/-- Exactly one intact event, gate item and filing, at the requested boundary,
with all pins, a consistent checked result and a valid premise join. -/
theorem exit_binding_exact (want : Option (ExitBoundary α)) (e : ExitSplice α)
    (r : ExitFiling α) (peer : Option (ExitPin α)) :
    (bindExit want e r peer).isSome = true ↔
      ∃ w, want = some w ∧ r.inputs.isSome = true ∧
        e.events = 1 ∧ e.items = 1 ∧ r.candidates = 1 ∧ e.intact ∧ r.intact ∧ r.retained ∧
        exitAt w e r ∧ exitChecked e r ∧ exitPinned w e r ∧ exitConsistent e.pin peer := by
  cases want <;> cases h : r.inputs <;> simp [bindExit, h]

/-- Each field belongs to this event or its own filing. In particular, a
missing order passes through as empty inputs without erasing the other fields. -/
theorem bound_exit_fields (want : Option (ExitBoundary α)) (e : ExitSplice α)
    (r : ExitFiling α) (peer : Option (ExitPin α)) (o : ExitObservation α)
    (h : bindExit want e r peer = some o) :
    o.round = e.boundary.round ∧ o.context = e.boundary.context ∧
    o.receipt = e.pin.reference ∧ o.subject = r.subject ∧ r.inputs = some o.inputs ∧
    o.definition = r.definition ∧ o.outcome = r.outcome := by
  unfold bindExit at h
  split at h <;> try contradiction
  split at h <;> try contradiction
  cases h; simp_all

/-- A conflicting pin disqualifies either reading of the reference, regardless
of which file is readable in the tree. -/
theorem conflicting_exit_pin (want : Option (ExitBoundary α)) (e : ExitSplice α)
    (r : ExitFiling α) (peer : ExitPin α) (same : e.pin.reference = peer.reference)
    (conflict : e.pin.digest ≠ peer.digest) : bindExit want e r (some peer) = none := by
  have h := exit_binding_exact want e r (some peer)
  simpa [exitConsistent, same, conflict] using h

/-- Comparison cannot bridge an unbound boundary. Reuse says exactly that
the events cite the same reference, not how often the command ran. -/
theorem bound_exit_pair (a b : Option (ExitBoundary α)) (e f : ExitSplice α)
    (r s : ExitFiling α) (c : ExitComparison)
    (h : compareExits (bindExit a e r (some f.pin)) (bindExit b f s (some e.pin)) = some c) :
    (bindExit a e r (some f.pin)).isSome ∧ (bindExit b f s (some e.pin)).isSome ∧
    f.boundary.round = e.boundary.round + 1 ∧ e.boundary.context = f.boundary.context ∧
    (c.reused = true ↔ e.pin.reference = f.pin.reference) := by
  obtain ⟨x, y, hx, hy, _, adj, _, ctx, _⟩ := (exit_pair_exact _ _).mp (by rw [h]; rfl)
  obtain ⟨xr, xc, xp, _⟩ := bound_exit_fields _ _ _ _ _ hx
  obtain ⟨yr, yc, yp, _⟩ := bound_exit_fields _ _ _ _ _ hy
  rw [hx, hy] at h ⊢
  simpa [← xr, ← yr, ← xc, ← yc, ← xp, ← yp, adj, ctx] using (exit_fields_exact _ _ _ h).1

end Calculus
