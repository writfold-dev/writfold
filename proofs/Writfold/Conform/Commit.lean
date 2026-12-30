import Calculus.Commit
import Extracted.WritfoldCore.Native.Commit
import Writfold.Conform.Approval

/-!
# What a commit made by the host may do (#852)

`native::commit::{admit, covers, governing}` implement `Calculus.Commit` for
every grant set, site decision, standing, path list, call and answer.
Classifying a path, reading the branch, the digest and the Git commands are
the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def commitActOf : native.commit.Act → Calculus.Commit.Act
  | .Commit => .commit
  | .Push => .push
  | .Post => .post

def commitPlaceOf : native.commit.Place → Calculus.Commit.Place
  | .Inside => .inside
  | .Reserved => .reserved
  | .Outside => .outside
  | .Missing => .missing

def commitFreshOf (f : native.commit.Fresh) : Calculus.Commit.Fresh := ⟨f.well_formed, f.exists⟩

def commitCallOf (c : native.commit.Call) : Calculus.Commit.Call :=
  ⟨c.fresh.map commitFreshOf, c.branch.map (·.val), c.digest.val⟩

def commitApprovalOf : native.commit.Approval → Calculus.Commit.Approval
  | .Once d => .once d.val
  | .Session b => .session b.val

def commitRefusalOf : native.commit.Refusal → Calculus.Commit.Refusal
  | .Grant => .grant
  | .Empty => .empty
  | .Reserved => .reserved
  | .Outside => .outside
  | .Missing => .missing
  | .Name => .name
  | .Exists => .exists'
  | .Rule => .rule
  | .Off => .off
  | .Operator => .operator

def commitAdmissionOf : native.commit.Admission → Calculus.Commit.Admission
  | .Commit => .commit
  | .Ask => .ask
  | .Refuse why => .refuse (commitRefusalOf why)

/-- Whether a session approval covers an act on a branch. -/
@[step]
theorem commit_covers_implements (held : U64) (act : native.commit.Act) (branch : Option U64) :
    native.commit.covers held act branch ⦃ b =>
      b = Calculus.Commit.covers held.val (commitActOf act) (branch.map (·.val)) ⦄ := by
  unfold native.commit.covers
  cases act <;> rcases branch with _ | on <;>
    simp [WP.spec_ok, commitActOf, Calculus.Commit.covers]
  by_cases h : held = on
  · simp [h]
  · have : held.val ≠ on.val := fun e => h (UScalar.eq_of_val_eq e)
    simp [h, this]

/-- The loop stops at the first path a commit may not name. -/
theorem commit_paths_loop_spec (paths : Slice native.commit.Place) :
    native.commit.paths_flaw_loop paths 0#usize ⦃ r =>
      r.map commitRefusalOf =
        (paths.val.map commitPlaceOf).findSome? Calculus.Commit.Place.flaw ⦄ := by
  unfold native.commit.paths_flaw_loop
  apply loop.spec_decr_nat (fun i : Usize => paths.val.length - i.val)
    (fun i : Usize =>
      ((paths.val.drop i.val).map commitPlaceOf).findSome? Calculus.Commit.Place.flaw =
        (paths.val.map commitPlaceOf).findSome? Calculus.Commit.Place.flaw)
  · rintro i inv
    unfold native.commit.paths_flaw_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < paths.val.length := by scalar_tac
      step as ⟨p, hp⟩
      rw [List.drop_eq_getElem_cons hil, ← hp, List.map_cons, List.findSome?_cons] at inv
      cases p with
      | Inside =>
        simp only [commitPlaceOf, Calculus.Commit.Place.flaw] at inv
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj] using inv
      | Reserved => simp [WP.spec_ok, ← inv, commitPlaceOf, Calculus.Commit.Place.flaw, commitRefusalOf]
      | Outside => simp [WP.spec_ok, ← inv, commitPlaceOf, Calculus.Commit.Place.flaw, commitRefusalOf]
      | Missing => simp [WP.spec_ok, ← inv, commitPlaceOf, Calculus.Commit.Place.flaw, commitRefusalOf]
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simp [WP.spec_ok, ← inv]
  · simp

/-- What is wrong with the paths, for every list. -/
@[step]
theorem commit_paths_implements (paths : Slice native.commit.Place) :
    native.commit.paths_flaw paths ⦃ r =>
      r.map commitRefusalOf = Calculus.Commit.pathsFlaw (paths.val.map commitPlaceOf) ⦄ := by
  unfold native.commit.paths_flaw Calculus.Commit.pathsFlaw
  step as ⟨e, he⟩
  split
  · rename_i hb
    have hw : paths.val = [] := by simpa [he] using hb
    simp [WP.spec_ok, hw, commitRefusalOf]
  · rename_i hb
    have hw : paths.val ≠ [] := by simpa [he] using hb
    simpa [hw] using commit_paths_loop_spec paths

/-- What is wrong with the new branch. -/
@[step]
theorem commit_branch_implements (f : Option native.commit.Fresh) :
    native.commit.branch_flaw f ⦃ r =>
      r.map commitRefusalOf = Calculus.Commit.branchFlaw (f.map commitFreshOf) ⦄ := by
  unfold native.commit.branch_flaw
  rcases f with _ | ⟨w, e⟩
  · simp [WP.spec_ok, Calculus.Commit.branchFlaw]
  · cases w <;> cases e <;>
      simp [WP.spec_ok, Calculus.Commit.branchFlaw, commitFreshOf, commitRefusalOf]

/-- Whether an answer admits the call. -/
@[step]
theorem commit_answered_implements (site : guard.Decision) (c : native.commit.Call)
    (a : Option native.commit.Approval) :
    native.commit.answered site c a ⦃ b =>
      b = Calculus.Commit.answered (decisionOf site) (commitCallOf c)
        (a.map commitApprovalOf) ⦄ := by
  unfold native.commit.answered
  rcases a with _ | d | b
  · simp [WP.spec_ok, Calculus.Commit.answered]
  · by_cases h : d = c.digest
    · simp [WP.spec_ok, Calculus.Commit.answered, commitApprovalOf, commitCallOf, h]
    · have : d.val ≠ c.digest.val := fun e => h (UScalar.eq_of_val_eq e)
      simp [WP.spec_ok, Calculus.Commit.answered, commitApprovalOf, commitCallOf, h, this]
  · cases site
    · apply WP.spec_mono (commit_covers_implements b .Commit c.branch)
      intro r hr
      simp [hr, Calculus.Commit.answered, commitApprovalOf, commitCallOf, decisionOf, commitActOf]
    · simp [WP.spec_ok, Calculus.Commit.answered, commitApprovalOf, decisionOf]
    · simp [WP.spec_ok, Calculus.Commit.answered, commitApprovalOf, decisionOf]

/-- What the rules and the standing leave open. -/
theorem commit_judged_implements (site : guard.Decision) (standing : native.approval.Standing)
    (c : native.commit.Call) (a : Option native.commit.Approval) (present : Bool) :
    native.commit.judged site standing c a present ⦃ r =>
      commitAdmissionOf r = Calculus.Commit.judged (decisionOf site) (approvalStandingOf standing)
        (commitCallOf c) (a.map commitApprovalOf) present ⦄ := by
  unfold native.commit.judged
  cases site <;> cases standing <;>
    first
    | (simp [WP.spec_ok, Calculus.Commit.judged, decisionOf, approvalStandingOf,
        commitAdmissionOf, commitRefusalOf]; done)
    | (apply WP.spec_bind (commit_answered_implements _ c a)
       intro b hb
       simp only [decisionOf] at hb
       cases b <;> cases present <;>
         simp [WP.spec_ok, Calculus.Commit.judged, decisionOf, approvalStandingOf,
           commitAdmissionOf, commitRefusalOf, ← hb])

/-- Whether this exact commit may be made now. -/
theorem commit_admit_implements (can_write can_commit : Bool) (site : guard.Decision)
    (standing : native.approval.Standing) (paths : Slice native.commit.Place)
    (c : native.commit.Call) (a : Option native.commit.Approval) (present : Bool) :
    native.commit.admit can_write can_commit site standing paths c a present ⦃ r =>
      commitAdmissionOf r = Calculus.Commit.admit can_write can_commit (decisionOf site)
        (approvalStandingOf standing) (paths.val.map commitPlaceOf) (commitCallOf c)
        (a.map commitApprovalOf) present ⦄ := by
  unfold native.commit.admit Calculus.Commit.admit
  cases can_write
  · simp [WP.spec_ok, Std.bind_ok, commitAdmissionOf, commitRefusalOf]
  · cases can_commit
    · simp [WP.spec_ok, Std.bind_ok, commitAdmissionOf, commitRefusalOf]
    · simp only [Bool.true_eq_false, or_self, ite_false, ite_true, Std.bind_ok]
      apply WP.spec_bind (commit_paths_implements paths)
      intro p hp
      rw [← hp]
      cases p with
      | some why => simp [WP.spec_ok, commitAdmissionOf]
      | none =>
        simp only [Option.map_none]
        apply WP.spec_bind (commit_branch_implements c.fresh)
        intro f hf
        have hf' : Calculus.Commit.branchFlaw (commitCallOf c).fresh = f.map commitRefusalOf := by
          rw [hf]; rfl
        rw [hf']
        cases f with
        | some why => simp [WP.spec_ok, commitAdmissionOf]
        | none => simpa using commit_judged_implements site standing c a present

def pushCallOf (c : native.commit.PushCall) : Calculus.Commit.PushCall :=
  ⟨c.branch_exists, c.remote_exists, c.force, c.digest.val⟩

def pushAnswerOf (a : native.commit.PushAnswer) : Calculus.Commit.PushAnswer :=
  ⟨commitActOf a.act, commitApprovalOf a.approval⟩

def pushRefusalOf : native.commit.PushRefusal → Calculus.Commit.PushRefusal
  | .Grant => .grant
  | .Branch => .branch
  | .Remote => .remote
  | .Force => .force
  | .Rule => .rule
  | .Off => .off
  | .Operator => .operator

def pushAdmissionOf : native.commit.PushAdmission → Calculus.Commit.PushAdmission
  | .Push => .push
  | .Ask => .ask
  | .Refuse why => .refuse (pushRefusalOf why)

/-- Which standing governs an act (#858). -/
@[step]
theorem commit_act_standing_implements (act : native.commit.Act)
    (commit publish : native.approval.Standing) :
    native.commit.act_standing act commit publish ⦃ r =>
      approvalStandingOf r = Calculus.Commit.actStanding (commitActOf act)
        (approvalStandingOf commit) (approvalStandingOf publish) ⦄ := by
  unfold native.commit.act_standing
  cases act <;> simp [WP.spec_ok, commitActOf, Calculus.Commit.actStanding]

/-- Whether an answer admits this exact push (#858). -/
@[step]
theorem commit_push_answered_implements (c : native.commit.PushCall)
    (a : Option native.commit.PushAnswer) :
    native.commit.push_answered c a ⦃ b =>
      b = Calculus.Commit.pushAnswered (pushCallOf c) (a.map pushAnswerOf) ⦄ := by
  unfold native.commit.push_answered
  rcases a with _ | ⟨act, ap⟩
  · simp [WP.spec_ok, Calculus.Commit.pushAnswered]
  · cases act with
    | Commit => simp [WP.spec_ok, Calculus.Commit.pushAnswered, pushAnswerOf, commitActOf]
    | Post => simp [WP.spec_ok, Calculus.Commit.pushAnswered, pushAnswerOf, commitActOf]
    | Push =>
      cases ap with
      | Session b =>
        simp [WP.spec_ok, Calculus.Commit.pushAnswered, pushAnswerOf, commitActOf, commitApprovalOf]
      | Once d =>
        by_cases h : d = c.digest
        · simp [WP.spec_ok, Calculus.Commit.pushAnswered, pushAnswerOf, pushCallOf,
            commitActOf, commitApprovalOf, h]
        · have : d.val ≠ c.digest.val := fun e => h (UScalar.eq_of_val_eq e)
          simp [WP.spec_ok, Calculus.Commit.pushAnswered, pushAnswerOf, pushCallOf,
            commitActOf, commitApprovalOf, h, this]

/-- What the rules and the publish standing leave open for a push (#858). -/
theorem commit_push_judged_implements (site : guard.Decision)
    (standing : native.approval.Standing) (c : native.commit.PushCall)
    (a : Option native.commit.PushAnswer) (present : Bool) :
    native.commit.push_judged site standing c a present ⦃ r =>
      pushAdmissionOf r = Calculus.Commit.pushJudged (decisionOf site)
        (approvalStandingOf standing) (pushCallOf c) (a.map pushAnswerOf) present ⦄ := by
  unfold native.commit.push_judged
  cases site <;> cases standing <;>
    first
    | (simp [WP.spec_ok, Calculus.Commit.pushJudged, decisionOf, approvalStandingOf,
        pushAdmissionOf, pushRefusalOf]; done)
    | (apply WP.spec_bind (commit_push_answered_implements c a)
       intro b hb
       cases b <;> cases present <;>
         simp [WP.spec_ok, Calculus.Commit.pushJudged, decisionOf, approvalStandingOf,
           pushAdmissionOf, pushRefusalOf, ← hb])

/-- Whether this exact push may be made now (#858). -/
theorem commit_admit_push_implements (can_publish : Bool) (site : guard.Decision)
    (commit_standing publish_standing : native.approval.Standing)
    (c : native.commit.PushCall) (a : Option native.commit.PushAnswer) (present : Bool) :
    native.commit.admit_push can_publish site commit_standing publish_standing c a present ⦃ r =>
      pushAdmissionOf r = Calculus.Commit.admitPush can_publish (decisionOf site)
        (approvalStandingOf commit_standing) (approvalStandingOf publish_standing)
        (pushCallOf c) (a.map pushAnswerOf) present ⦄ := by
  unfold native.commit.admit_push Calculus.Commit.admitPush
  cases can_publish
  · simp [WP.spec_ok, pushAdmissionOf, pushRefusalOf]
  · cases hbe : c.branch_exists
    · simp [WP.spec_ok, pushCallOf, hbe, pushAdmissionOf, pushRefusalOf]
    · cases hre : c.remote_exists
      · simp [WP.spec_ok, pushCallOf, hbe, hre, pushAdmissionOf, pushRefusalOf]
      · cases hf : c.force
        · simp only [Bool.false_eq_true, ↓reduceIte, pushCallOf, hbe, hre, hf]
          step with commit_act_standing_implements as ⟨s, hs⟩
          apply WP.spec_mono (commit_push_judged_implements site s c a present)
          intro r hr
          simpa [hs, commitActOf, pushCallOf, hbe, hre, hf] using hr
        · simp [WP.spec_ok, pushCallOf, hbe, hre, hf, pushAdmissionOf, pushRefusalOf]

end Writfold.Core.Conform
