import Calculus.Approval
import Calculus.Life
/-!
# When a report about the tool may be posted (#878)

`docs/rfcs/2026-12-22-agent-reports.md`. A report is a public issue, and the
one decision made about it is whether these bytes may leave the machine now.
Off sends nothing. A fault of an MCP server or of the project, and a draft
with a hit on the operator's deny list, are never sent, whatever is declared
or answered. A draft from whose text a secret was replaced is not posted
without an answer, even where the operator's file holds `report`. A draft is sent once: not while an earlier send is unresolved,
and never again when it is over. What is left is sent at once when the
operator's file holds `report`, and only on their answer naming these bytes
when it asks. Who the fault belongs to, the deny list, whether a secret was
replaced and the digest are the host's facts.
-/
namespace Calculus.Report

/-- What is known of a draft when its send is judged. -/
structure Facts where
  state : ReportState
  /-- The fault is Writfold's, not an MCP server's or the project's. -/
  ours : Bool
  /-- The deny list has a hit in the text. -/
  denied : Bool
  /-- An operator's answer names the digest of exactly these bytes. -/
  answered : Bool
  /-- Redaction replaced a secret in the text. -/
  secret : Bool
  deriving DecidableEq

inductive Why where
  | off | notOurs | denied | unresolved | closed
  deriving DecidableEq

inductive Verdict where
  | send | ask
  | refuse (why : Why)
  deriving DecidableEq

/-- Whether the draft may be posted, under the effective standing of the
`report` effect. -/
def sendable (s : Approval.Standing) (f : Facts) : Verdict :=
  if s = .off then .refuse .off
  else if f.ours = false then .refuse .notOurs
  else if f.denied then .refuse .denied
  else match f.state with
    | .sending => .refuse .unresolved
    | .sent | .known | .dropped => .refuse .closed
    | .draft | .opened =>
      if (s = .ask ∨ f.secret = true) ∧ f.answered = false then .ask else .send

/-- Off sends nothing and asks nothing. -/
theorem report_off_never_sends (f : Facts) : sendable .off f = .refuse .off := by
  simp [sendable]

/-- Everything a send takes: the report effect on, the fault Writfold's, no
hit, a draft that was not sent, and an answer where the standing asks or a
secret was replaced. -/
theorem report_send_iff (s : Approval.Standing) (f : Facts) :
    sendable s f = .send ↔
      s ≠ .off ∧ f.ours = true ∧ f.denied = false ∧
        (f.state = .draft ∨ f.state = .opened) ∧
          (s = .ask ∨ f.secret = true → f.answered = true) := by
  rcases f with ⟨st, o, d, a, c⟩
  cases s <;> cases st <;> cases o <;> cases d <;> cases a <;> cases c <;> simp [sendable]

/-- Where the standing asks, only an operator's answer about these bytes
sends them. -/
theorem report_ask_needs_answer (f : Facts) (h : sendable .ask f = .send) : f.answered = true :=
  ((report_send_iff _ _).mp h).2.2.2.2 (.inl rfl)

/-- A draft with a hit on the deny list is never sent, under any standing and
any answer. -/
theorem report_denied_never_sends (s : Approval.Standing) (f : Facts) (h : f.denied = true) :
    sendable s f ≠ .send := fun hs => by
  have := ((report_send_iff _ _).mp hs).2.2.1
  simp [h] at this

/-- A fault of an MCP server or of the project is never sent. -/
theorem report_not_ours_never_sends (s : Approval.Standing) (f : Facts) (h : f.ours = false) :
    sendable s f ≠ .send := fun hs => by
  have := ((report_send_iff _ _).mp hs).2.1
  simp [h] at this

/-- Only a draft, or one opened for the operator, is sent. -/
theorem report_sent_once (s : Approval.Standing) (f : Facts) (h : sendable s f = .send) :
    f.state = .draft ∨ f.state = .opened :=
  ((report_send_iff _ _).mp h).2.2.2.1

/-- While an earlier send is unresolved nothing is posted: the host looks at
the tracker first. -/
theorem report_sending_refuses (s : Approval.Standing) (f : Facts) (h : f.state = .sending) :
    ∃ why, sendable s f = .refuse why := by
  rcases f with ⟨st, o, d, a, c⟩
  subst h
  cases s <;> cases o <;> cases d <;> simp [sendable]

/-- Held sends without an answer only a draft that is Writfold's, has no hit
and had no secret replaced. -/
theorem report_held_asks_when_unsure (f : Facts) (h : sendable .held f = .send) :
    f.ours = true ∧ f.denied = false ∧ (f.secret = true → f.answered = true) :=
  let all := (report_send_iff _ _).mp h
  ⟨all.2.1, all.2.2.1, fun s => all.2.2.2.2 (.inr s)⟩

/-- A question is put only where the standing asks or a secret was replaced,
and nothing answered. -/
theorem report_asks_only_unanswered (s : Approval.Standing) (f : Facts)
    (h : sendable s f = .ask) : (s = .ask ∨ f.secret = true) ∧ f.answered = false := by
  rcases f with ⟨st, o, d, a, c⟩
  cases s <;> cases st <;> cases o <;> cases d <;> cases a <;> cases c <;> simp_all [sendable]

/-- The answer that sends is one that passes an `ask` anywhere: once or for
the session, never a refusal or silence. -/
theorem report_answer_is_the_approvals (a : Option Approval.Answer) (f : Facts)
    (ha : f.answered = decide (Approval.settle .ask a = .pass)) (h : sendable .ask f = .send) :
    a = some .once ∨ a = some .session := by
  have yes : f.answered = true := report_ask_needs_answer f h
  rw [yes] at ha
  exact (Approval.pass_needs_answer a).mp (of_decide_eq_true ha.symm)

/-- A send is a move of the draft's lifecycle: from where it stands to
`sending`, so that a crash during the post is on the record. -/
theorem report_send_is_a_move (s : Approval.Standing) (f : Facts) (h : sendable s f = .send) :
    Life.report.way f.state .sending = .clean := by
  rcases report_sent_once s f h with e | e <;> rw [e] <;> rfl

end Calculus.Report
