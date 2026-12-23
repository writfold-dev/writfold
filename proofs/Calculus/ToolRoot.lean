import Calculus.Word
/-!
# A folder the operator shows to commands (#956)

Commands cannot see the home folder. A program installed under it can be
offered to the operator with the folder it is in; a yes for that exact
folder is kept and binds it, read-only. This is a widening, so the laws say
what it takes: nothing is bound without the yes, a refusal binds nothing,
and home, a folder that holds it or the work tree, and one that holds a
sign-in are never offered or bound.
-/
namespace Calculus.ToolRoot

/-- What the operator has said about one exact folder. -/
inductive Heard
  | nothing
  | yes
  | no
  deriving DecidableEq

/-- Whether a folder may be shown to commands at all. -/
def fit (holdsHome holdsTree holdsSignIn : Bool) : Bool :=
  !holdsHome && !holdsTree && !holdsSignIn

/-- What is heard after one answer; `about`: it named this exact folder. -/
def hear (before : Heard) (about yes : Bool) : Heard :=
  if about then (if yes then .yes else .no) else before

/-- Whether the operator is asked about a folder. -/
def offers (present fit : Bool) (heard : Heard) : Bool :=
  present && fit && heard == .nothing

/-- Whether a folder is bound. -/
def binds (fit : Bool) (heard : Heard) : Bool := fit && heard == .yes

/-- What is heard about `folder` after a history of answers, each naming a
folder. -/
def heardFrom (folder : Nat) (before : Heard) (answers : List (Nat × Bool)) : Heard :=
  answers.foldl (fun heard a => hear heard (a.1 == folder) a.2) before

/-- A yes heard after a history was said by it, about this folder, unless it
was heard before. -/
theorem heard_yes (folder : Nat) (answers : List (Nat × Bool)) :
    ∀ before, heardFrom folder before answers = .yes →
      before = .yes ∨ (folder, true) ∈ answers := by
  induction answers with
  | nil => exact fun _ h => .inl h
  | cons a rest ih =>
    intro before h
    rcases ih (hear before (a.1 == folder) a.2) h with h' | h'
    · obtain ⟨named, yes⟩ := a
      by_cases e : named = folder
      · subst e
        cases yes
        · simp [hear] at h'
        · exact .inr List.mem_cons_self
      · exact .inl (by simpa [hear, e] using h')
    · exact .inr (List.mem_cons_of_mem _ h')

/-- A folder is bound only after the operator's yes for that exact folder. -/
theorem bound_needs_yes (ok : Bool) (folder : Nat) (answers : List (Nat × Bool))
    (h : binds ok (heardFrom folder .nothing answers) = true) :
    ok = true ∧ (folder, true) ∈ answers := by
  simp only [binds, Bool.and_eq_true, beq_iff_eq] at h
  rcases heard_yes folder answers _ h.2 with e | e
  · cases e
  · exact ⟨h.1, e⟩

/-- A refused folder is never bound: with no yes for it, whatever else was
answered, it is not. -/
theorem refused_never_bound (ok : Bool) (folder : Nat) (answers : List (Nat × Bool))
    (h : (folder, true) ∉ answers) :
    binds ok (heardFrom folder .nothing answers) = false := by
  by_cases b : binds ok (heardFrom folder .nothing answers) = true
  · exact absurd (bound_needs_yes ok folder answers b).2 h
  · simpa using b

/-- An unfit folder is not bound, whatever was said. -/
theorem unfit_never_bound (heard : Heard) : binds false heard = false := by
  simp [binds]

/-- An unfit folder is not offered. -/
theorem unfit_never_offered (present : Bool) (heard : Heard) :
    offers present false heard = false := by
  simp [offers]

/-- With no operator nothing is asked. -/
theorem no_operator_never_offers (ok : Bool) (heard : Heard) : offers false ok heard = false := by
  simp [offers]

/-- Once there is an answer about a folder it is not offered again. -/
theorem asked_once (present ok yes : Bool) (before : Heard) :
    offers present ok (hear before true yes) = false := by
  cases yes <;> simp [offers, hear]

/-- Home, the tree and a sign-in each make a folder unfit. -/
theorem fit_iff (h t s : Bool) : fit h t s = true ↔ h = false ∧ t = false ∧ s = false := by
  cases h <;> cases t <;> cases s <;> simp [fit]

end Calculus.ToolRoot
