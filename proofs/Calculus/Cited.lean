import Calculus.Referent
import Calculus.Namespaces
/-!
# A cited declaration (law R, law U; docs/rfcs/2026-12-02-ontology-citations.md, #305)

A citation can name a declaration of the vocabulary (a kind, a relation, a
lifecycle) or a part of one (a field, a state, an edge, an end), and pins it
with a digest. What it reads as is decided from three facts and a resolution
the caller gathered: how the cited name resolved (law R), whether it matched
what the citation pinned, whether the directory it was looked for in was read
whole (law U), and whether exactly one declaration of the same sort has the
cited body under another name. The words are the shipped verdict words.
-/
namespace Calculus

/-- The words of a citation's verdict, as `writfold kb stale` prints them. -/
inductive Verdict where
  | fresh
  | moved
  | renamed
  | changed
  | gone
  | expired
  | unverifiable
  | marked
  | due
  deriving DecidableEq, Repr

/-- What a pin read of the one declaration a name resolved to: its digest is
the cited one, is another, or could not be taken. -/
inductive Pinned where
  | same
  | differs
  | unread
  deriving DecidableEq, Repr

/-- The verdict of a cited declaration. `res` is law R's resolution of the
cited name, `whole` whether the vocabulary directory of that sort (for a
part: the declaration holding it) was read whole, `pin` what the pin reads of
a resolved declaration, `elsewhere` whether exactly one declaration of the
same sort has the cited body under another name. -/
def cited {ρ : Type} (res : Resolution ρ) (whole : Bool) (pin : ρ → Pinned)
    (elsewhere : Bool) : Verdict :=
  match res with
  | .one r =>
    match pin r with
    | .same => .fresh
    | .differs => .changed
    | .unread => .unverifiable
  | .ambiguous => .unverifiable
  | .none =>
    if whole then (if elsewhere then .renamed else .gone) else .unverifiable

variable {ρ : Type}

/-- Law U: a name that is gone needs a vocabulary read whole, and no
resolution at all. -/
theorem cited_gone_needs_whole {res : Resolution ρ} {w : Bool} {p : ρ → Pinned} {e : Bool}
    (h : cited res w p e = .gone) : w = true ∧ res = .none := by
  revert h; unfold cited
  cases res with
  | one r => cases hp : p r <;> simp [hp]
  | ambiguous => simp
  | none => cases w <;> cases e <;> simp

/-- Law U: so does a rename, which says no declaration answers to the name. -/
theorem cited_renamed_needs_whole {res : Resolution ρ} {w : Bool} {p : ρ → Pinned} {e : Bool}
    (h : cited res w p e = .renamed) : w = true ∧ res = .none ∧ e = true := by
  revert h; unfold cited
  cases res with
  | one r => cases hp : p r <;> simp [hp]
  | ambiguous => simp
  | none => cases w <;> cases e <;> simp

/-- Law R: an ambiguous name is never settled by a choice. -/
theorem cited_ambiguous_unverifiable (w : Bool) (p : ρ → Pinned) (e : Bool) :
    cited .ambiguous w p e = .unverifiable := rfl

/-- A citation reads fresh exactly when its name resolved to one declaration
whose pin is the cited one. -/
theorem cited_fresh_iff (res : Resolution ρ) (w : Bool) (p : ρ → Pinned) (e : Bool) :
    cited res w p e = .fresh ↔ ∃ r, res = .one r ∧ p r = .same := by
  unfold cited
  cases res with
  | one r => cases hp : p r <;> simp [hp]
  | ambiguous => simp
  | none => cases w <;> cases e <;> simp

/-- A change is told of one declaration whose pin differs, and of nothing else. -/
theorem cited_told_names_one {res : Resolution ρ} {w : Bool} {p : ρ → Pinned} {e : Bool}
    (h : cited res w p e = .changed) : ∃ r, res = .one r ∧ p r = .differs := by
  revert h; unfold cited
  cases res with
  | one r => cases hp : p r <;> simp [hp]
  | ambiguous => simp
  | none => cases w <;> cases e <;> simp

/-- A vocabulary not read whole, with no name resolved, says nothing. -/
theorem cited_partial_unverifiable (p : ρ → Pinned) (e : Bool) :
    cited (.none : Resolution ρ) false p e = .unverifiable := rfl

/-- A pin that could not be taken is never a verdict about the declaration. -/
theorem cited_unread_unverifiable {res : Resolution ρ} {w : Bool} {p : ρ → Pinned} {e : Bool}
    {r : ρ} (hr : res = .one r) (hp : p r = .unread) : cited res w p e = .unverifiable := by
  subst hr; simp [cited, hp]

/-- Law R through a namespace: when the short name is ambiguous in its own
namespace, or absent there and ambiguous at the root, the citation is neither
fresh nor changed. -/
theorem cited_scoped_ambiguous_untold [DecidableEq ρ] (own root : List (Candidate ρ))
    (w : Bool) (p : ρ → Pinned) (e : Bool)
    (h : resolve own = .ambiguous ∨ (resolve own = .none ∧ resolve root = .ambiguous)) :
    cited («scoped» own root) w p e ≠ .fresh ∧ cited («scoped» own root) w p e ≠ .changed := by
  have hn := scoped_ambiguous_never_one own root h
  constructor
  · intro hf
    obtain ⟨r, hr, _⟩ := (cited_fresh_iff _ w p e).mp hf
    exact hn r hr
  · intro hc
    obtain ⟨r, hr, _⟩ := cited_told_names_one hc
    exact hn r hr

end Calculus
