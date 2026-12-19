/-!
# One writer to a tree, and adopting what a child wrote (#526,
docs/rfcs/2026-12-18-subagents-and-tools.md, "Isolation")

Writing is a grant only one live agent holds on a work tree. A parent
waiting in its spawn call lends its own to a child that asks for it; a
child that should write while another holds the shared tree gets a tree of
its own; what it wrote there comes back as a commit the parent adopts once,
onto a base that has not moved under the paths it touched.
-/
namespace Calculus.Fleet

/-- Who holds write on the shared tree now. -/
inductive Holder where
  | parent | free | other
  deriving DecidableEq

/-- What a child's write ask comes to. -/
inductive Admit where
  | noWrite | own | lend | refuse
  deriving DecidableEq

/-- Whether a child may write: `ask` its spawn asked for write, `may` its
parent may write at all, `ownTree` it asked for a tree of its own. -/
def admit (ask may ownTree : Bool) (holder : Holder) : Admit :=
  if ask = false then .noWrite
  else if may = false then .refuse
  else if ownTree = true then .own
  else match holder with
    | .other => .refuse
    | .parent => .lend
    | .free => .lend

/-- The shared tree's write goes to a child only when no other live agent
holds it, so there is never a second writer: a lend names a parent or
nobody as the previous holder, and an ask against another writer is
refused. -/
theorem one_writer (ask may ownTree : Bool) (holder : Holder)
    (h : admit ask may ownTree holder = .lend) : holder ≠ .other ∧ ownTree = false := by
  unfold admit at h
  cases ask <;> cases may <;> cases ownTree <;> cases holder <;> simp at h ⊢

/-- A child asking for the shared tree while another agent holds it is
refused. -/
theorem shared_taken_refuses (may : Bool) :
    admit true may false .other = .refuse := by
  cases may <;> simp [admit]

/-- A tree of its own is granted only when the child asked to write and its
parent may. -/
theorem own_needs_ask_and_may (ask may ownTree : Bool) (holder : Holder)
    (h : admit ask may ownTree holder = .own) : ask = true ∧ may = true ∧ ownTree = true := by
  unfold admit at h
  cases ask <;> cases may <;> cases ownTree <;> cases holder <;> simp at h ⊢

/-- The next tree number after the last one issued, if any remain. -/
def fresh (last : Nat) (limit : Nat) : Option Nat :=
  if limit ≤ last then none else some (last + 1)

/-- A tree number issued is above every one issued before, so no live
agent has it. -/
theorem own_tree_is_fresh (last limit t : Nat) (h : fresh last limit = some t) : last < t := by
  unfold fresh at h
  split at h
  · cases h
  · cases h; omega

/-- What adopting a child's commit comes to. -/
inductive Adopt where
  | apply | again | baseMoved | conflict
  deriving DecidableEq

/-- `done` it was applied before, `baseAncestor` its base is an ancestor of
the parent's tree now, `clean` no path it touched changed since. -/
def adopt (done baseAncestor clean : Bool) : Adopt :=
  if done = true then .again
  else if baseAncestor = false then .baseMoved
  else if clean = false then .conflict
  else .apply

/-- A commit is applied only onto a base that is an ancestor of the
parent's tree, with no touched path changed since, and not before. -/
theorem adopt_needs_base (done baseAncestor clean : Bool)
    (h : adopt done baseAncestor clean = .apply) :
    done = false ∧ baseAncestor = true ∧ clean = true := by
  cases done <;> cases baseAncestor <;> cases clean <;> simp [adopt] at h ⊢

/-- Applied, it is applied once: asking again says it was done. -/
theorem adopt_once (baseAncestor clean : Bool)
    (h : adopt false baseAncestor clean = .apply) (again : Bool) :
    adopt true again clean = .again := by
  simp [adopt]

/-- A refusal changes nothing: it is not `apply`. -/
theorem adopt_refusal_is_not_apply (done baseAncestor clean : Bool)
    (h : adopt done baseAncestor clean ≠ .apply) :
    done = true ∨ baseAncestor = false ∨ clean = false := by
  cases done <;> cases baseAncestor <;> cases clean <;> simp [adopt] at h ⊢

/-- What `adopt AGENT` comes to, before and after the Git facts are known. -/
inductive Taking where
  | take (a : Adopt) | notTheirs | noTree | running
  deriving DecidableEq

/-- Whether the caller may take a child's result: `theirs` it is the
child's parent, `ownTree` the child had a tree of its own, `ended` its turn
ended and its tree was sealed as a commit; the rest are `adopt`'s. -/
def taking (theirs ownTree ended done baseAncestor clean : Bool) : Taking :=
  if theirs = false then .notTheirs
  else if ownTree = false then .noTree
  else if ended = false then .running
  else .take (adopt done baseAncestor clean)

/-- A result is applied only by the child's parent, from a tree of its own,
after the child ended, once, onto an unmoved base. -/
theorem taking_needs_all (theirs ownTree ended done baseAncestor clean : Bool)
    (h : taking theirs ownTree ended done baseAncestor clean = .take .apply) :
    theirs = true ∧ ownTree = true ∧ ended = true ∧ done = false ∧ baseAncestor = true ∧
      clean = true := by
  cases theirs <;> cases ownTree <;> cases ended <;> cases done <;> cases baseAncestor <;>
    cases clean <;> simp [taking, adopt] at h ⊢

/-- Another agent's adoption of a child's result is refused whatever else
holds. -/
theorem only_the_parent_takes (ownTree ended done baseAncestor clean : Bool) :
    taking false ownTree ended done baseAncestor clean = .notTheirs := by
  simp [taking]

/-- A child still running has no result to take. -/
theorem running_is_not_taken (theirs ownTree done baseAncestor clean : Bool)
    (h : ownTree = true) (ht : theirs = true) :
    taking theirs ownTree false done baseAncestor clean = .running := by
  simp [taking, h, ht]

/-- Whether an agent may write now: granted, and in the shared tree only
while it holds that tree's write. -/
def writes (granted ownTree holdsShared : Bool) : Bool :=
  granted && (ownTree || holdsShared)

/-- An agent in the shared tree writes only while it holds that tree. -/
theorem write_needs_tree (granted holdsShared : Bool) (h : writes granted false holdsShared = true) :
    granted = true ∧ holdsShared = true := by
  cases granted <;> cases holdsShared <;> simp [writes] at h ⊢

end Calculus.Fleet
