/-!
# What a rewind takes back (#1193)

A rewind takes credit from an actor's ledger lines and gives none back:
whatever is appended to a ledger, a line that was not credited is not
credited afterwards (`never_returns`), so no requirement that was unmet
over the earlier lines becomes met by them (`found_only_shrinks`).
-/
namespace Calculus.Rewind

/-- One of an actor's ledger lines, as far as a rewind cares. -/
inductive Step where
  | line
  | mark (number at_ : Nat)
  | rewind (named : Option Nat)
  deriving DecidableEq, Repr

/-- Whether this is the mark with number `n`, still held. -/
def numberedAt (n : Nat) (p : Step × Bool) : Bool :=
  match p.1 with
  | .mark m _ => m == n && p.2
  | _ => false

/-- The first mark still held that carries `n`; the start when none does. -/
def marked (seen : List Step) (held : List Bool) (n : Nat) : Nat :=
  let l := seen.zip held
  if l.findIdx (numberedAt n) < l.length then l.findIdx (numberedAt n) else 0

/-- `held`, with everything from `k` on taken back. -/
def taken (held : List Bool) (k : Nat) : List Bool :=
  held.take k ++ List.replicate (held.length - k) false

/-- Reading one more line. -/
def step (seen : List Step) (held : List Bool) : Step → List Bool
  | .rewind named =>
    let k := match named with
      | some n => marked seen held n
      | none => 0
    taken held k ++ [false]
  | _ => held ++ [true]

/-- Reading `rest` after `seen`, of which `held` is what is still held. -/
def fold (seen : List Step) (held : List Bool) : List Step → List Bool
  | [] => held
  | s :: rest => fold (seen ++ [s]) (step seen held s) rest

/-- For each step, whether no rewind took it back. -/
def held (steps : List Step) : List Bool := fold [] [] steps

/-- Whether this is a mark for prompt `a`, still held. -/
def placedAt (a : Nat) (p : Step × Bool) : Bool :=
  match p.1 with
  | .mark _ b => b == a && p.2
  | _ => false

/-- A mark's number. -/
def numberOf : Step → Option Nat
  | .mark n _ => some n
  | _ => none

/-- The number a rewind to prompt `a` names: that of the first mark still
held for it. -/
def named (steps : List Step) (a : Nat) : Option Nat :=
  let l := steps.zip (held steps)
  (l[l.findIdx (placedAt a)]?).bind (fun p => numberOf p.1)

/-- Taking back keeps one answer for each line. -/
theorem taken_length (h : List Bool) (k : Nat) : (taken h k).length = h.length := by
  simp [taken]
  omega

/-- One more line, one more answer. -/
theorem step_length (seen : List Step) (h : List Bool) (s : Step) :
    (step seen h s).length = h.length + 1 := by
  cases s <;> simp [step, taken_length]

/-- Taking back credits nothing that was not credited. -/
theorem taken_only_takes (h : List Bool) (k i : Nat) :
    (taken h k)[i]? = some true → h[i]? = some true := by
  unfold taken
  intro hi
  by_cases hk : i < (h.take k).length
  · rw [List.getElem?_append_left hk, List.getElem?_take] at hi
    split at hi
    · exact hi
    · cases hi
  · rw [List.getElem?_append_right (by omega), List.getElem?_replicate] at hi
    split at hi <;> simp_all

/-- Reading one more line credits no earlier one. -/
theorem step_only_takes (seen : List Step) (h : List Bool) (s : Step) (i : Nat)
    (lt : i < h.length) : (step seen h s)[i]? = some true → h[i]? = some true := by
  cases s with
  | rewind named =>
    intro hi
    simp only [step] at hi
    rw [List.getElem?_append_left (by rw [taken_length]; exact lt)] at hi
    exact taken_only_takes _ _ _ hi
  | line =>
    intro hi
    simp only [step] at hi
    rwa [List.getElem?_append_left lt] at hi
  | mark n a =>
    intro hi
    simp only [step] at hi
    rwa [List.getElem?_append_left lt] at hi

/-- Nor does reading any number of them. -/
theorem fold_only_takes (rest seen : List Step) (h : List Bool) (i : Nat) (lt : i < h.length) :
    (fold seen h rest)[i]? = some true → h[i]? = some true := by
  induction rest generalizing seen h with
  | nil => exact id
  | cons s rest ih =>
    intro hi
    have lt' : i < (step seen h s).length := by rw [step_length]; omega
    exact step_only_takes seen h s i lt (ih _ _ lt' hi)

/-- Every line read has its answer. -/
theorem fold_length (rest seen : List Step) (h : List Bool) :
    (fold seen h rest).length = h.length + rest.length := by
  induction rest generalizing seen h with
  | nil => simp [fold]
  | cons s rest ih =>
    simp only [fold, ih, step_length, List.length_cons]
    omega

/-- Reading two stretches is reading one, then the other. -/
theorem fold_append (s t seen : List Step) (h : List Bool) :
    fold seen h (s ++ t) = fold (seen ++ s) (fold seen h s) t := by
  induction s generalizing seen h with
  | nil => simp [fold]
  | cons x xs ih => simp [fold, ih, List.append_assoc]

/-- There is an answer for each step and no more. -/
theorem held_length (s : List Step) : (held s).length = s.length := by
  simp [held, fold_length]

/-- The answers for one more step, from those before it. -/
theorem held_snoc (s : List Step) (x : Step) : held (s ++ [x]) = step s (held s) x := by
  unfold held
  rw [fold_append]
  simp [fold]

/-- A line once taken back never returns, whatever is appended. -/
theorem never_returns (s t : List Step) (i : Nat) (lt : i < s.length) :
    (held (s ++ t))[i]? = some true → (held s)[i]? = some true := by
  unfold held
  rw [fold_append]
  apply fold_only_takes
  rw [fold_length]
  simpa using lt

/-- Whatever a requirement looks for among the earlier lines, it finds no
more of it after more is appended: taking back never meets anything. -/
theorem found_only_shrinks (s t : List Step) (wanted : Nat → Prop)
    (found : ∃ i, i < s.length ∧ wanted i ∧ (held (s ++ t))[i]? = some true) :
    ∃ i, i < s.length ∧ wanted i ∧ (held s)[i]? = some true :=
  let ⟨i, lt, w, h⟩ := found
  ⟨i, lt, w, never_returns s t i lt h⟩

/-- A rewind that names no mark takes everything before it. -/
theorem unnamed_takes_all (s : List Step) (i : Nat) (lt : i < s.length) :
    (held (s ++ [.rewind none]))[i]? = some false := by
  unfold held
  rw [fold_append]
  have len : (fold [] [] s).length = s.length := by rw [fold_length]; simp
  simp only [fold, step, taken, List.take_zero, List.nil_append, Nat.sub_zero, len]
  rw [List.getElem?_append_left (by simpa using lt), List.getElem?_replicate]
  simp [lt]

end Calculus.Rewind
