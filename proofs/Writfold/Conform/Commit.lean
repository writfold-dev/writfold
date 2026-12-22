import Calculus.Commit
import Extracted.WritfoldCore.Native.Commit
import Writfold.Conform.Approval
import Writfold.Conform.Grants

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

/-- The standing that governs an act, for every act and pair of standings. -/
theorem commit_governing_implements (act : native.commit.Act)
    (c p : native.approval.Standing) :
    native.commit.governing act c p ⦃ r =>
      approvalStandingOf r = Calculus.Commit.governing (commitActOf act) (approvalStandingOf c)
        (approvalStandingOf p) ⦄ := by
  cases act <;> simp [native.commit.governing, WP.spec_ok, commitActOf, Calculus.Commit.governing]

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
theorem commit_admit_implements (held : native.grants.Grants) (site : guard.Decision)
    (standing : native.approval.Standing) (paths : Slice native.commit.Place)
    (c : native.commit.Call) (a : Option native.commit.Approval) (present : Bool) :
    native.commit.admit held site standing paths c a present ⦃ r =>
      commitAdmissionOf r = Calculus.Commit.admit (grantsOf held) (decisionOf site)
        (approvalStandingOf standing) (paths.val.map commitPlaceOf) (commitCallOf c)
        (a.map commitApprovalOf) present ⦄ := by
  unfold native.commit.admit Calculus.Commit.admit
  apply WP.spec_bind (allows_implements held .Write)
  intro w hw
  simp only [effectOf] at hw
  cases w
  · simp [WP.spec_ok, ← hw, commitAdmissionOf, commitRefusalOf]
  · simp only [ite_true]
    apply WP.spec_bind (allows_implements held .Commit)
    intro k hk
    simp only [effectOf] at hk
    cases k
    · simp [WP.spec_ok, ← hk, commitAdmissionOf, commitRefusalOf]
    · simp only [ite_true, ← hw, ← hk, Bool.true_eq_false, or_self, ite_false]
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

end Writfold.Core.Conform
