import Calculus.Attempt
import Extracted.WritfoldCore.Native.Attempt

/-!
# Attempts at a gate (#456)

`native::attempt::{found, close, may_continue}` implement `Calculus.Attempt`
for every input. Writing the ledger (one append per line) and reading the
receipts are the host's and Core's, tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

private theorem eq0 (x : U64) : (x = 0#u64) ↔ x.val = 0 := by
  constructor <;> intro h <;> scalar_tac

private theorem eq1 (x : U64) : (x = 1#u64) ↔ x.val = 1 := by
  constructor <;> intro h <;> scalar_tac

private theorem gt0 (x : U64) : (x > 0#u64) ↔ x.val > 0 := by
  constructor <;> intro h <;> scalar_tac

private theorem geq (x y : U64) : (x >= y) ↔ y.val ≤ x.val := by
  constructor <;> intro h <;> scalar_tac

def namedOf : native.attempt.Named → Calculus.Attempt.Named
  | .One => .one
  | .Nothing => .nothing
  | .Several => .several

theorem attempt_found_implements (candidates rivals : U64) :
    native.attempt.found candidates rivals ⦃ r =>
      namedOf r = Calculus.Attempt.found candidates.val rivals.val ⦄ := by
  unfold native.attempt.found Calculus.Attempt.found
  by_cases h0 : candidates.val = 0 <;> by_cases h1 : candidates.val = 1 <;>
    by_cases h2 : rivals.val = 0 <;>
    first
    | (exfalso; omega)
    | simp [WP.spec_ok, eq0, eq1, h0, h1, h2, namedOf]

def settleOf : Calculus.Attempt.Settle → native.attempt.Settle
  | .reconcile => .Reconcile
  | .abandon => .Abandon

def closedOf : native.attempt.Closed → Calculus.Attempt.Closed
  | .Filed => .filed
  | .Failed => .failed
  | .Refused => .refused

theorem attempt_close_implements (settle : Calculus.Attempt.Settle) (candidates rivals : U64) :
    native.attempt.close (settleOf settle) (candidates, rivals) ⦃ r =>
      closedOf r = Calculus.Attempt.close settle candidates.val rivals.val ⦄ := by
  unfold native.attempt.close Calculus.Attempt.close
  cases settle <;> by_cases h1 : candidates.val = 1 <;> by_cases h2 : rivals.val = 0 <;>
    simp [WP.spec_ok, eq0, eq1, h1, h2, settleOf, closedOf]

theorem attempt_may_continue_implements (open_ attempts intents returned : U64) (present : Bool) :
    native.attempt.may_continue open_ (present, attempts) (intents, returned) ⦃ r =>
      r = Calculus.Attempt.mayContinue open_.val present attempts.val intents.val returned.val ⦄ := by
  unfold native.attempt.may_continue Calculus.Attempt.mayContinue
  cases present <;> by_cases h : open_.val > 0 <;>
    simp [WP.spec_ok, eq0, gt0, geq, h]

end Writfold.Core.Conform
