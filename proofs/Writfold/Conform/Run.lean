import Calculus.Run
import Extracted.WritfoldCore.Native.Run
import Writfold.Conform.Grants
import Writfold.Conform.Words

/-!
# One supervised command (#456)

`native::run::{admit, attribute, credits}` implement `Calculus.Run` for
every worker, grant set, containment fact, policy and change list.
Containment, observing the file system and supervising the process are
the host's: containment, not proof.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def workerOf : native.run.Worker → Calculus.Run.Worker
  | .ReadOnly => .readOnly
  | .Writer => .writer

def barredOf : native.run.Barred → Calculus.Run.Barred
  | .ReadOnly => .readOnly
  | .NoShell => .noShell
  | .Write => .write
  | .Network => .network
  | .Folder => .folder
  | .Outside => .outside
  | .Uncontained => .uncontained

def admissionOf : native.run.Admission → Calculus.Run.Admission
  | .Run w n f c => .run w n f c
  | .Refused b => .refused (barredOf b)

def approvedOf (a : native.run.Approved) : Calculus.Run.Approved :=
  ⟨a.write, a.network, a.folders, a.outside⟩

theorem run_admit_implements (worker : native.run.Worker) (held : native.grants.Grants)
    (contained : guard.Fact) (asked : native.run.Reach) (approved : native.run.Approved) :
    native.run.admit worker held contained asked approved ⦃ a =>
      admissionOf a = Calculus.Run.admit (workerOf worker) (grantsOf held) (factTri contained)
        asked.write asked.network asked.folders asked.outside (approvedOf approved) ⦄ := by
  rcases held with ⟨r, w, s, n, k, sk, sp, m, d, p⟩
  rcases asked with ⟨aw, an, af, ao⟩
  rcases approved with ⟨pw, pn, pf, po⟩
  -- Each step drops the cases a condition already decides.
  cases worker <;> cases s <;> cases ao <;> cases po <;>
    (try simp [native.run.admit, Calculus.Run.admit, native.grants.allows, grantsOf, workerOf,
      admissionOf, barredOf, approvedOf]) <;>
    cases aw <;> cases pw <;> cases w <;>
    (try simp [native.run.admit, Calculus.Run.admit, native.grants.allows, grantsOf, workerOf,
      admissionOf, barredOf, approvedOf]) <;>
    cases an <;> cases pn <;> cases n <;> cases af <;> cases pf <;> cases contained <;>
    simp [native.run.admit, Calculus.Run.admit, native.grants.allows, grantsOf, workerOf,
      factTri, admissionOf, barredOf, approvedOf]

def reachOf (r : native.run.Reach) : Calculus.Run.Reach :=
  ⟨r.write, r.network, r.folders, r.outside⟩

/-- What a call reaches with the work folders read as the tree. -/
theorem run_with_work_implements (asked : native.run.Reach) (covered writes : Bool) :
    native.run.with_work asked covered writes ⦃ r =>
      reachOf r = Calculus.Run.withWork (reachOf asked) covered writes ⦄ := by
  rcases asked with ⟨w, n, f, o⟩
  cases covered <;> cases writes <;> cases w <;>
    simp [native.run.with_work, Calculus.Run.withWork, reachOf, WP.spec_ok]

def landedOf : native.run.Landed → Calculus.Run.Landed
  | .Granted => .granted
  | .Outside => .outside
  | .Reserved => .reserved
  | .Unguarded => .unguarded

def attributionOf : native.run.Attribution → Calculus.Run.Attribution
  | .Clean => .clean
  | .Changed n => .changed n.val
  | .Violation => .violation
  | .Unknown => .unknown
  | .Beside n => .beside n.val

def containedOf : native.run.Ran → Bool
  | .Contained => true
  | .Open => false

def attributedOf (a : native.run.Attributed) : Calculus.Run.Attributed :=
  ⟨attributionOf a.own, a.elsewhere.val⟩

theorem could_implements (contained write : Bool) (l : native.run.Landed) :
    native.run.could contained write l ⦃ b =>
      b = Calculus.Run.could contained write (landedOf l) ⦄ := by
  cases contained <;> cases write <;> cases l <;>
    simp [native.run.could, Calculus.Run.could, landedOf]

theorem violates_spec (write : Bool) (l : native.run.Landed) :
    native.run.violates write l ⦃ b =>
      b = decide (Calculus.Run.Violates write (landedOf l)) ⦄ := by
  cases write <;> cases l <;>
    simp [native.run.violates, Calculus.Run.Violates, landedOf] <;> rfl

/-- The loop counts the changes the command could have made and whether one
of them was not its to make. -/
theorem attribute_loop_spec (changes : Slice native.run.Landed) (write contained : Bool) :
    native.run.attribute_loop changes write contained 0#usize 0#usize false ⦃ r =>
      let kept := (changes.val.map landedOf).filter (Calculus.Run.could contained write)
      r.1.val = kept.length ∧ r.2 = kept.any (fun l => decide (Calculus.Run.Violates write l)) ∧
        r.1.val ≤ changes.val.length ⦄ := by
  unfold native.run.attribute_loop
  let kept := fun n =>
    ((changes.val.map landedOf).take n).filter (Calculus.Run.could contained write)
  have step_take : ∀ k (h : k < changes.val.length),
      kept (k + 1) = kept k ++ [landedOf changes.val[k]].filter (Calculus.Run.could contained write) := by
    intro k h
    have h' : k < (changes.val.map landedOf).length := by simpa using h
    simp only [kept, List.take_succ_eq_append_getElem h', List.filter_append, List.getElem_map]
  apply loop.spec_decr_nat (fun s : Usize × Usize × Bool => changes.val.length - s.1.val)
    (fun s : Usize × Usize × Bool => s.1.val ≤ changes.val.length ∧
      s.2.1.val = (kept s.1.val).length ∧ s.2.1.val ≤ s.1.val ∧
      s.2.2 = (kept s.1.val).any (fun l => decide (Calculus.Run.Violates write l)))
  · rintro ⟨i, n, bad⟩ ⟨hi, hn, hni, hbad⟩
    simp only at hi hn hni hbad
    unfold native.run.attribute_loop.body
    dsimp only
    split
    · have hil : i.val < changes.val.length := by scalar_tac
      step as ⟨l, hl⟩
      step with could_implements as ⟨b, hb⟩
      have next := step_take i.val hil
      rw [← hl] at next
      cases b
      · have next' : kept (i.val + 1) = kept i.val := by
          rw [next]; simp [hb.symm]
        simp only [Bool.false_eq_true, ite_false, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨by omega, ?_, by omega, ?_, by omega⟩
        · rw [hj, next']; exact hn
        · rw [hj, next']; exact hbad
      · have next' : kept (i.val + 1) = kept i.val ++ [landedOf l] := by
          rw [next]; simp [hb.symm]
        simp only [ite_true]
        step as ⟨m, hm⟩
        step with violates_spec as ⟨v, hv⟩
        cases v
        all_goals
          simp only [Bool.false_eq_true, ite_false, ite_true, bind_tc_ok]
          step as ⟨j, hj⟩
          refine ⟨by omega, ?_, by omega, ?_, by omega⟩
          · rw [hj, next', List.length_append]; simp [hm, hn]
          · rw [hj, next', List.any_append]; simp [hv.symm, hbad]
    · have hlen : i.val = changes.val.length := by scalar_tac
      have all : (changes.val.map landedOf).take i.val = changes.val.map landedOf :=
        List.take_of_length_le (by simp [hlen])
      simp only [WP.spec_ok]
      refine ⟨?_, ?_, by scalar_tac⟩
      · simpa only [kept, all] using hn
      · simpa only [kept, all] using hbad
  · simp [kept]

theorem attribute_implements (changes : Slice native.run.Landed)
    (complete write : Bool) (ran : native.run.Ran) :
    native.run.attribute changes complete write ran ⦃ a =>
      attributedOf a =
        Calculus.Run.attributed (changes.val.map landedOf) complete write (containedOf ran) ⦄ := by
  unfold native.run.attribute
  cases ran <;> simp only [containedOf, bind_tc_ok]
  · step with attribute_loop_spec as ⟨mine, bad, hn, hbad, hle⟩
    have split := Calculus.Run.split_length (Calculus.Run.could true write) (changes.val.map landedOf)
    rw [List.length_map] at split
    have zero : mine = 0#usize ↔
        (changes.val.map landedOf).filter (Calculus.Run.could true write) = [] := by
      rw [← List.length_eq_zero_iff, ← hn]
      exact ⟨fun h => by simp [h], fun h => by scalar_tac⟩
    cases complete <;> cases bad
    all_goals
      by_cases h : mine = 0#usize
    all_goals
      simp only [h, Bool.false_eq_true, ite_false, ite_true, bind_tc_ok]
      step as ⟨i1, hi1⟩
      cases hk : (changes.val.map landedOf).filter (Calculus.Run.could true write)
      all_goals
        rw [hk] at hn split hbad zero
        simp [attributedOf, attributionOf, Calculus.Run.attributed, Calculus.Run.told,
          Calculus.Run.attribution, Calculus.Run.besides, hk, ← hbad]
      all_goals
        simp only [List.length_nil, List.length_cons] at hn split
        scalar_tac
  · step with attribute_loop_spec as ⟨mine, bad, hn, hbad, hle⟩
    have split := Calculus.Run.split_length (Calculus.Run.could false write) (changes.val.map landedOf)
    rw [List.length_map] at split
    have zero : mine = 0#usize ↔
        (changes.val.map landedOf).filter (Calculus.Run.could false write) = [] := by
      rw [← List.length_eq_zero_iff, ← hn]
      exact ⟨fun h => by simp [h], fun h => by scalar_tac⟩
    cases complete <;> cases bad
    all_goals
      by_cases h : mine = 0#usize
    all_goals
      simp only [h, Bool.false_eq_true, ite_false, ite_true, bind_tc_ok]
      step as ⟨i1, hi1⟩
      cases hk : (changes.val.map landedOf).filter (Calculus.Run.could false write)
      all_goals
        rw [hk] at hn split hbad zero
        simp [attributedOf, attributionOf, Calculus.Run.attributed, Calculus.Run.told,
          Calculus.Run.attribution, Calculus.Run.besides, hk, ← hbad]
      all_goals
        simp only [List.length_nil, List.length_cons] at hn split
        scalar_tac

def producerOf : native.run.Producer → Calculus.Run.Producer
  | .Gate => .gate
  | .Command => .command
  | .Tool => .tool

theorem credits_implements (p : native.run.Producer) :
    native.run.credits p ⦃ b => b = Calculus.Run.credits (producerOf p) ⦄ := by
  cases p <;> simp [native.run.credits, Calculus.Run.credits, producerOf]

def doorOf : native.run.Door → Calculus.Run.Door
  | .Agent => .agent
  | .Cli => .cli

def shutOf : native.run.Shut → Calculus.Run.Shut
  | .Undeclared => .undeclared
  | .Unavailable => .unavailable
  | .Network => .network

def planOf : native.run.Plan → Calculus.Run.Plan
  | .Contained n => .contained n
  | .Open => .open
  | .Refused w => .refused (shutOf w)

theorem gate_plan_implements (door : native.run.Door) (available declared network approved : Bool) :
    native.run.gate_plan door available declared network approved ⦃ p =>
      planOf p = Calculus.Run.gatePlan (doorOf door) available declared network approved ⦄ := by
  cases door <;> cases available <;> cases declared <;> cases network <;> cases approved <;>
    simp [native.run.gate_plan, Calculus.Run.gatePlan, doorOf, planOf, shutOf]

end Writfold.Core.Conform
