import Calculus.Approval
/-!
# Passing an approval answer on from outside a session's terminal (#1084,
docs/rfcs/2026-12-23-sitting-mail.md)

With no operator at a sitting's own terminal, an answer may arrive through
`approvals` (once only) or through the calling program (only for a short,
closed list of kinds that the operator's file names, once only). A refusal
is always taken. With no operator, a `session` answer is refused on every
path.

`Through.program` ("through the calling program") and `Through.approvals`
("in a terminal (approvals)") record the path that appended the line, not
a person.
-/
namespace Calculus.Relay

open Calculus.Approval (Answer)

inductive Kind where
  | change | network | web
  | folder | signIn | deliver | publish | commit | outside | owed | grant | wayOut
  deriving DecidableEq

inductive Through where
  | terminal | approvals | program
  deriving DecidableEq

inductive Why where
  | notListed | neverPassedOn | noSessionForm
  deriving DecidableEq

inductive Passed where
  | take
  | refuse (why : Why)
  deriving DecidableEq

def passes (kind : Kind) (verdict : Answer) (through : Through)
    (listed present : Bool) : Passed :=
  match verdict with
  | .refuse => .take
  | .session =>
    match through with
    | .terminal => if present then .take else .refuse .noSessionForm
    | .approvals => .refuse .noSessionForm
    | .program => .refuse .noSessionForm
  | .once =>
    match through with
    | .terminal => .take
    | .approvals => .take
    | .program =>
      match kind with
      | .change | .network | .web => if listed then .take else .refuse .notListed
      | .folder | .signIn | .deliver | .publish | .commit
      | .outside | .owed | .grant | .wayOut => .refuse .neverPassedOn

/-- A refusal is always taken, for every kind, path, listing and presence. -/
theorem no_always_taken (kind : Kind) (through : Through) (listed present : Bool) :
    passes kind .refuse through listed present = .take := rfl

/-- A yes through the calling program is taken only if the operator's file listed the kind. -/
theorem program_yes_needs_listed (kind : Kind) (verdict : Answer) (listed present : Bool)
    (yes : verdict = .once ∨ verdict = .session)
    (taken : passes kind verdict .program listed present = .take) :
    listed = true := by
  rcases yes with rfl | rfl
  · cases kind <;> cases listed <;> simp [passes] at taken ⊢
  · simp [passes] at taken

/-- A yes through the calling program is taken only for `change`, `network` or `web`. -/
theorem program_yes_closed (kind : Kind) (verdict : Answer) (listed present : Bool)
    (yes : verdict = .once ∨ verdict = .session)
    (taken : passes kind verdict .program listed present = .take) :
    kind = .change ∨ kind = .network ∨ kind = .web := by
  rcases yes with rfl | rfl
  · cases kind <;> cases listed <;> simp [passes] at taken ⊢
  · simp [passes] at taken

/-- For each of `folder`, `signIn`, `deliver`, `publish`, `commit`, `outside`,
`owed`, `grant` and `wayOut`, a yes through the calling program is refused even
when `listed` is true. -/
theorem never_passed_on (kind : Kind) (verdict : Answer) (present : Bool)
    (barred : kind = .folder ∨ kind = .signIn ∨ kind = .deliver ∨ kind = .publish ∨
      kind = .commit ∨ kind = .outside ∨ kind = .owed ∨ kind = .grant ∨ kind = .wayOut)
    (yes : verdict = .once ∨ verdict = .session) :
    passes kind verdict .program true present ≠ .take := by
  rcases yes with rfl | rfl
  · rcases barred with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> simp [passes]
  · simp [passes]

/-- With no operator, a `session` answer is refused on every path. -/
theorem absent_never_session (kind : Kind) (through : Through) (listed : Bool) :
    passes kind .session through listed false = .refuse .noSessionForm := by
  cases through <;> rfl

/-- Through the session's own terminal with an operator present, `passes` takes every verdict unchanged. -/
theorem terminal_unchanged (kind : Kind) (verdict : Answer) (listed : Bool) :
    passes kind verdict .terminal listed true = .take := by
  cases verdict <;> rfl

/-- Through `approvals`, `once` and `refuse` are taken for every kind and `session` is refused. -/
theorem approvals_once (kind : Kind) (verdict : Answer) (listed present : Bool) :
    passes kind verdict .approvals listed present = .take ↔
      verdict = .once ∨ verdict = .refuse := by
  cases verdict <;> simp [passes]

end Calculus.Relay
