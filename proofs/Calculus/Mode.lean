import Calculus.Approval
/-!
# Which mode a session may be in, and who may change it (#1296)

`docs/rfcs/2026-12-24-approval-modes.md`. Four modes, from the one that asks
most to the one that asks nothing. A ceiling from the operator's file for a
folder, from the project's file and from the absence of a person bounds
them all. Only the operator switches. Open is reached by the flag, by
Shift+Tab where the operator unlocked it, or by the operator's yes to a box.
A resume never reaches it, and no file starts a session in it. A switch
answering no waiting request is an invariant of `spec/HarnessAsk.tla`
(`SwitchAnswersNothing`): no function here takes a request.
-/
namespace Calculus.Mode

open Calculus.Approval (Mode)

/-- The one of two modes that asks more. -/
def stricter (a b : Mode) : Mode := if a.rank ≤ b.rank then a else b

/-- Whether a mode is allowed under a ceiling. -/
def within (m most : Mode) : Bool := decide (m.rank ≤ most.rank)

/-- A ceiling lowered by a word, if there is one. -/
def lowered (most : Mode) : Option Mode → Mode
  | none => most
  | some m => stricter most m

/-- The loosest mode a sitting may be in. -/
def ceiling (folder project : Option Mode) (present : Bool) : Mode :=
  lowered (lowered (if present then .open else .auto) folder) project

inductive Asker where
  | key | command | flag | ownFile | model | tool | child | project | peer
  deriving DecidableEq

/-- Whether the asker is the operator. -/
def operator : Asker → Bool
  | .key | .command | .flag | .ownFile => true
  | _ => false

inductive OpenAnswer where
  | session | keep | no
  deriving DecidableEq

/-- Whether open is one of Shift+Tab's stops. -/
def inCycle (allowed kept : Bool) : Bool := allowed || kept

/-- Whether an answer is written into the operator's own file. -/
def keeps (a : OpenAnswer) : Bool := decide (a = .keep)

/-- The stop after a mode, before the ceiling. -/
def step (current : Mode) (openInCycle : Bool) : Mode :=
  match current with
  | .confirm => .auto
  | .auto => .flow
  | .flow => if openInCycle then .open else .confirm
  | .open => .confirm

/-- Where Shift+Tab goes. -/
def next (current : Mode) (openInCycle : Bool) (most : Mode) : Mode :=
  if within (step current openInCycle) most then step current openInCycle else .confirm

inductive Turned where
  | to (m : Mode) | box | declined | aboveCeiling | notTheOperator
  deriving DecidableEq

/-- A switch to `wanted`. -/
def switch (wanted : Mode) (who : Asker) (unlocked : Bool) (answer : Option OpenAnswer)
    (most : Mode) : Turned :=
  if !operator who then .notTheOperator
  else if !within wanted most then .aboveCeiling
  else
    match wanted with
    | .open =>
      if unlocked then .to .open
      else
        match answer with
        | none => .box
        | some .session => .to .open
        | some .keep => .to .open
        | some .no => .declined
    | m => .to m

/-- The mode a session starts in; `none` refuses the start. -/
def start (flag file : Option Mode) (most : Mode) : Option Mode :=
  match flag with
  | some asked => if within asked most then some asked else none
  | none =>
    let word :=
      match file with
      | none => .auto
      | some .open => .auto
      | some m => m
    some (stricter word most)

/-- The mode a resumed session is in. -/
def resume (was : Mode) (flag : Option Mode) (most : Mode) : Option Mode :=
  match flag with
  | some asked => start (some asked) none most
  | none =>
    let word :=
      match was with
      | .open => .auto
      | m => m
    some (stricter word most)

/-- The mode a child's calls are judged in. -/
def childMode (session : Mode) : Mode := session

/-! ## The ceiling -/

/-- The stricter of two asks at least as much as the first. -/
theorem stricter_le_left (a b : Mode) : (stricter a b).rank ≤ a.rank := by
  cases a <;> cases b <;> decide

/-- The stricter of two asks at least as much as the second. -/
theorem stricter_le_right (a b : Mode) : (stricter a b).rank ≤ b.rank := by
  cases a <;> cases b <;> decide

/-- A word only lowers a ceiling. -/
theorem lowered_le (most : Mode) (w : Option Mode) : (lowered most w).rank ≤ most.rank := by
  cases w with
  | none => exact Nat.le_refl _
  | some m => exact stricter_le_left _ _

/-- The ceiling in force is never looser than the folder's or the project's. -/
theorem ceiling_under_what_is_said (folder project : Option Mode) (present : Bool) (m : Mode)
    (h : folder = some m ∨ project = some m) :
    (ceiling folder project present).rank ≤ m.rank := by
  rcases h with rfl | rfl
  · exact Nat.le_trans (lowered_le _ _) (stricter_le_right _ _)
  · exact stricter_le_right _ _

/-- No start, resume, key or switch leaves a session looser than its ceiling. -/
theorem ceiling_holds (most m : Mode) :
    (∀ flag file, start flag file most = some m → m.rank ≤ most.rank) ∧
    (∀ was flag, resume was flag most = some m → m.rank ≤ most.rank) ∧
    (∀ current openInCycle, (next current openInCycle most).rank ≤ most.rank) ∧
    (∀ wanted who unlocked answer,
      switch wanted who unlocked answer most = .to m → m.rank ≤ most.rank) := by
  have hs : ∀ flag file, start flag file most = some m → m.rank ≤ most.rank := by
    intro flag file h
    rcases flag with _ | f
    · rcases file with _ | x <;> (try cases x) <;> cases most <;> cases m <;> revert h <;> decide
    · cases f <;> cases most <;> cases m <;> revert h <;> simp [start, within, Mode.rank]
  refine ⟨hs, ?_, ?_, ?_⟩
  · intro was flag h
    rcases flag with _ | f
    · cases was <;> cases most <;> cases m <;> revert h <;> decide
    · exact hs (some f) none h
  · intro current openInCycle
    cases current <;> cases openInCycle <;> cases most <;> decide
  · intro wanted who unlocked answer h
    rcases answer with _ | a <;> (try cases a) <;> cases wanted <;> cases who <;>
      cases unlocked <;> cases most <;> cases m <;> revert h <;> decide

/-- A project's word only lowers the ceiling. -/
theorem project_mode_only_narrows (folder : Option Mode) (p : Mode) (present : Bool) :
    (ceiling folder (some p) present).rank ≤ (ceiling folder none present).rank :=
  stricter_le_left _ _

/-- With no person at the terminal the ceiling is auto at most. -/
theorem absent_at_most_auto (folder project : Option Mode) :
    (ceiling folder project false).rank ≤ Mode.auto.rank :=
  Nat.le_trans (lowered_le _ _) (lowered_le _ _)

/-! ## Who switches, and how open is reached -/

/-- Only "keep it" writes into the operator's file. -/
theorem only_keep_writes (a : OpenAnswer) : keeps a = true ↔ a = .keep := by
  simp [keeps]

/-- The operator is heard by four ways and no other. -/
theorem operator_iff (a : Asker) :
    operator a = true ↔ a = .key ∨ a = .command ∨ a = .flag ∨ a = .ownFile := by
  cases a <;> simp [operator]

/-- Only the operator switches. -/
theorem switch_needs_operator (wanted : Mode) (who : Asker) (unlocked : Bool)
    (answer : Option OpenAnswer) (most m : Mode)
    (h : switch wanted who unlocked answer most = .to m) :
    (who = .key ∨ who = .command ∨ who = .flag ∨ who = .ownFile) ∧ m = wanted := by
  rcases answer with _ | a <;> (try cases a) <;> cases wanted <;> cases who <;>
    cases unlocked <;> cases most <;> cases m <;> revert h <;> decide

/-- A switch opens only for the operator, where open is allowed, and only
where it was unlocked or the operator said yes to the box. -/
theorem open_needs_unlock (who : Asker) (unlocked : Bool) (answer : Option OpenAnswer)
    (most : Mode) (h : switch .open who unlocked answer most = .to .open) :
    (who = .key ∨ who = .command ∨ who = .flag ∨ who = .ownFile) ∧ most = .open ∧
      (unlocked = true ∨ answer = some .session ∨ answer = some .keep) := by
  rcases answer with _ | a <;> (try cases a) <;> cases who <;> cases unlocked <;>
    cases most <;> revert h <;> decide

/-- Shift+Tab reaches open only when it is one of its stops. -/
theorem key_never_unlocks (current most : Mode) (openInCycle : Bool)
    (h : next current openInCycle most = .open) : openInCycle = true := by
  cases current <;> cases openInCycle <;> cases most <;> revert h <;> decide

/-- A key reaches open only after the operator allowed it: open is one of
Shift+Tab's stops only where they allowed it in this session or their own
file keeps it. -/
theorem cycle_needs_allowance (allowed kept : Bool) (current most : Mode)
    (h : next current (inCycle allowed kept) most = .open) : allowed = true ∨ kept = true := by
  cases allowed <;> cases kept <;> cases current <;> cases most <;> revert h <;> decide

/-- A session starts open only by the flag: no file starts it there. -/
theorem open_starts_by_flag (flag file : Option Mode) (most : Mode)
    (h : start flag file most = some .open) : flag = some .open := by
  rcases flag with _ | f
  · rcases file with _ | x <;> (try cases x) <;> cases most <;> revert h <;> decide
  · cases f <;> cases most <;> revert h <;> simp [start, within, Mode.rank]

/-- A resume is open only by the flag given again. -/
theorem resume_never_open (was : Mode) (flag : Option Mode) (most : Mode)
    (h : resume was flag most = some .open) : flag = some .open := by
  rcases flag with _ | f
  · cases was <;> cases most <;> revert h <;> decide
  · exact open_starts_by_flag (some f) none most h

/-- A child is never looser than its session. -/
theorem child_mode_at_most_parent (session : Mode) :
    (childMode session).rank ≤ session.rank := Nat.le_refl _

end Calculus.Mode
