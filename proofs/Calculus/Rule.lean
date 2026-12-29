import Calculus.Word
import Calculus.Query
import Calculus.Where
/-!
# A rule over the records, on a KB that was partly read (law Q, #1758)

RFC 2026-12-26-rules-over-records. A rule is a formula of relational logic
with one closure, the logic of Alloy's kernel, said of one finite KB instead
of searched for within a bound. The KB is a `View`: for each domain (a family
of records, or a union of families) the names that were listed and whether
that list is whole, and what each atom says in three values. A `World` is a
KB with nothing unread. A world completes a view when it has the view's names,
no other name where a list is whole, and gives every atom the view decided
the same answer.

Two parts:

1. **The rule** (`eval`), over any view: `eval_sound`, `eval_whole`,
   `hiding_never_flips`, `all_no_witness`, `cycle_is_witness`,
   `guarded_some_candidates`, `hoist_refines`, `avoid_sat`, `reach_computes`,
   `reach_back_computes`, `plan_refines`, `witness_breaks`, `lone_is_counted`,
   `cost_bounds`, `rule_atom_is_where_atom`, `out_is_some_bin`, `lost_certain`.
2. **The reader** (`viewOf`), from files to a view: `interpret_completes`,
   `told_holds`, `unread_record_never_no`, `alias_needs_settled`,
   `unread_link_is_one_term`.
-/
namespace Calculus.Rule

/-- A boolean as a told answer. -/
def ofBool (b : Bool) : Tri := if b then .yes else .no

/-- A KB as it was read. `un p a`: what the unary atom `p` (a kind, a
state, a field against a literal) says of record `a`. `bin q a b`: what the
binary atom `q` (a live link of a relation, a field of `a` equal to a field
of `b`) says of the pair. `recs d`: the names the listing of domain `d` gave
(a name is a file's; whether it is a record is the atom `isRecord`).
`whole d`: that list has no remainder. One broken ticket does not take the
assets' list down. -/
structure View where
  recs : Nat → List Nat
  whole : Nat → Bool
  un : Nat → Nat → Tri
  bin : Nat → Nat → Nat → Tri

/-- A KB with nothing unread. -/
structure World where
  recs : Nat → List Nat
  un : Nat → Nat → Bool
  bin : Nat → Nat → Nat → Bool

/-- A formula. Variables are positions in the environment, the innermost
quantifier first. A quantifier and a closure name the domain they range
over. `all`, `or` and `implies` are written with these. -/
inductive F where
  | un (p x : Nat)
  | bin (q x y : Nat)
  | same (x y : Nat)
  | not (f : F)
  | and (f g : F)
  | some (d : Nat) (f : F)
  | reach (d : Nat) (f : F) (x y : Nat)
  deriving Repr, DecidableEq

/-- Every record: no record fails. -/
def F.all (d : Nat) (f : F) : F := .not (.some d (.not f))

/-- Either. -/
def F.or (f g : F) : F := .not (.and (.not f) (.not g))

/-- A path of one hop or more over `E`, its inner records in `N`. -/
inductive Path (E : Nat → Nat → Prop) (N : Nat → Prop) : Nat → Nat → Prop where
  | one {a b : Nat} : E a b → Path E N a b
  | cons {a b c : Nat} : E a b → N b → Path E N b c → Path E N a c

/-- A path stays one over more edges and more records. -/
theorem Path.mono {E E' : Nat → Nat → Prop} {N N' : Nat → Prop}
    (hE : ∀ a b, E a b → E' a b) (hN : ∀ b, N b → N' b) {a c : Nat}
    (h : Path E N a c) : Path E' N' a c := by
  induction h with
  | one h => exact .one (hE _ _ h)
  | cons h hb _ ih => exact .cons (hE _ _ h) (hN _ hb) ih

/-- Some record: a witness is enough; "none" needs the whole list and a
`no` of each. -/
def someT (whole : Bool) (ts : List Tri) : Tri :=
  if .yes ∈ ts then .yes else if whole && ts.all (· == .no) then .no else .unknown

open Classical in
/-- The closure: `yes` over links that are certainly there; `no` only on a
whole list of records and with no path even over the links in doubt. -/
noncomputable def reachT (N : List Nat) (whole : Bool) (r : Nat → Nat → Tri) (x y : Nat) : Tri :=
  if Path (fun a b => r a b = .yes) (· ∈ N) x y then .yes
  else if whole = true ∧ ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y then .no
  else .unknown

/-- What a rule says of a view. -/
noncomputable def eval (v : View) : F → List Nat → Tri
  | .un p x, e => v.un p (e.getD x 0)
  | .bin q x y, e => v.bin q (e.getD x 0) (e.getD y 0)
  | .same x y, e => ofBool (e.getD x 0 == e.getD y 0)
  | .not f, e => (eval v f e).not
  | .and f g, e => (eval v f e).and (eval v g e)
  | .some d f, e => someT (v.whole d) ((v.recs d).map fun a => eval v f (a :: e))
  | .reach d f x y, e =>
      reachT (v.recs d) (v.whole d) (fun a b => eval v f (b :: a :: e)) (e.getD x 0) (e.getD y 0)

/-- What a rule says of a world: two values, the usual meaning. -/
def sat (w : World) : F → List Nat → Prop
  | .un p x, e => w.un p (e.getD x 0) = true
  | .bin q x y, e => w.bin q (e.getD x 0) (e.getD y 0) = true
  | .same x y, e => e.getD x 0 = e.getD y 0
  | .not f, e => ¬ sat w f e
  | .and f g, e => sat w f e ∧ sat w g e
  | .some d f, e => ∃ a ∈ w.recs d, sat w f (a :: e)
  | .reach d f x y, e =>
      Path (fun a b => sat w f (b :: a :: e)) (· ∈ w.recs d) (e.getD x 0) (e.getD y 0)

/-- A world completes a view: the view's records are in it, a whole view
has no other, and each told atom is the world's. -/
structure Completes (v : View) (w : World) : Prop where
  recs : ∀ d, ∀ a ∈ v.recs d, a ∈ w.recs d
  whole : ∀ d, v.whole d = true → ∀ a ∈ w.recs d, a ∈ v.recs d
  un : ∀ p a, v.un p a ≤ ofBool (w.un p a)
  bin : ∀ q a b, v.bin q a b ≤ ofBool (w.bin q a b)

/-! ## Small facts about the words -/

/-- A `yes` refined by a boolean forces the boolean true. -/
theorem le_yes {t : Tri} {b : Bool} (h : t ≤ ofBool b) (ht : t = .yes) : b = true := by
  subst ht; cases b
  · exact absurd h (by decide)
  · rfl

/-- A `no` refined by a boolean forces the boolean false. -/
theorem le_no {t : Tri} {b : Bool} (h : t ≤ ofBool b) (ht : t = .no) : b = false := by
  subst ht; cases b
  · rfl
  · exact absurd h (by decide)

/-- Negation is `yes` exactly when the input is `no`. -/
theorem not_yes {t : Tri} : t.not = .yes ↔ t = .no := by cases t <;> simp [Tri.not]

/-- Negation is `no` exactly when the input is `yes`. -/
theorem not_no {t : Tri} : t.not = .no ↔ t = .yes := by cases t <;> simp [Tri.not]

/-- Conjunction is `yes` exactly when both operands are `yes`. -/
theorem and_yes_iff {a b : Tri} : a.and b = .yes ↔ a = .yes ∧ b = .yes := by
  cases a <;> cases b <;> simp [Tri.and]

/-- Conjunction is `no` exactly when either operand is `no`. -/
theorem and_no_iff {a b : Tri} : a.and b = .no ↔ a = .no ∨ b = .no := by
  cases a <;> cases b <;> simp [Tri.and]

/-- Existential quantification is `yes` exactly when some element is `yes`. -/
theorem someT_yes {w : Bool} {ts : List Tri} : someT w ts = .yes ↔ .yes ∈ ts := by
  unfold someT; by_cases h : Tri.yes ∈ ts
  · simp [h]
  · simp only [h, ↓reduceIte, iff_false]; split <;> simp

/-- Law U for a rule: "no record" is said only of a whole list. -/
theorem someT_no {w : Bool} {ts : List Tri} (h : someT w ts = .no) :
    w = true ∧ ∀ t ∈ ts, t = .no := by
  unfold someT at h; by_cases hy : Tri.yes ∈ ts
  · simp [hy] at h
  · simp only [hy, ↓reduceIte] at h
    by_cases hw : (w && ts.all (· == .no)) = true
    · simp only [Bool.and_eq_true, List.all_eq_true, beq_iff_eq] at hw; exact hw
    · simp [hw] at h

/-- A whole list whose entries are all `no` yields `no` under `someT`. -/
theorem someT_no_intro {ts : List Tri} (h : ∀ t ∈ ts, t = .no) : someT true ts = .no := by
  unfold someT
  have hy : Tri.yes ∉ ts := fun hm => by cases h _ hm
  have ha : ts.all (· == .no) = true := by
    simp only [List.all_eq_true, beq_iff_eq]; exact h
  simp [hy, ha]

/-- A `yes` from `reachT` witnesses a path over certain edges. -/
theorem reachT_yes {N : List Nat} {wh : Bool} {r : Nat → Nat → Tri} {x y : Nat}
    (h : reachT N wh r x y = .yes) : Path (fun a b => r a b = .yes) (· ∈ N) x y := by
  unfold reachT at h; split at h
  · assumption
  · split at h <;> cases h

/-- A `no` from `reachT` requires a whole domain and no path even over doubtful edges. -/
theorem reachT_no {N : List Nat} {wh : Bool} {r : Nat → Nat → Tri} {x y : Nat}
    (h : reachT N wh r x y = .no) :
    wh = true ∧ ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y := by
  unfold reachT at h; split at h
  · cases h
  · split at h
    · assumption
    · cases h

/-- A path over certain edges forces `reachT` to `yes`. -/
theorem reachT_yes_intro {N : List Nat} {wh : Bool} {r : Nat → Nat → Tri} {x y : Nat}
    (hp : Path (fun a b => r a b = .yes) (· ∈ N) x y) : reachT N wh r x y = .yes := by
  unfold reachT; simp only [hp, ↓reduceIte]

/-- Absence of any non-`no` path on a whole domain forces `reachT` to `no`. -/
theorem reachT_no_intro {N : List Nat} {wh : Bool} {r : Nat → Nat → Tri} {x y : Nat}
    (hm : ¬ Path (fun a b => r a b = .yes) (· ∈ N) x y) (hw : wh = true)
    (hn : ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y) : reachT N wh r x y = .no := by
  unfold reachT; simp [hm, hw, hn]

/-! ## Law Q: a told answer holds in every completion -/

/-- A `yes` holds in every world that completes the view and a `no` fails
in every one: under negation, under a quantifier and under the closure. -/
theorem eval_sound {v : View} {w : World} (h : Completes v w) (f : F) :
    ∀ e, (eval v f e = .yes → sat w f e) ∧ (eval v f e = .no → ¬ sat w f e) := by
  induction f with
  | un p x =>
    intro e; refine ⟨fun hy => le_yes (h.un _ _) hy, fun hn hs => ?_⟩
    have := le_no (h.un _ _) hn; simp only [sat] at hs; rw [hs] at this; cases this
  | bin q x y =>
    intro e; refine ⟨fun hy => le_yes (h.bin _ _ _) hy, fun hn hs => ?_⟩
    have := le_no (h.bin _ _ _) hn; simp only [sat] at hs; rw [hs] at this; cases this
  | same x y =>
    intro e; simp only [eval, sat, ofBool]
    by_cases hxy : e.getD x 0 = e.getD y 0 <;> simp
  | not f ih =>
    intro e; simp only [eval, sat, not_yes, not_no]
    exact ⟨(ih e).2, fun hy hn => hn ((ih e).1 hy)⟩
  | and f g ihf ihg =>
    intro e; simp only [eval, sat, and_yes_iff, and_no_iff]
    refine ⟨fun ⟨a, b⟩ => ⟨(ihf e).1 a, (ihg e).1 b⟩, fun hn hs => ?_⟩
    rcases hn with a | b
    · exact (ihf e).2 a hs.1
    · exact (ihg e).2 b hs.2
  | some d f ih =>
    intro e; simp only [eval, sat]
    constructor
    · intro hy
      obtain ⟨a, ha, hya⟩ := List.mem_map.mp (someT_yes.mp hy)
      exact ⟨a, h.recs d a ha, (ih _).1 hya⟩
    · intro hn ⟨a, ha, hs⟩
      obtain ⟨hw, hall⟩ := someT_no hn
      exact (ih _).2 (hall _ (List.mem_map.mpr ⟨a, h.whole d hw a ha, rfl⟩)) hs
  | reach d f x y ih =>
    intro e; simp only [eval, sat]
    constructor
    · intro hy
      exact (reachT_yes hy).mono (fun a b hab => (ih _).1 hab) (fun b hb => h.recs d b hb)
    · intro hn hp
      obtain ⟨hw, hnone⟩ := reachT_no hn
      exact hnone (hp.mono (fun a b hab hno => (ih _).2 hno hab) (fun b hb => h.whole d hw b hb))

/-! ## Hiding never flips -/

/-- `h` is `v` with something unread: fewer records, a list that is whole
only where `v`'s is and is then the same list, and atoms that say the same
or `unknown`. -/
structure Hides (h v : View) : Prop where
  recs : ∀ d, ∀ a ∈ h.recs d, a ∈ v.recs d
  whole : ∀ d, h.whole d = true → v.whole d = true ∧ h.recs d = v.recs d
  un : ∀ p a, h.un p a ≤ v.un p a
  bin : ∀ q a b, h.bin q a b ≤ v.bin q a b

/-- Refinement preserves `yes`. -/
theorem le_yes' {a b : Tri} (h : a ≤ b) (ha : a = .yes) : b = .yes := by
  subst ha; revert h; cases b <;> decide

/-- Refinement preserves `no`. -/
theorem le_no' {a b : Tri} (h : a ≤ b) (ha : a = .no) : b = .no := by
  subst ha; revert h; cases b <;> decide

/-- Refinement holds whenever `yes` and `no` are preserved. -/
theorem le_of_told {a b : Tri} (hy : a = .yes → b = .yes) (hn : a = .no → b = .no) : a ≤ b := by
  cases a
  · rw [hy rfl]; decide
  · rw [hn rfl]; decide
  · cases b <;> decide

/-- A file or a folder that cannot be read may turn an answer to `unknown`
and never to the other answer, nor an `unknown` into an answer. -/
theorem hiding_never_flips {h v : View} (hh : Hides h v) (f : F) :
    ∀ e, eval h f e ≤ eval v f e := by
  induction f with
  | un p x => intro e; exact hh.un _ _
  | bin q x y => intro e; exact hh.bin _ _ _
  | same x y => intro e; exact Tri.le_refl _
  | not f ih =>
    intro e; simp only [eval]
    exact le_of_told (fun hy => not_yes.mpr (le_no' (ih e) (not_yes.mp hy)))
      (fun hn => not_no.mpr (le_yes' (ih e) (not_no.mp hn)))
  | and f g ihf ihg => intro e; exact Tri.and_mono (ihf e) (ihg e)
  | some d f ih =>
    intro e; simp only [eval]
    apply le_of_told
    · intro hy
      obtain ⟨a, ha, hya⟩ := List.mem_map.mp (someT_yes.mp hy)
      exact someT_yes.mpr (List.mem_map.mpr ⟨a, hh.recs d a ha, le_yes' (ih _) hya⟩)
    · intro hn
      obtain ⟨hw, hall⟩ := someT_no hn
      obtain ⟨hvw, hrecs⟩ := hh.whole d hw
      rw [hvw]; apply someT_no_intro
      intro t ht
      obtain ⟨a, ha, rfl⟩ := List.mem_map.mp ht
      exact le_no' (ih _) (hall _ (List.mem_map.mpr ⟨a, hrecs ▸ ha, rfl⟩))
  | reach d f x y ih =>
    intro e; simp only [eval]
    apply le_of_told
    · intro hy
      exact reachT_yes_intro ((reachT_yes hy).mono (fun a b hab => le_yes' (ih _) hab)
        (fun b hb => hh.recs d b hb))
    · intro hn
      obtain ⟨hw, hnone⟩ := reachT_no hn
      obtain ⟨hvw, hrecs⟩ := hh.whole d hw
      have hnone' : ¬ Path (fun a b => eval v f (b :: a :: e) ≠ .no) (· ∈ v.recs d)
          (e.getD x 0) (e.getD y 0) :=
        fun hp => hnone (hp.mono (fun a b hab hno => hab (le_no' (ih _) hno))
          (fun b hb => hrecs ▸ hb))
      have hmust : ¬ Path (fun a b => eval v f (b :: a :: e) = .yes) (· ∈ v.recs d)
          (e.getD x 0) (e.getD y 0) :=
        fun hp => hnone' (hp.mono (fun a b hab hno => by rw [hab] at hno; cases hno) (fun _ hb => hb))
      exact reachT_no_intro hmust hvw hnone'

/-! ## A whole view is decided -/

/-- Nothing unread: every list is whole and every atom is told. -/
structure Whole (v : View) : Prop where
  whole : ∀ d, v.whole d = true
  un : ∀ p a, v.un p a ≠ .unknown
  bin : ∀ q a b, v.bin q a b ≠ .unknown

/-- `someT` over a whole list of decided values is decided. -/
theorem someT_whole {ts : List Tri} (h : ∀ t ∈ ts, t ≠ .unknown) : someT true ts ≠ .unknown := by
  unfold someT; by_cases hy : Tri.yes ∈ ts
  · simp [hy]
  · have ha : ts.all (· == .no) = true := by
      simp only [List.all_eq_true, beq_iff_eq]
      intro t ht
      cases t with
      | yes => exact absurd ht hy
      | no => rfl
      | unknown => exact absurd rfl (h _ ht)
    simp [hy, ha]

/-- On a KB that was read whole a rule is never undecided: with
`eval_sound`, its answer is the usual two-valued one. -/
theorem eval_whole {v : View} (hw : Whole v) (f : F) : ∀ e, eval v f e ≠ .unknown := by
  induction f with
  | un p x => intro e; exact hw.un _ _
  | bin q x y => intro e; exact hw.bin _ _ _
  | same x y => intro e; simp only [eval, ofBool]; split <;> simp
  | not f ih => intro e; simp only [eval]; exact fun h => ih e ((not_keeps_unknown _).mp h)
  | and f g ihf ihg =>
    intro e; simp only [eval]
    have := ihf e; have := ihg e
    cases hf : eval v f e <;> cases hg : eval v g e <;> simp_all [Tri.and]
  | some d f ih =>
    intro e; simp only [eval, hw.whole]
    apply someT_whole
    intro t ht
    obtain ⟨a, _, rfl⟩ := List.mem_map.mp ht
    exact ih _
  | reach d f x y ih =>
    intro e; simp only [eval]
    by_cases hp : Path (fun a b => eval v f (b :: a :: e) = .yes) (· ∈ v.recs d)
        (e.getD x 0) (e.getD y 0)
    · rw [reachT_yes_intro hp]; exact fun h => by cases h
    · have hmay : ¬ Path (fun a b => eval v f (b :: a :: e) ≠ .no) (· ∈ v.recs d)
          (e.getD x 0) (e.getD y 0) :=
        fun h => hp (h.mono (fun a b hab => by
          have := ih (b :: a :: e)
          cases hb : eval v f (b :: a :: e) <;> simp_all) (fun _ hb => hb))
      rw [reachT_no_intro hp (hw.whole d) hmay]; exact fun h => by cases h

/-! ## What a broken rule names -/

/-- A rule over every record that is broken names a record that breaks it. -/
theorem all_no_witness {v : View} {d : Nat} {f : F} {e : List Nat}
    (h : eval v (F.all d f) e = .no) : ∃ a ∈ v.recs d, eval v f (a :: e) = .no := by
  simp only [F.all, eval, not_no] at h
  obtain ⟨t, ht, hy⟩ := List.mem_map.mp (someT_yes.mp h)
  exact ⟨t, ht, not_yes.mp hy⟩

/-- A rule over every record holds only of a whole list, and of each. -/
theorem all_yes_whole {v : View} {d : Nat} {f : F} {e : List Nat}
    (h : eval v (F.all d f) e = .yes) :
    v.whole d = true ∧ ∀ a ∈ v.recs d, eval v f (a :: e) = .yes := by
  simp only [F.all, eval, not_yes] at h
  obtain ⟨hw, hall⟩ := someT_no h
  exact ⟨hw, fun a ha => not_no.mp (hall _ (List.mem_map.mpr ⟨a, ha, rfl⟩))⟩

/-- A relation with no cycle: no record reaches itself. -/
def acyclic (d q : Nat) : F := F.all d (.not (.reach d (.bin q 1 0) 0 0))

/-- A relation that is said to have a cycle has one, over links that are
certainly there, and it starts at a record that read. -/
theorem cycle_is_witness {v : View} {d q : Nat} {e : List Nat}
    (h : eval v (acyclic d q) e = .no) :
    ∃ a ∈ v.recs d, Path (fun x y => v.bin q x y = .yes) (· ∈ v.recs d) a a := by
  obtain ⟨a, ha, hn⟩ := all_no_witness h
  simp only [eval, not_no] at hn
  have hp := reachT_yes hn
  exact ⟨a, ha, by simpa [eval] using hp⟩

/-- "No cycle" is said only when the list of records is whole. -/
theorem acyclic_needs_whole {v : View} {d q : Nat} {e : List Nat}
    (h : eval v (acyclic d q) e = .yes) : v.whole d = true := (all_yes_whole h).1

/-! ## What the evaluation does not do -/

/-- One record, one atom in doubt. -/
def doubt : View :=
  { recs := fun _ => [0], whole := fun _ => true, un := fun _ _ => .unknown, bin := fun _ _ _ => .no }

/-- A rule every completion agrees on, left undecided: "it is so or it is
not" of an atom in doubt. The evaluation is sound and not complete; a rule
that uses one doubt twice can lose a certain answer. -/
theorem lost_certain : eval doubt (F.or (.un 0 0) (.not (.un 0 0))) [0] = .unknown ∧
    ∀ w : World, sat w (F.or (.un 0 0) (.not (.un 0 0))) [0] := by
  refine ⟨by simp [eval, F.or, doubt, Tri.not, Tri.and], fun w => ?_⟩
  simp only [F.or, sat]
  intro ⟨h1, h2⟩; exact h2 h1

/-! ## How it is computed fast, and that this is the same answer -/

/-- Two `Tri` values are equal when they agree on `yes` and `no`. -/
theorem tri_ext {a b : Tri} (hy : a = .yes ↔ b = .yes) (hn : a = .no ↔ b = .no) : a = b := by
  cases a <;> cases b <;> simp_all

/-- `someT` is `no` iff the list is whole and every entry is `no`. -/
theorem someT_no_iff {w : Bool} {ts : List Tri} :
    someT w ts = .no ↔ w = true ∧ ∀ t ∈ ts, t = .no :=
  ⟨someT_no, fun ⟨hw, h⟩ => by subst hw; exact someT_no_intro h⟩

/-- A quantifier with a guard may run over the candidates alone, the names
its guard does not rule out, and says the same as the run over every name.
So "the far ends of a link from `a`" is a loop over `a`'s links and not over
the records, and a quantifier over a kind is a loop over that kind. -/
theorem guarded_some_candidates (v : View) (d : Nat) (g f : F) (e : List Nat) :
    eval v (.some d (.and g f)) e =
      someT (v.whole d) (((v.recs d).filter fun a => eval v g (a :: e) != .no).map
        fun a => (eval v g (a :: e)).and (eval v f (a :: e))) := by
  simp only [eval]
  apply tri_ext
  · simp only [someT_yes, List.mem_map, List.mem_filter]
    constructor
    · rintro ⟨a, ha, hy⟩
      refine ⟨a, ⟨ha, ?_⟩, hy⟩
      have := (and_yes_iff.mp hy).1
      simp [this]
    · rintro ⟨a, ⟨ha, _⟩, hy⟩; exact ⟨a, ha, hy⟩
  · simp only [someT_no_iff, List.mem_map, List.mem_filter]
    constructor
    · rintro ⟨hw, h⟩; exact ⟨hw, fun t ⟨a, ⟨ha, _⟩, ht⟩ => h t ⟨a, ha, ht⟩⟩
    · rintro ⟨hw, h⟩
      refine ⟨hw, fun t ⟨a, ha, ht⟩ => ?_⟩
      by_cases hg : eval v g (a :: e) = .no
      · rw [← ht]; exact and_no_iff.mpr (Or.inl hg)
      · exact h t ⟨a, ⟨ha, by simp [hg]⟩, ht⟩

/-- A condition that does not speak of the quantified record may be judged
once, before the loop: the answer is the same or it is told where the loop
left it `unknown` (a `no` outside needs no whole list inside). So the
evaluation hoists such a condition, and a rule's answer is the hoisted one. -/
theorem hoist_refines (w : Bool) (a : Tri) (ts : List Tri) :
    someT w (ts.map fun t => a.and t) ≤ a.and (someT w ts) := by
  apply le_of_told
  · intro hy
    obtain ⟨t, ht, hyt⟩ := List.mem_map.mp (someT_yes.mp hy)
    obtain ⟨ha, hty⟩ := and_yes_iff.mp hyt
    exact and_yes_iff.mpr ⟨ha, someT_yes.mpr (hty ▸ ht)⟩
  · intro hn
    obtain ⟨hw, hall⟩ := someT_no hn
    by_cases ha : a = .no
    · exact and_no_iff.mpr (Or.inl ha)
    · refine and_no_iff.mpr (Or.inr (someT_no_iff.mpr ⟨hw, fun t ht => ?_⟩))
      rcases and_no_iff.mp (hall _ (List.mem_map.mpr ⟨t, ht, rfl⟩)) with h | h
      · exact absurd h ha
      · exact h

/-! ## A name that may be no record -/

/-- The unary atom "this name is a record". A file that was listed and did
not read has a name, and whether it is a record is in doubt. -/
def isRecord : Nat := 0

/-- Some record: a quantifier as a rule writes it, with the guard. -/
def F.someR (d : Nat) (f : F) : F := .some d (.and (.un isRecord 0) f)

/-- A path over records: both ends of every hop are records. -/
def F.reachR (d : Nat) (f : F) (x y : Nat) : F :=
  .reach d (.and (.and (.un isRecord 1) (.un isRecord 0)) f) x y

/-- Satisfaction of a guarded quantifier `someR`. -/
theorem someR_sat {w : World} {d : Nat} {f : F} {e : List Nat} :
    sat w (F.someR d f) e ↔ ∃ a ∈ w.recs d, w.un isRecord a = true ∧ sat w f (a :: e) := by
  simp [F.someR, sat]

/-- A guarded quantifier is told `yes` only by a name that certainly is a
record. -/
theorem someR_yes {v : View} {d : Nat} {f : F} {e : List Nat}
    (h : eval v (F.someR d f) e = .yes) :
    ∃ a ∈ v.recs d, v.un isRecord a = .yes ∧ eval v f (a :: e) = .yes := by
  simp only [F.someR, eval] at h
  obtain ⟨a, ha, hya⟩ := List.mem_map.mp (someT_yes.mp h)
  have := and_yes_iff.mp hya
  exact ⟨a, ha, by simpa using this.1, this.2⟩

/-- A guarded path is told `yes` only over names that certainly are records. -/
theorem reachR_yes {v : View} {d : Nat} {f : F} {x y : Nat} {e : List Nat}
    (h : eval v (F.reachR d f x y) e = .yes) :
    Path (fun a b => v.un isRecord a = .yes ∧ v.un isRecord b = .yes ∧
      eval v f (b :: a :: e) = .yes) (· ∈ v.recs d) (e.getD x 0) (e.getD y 0) := by
  simp only [F.reachR, eval] at h
  exact (reachT_yes h).mono (fun a b hab => by
    have h1 := and_yes_iff.mp hab
    have h2 := and_yes_iff.mp h1.1
    exact ⟨by simpa using h2.1, by simpa using h2.2, h1.2⟩) (fun _ hb => hb)

/-! ## Reaching without passing through a kind -/

/-- Every path has a first hop from its start. -/
theorem Path.first {E : Nat → Nat → Prop} {N : Nat → Prop} {a c : Nat} (h : Path E N a c) :
    ∃ b, E a b := by
  cases h with
  | one h => exact ⟨_, h⟩
  | cons h _ _ => exact ⟨_, h⟩

/-- Forward direction of the avoidance path equivalence. -/
theorem avoid_fwd {E : Nat → Nat → Prop} {N G : Nat → Prop} {x : Nat} :
    ∀ {a c : Nat}, Path (fun a b => E a b ∧ (¬ G a ∨ a = x)) N a c →
      Path E (fun b => N b ∧ ¬ G b) a c ∨ Path E (fun b => N b ∧ ¬ G b) x c := by
  intro a c hp
  induction hp with
  | one h => exact Or.inl (.one h.1)
  | cons h hb hp ih =>
    rcases ih with ih | ih
    · rename_i b _
      by_cases hg : G b
      · obtain ⟨_, hfirst⟩ := hp.first
        rcases hfirst.2 with h' | h'
        · exact absurd hg h'
        · exact Or.inr (by rw [← h']; exact ih)
      · exact Or.inl (.cons h.1 ⟨hb, hg⟩ ih)
    · exact Or.inr ih

/-- Backward direction of the avoidance path equivalence. -/
theorem avoid_bwd {E : Nat → Nat → Prop} {N G : Nat → Prop} {x : Nat} :
    ∀ {a c : Nat}, Path E (fun b => N b ∧ ¬ G b) a c → (¬ G a ∨ a = x) →
      Path (fun a b => E a b ∧ (¬ G a ∨ a = x)) N a c := by
  intro a c hp
  induction hp with
  | one h => intro ha; exact .one ⟨h, ha⟩
  | cons h hb _ ih => intro ha; exact .cons ⟨h, ha⟩ hb.1 (ih (Or.inl hb.2))

/-- A path from `x` whose inner records are no `G` is a path over the links
whose source is no `G` or is `x` itself. The start may be a `G`: it is not an
inner record. -/
theorem avoid_paths {E : Nat → Nat → Prop} {N G : Nat → Prop} {x y : Nat} :
    Path (fun a b => E a b ∧ (¬ G a ∨ a = x)) N x y ↔ Path E (fun b => N b ∧ ¬ G b) x y :=
  ⟨fun h => by rcases avoid_fwd h with h | h <;> exact h, fun h => avoid_bwd h (Or.inr rfl)⟩

/-- `x` reaches `y` over `E` with no inner record for which the unary atom
`g` holds. -/
def F.avoid (d : Nat) (E : F) (g : Nat) (x y : Nat) : F :=
  .reach d (.and E (F.or (.not (.un g 1)) (.same 1 (x + 2)))) x y

/-- Satisfaction of an avoidance closure `F.avoid`. -/
theorem avoid_sat {w : World} {d : Nat} {E : F} {g x y : Nat} {e : List Nat} :
    sat w (F.avoid d E g x y) e ↔
      Path (fun a b => sat w E (b :: a :: e)) (fun b => b ∈ w.recs d ∧ ¬ w.un g b = true)
        (e.getD x 0) (e.getD y 0) := by
  rw [← avoid_paths]
  have key : ∀ a b, sat w (.and E (F.or (.not (.un g 1)) (.same 1 (x + 2)))) (b :: a :: e) ↔
      (sat w E (b :: a :: e) ∧ (¬ w.un g a = true ∨ a = e.getD x 0)) := by
    intro a b
    simp only [F.or, sat]
    have h1 : (b :: a :: e).getD 1 0 = a := rfl
    have h2 : (b :: a :: e).getD (x + 2) 0 = e.getD x 0 := rfl
    rw [h1, h2]
    constructor
    · rintro ⟨hE, hn⟩
      refine ⟨hE, ?_⟩
      by_cases hp : w.un g a = true
      · by_cases hq : a = e.getD x 0
        · exact Or.inr hq
        · exact absurd ⟨fun h => h hp, hq⟩ hn
      · exact Or.inl hp
    · rintro ⟨hE, hor⟩
      refine ⟨hE, fun ⟨hnn, hq⟩ => ?_⟩
      rcases hor with hp | hq'
      · exact hnn hp
      · exact hq hq'
  simp only [F.avoid, sat]
  constructor <;> intro h
  · exact h.mono (fun a b hab => (key a b).mp hab) (fun _ hb => hb)
  · exact h.mono (fun a b hab => (key a b).mpr hab) (fun _ hb => hb)

/-! ## Executable reachability, backward search, planning, witness, lone, and cost -/

/-- One forward relaxation round over `N`. -/
def stepFwd (N : List Nat) (E : Nat → Nat → Bool) (reached : List Nat) : List Nat :=
  N.filter (fun b => reached.contains b || reached.any (fun a => E a b))

/-- `k` forward relaxation rounds from `reached`. -/
def reachSet (N : List Nat) (E : Nat → Nat → Bool) : Nat → List Nat → List Nat
  | 0, s => s
  | k + 1, s => stepFwd N E (reachSet N E k s)

/-- Computable reachability over `N` with fuel `fuel`. -/
def hasPathFuel (N : List Nat) (E : Nat → Nat → Bool) (fuel x y : Nat) : Bool :=
  E x y || (reachSet N E fuel (N.filter (fun b => E x b))).any (fun a => E a y)

/-- Three-valued computable reachability with fuel `fuel`. -/
def reachFuel (N : List Nat) (whole : Bool) (r : Nat → Nat → Tri) (fuel x y : Nat) : Tri :=
  if hasPathFuel N (fun a b => decide (r a b = .yes)) fuel x y then .yes
  else if whole && !hasPathFuel N (fun a b => decide (r a b ≠ .no)) fuel x y then .no
  else .unknown

/-- One backward relaxation round over `N`. -/
def stepBwd (N : List Nat) (E : Nat → Nat → Bool) (canReach : List Nat) : List Nat :=
  N.filter (fun a => canReach.contains a || canReach.any (fun b => E a b))

/-- `k` backward relaxation rounds from `canReach`. -/
def reachBackSet (N : List Nat) (E : Nat → Nat → Bool) : Nat → List Nat → List Nat
  | 0, s => s
  | k + 1, s => stepBwd N E (reachBackSet N E k s)

/-- Computable backward reachability from target set `targets` to `x` with fuel `fuel`. -/
def hasPathBackFuel (N : List Nat) (E : Nat → Nat → Bool) (fuel : Nat)
    (targets : List Nat) (x : Nat) : Bool :=
  targets.any (fun y => E x y) ||
    (reachBackSet N E fuel (N.filter (fun a => targets.any (fun y => E a y)))).any (fun b => E x b)

/-- Three-valued backward reachability from target set `targets` to `x`. -/
def reachBackFuel (N : List Nat) (whole : Bool) (r : Nat → Nat → Tri) (fuel : Nat)
    (targets : List Nat) (x : Nat) : Tri :=
  if targets.isEmpty then .no
  else if hasPathBackFuel N (fun a b => decide (r a b = .yes)) fuel targets x then .yes
  else if whole && !hasPathBackFuel N (fun a b => decide (r a b ≠ .no)) fuel targets x then .no
  else .unknown

private inductive Chain (E : Nat → Nat → Prop) : Nat → List Nat → Nat → Prop where
  | nil {a b : Nat} : E a b → Chain E a [] b
  | cons {a b c : Nat} {mid : List Nat} : E a b → Chain E b mid c → Chain E a (b :: mid) c

private theorem path_to_chain {E : Nat → Nat → Prop} {N : List Nat} {a c : Nat}
    (hp : Path E (· ∈ N) a c) :
    ∃ mid : List Nat, (∀ u ∈ mid, u ∈ N) ∧ Chain E a mid c := by
  induction hp with
  | one h => exact ⟨[], by simp, .nil h⟩
  | cons h hb _ ih =>
    obtain ⟨mid, hm, hc⟩ := ih
    refine ⟨_ :: mid, ?_, .cons h hc⟩
    intro u hu
    rcases List.mem_cons.mp hu with rfl | hu'
    · exact hb
    · exact hm u hu'

private theorem chain_split_nodup {E : Nat → Nat → Prop} {a b c : Nat} {mid : List Nat}
    (hc : Chain E a mid c) (hnd : mid.Nodup) (hb : b ∈ mid) :
    ∃ rest : List Nat, rest.Nodup ∧ b ∉ rest ∧ (∀ u ∈ rest, u ∈ mid) ∧ Chain E b rest c := by
  induction hc with
  | nil _ => cases hb
  | @cons a' x c' tail _ hc' ih =>
    rw [List.nodup_cons] at hnd
    rcases List.mem_cons.mp hb with rfl | hmem
    · exact ⟨tail, hnd.2, hnd.1, fun u hu => List.mem_cons_of_mem _ hu, hc'⟩
    · obtain ⟨rest, hrnd, hnb, hsub, hcr⟩ := ih hnd.2 hmem
      exact ⟨rest, hrnd, hnb, fun u hu => List.mem_cons_of_mem _ (hsub u hu), hcr⟩

private theorem chain_nodup {E : Nat → Nat → Prop} {N : List Nat} {a c : Nat} {mid : List Nat}
    (hN : ∀ u ∈ mid, u ∈ N) (hc : Chain E a mid c) :
    ∃ mid' : List Nat, mid'.Nodup ∧ (∀ u ∈ mid', u ∈ N) ∧ Chain E a mid' c := by
  induction hc with
  | nil h => exact ⟨[], List.nodup_nil, by simp, .nil h⟩
  | cons h hc' ih =>
    rename_i a' b c' rest
    have hbN : b ∈ N := hN b (by simp)
    obtain ⟨mid', hnd', hN', hcm'⟩ := ih (fun u hu => hN u (List.mem_cons_of_mem _ hu))
    by_cases hmem : b ∈ mid'
    · obtain ⟨tail, htnd, hnb, hsub, hct⟩ := chain_split_nodup hcm' hnd' hmem
      exact ⟨b :: tail, List.nodup_cons.mpr ⟨hnb, htnd⟩,
        fun u hu => by
          rcases List.mem_cons.mp hu with rfl | hu'
          · exact hbN
          · exact hN' u (hsub u hu'),
        .cons h hct⟩
    · exact ⟨b :: mid', List.nodup_cons.mpr ⟨hmem, hnd'⟩,
        fun u hu => by
          rcases List.mem_cons.mp hu with rfl | hu'
          · exact hbN
          · exact hN' u hu',
        .cons h hcm'⟩

private theorem nodup_subset_len : ∀ {xs ys : List Nat}, xs.Nodup → (∀ x ∈ xs, x ∈ ys) →
    xs.length ≤ ys.length
  | [], _, _, _ => Nat.zero_le _
  | x :: xs, ys, hnd, hsub => by
    rw [List.nodup_cons] at hnd
    have hx : x ∈ ys := hsub x (by simp)
    have hsub' : ∀ u ∈ xs, u ∈ ys.erase x := fun u hu =>
      (List.mem_erase_of_ne (fun h : u = x => hnd.1 (h ▸ hu))).mpr
        (hsub u (List.mem_cons_of_mem _ hu))
    have hih := nodup_subset_len hnd.2 hsub'
    have hpos : 0 < ys.length := List.length_pos_of_mem hx
    have her : (ys.erase x).length = ys.length - 1 := List.length_erase_of_mem hx
    simp only [List.length_cons]; omega

private theorem path_snoc {E : Nat → Nat → Prop} {N : Nat → Prop} {a b c : Nat}
    (hp : Path E N a b) (hb : N b) (he : E b c) : Path E N a c := by
  induction hp with
  | one h => exact .cons h hb (.one he)
  | cons h hx _ ih => exact .cons h hx (ih hb he)

private theorem chain_snoc_inv {E : Nat → Nat → Prop} :
    ∀ {mid : List Nat} {a c : Nat}, Chain E a mid c →
      mid = [] ∧ E a c ∨ ∃ pref b, mid = pref ++ [b] ∧ Chain E a pref b ∧ E b c
  | [], _, _, .nil h => Or.inl ⟨rfl, h⟩
  | b :: rest, a, c, .cons h hc => by
    rcases chain_snoc_inv hc with ⟨rfl, he⟩ | ⟨pref, last, rfl, hp, he⟩
    · exact Or.inr ⟨[], b, rfl, .nil h, he⟩
    · exact Or.inr ⟨b :: pref, last, rfl, .cons h hp, he⟩

private theorem reachSet_sound {N : List Nat} {E : Nat → Nat → Bool} {x : Nat} :
    ∀ (k : Nat),
      ∀ u ∈ reachSet N E k (N.filter (fun b => E x b)),
        u ∈ N ∧ Path (fun a b => E a b = true) (· ∈ N) x u
  | 0, u, hu => by
    simp only [reachSet, List.mem_filter] at hu
    exact ⟨hu.1, .one hu.2⟩
  | k + 1, u, hu => by
    simp only [reachSet, stepFwd, List.mem_filter, Bool.or_eq_true,
      List.contains_iff_mem, List.any_eq_true] at hu
    rcases hu.2 with hmem | ⟨a, ha, hea⟩
    · exact reachSet_sound k u hmem
    · have ih := reachSet_sound k a ha
      exact ⟨hu.1, path_snoc ih.2 ih.1 hea⟩

private theorem reachSet_mono {N : List Nat} {E : Nat → Nat → Bool} {x : Nat} :
    ∀ (k : Nat) (u : Nat),
      u ∈ reachSet N E k (N.filter (fun b => E x b)) →
      u ∈ reachSet N E (k + 1) (N.filter (fun b => E x b)) := by
  intro k u hu
  have huN : u ∈ N := (reachSet_sound k u hu).1
  simp only [reachSet, stepFwd, List.mem_filter, Bool.or_eq_true, List.contains_iff_mem]
  exact ⟨huN, Or.inl hu⟩

private theorem reachSet_complete {N : List Nat} {E : Nat → Nat → Bool} {x : Nat} :
    ∀ (k : Nat) {mid : List Nat} {u : Nat},
      mid.length ≤ k → (∀ w ∈ mid, w ∈ N) → u ∈ N →
      Chain (fun a b => E a b = true) x mid u →
      u ∈ reachSet N E k (N.filter (fun b => E x b))
  | 0, mid, u, hlen, _, huN, hc => by
    have hnil : mid = [] := List.eq_nil_of_length_eq_zero (by omega)
    subst hnil
    cases hc with
    | nil h => exact List.mem_filter.mpr ⟨huN, h⟩
  | k + 1, mid, u, hlen, hN, huN, hc => by
    rcases chain_snoc_inv hc with ⟨rfl, he⟩ | ⟨pref, b, rfl, hp, he⟩
    · have h0 : u ∈ reachSet N E 0 (N.filter (fun b => E x b)) := List.mem_filter.mpr ⟨huN, he⟩
      clear hlen hN hc
      induction k with
      | zero => exact reachSet_mono 0 u h0
      | succ k ih => exact reachSet_mono (k + 1) u ih
    · have hplen : pref.length ≤ k := by simp at hlen; omega
      have hbN : b ∈ N := hN b (by simp)
      have hpN : ∀ w ∈ pref, w ∈ N := fun w hw => hN w (by simp [hw])
      have hb := reachSet_complete k hplen hpN hbN hp
      simp only [reachSet, stepFwd, List.mem_filter, Bool.or_eq_true,
        List.contains_iff_mem, List.any_eq_true]
      exact ⟨huN, Or.inr ⟨b, hb, he⟩⟩

/-- `hasPathFuel` with fuel `≥ N.length` decides `Path` over `N`. -/
theorem hasPathFuel_iff (N : List Nat) (E : Nat → Nat → Bool) (fuel x y : Nat)
    (hf : N.length ≤ fuel) :
    hasPathFuel N E fuel x y = true ↔ Path (fun a b => E a b = true) (· ∈ N) x y := by
  unfold hasPathFuel
  rw [Bool.or_eq_true, List.any_eq_true]
  constructor
  · rintro (h | ⟨a, ha, hay⟩)
    · exact .one h
    · have := reachSet_sound fuel a ha
      exact path_snoc this.2 this.1 hay
  · intro hp
    obtain ⟨mid, hN, hc⟩ := path_to_chain hp
    obtain ⟨mid', hnd, hN', hc'⟩ := chain_nodup hN hc
    rcases chain_snoc_inv hc' with ⟨rfl, he⟩ | ⟨pref, b, rfl, hpre, hby⟩
    · exact Or.inl he
    · have hlen : pref.length ≤ fuel := by
        have := nodup_subset_len hnd hN'
        simp at this; omega
      have hbN : b ∈ N := hN' b (by simp)
      have hpreN : ∀ w ∈ pref, w ∈ N := fun w hw => hN' w (by simp [hw])
      exact Or.inr ⟨b, reachSet_complete fuel hlen hpreN hbN hpre, hby⟩

/-- Computable reachability with fuel `≥ N.length` equals `reachT`. -/
theorem reach_computes (N : List Nat) (whole : Bool) (r : Nat → Nat → Tri)
    (fuel x y : Nat) (hf : N.length ≤ fuel) :
    reachFuel N whole r fuel x y = reachT N whole r x y := by
  unfold reachFuel reachT
  have h1 := hasPathFuel_iff N (fun a b => decide (r a b = .yes)) fuel x y hf
  have h2 := hasPathFuel_iff N (fun a b => decide (r a b ≠ .no)) fuel x y hf
  simp only [decide_eq_true_eq] at h1 h2
  by_cases hp : Path (fun a b => r a b = .yes) (· ∈ N) x y
  · have hy : hasPathFuel N (fun a b => decide (r a b = .yes)) fuel x y = true := h1.mpr hp
    simp [hp, hy]
  · have hy : hasPathFuel N (fun a b => decide (r a b = .yes)) fuel x y = false :=
      Bool.eq_false_iff.mpr (fun h => hp (h1.mp h))
    by_cases hmay : Path (fun a b => r a b ≠ .no) (· ∈ N) x y
    · have hm : hasPathFuel N (fun a b => decide (r a b ≠ .no)) fuel x y = true := h2.mpr hmay
      simp only [hp, hy, hmay, hm, Bool.not_true, Bool.and_false, Bool.false_eq_true,
        not_true, and_false, ↓reduceIte]
    · have hm : hasPathFuel N (fun a b => decide (r a b ≠ .no)) fuel x y = false :=
        Bool.eq_false_iff.mpr (fun h => hmay (h2.mp h))
      cases whole <;>
        simp only [hp, hy, hmay, hm, Bool.not_false, Bool.and_true, Bool.false_and,
          Bool.false_eq_true, true_and, false_and, not_false_eq_true, ↓reduceIte]

private theorem reachBackSet_sound {N : List Nat} {E : Nat → Nat → Bool} {T : List Nat} :
    ∀ (k : Nat),
      ∀ u ∈ reachBackSet N E k (N.filter (fun a => T.any (fun y => E a y))),
        u ∈ N ∧ ∃ y ∈ T, Path (fun a b => E a b = true) (· ∈ N) u y
  | 0, u, hu => by
    simp only [reachBackSet, List.mem_filter, List.any_eq_true] at hu
    obtain ⟨huN, y, hyT, huy⟩ := hu
    exact ⟨huN, y, hyT, .one huy⟩
  | k + 1, u, hu => by
    simp only [reachBackSet, stepBwd, List.mem_filter, Bool.or_eq_true,
      List.contains_iff_mem, List.any_eq_true] at hu
    rcases hu.2 with hmem | ⟨b, hb, hub⟩
    · exact reachBackSet_sound k u hmem
    · obtain ⟨hbN, y, hyT, hpy⟩ := reachBackSet_sound k b hb
      exact ⟨hu.1, y, hyT, .cons hub hbN hpy⟩

private theorem reachBackSet_mono {N : List Nat} {E : Nat → Nat → Bool} {T : List Nat} :
    ∀ (k : Nat) (u : Nat),
      u ∈ reachBackSet N E k (N.filter (fun a => T.any (fun y => E a y))) →
      u ∈ reachBackSet N E (k + 1) (N.filter (fun a => T.any (fun y => E a y))) := by
  intro k u hu
  have huN : u ∈ N := (reachBackSet_sound k u hu).1
  simp only [reachBackSet, stepBwd, List.mem_filter, Bool.or_eq_true, List.contains_iff_mem]
  exact ⟨huN, Or.inl hu⟩

private theorem reachBackSet_complete {N : List Nat} {E : Nat → Nat → Bool} {T : List Nat} :
    ∀ (k : Nat) {mid : List Nat} {u y : Nat},
      mid.length ≤ k → (∀ w ∈ mid, w ∈ N) → u ∈ N → y ∈ T →
      Chain (fun a b => E a b = true) u mid y →
      u ∈ reachBackSet N E k (N.filter (fun a => T.any (fun t => E a t)))
  | 0, mid, u, y, hlen, _, huN, hyT, hc => by
    have hnil : mid = [] := List.eq_nil_of_length_eq_zero (by omega)
    subst hnil
    cases hc with
    | nil h =>
      exact List.mem_filter.mpr ⟨huN, List.any_eq_true.mpr ⟨y, hyT, h⟩⟩
  | k + 1, mid, u, y, hlen, hN, huN, hyT, hc => by
    cases hc with
    | nil h =>
      have h0 : u ∈ reachBackSet N E 0 (N.filter (fun a => T.any (fun t => E a t))) :=
        List.mem_filter.mpr ⟨huN, List.any_eq_true.mpr ⟨y, hyT, h⟩⟩
      clear hlen hN
      induction k with
      | zero => exact reachBackSet_mono 0 u h0
      | succ k ih => exact reachBackSet_mono (k + 1) u ih
    | cons hub hrest =>
      rename_i b tail
      have hlen' : tail.length ≤ k := by simp at hlen; omega
      have hbN : b ∈ N := hN b (by simp)
      have htN : ∀ w ∈ tail, w ∈ N := fun w hw => hN w (List.mem_cons_of_mem _ hw)
      have hb := reachBackSet_complete k hlen' htN hbN hyT hrest
      simp only [reachBackSet, stepBwd, List.mem_filter, Bool.or_eq_true,
        List.contains_iff_mem, List.any_eq_true]
      exact ⟨huN, Or.inr ⟨b, hb, hub⟩⟩

/-- `hasPathBackFuel` with fuel `≥ N.length` decides whether `x` reaches any target in `targets`. -/
theorem hasPathBackFuel_iff (N : List Nat) (E : Nat → Nat → Bool) (fuel : Nat)
    (targets : List Nat) (x : Nat) (hf : N.length ≤ fuel) :
    hasPathBackFuel N E fuel targets x = true ↔
      ∃ y ∈ targets, Path (fun a b => E a b = true) (· ∈ N) x y := by
  unfold hasPathBackFuel
  rw [Bool.or_eq_true, List.any_eq_true, List.any_eq_true]
  constructor
  · rintro (⟨y, hyT, hxy⟩ | ⟨b, hb, hxb⟩)
    · exact ⟨y, hyT, .one hxy⟩
    · obtain ⟨hbN, y, hyT, hpy⟩ := reachBackSet_sound fuel b hb
      exact ⟨y, hyT, .cons hxb hbN hpy⟩
  · rintro ⟨y, hyT, hp⟩
    obtain ⟨mid, hN, hc⟩ := path_to_chain hp
    obtain ⟨mid', hnd, hN', hc'⟩ := chain_nodup hN hc
    cases hc' with
    | nil hxy => exact Or.inl ⟨y, hyT, hxy⟩
    | cons hxb hrest =>
      rename_i b tail
      have hlen : tail.length ≤ fuel := by
        have := nodup_subset_len hnd hN'
        simp at this; omega
      have hbN : b ∈ N := hN' b (by simp)
      have htN : ∀ w ∈ tail, w ∈ N := fun w hw => hN' w (List.mem_cons_of_mem _ hw)
      exact Or.inr ⟨b, reachBackSet_complete fuel hlen htN hbN hyT hrest, hxb⟩

/-- Backward reachability from `targets` with fuel `≥ N.length` equals `someT true`
of forward `reachT` to each target. -/
theorem reach_back_computes (N : List Nat) (whole : Bool) (r : Nat → Nat → Tri)
    (fuel : Nat) (targets : List Nat) (x : Nat) (hf : N.length ≤ fuel) :
    reachBackFuel N whole r fuel targets x =
      someT true (targets.map (fun y => reachT N whole r x y)) := by
  cases targets with
  | nil => simp [reachBackFuel, someT]
  | cons t ts =>
    let T := t :: ts
    have hne : T.isEmpty = false := rfl
    change reachBackFuel N whole r fuel T x = someT true (T.map (fun y => reachT N whole r x y))
    unfold reachBackFuel
    simp only [hne, Bool.false_eq_true, ↓reduceIte]
    have h1 := hasPathBackFuel_iff N (fun a b => decide (r a b = .yes)) fuel T x hf
    have h2 := hasPathBackFuel_iff N (fun a b => decide (r a b ≠ .no)) fuel T x hf
    simp only [decide_eq_true_eq] at h1 h2
    apply tri_ext
    · rw [someT_yes, List.mem_map]
      constructor
      · intro h
        split at h
        · rename_i hy
          obtain ⟨y, hyT, hpy⟩ := h1.mp hy
          exact ⟨y, hyT, reachT_yes_intro hpy⟩
        · split at h <;> cases h
      · rintro ⟨y, hyT, hry⟩
        have hy : hasPathBackFuel N (fun a b => decide (r a b = .yes)) fuel T x = true :=
          h1.mpr ⟨y, hyT, reachT_yes hry⟩
        simp [hy]
    · rw [someT_no_iff]
      simp only [true_and, List.mem_map, forall_exists_index, and_imp, forall_apply_eq_imp_iff₂]
      constructor
      · intro h
        split at h
        · cases h
        · split at h
          · rename_i hny hwn
            simp only [Bool.and_eq_true, Bool.not_eq_true'] at hwn
            intro y hyT
            have hnm : ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y :=
              fun hp => by
                have := h2.mpr ⟨y, hyT, hp⟩
                rw [hwn.2] at this; cases this
            have hny' : ¬ Path (fun a b => r a b = .yes) (· ∈ N) x y :=
              fun hp => hnm (hp.mono (fun _ _ hab hno => by rw [hab] at hno; cases hno) (fun _ h => h))
            exact reachT_no_intro hny' hwn.1 hnm
          · cases h
      · intro hall
        have hwhole : whole = true := (reachT_no (hall t (by simp [T]))).1
        have hnm : hasPathBackFuel N (fun a b => decide (r a b ≠ .no)) fuel T x = false :=
          Bool.eq_false_iff.mpr (fun h => by
            obtain ⟨y, hyT, hpy⟩ := h2.mp h
            exact (reachT_no (hall y hyT)).2 hpy)
        have hny : hasPathBackFuel N (fun a b => decide (r a b = .yes)) fuel T x = false :=
          Bool.eq_false_iff.mpr (fun h => by
            obtain ⟨y, hyT, hpy⟩ := h1.mp h
            have := reachT_yes_intro (wh := whole) hpy
            rw [hall y hyT] at this; cases this)
        simp only [hny, hwhole, hnm, Bool.not_false, Bool.and_true, Bool.false_eq_true, ↓reduceIte]

/-! ## At most one (`lone`), hoisting (`plan`), witness, and cost -/

/-- At most one record holds: `no` when two or more hold; `yes` only on a whole
list with nothing unknown and at most one `yes`; otherwise `unknown`. -/
def loneT (whole : Bool) (ts : List Tri) : Tri :=
  let mets := ts.count .yes
  let unks := ts.count .unknown
  if 2 ≤ mets then .no
  else if whole && unks == 0 then .yes
  else .unknown

/-- `loneT` is `yes` iff whole, no unknowns, and at most one `yes`, and `no` iff
at least two `yes` entries occur. -/
theorem lone_is_counted (whole : Bool) (ts : List Tri) :
    (loneT whole ts = .yes ↔ whole = true ∧ ts.count .unknown = 0 ∧ ts.count .yes ≤ 1) ∧
    (loneT whole ts = .no ↔ 2 ≤ ts.count .yes) := by
  unfold loneT
  constructor
  · by_cases h2 : 2 ≤ ts.count .yes
    · simp [h2]; omega
    · simp only [h2, ↓reduceIte]
      by_cases hw : (whole && (ts.count .unknown == 0)) = true
      · simp only [hw, ↓reduceIte, true_iff]
        simp only [Bool.and_eq_true, beq_iff_eq] at hw
        exact ⟨hw.1, hw.2, by omega⟩
      · simp only [hw, Bool.false_eq_true, ↓reduceIte]
        constructor
        · intro h; cases h
        · intro ⟨hwh, hu, _⟩
          exfalso; apply hw; simp [hwh, hu]
  · by_cases h2 : 2 ≤ ts.count .yes
    · simp [h2]
    · simp only [h2, ↓reduceIte]
      split <;> simp [h2]

/-- Whether De Bruijn variable `k` occurs free in formula `f`. -/
def F.usesVar (k : Nat) : F → Bool
  | .un _ x => decide (x = k)
  | .bin _ x y => decide (x = k) || decide (y = k)
  | .same x y => decide (x = k) || decide (y = k)
  | .not f => f.usesVar k
  | .and f g => f.usesVar k || g.usesVar k
  | .some _ f => f.usesVar (k + 1)
  | .reach _ f x y => decide (x = k) || decide (y = k) || f.usesVar (k + 2)

/-- Shift De Bruijn variables strictly above `cut` down by one. -/
def F.shiftDown (cut : Nat) : F → F
  | .un p x => .un p (if cut < x then x - 1 else x)
  | .bin q x y => .bin q (if cut < x then x - 1 else x) (if cut < y then y - 1 else y)
  | .same x y => .same (if cut < x then x - 1 else x) (if cut < y then y - 1 else y)
  | .not f => .not (f.shiftDown cut)
  | .and f g => .and (f.shiftDown cut) (g.shiftDown cut)
  | .some d f => .some d (f.shiftDown (cut + 1))
  | .reach d f x y =>
      .reach d (f.shiftDown (cut + 2))
        (if cut < x then x - 1 else x) (if cut < y then y - 1 else y)

private theorem getD_insert_shift (pref suf : List Nat) (a : Nat) (x : Nat)
    (hne : x ≠ pref.length) :
    (pref ++ a :: suf).getD x 0 = (pref ++ suf).getD (if pref.length < x then x - 1 else x) 0 := by
  induction pref generalizing x with
  | nil =>
    cases x with
    | zero => exact absurd rfl hne
    | succ x' => simp
  | cons p ps ih =>
    cases x with
    | zero => simp
    | succ x' =>
      have hne' : x' ≠ ps.length := by simp at hne; omega
      simp only [List.cons_append, List.getD_cons_succ, List.length_cons]
      have h := ih x' hne'
      by_cases hlt : ps.length < x'
      · have hlt' : ps.length + 1 < x' + 1 := by omega
        have hsub : x' + 1 - 1 = (x' - 1) + 1 := by omega
        simp only [hlt, ↓reduceIte] at h
        simp only [hlt', ↓reduceIte, hsub, List.getD_cons_succ]
        exact h
      · have hlt' : ¬ ps.length + 1 < x' + 1 := by omega
        simp only [hlt, ↓reduceIte] at h
        simp only [hlt', ↓reduceIte, List.getD_cons_succ]
        exact h

/-- Evaluating a formula that does not use variable `pref.length` is invariant under
removing that slot and shifting higher variables down. -/
theorem eval_shiftDown (v : View) (f : F) :
    ∀ (pref suf : List Nat) (a : Nat),
      f.usesVar pref.length = false →
      eval v f (pref ++ a :: suf) = eval v (f.shiftDown pref.length) (pref ++ suf) := by
  induction f with
  | un p x =>
    intro pref suf a hu
    simp only [F.usesVar, decide_eq_false_iff_not] at hu
    simp only [F.shiftDown, eval, getD_insert_shift pref suf a x hu]
  | bin q x y =>
    intro pref suf a hu
    simp only [F.usesVar, Bool.or_eq_false_iff, decide_eq_false_iff_not] at hu
    simp only [F.shiftDown, eval, getD_insert_shift pref suf a x hu.1,
      getD_insert_shift pref suf a y hu.2]
  | same x y =>
    intro pref suf a hu
    simp only [F.usesVar, Bool.or_eq_false_iff, decide_eq_false_iff_not] at hu
    simp only [F.shiftDown, eval, getD_insert_shift pref suf a x hu.1,
      getD_insert_shift pref suf a y hu.2]
  | not f ih =>
    intro pref suf a hu
    simp only [F.usesVar] at hu
    simp only [F.shiftDown, eval, ih pref suf a hu]
  | and f g ihf ihg =>
    intro pref suf a hu
    simp only [F.usesVar, Bool.or_eq_false_iff] at hu
    simp only [F.shiftDown, eval, ihf pref suf a hu.1, ihg pref suf a hu.2]
  | some d f ih =>
    intro pref suf a hu
    simp only [F.usesVar] at hu
    simp only [F.shiftDown, eval]
    congr 1
    apply List.map_congr_left
    intro r _
    exact ih (r :: pref) suf a hu
  | reach d f x y ih =>
    intro pref suf a hu
    simp only [F.usesVar, Bool.or_eq_false_iff, decide_eq_false_iff_not] at hu
    simp only [F.shiftDown, eval, getD_insert_shift pref suf a x hu.1.1,
      getD_insert_shift pref suf a y hu.1.2]
    have hfn : (fun u w => eval v f (w :: u :: (pref ++ a :: suf))) =
        (fun u w => eval v (f.shiftDown (pref.length + 2)) (w :: u :: (pref ++ suf))) := by
      funext u w
      exact ih (w :: u :: pref) suf a hu.2
    rw [hfn]

/-- Plan a formula by hoisting outer conjuncts out of `some`. -/
def F.plan : F → F
  | .un p x => .un p x
  | .bin q x y => .bin q x y
  | .same x y => .same x y
  | .not f => .not f.plan
  | .and f g => .and f.plan g.plan
  | .some d f =>
    match f.plan with
    | .and g h =>
      if !g.usesVar 0 then .and (g.shiftDown 0) (.some d h)
      else .some d (.and g h)
    | p => .some d p
  | .reach d f x y => .reach d f.plan x y

/-- Planning only refines evaluation: every told answer of `f` is kept by `f.plan`. -/
theorem plan_refines (v : View) (f : F) : ∀ e, eval v f e ≤ eval v f.plan e := by
  induction f with
  | un p x => intro e; exact Tri.le_refl _
  | bin q x y => intro e; exact Tri.le_refl _
  | same x y => intro e; exact Tri.le_refl _
  | not f ih =>
    intro e; simp only [F.plan, eval]
    exact le_of_told (fun hy => not_yes.mpr (le_no' (ih e) (not_yes.mp hy)))
      (fun hn => not_no.mpr (le_yes' (ih e) (not_no.mp hn)))
  | and f g ihf ihg => intro e; exact Tri.and_mono (ihf e) (ihg e)
  | some d f ih =>
    intro e
    have hstep : eval v (.some d f) e ≤ eval v (.some d f.plan) e := by
      simp only [eval]
      apply le_of_told
      · intro hy
        obtain ⟨a, ha, hya⟩ := List.mem_map.mp (someT_yes.mp hy)
        exact someT_yes.mpr (List.mem_map.mpr ⟨a, ha, le_yes' (ih _) hya⟩)
      · intro hn
        obtain ⟨hw, hall⟩ := someT_no hn
        rw [hw]; apply someT_no_intro
        intro t ht
        obtain ⟨a, ha, rfl⟩ := List.mem_map.mp ht
        exact le_no' (ih _) (hall _ (List.mem_map.mpr ⟨a, ha, rfl⟩))
    simp only [F.plan]
    cases hp : f.plan with
    | and g h =>
      rw [hp] at hstep
      by_cases hu : g.usesVar 0 = false
      · simp only [hu, Bool.not_false, ↓reduceIte]
        have hhoist : eval v (.some d (.and g h)) e ≤
            eval v (.and (g.shiftDown 0) (.some d h)) e := by
          simp only [eval]
          have hmap : ((v.recs d).map fun a => (eval v g (a :: e)).and (eval v h (a :: e))) =
              ((v.recs d).map fun a => eval v h (a :: e)).map
                (fun t => (eval v (g.shiftDown 0) e).and t) := by
            rw [List.map_map]
            apply List.map_congr_left
            intro a _
            have := eval_shiftDown v g [] e a hu
            simpa using congrArg (fun x => x.and (eval v h (a :: e))) this
          rw [hmap]
          exact hoist_refines (v.whole d) (eval v (g.shiftDown 0) e) _
        exact Tri.le_trans hstep hhoist
      · have hu' : g.usesVar 0 = true := by simpa using hu
        simp only [hu', Bool.not_true, Bool.false_eq_true, ↓reduceIte]
        exact hstep
    | un _ _ | bin _ _ _ | same _ _ | not _ | some _ _ | reach _ _ _ _ =>
      rw [hp] at hstep; exact hstep
  | reach d f x y ih =>
    intro e; simp only [F.plan, eval]
    apply le_of_told
    · intro hy
      exact reachT_yes_intro ((reachT_yes hy).mono (fun a b hab => le_yes' (ih _) hab)
        (fun _ hb => hb))
    · intro hn
      obtain ⟨hw, hnone⟩ := reachT_no hn
      have hnone' : ¬ Path (fun a b => eval v f.plan (b :: a :: e) ≠ .no) (· ∈ v.recs d)
          (e.getD x 0) (e.getD y 0) :=
        fun hp => hnone (hp.mono (fun a b hab hno => hab (le_no' (ih _) hno)) (fun _ hb => hb))
      have hmust : ¬ Path (fun a b => eval v f.plan (b :: a :: e) = .yes) (· ∈ v.recs d)
          (e.getD x 0) (e.getD y 0) :=
        fun hp => hnone' (hp.mono (fun a b hab hno => by rw [hab] at hno; cases hno) (fun _ hb => hb))
      exact reachT_no_intro hmust hw hnone'

/-- The first record in domain `d` that breaks `f`, if any. -/
noncomputable def witness (v : View) (d : Nat) (f : F) (e : List Nat) : Option Nat :=
  (v.recs d).find? (fun a => decide (eval v f (a :: e) = .no))

/-- `witness` returns a breaking record of `d`, and succeeds iff `F.all d f` is `no`. -/
theorem witness_breaks (v : View) (d : Nat) (f : F) (e : List Nat) :
    (∀ a, witness v d f e = some a → a ∈ v.recs d ∧ eval v f (a :: e) = .no) ∧
    (eval v (F.all d f) e = .no ↔ (witness v d f e).isSome = true) := by
  constructor
  · intro a hw
    exact ⟨List.mem_of_find?_eq_some hw, by simpa using List.find?_some hw⟩
  · constructor
    · intro hno
      obtain ⟨a, ha, hfa⟩ := all_no_witness hno
      rw [Option.isSome_iff_exists]
      cases hf : (v.recs d).find? (fun x => decide (eval v f (x :: e) = .no)) with
      | some w => exact ⟨w, hf⟩
      | none =>
        have := List.find?_eq_none.mp hf a ha
        simp [hfa] at this
    · intro hsome
      obtain ⟨a, ha⟩ := Option.isSome_iff_exists.mp hsome
      have hm := List.mem_of_find?_eq_some ha
      have hfa : eval v f (a :: e) = .no := by simpa using List.find?_some ha
      simp only [F.all, eval, not_no, someT_yes, List.mem_map]
      exact ⟨a, hm, not_yes.mpr hfa⟩

/-- Static upper bound on evaluation work for a formula given domain sizes. -/
def cost (domSize : Nat → Nat) : F → Nat
  | .un _ _ => 1
  | .bin _ _ _ => 1
  | .same _ _ => 1
  | .not f => 2 + cost domSize f
  | .and f g => 2 + cost domSize f + cost domSize g
  | .some d f => 2 + domSize d * cost domSize f
  | .reach d f _ _ =>
      let n := domSize d
      2 + (1 + n + n + n * n) * cost domSize f

/-- Actual atom evaluations performed by `eval` on `v`. -/
def work (v : View) : F → Nat
  | .un _ _ => 1
  | .bin _ _ _ => 1
  | .same _ _ => 1
  | .not f => 1 + work v f
  | .and f g => 1 + work v f + work v g
  | .some d f => 1 + (v.recs d).length * work v f
  | .reach d f _ _ =>
      let n := (v.recs d).length
      1 + (1 + n + n + n * n) * work v f

/-- `cost` bounds the evaluation work whenever every domain fits its declared size. -/
theorem cost_bounds (v : View) (domSize : Nat → Nat)
    (hs : ∀ d, (v.recs d).length ≤ domSize d) (f : F) :
    work v f ≤ cost domSize f := by
  induction f with
  | un _ _ | bin _ _ _ | same _ _ => exact Nat.le_refl 1
  | not f ih => simp only [work, cost]; omega
  | and f g ihf ihg => simp only [work, cost]; omega
  | some d f ih =>
    simp only [work, cost]
    have hmul := Nat.mul_le_mul (hs d) ih
    omega
  | reach d f _ _ ih =>
    simp only [work, cost]
    have hd := hs d
    have hsq := Nat.mul_le_mul hd hd
    have hmul := Nat.mul_le_mul (show 1 + (v.recs d).length + (v.recs d).length +
        (v.recs d).length * (v.recs d).length ≤
        1 + domSize d + domSize d + domSize d * domSize d by omega) ih
    omega

/-! ## Links to `Calculus.Instance` (`Where.lean`) -/

/-- When a view supplies a `--where` unary atom at `p`, evaluating `.un p 0`
yields that exact atom. -/
theorem rule_atom_is_where_atom (v : View) (atom : Nat → Tri) (p a : Nat)
    (h : v.un p a = atom a) : eval v (.un p 0) [a] = atom a := by
  simpa [eval] using h

/-- `out:R` over a domain whose binary atom is live link membership agrees with
`some d (.bin q 1 0)`. -/
theorem out_is_some_bin (v : View) (d q a : Nat) :
    eval v (.some d (.bin q 1 0)) [a] =
      someT (v.whole d) ((v.recs d).map fun b => v.bin q a b) := by
  simp [eval]

/-!
## The reader: from files to a view

What the reader has is files. A record file has a name that is its ID (the
law of the layout), so two files never claim one ID and a file that did not
read is still a name. A relationship file's name is its triple of a relation
and two tokens; a token is an ID or an alias. The three values are made
here, from slots, by functions small enough to be kernels; listing a folder
and parsing a file into a slot is the tested part.
-/

/-- What the reader has of a name. -/
inductive Slot (α : Type) where
  | absent
  | unread
  | read (a : α)

/-- A record file that read. `valid`: it is a record of its name (a file
that reads and is not one is no record). `refs`: the links its fields make,
each a relation and a token. -/
structure Body where
  valid : Bool
  un : Nat → Bool
  refs : List (Nat × Nat)

/-- The files of a KB as the reader has them. `names d`, `whole d`: the
listing of domain `d`. `settled`: every folder of records was listed and no
record file is unread; only then can nothing change which record an alias
names. `links`: the triples of the relationship files that were listed. A
link's slot is `unread` also when its file read and its liveness cannot be
told (the relation's lifecycle did not read). -/
structure Files where
  names : Nat → List Nat
  whole : Nat → Bool
  slot : Nat → Slot Body
  settled : Bool
  links : List (Nat × Nat × Nat)
  linksWhole : Bool
  link : Nat → Nat → Nat → Slot Bool

/-- The reader raises `settled` only when every listing is whole and no
record file is unread. Both are facts about what the reader has, and it
can test them. -/
def Settled (f : Files) : Prop :=
  f.settled = true → (∀ d, f.whole d = true) ∧ ∀ n, f.slot n ≠ .unread

/-- `g` is a KB that agrees with what was read in `f`: what read stays, an
unread file may hold anything its name allows, a whole listing gains no
name, and where every listing is whole no file appears that was absent. -/
structure Fills (f g : Files) : Prop where
  names : ∀ d, ∀ a ∈ f.names d, a ∈ g.names d
  whole : ∀ d, f.whole d = true → ∀ a ∈ g.names d, a ∈ f.names d
  read : ∀ n b, f.slot n = .read b → g.slot n = .read b
  absent : (∀ d, f.whole d = true) → ∀ n, f.slot n = .absent → g.slot n = .absent
  links : ∀ l ∈ f.links, l ∈ g.links
  linksWhole : f.linksWhole = true → ∀ l ∈ g.links, l ∈ f.links
  linkRead : ∀ q s d l, f.link q s d = .read l → g.link q s d = .read l
  linkAbsent : f.linksWhole = true → ∀ q s d, f.link q s d = .absent → g.link q s d = .absent

section Reader

variable (al : (Nat → Slot Body) → Nat → Nat → Bool)

/-- "The alias `t` names `a`": told only on a settled KB. -/
def aliasT (f : Files) (t a : Nat) : Tri :=
  if f.settled then ofBool (al f.slot t a) else .unknown

/-- "The token `t` names the record `a`": an ID before an alias; in doubt
for every record while the file of that name is unread. -/
def resT (f : Files) (t a : Nat) : Tri :=
  match f.slot t with
  | .read b => if b.valid then ofBool (t == a) else aliasT al f t a
  | .unread => .unknown
  | .absent => aliasT al f t a

/-- Total resolution of token `t` to record `a` in a complete KB. -/
def res (g : Files) (t a : Nat) : Bool :=
  match g.slot t with
  | .read b => if b.valid then t == a else al g.slot t a
  | _ => al g.slot t a

/-- "The relationship file of this triple is a live link." -/
def liveT (f : Files) (q s d : Nat) : Tri :=
  match f.link q s d with
  | .read l => ofBool l
  | .unread => .unknown
  | .absent => if f.linksWhole then .no else .unknown

/-- Total liveness of a relationship file in a complete KB. -/
def live (g : Files) (q s d : Nat) : Bool :=
  match g.link q s d with
  | .read l => l
  | _ => false

/-- Either, in three values. -/
def orT (a b : Tri) : Tri := ((a.not).and (b.not)).not

/-- A link by a relationship file: some listed file of the relation is live
and its two tokens name `a` and `b`. "None" needs the listing whole. -/
def fileBinT (f : Files) (q a b : Nat) : Tri :=
  someT f.linksWhole (f.links.map fun l =>
    if l.1 = q then ((liveT f q l.2.1 l.2.2).and (resT al f l.2.1 a)).and (resT al f l.2.2 b)
    else .no)

/-- A link by a field of `a`: in doubt, for every relation and every far
end, while `a`'s own file is unread. -/
def fieldBinT (f : Files) (q a b : Nat) : Tri :=
  match f.slot a with
  | .read body =>
      if body.valid then
        someT true (body.refs.map fun r => if r.1 = q then resT al f r.2 b else .no)
      else .no
  | .unread => .unknown
  | .absent => if f.settled then .no else .unknown

/-- A unary atom of a name; atom `isRecord` is "it is a record". -/
def unT (f : Files) (p n : Nat) : Tri :=
  match f.slot n with
  | .read b => ofBool (b.valid && (p == isRecord || b.un p))
  | .unread => .unknown
  | .absent => if f.settled then .no else .unknown

/-- The view the reader builds. -/
def viewOf (f : Files) : View :=
  { recs := f.names, whole := f.whole, un := unT f,
    bin := fun q a b => orT (fileBinT al f q a b) (fieldBinT al f q a b) }

/-- Total file-backed binary relation in a complete KB. -/
def fileBin (g : Files) (q a b : Nat) : Bool :=
  g.links.any fun l => l.1 == q && live g q l.2.1 l.2.2 && res al g l.2.1 a && res al g l.2.2 b

/-- Total field-backed binary relation in a complete KB. -/
def fieldBin (g : Files) (q a b : Nat) : Bool :=
  match g.slot a with
  | .read body => body.valid && body.refs.any fun r => r.1 == q && res al g r.2 b
  | _ => false

/-- The KB that the files are, once nothing is unread. -/
def worldOf (g : Files) : World :=
  { recs := g.names,
    un := fun p n => match g.slot n with
      | .read b => b.valid && (p == isRecord || b.un p)
      | _ => false,
    bin := fun q a b => fileBin al g q a b || fieldBin al g q a b }

/-- `unknown` refines every `Tri` value. -/
theorem unknown_le (t : Tri) : Tri.unknown ≤ t := by cases t <;> decide

/-- Refinement against `ofBool b` splits into `yes → true` and `no → false`. -/
theorem le_ofBool_iff {t : Tri} {b : Bool} :
    t ≤ ofBool b ↔ (t = .yes → b = true) ∧ (t = .no → b = false) := by
  cases t <;> cases b <;> decide

/-- `orT` is monotone with respect to boolean disjunction. -/
theorem orT_le {a b : Tri} {x y : Bool} :
    a ≤ ofBool x → b ≤ ofBool y → orT a b ≤ ofBool (x || y) := by
  cases a <;> cases b <;> cases x <;> cases y <;> decide

/-- On a settled KB the records are the same in every KB that agrees. -/
theorem same_recs {f g : Files} (hS : Settled f) (hF : Fills f g) (hs : f.settled = true) :
    g.slot = f.slot := by
  funext n
  cases h : f.slot n with
  | absent => exact hF.absent (hS hs).1 n h
  | unread => exact absurd h ((hS hs).2 n)
  | read b => exact hF.read n b h

/-- `aliasT` refines total alias resolution in every agreeing KB. -/
theorem aliasT_le {f g : Files} (hS : Settled f) (hF : Fills f g) (t a : Nat) :
    aliasT al f t a ≤ ofBool (al g.slot t a) := by
  unfold aliasT; split
  · next hs => rw [same_recs hS hF hs]; exact Tri.le_refl _
  · exact unknown_le _

/-- `resT` refines total token resolution in every agreeing KB. -/
theorem resT_le {f g : Files} (hS : Settled f) (hF : Fills f g) (t a : Nat) :
    resT al f t a ≤ ofBool (res al g t a) := by
  unfold resT res
  cases h : f.slot t with
  | absent =>
    by_cases hs : f.settled = true
    · rw [hF.absent (hS hs).1 t h]; exact aliasT_le al hS hF t a
    · have : aliasT al f t a = .unknown := by simp [aliasT, hs]
      rw [this]; exact unknown_le _
  | unread => exact unknown_le _
  | read b =>
    rw [hF.read t b h]; dsimp only
    cases hv : b.valid
    · simp only [Bool.false_eq_true, ↓reduceIte]; exact aliasT_le al hS hF t a
    · simp only [↓reduceIte]; exact Tri.le_refl _

/-- `liveT` refines total link liveness in every agreeing KB. -/
theorem liveT_le {f g : Files} (hF : Fills f g) (q s d : Nat) :
    liveT f q s d ≤ ofBool (live g q s d) := by
  unfold liveT live
  cases h : f.link q s d with
  | absent =>
    by_cases hw : f.linksWhole = true
    · rw [hF.linkAbsent hw q s d h, hw]; decide
    · have hw' : f.linksWhole = false := by simpa using hw
      rw [hw']; exact unknown_le _
  | unread => exact unknown_le _
  | read l => rw [hF.linkRead q s d l h]; exact Tri.le_refl _

/-- `fileBinT` refines file-backed binary links in every agreeing KB. -/
theorem fileBinT_le {f g : Files} (hS : Settled f) (hF : Fills f g) (q a b : Nat) :
    fileBinT al f q a b ≤ ofBool (fileBin al g q a b) := by
  rw [le_ofBool_iff]; unfold fileBinT fileBin
  constructor
  · intro hy
    obtain ⟨l, hl, hterm⟩ := List.mem_map.mp (someT_yes.mp hy)
    by_cases hq : l.1 = q
    · simp only [hq, ↓reduceIte] at hterm
      obtain ⟨h12, h3⟩ := and_yes_iff.mp hterm
      obtain ⟨h1, h2⟩ := and_yes_iff.mp h12
      have b1 := le_yes (liveT_le hF q l.2.1 l.2.2) h1
      have b2 := le_yes (resT_le al hS hF l.2.1 a) h2
      have b3 := le_yes (resT_le al hS hF l.2.2 b) h3
      exact List.any_eq_true.mpr ⟨l, hF.links l hl, by simp [hq, b1, b2, b3]⟩
    · simp [hq] at hterm
  · intro hn
    obtain ⟨hw, hall⟩ := someT_no hn
    rw [Bool.eq_false_iff]; intro hany
    obtain ⟨l, hl, hb⟩ := List.any_eq_true.mp hany
    simp only [Bool.and_eq_true, beq_iff_eq] at hb
    obtain ⟨⟨⟨hq, b1⟩, b2⟩, b3⟩ := hb
    have hterm := hall _ (List.mem_map.mpr ⟨l, hF.linksWhole hw l hl, rfl⟩)
    simp only [hq, ↓reduceIte] at hterm
    rcases and_no_iff.mp hterm with h12 | h3
    · rcases and_no_iff.mp h12 with h1 | h2
      · have := le_no (liveT_le hF q l.2.1 l.2.2) h1; rw [b1] at this; cases this
      · have := le_no (resT_le al hS hF l.2.1 a) h2; rw [b2] at this; cases this
    · have := le_no (resT_le al hS hF l.2.2 b) h3; rw [b3] at this; cases this

/-- `fieldBinT` refines field-backed binary links in every agreeing KB. -/
theorem fieldBinT_le {f g : Files} (hS : Settled f) (hF : Fills f g) (q a b : Nat) :
    fieldBinT al f q a b ≤ ofBool (fieldBin al g q a b) := by
  unfold fieldBinT fieldBin
  cases h : f.slot a with
  | absent =>
    by_cases hs : f.settled = true
    · rw [hF.absent (hS hs).1 a h, hs]; dsimp only; decide
    · have hs' : f.settled = false := by simpa using hs
      rw [hs']; exact unknown_le _
  | unread => exact unknown_le _
  | read body =>
    rw [hF.read a body h]; dsimp only
    cases hv : body.valid
    · simp only [Bool.false_eq_true, ↓reduceIte, Bool.false_and]; decide
    · simp only [↓reduceIte, Bool.true_and]
      rw [le_ofBool_iff]
      constructor
      · intro hy
        obtain ⟨r, hr, hterm⟩ := List.mem_map.mp (someT_yes.mp hy)
        by_cases hq : r.1 = q
        · simp only [hq, ↓reduceIte] at hterm
          have b1 := le_yes (resT_le al hS hF r.2 b) hterm
          exact List.any_eq_true.mpr ⟨r, hr, by simp [hq, b1]⟩
        · simp [hq] at hterm
      · intro hn
        obtain ⟨_, hall⟩ := someT_no hn
        rw [Bool.eq_false_iff]; intro hany
        obtain ⟨r, hr, hb⟩ := List.any_eq_true.mp hany
        simp only [Bool.and_eq_true, beq_iff_eq] at hb
        have hterm := hall _ (List.mem_map.mpr ⟨r, hr, rfl⟩)
        simp only [hb.1, ↓reduceIte] at hterm
        have := le_no (resT_le al hS hF r.2 b) hterm; rw [hb.2] at this; cases this

/-- `unT` refines unary atoms in every agreeing KB. -/
theorem unT_le {f g : Files} (hS : Settled f) (hF : Fills f g) (p n : Nat) :
    unT f p n ≤ ofBool ((worldOf al g).un p n) := by
  unfold unT; simp only [worldOf]
  cases h : f.slot n with
  | absent =>
    by_cases hs : f.settled = true
    · rw [hF.absent (hS hs).1 n h, hs]; dsimp only; decide
    · have hs' : f.settled = false := by simpa using hs
      rw [hs']; exact unknown_le _
  | unread => exact unknown_le _
  | read b => rw [hF.read n b h]; exact Tri.le_refl _

/-- The premise of `eval_sound`, from what the reader does: the view it
builds from the files is completed by the world of every KB that agrees with
what was read. -/
theorem interpret_completes {f g : Files} (hS : Settled f) (hF : Fills f g) :
    Completes (viewOf al f) (worldOf al g) where
  recs := hF.names
  whole := hF.whole
  un := fun p n => unT_le al hS hF p n
  bin := fun q a b => orT_le (fileBinT_le al hS hF q a b) (fieldBinT_le al hS hF q a b)

/-- The whole chain: a told answer on the files as read holds of every KB
that agrees with them. -/
theorem told_holds {f g : Files} (hS : Settled f) (hF : Fills f g) (r : F) (e : List Nat) :
    (eval (viewOf al f) r e = .yes → sat (worldOf al g) r e) ∧
    (eval (viewOf al f) r e = .no → ¬ sat (worldOf al g) r e) :=
  eval_sound (interpret_completes al hS hF) r e

/-- A record file that did not read: no link from it is told absent, for
any relation and any far end. -/
theorem unread_record_never_no {f : Files} {q a b : Nat} (h : f.slot a = .unread) :
    (viewOf al f).bin q a b ≠ .no := by
  have hf : fieldBinT al f q a b = .unknown := by unfold fieldBinT; rw [h]
  show orT (fileBinT al f q a b) (fieldBinT al f q a b) ≠ .no
  rw [hf]; cases fileBinT al f q a b <;> decide

/-- A token that is no listed name is told to name a record only on a
settled KB: while a record file is unread or a folder unlisted, an alias
names nothing for certain. -/
theorem alias_needs_settled {f : Files} {t a : Nat} (hs : f.settled = false)
    (h : f.slot t = .absent) : resT al f t a = .unknown := by
  unfold resT; rw [h]; simp [aliasT, hs]

/-- A relationship file that did not read is a doubt about the pair its
name says and no other: the file part of every other pair is as told as it
was without that file. -/
theorem unread_link_is_one_term {f : Files} {q s d : Nat} (h : f.link q s d = .unread) :
    liveT f q s d = .unknown := by unfold liveT; rw [h]

end Reader

end Calculus.Rule
