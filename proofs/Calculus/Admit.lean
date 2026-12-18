import Calculus.Read
/-!
# Admitting one call of any kind (#464, docs/rfcs/2026-12-18-harness-direction.md)

A direct read's admission (`Native.admit`) generalised to every call the
harness makes: the same six prerequisites and the same two closed Core
sites, then the project's own hooks, also closed. Hooks are asked after
Core and can only narrow what Core decided.
-/
namespace Calculus

variable {α : Type} [DecidableEq α]

/-- Admission of one call: prerequisites, Core's two closed sites, the
project's hooks under a closed posture, and an approval that discharges
only an `ask` for this exact call. -/
def admitCall (a : Native.Authority) (hooks : Basis) (call approval : Option α) : Decision :=
  match call with
  | none => .deny
  | some k =>
    if (Tri.all [a.live, a.decoded, a.granted, a.covered, a.contained, a.active]).admits then
      if Decision.join (Native.guards a) (Site.decide hooks .deny) = .ask ∧ approval = some k then .pass
      else Decision.join (Native.guards a) (Site.decide hooks .deny)
    else .deny

/-- A site passes under a closed posture: no rules, no match or a judged pass. -/
def Passing (b : Basis) : Prop := b = .noRules ∨ b = .noMatch ∨ b = .judged .pass

/-- Without an approval a call passes exactly when its prerequisites hold,
it is resolved, and every site passed: Core's delivery and rule sites and
the project's hooks. An undecided site never passes (`closed_pass_iff`). -/
theorem admit_closed (a : Native.Authority) (hooks : Basis) (call : Option α) :
    admitCall a hooks call none = .pass ↔
    a.live = .yes ∧ a.decoded = .yes ∧ a.granted = .yes ∧ a.covered = .yes ∧
    a.contained = .yes ∧ a.active = .yes ∧ call ≠ none ∧
    Passing a.delivery ∧ Passing a.rules ∧ Passing hooks := by
  have hd := closed_pass_iff a.delivery .deny (by decide)
  have hr := closed_pass_iff a.rules .deny (by decide)
  have hh := closed_pass_iff hooks .deny (by decide)
  cases call <;> simp only [admitCall, Native.guards, Tri.admits_iff, Tri.all] <;>
    (try split) <;> simp_all [Decision.join_eq_pass, Passing, Tri.and_eq_yes, and_assoc]

/-- A hook can only narrow: whatever passes with the project's hooks
passes on Core's sites alone, approval included. -/
theorem hooks_only_narrow (a : Native.Authority) (hooks : Basis) (call approval : Option α)
    (h : admitCall a hooks call approval = .pass) : Native.admit a call approval = .pass := by
  cases call with
  | none => simp [admitCall] at h
  | some k =>
    simp only [admitCall, Native.admit] at h ⊢
    split at h
    · rename_i hp
      simp only [hp, ite_true]
      generalize Native.guards a = g at h ⊢
      generalize Site.decide hooks .deny = o at h
      cases g <;> cases o <;> simp_all [Decision.join]
    · simp at h

/-- With no project hooks, admission is exactly a direct read's. -/
theorem admit_generalises_read (a : Native.Authority) (call approval : Option α) :
    admitCall a .noRules call approval = Native.admit a call approval := by
  have hj : ∀ g, Decision.join g (Site.decide .noRules .deny) = g := by intro g; cases g <;> rfl
  cases call <;> simp only [admitCall, Native.admit, hj]

end Calculus
