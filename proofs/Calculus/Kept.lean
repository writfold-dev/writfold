import Calculus.Work
/-!
# Kept folders (#1314)

A kept folder (`docs/rfcs/2026-12-24-session-friction.md`) is a read-only
folder or a work folder stored in the operator's own harness file for
sessions started in the same tree. It covers exactly what the session answer
for that folder covers, covers nothing in another tree, never keeps a sign-in
folder, the home folder, a tree holder or a tool root, and never comes from a
project file, a child or an absent sitting.
-/
namespace Calculus.Approval

/-- Who asks to keep a folder or supplies a kept one. -/
inductive KeptBy where
  | operator | project | child | absent
  deriving DecidableEq

/-- One kept folder entry: the tree it belongs to, its path, and whether it
is a work folder (`true`) or read-only (`false`). -/
structure KeptFolder where
  tree : List Nat
  path : List Nat
  write : Bool
  deriving DecidableEq

/-- Whether two paths are equal and non-empty. -/
def samePath (a b : List Nat) : Bool :=
  !a.isEmpty && a.length == b.length && isPrefix a b

/-- Whether a folder may be kept at all. -/
def keepable (p : WorkPlace) (write : Bool) : Bool :=
  !p.holdsHome && !p.holdsTree && !p.signIn && !p.toolRoot &&
  (!write || (!p.reserved && !p.unlooked))

/-- Whether a folder may be kept when the box is answered. -/
def keepsFolder (by_ : KeptBy) (answer : Option Answer) (p : WorkPlace) (write : Bool) : Bool :=
  keepable p write && match by_, answer with
    | .operator, some .session => true
    | _, _ => false

/-- Whether a kept folder entry is active in a session started in
`sessionTree`. -/
def keptApplies (by_ : KeptBy) (present : Bool) (keptTree sessionTree : List Nat) : Bool :=
  present && match by_ with
    | .operator => samePath keptTree sessionTree
    | .project | .child | .absent => false

/-- Whether a kept folder covers every folder in `asked`. -/
def coversKept (by_ : KeptBy) (present : Bool) (sessionTree : List Nat)
    (kept : KeptFolder) (asked : List Folder) : Bool :=
  keptApplies by_ present kept.tree sessionTree && !asked.isEmpty &&
  asked.all fun f =>
    !f.secret && (kept.write || grantable f) && within [kept.path] f.path

/-- `samePath` holds iff both paths are equal and non-empty. -/
theorem samePath_iff (a b : List Nat) :
    samePath a b = true ↔ a = b ∧ a ≠ [] := by
  unfold samePath
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, beq_iff_eq,
    isPrefix_iff]
  constructor
  · rintro ⟨⟨hne, hlen⟩, r, hr⟩
    have hrnil : r = [] := by
      have : b.length = a.length + r.length := by rw [hr, List.length_append]
      have : r.length = 0 := by omega
      exact List.eq_nil_of_length_eq_zero this
    subst hrnil
    simp [hr, hne]
  · rintro ⟨rfl, hne⟩
    exact ⟨⟨hne, rfl⟩, [], by simp⟩

/-- A kept folder active in its tree covers exactly what the session answer
for that same folder covers (a work folder if `kept.write`, a read-only
folder otherwise). -/
theorem kept_is_session_grant (sessionTree : List Nat) (kept : KeptFolder)
    (asked : List Folder) (ht : kept.tree = sessionTree) (hne : sessionTree ≠ []) :
    (kept.write = true →
      coversKept .operator true sessionTree kept asked = coversWork [kept.path] asked) ∧
    (kept.write = false →
      coversKept .operator true sessionTree kept asked =
        (!asked.isEmpty && asked.all fun f => grantable f && within [kept.path] f.path)) := by
  have hap : keptApplies .operator true kept.tree sessionTree = true := by
    simp [keptApplies, samePath_iff, ht, hne]
  constructor
  · intro hw
    simp [coversKept, coversWork, hap, hw]
  · intro hw
    have hgrant : ∀ f : Folder, (!f.secret && grantable f) = grantable f := by
      intro f; rcases f with ⟨p, w, s⟩; cases w <;> cases s <;> rfl
    simp [coversKept, hap, hw, hgrant]

/-- A kept folder covers nothing in a session whose tree is another (or empty). -/
theorem kept_only_in_its_tree (by_ : KeptBy) (present : Bool) (sessionTree : List Nat)
    (kept : KeptFolder) (asked : List Folder)
    (h : kept.tree ≠ sessionTree ∨ sessionTree = []) :
    keptApplies by_ present kept.tree sessionTree = false ∧
    coversKept by_ present sessionTree kept asked = false := by
  have hap : keptApplies by_ present kept.tree sessionTree = false := by
    cases present <;> cases by_ <;> simp [keptApplies]
    cases hs : samePath kept.tree sessionTree with
    | false => rfl
    | true =>
      obtain ⟨heq, hne⟩ := (samePath_iff _ _).mp hs
      rcases h with hne' | hemp
      · exact absurd heq hne'
      · subst hemp; exact absurd heq hne
  exact ⟨hap, by simp [coversKept, hap]⟩

/-- A sign-in folder, the home folder, a tree holder or a tool root is never
kept, and a secret folder is never covered by a kept folder. -/
theorem kept_never_secret :
    (∀ (by_ : KeptBy) (a : Option Answer) (p : WorkPlace) (write : Bool),
      (p.signIn = true ∨ p.holdsHome = true ∨ p.holdsTree = true ∨ p.toolRoot = true) →
      keepable p write = false ∧ keepsFolder by_ a p write = false) ∧
    (∀ (by_ : KeptBy) (present : Bool) (sessionTree : List Nat)
      (kept : KeptFolder) (asked : List Folder) (f : Folder),
      f ∈ asked → f.secret = true → coversKept by_ present sessionTree kept asked = false) := by
  refine ⟨fun by_ a p write h => ?_, fun by_ present sessionTree kept asked f hf hs => ?_⟩
  · rcases p with ⟨home, tree, sign, root, res, unl⟩
    rcases h with h | h | h | h <;> simp_all [keepsFolder, keepable]
  · cases hc : coversKept by_ present sessionTree kept asked with
    | false => rfl
    | true =>
      simp only [coversKept, Bool.and_eq_true, List.all_eq_true] at hc
      have := (hc.2 f hf).1.1
      simp [hs] at this

/-- A kept folder comes only from the operator (with a session answer when
kept from the box, and only when an operator is present when loaded): never
from a project file, a child or an absent sitting. -/
theorem kept_only_by_operator :
    (∀ (by_ : KeptBy) (a : Option Answer) (p : WorkPlace) (write : Bool),
      keepsFolder by_ a p write = true →
      keepable p write = true ∧ by_ = .operator ∧ a = some .session) ∧
    (∀ (by_ : KeptBy) (present : Bool) (keptTree sessionTree : List Nat),
      keptApplies by_ present keptTree sessionTree = true →
      by_ = .operator ∧ present = true) ∧
    (∀ (by_ : KeptBy) (present : Bool) (sessionTree : List Nat)
      (kept : KeptFolder) (asked : List Folder),
      coversKept by_ present sessionTree kept asked = true →
      by_ = .operator ∧ present = true) := by
  refine ⟨?_, ?_, ?_⟩
  · intro by_ a p write h
    cases by_ <;> rcases a with _ | x <;> (try cases x) <;> simp_all [keepsFolder]
  · intro by_ present keptTree sessionTree h
    cases present <;> cases by_ <;> simp_all [keptApplies]
  · intro by_ present sessionTree kept asked h
    cases present <;> cases by_ <;> simp_all [coversKept, keptApplies]

end Calculus.Approval
