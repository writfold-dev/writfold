import Calculus.Site
/-!
# A rule's `kinds` key (#476)

One rule file serves every host, scoped by the kind of an effect rather
than a host's tool names. A host's binding reports the kind of each call,
or reports none; a rule is left out only when the host told a kind that is
not listed, so a host that cannot say keeps the rule (law 3.5 said of a
rule's scope, `doubt_keeps_rule`).
-/
namespace Calculus

/-- What a `kinds` key says of a call whose reported kind is `reported`. -/
def kindFact (listed : List Kind) (reported : Option Kind) : Tri :=
  match reported with
  | none => .unknown
  | some k => if k ∈ listed then .yes else .no

/-- A host that reports no kind leaves the key unanswered. -/
theorem kind_fact_doubt (listed : List Kind) : kindFact listed none = .unknown := rfl

/-- A told kind meets the key exactly when it is listed; otherwise the
key is told not to take it. -/
theorem kind_fact_told (listed : List Kind) (k : Kind) :
    kindFact listed (some k) = if k ∈ listed then .yes else .no := rfl

/-- Whether a rule judges a call: a rule without a `kinds` key judges what
it judged; with one, the key is its inclusion. -/
def inKindScope (keyed : Bool) (listed : List Kind) (reported : Option Kind) : Bool :=
  if keyed then Site.applies (kindFact listed reported) .no else Site.applies .yes .no

/-- A host that reports no kind keeps every `kinds` rule: never a quiet
pass. -/
theorem kind_scope_keeps_doubt (keyed : Bool) (listed : List Kind) :
    inKindScope keyed listed none = true := by
  cases keyed <;> rfl

/-- Over a told kind, a `kinds` rule judges the call exactly when the kind
is listed. -/
theorem kind_scope_told (listed : List Kind) (k : Kind) :
    inKindScope true listed (some k) = true ↔ k ∈ listed := by
  by_cases h : k ∈ listed <;> simp [inKindScope, kindFact, Site.applies, h]

/-- A rule without a `kinds` key judges every call. -/
theorem kind_scope_unscoped (listed : List Kind) (r : Option Kind) :
    inKindScope false listed r = true := rfl

end Calculus
