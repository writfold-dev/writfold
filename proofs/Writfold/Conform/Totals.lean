import Writfold.Conform.Attempt
import Writfold.Conform.Approval
import Writfold.Conform.Fleet
import Writfold.Conform.Crawl

/-!
# Totality of five linked kernels

A theorem of the shape `∀ args, f args ⦃ _ => True ⦄` (no hypothesis, `f`
applied to exactly its parameters, in order) says `f` never fails for every
input (tauten's `total`). The link theorems are stated over the calculus's
own argument shapes (a settle mapped through `settleOf`, split tuples, a
different parameter order), so each is restated here over the function's own
parameters and follows from its link theorem.
-/
open Aeneas Aeneas.Std Result
open writfold_core
namespace Writfold.Core.Conform

/-- `attempt::close` never fails. -/
theorem attempt_close_total (settle : native.attempt.Settle) (p : U64 × U64) :
    native.attempt.close settle p ⦃ _ => True ⦄ := by
  obtain ⟨c, r⟩ := p
  cases settle
  · exact WP.spec_mono (attempt_close_implements .reconcile c r) (fun _ _ => trivial)
  · exact WP.spec_mono (attempt_close_implements .abandon c r) (fun _ _ => trivial)

/-- `attempt::may_continue` never fails. -/
theorem attempt_may_continue_total (o : U64) (ledger : Bool × U64) (journal : U64 × U64) :
    native.attempt.may_continue o ledger journal ⦃ _ => True ⦄ := by
  obtain ⟨p, a⟩ := ledger
  obtain ⟨i, r⟩ := journal
  exact WP.spec_mono (attempt_may_continue_implements o a i r p) (fun _ _ => trivial)

/-- `approval::covers` never fails. -/
theorem approval_covers_total (granted : native.approval.Reach) (grantedLasting : Bool)
    (words : Slice U64) (call : native.approval.Reach) (lasting : Bool)
    (argv : Option (Slice U64)) :
    native.approval.covers granted grantedLasting words call lasting argv ⦃ _ => True ⦄ :=
  WP.spec_mono (approval_covers_implements granted call grantedLasting lasting words argv)
    (fun _ _ => trivial)

/-- `fleet::taking` never fails. -/
theorem fleet_taking_total (t t1 : Bool × Bool × Bool) :
    native.fleet.taking t t1 ⦃ _ => True ⦄ := by
  obtain ⟨a, b, c⟩ := t
  obtain ⟨d, e, f⟩ := t1
  exact WP.spec_mono (fleet_taking_implements a b c d e f) (fun _ _ => trivial)

/-- `crawl::unexpired` never fails. -/
theorem crawl_unexpired_total (seen : I64) (life : verdict.Lifetime I64) (now : I64) :
    crawl.unexpired seen life now ⦃ _ => True ⦄ :=
  WP.spec_mono (crawl_unexpired_implements seen now life) (fun _ _ => trivial)

end Writfold.Core.Conform
