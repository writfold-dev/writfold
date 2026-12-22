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

def landedOf : native.run.Landed → Calculus.Run.Landed
  | .Granted => .granted
  | .Outside => .outside
  | .Reserved => .reserved

def attributionOf : native.run.Attribution → Calculus.Run.Attribution
  | .Clean => .clean
  | .Changed n => .changed n.val
  | .Violation => .violation
  | .Unknown => .unknown

/-- The loop stops at the first change the command was not entitled to
make; past the end with none, a gap wins over a count. -/
theorem attribute_implements (changes : Slice native.run.Landed) (complete write : Bool) :
    native.run.attribute changes complete write ⦃ a =>
      attributionOf a = Calculus.Run.attribution (changes.val.map landedOf) complete write ⦄ := by
  unfold native.run.attribute native.run.attribute_loop
  apply loop.spec_decr_nat (fun i : Usize => changes.val.length - i.val)
    (fun i : Usize => i.val ≤ changes.val.length ∧
      ∀ k (hk : k < i.val) (hl : k < changes.val.length),
        ¬ Calculus.Run.Violates write (landedOf changes.val[k]))
  · rintro i ⟨hi, hnone⟩
    unfold native.run.attribute_loop.body
    dsimp only
    split
    · have hil : i.val < changes.val.length := by scalar_tac
      step as ⟨l, hl⟩
      have hmem : landedOf l ∈ changes.val.map landedOf := by
        rw [hl]; exact List.mem_map_of_mem (List.getElem_mem hil)
      have viol : ∀ x, x = landedOf l → Calculus.Run.Violates write x →
          Calculus.Run.attribution (changes.val.map landedOf) complete write = .violation := by
        intro x hx hv; subst hx; exact Calculus.Run.violation_survives_gap _ _ _ _ hmem hv
      cases l with
      | Granted =>
        cases write
        · simp only [Bool.false_eq_true, ite_false, WP.spec_ok]
          rw [viol _ rfl rfl]; rfl
        · simp only [ite_true]
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro k hk hkl
          by_cases hki : k < i.val
          · exact hnone k hki hkl
          · have : k = i.val := by scalar_tac
            subst this; rw [← hl]; simp [landedOf, Calculus.Run.Violates]
      | Outside => simp only [WP.spec_ok]; rw [viol _ rfl trivial]; rfl
      | Reserved => simp only [WP.spec_ok]; rw [viol _ rfl trivial]; rfl
    · have hall : (changes.val.map landedOf).any (fun x => decide (Calculus.Run.Violates write x))
          = false := by
        rw [List.any_eq_false]
        intro x hx
        obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hx
        obtain ⟨k, hk, rfl⟩ := List.getElem_of_mem hy
        have := hnone k (by scalar_tac) hk
        simpa only [decide_eq_true_eq] using this
      simp only [Calculus.Run.attribution, hall, Bool.false_eq_true, ite_false]
      cases complete
      · simp [WP.spec_ok, attributionOf]
      · simp only [ite_true, Bool.false_eq_true, ite_false]
        step as ⟨b, hb⟩
        split
        · rename_i he
          have : changes.val = [] := by simpa [Slice.len] using hb.mp he
          simp [WP.spec_ok, attributionOf, this]
        · rename_i he
          have : changes.val ≠ [] := fun h => he (hb.mpr (by simp [h]))
          simp [WP.spec_ok, attributionOf, this, Slice.len]
  · simp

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
