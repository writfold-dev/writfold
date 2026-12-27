import Calculus.Term
import Calculus.Cover
/-!
# A reading tool as one request (#1734, #1743, #1744)

The input is already parsed. No performer, parser, permission or host
record is implemented here. The left summand is a look; even when other
operations exist, a reading tool has no continuation that can ask for one.
-/
namespace Calculus.Look
open Calculus.Term

/-- `Q` names a look. The other operations and the private answer are
parameters; the tool receives only the observation. -/
def sig (Q Other Answer Shown : Type) : Sig := ⟨Q ⊕ Other, Answer, Shown⟩

variable {Q Other Answer Shown W : Type}

/-- Ask once, then return exactly what was shown, including a refusal. -/
def next (q : Q) : List Shown → Step (sig Q Other Answer Shown)
  | [] => .ask (.inl q)
  | x :: _ => .done x

/-- The unfolded request stays within the singleton bound, independently
of what the judge or performer answers. -/
theorem bound (q : Q) (fallback : Shown) :
    Within (σ := sig Q Other Answer Shown) (· = .inl q) (unfold (next q) fallback 2 []) :=
  one_op_bound (σ := sig Q Other Answer Shown) (next := next q) (o := .inl q)
    rfl (fun x => ⟨x, rfl⟩) _ rfl

/-- Both paths through the driver have one line. Its observation is the
result; the answer and final world need not be reconstructible from it. -/
theorem one_line {m : Model (sig Q Other Answer Shown) W} {g q fallback w ds r v}
    (h : Drives m g (next q) fallback 2 [] w ds r v) :
    ∃ ran, ds = [⟨.inl q, r, ran, w⟩] := by
  have run := drives_iff_runs.mp h
  change Runs m g (.call (.inl q) Term.ret) w ds r v at run
  cases run with
  | ran _ _ _ tail => cases tail; exact ⟨true, rfl⟩
  | refused _ tail => cases tail; exact ⟨false, rfl⟩

end Calculus.Look

namespace Calculus.ReadTool
open Calculus.Term

/-- An address after resolution. Identical path strings in a revision
and in the work tree are different cells. -/
inductive Address where
  | tree (path : String)
  | revision (rev path : String)
  | record (id : String)
  | agent (number : Nat)
  | task (number : Nat)

structure Request where
  cell : Address
  lines : Option (Nat × Nat)
  plain : Bool

/-- The parsed selectors, including the range, travel together to the judge. -/
def next {Other Answer Shown : Type} (call : Request) :
    List Shown → Step (Look.sig Request Other Answer Shown) := Look.next call

/-- Every drive of `read` has exactly the requested address and selectors,
including on refusal. No second look or other operation occurs. -/
theorem read_exact {Other Answer Shown W : Type}
    {m : Model (Look.sig Request Other Answer Shown) W} {g call fallback w ds r v}
    (h : Drives m g (next call) fallback 2 [] w ds r v) :
    ∃ ran, ds = [⟨.inl call, r, ran, w⟩] := Look.one_line h

/-- Credit is for the named work-tree cell only. Coverage and recording
are the existing calculus, not a second rule for a whole view. -/
def sawTree (path : String) (cover : Cover.Cover) (recorded whole : Bool) : Address → Bool
  | .tree file => decide (file = path) && Cover.saw cover recorded whole
  | _ => false

/-- A look at a revision, even with whole coverage of that path, gives no
work-tree view. This says nothing about the host's address parser. -/
theorem revision_no_tree (rev file path : String) (cover : Cover.Cover) (recorded whole : Bool) :
    sawTree path cover recorded whole (.revision rev file) = false := rfl

/-- The matching tree file gets precisely its recorded coverage. -/
theorem same_tree (file : String) (cover : Cover.Cover) (recorded whole : Bool) :
    sawTree file cover recorded whole (.tree file) = Cover.saw cover recorded whole := by
  simp [sawTree]

end Calculus.ReadTool
