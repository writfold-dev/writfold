import Calculus.Word
import Calculus.Referent
/-!
# Law I: a gate's declared inputs (#116, docs/rfcs/2026-12-04-gate-inputs.md)

A command gate may declare the files and directories its checker reads
beside its definition. What the definition means is then its text and the
inventory of those inputs: every member's path (membership) and bytes.

- An inventory binds only when it read whole: every declared input was
  listed and every member read. One that did not read is a remainder
  (law U): `unknown`, never `no` and never an empty inventory.
- The inputs held across a run when they read whole again afterwards, with
  the same members and the same bytes. A changed membership or changed
  bytes is a claim of change (`no`); inputs that no longer read are
  `unknown`.
- A run's word under its inputs is `settle`d: inputs that did not hold
  withhold it, as a subject that moved does.
- A result is about the present definition only when the present inputs
  read whole and are the ones it was made under. A historical result is
  never rewritten: what changes is whether it is about the present.
-/
namespace Calculus

/-- One flag as a word: read (`yes`) or not read (`unknown`). Not reading
is never a claim that something is absent or changed. -/
def readTri : Bool → Tri
  | true => .yes
  | false => .unknown

/-- Law I: whether a gate's declared inputs read whole: `Tri.all` over one
flag per declared input (it was listed) and one per member (it read). -/
def inputsRead (listed members : List Bool) : Tri :=
  Tri.all ((listed ++ members).map readTri)

/-- The inputs read whole exactly when every input was listed and every
member read. -/
theorem inputs_read_iff (listed members : List Bool) :
    inputsRead listed members = .yes ↔
      (∀ b ∈ listed, b = true) ∧ ∀ b ∈ members, b = true := by
  unfold inputsRead
  rw [Tri.all_eq_yes]
  constructor
  · intro h
    refine ⟨fun b hb => ?_, fun b hb => ?_⟩
    · have := h (readTri b) (List.mem_map.mpr ⟨b, List.mem_append_left _ hb, rfl⟩)
      cases b
      · exact absurd this (by decide)
      · rfl
    · have := h (readTri b) (List.mem_map.mpr ⟨b, List.mem_append_right _ hb, rfl⟩)
      cases b
      · exact absurd this (by decide)
      · rfl
  · rintro ⟨hl, hm⟩ t ht
    obtain ⟨b, hb, rfl⟩ := List.mem_map.mp ht
    rcases List.mem_append.mp hb with h | h
    · rw [hl b h]; rfl
    · rw [hm b h]; rfl

/-- Law U at the inputs: an input that was not listed, or a member that
did not read, leaves the inventory `unknown`: never `yes`, and never `no`,
so it is a remainder and not an empty or changed inventory. -/
theorem unread_input_unknown {listed members : List Bool}
    (h : false ∈ listed ∨ false ∈ members) : inputsRead listed members = .unknown := by
  have hno : inputsRead listed members ≠ .no := by
    unfold inputsRead
    rw [ne_eq, Tri.all_eq_no]
    intro hm
    obtain ⟨b, _, hb⟩ := List.mem_map.mp hm
    cases b <;> simp [readTri] at hb
  have hyes : inputsRead listed members ≠ .yes := by
    unfold inputsRead
    rw [ne_eq, Tri.all_eq_yes]
    intro hall
    have hf : false ∈ listed ++ members := by
      rcases h with h | h
      · exact List.mem_append_left _ h
      · exact List.mem_append_right _ h
    exact absurd (hall (readTri false) (List.mem_map.mpr ⟨false, hf, rfl⟩)) (by decide)
  cases hr : inputsRead listed members
  · exact absurd hr hyes
  · exact absurd hr hno
  · rfl

/-- A gate that declares no input reads whole, as before inputs existed. -/
theorem no_inputs_read : inputsRead [] [] = .yes := rfl

variable {α : Type} [DecidableEq α]

/-- Whether the inputs held across a run: read whole again afterwards
(`wholeAfter`), the same member paths and the same bytes. Inputs that no
longer read are `unknown`; another membership or other bytes is `no`. -/
def inputsHeld (wholeAfter : Bool) (paths digests pathsAfter digestsAfter : List α) : Tri :=
  if wholeAfter then
    if paths = pathsAfter ∧ digests = digestsAfter then .yes else .no
  else .unknown

/-- The inputs held exactly when they read whole again, with the same
members and the same bytes. -/
theorem inputs_held_iff (wholeAfter : Bool) (paths digests pathsAfter digestsAfter : List α) :
    inputsHeld wholeAfter paths digests pathsAfter digestsAfter = .yes ↔
      wholeAfter = true ∧ paths = pathsAfter ∧ digests = digestsAfter := by
  unfold inputsHeld
  cases wholeAfter <;> simp

/-- A member added, removed or renamed while the command ran: the inputs
did not hold, whatever the bytes say. -/
theorem membership_drift_not_held (wholeAfter : Bool) {paths pathsAfter : List α}
    (digests digestsAfter : List α) (h : paths ≠ pathsAfter) :
    inputsHeld wholeAfter paths digests pathsAfter digestsAfter ≠ .yes := by
  unfold inputsHeld
  cases wholeAfter <;> simp [h]

/-- Other bytes under the same members (a configuration edited while the
command ran): the inputs did not hold. -/
theorem config_drift_not_held (wholeAfter : Bool) (paths pathsAfter : List α)
    {digests digestsAfter : List α} (h : digests ≠ digestsAfter) :
    inputsHeld wholeAfter paths digests pathsAfter digestsAfter ≠ .yes := by
  unfold inputsHeld
  cases wholeAfter <;> simp [h]

/-- Inputs that no longer read whole after the command are `unknown`
(law U), never held and never a claim of change. -/
theorem unread_after_unknown (paths digests pathsAfter digestsAfter : List α) :
    inputsHeld false paths digests pathsAfter digestsAfter = .unknown := rfl

/-- A run's word under its inputs: the word `w` of its ending, settled as
resolved only when the subject did not move, the ending is the check's
answer and the inputs held. -/
def inputsSettle (moved answered held : Bool) (w : Tri) : Tri :=
  settle Tri.words (!moved && answered && held) true w

/-- Inputs that did not hold while the command ran never let it pass. -/
theorem inputs_unheld_never_passes (moved answered : Bool) (w : Tri) :
    inputsSettle moved answered false w = .unknown := by
  simp [inputsSettle, settle, Tri.words]

/-- Inputs that held change nothing: the run's word is the one without
inputs. -/
theorem inputs_held_refines (moved answered : Bool) (w : Tri) :
    inputsSettle moved answered true w = settle Tri.words (!moved && answered) true w := by
  simp [inputsSettle]

/-- Whether a result is about the present definition under law I: the
same definition text, the present inputs read whole, and the inventory it
was made under is the present one. -/
def aboutInputs (sameText : Bool) (read : Tri) (recorded present : List α) : Bool :=
  sameText && read.admits && decide (recorded = present)

/-- A result is about the present definition exactly when its text is the
same, the inputs read whole, and the inventory is the recorded one. -/
theorem about_inputs_iff (sameText : Bool) (read : Tri) (recorded present : List α) :
    aboutInputs sameText read recorded present = true ↔
      sameText = true ∧ read = .yes ∧ recorded = present := by
  simp [aboutInputs, Tri.admits_iff, and_assoc]

/-- An old result never reads as a present one once an input moved: a
result made under another inventory (a member added, removed, renamed or
edited) is not about the present definition, whatever it said. -/
theorem inputs_moved_never_current (sameText : Bool) (read : Tri) {recorded present : List α}
    (h : recorded ≠ present) : aboutInputs sameText read recorded present = false := by
  simp [aboutInputs, h]

/-- Inputs that do not read whole here leave no result about the present
definition: an unread input is never an empty inventory that matched. -/
theorem unread_inputs_never_current (sameText : Bool) (recorded present : List α) :
    aboutInputs sameText .unknown recorded present = false := by
  simp [aboutInputs, Tri.admits]

/-- A gate that declares no input is about the present definition exactly
when its text is the same, as before inputs existed. -/
theorem no_inputs_about (sameText : Bool) :
    aboutInputs sameText (inputsRead [] []) ([] : List α) [] = sameText := by
  simp [aboutInputs, no_inputs_read, Tri.admits]

end Calculus
