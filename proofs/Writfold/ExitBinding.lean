import Extracted.WritfoldCore.ExitBinding
import Writfold.Exits
/-!
# One event and its own checked receipt (#429)

Total correctness over the supplied history, counts, integrity facts, canonical
identities and joined premise bytes. No claims about parsing or authentication.
-/
open Aeneas Aeneas.Std Result
open writfold_core writfold_core.exit_binding

namespace Writfold.Core.ExitBinding

def agrees : gate.Standing → gate.Outcome → Bool
  | .Checked .Satisfied, .Pass | .Checked .Failed, .Fail | .Checked .Unknown, .Unknown => true
  | _, _ => false

def consistent (pin : ReferencePin) : Option ReferencePin → Bool
  | none => true
  | some other => decide (pin.reference.val = other.reference.val → pin.digest = other.digest)

abbrev eligible (w : ExpectedExit) (e : ExitEvent) (r : ExitReceipt) : Prop :=
  e.event_count = 1#u64 ∧ e.until_count = 1#u64 ∧ r.candidate_count = 1#u64 ∧
  e.intact ∧ r.intact ∧ r.retained_intact ∧
  w.run ≠ 0#u64 ∧ e.boundary.run = w.run ∧ r.run = w.run ∧
  w.parent ≠ 0#u64 ∧ e.boundary.parent = w.parent ∧ 2#u64 ≤ w.round ∧
  e.boundary.round = w.round ∧ w.gate ≠ 0#u64 ∧ e.boundary.gate = w.gate ∧
  r.gate = w.gate ∧ w.closure ≠ 0#u64 ∧ e.boundary.closure = w.closure ∧
  e.mechanical ∧ r.mechanical ∧ ¬r.record_subject ∧ ¬r.cross_repo_scope ∧
  agrees e.standing r.outcome ∧ e.repository ≠ 0#u64 ∧ e.repository = r.repository ∧
  e.scope ≠ 0#u64 ∧ e.scope = r.scope ∧ e.pin.digest ≠ 0#u64 ∧ e.pin.digest = r.pin.digest ∧
  r.subject.val ≠ []

def observed (want : Option ExpectedExit) (e : ExitEvent) (r : ExitReceipt)
    (peer : Option ReferencePin) : Option exits.Observation :=
  match want, r.inputs with
  | some w, some inputs =>
    if eligible w e r ∧
        (w.context.val ≠ [] ∧ w.context.val = e.boundary.context.val) ∧
        (e.definition.val ≠ [] ∧ e.definition.val = r.definition.val) ∧
        (e.pin.reference.val ≠ [] ∧ e.pin.reference.val = r.pin.reference.val) ∧
        consistent e.pin peer then
      some ⟨e.boundary.round, e.boundary.context, e.pin.reference, r.subject, inputs,
        r.definition, r.outcome⟩
    else none
  | _, _ => none

private def same : exits.Delta → Bool
  | .Same => true
  | _ => false

private theorem same_field (a b : List U8) :
    same (Exits.field a b) = true ↔ a ≠ [] ∧ a = b := by
  unfold Exits.field
  split_ifs <;> simp_all [same]

private theorem negative_flag (p : Prop) [Decidable p] (b : Bool) :
    (if p then ok false else ok b) = ok (decide (¬p ∧ b)) := by
  by_cases h : p <;> simp [h]

private theorem reject (p : Prop) [Decidable p] (x : Result (Option exits.Observation)) :
    (if p then ok none else x) = (if ¬p then x else ok none) := by
  by_cases h : p <;> simp [h]

private theorem flag (p : Prop) [Decidable p] (b : Bool) :
    (if p then ok b else ok false) = ok (decide (p ∧ b)) := by
  by_cases h : p <;> simp [h]

private theorem kept_flag {α : Type} (p : Prop) [Decidable p] (a : α) (b : Bool) :
    (if p then ok (a, b) else ok (a, false)) = ok (a, decide (p ∧ b)) := by
  by_cases h : p <;> simp [h]

private theorem group (p q : Prop) [Decidable p] [Decidable q]
    (x : Result (Option exits.Observation)) :
    (if p then (if q then x else ok none) else ok none) =
      (if p ∧ q then x else ok none) := by
  by_cases h : p <;> simp [h]

private theorem spec_if {p : Prop} [Decidable p] {x y : Result (Option exits.Observation)}
    {post : Option exits.Observation → Prop}
    (yes : p → WP.spec x post) (no : ¬p → WP.spec y post) :
    WP.spec (if p then x else y) post := by
  split <;> first | apply yes ‹_› | apply no ‹_›

set_option maxHeartbeats 2000000 in
theorem bind_exit_spec (want : Option ExpectedExit) (e : ExitEvent) (r : ExitReceipt)
    (peer : Option ReferencePin) :
    exit_binding.bind_exit want e r peer ⦃ o => o = observed want e r peer ⦄ := by
  cases want with
  | none => simp [bind_exit, observed]
  | some w =>
    cases hi : r.inputs with
    | none => simp [bind_exit, observed, hi]
    | some inputs =>
      simp only [bind_exit, hi, bne_iff_ne, alloc.vec.Vec.is_empty, alloc.vec.Vec.length,
        bind_ok, decide_eq_true_eq, List.length_eq_zero_iff, negative_flag, flag, kept_flag,
        reject, group, and_assoc]
      apply WP.spec_bind (Pₘ := fun b => b = agrees e.standing r.outcome)
      · cases e.standing with
        | Checked st => cases st <;> cases r.outcome <;> simp [agrees]
        | _ => cases r.outcome <;> simp [agrees]
      intro b hb
      simp only [hb, decide_eq_true_eq, and_assoc]
      apply spec_if
      case no =>
        intro h
        simp only [decide_eq_true_eq, and_assoc] at h
        have bad : ¬eligible w e r := h
        simp [observed, hi, bad]
      intro h
      simp only [decide_eq_true_eq, and_assoc] at h
      have good : eligible w e r := h
      simp only [observed, hi, eq_true good, true_and]
      clear h good
      iterate 3
        apply WP.spec_bind (Exits.delta_spec _ _)
        intro d hd
        apply WP.spec_bind (Pₘ := fun b => b = same d)
        · cases d <;> simp [same]
        intro b hb
        simp only [hb, hd, alloc.vec.Vec.deref, Slice.from_val, same_field]
        apply spec_if
        case no => intro bad; simp only [bad, false_and, ↓reduceIte, WP.spec_ok]
        intro okField
        simp only [eq_true okField, true_and]
      cases peer with
      | none => simp [consistent]
      | some other =>
        dsimp only
        split
        · rename_i hne
          apply WP.spec_bind (Exits.delta_spec _ _)
          intro d hd
          apply WP.spec_bind (Pₘ := fun b => b = same d)
          · cases d <;> simp [same]
          intro b hb
          simp only [hb, hd, Slice.from_val, same_field]
          split <;> simp_all [consistent]
          exact ‹¬r.pin.reference.val = [] → _› (okField.2 ▸ okField.1)
        · simp_all [consistent]

theorem bind_exit_total (want : Option ExpectedExit) (e : ExitEvent) (r : ExitReceipt)
    (peer : Option ReferencePin) : exit_binding.bind_exit want e r peer ⦃ _ => True ⦄ :=
  WP.spec_mono (bind_exit_spec want e r peer) (fun _ _ => trivial)

end Writfold.Core.ExitBinding
