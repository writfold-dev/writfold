import Extracted.WritfoldCore.Plan
import Extracted.WritfoldCore.Plan.Adopt
import Extracted.WritfoldCore.Types
import Writfold.Bytes
import Writfold.Plan
import Writfold.Premise

/-!
# Premise adoption (#327)

Theorems over the Aeneas translation of `writfold_core::plan::adopt`
(`docs/rfcs/2026-12-02-premise-pins.md`, "Adoption: implementation
amendment"): a person may adopt the present revision of one premise of one
done step, on the record. The six named in the
[journey RFC](../../docs/rfcs/2026-12-02-knowledge-journey-completion.md)
each unfold the function they are about, so a mutant of that function
breaks the theorem itself.

- `rebind_requires_resolved_selection` (`check`): an adoption is written
  only for a premise the step's done event recorded, whose record resolves
  now, at the revision the request names, other than the one in force.
- `rebind_is_local` (`names`): an adoption applies to exactly the step and
  the record it names; `in_force_spec`: the newest such adoption is the one
  in force, none when none names it.
- `rebind_preserves_history` (`read`): the completion's own reading is the
  recorded revision's pin, whatever was adopted.
- `rebind_does_not_satisfy_gate` (`read`): a premise reads held only at
  the revision in force, compared byte for byte with the record as it is
  now; an adoption never makes a moved or unresolved premise hold.
  `rebind_keeps_gates_owed`: a gate that no longer holds keeps a done step
  stale whatever its premises read.
- `rebind_does_not_rewind` (`check`): only a done step is adopted for, and
  a done step is never the current one.
- `rebind_not_mechanical_evidence` (`read`): a reading under an adoption
  says so; without one it is the completion's own, unchanged.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Adopt

/-! ## `names` and `in_force` -/

/-- An adoption applies to exactly the step and the record it names, byte
for byte: an adoption of the same record on another step, of another record
on this step, or of anything in another run (whose adoptions are never
listed here) changes nothing else. -/
theorem rebind_is_local (a : plan.adopt.Named) (s r : Slice U8) :
    plan.adopt.names a s r ⦃ b => b = true ↔ a.step.val = s.val ∧ a.record.val = r.val ⦄ := by
  have hd : ∀ v : alloc.vec.Vec U8, (alloc.vec.Vec.deref v).val = v.val := by
    intro v; simp [alloc.vec.Vec.deref, Slice.from_val]
  unfold plan.adopt.names
  step with Writfold.Core.same_spec as ⟨ b1, h1 ⟩
  rw [hd] at h1
  split
  · rename_i hb
    have hs : a.step.val = s.val := h1.mp hb
    step with Writfold.Core.same_spec as ⟨ b2, h2 ⟩
    rw [hd] at h2
    constructor
    · intro hb2; exact ⟨hs, h2.mp hb2⟩
    · rintro ⟨_, hr⟩; exact h2.mpr hr
  · rename_i hb
    simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_and]
    intro hs; exact absurd (h1.mpr hs) hb

/-- `names` never fails. -/
theorem names_total (a : plan.adopt.Named) (s r : Slice U8) :
    plan.adopt.names a s r ⦃ _ => True ⦄ :=
  WP.spec_mono (rebind_is_local a s r) (fun _ _ => trivial)

/-- Whether an adoption names this step and record, on the model. -/
def namesB (s r : List U8) (a : plan.adopt.Named) : Bool :=
  decide (a.step.val = s ∧ a.record.val = r)

/-- `in_force`'s answer: the greatest index of an adoption that names the
step and record, or none when none does. -/
def InForce (s r : List U8) (xs : List plan.adopt.Named) : Option Usize → Prop
  | some i => ∃ h : i.val < xs.length, namesB s r xs[i.val] = true ∧
      ∀ j (hj : j < xs.length), i.val < j → namesB s r xs[j] = false
  | none => ∀ a ∈ xs, namesB s r a = false

theorem in_force_loop_spec (s r : Slice U8) (xs : Slice plan.adopt.Named) (i : Usize)
    (hi : i.val ≤ xs.val.length)
    (hnewer : ∀ j (hj : j < xs.val.length), i.val ≤ j → namesB s.val r.val xs.val[j] = false) :
    plan.adopt.in_force_loop s r xs i ⦃ o => InForce s.val r.val xs.val o ⦄ := by
  unfold plan.adopt.in_force_loop
  apply loop.spec_decr_nat (fun i : Usize => i.val)
    (fun i : Usize => i.val ≤ xs.val.length ∧
      ∀ j (hj : j < xs.val.length), i.val ≤ j → namesB s.val r.val xs.val[j] = false)
  · intro i ⟨hi, hnewer⟩
    unfold plan.adopt.in_force_loop.body
    split
    · step as ⟨ i1, hi1 ⟩
      step as ⟨ n, hn ⟩
      step with rebind_is_local as ⟨ b, hb ⟩
      have hnb : namesB s.val r.val xs.val[i1.val] = b := by
        rw [← hn]; unfold namesB; cases b <;> simp_all
      split
      · rename_i hbt
        simp only [WP.spec_ok, InForce]
        refine ⟨by scalar_tac, by rw [hnb]; exact hbt, ?_⟩
        intro j hj hij
        exact hnewer j hj (by scalar_tac)
      · rename_i hbf
        simp only [WP.spec_ok]
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hij
        by_cases hji : i1.val = j
        · subst hji; rw [hnb]; simpa using hbf
        · exact hnewer j hj (by scalar_tac)
    · simp only [WP.spec_ok, InForce]
      intro e he
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem he
      exact hnewer j hj (by scalar_tac)
  · exact ⟨hi, hnewer⟩

/-- The adoption in force is the newest that names the step and the
record; there is none exactly when none names them. -/
theorem in_force_spec (s r : Slice U8) (xs : Slice plan.adopt.Named) :
    plan.adopt.in_force s r xs ⦃ o => InForce s.val r.val xs.val o ⦄ := by
  unfold plan.adopt.in_force
  apply in_force_loop_spec
  · simp [Slice.len]
  · intro j hj hle
    simp [Slice.len] at hle
    omega

/-- `in_force` never fails. -/
theorem in_force_total (s r : Slice U8) (xs : Slice plan.adopt.Named) :
    plan.adopt.in_force s r xs ⦃ _ => True ⦄ :=
  WP.spec_mono (in_force_spec s r xs) (fun _ _ => trivial)

/-! ## `read` -/

/-- `read` on the model: the original is the recorded revision's pin; the
step reads by the adopted revision's pin when one is in force. -/
def readOf (r : List U8) (a : Option (List U8)) (p : Option (List U8)) : plan.adopt.Reading :=
  match a with
  | none => ⟨Premise.revisionOf r p, Premise.revisionOf r p, false⟩
  | some x => ⟨Premise.revisionOf r p, Premise.revisionOf x p, true⟩

theorem read_spec (r : Slice U8) (a p : Option (Slice U8)) :
    plan.adopt.read r a p ⦃ x => x = readOf r.val (a.map (·.val)) (p.map (·.val)) ⦄ := by
  unfold plan.adopt.read
  step with Premise.revision_spec as ⟨ o, ho ⟩
  cases a with
  | none => simp [readOf, ho]
  | some x =>
    step with Premise.revision_spec as ⟨ q, hq ⟩
    simp [readOf, ho, hq]

/-- History is kept: the completion's own reading is the pin of the
revision its done event recorded, against the present, whatever was
adopted since. Proved from the code of `read` itself. -/
theorem rebind_preserves_history (r : Slice U8) (a p : Option (Slice U8)) :
    plan.adopt.read r a p ⦃ x => x.original = Premise.revisionOf r.val (p.map (·.val)) ⦄ := by
  unfold plan.adopt.read
  step with Premise.revision_spec as ⟨ o, ho ⟩
  cases a with
  | none => simp [ho]
  | some x =>
    step with Premise.revision_total as ⟨ q ⟩
    simp [ho]

/-- An adoption is not a pass: a premise reads held only when the record
resolves now at exactly the revision in force (the adopted one, else the
recorded one), and something was recorded. Adopting a revision the record
no longer has, or a record that does not resolve, never holds. Proved from
the code of `read` itself. -/
theorem rebind_does_not_satisfy_gate (r : Slice U8) (a p : Option (Slice U8)) :
    plan.adopt.read r a p ⦃ x => x.now = .Held →
      ((a.map (·.val)).getD r.val ≠ [] ∧ p.map (·.val) = some ((a.map (·.val)).getD r.val)) ⦄ := by
  unfold plan.adopt.read
  step with Premise.revision_held_iff as ⟨ o, ho ⟩
  cases a with
  | none => simpa using ho.mp
  | some x =>
    step with Premise.revision_held_iff as ⟨ q, hq ⟩
    simp only [Option.map_some, Option.getD_some]
    exact hq.mp

/-- An adoption is a statement on the record, not a new check: a reading
says whether it stands on one, and without one it is the completion's own
reading unchanged. Proved from the code of `read` itself. -/
theorem rebind_not_mechanical_evidence (r : Slice U8) (a p : Option (Slice U8)) :
    plan.adopt.read r a p ⦃ x => x.adopted = a.isSome ∧ (a = none → x.now = x.original) ⦄ := by
  unfold plan.adopt.read
  step with Premise.revision_total as ⟨ o ⟩
  cases a with
  | none => simp
  | some x =>
    step with Premise.revision_total as ⟨ q ⟩
    simp

/-- `read` never fails. -/
theorem read_total (r : Slice U8) (a p : Option (Slice U8)) :
    plan.adopt.read r a p ⦃ _ => True ⦄ :=
  WP.spec_mono (read_spec r a p) (fun _ _ => trivial)

/-- A gate that no longer holds keeps a done step of the newest round
stale, whatever its premises read under their adoptions: an adoption never
stands in for a gate. A corollary of `Premise.stale_spec`. -/
theorem rebind_keeps_gates_owed (n : plan.Node) (met : Slice Bool) (ps : Slice pin.Pin)
    (hd : n.done = true) (hm : false ∈ met.val) :
    plan.premise.stale n met false ps ⦃ b => b = true ⦄ := by
  apply WP.spec_mono (Premise.stale_spec n met false ps)
  intro b hb
  exact hb.mpr ⟨rfl, hd, Or.inl hm⟩

/-! ## `check` -/

/-- Whether an adoption may be written, on the model, refusal by refusal in
the fixed order. -/
theorem check_spec (w : Bool) (n : plan.Node) (sup d : Bool) (f : Slice U8)
    (p : Option (Slice U8)) (a : Bool) :
    plan.adopt.check w n sup d f p a ⦃ res => match res with
      | .Ok _ => w = true ∧ n.done = true ∧ sup = false ∧ d = true ∧ a = true ∧
          ∃ x, p = some x ∧ x.val ≠ f.val
      | .Err .Closed => w = false
      | .Err .NotDone => w = true ∧ n.done = false
      | .Err .Superseded => w = true ∧ n.done = true ∧ sup = true
      | .Err .Undeclared => w = true ∧ n.done = true ∧ sup = false ∧ d = false
      | .Err .Unresolved => w = true ∧ n.done = true ∧ sup = false ∧ d = true ∧ p = none
      | .Err .NotNamed => w = true ∧ n.done = true ∧ sup = false ∧ d = true ∧ p.isSome ∧ a = false
      | .Err .Same => w = true ∧ n.done = true ∧ sup = false ∧ d = true ∧ a = true ∧
          ∃ x, p = some x ∧ x.val = f.val ⦄ := by
  unfold plan.adopt.check
  cases w <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, true_and]
  rcases n with ⟨dn, sk⟩
  cases dn <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, true_and]
  cases sup <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, true_and]
  cases d <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, true_and]
  cases p with
  | none => simp
  | some x =>
    cases a
    · simp
    · simp only [↓reduceIte]
      step with Writfold.Core.same_spec as ⟨ b, hb ⟩
      split
      · rename_i h; try simp only [WP.spec_ok]
        exact ⟨x, rfl, (hb.mp h).symm⟩
      · rename_i h; try simp only [WP.spec_ok]
        exact ⟨x, rfl, fun e => h (hb.mpr e.symm)⟩

/-- An adoption is written only for a premise the step's done event
recorded (`d`, the selection the request names), whose record resolves
now, at the revision the request names (`a`), and which moved from the
revision in force. An unresolved target, an unnamed revision or an
undeclared premise is refused. Proved from the code of `check` itself. -/
theorem rebind_requires_resolved_selection (w : Bool) (n : plan.Node) (sup d : Bool)
    (f : Slice U8) (p : Option (Slice U8)) (a : Bool) :
    plan.adopt.check w n sup d f p a ⦃ res => res = .Ok () →
      d = true ∧ a = true ∧ ∃ x, p = some x ∧ x.val ≠ f.val ⦄ := by
  unfold plan.adopt.check
  cases w <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, reduceCtorEq, false_imp_iff]
  cases n.done <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, reduceCtorEq,
    false_imp_iff]
  cases sup <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, reduceCtorEq,
    false_imp_iff]
  cases d <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, reduceCtorEq, false_imp_iff]
  cases p with
  | none => simp
  | some x =>
    cases a
    · simp
    · simp only [↓reduceIte]
      step with Writfold.Core.same_spec as ⟨ b, hb ⟩
      split
      · simp
      · rename_i h; try simp only [WP.spec_ok]
        intro _
        exact ⟨x, rfl, fun e => h (hb.mpr e.symm)⟩

/-- An adoption never moves the cursor back: it is written only for a done
step, and a done step is never the current one, which reads only whether
each step is done or skipped. The adoption is no event of the fold, so the
steps the cursor reads are the ones it read before. Proved from the code of
`check` itself. -/
theorem rebind_does_not_rewind (w : Bool) (nodes : Slice plan.Node) (i : Nat)
    (hi : i < nodes.val.length) (sup d : Bool) (f : Slice U8) (p : Option (Slice U8))
    (a : Bool) :
    plan.adopt.check w nodes.val[i] sup d f p a ⦃ res => res = .Ok () →
      nodes.val[i].done = true ∧ Plan.cur nodes.val ≠ some i ⦄ := by
  have hcur : nodes.val[i].done = true → Plan.cur nodes.val ≠ some i := by
    intro hdone hc
    obtain ⟨_, hf, _⟩ := (Plan.leastFailing_some_iff _ _ _).mp hc
    simp [Plan.closedB, hdone] at hf
  unfold plan.adopt.check
  cases w <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, reduceCtorEq, false_imp_iff]
  split
  · rename_i hdone
    have hdone' : nodes.val[i].done = true := by simpa using hdone
    cases sup <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, reduceCtorEq,
      false_imp_iff]
    cases d <;> simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, reduceCtorEq,
      false_imp_iff]
    cases p with
    | none => simp
    | some x =>
      cases a
      · simp
      · simp only [↓reduceIte]
        step with Writfold.Core.same_spec as ⟨ b, _ ⟩
        split
        · simp
        · try simp only [WP.spec_ok]
          intro _; exact ⟨hdone', hcur hdone'⟩
  · simp

/-- `check` never fails. -/
theorem check_total (w : Bool) (n : plan.Node) (sup d : Bool) (f : Slice U8)
    (p : Option (Slice U8)) (a : Bool) :
    plan.adopt.check w n sup d f p a ⦃ _ => True ⦄ :=
  WP.spec_mono (check_spec w n sup d f p a) (fun _ _ => trivial)

end Writfold.Core.Adopt
