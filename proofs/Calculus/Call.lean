import Calculus.Account
/-!
# A refusal accounts for its call (#392; law S at a call, with law U)

One call (a shell line's simple commands, or the one tool call) is decided
as the join of its members' decisions (law S). These say what that
decision says of its members: which member's own decision it is (a
witness), which members would have passed alone and are refused with it
(carried), and which members nobody judged (the remainder of law U).
-/
namespace Calculus

/-- One member of a call as a site accounts for it: judged by a rule, a
route or a list; declared out by the team's own list; or left (opaque,
unclassified, or past what one call judges). -/
inductive Part where
  | judged (d : Decision)
  | out
  | left
  deriving DecidableEq, Repr

/-- What a member gives the call; `over` is what the policy gives a member
that was left. -/
def Part.gives (over : Decision) : Part → Decision
  | .judged d => d
  | .out => .pass
  | .left => over

/-- One call's decision: every member's, joined. -/
def Call.decide (over : Decision) (ps : List Part) : Decision :=
  (ps.map (Part.gives over)).foldr Decision.join .pass

/-- A member is a witness of the call's decision when the decision is not
a pass and is the member's own: the command a refusal names. -/
def Call.witness (over : Decision) (ps : List Part) (p : Part) : Bool :=
  Call.decide over ps != .pass && p.gives over == Call.decide over ps

/-- The members refused only because they share the call: they would pass
alone, and the call does not. -/
def Call.carried (over : Decision) (ps : List Part) : List Part :=
  if Call.decide over ps = .pass then [] else ps.filter (fun p => p.gives over == .pass)

/-- Law U at a call: the account of its members. -/
def Call.account (ps : List Part) : List Member :=
  ps.map fun
    | .judged _ => .judged
    | .out => .declaredOut
    | .left => .remainder

/-- The join of a list is one of its members, or a pass. -/
theorem foldr_join_mem (ds : List Decision) :
    ds.foldr Decision.join .pass = .pass ∨ ds.foldr Decision.join .pass ∈ ds := by
  induction ds with
  | nil => exact Or.inl rfl
  | cons d ds ih =>
    simp only [List.foldr_cons, List.mem_cons]
    rcases ih with h | h
    · rw [h]; cases d <;> simp [Decision.join]
    · cases d <;> generalize ds.foldr Decision.join .pass = y at h ⊢ <;> cases y <;>
        simp_all [Decision.join]

/-- A call that is not passed has a witness among its members. -/
theorem refused_has_witness (over : Decision) (ps : List Part)
    (h : Call.decide over ps ≠ .pass) :
    ∃ p ∈ ps, Call.witness over ps p = true := by
  rcases foldr_join_mem (ps.map (Part.gives over)) with hp | hm
  · exact absurd hp h
  · obtain ⟨p, hp, he⟩ := List.mem_map.mp hm
    refine ⟨p, hp, ?_⟩
    have hd : Call.decide over ps = p.gives over := he.symm
    simp [Call.witness, hd, hd ▸ h]

/-- A member that would pass alone is never named as the cause. -/
theorem passing_never_witness (over : Decision) (ps : List Part) (p : Part)
    (h : p.gives over = .pass) : Call.witness over ps p = false := by
  unfold Call.witness
  rw [h]
  generalize Call.decide over ps = d
  cases d <;> rfl

/-- A passed call has no witness: nothing is named when nothing is refused. -/
theorem passed_no_witness (over : Decision) (ps : List Part) (p : Part)
    (h : Call.decide over ps = .pass) : Call.witness over ps p = false := by
  simp [Call.witness, h]

/-- A carried member is never a witness, and a witness is never carried. -/
theorem carried_disjoint (over : Decision) (ps : List Part) (p : Part)
    (h : p ∈ Call.carried over ps) : Call.witness over ps p = false := by
  unfold Call.carried at h
  split at h
  · cases h
  · exact passing_never_witness over ps p (by simpa using (List.mem_filter.mp h).2)

/-- A call is judged whole exactly when no member was left. A site that
judged one member of several has a remainder. -/
theorem call_whole_iff (ps : List Part) :
    whole (Call.account ps) = true ↔ Part.left ∉ ps := by
  rw [whole_iff_no_remainder]
  unfold Call.account
  simp only [List.mem_map, not_exists, not_and]
  constructor
  · intro h hl
    exact h _ hl rfl
  · intro h p hp he
    cases p with
    | judged d => cases he
    | out => cases he
    | left => exact h hp

end Calculus
