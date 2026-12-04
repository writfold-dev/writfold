import Writfold.Conform.Words
import Writfold.Witness
import Calculus.Call

/-!
# Links: a refusal's witness and its carried members are a call's account (#392)

`guard::call::witness` is `Calculus.Call.witness` and `guard::call::carried`
is the length of `Calculus.Call.carried`, for any call whose members give
the kernel's decisions: each is derived from the kernel's spec theorem
(`WP.spec_mono`), so the kernel mutants calibrate unchanged.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Guard (witnessOf isPass carriedOf)

namespace Writfold.Core.Conform

theorem decisionOf_inj {a b : guard.Decision} (h : decisionOf a = decisionOf b) : a = b := by
  cases a <;> cases b <;> simp_all [decisionOf]

theorem decisionOf_pass_iff (a : guard.Decision) : decisionOf a = .pass ↔ isPass a = true := by
  cases a <;> simp [decisionOf, isPass]

/-- The witness kernel is the calculus's witness of any call whose decision
is `call`, for a member that gives `own`. -/
theorem witness_implements (own call : guard.Decision) :
    guard.call.witness own call ⦃ b => ∀ (over : Calculus.Decision) (ps : List Calculus.Part)
      (p : Calculus.Part), decisionOf own = p.gives over →
      decisionOf call = Calculus.Call.decide over ps → b = Calculus.Call.witness over ps p ⦄ :=
  WP.spec_mono (Core.Guard.witness_spec own call) (fun b hb over ps p ho hc => by
    rw [hb, Calculus.Call.witness, ← ho, ← hc]
    cases own <;> cases call <;> rfl)

/-- The carried kernel counts the calculus's carried members of any call
whose members give `owns` and whose decision is `call`. -/
theorem carried_implements (owns : Slice guard.Decision) (call : guard.Decision) :
    guard.call.carried owns call ⦃ n => ∀ (over : Calculus.Decision) (ps : List Calculus.Part),
      owns.val.map decisionOf = ps.map (Calculus.Part.gives over) →
      decisionOf call = Calculus.Call.decide over ps →
      n.val = (Calculus.Call.carried over ps).length ⦄ :=
  WP.spec_mono (Core.Guard.carried_spec owns call) (fun n hn over ps ho hc => by
    rw [hn, carriedOf, Calculus.Call.carried, ← hc]
    have hcount : owns.val.countP isPass = (ps.filter (fun p => p.gives over == .pass)).length := by
      rw [← List.countP_eq_length_filter]
      have h1 : owns.val.countP isPass = (owns.val.map decisionOf).countP (· == .pass) := by
        rw [List.countP_map]
        apply List.countP_congr
        intro d _
        cases d <;> simp [isPass, decisionOf]
      have h2 : ps.countP (fun p => p.gives over == .pass) =
          (ps.map (Calculus.Part.gives over)).countP (· == .pass) := by
        rw [List.countP_map]; rfl
      rw [h1, h2, ho]
    cases call <;> simp [isPass, decisionOf, hcount])

end Writfold.Core.Conform
