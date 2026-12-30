/-!
# Withholding refused text (#1598, docs/rfcs/2026-12-30-withhold-refused-text.md)

Pure laws over `crates/writfold-core/src/native/withhold.rs`, linked in
`proofs/Writfold/Conform/Withhold.lean`.

Four decisions:

1. `classifyStatus`: only HTTP 400, 413, and 422 refuse the request payload
   itself (not 415, not 401/403/429, not 5xx, not transport/stream/stop faults).
2. `take`: whether one conversation item's text is replaced with a withheld
   line (only unaccepted results, attachments, and notes on a refusal status;
   never calls, never prompts, never accepted items).
3. `retry`: whether the request is sent once more automatically (only on a
   refusal status, only when at least one item was withheld, and one time only).
4. `readWitnessValid`: a withheld `read` was never seen by the model, so it
   never counts for `saw:` and never licenses an edit.
-/
namespace Calculus.Withhold

/-- Whether an HTTP status code refuses the request payload itself. -/
inductive Status where
  | refused
  | other
  deriving DecidableEq

/-- The kind of conversation unit considered for text withholding. -/
inductive Unit where
  | result
  | attachment
  | note
  | call
  | prompt
  deriving DecidableEq

/-- Only HTTP 400, 413, and 422 refuse the request itself. -/
def classifyStatus (code : Nat) : Status :=
  if code = 400 ∨ code = 413 ∨ code = 422 then .refused else .other

/-- Whether `u`'s text is replaced with a withheld line. -/
def take (u : Unit) (accepted : Bool) (code : Nat) : Bool :=
  if accepted then false
  else match classifyStatus code with
    | .other => false
    | .refused =>
      match u with
      | .result => true
      | .attachment => true
      | .note => true
      | .call => false
      | .prompt => false

/-- Whether the request is resent automatically, one time only. -/
def retry (code : Nat) (withheldCount : Nat) (alreadyRetried : Bool) : Bool :=
  if alreadyRetried then false
  else if withheldCount = 0 then false
  else match classifyStatus code with
    | .refused => true
    | .other => false

/-- Whether a recorded `read` still counts for `saw:` and edit views. -/
def readWitnessValid (withheld : Bool) : Bool :=
  !withheld

/-- Exactly 400, 413, and 422 are refusal statuses. -/
theorem classifyStatus_refused_iff (code : Nat) :
    classifyStatus code = .refused ↔ code = 400 ∨ code = 413 ∨ code = 422 := by
  unfold classifyStatus
  split <;> simp_all

/-- An item is withheld if and only if it is an unaccepted result, attachment,
or note on a refusal status (400, 413, 422). -/
theorem take_iff (u : Unit) (accepted : Bool) (code : Nat) :
    take u accepted code = true ↔
      (u = .result ∨ u = .attachment ∨ u = .note) ∧
      accepted = false ∧
      classifyStatus code = .refused := by
  cases accepted
  · unfold take
    cases h : classifyStatus code
    · cases u <;> simp
    · simp
  · simp [take]

/-- An item already accepted by a completed response is never withheld. -/
theorem accepted_never_taken (u : Unit) (code : Nat) :
    take u true code = false := rfl

/-- A model tool call is never withheld. -/
theorem call_never_taken (accepted : Bool) (code : Nat) :
    take .call accepted code = false := by
  cases accepted <;> unfold take <;> cases classifyStatus code <;> rfl

/-- An operator prompt is never withheld. -/
theorem prompt_never_taken (accepted : Bool) (code : Nat) :
    take .prompt accepted code = false := by
  cases accepted <;> unfold take <;> cases classifyStatus code <;> rfl

/-- Any non-refusal status (401, 403, 415, 429, 5xx, cut stream, stop) withholds
nothing. -/
theorem non_refusal_never_takes (u : Unit) (accepted : Bool) (code : Nat)
    (h : classifyStatus code = .other) :
    take u accepted code = false := by
  cases accepted <;> simp [take, h]

/-- Automatic retry fires if and only if the status is a refusal, at least one
item was withheld, and no retry has already run. -/
theorem retry_iff (code : Nat) (count : Nat) (already : Bool) :
    retry code count already = true ↔
      classifyStatus code = .refused ∧ 0 < count ∧ already = false := by
  cases already
  · unfold retry
    by_cases hc : count = 0
    · simp [hc]
    · cases h : classifyStatus code <;> simp [hc] <;> omega
  · simp [retry]

/-- The request is retried at most once. -/
theorem retry_at_most_once (code : Nat) (count : Nat) :
    retry code count true = false := rfl

/-- Nothing withheld means no automatic retry. -/
theorem retry_needs_withheld (code : Nat) (already : Bool) :
    retry code 0 already = false := by
  cases already <;> rfl

/-- A non-refusal status never triggers a withhold retry. -/
theorem retry_needs_refusal (code : Nat) (count : Nat) (already : Bool)
    (h : classifyStatus code = .other) :
    retry code count already = false := by
  cases already
  · unfold retry
    by_cases hc : count = 0 <;> simp [hc, h]
  · rfl

/-- A withheld read never witnesses `saw:` and never licenses an edit. -/
theorem withheld_read_never_witnesses :
    readWitnessValid true = false := rfl

/-- A read witnesses if and only if it was not withheld. -/
theorem read_witness_valid_iff (w : Bool) :
    readWitnessValid w = true ↔ w = false := by
  cases w <;> simp [readWitnessValid]

/-! ## Ground instances -/

example : classifyStatus 400 = .refused := by decide
example : classifyStatus 413 = .refused := by decide
example : classifyStatus 422 = .refused := by decide
example : classifyStatus 415 = .other := by decide
example : classifyStatus 401 = .other := by decide
example : classifyStatus 403 = .other := by decide
example : classifyStatus 429 = .other := by decide
example : classifyStatus 500 = .other := by decide
example : classifyStatus 0 = .other := by decide

example : take .result false 400 = true := by decide
example : take .attachment false 413 = true := by decide
example : take .note false 422 = true := by decide
example : take .result true 400 = false := by decide
example : take .call false 400 = false := by decide
example : take .prompt false 400 = false := by decide
example : take .result false 415 = false := by decide
example : take .result false 429 = false := by decide

example : retry 400 1 false = true := by decide
example : retry 413 2 false = true := by decide
example : retry 422 1 false = true := by decide
example : retry 400 0 false = false := by decide
example : retry 400 1 true = false := by decide
example : retry 429 1 false = false := by decide

example : readWitnessValid true = false := by decide
example : readWitnessValid false = true := by decide

end Calculus.Withhold
