import Calculus.Term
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

/-! ## Unified cell change across files, refs, and records (#1737) -/

/-- Closed list of rewrite rules a cell change may carry. -/
inductive Rule where
  | put
  | splice
  | delete
  | move
  | append
  deriving DecidableEq, Repr

/-- What preimage one unified cell write requires. -/
inductive CellWant where
  | absent
  | view (whole : Bool)
  | bytes
  | digest (expected : Nat)
  deriving DecidableEq, Repr

/-- What the store's reader found for one cell at decision time. -/
inductive CellStanding where
  | absent
  | stands (digest : Nat) (held : Held) (generation : Nat)
  | moved
  | unknown
  deriving DecidableEq

/-- Why one unified cell write was refused before any write. -/
inductive CellRefusal where
  | outOfScope | unknown | exists_ | missing | lost | stale | notWhole
  deriving DecidableEq, Repr

/-- Admission verdict for one unified cell write. -/
inductive CellAdmit where
  | admit
  | refused (why : CellRefusal)
  deriving DecidableEq, Repr

/-- Decide whether one cell write across files, refs, or records is
admitted before any write occurs. -/
def admitCell (inScope : Bool) (want : CellWant) (rule : Rule) (standing : CellStanding) :
    CellAdmit :=
  match standing with
  | .unknown => .refused .unknown
  | .absent =>
    if !inScope then .refused .outOfScope
    else match want with
      | .absent =>
        match rule with
        | .put | .move | .append => .admit
        | .delete | .splice => .refused .missing
      | .view true =>
        match rule with
        | .put => .admit
        | .splice | .delete | .move | .append => .refused .missing
      | .view false | .bytes | .digest _ => .refused .missing
  | .moved =>
    if !inScope then .refused .outOfScope
    else match want with
      | .absent => .refused .exists_
      | .view _ | .bytes | .digest _ => .refused .stale
  | .stands digest held gen =>
    if !inScope then .refused .outOfScope
    else match want with
      | .absent => .refused .exists_
      | .view true =>
        if admitsWhole held gen then .admit
        else match held with
          | .lost => .refused .lost
          | .whole _ => .refused .stale
          | .none | .named _ => .refused .notWhole
      | .view false | .bytes =>
        if admitsNamed held gen then .admit
        else match held with
          | .lost => .refused .lost
          | _ => .refused .stale
      | .digest expected =>
        match held with
        | .lost => .refused .lost
        | _ =>
          if digest = expected ∧ admitsNamed held gen = true then .admit
          else .refused .stale

/-- What startup recovery observed at one cell across files, refs, or records. -/
structure CellOutcome where
  expected : Nat
  actual : Nat
  isAncestor : Bool
  readable : Bool
  deriving DecidableEq, Repr

/-- Whether one observed cell holds the new value (exact digest or ref ancestor)
and was readable. -/
def outcomeHolds (c : CellOutcome) : Bool :=
  c.readable && (decide (c.actual = c.expected) || c.isAncestor)

/-- Classify what stands after a stop from each cell's observed outcome. -/
def standsAfter (cells : List CellOutcome) : Stands :=
  let hold := (cells.filter outcomeHolds).length
  if hold = 0 then .none
  else if hold = cells.length then .all
  else .some hold

/-- No cell outside the held scope is ever admitted by `admitCell`. -/
theorem admit_cell_requires_scope (want : CellWant) (rule : Rule) (standing : CellStanding) :
    admitCell false want rule standing ≠ .admit := by
  cases standing <;> cases want <;> cases rule <;> simp [admitCell]

/-- A cell whose standing is unknown is refused by `admitCell`, whatever is wanted. -/
theorem admit_cell_unknown_refused (inScope : Bool) (want : CellWant) (rule : Rule) :
    admitCell inScope want rule .unknown = .refused .unknown := rfl

/-- A digest-pinned cell admits iff it is in scope, stands at the exact
expected digest, and its held view admits named edits. -/
theorem admit_cell_digest_exact (inScope : Bool) (expected : Nat) (rule : Rule)
    (standing : CellStanding) :
    admitCell inScope (.digest expected) rule standing = .admit ↔
      inScope = true ∧ ∃ held gen,
        standing = .stands expected held gen ∧ admitsNamed held gen = true := by
  cases inScope with
  | false => cases standing <;> simp [admitCell]
  | true =>
    cases standing with
    | unknown | absent | moved => simp [admitCell]
    | stands d h g =>
      cases h with
      | lost => simp [admitCell, admitsNamed]
      | none =>
        by_cases hd : d = expected
        · subst hd
          exact ⟨fun _ => ⟨rfl, .none, g, rfl, rfl⟩, fun _ => by simp [admitCell, admitsNamed]⟩
        · simp [admitCell, hd]
      | named g0 =>
        by_cases hd : d = expected
        · subst hd
          simp only [admitCell, admitsNamed, Bool.not_true, Bool.false_eq_true, ↓reduceIte, true_and,
            decide_eq_true_eq]
          constructor
          · intro h1
            split at h1
            · rename_i hg; exact ⟨.named g0, g, rfl, by simp [hg]⟩
            · cases h1
          · rintro ⟨held, gen, heq, hok⟩
            cases heq
            have hgg : g0 = g := by simpa [admitsNamed] using hok
            simp [hgg]
        · simp [admitCell, hd]
      | whole g0 =>
        by_cases hd : d = expected
        · subst hd
          simp only [admitCell, admitsNamed, Bool.not_true, Bool.false_eq_true, ↓reduceIte, true_and,
            decide_eq_true_eq]
          constructor
          · intro h1
            split at h1
            · rename_i hg; exact ⟨.whole g0, g, rfl, by simp [hg]⟩
            · cases h1
          · rintro ⟨held, gen, heq, hok⟩
            cases heq
            have hgg : g0 = g := by simpa [admitsNamed] using hok
            simp [hgg]
        · simp [admitCell, hd]

/-- A whole-view requirement over an existing cell admits only with a current
whole-file view. -/
theorem admit_cell_whole_needs_whole (inScope : Bool) (rule : Rule)
    (digest : Nat) (held : Held) (gen : Nat)
    (h : admitCell inScope (.view true) rule (.stands digest held gen) = .admit) :
    inScope = true ∧ held = .whole gen := by
  cases inScope with
  | false => simp [admitCell] at h
  | true =>
    simp only [admitCell, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at h
    split at h
    · rename_i ha
      exact ⟨rfl, whole_needs_whole_view held gen ha⟩
    · cases held <;> simp at h

/-- Recovery from `standsAfter` performs no write. -/
theorem stands_after_writes_nothing (cells : List CellOutcome) :
    recoveryWrites (standsAfter cells) = [] := rfl

/-- `standsAfter` names `all` iff non-empty and every cell holds, `none` iff
no cell holds, and `some n` iff `0 < n < len` and `n` cells hold. -/
theorem stands_after_exact (cells : List CellOutcome) :
    (standsAfter cells = .all ↔ cells ≠ [] ∧ ∀ c ∈ cells, outcomeHolds c = true) ∧
    (∀ n, standsAfter cells = .some n ↔
      n = (cells.filter outcomeHolds).length ∧ 0 < n ∧ n < cells.length) ∧
    (standsAfter cells = .none ↔ ∀ c ∈ cells, outcomeHolds c = false) := by
  have hle : (cells.filter outcomeHolds).length ≤ cells.length := List.length_filter_le _ _
  have hzero : (cells.filter outcomeHolds).length = 0 ↔ ∀ c ∈ cells, outcomeHolds c = false := by
    rw [List.length_eq_zero_iff, List.filter_eq_nil_iff]
    simp
  have hsplit : ∀ l : List CellOutcome,
      (l.filter outcomeHolds).length + (l.filter (fun c => !outcomeHolds c)).length = l.length := by
    intro l
    induction l with
    | nil => rfl
    | cons x xs ih => cases hx : outcomeHolds x <;> simp [hx, List.length_cons] <;> omega
  have hfull : (cells.filter outcomeHolds).length = cells.length ↔
      ∀ c ∈ cells, outcomeHolds c = true := by
    constructor
    · intro heq c hc
      cases hxc : outcomeHolds c with
      | true => rfl
      | false =>
        exfalso
        have h1 := hsplit cells
        have hpos : 0 < (cells.filter (fun c => !outcomeHolds c)).length := by
          rw [List.length_pos_iff]
          intro hnil
          have := List.filter_eq_nil_iff.mp hnil c hc
          simp [hxc] at this
        omega
    · intro hall
      rw [List.filter_eq_self.mpr hall]
  unfold standsAfter
  generalize hk : (cells.filter outcomeHolds).length = k at hle hzero hfull ⊢
  by_cases hz : k = 0
  · subst hz
    refine ⟨?_, ?_, ?_⟩
    · simp only [↓reduceIte, reduceCtorEq, false_iff, not_and]
      intro hne hall
      exact hne (List.eq_nil_of_length_eq_zero (hfull.mpr hall).symm)
    · intro n; simp only [↓reduceIte, reduceCtorEq, false_iff]; rintro ⟨rfl, hpos, _⟩; omega
    · simp only [↓reduceIte, true_iff]; exact hzero.mp rfl
  · by_cases ha : k = cells.length
    · have hfl : cells.length ≠ 0 := by omega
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

/-! ## Unified store-change laws and four store bridges (#1737) -/

/-- Compare-and-swap law: every cell written by an admitted change held
its declared preimage in the prior world. -/
theorem change_cas {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w' : κ → ν}
    {xs : List (Calculus.Term.Write κ ν)}
    (h : Calculus.Term.Changes held w xs w') :
    ∀ x ∈ xs, w x.cell = x.pre :=
  Calculus.Term.change_cas h

/-- Exactness: after an admitted change every written cell holds its
declared postimage. -/
theorem change_exact {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w' : κ → ν}
    {xs : List (Calculus.Term.Write κ ν)}
    (h : Calculus.Term.Changes held w xs w') :
    ∀ x ∈ xs, w' x.cell = x.post :=
  Calculus.Term.change_exact h

/-- Frame: no cell unnamed by an admitted change moves. -/
theorem change_frame {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w' : κ → ν}
    {xs : List (Calculus.Term.Write κ ν)}
    (h : Calculus.Term.Changes held w xs w') {c : κ} (hc : ∀ x ∈ xs, x.cell ≠ c) :
    w' c = w c :=
  Calculus.Term.change_frame h c hc

/-- Soundness: an admitted change touches no cell outside `held`. -/
theorem change_sound {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w' : κ → ν}
    {xs : List (Calculus.Term.Write κ ν)}
    (h : Calculus.Term.Changes held w xs w') {c : κ} (hc : ¬ held c) :
    w' c = w c :=
  Calculus.Term.change_sound h c hc

/-- Determinism: the world after a change is uniquely determined by the
world before and the write list. -/
theorem change_determined {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w₁ w₂ : κ → ν}
    {xs : List (Calculus.Term.Write κ ν)}
    (h₁ : Calculus.Term.Changes held w xs w₁) (h₂ : Calculus.Term.Changes held w xs w₂) :
    w₁ = w₂ :=
  Calculus.Term.change_determined h₁ h₂

/-- Completeness: any finite change within held cells is realized by a
single `Changes` list. -/
theorem change_complete {κ ν : Type} [DecidableEq κ] (held : κ → Prop) (w w' : κ → ν)
    (cs : List κ) (hdist : Calculus.Term.Distinct cs)
    (hheld : ∀ c ∈ cs, held c) (hother : ∀ c, c ∉ cs → w' c = w c) :
    ∃ xs, Calculus.Term.Changes held w xs w' :=
  Calculus.Term.change_complete held w w' cs hdist hheld hother

/-- Rewrite CAS: every cell rewritten by a rule satisfied its `want`
predicate in the prior world. -/
theorem rewrite_cas {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w' : κ → ν}
    {xs : List (Calculus.Term.Rewrite κ ν)}
    (h : Calculus.Term.Rewrites held w xs w') :
    ∀ x ∈ xs, x.want (w x.cell) :=
  Calculus.Term.rewrite_cas h

/-- Rewrite exactness: every rewritten cell holds its rule applied to
the prior value. -/
theorem rewrite_exact {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w' : κ → ν}
    {xs : List (Calculus.Term.Rewrite κ ν)}
    (h : Calculus.Term.Rewrites held w xs w') :
    ∀ x ∈ xs, w' x.cell = x.rule (w x.cell) :=
  Calculus.Term.rewrite_exact h

/-- Rewrite determinism: the world after a rewrite is fixed by the prior
world and the rule list. -/
theorem rewrite_determined {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w₁ w₂ : κ → ν}
    {xs : List (Calculus.Term.Rewrite κ ν)}
    (h₁ : Calculus.Term.Rewrites held w xs w₁) (h₂ : Calculus.Term.Rewrites held w xs w₂) :
    w₁ = w₂ :=
  Calculus.Term.rewrite_determined h₁ h₂

/-- A constant-value `Changes` is the constant-rule case of `Rewrites`. -/
theorem changes_iff_rewrites {κ ν : Type} [DecidableEq κ] {held : κ → Prop} {w w' : κ → ν}
    {xs : List (Calculus.Term.Write κ ν)} :
    Calculus.Term.Changes held w xs w' ↔
      Calculus.Term.Rewrites held w (xs.map Calculus.Term.Write.rewrite) w' :=
  Calculus.Term.changes_iff_rewrites

/-- Bridge 1: a single-file splice is a one-cell `Rewrites` carrying the
splice rule, preserving every other cell. -/
theorem splice_is_change {κ ν : Type} [DecidableEq κ] {held : κ → Prop}
    (w : κ → ν) (file : κ) (want : ν → Prop) (spliceFn : ν → ν)
    (hh : held file) (hw : want (w file)) :
    let w' := fun c => if c = file then spliceFn (w file) else w c
    Calculus.Term.Rewrites held w [⟨file, want, spliceFn⟩] w' ∧
      (∀ c, c ≠ file → w' c = w c) := by
  refine ⟨⟨⟨?_, ?_⟩, ?_⟩, fun c hc => by simp [hc]⟩
  · intro x hx; simp at hx; subst hx; exact ⟨hh, hw⟩
  · simp [Calculus.Term.Distinct]
  · funext c; by_cases hc : c = file <;> simp [hc, Calculus.Term.rput]

/-- Bridge 2: creating a new file or record is a one-cell `Changes` over
`absent`, failing if the cell already holds anything else. -/
theorem create_is_change {κ ν : Type} [DecidableEq κ] {held : κ → Prop}
    (absent : ν) (w : κ → ν) (cell : κ) (val : ν)
    (hh : held cell) (ha : w cell = absent) :
    let w' := fun c => if c = cell then val else w c
    Calculus.Term.Changes held w [⟨cell, absent, val⟩] w' ∧
      w' cell = val ∧ ∀ c, c ≠ cell → w' c = w c := by
  refine ⟨⟨⟨?_, ?_⟩, ?_⟩, by simp, fun c hc => by simp [hc]⟩
  · intro x hx; simp at hx; subst hx; exact ⟨hh, ha⟩
  · simp [Calculus.Term.Distinct]
  · funext c; simp [Calculus.Term.put]

/-- Bridge 3: a Git commit moving a ref from its planned tip `base` to
`commitId` is a one-cell `Changes` over that ref cell. -/
theorem commit_is_change {κ ν : Type} [DecidableEq κ] {held : κ → Prop}
    (w : κ → ν) (refCell : κ) (base commitId : ν)
    (hh : held refCell) (hb : w refCell = base) :
    let w' := fun c => if c = refCell then commitId else w c
    Calculus.Term.Changes held w [⟨refCell, base, commitId⟩] w' ∧
      w' refCell = commitId ∧ ∀ c, c ≠ refCell → w' c = w c := by
  refine ⟨⟨⟨?_, ?_⟩, ?_⟩, by simp, fun c hc => by simp [hc]⟩
  · intro x hx; simp at hx; subst hx; exact ⟨hh, hb⟩
  · simp [Calculus.Term.Distinct]
  · funext c; simp [Calculus.Term.put]

/-- Bridge 4: adopting a child's distinct changed files whose preimages
still match their base is a multi-cell `Changes` over the parent tree. -/
theorem adopt_is_change {κ ν : Type} [DecidableEq κ] {held : κ → Prop}
    (w : κ → ν) (writes : List (Calculus.Term.Write κ ν))
    (hdist : Calculus.Term.Distinct (writes.map (·.cell)))
    (hheld : ∀ x ∈ writes, held x.cell)
    (hbase : ∀ x ∈ writes, w x.cell = x.pre) :
    let w' := writes.foldl Calculus.Term.put w
    Calculus.Term.Changes held w writes w' ∧
      (∀ x ∈ writes, w' x.cell = x.post) ∧
      (∀ c, (∀ x ∈ writes, x.cell ≠ c) → w' c = w c) := by
  have hchg : Calculus.Term.Changes held w writes (writes.foldl Calculus.Term.put w) :=
    ⟨⟨fun x hx => ⟨hheld x hx, hbase x hx⟩, hdist⟩, rfl⟩
  exact ⟨hchg, Calculus.Term.change_exact hchg, fun c hc => Calculus.Term.change_frame hchg c hc⟩

/-- Undo is a change: reversing every write `⟨cell, pre, post⟩` to
`⟨cell, post, pre⟩` on the post-change world restores the exact prior world. -/
theorem undo_is_a_change {κ ν : Type} [DecidableEq κ] {held : κ → Prop}
    {w w' : κ → ν} {xs : List (Calculus.Term.Write κ ν)}
    (h : Calculus.Term.Changes held w xs w') :
    let inv := xs.map fun x => (⟨x.cell, x.post, x.pre⟩ : Calculus.Term.Write κ ν)
    Calculus.Term.Changes held w' inv w := by
  refine ⟨⟨?_, ?_⟩, ?_⟩
  · intro y hy
    simp only [List.mem_map] at hy
    obtain ⟨x, hx, rfl⟩ := hy
    exact ⟨(h.1.1 x hx).1, Calculus.Term.change_exact h x hx⟩
  · have hmap : (xs.map (fun x => (⟨x.cell, x.post, x.pre⟩ : Calculus.Term.Write κ ν))).map (·.cell) =
        xs.map (·.cell) := by
      simp [List.map_map, Function.comp_def]
    rw [hmap]
    exact h.1.2
  · funext c
    by_cases hmem : ∃ x ∈ xs, x.cell = c
    · obtain ⟨x, hx, hxc⟩ := hmem
      subst hxc
      have hdist : Calculus.Term.Distinct
          ((xs.map (fun x => (⟨x.cell, x.post, x.pre⟩ : Calculus.Term.Write κ ν))).map (·.cell)) := by
        simpa [List.map_map, Function.comp_def] using h.1.2
      have hin : (⟨x.cell, x.post, x.pre⟩ : Calculus.Term.Write κ ν) ∈
          xs.map (fun x => (⟨x.cell, x.post, x.pre⟩ : Calculus.Term.Write κ ν)) :=
        List.mem_map_of_mem hx
      have hfold := Calculus.Term.foldl_put_mem _ w' hdist _ hin
      exact (h.1.1 x hx).2.trans hfold.symm
    · have hother : ∀ y ∈ xs.map (fun x => (⟨x.cell, x.post, x.pre⟩ : Calculus.Term.Write κ ν)),
          y.cell ≠ c := by
        intro y hy heq
        simp only [List.mem_map] at hy
        obtain ⟨x, hx, rfl⟩ := hy
        exact hmem ⟨x, hx, heq⟩
      have hno : ∀ x ∈ xs, x.cell ≠ c := fun x hx heq => hmem ⟨x, hx, heq⟩
      rw [Calculus.Term.foldl_put_other c _ w' hother]
      exact (Calculus.Term.change_frame h c hno).symm

end Calculus.Change
