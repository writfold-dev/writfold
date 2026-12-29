import Calculus.Approval
/-!
# What a commit made by the host may do (#852)

`docs/rfcs/2026-12-22-commit-from-the-session.md`. A session cannot write
under `.git`: the model names the paths and writes the message, and the host
makes the commit as the operator. It is admitted only for an agent that
holds the write and the commit grant, over paths inside the work tree, on
the current branch or a new one, when the rules passed it and commits are
held, or when the operator said yes to this very commit or, with no rule
asking, to commits on this branch. The standing for commits says nothing of
a push or a post.

Branches and digests are numbers the host interns (the same one always gets
the same number and no other does). Classifying a path, reading the branch
and running Git are the host's (tested).
-/
namespace Calculus.Commit

open Calculus.Approval (Standing)

/-- A commit; commits sent to a remote; text posted through a route. -/
inductive Act where
  | commit | push | post
  deriving DecidableEq

/-- Where a named path lies: inside the work tree; `.git`, `.writfold/` or
the KB; elsewhere; or nowhere, neither on disk nor tracked. -/
inductive Place where
  | inside | reserved | outside | missing
  deriving DecidableEq

/-- The new branch a call asks for. -/
structure Fresh where
  wellFormed : Bool
  exists' : Bool

/-- The commit a call asks for: the new branch if any, the branch it lands
on (none on a detached `HEAD`), and the digest of its message, paths, branch
and parent. -/
structure Call where
  fresh : Option Fresh
  branch : Option Nat
  digest : Nat

/-- The operator's answer: to one commit by its digest, or to commits on one
branch for the session. -/
inductive Approval where
  | once (digest : Nat)
  | session (branch : Nat)

inductive Refusal where
  | grant | empty | reserved | outside | missing | name | exists' | rule | off | operator
  deriving DecidableEq

inductive Admission where
  | commit
  | ask
  | refuse (why : Refusal)
  deriving DecidableEq

/-- The standing that governs an act. -/
def governing : Act → Standing → Standing → Standing
  | .commit, commit, _ => commit
  | .push, _, publish => publish
  | .post, _, publish => publish

/-- Whether a session approval for commits on `held` covers an act on a
branch: a commit on that same branch, and nothing else. -/
def covers (held : Nat) : Act → Option Nat → Bool
  | .commit, some on => held == on
  | _, _ => false

/-- What one path is refused for. -/
def Place.flaw : Place → Option Refusal
  | .inside => none
  | .reserved => some .reserved
  | .outside => some .outside
  | .missing => some .missing

/-- The first path a commit may not name, or that it names none. -/
def pathsFlaw (paths : List Place) : Option Refusal :=
  if paths = [] then some .empty else paths.findSome? Place.flaw

/-- What is wrong with the new branch a call asks for. -/
def branchFlaw : Option Fresh → Option Refusal
  | none => none
  | some f => if f.wellFormed = false then some .name else if f.exists' then some .exists' else none

/-- Whether an answer admits this call. When a rule asked, only an answer
that names this very commit does. -/
def answered (site : Decision) (c : Call) : Option Approval → Bool
  | none => false
  | some (.once d) => d == c.digest
  | some (.session b) => decide (site = .pass) && covers b .commit c.branch

/-- What the rules and the standing leave open, once the call is in bounds. -/
def judged (site : Decision) (standing : Standing) (c : Call) (a : Option Approval)
    (present : Bool) : Admission :=
  if site = .deny then .refuse .rule
  else if standing = .off then .refuse .off
  else if site = .pass ∧ standing = .held then .commit
  else if answered site c a then .commit
  else if present then .ask
  else .refuse .operator

/-- Whether this exact commit may be made now. -/
def admit (canWrite canCommit : Bool) (site : Decision) (standing : Standing) (paths : List Place)
    (c : Call) (a : Option Approval) (present : Bool) : Admission :=
  if canWrite = false ∨ canCommit = false then .refuse .grant
  else match pathsFlaw paths with
    | some why => .refuse why
    | none => match branchFlaw c.fresh with
      | some why => .refuse why
      | none => judged site standing c a present

/-! ## What an admitted commit satisfies -/

/-- A session approval covers a commit exactly on its own branch; on a
detached `HEAD` it covers nothing. -/
theorem commit_cover_iff (held : Nat) (branch : Option Nat) :
    covers held .commit branch = true ↔ branch = some held := by
  cases branch with
  | none => simp [covers]
  | some on =>
    simp only [covers, beq_iff_eq, Option.some.injEq]
    exact eq_comm

/-- No path is flawed exactly when there is one and all are inside. -/
theorem pathsFlaw_none (paths : List Place) :
    pathsFlaw paths = none ↔ paths ≠ [] ∧ ∀ p ∈ paths, p = .inside := by
  unfold pathsFlaw
  by_cases h : paths = []
  · simp [h]
  · simp only [h, ite_false, List.findSome?_eq_none_iff, ne_eq, not_false_eq_true, true_and]
    constructor <;> intro hp p hm <;> have := hp p hm <;> cases p <;> simp_all [Place.flaw]

/-- A new branch is not flawed exactly when, if there is one, its name is
well formed and no such branch exists. -/
theorem branchFlaw_none (f : Option Fresh) :
    branchFlaw f = none ↔ ∀ n, f = some n → n.wellFormed = true ∧ n.exists' = false := by
  rcases f with _ | ⟨w, e⟩
  · simp [branchFlaw]
  · cases w <;> cases e <;> simp [branchFlaw]

/-- Past the refusals of the grants, the paths and the branch, the rules and
the standing decide; and nothing else gets that far. -/
theorem admit_inv (canWrite canCommit : Bool) (site : Decision) (standing : Standing)
    (paths : List Place) (c : Call) (a : Option Approval) (present : Bool)
    (h : admit canWrite canCommit site standing paths c a present = .commit ∨
      admit canWrite canCommit site standing paths c a present = .ask) :
    canWrite = true ∧ canCommit = true ∧ pathsFlaw paths = none ∧
      branchFlaw c.fresh = none ∧
      admit canWrite canCommit site standing paths c a present = judged site standing c a present := by
  unfold admit at h ⊢
  by_cases hg : canWrite = false ∨ canCommit = false
  · simp [hg] at h
  · simp only [hg, ite_false] at h ⊢
    simp only [not_or, Bool.not_eq_false] at hg
    cases hp : pathsFlaw paths with
    | some why => simp [hp] at h
    | none =>
      cases hb : branchFlaw c.fresh with
      | some why => simp [hp, hb] at h
      | none => simp [hg.1, hg.2]

/-- Without the write grant no commit is admitted, whatever was approved. -/
theorem commit_needs_write (canWrite canCommit : Bool) (site : Decision) (standing : Standing)
    (paths : List Place) (c : Call) (a : Option Approval) (present : Bool)
    (h : admit canWrite canCommit site standing paths c a present = .commit) : canWrite = true :=
  (admit_inv _ _ _ _ _ _ _ _ (Or.inl h)).1

/-- Nor without the commit grant. With `attenuate_narrows`, a child commits
only when its spawn asked for it and its parent holds it. -/
theorem commit_needs_grant (canWrite canCommit : Bool) (site : Decision) (standing : Standing)
    (paths : List Place) (c : Call) (a : Option Approval) (present : Bool)
    (h : admit canWrite canCommit site standing paths c a present = .commit) : canCommit = true :=
  (admit_inv _ _ _ _ _ _ _ _ (Or.inl h)).2.1

/-- An admitted commit names at least one path, and only paths inside the
work tree, none of them reserved. -/
theorem commit_within_tree (canWrite canCommit : Bool) (site : Decision) (standing : Standing)
    (paths : List Place) (c : Call) (a : Option Approval) (present : Bool)
    (h : admit canWrite canCommit site standing paths c a present = .commit) :
    paths ≠ [] ∧ ∀ p ∈ paths, p = .inside :=
  (pathsFlaw_none _).1 (admit_inv _ _ _ _ _ _ _ _ (Or.inl h)).2.2.1

/-- A commit that names a branch is admitted only when the name is well
formed and no branch of that name exists. -/
theorem new_branch_only (canWrite canCommit : Bool) (site : Decision) (standing : Standing)
    (paths : List Place) (c : Call) (a : Option Approval) (present : Bool) (f : Fresh)
    (h : admit canWrite canCommit site standing paths c a present = .commit)
    (hf : c.fresh = some f) :
    f.wellFormed = true ∧ f.exists' = false :=
  (branchFlaw_none _).1 (admit_inv _ _ _ _ _ _ _ _ (Or.inl h)).2.2.2.1 f hf

/-- Unless the rules passed it and commits are held, a commit is admitted
only with an answer: one whose digest is this call's, or, when no rule asked,
a session approval for the branch it lands on. -/
theorem commit_exactly_approved (canWrite canCommit : Bool) (site : Decision) (standing : Standing)
    (paths : List Place) (c : Call) (a : Option Approval) (present : Bool)
    (h : admit canWrite canCommit site standing paths c a present = .commit) :
    (site = .pass ∧ standing = .held) ∨ a = some (.once c.digest) ∨
      (site = .pass ∧ ∃ b, a = some (.session b) ∧ c.branch = some b) := by
  have hj := (admit_inv _ _ _ _ _ _ _ _ (Or.inl h)).2.2.2.2
  rw [h] at hj
  by_cases hh : site = .pass ∧ standing = .held
  · exact Or.inl hh
  · right
    unfold judged at hj
    split at hj
    · cases hj
    · split at hj
      · cases hj
      · split at hj
        · rename_i hans
          cases a with
          | none => simp [answered] at hans
          | some x =>
            cases x with
            | once d =>
              simp only [answered, beq_iff_eq] at hans
              exact Or.inl (by rw [hans])
            | session b =>
              simp only [answered, Bool.and_eq_true, decide_eq_true_eq] at hans
              exact Or.inr ⟨hans.1, b, rfl, (commit_cover_iff _ _).1 hans.2⟩
        · split at hj <;> cases hj

/-- A session approval admits a commit only on the branch it was given for,
and never in place of an answer a rule asked for. -/
theorem session_commit_same_branch (canWrite canCommit : Bool) (site : Decision)
    (standing : Standing) (paths : List Place) (c : Call) (b : Nat) (present : Bool)
    (hs : standing ≠ .held)
    (h : admit canWrite canCommit site standing paths c (some (.session b)) present = .commit) :
    site = .pass ∧ c.branch = some b := by
  rcases commit_exactly_approved _ _ _ _ _ _ _ _ h with h | h | ⟨hp, x, hx, hb⟩
  · exact absurd h.2 hs
  · simp at h
  · simp only [Option.some.injEq, Approval.session.injEq] at hx
    exact ⟨hp, hx ▸ hb⟩

/-! ## What no answer lifts, and when the operator is asked -/

/-- A rule's deny is never a commit and never a question. -/
theorem commit_deny_stays (canWrite canCommit : Bool) (standing : Standing) (paths : List Place)
    (c : Call) (a : Option Approval) (present : Bool) :
    ∃ why, admit canWrite canCommit .deny standing paths c a present = .refuse why := by
  unfold admit
  split
  · exact ⟨_, rfl⟩
  · split
    · exact ⟨_, rfl⟩
    · split
      · exact ⟨_, rfl⟩
      · exact ⟨.rule, by simp [judged]⟩

/-- With commits turned off, no answer makes one. -/
theorem commit_off_stays (canWrite canCommit : Bool) (site : Decision) (paths : List Place)
    (c : Call) (a : Option Approval) (present : Bool) :
    ∃ why, admit canWrite canCommit site .off paths c a present = .refuse why := by
  unfold admit
  split
  · exact ⟨_, rfl⟩
  · split
    · exact ⟨_, rfl⟩
    · split
      · exact ⟨_, rfl⟩
      · by_cases h : site = .deny
        · exact ⟨.rule, by simp [judged, h]⟩
        · exact ⟨.off, by simp [judged, h]⟩

/-- With no operator there is no question. -/
theorem commit_no_operator_never_asks (canWrite canCommit : Bool) (site : Decision)
    (standing : Standing) (paths : List Place) (c : Call) (a : Option Approval) :
    admit canWrite canCommit site standing paths c a false ≠ .ask := by
  intro h
  have hj := (admit_inv _ _ _ _ _ _ _ _ (Or.inr h)).2.2.2.2
  rw [h] at hj
  unfold judged at hj
  split at hj <;> try simp at hj
  split at hj <;> try simp at hj
  split at hj <;> try simp at hj
  split at hj <;> simp at hj

/-- A question is worth asking: a yes to this very commit admits it. -/
theorem asked_then_admitted (canWrite canCommit : Bool) (site : Decision) (standing : Standing)
    (paths : List Place) (c : Call) (a : Option Approval) (present later : Bool)
    (h : admit canWrite canCommit site standing paths c a present = .ask) :
    admit canWrite canCommit site standing paths c (some (.once c.digest)) later = .commit := by
  obtain ⟨hw, hc, hp, hb, hj⟩ := admit_inv _ _ _ _ _ _ _ _ (Or.inr h)
  rw [h] at hj
  have hd : site ≠ .deny := by rintro rfl; simp [judged] at hj
  have ho : standing ≠ .off := by rintro rfl; simp [judged, hd] at hj
  simp [admit, hw, hc, hp, hb, judged, hd, ho, answered]

/-- Whatever a project file says, a commit it leaves admitted is one the
operator's own standing admits: a project never adds a commit. -/
theorem project_never_admits_more (canWrite canCommit : Bool) (site : Decision)
    (project operator : Standing) (paths : List Place) (c : Call) (a : Option Approval)
    (present : Bool)
    (h : admit canWrite canCommit site (Calculus.Approval.effective project operator) paths c a
      present = .commit) :
    admit canWrite canCommit site operator paths c a present = .commit := by
  obtain ⟨hw, hc, hp, hb, hj⟩ := admit_inv _ _ _ _ _ _ _ _ (Or.inl h)
  rw [h] at hj
  simp only [admit, hw, hc, hp, hb, Bool.true_eq_false, or_self, ite_false]
  clear h
  revert hj
  unfold judged
  generalize answered site c a = b
  cases site <;> cases project <;> cases operator <;> cases b <;> cases present <;> decide

/-! ## A commit is not a push -/

/-- A push or a post is governed by the publishing standing whatever stands
for commits, and no approval for commits covers one. -/
theorem commit_never_publishes (act : Act) (h : act ≠ .commit) (commit publish : Standing)
    (held : Nat) (branch : Option Nat) :
    governing act commit publish = publish ∧ covers held act branch = false := by
  cases act <;> simp_all [governing, covers]

/-- A commit is governed by its own standing. -/
theorem commit_governs_commit (commit publish : Standing) :
    governing .commit commit publish = commit := rfl

end Calculus.Commit
