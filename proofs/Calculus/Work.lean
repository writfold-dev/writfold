import Calculus.Approval
/-!
# Work folders (#1292)

A work folder (`docs/rfcs/2026-12-24-approval-modes.md`) is a second folder
treated as the work tree. Only the operator makes one, never of the home
folder, the work tree's holder, a sign-in place or a tool root, and it covers
what lies in it for reading and writing.
-/
namespace Calculus.Approval

/-- What the host found about a folder that is to be a work folder. -/
structure WorkPlace where
  holdsHome : Bool
  holdsTree : Bool
  signIn : Bool
  toolRoot : Bool
  reserved : Bool
  unlooked : Bool
  deriving DecidableEq

/-- Who says a folder is to be a work folder. -/
inductive WorkBy where
  | flag | typed | box | project | call
  deriving DecidableEq

/-- Whether a folder may be a work folder at all. -/
def workable (p : WorkPlace) : Bool :=
  !p.holdsHome && !p.holdsTree && !p.signIn && !p.toolRoot && !p.reserved && !p.unlooked

/-- Whether a folder becomes a work folder. -/
def grantsWork (by_ : WorkBy) (answer : Option Answer) (p : WorkPlace) : Bool :=
  workable p && match by_ with
    | .flag | .typed => true
    | .box => decide (answer = some .session)
    | .project | .call => false

/-- Whether the work folders cover every folder named, to read or write. -/
def coversWork (granted : List (List Nat)) (asked : List Folder) : Bool :=
  !asked.isEmpty && asked.all fun f => !f.secret && within granted f.path

/-- The home folder, a folder that holds it or the work tree (the root holds
both), and a tool root are never work folders, whoever asks. -/
theorem work_never_holds (by_ : WorkBy) (a : Option Answer) (p : WorkPlace)
    (h : p.holdsHome = true ∨ p.holdsTree = true ∨ p.toolRoot = true) :
    workable p = false ∧ grantsWork by_ a p = false := by
  rcases p with ⟨home, tree, sign, root, kept, unlooked⟩
  rcases h with h | h | h <;> simp_all [grantsWork, workable]

/-- A place no tool may write (Git's state, `.writfold/`, the KB), or one the
host could not look through, is never a work folder, whoever asks. -/
theorem work_never_kept (by_ : WorkBy) (a : Option Answer) (p : WorkPlace)
    (h : p.reserved = true ∨ p.unlooked = true) :
    workable p = false ∧ grantsWork by_ a p = false := by
  rcases h with h | h <;> simp [grantsWork, workable, h]

/-- A folder that may hold a sign-in is never made a work folder and is
never covered by one. -/
theorem work_never_secret :
    (∀ (by_ : WorkBy) (a : Option Answer) (p : WorkPlace),
      p.signIn = true → workable p = false ∧ grantsWork by_ a p = false) ∧
    (∀ (granted : List (List Nat)) (asked : List Folder) (f : Folder),
      f ∈ asked → f.secret = true → coversWork granted asked = false) := by
  refine ⟨fun by_ a p h => by simp [grantsWork, workable, h], fun granted asked f hf hs => ?_⟩
  cases h : coversWork granted asked with
  | false => rfl
  | true =>
    simp only [coversWork, Bool.and_eq_true, List.all_eq_true] at h
    have := (h.2 f hf).1
    simp [hs] at this

/-- A work folder comes from the start flag, the composer's command or the
box's answer for the session: never from a project's file or a call. -/
theorem work_only_by_operator (by_ : WorkBy) (a : Option Answer) (p : WorkPlace)
    (h : grantsWork by_ a p = true) :
    workable p = true ∧
    (by_ = .flag ∨ by_ = .typed ∨ (by_ = .box ∧ a = some .session)) := by
  cases by_ <;> simp_all [grantsWork]

/-- A covered folder is a work folder or lies under one, by whole
components. -/
theorem work_cover_subset (granted : List (List Nat)) (asked : List Folder)
    (h : coversWork granted asked = true) :
    ∀ f ∈ asked, ∃ g ∈ granted, g ≠ [] ∧ ∃ rest, f.path = g ++ rest := by
  intro f hf
  simp only [coversWork, Bool.and_eq_true, List.all_eq_true] at h
  obtain ⟨_, hw⟩ := h.2 f hf
  obtain ⟨g, hg, hp⟩ := List.any_eq_true.mp hw
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff] at hp
  exact ⟨g, hg, hp.1, (isPrefix_iff _ _).1 hp.2⟩

/-- Whether approving a `worktree` call beside `repository` with new folder
`newFolder` (and place `p`) covers `target` as a work folder (#1313): only
when `answer` grants `p`, `newFolder` is non-empty and is not the repository
itself or an ancestor of it, and `target` is non-secret and lies under
`newFolder`. -/
def worktreeCovers (answer : Option Answer) (p : WorkPlace)
    (repository newFolder : List Nat) (target : Folder) : Bool :=
  grantsWork .box answer p && !newFolder.isEmpty && !target.secret &&
    !isPrefix newFolder repository && isPrefix newFolder target.path

/-- Approving a `worktree` beside a shown repository covers ONLY paths under
the new worktree folder and grants no write to the shown repository itself. -/
theorem worktree_grants_only_new (answer : Option Answer) (p : WorkPlace)
    (repository newFolder : List Nat) (target : Folder) :
    (worktreeCovers answer p repository newFolder target = true →
      grantsWork .box answer p = true ∧
      newFolder ≠ [] ∧
      target.secret = false ∧
      (∃ rest, target.path = newFolder ++ rest) ∧
      ¬ (∃ rest, repository = newFolder ++ rest)) ∧
    (target.path = repository →
      worktreeCovers answer p repository newFolder target = false) := by
  constructor
  · intro h
    simp only [worktreeCovers, Bool.and_eq_true, Bool.not_eq_true',
      List.isEmpty_eq_false_iff, isPrefix_iff] at h
    obtain ⟨⟨⟨⟨hg, hne⟩, hsec⟩, hnr⟩, hcov⟩ := h
    refine ⟨hg, hne, hsec, hcov, ?_⟩
    intro hr
    have : isPrefix newFolder repository = true := (isPrefix_iff _ _).2 hr
    rw [this] at hnr
    exact Bool.noConfusion hnr
  · intro hreq
    unfold worktreeCovers
    rw [hreq]
    cases isPrefix newFolder repository <;> simp

end Calculus.Approval
