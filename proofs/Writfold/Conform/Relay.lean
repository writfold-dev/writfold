import Calculus.Relay
import Extracted.WritfoldCore.Native.Relay
import Writfold.Conform.Approval

/-!
# Passing an approval answer on from outside a session's terminal (#1084)

`native::relay::passes` implements `Calculus.Relay.passes` for every
request kind, verdict, arrival path, listing flag and presence flag.
`Through::Program` ("through the calling program") and `Through::Approvals`
("in a terminal (approvals)") record the path that appended the line, not
a person.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def relayKindOf : native.relay.Kind → Calculus.Relay.Kind
  | .Change => .change
  | .Network => .network
  | .Web => .web
  | .Folder => .folder
  | .SignIn => .signIn
  | .Deliver => .deliver
  | .Publish => .publish
  | .Commit => .commit
  | .Outside => .outside
  | .Owed => .owed
  | .Grant => .grant
  | .WayOut => .wayOut

def relayThroughOf : native.relay.Through → Calculus.Relay.Through
  | .Terminal => .terminal
  | .Approvals => .approvals
  | .Program => .program

def relayWhyOf : native.relay.Why → Calculus.Relay.Why
  | .NotListed => .notListed
  | .NeverPassedOn => .neverPassedOn
  | .NoSessionForm => .noSessionForm

def relayPassedOf : native.relay.Passed → Calculus.Relay.Passed
  | .Take => .take
  | .Refuse why => .refuse (relayWhyOf why)

/-- Whether an answer arriving via `through` is taken for a request of `kind`. -/
theorem relay_passes_implements (kind : native.relay.Kind) (verdict : native.approval.Answer)
    (through : native.relay.Through) (listed present : Bool) :
    native.relay.passes kind verdict through listed present ⦃ passed =>
      relayPassedOf passed =
        Calculus.Relay.passes (relayKindOf kind) (approvalAnswerOf verdict)
          (relayThroughOf through) listed present ⦄ := by
  cases verdict <;> cases through
  · cases kind <;> cases listed <;> cases present <;>
      simp [native.relay.passes, WP.spec_ok, relayPassedOf, relayWhyOf,
        relayKindOf, approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · cases kind <;> cases listed <;> cases present <;>
      simp [native.relay.passes, WP.spec_ok, relayPassedOf, relayWhyOf,
        relayKindOf, approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · cases kind <;> cases listed <;> cases present <;>
      simp [native.relay.passes, WP.spec_ok, relayPassedOf, relayWhyOf,
        relayKindOf, approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · cases present <;>
      simp [native.relay.passes, WP.spec_ok, relayPassedOf, relayWhyOf,
        approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · simp [native.relay.passes, WP.spec_ok, relayPassedOf, relayWhyOf,
      approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · simp [native.relay.passes, WP.spec_ok, relayPassedOf, relayWhyOf,
      approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · simp [native.relay.passes, WP.spec_ok, relayPassedOf,
      approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · simp [native.relay.passes, WP.spec_ok, relayPassedOf,
      approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]
  · simp [native.relay.passes, WP.spec_ok, relayPassedOf,
      approvalAnswerOf, relayThroughOf, Calculus.Relay.passes]

end Writfold.Core.Conform
