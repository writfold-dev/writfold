/-!
# Which KB a command, a hook or a session is about (#1694, #1676)

Pure calculus over the ordered candidate list (`--kb`, `$WRITFOLD_KB`,
`.writfold/kb.toml`, nearest KB above `cwd`, and `~/kb` when a person or
harness asks):

1. `first_kb_chosen`: the first candidate in the order that is a KB (before
   any refusal) is chosen.
2. `named_non_kb_refuses`: a named candidate that is not a KB refuses at its
   own index and never falls through to a later candidate.
3. `only_last_created`: only the last candidate may be created, only when
   `mayCreate = true`, only when it is unnamed and absent, and only when no
   earlier candidate was a KB or refused.
4. `unreadable_refuses`: an unreadable candidate refuses at its own index
   and never falls through.
-/
namespace Calculus.Which

/-- What a candidate in the order was found to be. -/
inductive State where
  | absent | kb | notKb | unreadable
  deriving DecidableEq

/-- One candidate in the order. -/
structure Candidate where
  named : Bool
  state : State
  deriving DecidableEq

/-- The decision over the ordered candidates. -/
inductive Choice where
  | use (i : Nat)
  | refuse (i : Nat)
  | create (i : Nat)
  | none
  deriving DecidableEq

/-- Whether candidate `c` stops the scan with a refusal. -/
def stopsRefuse (c : Candidate) : Bool :=
  match c.state with
  | .unreadable => true
  | .notKb => c.named
  | _ => false

/-- Whether candidate `c` stops the scan (KB or refusal). -/
def stops (c : Candidate) : Bool :=
  c.state == .kb || stopsRefuse c

/-- Scan candidates starting at index `i`. -/
def scan (i : Nat) : List Candidate → Option Choice
  | [] => Option.none
  | c :: rest =>
    match c.state with
    | .kb => some (.use i)
    | .unreadable => some (.refuse i)
    | .notKb => if c.named then some (.refuse i) else scan (i + 1) rest
    | .absent => scan (i + 1) rest

/-- Choose the KB from the ordered candidates. -/
def choose (cs : List Candidate) (mayCreate : Bool) : Choice :=
  match scan 0 cs with
  | some ch => ch
  | Option.none =>
    if mayCreate then
      match cs.getLast? with
      | some c =>
        if !c.named then
          match c.state with
          | .absent => .create (cs.length - 1)
          | .notKb => .refuse (cs.length - 1)
          | _ => .none
        else .none
      | Option.none => .none
    else .none

/-- `scan` reaches the end with `none` exactly when no candidate stops the scan. -/
theorem scan_some_iff (i : Nat) (cs : List Candidate) :
    (∀ k (hk : k < cs.length), stops cs[k] = false) ↔ scan i cs = Option.none := by
  induction cs generalizing i with
  | nil => simp [scan]
  | cons c rest ih =>
    constructor
    · intro h
      have h0 : stops c = false := h 0 (by simp)
      have hrest : ∀ k (hk : k < rest.length), stops rest[k] = false := fun k hk =>
        h (k + 1) (by simpa using Nat.succ_lt_succ hk)
      have hr := (ih (i + 1)).mp hrest
      rcases c with ⟨nm, st⟩
      cases st <;> cases nm <;> simp [stops, stopsRefuse, scan] at h0 ⊢ <;> exact hr
    · intro h k hk
      rcases c with ⟨nm, st⟩
      cases st <;> cases nm <;> simp [scan] at h
      all_goals
        cases k with
        | zero => simp [stops, stopsRefuse]
        | succ k' => exact (ih (i + 1)).mpr h k' (by simpa using Nat.lt_of_succ_lt_succ hk)

/-- `scan` returns `some (.use j)` exactly for the first KB before any stopping candidate. -/
theorem scan_use_iff (base : Nat) (cs : List Candidate) (j : Nat) :
    scan base cs = some (.use j) ↔
      ∃ k, ∃ hk : k < cs.length, j = base + k ∧ cs[k].state = .kb ∧
        ∀ m (hm : m < k), stops cs[m] = false := by
  induction cs generalizing base with
  | nil => simp [scan]
  | cons c rest ih =>
    rcases c with ⟨nm, st⟩
    cases st with
    | kb =>
      simp only [scan, Option.some.injEq, Choice.use.injEq]
      constructor
      · intro h; refine ⟨0, by simp, by omega, rfl, fun m hm => by omega⟩
      · rintro ⟨k, hk, hj, _, hprev⟩
        cases k with
        | zero => omega
        | succ k' =>
          have := hprev 0 (by omega)
          simp [stops] at this
    | unreadable =>
      simp only [scan, Option.some.injEq, reduceCtorEq, false_iff]
      rintro ⟨k, hk, _, hkb, hprev⟩
      cases k with
      | zero => simp at hkb
      | succ k' =>
        have := hprev 0 (by omega)
        simp [stops, stopsRefuse] at this
    | absent =>
      simp only [scan]
      rw [ih (base + 1)]
      constructor
      · rintro ⟨k, hk, hj, hkb, hprev⟩
        refine ⟨k + 1, by simpa using Nat.succ_lt_succ hk, by omega, hkb, ?_⟩
        intro m hm
        cases m with
        | zero => simp [stops, stopsRefuse]
        | succ m' => exact hprev m' (by omega)
      · rintro ⟨k, hk, hj, hkb, hprev⟩
        cases k with
        | zero => simp at hkb
        | succ k' =>
          refine ⟨k', by simpa using Nat.lt_of_succ_lt_succ hk, by omega, hkb, ?_⟩
          intro m hm
          exact hprev (m + 1) (by omega)
    | notKb =>
      cases nm with
      | true =>
        simp only [scan, ↓reduceIte, Option.some.injEq, reduceCtorEq, false_iff]
        rintro ⟨k, hk, _, hkb, hprev⟩
        cases k with
        | zero => simp at hkb
        | succ k' =>
          have := hprev 0 (by omega)
          simp [stops, stopsRefuse] at this
      | false =>
        simp only [scan, Bool.false_eq_true, ↓reduceIte]
        rw [ih (base + 1)]
        constructor
        · rintro ⟨k, hk, hj, hkb, hprev⟩
          refine ⟨k + 1, by simpa using Nat.succ_lt_succ hk, by omega, hkb, ?_⟩
          intro m hm
          cases m with
          | zero => simp [stops, stopsRefuse]
          | succ m' => exact hprev m' (by omega)
        · rintro ⟨k, hk, hj, hkb, hprev⟩
          cases k with
          | zero => simp at hkb
          | succ k' =>
            refine ⟨k', by simpa using Nat.lt_of_succ_lt_succ hk, by omega, hkb, ?_⟩
            intro m hm
            exact hprev (m + 1) (by omega)

/-- `scan` returns `some (.refuse j)` exactly for the first refusing candidate before any stopping candidate. -/
theorem scan_refuse_iff (base : Nat) (cs : List Candidate) (j : Nat) :
    scan base cs = some (.refuse j) ↔
      ∃ k, ∃ hk : k < cs.length, j = base + k ∧ stopsRefuse cs[k] = true ∧
        ∀ m (hm : m < k), stops cs[m] = false := by
  induction cs generalizing base with
  | nil => simp [scan]
  | cons c rest ih =>
    rcases c with ⟨nm, st⟩
    cases st with
    | kb =>
      simp only [scan, Option.some.injEq, reduceCtorEq, false_iff]
      rintro ⟨k, hk, _, hr, hprev⟩
      cases k with
      | zero => simp [stopsRefuse] at hr
      | succ k' =>
        have := hprev 0 (by omega)
        simp [stops] at this
    | unreadable =>
      simp only [scan, Option.some.injEq, Choice.refuse.injEq]
      constructor
      · intro h; refine ⟨0, by simp, by omega, rfl, fun m hm => by omega⟩
      · rintro ⟨k, hk, hj, _, hprev⟩
        cases k with
        | zero => omega
        | succ k' =>
          have := hprev 0 (by omega)
          simp [stops, stopsRefuse] at this
    | absent =>
      simp only [scan]
      rw [ih (base + 1)]
      constructor
      · rintro ⟨k, hk, hj, hr, hprev⟩
        refine ⟨k + 1, by simpa using Nat.succ_lt_succ hk, by omega, hr, ?_⟩
        intro m hm
        cases m with
        | zero => simp [stops, stopsRefuse]
        | succ m' => exact hprev m' (by omega)
      · rintro ⟨k, hk, hj, hr, hprev⟩
        cases k with
        | zero => simp [stopsRefuse] at hr
        | succ k' =>
          refine ⟨k', by simpa using Nat.lt_of_succ_lt_succ hk, by omega, hr, ?_⟩
          intro m hm
          exact hprev (m + 1) (by omega)
    | notKb =>
      cases nm with
      | true =>
        simp only [scan, ↓reduceIte, Option.some.injEq, Choice.refuse.injEq]
        constructor
        · intro h; refine ⟨0, by simp, by omega, rfl, fun m hm => by omega⟩
        · rintro ⟨k, hk, hj, _, hprev⟩
          cases k with
          | zero => omega
          | succ k' =>
            have := hprev 0 (by omega)
            simp [stops, stopsRefuse] at this
      | false =>
        simp only [scan, Bool.false_eq_true, ↓reduceIte]
        rw [ih (base + 1)]
        constructor
        · rintro ⟨k, hk, hj, hr, hprev⟩
          refine ⟨k + 1, by simpa using Nat.succ_lt_succ hk, by omega, hr, ?_⟩
          intro m hm
          cases m with
          | zero => simp [stops, stopsRefuse]
          | succ m' => exact hprev m' (by omega)
        · rintro ⟨k, hk, hj, hr, hprev⟩
          cases k with
          | zero => simp [stopsRefuse] at hr
          | succ k' =>
            refine ⟨k', by simpa using Nat.lt_of_succ_lt_succ hk, by omega, hr, ?_⟩
            intro m hm
            exact hprev (m + 1) (by omega)

private theorem scan_never_create (base : Nat) (cs : List Candidate) (j : Nat) :
    scan base cs ≠ some (.create j) := by
  induction cs generalizing base with
  | nil => simp [scan]
  | cons c rest ih =>
    rcases c with ⟨nm, st⟩
    cases st <;> cases nm <;> simp [scan]
    all_goals exact ih (base + 1)

/-- Law 1: the first candidate in the order that is a KB (before any refusal)
is chosen, and the answer says its index. -/
theorem first_kb_chosen (cs : List Candidate) (mayCreate : Bool) (i : Nat) :
    choose cs mayCreate = .use i ↔
      ∃ hi : i < cs.length, cs[i].state = .kb ∧ ∀ m (hm : m < i), stops cs[m] = false := by
  unfold choose
  cases hs : scan 0 cs with
  | none =>
    have hnone := (scan_some_iff 0 cs).mpr hs
    constructor
    · intro h
      cases mayCreate <;> simp at h
      cases hlast : cs.getLast? with
      | none => simp [hlast] at h
      | some c =>
        simp only [hlast] at h
        cases hnm : c.named <;> simp [hnm] at h
        cases hst : c.state <;> simp [hst] at h
    · rintro ⟨hi, hkb, _⟩
      have := hnone i hi
      simp [stops, hkb] at this
  | some ch =>
    cases ch with
    | use j =>
      simp only [Choice.use.injEq]
      have h := (scan_use_iff 0 cs j).mp hs
      constructor
      · intro hji; subst hji
        obtain ⟨k, hk, hkj, hkb, hp⟩ := h
        have : k = j := by omega
        subst this; exact ⟨hk, hkb, hp⟩
      · rintro ⟨hi, hkb, hp⟩
        have hs' := (scan_use_iff 0 cs i).mpr ⟨i, hi, by omega, hkb, hp⟩
        rw [hs] at hs'
        simpa using hs'
    | refuse j =>
      simp only [reduceCtorEq, false_iff]
      rintro ⟨hi, hkb, hp⟩
      have hs' := (scan_use_iff 0 cs i).mpr ⟨i, hi, by omega, hkb, hp⟩
      rw [hs] at hs'; simp at hs'
    | create j => exact absurd hs (scan_never_create 0 cs j)
    | none =>
      simp only [reduceCtorEq, false_iff]
      rintro ⟨hi, hkb, hp⟩
      have hs' := (scan_use_iff 0 cs i).mpr ⟨i, hi, by omega, hkb, hp⟩
      rw [hs] at hs'; simp at hs'

/-- Law 2: a named candidate that is not a KB refuses at its index (when no
earlier candidate stopped the scan) and never falls through to a later
candidate. -/
theorem named_non_kb_refuses (cs : List Candidate) (mayCreate : Bool) (i : Nat)
    (hi : i < cs.length) (hnamed : cs[i].named = true) (hnot : cs[i].state = .notKb)
    (hprev : ∀ m (hm : m < i), stops cs[m] = false) :
    choose cs mayCreate = .refuse i := by
  have hsr : scan 0 cs = some (.refuse i) :=
    (scan_refuse_iff 0 cs i).mpr ⟨i, hi, by omega, by simp [stopsRefuse, hnot, hnamed], hprev⟩
  simp [choose, hsr]

/-- Law 3: only the last candidate may be created, and only when `mayCreate`
is true, no earlier candidate was a KB or refused, and the last candidate is
unnamed and absent. -/
theorem only_last_created (cs : List Candidate) (mayCreate : Bool) (i : Nat) :
    choose cs mayCreate = .create i ↔
      mayCreate = true ∧ ∃ hne : cs ≠ [], i = cs.length - 1 ∧
        (∀ k (hk : k < cs.length), stops cs[k] = false) ∧
        (cs.getLast hne).named = false ∧ (cs.getLast hne).state = .absent := by
  unfold choose
  cases hs : scan 0 cs with
  | some ch =>
    cases ch with
    | create j => exact absurd hs (scan_never_create 0 cs j)
    | use j =>
      simp only [reduceCtorEq, false_iff]
      rintro ⟨_, _, _, hall, _, _⟩
      rw [(scan_some_iff 0 cs).mp hall] at hs; simp at hs
    | refuse j =>
      simp only [reduceCtorEq, false_iff]
      rintro ⟨_, _, _, hall, _, _⟩
      rw [(scan_some_iff 0 cs).mp hall] at hs; simp at hs
    | none =>
      simp only [reduceCtorEq, false_iff]
      rintro ⟨_, _, _, hall, _, _⟩
      rw [(scan_some_iff 0 cs).mp hall] at hs; simp at hs
  | none =>
    have hall := (scan_some_iff 0 cs).mpr hs
    cases mayCreate with
    | false => simp
    | true =>
      cases cs with
      | nil => simp
      | cons c rest =>
        have hne : c :: rest ≠ [] := List.cons_ne_nil c rest
        have hgl : (c :: rest).getLast? = some ((c :: rest).getLast hne) :=
          List.getLast?_eq_some_getLast hne
        simp only [↓reduceIte, hgl, true_and]
        cases hnm : ((c :: rest).getLast hne).named with
        | true =>
          simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte, reduceCtorEq, false_iff]
          rintro ⟨_, _, _, hfalse, _⟩
          rw [hnm] at hfalse; cases hfalse
        | false =>
          cases hst : ((c :: rest).getLast hne).state with
          | absent =>
            simp [Bool.not_false, ↓reduceIte, Choice.create.injEq, ne_eq, reduceCtorEq,
              not_false_eq_true, exists_true_left, hall, hnm, hst, eq_comm]
          | kb | notKb | unreadable =>
            simp only [Bool.not_false, ↓reduceIte, reduceCtorEq, false_iff]
            rintro ⟨_, _, _, _, hbad⟩
            rw [hst] at hbad; cases hbad

/-- Law 4: an unreadable candidate refuses at its index (when no earlier
candidate stopped the scan) and never falls through. -/
theorem unreadable_refuses (cs : List Candidate) (mayCreate : Bool) (i : Nat)
    (hi : i < cs.length) (hunr : cs[i].state = .unreadable)
    (hprev : ∀ m (hm : m < i), stops cs[m] = false) :
    choose cs mayCreate = .refuse i := by
  have hsr : scan 0 cs = some (.refuse i) :=
    (scan_refuse_iff 0 cs i).mpr ⟨i, hi, by omega, by simp [stopsRefuse, hunr], hprev⟩
  simp [choose, hsr]

/-- A named candidate is never created. -/
theorem named_never_created (cs : List Candidate) (mayCreate : Bool) (i : Nat)
    (h : choose cs mayCreate = .create i) :
    ∃ hi : i < cs.length, cs[i].named = false := by
  obtain ⟨_, hne, rfl, _, hnm, _⟩ := (only_last_created cs mayCreate i).mp h
  have hlen : cs.length - 1 < cs.length := Nat.sub_lt (List.length_pos_iff.mpr hne) (by omega)
  refine ⟨hlen, ?_⟩
  rw [← List.getLast_eq_getElem hne]
  exact hnm

end Calculus.Which
