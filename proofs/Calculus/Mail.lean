import Calculus.Word
/-!
# Where mail goes (#528, docs/rfcs/2026-12-18-subagents-and-tools.md)

An address is the path the host assigned to an agent. A message is queued
exactly when one live agent holds the address it names; two live holders
make it ambiguous, only a finished holder bounces it to its sender, and
nobody refuses it. Mail still waiting when its recipient's turn ends
bounces to its senders and none is kept.
-/
namespace Calculus.Mail

/-- The answer to one message. -/
inductive Route where
  | queue | unknown | ambiguous | ended
  deriving DecidableEq

/-- Where a message goes, given how many live and how many ended agents hold
the address it names. -/
def route (live ended : Nat) : Route :=
  if live = 1 then .queue
  else if 1 < live then .ambiguous
  else if 0 < ended then .ended
  else .unknown

/-- Mail is queued exactly when one live agent holds the address. -/
theorem route_exact (live ended : Nat) : route live ended = .queue ↔ live = 1 := by
  unfold route
  by_cases h1 : live = 1
  · simp [h1]
  · by_cases h2 : 1 < live
    · simp [h1, h2]
    · by_cases h3 : 0 < ended <;> simp [h1, h2, h3]

/-- An address two or more live agents hold is refused, whoever else held it. -/
theorem ambiguous_refused (live ended : Nat) (h : 1 < live) : route live ended = .ambiguous := by
  unfold route
  have : live ≠ 1 := by omega
  simp [this, h]

/-- An address only finished agents held is refused to the sender. -/
theorem ended_bounces (ended : Nat) (h : 0 < ended) : route 0 ended = .ended := by
  simp [route, h]

/-- An address nobody held is refused. -/
theorem unknown_refused : route 0 0 = .unknown := by
  simp [route]

/-- What becomes of mail still waiting at the end of its recipient's turn:
how many bounce, how many are kept. -/
def atEnd (waiting : Nat) : Nat × Nat := (waiting, 0)

/-- All of it bounces and none is kept. -/
theorem bounce_on_end (waiting : Nat) : (atEnd waiting).1 = waiting ∧ (atEnd waiting).2 = 0 := by
  simp [atEnd]

end Calculus.Mail
