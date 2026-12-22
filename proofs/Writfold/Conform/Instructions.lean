import Calculus.Instructions
import Extracted.WritfoldCore.Native.Instructions

/-!
# Which instruction files a session loads (#846)

`native::instructions::plan` answers for every candidate exactly as
`Calculus.Instructions.plan` does, for every list and every bound, and it
never fails: what is loaded is taken from the room only when it fits.
Finding the candidates, and the host's facts about each, are tested, not
proved.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def instructionNameOf : native.instructions.Name → Calculus.Instructions.Name
  | .Agents => .agents
  | .Claude => .claude

def instructionPlaceOf : native.instructions.Place → Calculus.Instructions.Place
  | .Project => .project
  | .Above => .above
  | .Config => .config

def candidateOf (c : native.instructions.Candidate) : Calculus.Instructions.Candidate :=
  { dir := c.dir.val, «name» := instructionNameOf c.«name», place := instructionPlaceOf c.place
    file := c.file.val, inside := c.inside, home := c.home, own := c.own, text := c.text
    size := c.size.val }

def instructionVerdictOf : native.instructions.Verdict → Calculus.Instructions.Verdict
  | .Load => .load
  | .Same => .same
  | .Beside => .beside
  | .Foreign => .foreign
  | .Outside => .outside
  | .Unreadable => .unreadable
  | .Large => .large
  | .Full => .full

theorem instructions_is_agents_spec (n : native.instructions.Name) :
    native.instructions.is_agents n ⦃ b => b = (instructionNameOf n == .agents) ⦄ := by
  cases n <;> simp [native.instructions.is_agents, instructionNameOf]

theorem instructions_has_agents_spec (all : Slice native.instructions.Candidate) (dir : Usize) :
    native.instructions.has_agents all dir ⦃ b =>
      b = Calculus.Instructions.hasAgents (all.val.map candidateOf) dir.val ⦄ := by
  unfold native.instructions.has_agents native.instructions.has_agents_loop
  apply loop.spec_decr_nat (fun i : Usize => all.val.length - i.val)
    (fun i : Usize => Calculus.Instructions.hasAgents ((all.val.drop i.val).map candidateOf) dir.val
      = Calculus.Instructions.hasAgents (all.val.map candidateOf) dir.val)
  · intro i inv
    unfold native.instructions.has_agents_loop.body
    dsimp only
    split
    · have hil : i.val < all.val.length := by scalar_tac
      step as ⟨c, hc⟩
      rw [List.drop_eq_getElem_cons hil, ← hc, List.map_cons] at inv
      simp only [Calculus.Instructions.hasAgents, List.any_cons] at inv ⊢
      by_cases hd : c.dir = dir
      · simp only [hd, ite_true]
        step with instructions_is_agents_spec as ⟨b, hb⟩
        by_cases hbt : b = true
        · have : (instructionNameOf c.«name» == .agents) = true := by rw [← hb]; exact hbt
          simp only [hbt, ite_true, WP.spec_ok]
          rw [← inv]
          simp [candidateOf, hd, this]
        · have hbf : (instructionNameOf c.«name» == .agents) = false := by
            rw [← hb]; simpa using hbt
          have hb0 : b = false := Bool.eq_false_iff.mpr hbt
          simp only [hb0, Bool.false_eq_true, ite_false]
          step as ⟨j, hj⟩
          refine ⟨?_, by clear hb hbt hb0 hbf; scalar_tac⟩
          rw [← inv, hj]
          simp [candidateOf, hbf]
      · have hd' : ¬ c.dir.val = dir.val := fun h => hd (by scalar_tac)
        simp only [hd, ite_false]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        rw [← inv, hj]
        simp [candidateOf, hd']
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simp only [WP.spec_ok]
      rw [← inv]
      simp [Calculus.Instructions.hasAgents]
  · simp

theorem instructions_has_spec (took : Slice Usize) (file : Usize) :
    native.instructions.has took file ⦃ b =>
      b = (took.val.map (·.val)).contains file.val ⦄ := by
  unfold native.instructions.has native.instructions.has_loop
  apply loop.spec_decr_nat (fun i : Usize => took.val.length - i.val)
    (fun i : Usize => ((took.val.drop i.val).map (·.val)).contains file.val
      = (took.val.map (·.val)).contains file.val)
  · intro i inv
    unfold native.instructions.has_loop.body
    dsimp only
    split
    · have hil : i.val < took.val.length := by scalar_tac
      step as ⟨x, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.contains_cons] at inv
      by_cases hd : x = file
      · simp only [hd, ite_true, WP.spec_ok]
        rw [← inv]
        simp [hd]
      · have hd' : ¬ file.val = x.val := fun h => hd (by scalar_tac)
        simp only [hd, ite_false]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        rw [← inv, hj]
        simp [hd']
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simp only [WP.spec_ok]
      rw [← inv]
      simp
  · simp

theorem instructions_placed_spec (c : native.instructions.Candidate) :
    native.instructions.placed c ⦃ v =>
      instructionVerdictOf v = Calculus.Instructions.placed (candidateOf c) ⦄ := by
  unfold native.instructions.placed Calculus.Instructions.placed
  cases hp : c.place <;> cases hi : c.inside <;> cases hh : c.home <;> cases ho : c.own <;>
    simp [candidateOf, instructionPlaceOf, instructionVerdictOf, hp, hi, hh, ho]

theorem instructions_fits_spec (c : native.instructions.Candidate) (most left : Usize) :
    native.instructions.fits c most left ⦃ v =>
      instructionVerdictOf v = Calculus.Instructions.fits (candidateOf c) most.val left.val ⦄ := by
  unfold native.instructions.fits Calculus.Instructions.fits
  by_cases ht : c.text = true
  · by_cases h1 : c.size > most
    · have h1' : most.val < c.size.val := by scalar_tac
      simp [candidateOf, instructionVerdictOf, ht, h1, h1']
    · have h1' : ¬ most.val < c.size.val := by scalar_tac
      by_cases h2 : c.size > left
      · have h2' : left.val < c.size.val := by scalar_tac
        simp [candidateOf, instructionVerdictOf, ht, h1, h1', h2, h2']
      · have h2' : ¬ left.val < c.size.val := by scalar_tac
        simp [candidateOf, instructionVerdictOf, ht, h1, h1', h2, h2']
  · simp [candidateOf, instructionVerdictOf, ht]

theorem instructions_judge_spec (all : Slice native.instructions.Candidate) (took : Slice Usize)
    (c : native.instructions.Candidate) (most left : Usize) :
    native.instructions.judge all took c most left ⦃ v =>
      instructionVerdictOf v = Calculus.Instructions.judge (all.val.map candidateOf)
        (took.val.map (·.val)) (candidateOf c) most.val left.val ⦄ := by
  unfold native.instructions.judge Calculus.Instructions.judge
  step with instructions_has_spec as ⟨b, hb⟩
  have hf : (candidateOf c).file = c.file.val := rfl
  have hdir : (candidateOf c).dir = c.dir.val := rfl
  have hn : (candidateOf c).«name» = instructionNameOf c.«name» := rfl
  rw [hf, hdir, hn, ← hb]
  by_cases hbt : b = true
  · simp [hbt, instructionVerdictOf]
  · have hbf : b = false := by simpa using hbt
    subst hbf
    simp only [Bool.false_eq_true, ite_false]
    step with instructions_is_agents_spec as ⟨a, ha⟩
    cases hc : c.«name» with
    | Agents =>
      have : a = true := by rw [ha, hc]; rfl
      subst this
      simp only [ite_true, instructionNameOf, reduceCtorEq, beq_iff_eq, Bool.and_eq_true,
        false_and, ite_false]
      step with instructions_placed_spec as ⟨p, hp⟩
      rw [← hp]
      cases p <;> simp only [instructionVerdictOf, WP.spec_ok]
      exact instructions_fits_spec c most left
    | Claude =>
      have : a = false := by rw [ha, hc]; rfl
      subst this
      simp only [Bool.false_eq_true, ite_false]
      step with instructions_has_agents_spec as ⟨h, hh⟩
      rw [← hh]
      cases h
      · simp only [Bool.false_eq_true, ite_false, Bool.and_false]
        step with instructions_placed_spec as ⟨p, hp⟩
        rw [← hp]
        cases p <;> simp only [instructionVerdictOf, WP.spec_ok]
        exact instructions_fits_spec c most left
      · simp [instructionNameOf, instructionVerdictOf]

theorem instructions_plan_spec (all : Slice native.instructions.Candidate) (most room : Usize) :
    native.instructions.plan all most room ⦃ r =>
      r.val.map instructionVerdictOf =
        Calculus.Instructions.plan (all.val.map candidateOf) most.val room.val ⦄ := by
  unfold native.instructions.plan native.instructions.plan_loop Calculus.Instructions.plan
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec native.instructions.Verdict × alloc.vec.Vec Usize × Usize × Usize =>
      all.val.length - p.2.2.2.val)
    (fun p : alloc.vec.Vec native.instructions.Verdict × alloc.vec.Vec Usize × Usize × Usize =>
      p.2.2.2.val ≤ all.val.length ∧ p.1.val.length = p.2.2.2.val ∧
      p.2.1.val.length ≤ p.2.2.2.val ∧
      p.1.val.map instructionVerdictOf ++
        Calculus.Instructions.go (all.val.map candidateOf) most.val
          ((all.val.drop p.2.2.2.val).map candidateOf) (p.2.1.val.map (·.val)) p.2.2.1.val =
        Calculus.Instructions.go (all.val.map candidateOf) most.val
          (all.val.map candidateOf) [] room.val)
  · rintro ⟨said, took, left, i⟩ ⟨hi, hs, ht, inv⟩
    dsimp only at hi hs ht inv
    unfold native.instructions.plan_loop.body
    dsimp only
    split
    · have hil : i.val < all.val.length := by scalar_tac
      step as ⟨c, hc⟩
      step with instructions_judge_spec as ⟨v, hv⟩
      rw [List.drop_eq_getElem_cons hil, ← hc, List.map_cons] at inv
      rw [Calculus.Instructions.go] at inv
      have hd : (alloc.vec.Vec.deref took).val = took.val := by
        simp [alloc.vec.Vec.deref, Slice.from_val]
      rw [hd] at hv
      rw [← hv] at inv
      have hsm : said.val.length < Usize.max := by scalar_tac
      have htm : took.val.length < Usize.max := by scalar_tac
      cases v
      case Load =>
        have hfit : c.size.val ≤ left.val :=
          (Calculus.Instructions.judge_load (hv.symm.trans rfl)).2.2.2.2.2
        simp only [instructionVerdictOf, ite_true] at inv
        dsimp only
        step with alloc.vec.Vec.push_spec as ⟨took1, htook⟩
        step as ⟨left1, hleft⟩
        step with alloc.vec.Vec.push_spec as ⟨said1, hsaid⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by simp [hsaid]; scalar_tac, by simp [htook]; scalar_tac, ?_,
          by scalar_tac⟩
        rw [← inv, hsaid, htook, hj]
        have hl : left1.val = left.val - c.size.val := by scalar_tac
        rw [hl]
        simp [instructionVerdictOf, candidateOf]
      all_goals
        simp only [instructionVerdictOf, reduceCtorEq, ite_false] at inv
        dsimp only
        step with alloc.vec.Vec.push_spec as ⟨said1, hsaid⟩
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, by simp [hsaid]; scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
        rw [← inv, hsaid, hj]
        simp [instructionVerdictOf]
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simp only [WP.spec_ok]
      simpa [Calculus.Instructions.go] using inv
  · simp

end Writfold.Core.Conform
