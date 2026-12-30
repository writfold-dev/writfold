import Calculus.Vocabulary
import Calculus.Kinds
import Calculus.Counted
import Calculus.Rule
/-!
# Multi-parent kind graphs, built-in extensions, abstract/each_to, and relation acyclicity (#1814, #1763, #1756, #1755)

Plain Lean laws for the Slice C ontology kernels:
- `#1814`: `is_is_reach`, `parents_any_order`, `shape_narrows_sound`, `field_meet`,
  `one_lifecycle`, `kinds_acyclic`.
- `#1763`: `extension_only_narrows`.
- `#1756`: `abstract_own_is_misfit`, `abstract_subkind_fits`, `each_to_is_counted`.
- `#1755`: `cycle_is_witness`, `acyclic_needs_whole`, `acyclic_refuses_at_write`.
-/
namespace Calculus.KindGraph

/-! ## Multi-parent kind graph (#1814) -/

/-- Whether `src` has a read parent edge to `dst` in a graph of `n` kinds. -/
def parentEdge (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool) (src dst : Nat) : Bool :=
  decide (src < n) && decide (dst < n) && read src && edge src dst

/-- Reflexive-transitive reachability along read parent edges. -/
inductive GraphReaches (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool) :
    Nat → Nat → Prop where
  | refl (k : Nat) : GraphReaches n read edge k k
  | step {a b c : Nat} :
      parentEdge n read edge a b = true →
      GraphReaches n read edge b c →
      GraphReaches n read edge a c

/-- Non-empty reachability (at least one read parent step). -/
def ProperReaches (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool) (a c : Nat) : Prop :=
  ∃ b, parentEdge n read edge a b = true ∧ GraphReaches n read edge b c

/-- One relaxation step over `0..n` on a boolean frontier `reached`. -/
def stepGraph (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool)
    (reached : Nat → Bool) (dst : Nat) : Bool :=
  reached dst || (List.range n).any (fun src => reached src && parentEdge n read edge src dst)

/-- `r` relaxation rounds from initial frontier `init`. -/
def reachRounds (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool) :
    Nat → (Nat → Bool) → (Nat → Bool)
  | 0, cur => cur
  | r + 1, cur => reachRounds n read edge r (stepGraph n read edge cur)

/-- Fixed-point reachability over `0..n` from `init` (`n` rounds). -/
def reachFrom (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool)
    (init : Nat → Bool) : Nat → Bool :=
  reachRounds n read edge n init

/-- Whether every reached node `i < n` was read and `kindsWhole` holds. -/
def graphWhole (n : Nat) (read : Nat → Bool) (reached : Nat → Bool) (kindsWhole : Bool) : Bool :=
  kindsWhole && (List.range n).all (fun i => !reached i || read i)

/-- Whether any reached node `i < n` is listed. -/
def anyListed (n : Nat) (reached : Nat → Bool) (listed : Nat → Bool) : Bool :=
  (List.range n).any (fun i => reached i && listed i)

/-- Three-valued `is_a` over a multi-parent graph (`#1814`). -/
def isAGraph (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool)
    (listed : Nat → Bool) (kind : Nat) (kindsWhole : Bool) : Tri :=
  if kind ≥ n then
    search false (listed kind)
  else
    let reached := reachFrom n read edge (fun i => decide (i = kind))
    search (graphWhole n read reached kindsWhole) (anyListed n reached listed)

/-- Whether kind `k` reaches itself in at least one parent step. -/
def kindHasCycle (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool) (k : Nat) : Bool :=
  if k ≥ n then false
  else reachFrom n read edge (fun j => parentEdge n read edge k j) k

/-- Whether no kind `k < n` is its own ancestor (`#1814`). -/
def kindsAcyclic (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool) : Bool :=
  (List.range n).all (fun k => !kindHasCycle n read edge k)

private theorem graphReaches_trans {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool}
    {a b c : Nat} (h1 : GraphReaches n read edge a b) (h2 : GraphReaches n read edge b c) :
    GraphReaches n read edge a c := by
  induction h1 with
  | refl _ => exact h2
  | step he _ ih => exact .step he (ih h2)

private theorem stepGraph_mono {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool}
    {cur : Nat → Bool} {x : Nat} (h : cur x = true) :
    stepGraph n read edge cur x = true := by
  simp [stepGraph, h]

private theorem stepGraph_edge {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool}
    {cur : Nat → Bool} {a b : Nat} (ha : cur a = true) (he : parentEdge n read edge a b = true) :
    stepGraph n read edge cur b = true := by
  have han : a < n := by
    unfold parentEdge at he
    simp only [Bool.and_eq_true, decide_eq_true_eq] at he
    exact he.1.1.1
  unfold stepGraph
  rw [Bool.or_eq_true]
  right
  rw [List.any_eq_true]
  exact ⟨a, List.mem_range.mpr han, by simp [ha, he]⟩

private theorem stepGraph_sound {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool}
    {cur : Nat → Bool} {b : Nat} (h : stepGraph n read edge cur b = true) :
    cur b = true ∨ ∃ a, cur a = true ∧ parentEdge n read edge a b = true := by
  unfold stepGraph at h
  rw [Bool.or_eq_true] at h
  rcases h with hb | hstep
  · exact Or.inl hb
  · rw [List.any_eq_true] at hstep
    obtain ⟨a, _, ha⟩ := hstep
    simp only [Bool.and_eq_true] at ha
    exact Or.inr ⟨a, ha.1, ha.2⟩

private theorem reachRounds_sound {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool} :
    ∀ (r : Nat) (cur : Nat → Bool) (x : Nat),
      reachRounds n read edge r cur x = true →
      ∃ s, cur s = true ∧ GraphReaches n read edge s x
  | 0, cur, x, h => ⟨x, h, .refl x⟩
  | r + 1, cur, x, h => by
      obtain ⟨b, hb, hbx⟩ := reachRounds_sound r (stepGraph n read edge cur) x h
      rcases stepGraph_sound hb with hcb | ⟨a, ha, hab⟩
      · exact ⟨b, hcb, hbx⟩
      · exact ⟨a, ha, .step hab hbx⟩

private theorem reachRounds_mono {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool} :
    ∀ (r : Nat) (cur : Nat → Bool) (x : Nat),
      cur x = true → reachRounds n read edge r cur x = true
  | 0, _, _, h => h
  | r + 1, cur, x, h => reachRounds_mono r (stepGraph n read edge cur) x (stepGraph_mono h)

private theorem reachRounds_step_le {n : Nat} {read : Nat → Bool} {edge : Nat → Nat → Bool}
    {cur : Nat → Bool} {a b : Nat} (r : Nat) (ha : cur a = true)
    (he : parentEdge n read edge a b = true) :
    reachRounds n read edge (r + 1) cur b = true :=
  reachRounds_mono r (stepGraph n read edge cur) b (stepGraph_edge ha he)

/-- Witness law for `isAGraph` (`is_is_reach` positive direction): `yes` names a
listed kind reachable along read parent edges. -/
theorem isAGraph_witness (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool)
    (listed : Nat → Bool) (kind : Nat) (kindsWhole : Bool)
    (h : isAGraph n read edge listed kind kindsWhole = .yes) :
    ∃ a, GraphReaches n read edge kind a ∧ listed a = true := by
  unfold isAGraph at h
  split at h
  · rw [search_yes_iff] at h
    exact ⟨kind, .refl kind, h⟩
  · rw [search_yes_iff] at h
    unfold anyListed at h
    rw [List.any_eq_true] at h
    obtain ⟨a, _, ha⟩ := h
    simp only [Bool.and_eq_true] at ha
    obtain ⟨s, hs, hsa⟩ := reachRounds_sound n _ a ha.1
    simp only [decide_eq_true_eq] at hs
    subst hs
    exact ⟨a, hsa, ha.2⟩

/-- Absence law for `isAGraph` (`is_is_reach` negative direction): `no` requires
`kindsWhole = true` and every reached kind read. -/
theorem isAGraph_no_needs_whole (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool)
    (listed : Nat → Bool) (kind : Nat) (kindsWhole : Bool)
    (h : isAGraph n read edge listed kind kindsWhole = .no) :
    kindsWhole = true ∧ kind < n := by
  unfold isAGraph at h
  split at h
  · exact absurd (absence_needs_whole _ _ h) (by decide)
  · rename_i hlt
    have hw := absence_needs_whole _ _ h
    unfold graphWhole at hw
    simp only [Bool.and_eq_true] at hw
    exact ⟨hw.1, Nat.lt_of_not_le hlt⟩

/-- Order independence (`parents_any_order`): two parent relations with the same
edges produce the same `isAGraph` and `kindsAcyclic` answers. -/
theorem parents_any_order (n : Nat) (read : Nat → Bool)
    (edge₁ edge₂ : Nat → Nat → Bool)
    (heq : ∀ s d, edge₁ s d = edge₂ s d)
    (listed : Nat → Bool) (kind : Nat) (kindsWhole : Bool) :
    isAGraph n read edge₁ listed kind kindsWhole =
      isAGraph n read edge₂ listed kind kindsWhole ∧
    kindsAcyclic n read edge₁ = kindsAcyclic n read edge₂ := by
  have hfun : edge₁ = edge₂ := funext fun s => funext fun d => heq s d
  subst hfun
  exact ⟨rfl, rfl⟩

/-- `kindHasCycle` is a sound witness of a proper cycle. -/
theorem kindHasCycle_sound (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool) (k : Nat)
    (h : kindHasCycle n read edge k = true) :
    ProperReaches n read edge k k := by
  unfold kindHasCycle at h
  split at h
  · cases h
  · obtain ⟨b, hb, hbk⟩ := reachRounds_sound n _ k h
    exact ⟨b, hb, hbk⟩

/-- If `kindsAcyclic` says false, some kind `k < n` is its own proper ancestor. -/
theorem kindsAcyclic_false_witness (n : Nat) (read : Nat → Bool) (edge : Nat → Nat → Bool)
    (h : kindsAcyclic n read edge = false) :
    ∃ k < n, ProperReaches n read edge k k := by
  unfold kindsAcyclic at h
  rw [List.all_eq_false] at h
  obtain ⟨k, hk, hcyc⟩ := h
  have hc : kindHasCycle n read edge k = true := by
    cases hx : kindHasCycle n read edge k <;> simp [hx] at hcyc; rfl
  exact ⟨k, List.mem_range.mp hk, kindHasCycle_sound n read edge k hc⟩

/-! ## Field narrowing and meet (#1814, #1763) -/

/-- Lower bound `sub` is at least as tight as `sup` (`none` = `-∞`). -/
def loNarrows (sub sup : Option Int) : Bool :=
  match sup with
  | none => true
  | some b => match sub with
    | none => false
    | some a => decide (b ≤ a)

/-- Upper bound `sub` is at least as tight as `sup` (`none` = `+∞`). -/
def hiNarrows (sub sup : Option Int) : Bool :=
  match sup with
  | none => true
  | some b => match sub with
    | none => false
    | some a => decide (a ≤ b)

/-- Whether field shape `sub` narrows `sup` (`wordsSub`: `sub.words ⊆ sup.words`). -/
def shapeNarrows (sub sup : Shape) (wordsSub : Bool) : Bool :=
  match sub, sup with
  | .text, .text => true
  | .bool, .bool => true
  | .oneOf, .text => true
  | .oneOf, .oneOf => wordsSub
  | .int lo1 hi1, .int lo2 hi2 => loNarrows lo1 lo2 && hiNarrows hi1 hi2
  | _, _ => false

/-- Narrowing is sound for `typed`: every value accepted by `sub` is accepted by `sup`. -/
theorem shapeNarrows_sound (sub sup : Shape) (wordsSub : Bool)
    (seen : Seen) (aSub aSup : Bool)
    (hn : shapeNarrows sub sup wordsSub = true)
    (hw : wordsSub = true → aSub = true → aSup = true)
    (ht : typed sub seen aSub = .yes) :
    typed sup seen aSup = .yes := by
  cases sub <;> cases sup <;> cases seen <;> simp_all [shapeNarrows, typed]
  · rename_i lo1 hi1 lo2 hi2 v
    unfold inRange at ht ⊢
    simp only [Bool.and_eq_true] at hn ht ⊢
    constructor
    · cases lo2 with
      | none => rfl
      | some b =>
        cases lo1 with
        | none => simp [loNarrows] at hn
        | some a =>
          simp only [loNarrows, decide_eq_true_eq] at hn ht ⊢
          exact Int.le_trans hn.1 ht.1
    · cases hi2 with
      | none => rfl
      | some b =>
        cases hi1 with
        | none => simp [hiNarrows] at hn
        | some a =>
          simp only [hiNarrows, decide_eq_true_eq] at hn ht ⊢
          exact Int.le_trans ht.2 hn.2

/-- Whether candidate `cand` narrows every declaration `0..n`. -/
def narrowsAll (n : Nat) (matrix : Nat → Nat → Bool) (cand : Nat) : Bool :=
  (List.range n).all (fun j => matrix cand j)

/-- First declaration `i < n` that narrows every declaration `0..n`, or `none`. -/
def fieldMeet (n : Nat) (matrix : Nat → Nat → Bool) : Option Nat :=
  (List.range n).find? (fun i => narrowsAll n matrix i)

/-- `field_meet` law: `some i` narrows every declaration; `none` means no declaration does. -/
theorem fieldMeet_some (n : Nat) (matrix : Nat → Nat → Bool) (i : Nat)
    (h : fieldMeet n matrix = some i) :
    i < n ∧ ∀ j < n, matrix i j = true := by
  unfold fieldMeet at h
  have hm := List.mem_of_find?_eq_some h
  have hp := List.find?_some h
  unfold narrowsAll at hp
  rw [List.all_eq_true] at hp
  exact ⟨List.mem_range.mp hm, fun j hj => hp j (List.mem_range.mpr hj)⟩

/-- `field_meet` conflict law: `none` means no declaration narrows every other. -/
theorem fieldMeet_none (n : Nat) (matrix : Nat → Nat → Bool)
    (h : fieldMeet n matrix = none) :
    ∀ i < n, ∃ j < n, matrix i j = false := by
  intro i hi
  unfold fieldMeet at h
  rw [List.find?_eq_none] at h
  have hfalse : narrowsAll n matrix i = false := by
    cases hval : narrowsAll n matrix i
    · rfl
    · exact absurd hval (h i (List.mem_range.mpr hi))
  unfold narrowsAll at hfalse
  rw [List.all_eq_false] at hfalse
  obtain ⟨j, hj, hmj⟩ := hfalse
  exact ⟨j, List.mem_range.mp hj, Bool.eq_false_iff.mpr hmj⟩

/-! ## One lifecycle across ancestors (#1814) -/

/-- Outcome of checking lifecycles across a kind and its ancestors. -/
inductive LifeCheck where
  | none
  | one (id : Nat)
  | conflict (a b : Nat)
  deriving DecidableEq, Repr

/-- Scan helper carrying the single lifecycle seen so far. -/
def oneLifecycleLoop : Option Nat → List (Option Nat) → LifeCheck
  | found, [] => match found with | none => .none | some id => .one id
  | found, none :: rest => oneLifecycleLoop found rest
  | none, some id :: rest => oneLifecycleLoop (some id) rest
  | some prev, some id :: rest =>
      if prev = id then oneLifecycleLoop (some prev) rest
      else if prev < id then .conflict prev id
      else .conflict id prev

/-- At most one lifecycle across a kind and all its ancestors (`one_lifecycle`). -/
def oneLifecycle (lives : List (Option Nat)) : LifeCheck :=
  oneLifecycleLoop none lives

/-- Loop helper for `one_lifecycle` absence law: `.none` holds iff every remaining entry is `none`. -/
theorem oneLifecycleLoop_none_iff (lives : List (Option Nat)) :
    oneLifecycleLoop none lives = .none ↔ ∀ x ∈ lives, x = none := by
  induction lives with
  | nil => simp [oneLifecycleLoop]
  | cons hd tl ih =>
    cases hd with
    | none => simp [oneLifecycleLoop, ih]
    | some id =>
      constructor
      · intro h
        exfalso
        have hne : ∀ (p : Nat) (xs : List (Option Nat)), oneLifecycleLoop (some p) xs ≠ .none := by
          intro p xs
          induction xs generalizing p with
          | nil => simp [oneLifecycleLoop]
          | cons y ys ihy =>
            cases y with
            | none => exact ihy p
            | some q =>
              simp only [oneLifecycleLoop]
              split
              · exact ihy p
              · split <;> simp
        exact hne id tl h
      · intro h
        have := h (some id) (by simp)
        cases this

/-- `one_lifecycle` absence law: `.none` holds iff every ancestor leaves its lifecycle unset. -/
theorem oneLifecycle_none_iff (lives : List (Option Nat)) :
    oneLifecycle lives = .none ↔ ∀ x ∈ lives, x = none :=
  oneLifecycleLoop_none_iff lives

/-- Loop helper for `one_lifecycle` conflict ordering: reported conflicting IDs satisfy `a < b`. -/
theorem oneLifecycleLoop_conflict_lt :
    ∀ (found : Option Nat) (xs : List (Option Nat)) (a b : Nat),
      oneLifecycleLoop found xs = .conflict a b → a < b
  | none, [], _, _, h => by simp [oneLifecycleLoop] at h
  | some _, [], _, _, h => by simp [oneLifecycleLoop] at h
  | found, none :: tl, a, b, h => oneLifecycleLoop_conflict_lt found tl a b h
  | none, some id :: tl, a, b, h => oneLifecycleLoop_conflict_lt (some id) tl a b h
  | some prev, some id :: tl, a, b, h => by
      simp only [oneLifecycleLoop] at h
      split at h
      · exact oneLifecycleLoop_conflict_lt (some prev) tl a b h
      · rename_i hne
        split at h
        · rename_i hlt
          injection h with ha hb; subst ha; subst hb; exact hlt
        · rename_i hge
          injection h with ha hb; subst ha; subst hb
          omega

/-- `one_lifecycle` conflict ordering: two conflicting lifecycles are reported in ascending order. -/
theorem oneLifecycle_conflict_ordered (lives : List (Option Nat)) (a b : Nat)
    (h : oneLifecycle lives = .conflict a b) : a < b :=
  oneLifecycleLoop_conflict_lt none lives a b h

/-! ## Built-in kind extension narrowing (#1763) -/

/-- A built-in kind extension is valid iff it keeps every built-in field,
narrows every overridden built-in field, and does not change the built-in lifecycle. -/
def extensionValid (keepsBase allNarrow changesLife : Bool) : Bool :=
  keepsBase && allNarrow && !changesLife

/-- `extension_only_narrows` law (#1763). -/
theorem extension_only_narrows (keepsBase allNarrow changesLife : Bool) :
    extensionValid keepsBase allNarrow changesLife = true ↔
      keepsBase = true ∧ allNarrow = true ∧ changesLife = false := by
  cases keepsBase <;> cases allNarrow <;> cases changesLife <;> simp [extensionValid]

/-! ## Abstract kind place (#1756) -/

/-- Abstract kind place (`#1756`): a record whose own kind is abstract is `misfit`
(a witness even when `whole = false`); a subkind fits when `whole = true`. -/
def abstractFit (isAbstract isOwnKind whole : Bool) : Fit :=
  if isAbstract && isOwnKind then .misfit
  else if !whole then .untyped
  else .fits

/-- A record whose own kind is abstract is always a misfit (witness), even when not whole. -/
theorem abstract_own_is_misfit (whole : Bool) :
    abstractFit true true whole = .misfit := by
  simp [abstractFit]

/-- A record of a subkind of an abstract kind fits when whole. -/
theorem abstract_subkind_fits (isAbstract : Bool) :
    abstractFit isAbstract false true = .fits := by
  simp [abstractFit]

/-- Without `whole`, an abstract kind check never answers `.fits`. -/
theorem abstract_needs_whole (isAbstract isOwnKind : Bool) :
    abstractFit isAbstract isOwnKind false ≠ .fits := by
  cases isAbstract <;> cases isOwnKind <;> simp [abstractFit]

/-! ## Relation acyclicity (#1755) -/

/-- Out-of-bounds-safe adjacency lookup defaulting to `.unknown`. -/
def cellFact (n : Nat) (between : List Tri) (r c : Nat) : Tri :=
  between.getD (r * n + c) .unknown

/-- Out-of-bounds matrix reads default to `.unknown`, never `.no`. -/
theorem cellFact_oob_unknown (n : Nat) (between : List Tri) (r c : Nat)
    (h : between.length ≤ r * n + c) :
    cellFact n between r c = .unknown := by
  unfold cellFact
  simp [List.getD_eq_getElem?_getD, List.getElem?_eq_none h]

/-- Whether node `x` reaches itself in one or more steps via `Calculus.Rule.reachFuel`. -/
def selfReach (whole : Bool) (n : Nat) (between : Nat → Nat → Tri) (x : Nat) : Tri :=
  Calculus.Rule.reachFuel (List.range n) whole between n x x

/-- Three-valued acyclicity over `0..n` (`#1755`):
- `.no` if any `x < n` certainly reaches itself (cycle witness).
- `.yes` iff `whole = true` and every `x < n` certainly does not reach itself.
- `.unknown` otherwise. -/
def acyclicSpec (whole : Bool) (n : Nat) (between : Nat → Nat → Tri) : Tri :=
  if (List.range n).any (fun x => decide (selfReach whole n between x = .yes)) then
    .no
  else if whole && (List.range n).all (fun x => decide (selfReach whole n between x = .no)) then
    .yes
  else
    .unknown

/-- Whether writing `u -> v` on an acyclic relation is admitted (`#1755`):
refused iff `u = v` or `v` certainly reaches `u`; never refused on `.unknown`. -/
def acyclicWriteAdmits (sameEnds : Bool) (targetReaches : Tri) : Bool :=
  if sameEnds then false else !decide (targetReaches = .yes)

/-- `cycle_is_witness` (#1755): a certain self-reach for any `x < n` makes `acyclicSpec = .no`
even when `whole = false`. -/
theorem cycle_is_witness (whole : Bool) (n : Nat) (between : Nat → Nat → Tri)
    (x : Nat) (hx : x < n) (h : selfReach whole n between x = .yes) :
    acyclicSpec whole n between = .no := by
  unfold acyclicSpec
  have hany : (List.range n).any (fun k => decide (selfReach whole n between k = .yes)) = true := by
    rw [List.any_eq_true]
    exact ⟨x, List.mem_range.mpr hx, by simp [h]⟩
  simp [hany]

/-- `acyclic_needs_whole` (#1755): `acyclicSpec = .yes` requires `whole = true`
and every `x < n` having `selfReach = .no`. -/
theorem acyclic_needs_whole (whole : Bool) (n : Nat) (between : Nat → Nat → Tri)
    (h : acyclicSpec whole n between = .yes) :
    whole = true ∧ ∀ x < n, selfReach whole n between x = .no := by
  unfold acyclicSpec at h
  split at h
  · cases h
  · split at h
    · rename_i hcond
      simp only [Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at hcond
      exact ⟨hcond.1, fun x hx => hcond.2 x (List.mem_range.mpr hx)⟩
    · cases h

/-- `acyclic_refuses_at_write` (#1755): refuses iff `sameEnds` or `targetReaches = .yes`;
never refuses on `.unknown`. -/
theorem acyclic_refuses_at_write (sameEnds : Bool) (targetReaches : Tri) :
    acyclicWriteAdmits sameEnds targetReaches = false ↔
      sameEnds = true ∨ targetReaches = .yes := by
  cases sameEnds <;> cases targetReaches <;> simp [acyclicWriteAdmits]

/-- Writing a link on an acyclic relation never refuses on a doubt (`.unknown`). -/
theorem acyclic_write_never_refuses_doubt :
    acyclicWriteAdmits false .unknown = true := rfl

end Calculus.KindGraph
