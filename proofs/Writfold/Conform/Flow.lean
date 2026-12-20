import Writfold.Flow

/-!
# A flow row compiled to a rule, linked (#710)

`flow::row_rule` and `flow::rule_decision` against `Calculus.Flow`. Keys and
requirements are the caller's numbers for the words a row names; reading a
flow file, the lint, the generated text and the site are the caller's. The
lengths of the key lists are below `Usize.max` (`hs`, `hr`).
-/
open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Flow (ruleOf rowOf decisionOf)

namespace Writfold.Core.Conform

/-- `row_rule` is `Calculus.Flow.rowRule`. -/
theorem row_rule_implements (place : flow.Place) (say : flow.Say) (agents : Bool)
    (scope require : Slice U32) (audited : Bool) (bound : Option U32)
    (hs : scope.val.length + 1 < Usize.max) (hr : require.val.length + 1 < Usize.max) :
    flow.row_rule place say agents scope require audited bound ⦃ r =>
      r.map ruleOf = Calculus.Flow.rowRule (rowOf place say agents scope require audited bound) ⦄ :=
  Flow.row_rule_spec place say agents scope require audited bound hs hr

/-- `rule_decision` is `Calculus.Flow.ruleDecision`. -/
theorem rule_decision_implements (rule : flow.Rule) (matched : Bool) (facts : Slice guard.Fact) :
    flow.rule_decision rule matched facts ⦃ d =>
      decisionOf d = Calculus.Flow.ruleDecision (ruleOf rule) matched
        (facts.val.all Writfold.Core.Guard.metF) ⦄ :=
  Flow.rule_decision_spec rule matched facts

end Writfold.Core.Conform
