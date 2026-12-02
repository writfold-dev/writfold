import Calculus.Referent
/-!
# Namespaces (#298): law R over a name written short or qualified

A directory is a namespace. A reference written qualified (`infra/service`,
the path) names exactly that declaration. A reference written short
resolves in its own namespace first, then in the root namespace, and in
no other. Two matches at the same step are an ambiguity, never a choice.
-/
namespace Calculus

variable {ρ : Type}

/-- Which declaration a short name means, from what each step found. -/
def scopedRes (own root : Resolution ρ) : Resolution ρ :=
  match own with
  | .none => root
  | r => r

/-- The reference's own namespace, then the root: `own` and `root` are the
candidates of the name in each, all at one level. -/
def «scoped» [DecidableEq ρ] (own root : List (Candidate ρ)) : Resolution ρ :=
  scopedRes (resolve own) (resolve root)

variable [DecidableEq ρ]

/-- Something in the reference's own namespace decides alone: the root is
never looked at. -/
theorem scoped_own_first (own root : List (Candidate ρ)) (h : resolve own ≠ .none) :
    «scoped» own root = resolve own := by
  unfold «scoped» scopedRes
  cases hr : resolve own <;> simp_all

/-- An ambiguity in either step is never settled by a choice: an ambiguous
own namespace, or an empty one over an ambiguous root. -/
theorem scoped_ambiguous_never_one (own root : List (Candidate ρ))
    (h : resolve own = .ambiguous ∨ (resolve own = .none ∧ resolve root = .ambiguous)) :
    ∀ r, «scoped» own root ≠ .one r := by
  intro r
  unfold «scoped» scopedRes
  rcases h with h | ⟨h1, h2⟩
  · simp [h]
  · simp [h1, h2]

/-- What `scoped` chose was chosen by `resolve` in one namespace. -/
theorem scoped_one_from (own root : List (Candidate ρ)) (r : ρ) (h : «scoped» own root = .one r) :
    resolve own = .one r ∨ (resolve own = .none ∧ resolve root = .one r) := by
  unfold «scoped» scopedRes at h
  cases ho : resolve own <;> simp_all

/-- A name in neither namespace is not found, whatever other namespaces
hold. -/
theorem scoped_not_found (own root : List (Candidate ρ))
    (h1 : resolve own = .none) (h2 : resolve root = .none) : «scoped» own root = .none := by
  simp [«scoped», scopedRes, h1, h2]

/-- With one namespace, scoping is plain `resolve`. -/
theorem scoped_flat (cs : List (Candidate ρ)) : «scoped» cs cs = resolve cs := by
  unfold «scoped» scopedRes
  cases h : resolve cs <;> rfl

/-- A declaration: its full path and what it declares. -/
abbrev Decls (ρ : Type) := List (String × ρ)

/-- The declarations at a full path, as candidates at one level. -/
def named (ds : Decls ρ) (path : String) : List (Candidate ρ) :=
  (ds.filter (fun d => d.1 == path)).map fun d => ⟨0, some d.2⟩

/-- A qualified name resolves exactly the declarations at that path. -/
def qualified (ds : Decls ρ) (path : String) : Resolution ρ := resolve (named ds path)

/-- A short name written in namespace `ns`: the path of its own namespace,
then the root. The root is `""`. -/
def scopedAt (ds : Decls ρ) (ns short : String) : Resolution ρ :=
  «scoped» (named ds (if ns = "" then short else ns ++ "/" ++ short)) (named ds short)

/-- One declaration at a path, and that path written qualified, resolves
to it. -/
theorem qualified_exact (ds : Decls ρ) (path : String) (r : ρ)
    (h : ds.filter (fun d => d.1 == path) = [(path, r)]) : qualified ds path = .one r := by
  simp [qualified, named, h, resolve, Candidate.top]

/-- Written inside the root namespace a short name is plain `resolve`. -/
theorem scopedAt_root (ds : Decls ρ) (short : String) :
    scopedAt ds "" short = qualified ds short := by
  simp [scopedAt, qualified, scoped_flat]

end Calculus
