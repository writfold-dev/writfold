import Calculus.Word
/-!
# What an agent may do, and what a subagent inherits (#478,
docs/rfcs/2026-12-18-harness-effect-kernels.md)

A grant set says, for each kind of effect, whether an agent holds it. A
child's grants are the meet of what its spawn asked for and what its parent
holds, so no descendant, at any depth, holds an effect an ancestor lacks.
-/
namespace Calculus.Grants

/-- One kind of effect a call can have. -/
inductive Effect where
  | read | write | shell | network | kb | skill | spawn | mail | deliver | publish
  deriving DecidableEq

/-- The effects an agent holds. -/
abbrev Grants := Effect → Bool

/-- What both allow. -/
def meet (asked parent : Grants) : Grants := fun e => asked e && parent e

/-- A child's grants, or none when the parent may not spawn. -/
def child (parent asked : Grants) : Option Grants :=
  if parent .spawn then some (meet asked parent) else none

/-- The meet allows an effect exactly when both sides do. -/
theorem meet_exact (asked parent : Grants) (e : Effect) :
    meet asked parent e = true ↔ asked e = true ∧ parent e = true := by
  simp [meet]

/-- Whatever a child is allowed, its parent is allowed. -/
theorem grants_narrow (parent asked c : Grants) (h : child parent asked = some c) (e : Effect)
    (he : c e = true) : parent e = true := by
  unfold child at h
  split at h
  · cases h; exact ((meet_exact _ _ _).mp he).2
  · cases h

/-- Whatever a child is allowed, it asked for. -/
theorem never_more_than_asked (parent asked c : Grants) (h : child parent asked = some c)
    (e : Effect) (he : c e = true) : asked e = true := by
  unfold child at h
  split at h
  · cases h; exact ((meet_exact _ _ _).mp he).1
  · cases h

/-- Only a parent allowed to spawn has a child. -/
theorem spawn_needs_spawn (parent asked c : Grants) (h : child parent asked = some c) :
    parent .spawn = true := by
  unfold child at h
  split at h
  · assumption
  · cases h

/-- A line of descent: each spawn's answer from the previous agent's grants. -/
def descend : Grants → List Grants → Option Grants
  | g, [] => some g
  | g, a :: rest => (child g a).bind (fun c => descend c rest)

/-- A descendant at any depth is allowed only what its first ancestor is. -/
theorem narrow_trans (root : Grants) (asks : List Grants) (d : Grants)
    (h : descend root asks = some d) (e : Effect) (he : d e = true) : root e = true := by
  induction asks generalizing root with
  | nil => simp [descend] at h; subst h; exact he
  | cons a rest ih =>
    simp only [descend, Option.bind_eq_some_iff] at h
    obtain ⟨c, hc, hd⟩ := h
    exact grants_narrow root a c hc e (ih c hd)

end Calculus.Grants
