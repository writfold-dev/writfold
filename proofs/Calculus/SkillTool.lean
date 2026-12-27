import Calculus.ReadTool
/-!
# Looking up a declared skill (#1734)

This is the reading form only. A plan template in the response is data,
not permission to splice it. Today's host may also run `kb plan use`
(#1487); that effect is not a look and is not covered by this definition.
-/
namespace Calculus.Look
open Calculus.Term

/-- A look preserves a projection of the world if the performer and the
refusal note do. The ledger itself need not be preserved. -/
theorem keeps {Q Other Answer Shown W Value : Type}
    {m : Model (sig Q Other Answer Shown) W} {g q fallback w ds r v}
    (project : W → Value)
    (perform : ∀ a u, m.can (.inl q) u a → project (m.apply (.inl q) a u) = project u)
    (note : ∀ u, project (m.note (.inl q) u) = project u)
    (h : Drives m g (next q) fallback 2 [] w ds r v) : project v = project w := by
  have run := drives_iff_runs.mp h
  change Runs m g (.call (.inl q) Term.ret) w ds r v at run
  cases run with
  | ran _ _ can tail => cases tail; exact perform _ _ can
  | refused _ tail => cases tail; exact note _

end Calculus.Look

namespace Calculus.SkillTool
open Calculus.Term

inductive Shown where
  | loaded (text digest : String) (template : Option String)
  | refused (why : String)

/-- Look up the declared ID, returning the text and digest or the refusal. -/
def next {Other Answer : Type} (id : String) :
    List Shown → Step (Look.sig String Other Answer Shown) := Look.next id

variable {Other Answer W : Type} {m : Model (Look.sig String Other Answer Shown) W}
  {g : String ⊕ Other → Bool} {id : String} {fallback r : Shown} {w v : W}
  {ds : List (Did (Look.sig String Other Answer Shown) W)}

/-- The one line is the requested skill, even when the response names a plan. -/
theorem lookup_exact (h : Drives m g (next id) fallback 2 [] w ds r v) :
    ∃ ran, ds = [⟨.inl id, r, ran, w⟩] := Look.one_line h

/-- Under the look-only contract neither success nor refusal changes the
plan. A performer that splices the template cannot assume this premise. -/
theorem keeps_plan {PlanState : Type} (plan : W → PlanState)
    (perform : ∀ a u, m.can (.inl id) u a → plan (m.apply (.inl id) a u) = plan u)
    (note : ∀ u, plan (m.note (.inl id) u) = plan u)
    (h : Drives m g (next id) fallback 2 [] w ds r v) : plan v = plan w :=
  Look.keeps plan perform note h

end Calculus.SkillTool
