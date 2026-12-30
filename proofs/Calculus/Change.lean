/-!
# Multi-file change admission, recovery report, and observed view renewal
(#1736, #1740; docs/rfcs/2026-12-26-one-change-three-stores.md,
docs/rfcs/2026-12-26-terms-before-a-guest.md)

One decision before the first write of a change over files: every cell is
distinct (a move names two, target first and source second), every cell's
standing satisfies its preimage requirement (`whole` requires a current
view of the whole file, `unknown` never admits), and after a stop the next
start writes nothing and reports exactly the cells that hold the new value.
A digest observed after a command renews the view for a named splice, never
grants a whole view, never mends a lost or stale view, and never witnesses
a `saw:` requirement.
-/
namespace Calculus.Change

/-- What an agent holds of one file. -/
inductive Held where
  | none
  | lost
  | named (gen : Nat)
  | whole (gen : Nat)
  deriving DecidableEq

/-- What a command's observed write gives: a named view at `gen`, never
a whole view. -/
def observed (gen : Nat) : Held := .named gen

/-- Whether `held` admits a named splice (`before`/`after`) at write
generation `gen`. -/
def admitsNamed : Held → Nat → Bool
  | .none, _ => true
  | .lost, _ => false
  | .named g, gen => decide (g = gen)
  | .whole g, gen => decide (g = gen)

/-- Whether `held` admits a whole-file `write` over an existing file or a
`delete` at write generation `gen`. -/
def admitsWhole : Held → Nat → Bool
  | .whole g, gen => decide (g = gen)
  | _, _ => false

/-- Renew an agent's view of a file that its own command changed: only when
the agent had no view or held a view current when the command began. A lost
view stays lost and a stale view stays stale. -/
def renewObserved (held : Held) (fileGen : Nat) (matchedBefore : Bool) (newGen : Nat) : Held :=
  match held with
  | .none => observed newGen
  | .lost => .lost
  | .named g => if g = fileGen ∧ matchedBefore = true then observed newGen else held
  | .whole g => if g = fileGen ∧ matchedBefore = true then observed newGen else held

/-- Whether a command's observed change witnesses a `saw:` requirement:
never. -/
def observedSaw (_ : Held) (_ _ : Bool) : Bool := false

/-- What the store's reader found for one cell at decision time. -/
inductive Standing where
  | absent
  | stands (held : Held) (generation : Nat)
  | moved
  | unknown
  deriving DecidableEq

/-- What preimage one write in a change requires. -/
inductive Want where
  | absent
  | whole (allowAbsent : Bool)
  | named
  | found
  deriving DecidableEq

/-- One cell write in a change. -/
structure Entry where
  cell : Nat
  want : Want
  standing : Standing
  deriving DecidableEq

/-- The two writes a `move` expands into: target first, source second. -/
structure MoveCells where
  first : Entry
  second : Entry
  deriving DecidableEq

/-- Expand a `move` into target first (`absent`) and source second (`found`). -/
def moveCells (src dst : Nat) (srcStanding dstStanding : Standing) : MoveCells :=
  ⟨⟨dst, .absent, dstStanding⟩, ⟨src, .found, srcStanding⟩⟩

/-- Why a change was refused before any write. -/
inductive Refusal where
  | empty | duplicate | unknown | exists_ | missing | lost | stale | notWhole
  deriving DecidableEq

/-- Admission verdict for a change. -/
inductive Admitted where
  | yes
  | refused (at_ : Nat) (why : Refusal)
  deriving DecidableEq

/-- Check one entry's standing against its preimage requirement. -/
def checkOne (want : Want) (standing : Standing) : Option Refusal :=
  match standing with
  | .unknown => some .unknown
  | .absent =>
    match want with
    | .absent => none
    | .whole allowAbsent => if allowAbsent then none else some .missing
    | .named | .found => some .missing
  | .moved =>
    match want with
    | .absent => some .exists_
    | .whole _ | .named | .found => some .stale
  | .stands held gen =>
    match want with
    | .absent => some .exists_
    | .whole _ =>
      if admitsWhole held gen then none
      else match held with
        | .lost => some .lost
        | .whole _ => some .stale
        | .none | .named _ => some .notWhole
    | .named | .found =>
      if admitsNamed held gen then none
      else match held with
        | .lost => some .lost
        | _ => some .stale

/-- Whether `cell` already appeared among the first `before` entries. -/
def seenBefore (entries : List Entry) (before cell : Nat) : Bool :=
  (entries.take before).any (fun e => decide (e.cell = cell))

/-- Check entries starting at index `i`, naming the first refusal. -/
def admitFrom (entries : List Entry) : Nat → Admitted
  | i =>
    if h : i < entries.length then
      let e := entries[i]
      if seenBefore entries i e.cell then .refused i .duplicate
      else match checkOne e.want e.standing with
        | some why => .refused i why
        | none => admitFrom entries (i + 1)
    else .yes
termination_by i => entries.length - i

/-- Admit a whole change before any write. -/
def admit (entries : List Entry) : Admitted :=
  if entries = [] then .refused 0 .empty
  else admitFrom entries 0

/-- What a startup recovery look found at one cell of an open change. -/
inductive Found where
  | new
  | old
  | other
  deriving DecidableEq

/-- What stands after a stop: a report only, yielding no write. -/
inductive Stands where
  | all
  | some (hold : Nat)
  | none
  deriving DecidableEq

/-- Classify what stands for an open change from what each cell holds. -/
def stands (found : List Found) : Stands :=
  let hold := (found.filter (fun f => decide (f = .new))).length
  if hold = 0 then .none
  else if hold = found.length then .all
  else .some hold

/-- The writes startup recovery performs for an open change: none. -/
def recoveryWrites (_ : Stands) : List Entry := []

/-! ## Laws: observed views and whole-file requirements -/

/-- A digest observed after a command renews the view for a named splice. -/
theorem observed_renews_named (gen : Nat) :
    admitsNamed (observed gen) gen = true := by
  simp [observed, admitsNamed]

/-- A digest observed after a command never grants a whole-file view. -/
theorem observed_never_whole (gen now : Nat) :
    admitsWhole (observed gen) now = false := rfl

/-- An observed change from a command never witnesses a `saw:` requirement. -/
theorem observed_never_witnesses (h : Held) (recorded whole : Bool) :
    observedSaw h recorded whole = false := rfl

/-- A `write` over an existing file or a `delete` is admitted only with a
current view of the whole file. -/
theorem whole_needs_whole_view (h : Held) (now : Nat) (a : admitsWhole h now = true) :
    h = .whole now := by
  cases h with
  | whole g => simp [admitsWhole] at a; rw [a]
  | none => cases a
  | lost => cases a
  | named _ => cases a

/-- A command never mends a lost view. -/
theorem renew_never_mends_lost (fileGen : Nat) (matchedBefore : Bool) (newGen : Nat) :
    renewObserved .lost fileGen matchedBefore newGen = .lost := rfl

/-- A command never mends a stale view (wrong generation or mismatched
before-inventory metadata). -/
theorem renew_never_mends_stale (g fileGen : Nat) (matchedBefore : Bool) (newGen : Nat)
    (h : g ≠ fileGen ∨ matchedBefore = false) :
    renewObserved (.named g) fileGen matchedBefore newGen = .named g ∧
    renewObserved (.whole g) fileGen matchedBefore newGen = .whole g := by
  unfold renewObserved
  rcases h with h | h <;> simp [h]

/-! ## Laws: change admission, unknown standing, and moves -/

/-- Checking any entry whose standing is unknown always refuses. -/
theorem checkOne_unknown (want : Want) : checkOne want .unknown = some .unknown := rfl

/-- Helper: when `admitFrom entries k = .yes`, every entry from `k` onward is distinct and valid. -/
theorem admitFrom_ok_mem (entries : List Entry) (k : Nat)
    (h : admitFrom entries k = .yes) :
    ∀ i, k ≤ i → (hi : i < entries.length) →
      seenBefore entries i entries[i].cell = false ∧
      checkOne entries[i].want entries[i].standing = none := by
  intro i hki hi
  induction hk : entries.length - k generalizing k with
  | zero => omega
  | succ d ih =>
    unfold admitFrom at h
    have hkl : k < entries.length := by omega
    simp only [hkl, ↓reduceDIte] at h
    by_cases hdup : seenBefore entries k entries[k].cell = true
    · simp [hdup] at h
    · simp only [Bool.not_eq_true] at hdup
      simp only [hdup, Bool.false_eq_true, ↓reduceIte] at h
      cases hchk : checkOne entries[k].want entries[k].standing with
      | some why => simp [hchk] at h
      | none =>
        simp only [hchk] at h
        by_cases hik : i = k
        · subst hik; exact ⟨hdup, hchk⟩
        · exact ih (k + 1) h (by omega) (by omega)

/-- A cell whose standing could not be taken is refused, whatever is
wanted. -/
theorem unknown_never_admits (entries : List Entry) (i : Nat) (e : Entry)
    (he : entries[i]? = some e) (hu : e.standing = .unknown) :
    admit entries ≠ .yes := by
  intro h
  unfold admit at h
  by_cases hnil : entries = []
  · simp [hnil] at h
  · simp only [hnil, ↓reduceIte] at h
    have hi : i < entries.length := by
      by_cases hlt : i < entries.length
      · exact hlt
      · rw [List.getElem?_eq_none (by omega)] at he
        cases he
    have heq : entries[i] = e := by
      rw [List.getElem?_eq_getElem hi] at he
      exact Option.some.inj he
    have ⟨_, hchk⟩ := admitFrom_ok_mem entries 0 h i (Nat.zero_le i) hi
    rw [heq, hu, checkOne_unknown] at hchk
    cases hchk

/-- An admitted change has no duplicate cell. -/
theorem admit_distinct_cells (entries : List Entry) (h : admit entries = .yes)
    (i j : Nat) (hij : i < j) (hj : j < entries.length) :
    entries[i].cell ≠ entries[j].cell := by
  unfold admit at h
  by_cases hnil : entries = []
  · simp [hnil] at h
  · simp only [hnil, ↓reduceIte] at h
    have ⟨hdup, _⟩ := admitFrom_ok_mem entries 0 h j (Nat.zero_le j) hj
    intro heq
    have hmem : entries[i] ∈ entries.take j := by
      have hi : i < (entries.take j).length := by simp; omega
      have : (entries.take j)[i] = entries[i] := List.getElem_take
      rw [← this]
      exact List.getElem_mem hi
    have hany : seenBefore entries j entries[j].cell = true := by
      unfold seenBefore
      exact List.any_eq_true.mpr ⟨entries[i], hmem, decide_eq_true heq⟩
    rw [hany] at hdup
    cases hdup

/-- A move names two distinct cells: target absent and source standing
with a named-admitting view. -/
theorem move_two_cells (src dst : Nat) (srcS dstS : Standing)
    (h : admit [(moveCells src dst srcS dstS).first, (moveCells src dst srcS dstS).second] = .yes) :
    dst ≠ src ∧ dstS = .absent ∧
      ∃ held gen, srcS = .stands held gen ∧ admitsNamed held gen = true := by
  have hne : dst ≠ src := by
    have := admit_distinct_cells _ h 0 1 (by omega) (by simp)
    simpa [moveCells] using this
  unfold admit at h
  simp only [List.cons_ne_nil, ↓reduceIte] at h
  have ⟨_, hc0⟩ := admitFrom_ok_mem _ 0 h 0 (by omega) (by simp)
  have ⟨_, hc1⟩ := admitFrom_ok_mem _ 0 h 1 (by omega) (by simp)
  simp only [moveCells, List.getElem_cons_zero, List.getElem_cons_succ] at hc0 hc1
  refine ⟨hne, ?_, ?_⟩
  · cases dstS <;> simp [checkOne] at hc0
    rfl
  · cases srcS with
    | stands held gen =>
      simp only [checkOne] at hc1
      split at hc1
      · rename_i ha; exact ⟨held, gen, rfl, ha⟩
      · cases held <;> simp at hc1
    | absent => simp [checkOne] at hc1
    | moved => simp [checkOne] at hc1
    | unknown => simp [checkOne] at hc1

/-- Apply one cell write step of a move to a cell-value map `w`: target
gets `bytes`, source gets `absent`. -/
def applyMoveStep {ν : Type} (absent bytes : ν) (w : Nat → ν) (e : Entry) : Nat → ν :=
  fun c =>
    if c = e.cell then
      match e.want with
      | .absent => bytes
      | _ => absent
    else w c

/-- However far an admitted move got when it was cut off (0, 1, or 2 steps),
the bytes stand at its source or at its target: writing target first never
leaves the bytes at neither name. -/
theorem move_keeps_bytes {ν : Type} (absent bytes : ν) (w : Nat → ν)
    (src dst : Nat) (srcS dstS : Standing)
    (h : admit [(moveCells src dst srcS dstS).first, (moveCells src dst srcS dstS).second] = .yes)
    (hw : w src = bytes) (n : Nat) :
    (([(moveCells src dst srcS dstS).first, (moveCells src dst srcS dstS).second].take n).foldl
      (applyMoveStep absent bytes) w src = bytes) ∨
    (([(moveCells src dst srcS dstS).first, (moveCells src dst srcS dstS).second].take n).foldl
      (applyMoveStep absent bytes) w dst = bytes) := by
  have hne : dst ≠ src := (move_two_cells src dst srcS dstS h).1
  match n with
  | 0 => exact Or.inl hw
  | 1 => exact Or.inr (by simp [moveCells, applyMoveStep])
  | _ + 2 =>
    exact Or.inr (by simp [moveCells, applyMoveStep, hne])

/-! ## Laws: crash recovery report -/

/-- Startup recovery from an open journal line yields no write. -/
theorem stands_writes_nothing (found : List Found) :
    recoveryWrites (stands found) = [] := rfl

/-- Startup recovery names exactly the cells that hold the new value:
`all` iff non-empty and every cell is `new`, `some n` iff `0 < n < len`
and `n` is the exact count of `new` cells, and `none` iff no cell is `new`. -/
theorem stands_names_what_holds (found : List Found) :
    (stands found = .all ↔ found ≠ [] ∧ ∀ f ∈ found, f = .new) ∧
    (∀ n, stands found = .some n ↔
      n = (found.filter (fun f => decide (f = .new))).length ∧ 0 < n ∧ n < found.length) ∧
    (stands found = .none ↔ ∀ f ∈ found, f ≠ .new) := by
  have hle : (found.filter (fun f => decide (f = .new))).length ≤ found.length :=
    List.length_filter_le _ _
  have hzero : (found.filter (fun f => decide (f = .new))).length = 0 ↔ ∀ f ∈ found, f ≠ .new := by
    rw [List.length_eq_zero_iff, List.filter_eq_nil_iff]
    simp
  have hsplit : ∀ l : List Found,
      (l.filter (fun f => decide (f = .new))).length +
      (l.filter (fun f => !decide (f = .new))).length = l.length := by
    intro l
    induction l with
    | nil => rfl
    | cons x xs ih =>
      cases hx : decide (x = .new) <;> simp [hx, List.length_cons] <;> omega
  have hfull : (found.filter (fun f => decide (f = .new))).length = found.length ↔
      ∀ f ∈ found, f = .new := by
    constructor
    · intro heq f hf
      by_cases hne : f = .new
      · exact hne
      · exfalso
        have h1 := hsplit found
        have hpos : 0 < (found.filter (fun f => !decide (f = .new))).length := by
          rw [List.length_pos_iff]
          intro hnil
          have := List.filter_eq_nil_iff.mp hnil f hf
          simp [hne] at this
        omega
    · intro hall
      have : found.filter (fun f => decide (f = .new)) = found :=
        List.filter_eq_self.mpr fun f hf => decide_eq_true (hall f hf)
      rw [this]
  unfold stands
  generalize hk : (found.filter (fun f => decide (f = .new))).length = k at hle hzero hfull ⊢
  by_cases hz : k = 0
  · subst hz
    refine ⟨?_, ?_, ?_⟩
    · simp only [↓reduceIte, reduceCtorEq, false_iff, not_and]
      intro hne hall
      have hl0 : found.length = 0 := (hfull.mpr hall).symm
      exact hne (List.eq_nil_of_length_eq_zero hl0)
    · intro n
      simp only [↓reduceIte, reduceCtorEq, false_iff]
      rintro ⟨rfl, hpos, _⟩; omega
    · simp only [↓reduceIte, true_iff]
      exact hzero.mp rfl
  · by_cases ha : k = found.length
    · have hfl : found.length ≠ 0 := by omega
      refine ⟨?_, ?_, ?_⟩
      · simp only [hz, ↓reduceIte]
        simp only [ha, ↓reduceIte, true_iff]
        refine ⟨?_, hfull.mp ha⟩
        intro hnil; subst hnil; exact hfl rfl
      · intro n
        simp only [hz, ↓reduceIte]
        simp only [ha, ↓reduceIte, reduceCtorEq, false_iff]
        rintro ⟨rfl, _, hlt⟩; omega
      · simp only [hz, ↓reduceIte]
        simp only [ha, ↓reduceIte, reduceCtorEq, false_iff]
        intro hnone; exact hz (hzero.mpr hnone)
    · refine ⟨?_, ?_, ?_⟩
      · simp only [hz, ha, ↓reduceIte, reduceCtorEq, false_iff, not_and]
        intro _ hall; exact ha (hfull.mpr hall)
      · intro n
        simp only [hz, ha, ↓reduceIte, Stands.some.injEq]
        constructor
        · intro rfl; exact ⟨rfl, by omega, by omega⟩
        · rintro ⟨rfl, _, _⟩; rfl
      · simp only [hz, ha, ↓reduceIte, reduceCtorEq, false_iff]
        intro hnone; exact hz (hzero.mpr hnone)

end Calculus.Change
