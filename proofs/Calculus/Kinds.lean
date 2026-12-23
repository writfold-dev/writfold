import Calculus.Vocabulary
/-!
# Law V over a chain and a typed value (#292, RFC 2026-12-01 section 3)

Two more sources for law V's `listed`. A kind may name a parent
(`is_a`): "is this record's kind one of those listed" becomes a search up
the chain, with fuel equal to the number of kinds, so a cycle ends the
search instead of looping. A field's value may be typed: whether a value
has the shape declared, with no coercion, and an unread value is never
told.
-/
namespace Calculus

variable {K : Type}

/-- What a kind says of its parent. `unread`: the declaration could not
be read, so the chain above it is not known. -/
inductive Up (K : Type) where
  | root
  | parent (k : K)
  | unread

/-- The kinds from `k` upward, within fuel, and whether the climb was
whole: it reached a root. Out of fuel, or at an unread declaration, it is
not whole. -/
def climb (up : K → Up K) : Nat → K → List K × Bool
  | 0, k => ([k], false)
  | n + 1, k =>
    match up k with
    | .root => ([k], true)
    | .unread => ([k], false)
    | .parent p => let r := climb up n p; (k :: r.1, r.2)

/-- Is `k`, or an ancestor of it, listed: a search up the chain. -/
def isA (up : K → Up K) (fuel : Nat) (listed : K → Bool) (k : K) : Tri :=
  search (climb up fuel k).2 ((climb up fuel k).1.any listed)

/-- `a` is `k` or above it by the declared parents. -/
inductive Reaches (up : K → Up K) : K → K → Prop where
  | refl (k : K) : Reaches up k k
  | step {k p a : K} : up k = .parent p → Reaches up p a → Reaches up k a

/-- A kind with no parent ends the climb, whole. -/
theorem climb_root (up : K → Up K) (n : Nat) (k : K) (h : up k = .root) :
    climb up (n + 1) k = ([k], true) := by simp [climb, h]

/-- An unread declaration ends the climb, not whole. -/
theorem climb_unread (up : K → Up K) (n : Nat) (k : K) (h : up k = .unread) :
    climb up (n + 1) k = ([k], false) := by simp [climb, h]

/-- A kind with a parent is the head of the climb from its parent. -/
theorem climb_parent (up : K → Up K) (n : Nat) (k p : K) (h : up k = .parent p) :
    climb up (n + 1) k = (k :: (climb up n p).1, (climb up n p).2) := by simp [climb, h]

/-- The climb from a kind begins at it. -/
theorem climb_head (up : K → Up K) (n : Nat) (k : K) : k ∈ (climb up n k).1 := by
  cases n with
  | zero => simp [climb]
  | succ n =>
    cases hu : up k with
    | root => rw [climb_root up n k hu]; simp
    | unread => rw [climb_unread up n k hu]; simp
    | parent p => rw [climb_parent up n k p hu]; simp

/-- Every kind a climb passes is reached by the declared parents. -/
theorem climb_reaches (up : K → Up K) (n : Nat) :
    ∀ (k a : K), a ∈ (climb up n k).1 → Reaches up k a := by
  induction n with
  | zero => intro k a h; simp [climb] at h; subst h; exact .refl _
  | succ n ih =>
    intro k a h
    cases hu : up k with
    | root => rw [climb_root up n k hu] at h; simp at h; subst h; exact .refl _
    | unread => rw [climb_unread up n k hu] at h; simp at h; subst h; exact .refl _
    | parent p =>
      rw [climb_parent up n k p hu] at h
      rcases List.mem_cons.mp h with rfl | h
      · exact .refl _
      · exact .step hu (ih p a h)

/-- A climb that was whole passed a kind with no parent. -/
theorem climb_whole_root (up : K → Up K) (n : Nat) :
    ∀ k, (climb up n k).2 = true → ∃ a ∈ (climb up n k).1, up a = .root := by
  induction n with
  | zero => intro k h; simp [climb] at h
  | succ n ih =>
    intro k h
    cases hu : up k with
    | root => rw [climb_root up n k hu]; exact ⟨k, by simp, hu⟩
    | unread => rw [climb_unread up n k hu] at h; simp at h
    | parent p =>
      rw [climb_parent up n k p hu] at h ⊢
      obtain ⟨a, ha, hr⟩ := ih p h
      exact ⟨a, List.mem_cons_of_mem _ ha, hr⟩

/-- A whole climb passes every kind the declared parents reach. -/
theorem climb_complete (up : K → Up K) (n : Nat) {k a : K} (hr : Reaches up k a) :
    (climb up n k).2 = true → a ∈ (climb up n k).1 := by
  induction hr generalizing n with
  | refl k => intro _; exact climb_head up n k
  | step hu _ ih =>
    intro hw
    cases n with
    | zero => simp [climb] at hw
    | succ n =>
      rw [climb_parent up n _ _ hu] at hw ⊢
      exact List.mem_cons_of_mem _ (ih n hw)

/-- With no `is_a` above it, dev.42 is unchanged: a search of the kind
alone. -/
theorem isA_flat (up : K → Up K) (n : Nat) (listed : K → Bool) (k : K) (h : up k = .root) :
    isA up (n + 1) listed k = search true (listed k) := by
  simp [isA, climb_root up n k h, search]

/-- A listed ancestor is a witness: `yes` names a kind the chain reaches
that is listed. -/
theorem isA_witness (up : K → Up K) (n : Nat) (listed : K → Bool) (k : K)
    (h : isA up n listed k = .yes) : ∃ a, Reaches up k a ∧ listed a = true := by
  unfold isA at h
  rw [search_yes_iff, List.any_eq_true] at h
  obtain ⟨a, ha, hl⟩ := h
  exact ⟨a, climb_reaches up n k a ha, hl⟩

/-- "No" needs the whole chain: out of fuel or at an unread declaration
the answer is never no. -/
theorem isA_no_needs_whole (up : K → Up K) (n : Nat) (listed : K → Bool) (k : K)
    (h : isA up n listed k = .no) : (climb up n k).2 = true :=
  absence_needs_whole _ _ h

/-- A chain read whole that reaches a listed kind gives yes. -/
theorem isA_complete (up : K → Up K) (n : Nat) (listed : K → Bool) (k a : K)
    (hw : (climb up n k).2 = true) (hr : Reaches up k a) (hl : listed a = true) :
    isA up n listed k = .yes := by
  unfold isA
  rw [search_yes_iff, List.any_eq_true]
  exact ⟨a, climb_complete up n hr hw, hl⟩

/-- A chain that never reaches a root (a cycle) is never told no, whatever
the fuel. -/
theorem cycle_never_no (up : K → Up K) (n : Nat) (listed : K → Bool) (k : K)
    (hc : ∀ a, Reaches up k a → up a ≠ .root) : isA up n listed k ≠ .no := by
  intro h
  obtain ⟨a, ha, hr⟩ := climb_whole_root up n k (isA_no_needs_whole up n listed k h)
  exact hc a (climb_reaches up n k a ha) hr

/-- An unread declaration at the kind is never told no. -/
theorem unread_never_no (up : K → Up K) (listed : K → Bool) (k : K) (h : up k = .unread) :
    ∀ n, isA up n listed k ≠ .no := by
  intro n hn
  have := isA_no_needs_whole up n listed k hn
  cases n with
  | zero => simp [climb] at this
  | succ n => rw [climb_unread up n k h] at this; simp at this


/-! ## A typed value -/

/-- What a record's value is, as read: no coercion between them. `unread`:
it could not be read. -/
inductive Seen where
  | text
  | int (i : Int)
  | bool
  | null
  | other
  | unread
  deriving DecidableEq, Repr

/-- The shape a field declares. `int` has bounds, each of which may be
open. -/
inductive Shape where
  | text
  | int (lo hi : Option Int)
  | bool
  | oneOf
  deriving DecidableEq, Repr

/-- An integer is within bounds, a missing bound being open. -/
def inRange (lo hi : Option Int) (i : Int) : Bool :=
  (match lo with | none => true | some l => decide (l ≤ i)) &&
  (match hi with | none => true | some h => decide (i ≤ h))

/-- Does the value have the shape. `among`: for `oneOf`, is the text one
of the listed words. An unread value is never told; nothing converts. -/
def typed : Shape → Seen → Bool → Tri
  | _, .unread, _ => .unknown
  | .text, .text, _ => .yes
  | .int lo hi, .int i, _ => if inRange lo hi i then .yes else .no
  | .bool, .bool, _ => .yes
  | .oneOf, .text, a => if a then .yes else .no
  | _, _, _ => .no

/-- A text or a bool is no integer, and an integer is no text. -/
theorem typed_no_coercion (lo hi : Option Int) (a : Bool) (i : Int) :
    typed (.int lo hi) .text a = .no ∧ typed (.int lo hi) .bool a = .no ∧
      typed .text (.int i) a = .no ∧ typed .bool (.int i) a = .no ∧
      typed .oneOf (.int i) a = .no := by
  simp [typed]

/-- An integer is within its bounds exactly when each bound that is there
holds. -/
theorem typed_range (lo hi : Option Int) (i : Int) (a : Bool) :
    typed (.int lo hi) (.int i) a = .yes ↔
      (∀ l, lo = some l → l ≤ i) ∧ (∀ h, hi = some h → i ≤ h) := by
  cases lo <;> cases hi <;> simp [typed, inRange]

/-- Both bounds given: the closed interval. -/
theorem typed_range_closed (lo hi i : Int) (a : Bool) :
    typed (.int (some lo) (some hi)) (.int i) a = .yes ↔ lo ≤ i ∧ i ≤ hi := by
  simp [typed_range]

/-- A text is one of the listed words exactly when the caller found it so. -/
theorem typed_enum (a : Bool) : typed .oneOf .text a = .yes ↔ a = true := by
  cases a <;> simp [typed]

/-- A value that could not be read has no type told. -/
theorem unread_value_untyped (s : Shape) (a : Bool) : typed s .unread a = .unknown := by
  cases s <;> rfl

/-- An unread value is untyped in its (declared) place, never a misfit:
the place is `placed .yes (typed …)`, so every law V theorem applies. -/
theorem unread_value_never_misfit (s : Shape) (a : Bool) :
    placed .yes (typed s .unread a) = .untyped := by
  rw [unread_value_untyped]; rfl

/-- A misfit value is one that was read. -/
theorem typed_misfit_needs_read (s : Shape) (v : Seen) (a : Bool)
    (h : placed .yes (typed s v a) = .misfit) : v ≠ .unread := by
  rintro rfl; rw [unread_value_never_misfit] at h; cases h

/-! ## A value that may be null, a list's items, and a relation's pairs (#938) -/

/-- A field may say `null` is allowed: `null` fits exactly then, and every
other value is `typed`. -/
def valued (nullable : Bool) (s : Shape) (v : Seen) (a : Bool) : Tri :=
  match v with
  | .null => if nullable then .yes else .no
  | v => typed s v a

/-- At least one of them holds: a witness wins, and `no` needs every one
refused. Over none this is `no`. -/
def Tri.any (ts : List Tri) : Tri :=
  if .yes ∈ ts then .yes else if ts.all (· == .no) then .no else .unknown

/-- A list's items, each already judged. `list`: is the value a list. A
list is every item of it (`Tri.all`): one bad item decides, then one unread
item, and an empty list fits. -/
def each (list : Bool) (items : List Tri) : Tri :=
  if list then Tri.all items else .no

/-- A link's two ends against a relation's pairs: of each pair, whether the
`from` kind and the `to` kind are under its two kinds. Some pair must take
both. -/
def paired (pairs : List (Tri × Tri)) : Tri :=
  Tri.any (pairs.map fun p => p.1.and p.2)

/-- Some one holds exactly when a witness is there. -/
theorem any_eq_yes (ts : List Tri) : Tri.any ts = .yes ↔ .yes ∈ ts := by
  unfold Tri.any
  split
  · rename_i h; exact ⟨fun _ => h, fun _ => rfl⟩
  · rename_i h
    refine ⟨fun hy => ?_, fun g => absurd g h⟩
    split at hy <;> cases hy

/-- Refused only when every one is refused. -/
theorem any_eq_no (ts : List Tri) : Tri.any ts = .no ↔ ∀ t ∈ ts, t = .no := by
  have hall : ts.all (· == .no) = true ↔ ∀ t ∈ ts, t = .no := by simp [List.all_eq_true]
  unfold Tri.any
  split
  · rename_i h; exact ⟨fun hy => Tri.noConfusion hy, fun g => Tri.noConfusion (g _ h)⟩
  · split
    · rename_i h; exact ⟨fun _ => hall.1 h, fun _ => rfl⟩
    · rename_i h; exact ⟨fun hy => Tri.noConfusion hy, fun g => absurd (hall.2 g) h⟩

/-- `null` fits exactly where the field allows it. -/
theorem valued_null (n : Bool) (s : Shape) (a : Bool) :
    valued n s .null a = .yes ↔ n = true := by
  cases n <;> simp [valued]

/-- On every other value the field is judged as before. -/
theorem valued_conservative (n : Bool) (s : Shape) (v : Seen) (a : Bool) (h : v ≠ .null) :
    valued n s v a = typed s v a := by
  cases v <;> first | rfl | exact absurd rfl h

/-- A field that does not say `null` is allowed is judged as before, `null`
included. -/
theorem valued_false (s : Shape) (v : Seen) (a : Bool) : valued false s v a = typed s v a := by
  cases v <;> cases s <;> rfl

/-- A list fits exactly when it is a list and every item fits. -/
theorem each_yes_iff (l : Bool) (fs : List Tri) :
    each l fs = .yes ↔ l = true ∧ ∀ f ∈ fs, f = .yes := by
  cases l <;> simp [each, Tri.all_eq_yes]

/-- One bad item decides, whatever was not read. -/
theorem each_witness (l : Bool) (fs : List Tri) (hl : l = true) (h : Tri.no ∈ fs) :
    each l fs = .no := by
  simp [each, hl, (Tri.all_eq_no fs).2 h]

/-- A list with an item that was not read never fits. -/
theorem each_unread_never_fits (l : Bool) (fs : List Tri) (h : Tri.unknown ∈ fs) :
    each l fs ≠ .yes := by
  cases l
  · simp [each]
  · intro hy
    simp only [each, if_true] at hy
    exact Tri.noConfusion ((Tri.all_eq_yes fs).1 hy _ h)

/-- A value that is no list does not fit a list. -/
theorem each_scalar (fs : List Tri) : each false fs = .no := by
  simp [each]

/-- A link fits exactly when one pair takes both its ends. -/
theorem paired_yes_iff (ps : List (Tri × Tri)) :
    paired ps = .yes ↔ ∃ p ∈ ps, p = (.yes, .yes) := by
  simp only [paired, any_eq_yes, List.mem_map, Tri.and_eq_yes]
  constructor
  · rintro ⟨p, hp, h1, h2⟩; exact ⟨p, hp, Prod.ext h1 h2⟩
  · rintro ⟨p, hp, rfl⟩; exact ⟨_, hp, rfl, rfl⟩

/-- A link is a misfit exactly when every pair has a side that refuses it. -/
theorem paired_no_iff (ps : List (Tri × Tri)) :
    paired ps = .no ↔ ∀ p ∈ ps, p.1 = .no ∨ p.2 = .no := by
  simp only [paired, any_eq_no, List.mem_map]
  constructor
  · intro h p hp; exact Tri.and_eq_no.1 (h _ ⟨p, hp, rfl⟩)
  · rintro h t ⟨p, hp, rfl⟩; exact Tri.and_eq_no.2 (h p hp)

/-- A relation written as `from` and `to` and the same relation written as
every pair of the two lists give one answer for every link. -/
theorem paired_product (fs ts : List Tri) :
    paired (fs.flatMap fun f => ts.map fun t => (f, t)) = (Tri.any fs).and (Tri.any ts) := by
  have hmem : ∀ p : Tri × Tri,
      p ∈ (fs.flatMap fun f => ts.map fun t => (f, t)) ↔ p.1 ∈ fs ∧ p.2 ∈ ts := by
    intro ⟨a, b⟩
    simp [List.mem_flatMap]
  have hyes : paired (fs.flatMap fun f => ts.map fun t => (f, t)) = .yes ↔
      (Tri.any fs).and (Tri.any ts) = .yes := by
    unfold paired
    rw [Tri.and_eq_yes, any_eq_yes, any_eq_yes, any_eq_yes, List.mem_map]
    constructor
    · rintro ⟨p, hp, he⟩
      obtain ⟨h1, h2⟩ := Tri.and_eq_yes.1 he
      exact ⟨h1 ▸ ((hmem p).1 hp).1, h2 ▸ ((hmem p).1 hp).2⟩
    · intro h; exact ⟨(.yes, .yes), (hmem _).2 h, rfl⟩
  have hno : paired (fs.flatMap fun f => ts.map fun t => (f, t)) = .no ↔
      (Tri.any fs).and (Tri.any ts) = .no := by
    have refused : paired (fs.flatMap fun f => ts.map fun t => (f, t)) = .no ↔
        ∀ p ∈ (fs.flatMap fun f => ts.map fun t => (f, t)), p.1 = .no ∨ p.2 = .no := by
      unfold paired
      rw [any_eq_no]
      constructor
      · intro h p hp; exact Tri.and_eq_no.1 (h _ (List.mem_map.mpr ⟨p, hp, rfl⟩))
      · intro h t ht
        obtain ⟨p, hp, rfl⟩ := List.mem_map.mp ht
        exact Tri.and_eq_no.2 (h p hp)
    rw [refused, Tri.and_eq_no, any_eq_no, any_eq_no]
    constructor
    · intro h
      by_cases hf : ∀ f ∈ fs, f = .no
      · exact .inl hf
      · refine .inr fun t ht => ?_
        by_cases hn : t = .no
        · exact hn
        · exact absurd (fun f hfm => (h (f, t) ((hmem _).2 ⟨hfm, ht⟩)).resolve_right hn) hf
    · rintro (h | h) p hp
      · exact .inl (h _ ((hmem p).1 hp).1)
      · exact .inr (h _ ((hmem p).1 hp).2)
  revert hyes hno
  generalize paired (fs.flatMap fun f => ts.map fun t => (f, t)) = x
  generalize (Tri.any fs).and (Tri.any ts) = y
  cases x <;> cases y <;> simp

/-- An end that could not be told never makes a fit on its own: with every
pair waiting on a side not told, the answer is not `yes`. -/
theorem paired_unknown_never_fits (ps : List (Tri × Tri))
    (h : ∀ p ∈ ps, p.1 = .unknown ∨ p.2 = .unknown) : paired ps ≠ .yes := by
  intro hy
  unfold paired at hy
  obtain ⟨p, hp, he⟩ := List.mem_map.mp ((any_eq_yes _).1 hy)
  obtain ⟨h1, h2⟩ := Tri.and_eq_yes.1 he
  rcases h p hp with e | e
  · rw [e] at h1; cases h1
  · rw [e] at h2; cases h2

/-- A pair with no side refusing is never told a misfit. -/
theorem paired_never_misfit_unread (ps : List (Tri × Tri)) (p : Tri × Tri) (hp : p ∈ ps)
    (h1 : p.1 ≠ .no) (h2 : p.2 ≠ .no) : paired ps ≠ .no := by
  intro hn
  unfold paired at hn
  have := (any_eq_no _).1 hn _ (List.mem_map.mpr ⟨p, hp, rfl⟩)
  rcases Tri.and_eq_no.1 this with e | e
  · exact h1 e
  · exact h2 e

end Calculus
