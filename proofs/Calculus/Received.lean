import Calculus.Account
/-!
# Law P at the receiver: the origins of a verdict's inputs (#376)

RFC 2026-12-05-receiver-origins. A receiver's verdict has four inputs: the
required set, the gates' definitions, the procedure that ran the gates and
judged them, and the evidence it judged. Each has an origin, seen from the
receiver: read at a revision it approved before the candidate existed, made
by itself in this judgement, read from or made by the judged party, or taken
on a caller's word. A verdict is received only over inputs that are approved
or its own: law U over the four inputs, conjoined with the gates' verdict.

The law computes over `Origins.all`. Its hypotheses name the four fields
independently, so omitting a field cannot silently weaken the law.
-/
namespace Calculus

/-- Where one input of a receiver's verdict came from, seen from the receiver:
read at a revision it approved before the candidate existed (`approved`),
made by the receiver in this judgement (`own`), read from or made by the
judged party (`candidate`), or taken on a caller's word (`given`). -/
inductive Origin where
  | approved | own | candidate | given
  deriving DecidableEq, Repr

/-- The origins of a receiver's four inputs: which gates are required, what
each runs, what ran and judged them, and the receipts judged. -/
structure Origins where
  required : Origin
  definitions : Origin
  procedure : Origin
  evidence : Origin
  deriving DecidableEq, Repr

/-- The four inputs, as a universe. -/
def Origins.all (o : Origins) : List Origin :=
  [o.required, o.definitions, o.procedure, o.evidence]

/-- An input the candidate controls is a witness against the verdict; one
taken on someone's word is left over. -/
def Origin.account : Origin → Member × Tri
  | .approved => (.judged, .yes)
  | .own => (.judged, .yes)
  | .candidate => (.judged, .no)
  | .given => (.remainder, .unknown)

/-- Only an input taken on a caller's word is left over: approved, own and
candidate inputs are judged. -/
theorem given_only_remainder (o : Origin) : (o.account).1 = .remainder ↔ o = .given := by
  cases o <;> simp [Origin.account]

/-- Law P at a receiver: a verdict is received only over inputs that are the
receiver's own or approved (law U over the four inputs), and only when the
gates' verdict holds. -/
def received (o : Origins) (verdict : Tri) : Tri :=
  Tri.and (universal false (o.all.map Origin.account)) verdict

/-- Received exactly when the verdict holds and every input is approved or
the receiver's own. -/
theorem received_yes_iff (o : Origins) (v : Tri) :
    received o v = .yes ↔ v = .yes ∧
      ∀ x ∈ [o.required, o.definitions, o.procedure, o.evidence], x = .approved ∨ x = .own := by
  obtain ⟨r, d, p, e⟩ := o
  first
  | cases r <;> cases d <;> cases p <;> cases e <;> cases v <;> decide
  | fail "a row of the table does not hold"

/-- A verdict with an input the candidate controls is refused, whatever the
gates said. -/
theorem candidate_input_never_received (o : Origins) (v : Tri)
    (h : Origin.candidate ∈ [o.required, o.definitions, o.procedure, o.evidence]) :
    received o v = .no := by
  revert h
  obtain ⟨r, d, p, e⟩ := o
  first
  | cases r <;> cases d <;> cases p <;> cases e <;> cases v <;> decide
  | fail "a row of the table does not hold"

/-- An input taken on a caller's word rules out acceptance. When the gates
pass and no input is the candidate's, the answer is a doubt, not a refusal. -/
theorem given_input_never_received (o : Origins) (v : Tri)
    (h : Origin.given ∈ [o.required, o.definitions, o.procedure, o.evidence]) :
    received o v ≠ .yes ∧ (v = .yes →
      Origin.candidate ∉ [o.required, o.definitions, o.procedure, o.evidence] →
      received o v = .unknown) := by
  revert h
  obtain ⟨r, d, p, e⟩ := o
  first
  | cases r <;> cases d <;> cases p <;> cases e <;> cases v <;> decide
  | fail "a row of the table does not hold"

/-- Origins only withhold: they never turn a refusal or a doubt into an
acceptance. -/
theorem received_only_withholds (o : Origins) (v : Tri) :
    received o v = .yes → v = .yes := by
  obtain ⟨r, d, p, e⟩ := o
  first
  | cases r <;> cases d <;> cases p <;> cases e <;> cases v <;> decide
  | fail "a row of the table does not hold"

/-- A refusal stands whatever the origins. -/
theorem refusal_stands (o : Origins) : received o .no = .no := by
  obtain ⟨r, d, p, e⟩ := o
  first
  | cases r <;> cases d <;> cases p <;> cases e <;> decide
  | fail "a row of the table does not hold"

/-- Over inputs that are all approved or own, the verdict is the gates'. -/
theorem own_inputs_keep_verdict (o : Origins) (v : Tri)
    (h : ∀ x ∈ [o.required, o.definitions, o.procedure, o.evidence], x = .approved ∨ x = .own) :
    received o v = v := by
  revert h
  obtain ⟨r, d, p, e⟩ := o
  first
  | cases r <;> cases d <;> cases p <;> cases e <;> cases v <;> decide
  | fail "a row of the table does not hold"

/-- The pre-receive hook calling `handoff receive`: the policy read at the
protected ref's tip, the gates run and judged by the call, into a run it
opened. The verdict is the gates'. -/
theorem pre_receive_keeps_verdict (v : Tri) :
    received ⟨.approved, .approved, .own, .own⟩ v = v :=
  own_inputs_keep_verdict _ v (by decide)

/-- The status check as written: a `pull_request` workflow is the pull
request's own copy, so the procedure is the candidate's, and the verdict is
refused on paper. -/
theorem forge_as_written_refused (v : Tri) :
    received ⟨.approved, .approved, .candidate, .own⟩ v = .no := by
  cases v <;> decide

/-- `handoff check` alone: the policy, the run and the procedure are the
caller's word, so its acceptance is never a received verdict. -/
theorem check_alone_never_received (v : Tri) :
    received ⟨.given, .given, .given, .given⟩ v ≠ .yes := by
  cases v <;> decide

end Calculus
