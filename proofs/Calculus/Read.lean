import Calculus.Site
/-!
# Checking one direct read (#146, #452)

Syntax and byte agreement are not permission. These operations have
separate inputs and no operation promotes one answer into another.
-/
namespace Calculus.Native

structure Contract where
  invocation : Tri
  closure : Tri
  package : Tri
  profile : Tri
  attempt : Tri
  subject : Tri
  request : Tri
  reply : Tri
  inputShape : Tri
  outputShape : Tri

/-- A fixed inventory. Neither a missing side nor a missing validator
can disappear by shortening a caller-provided list. -/
def contract (c : Contract) : Tri :=
  Tri.all [c.invocation, c.closure, c.package, c.profile, c.attempt,
           c.subject, c.request, c.reply, c.inputShape, c.outputShape]

/-- A current pair requires all bindings and both observed shapes. -/
theorem contract_iff (c : Contract) : contract c = .yes ↔
    c.invocation = .yes ∧ c.closure = .yes ∧ c.package = .yes ∧ c.profile = .yes ∧
    c.attempt = .yes ∧ c.subject = .yes ∧ c.request = .yes ∧ c.reply = .yes ∧
    c.inputShape = .yes ∧ c.outputShape = .yes := by
  simp [contract, Tri.all, Tri.and_eq_yes]

/-- Any known mismatch decides, even alongside unavailable evidence. -/
theorem contract_mismatch (c : Contract) : contract c = .no ↔
    c.invocation = .no ∨ c.closure = .no ∨ c.package = .no ∨ c.profile = .no ∨
    c.attempt = .no ∨ c.subject = .no ∨ c.request = .no ∨ c.reply = .no ∨
    c.inputShape = .no ∨ c.outputShape = .no := by
  simp [contract, Tri.all, Tri.and_eq_no]

inductive Stop where
  | eof | lines | bytes
  deriving DecidableEq

structure Span where
  first : Nat
  last : Nat
  stop : Stop
  deriving DecidableEq

variable {α : Type} [DecidableEq α]

/-- Compare a claimed text projection with the independently selected bytes.
A missing projection, even over an empty source, is not a text answer. -/
def extent (source : List α) (w : Span) (reported : Option Span) (size : Nat)
    (text : List α) : Bool :=
  decide (reported = some w ∧ size = source.length ∧ w.first ≤ w.last ∧ w.last ≤ size ∧
          (source.drop w.first).take (w.last - w.first) = text)

/-- The whole length and both omitted boundaries are accounted for; the
returned bytes must be the exact interval, not merely the right length. -/
theorem extent_iff (source : List α) (w : Span) (reported : Option Span) (size : Nat)
    (text : List α) : extent source w reported size text = true ↔
    reported = some w ∧ size = source.length ∧ w.first ≤ w.last ∧ w.last ≤ source.length ∧
    source.take w.first ++ text ++ source.drop w.last = source ∧
    text.length = w.last - w.first := by
  simp only [extent, decide_eq_true_eq]
  constructor
  · rintro ⟨rfl, rfl, h, h', rfl⟩
    refine ⟨rfl, rfl, h, h', ?_, ?_⟩
    · rw [List.append_assoc]
      conv => lhs; rhs; rhs; rw [← Nat.add_sub_of_le h, ← List.drop_drop]
      rw [List.take_append_drop, List.take_append_drop]
    · simp [List.length_take, List.length_drop, Nat.min_eq_left (Nat.sub_le_sub_right h' _)]
  · rintro ⟨rfl, rfl, h, h', hx, ht⟩
    refine ⟨rfl, rfl, h, h', ?_⟩
    have hl : (source.take w.first).length = w.first := by simp [Nat.min_eq_left (Nat.le_trans h h')]
    rw [List.append_assoc] at hx
    have eq := congrArg (fun xs => (xs.drop w.first).take (w.last - w.first)) hx
    rw [List.drop_left' hl, List.take_left' ht] at eq
    exact eq.symm

structure Authority where
  live : Tri
  decoded : Tri
  granted : Tri
  covered : Tri
  contained : Tri
  active : Tri
  delivery : Basis
  rules : Basis

/-- Closed posture at both mandatory guard sites; no match provides no
independent grant. -/
def guards (a : Authority) : Decision :=
  Decision.join (Site.decide a.delivery .deny) (Site.decide a.rules .deny)

/-- Direct read admission. Keys are exact resolved call identities in this
inspection, not a provider's call IDs. -/
def admit (a : Authority) (call approval : Option α) : Decision :=
  match call with
  | none => .deny
  | some k =>
    if (Tri.all [a.live, a.decoded, a.granted, a.covered, a.contained, a.active]).admits then
      if guards a = .ask ∧ approval = some k then .pass else guards a
    else .deny

/-- Permission requires all six prerequisites and a resolved call. Only a
matching answer can discharge a question, and neither site can be skipped. -/
theorem admit_exact (a : Authority) (call approval : Option α) :
    admit a call approval = .pass ↔
    a.live = .yes ∧ a.decoded = .yes ∧ a.granted = .yes ∧ a.covered = .yes ∧
    a.contained = .yes ∧ a.active = .yes ∧ call ≠ none ∧
    (Decision.join (Site.decide a.delivery .deny) (Site.decide a.rules .deny) = .pass ∨
     Decision.join (Site.decide a.delivery .deny) (Site.decide a.rules .deny) = .ask ∧
       approval = call) := by
  cases call <;> simp [admit, Tri.admits_iff, Tri.all, Tri.and_eq_yes, guards]
  grind

/-- An approval changes only a matching Ask; it cannot change a denial. -/
theorem approval_narrows (a : Authority) (call approval : Option α)
    (changed : admit a call approval ≠ admit a call none) :
    admit a call none = .ask ∧ approval = call ∧ call ≠ none := by
  cases call with
  | none => simp [admit] at changed
  | some k =>
    simp only [admit] at changed ⊢
    split <;> simp_all

end Calculus.Native
