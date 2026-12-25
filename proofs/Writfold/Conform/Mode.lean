import Calculus.Mode
import Extracted.WritfoldCore.Native.Mode
import Writfold.Conform.Approval

/-!
# Which mode a session may be in, and who may change it (#1296)

`native::mode` implements `Calculus.Mode` for every mode, asker, answer and
ceiling. Reading the flags, the two files and the keys is the host's
(tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def askerOf : native.mode.Asker → Calculus.Mode.Asker
  | .Key => .key
  | .Command => .command
  | .Flag => .flag
  | .OwnFile => .ownFile
  | .Model => .model
  | .Tool => .tool
  | .Child => .child
  | .Project => .project
  | .Peer => .peer

def openAnswerOf : native.mode.OpenAnswer → Calculus.Mode.OpenAnswer
  | .Session => .session
  | .Keep => .keep
  | .No => .no

def turnedOf : native.mode.Turned → Calculus.Mode.Turned
  | .To m => .to (approvalModeOf m)
  | .Box => .box
  | .Declined => .declined
  | .AboveCeiling => .aboveCeiling
  | .NotTheOperator => .notTheOperator

theorem askerOf_onto (a : Calculus.Mode.Asker) : ∃ r, askerOf r = a := by
  cases a
  exacts [⟨.Key, rfl⟩, ⟨.Command, rfl⟩, ⟨.Flag, rfl⟩, ⟨.OwnFile, rfl⟩, ⟨.Model, rfl⟩,
    ⟨.Tool, rfl⟩, ⟨.Child, rfl⟩, ⟨.Project, rfl⟩, ⟨.Peer, rfl⟩]

theorem openAnswerOf_onto (a : Calculus.Mode.OpenAnswer) : ∃ r, openAnswerOf r = a := by
  cases a
  exacts [⟨.Session, rfl⟩, ⟨.Keep, rfl⟩, ⟨.No, rfl⟩]

@[step]
theorem mode_rank_implements (x : native.approval.Mode) :
    native.mode.rank x ⦃ r => r.val = (approvalModeOf x).rank ⦄ := by
  cases x <;> simp [native.mode.rank, WP.spec_ok, approvalModeOf, Calculus.Approval.Mode.rank]

@[step]
theorem mode_stricter_implements (a b : native.approval.Mode) :
    native.mode.stricter a b ⦃ r =>
      approvalModeOf r = Calculus.Mode.stricter (approvalModeOf a) (approvalModeOf b) ⦄ := by
  cases a <;> cases b <;>
    simp [native.mode.stricter, native.mode.rank, WP.spec_ok, approvalModeOf,
      Calculus.Mode.stricter, Calculus.Approval.Mode.rank]

@[step]
theorem mode_within_implements (m most : native.approval.Mode) :
    native.mode.within m most ⦃ b =>
      b = Calculus.Mode.within (approvalModeOf m) (approvalModeOf most) ⦄ := by
  cases m <;> cases most <;>
    simp [native.mode.within, native.mode.rank, WP.spec_ok, approvalModeOf,
      Calculus.Mode.within, Calculus.Approval.Mode.rank]

@[step]
theorem mode_ceiling_implements (folder project : Option native.approval.Mode) (present : Bool) :
    native.mode.ceiling folder project present ⦃ r =>
      approvalModeOf r = Calculus.Mode.ceiling (folder.map approvalModeOf)
        (project.map approvalModeOf) present ⦄ := by
  rcases folder with _ | f <;> (try cases f) <;> rcases project with _ | p <;> (try cases p) <;>
    cases present <;>
    simp [native.mode.ceiling, native.mode.stricter, native.mode.rank, WP.spec_ok,
      approvalModeOf, Calculus.Mode.ceiling, Calculus.Mode.lowered, Calculus.Mode.stricter,
      Calculus.Approval.Mode.rank]

@[step]
theorem mode_operator_implements (a : native.mode.Asker) :
    native.mode.operator a ⦃ b => b = Calculus.Mode.operator (askerOf a) ⦄ := by
  cases a <;> simp [native.mode.operator, WP.spec_ok, askerOf, Calculus.Mode.operator]

@[step]
theorem mode_in_cycle_implements (allowed kept : Bool) :
    native.mode.in_cycle allowed kept ⦃ b => b = Calculus.Mode.inCycle allowed kept ⦄ := by
  cases allowed <;> cases kept <;>
    simp [native.mode.in_cycle, WP.spec_ok, Calculus.Mode.inCycle]

@[step]
theorem mode_keeps_implements (a : native.mode.OpenAnswer) :
    native.mode.keeps a ⦃ b => b = Calculus.Mode.keeps (openAnswerOf a) ⦄ := by
  cases a <;> simp [native.mode.keeps, WP.spec_ok, openAnswerOf, Calculus.Mode.keeps]

@[step]
theorem mode_next_implements (current : native.approval.Mode) (cycle : Bool)
    (most : native.approval.Mode) :
    native.mode.next current cycle most ⦃ r =>
      approvalModeOf r = Calculus.Mode.next (approvalModeOf current) cycle
        (approvalModeOf most) ⦄ := by
  cases current <;> cases cycle <;> cases most <;>
    simp [native.mode.next, native.mode.within, native.mode.rank, WP.spec_ok, approvalModeOf,
      Calculus.Mode.next, Calculus.Mode.step, Calculus.Mode.within, Calculus.Approval.Mode.rank]

@[step]
theorem mode_switch_implements (wanted : native.approval.Mode) (who : native.mode.Asker)
    (unlocked : Bool) (answer : Option native.mode.OpenAnswer) (most : native.approval.Mode) :
    native.mode.switch wanted who unlocked answer most ⦃ r =>
      turnedOf r = Calculus.Mode.switch (approvalModeOf wanted) (askerOf who) unlocked
        (answer.map openAnswerOf) (approvalModeOf most) ⦄ := by
  unfold native.mode.switch Calculus.Mode.switch
  step as ⟨o, ho⟩
  rw [← ho]
  cases o <;> simp only [Bool.false_eq_true, ↓reduceIte, Bool.not_false, Bool.not_true]
  · simp [WP.spec_ok, turnedOf]
  · step as ⟨w, hw⟩
    rw [← hw]
    cases w <;> simp only [Bool.false_eq_true, ↓reduceIte, Bool.not_false, Bool.not_true]
    · simp [WP.spec_ok, turnedOf]
    · rcases answer with _ | a <;> (try cases a) <;> cases wanted <;> cases unlocked <;>
        simp [WP.spec_ok, approvalModeOf, openAnswerOf, turnedOf]

@[step]
theorem mode_start_implements (flag file : Option native.approval.Mode)
    (most : native.approval.Mode) :
    native.mode.start flag file most ⦃ r =>
      r.map approvalModeOf = Calculus.Mode.start (flag.map approvalModeOf)
        (file.map approvalModeOf) (approvalModeOf most) ⦄ := by
  rcases flag with _ | f <;> (try cases f) <;> rcases file with _ | x <;> (try cases x) <;>
    cases most <;>
    simp [native.mode.start, native.mode.within, native.mode.stricter, native.mode.rank,
      WP.spec_ok, approvalModeOf, Calculus.Mode.start, Calculus.Mode.within,
      Calculus.Mode.stricter, Calculus.Approval.Mode.rank]

@[step]
theorem mode_resume_implements (was : native.approval.Mode)
    (flag : Option native.approval.Mode) (most : native.approval.Mode) :
    native.mode.resume was flag most ⦃ r =>
      r.map approvalModeOf = Calculus.Mode.resume (approvalModeOf was)
        (flag.map approvalModeOf) (approvalModeOf most) ⦄ := by
  rcases flag with _ | f <;> (try cases f) <;> cases was <;> cases most <;>
    simp [native.mode.resume, native.mode.start, native.mode.within, native.mode.stricter,
      native.mode.rank, WP.spec_ok, approvalModeOf, Calculus.Mode.resume, Calculus.Mode.start,
      Calculus.Mode.within, Calculus.Mode.stricter, Calculus.Approval.Mode.rank]

@[step]
theorem mode_child_mode_implements (m : native.approval.Mode) :
    native.mode.child_mode m ⦃ r => approvalModeOf r = Calculus.Mode.childMode (approvalModeOf m) ⦄ := by
  simp [native.mode.child_mode, WP.spec_ok, Calculus.Mode.childMode]

end Writfold.Core.Conform
