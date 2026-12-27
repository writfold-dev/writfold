import Calculus.Word
import Calculus.Query
/-!
# A rule over the records, on a KB that was partly read (law Q; a design draft)

RFC 2026-12-26-rules-over-records. A draft kept beside the RFC and not under
`proofs/`: it is in no import list, no kernel is linked to it and
`laws/laws.toml` has no row for it. Lean 4 checks it against the calculus of
`main` (copy it to `proofs/Calculus/Rule.lean`, build `Calculus`, then
`lake env lean Calculus/Rule.lean`): no error, no `sorry`, and the axioms of
its theorems are Lean's standard three. `mutants.py` beside it changes one
line of a definition at a time and expects Lean to refuse each. What is open
is listed at the end.

A rule is a formula of relational logic with one closure, the logic of
Alloy's kernel, said of one finite KB instead of searched for within a
bound. The KB is a `View`: for each domain (a family of records, or a union
of families) the names that were listed and whether that list is whole, and
what each atom says in three values. A `World` is a KB with nothing unread.
A world completes a view when it has the view's names, no other name where
a list is whole, and gives every atom the view decided the same answer.

Two parts.

**The rule** (`eval`), over any view:

* `eval_sound`: a `yes` holds in every world that completes the view, and
  a `no` fails in every one. Nothing is said of `unknown`: the evaluation
  may leave a rule undecided that every completion agrees on (`lost_certain`).
* `eval_whole`: on a whole view no rule is undecided.
* `hiding_never_flips`: a view that knows less answers the same or `unknown`.
* `all_no_witness`, `cycle_is_witness`: a broken rule names a record.
* `guarded_some_candidates`, `hoist_refines`: a quantifier with a guard may
  run over the records its guard does not rule out and says the same; a
  condition about the outer record alone may be judged before the loop.
* `avoid_sat`: "reaches, with no inner record of this kind" is a path whose
  inner records are not of the kind, also when the start is of the kind.

**The reader** (`viewOf`), from files to a view:

* `interpret_completes`: the view built from the files is completed by the
  world of every KB that agrees with what was read. This is the premise of
  `eval_sound`, proved from what the reader does and not assumed.

Every quantifier ranges over the names of a domain, so no formula needs a
safety or a stratification check, and the only fixed point is the closure.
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
  deriving Repr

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

theorem le_yes {t : Tri} {b : Bool} (h : t ≤ ofBool b) (ht : t = .yes) : b = true := by
  subst ht; cases b
  · exact absurd h (by decide)
  · rfl

theorem le_no {t : Tri} {b : Bool} (h : t ≤ ofBool b) (ht : t = .no) : b = false := by
  subst ht; cases b
  · rfl
  · exact absurd h (by decide)

theorem not_yes {t : Tri} : t.not = .yes ↔ t = .no := by cases t <;> simp [Tri.not]
theorem not_no {t : Tri} : t.not = .no ↔ t = .yes := by cases t <;> simp [Tri.not]

theorem and_yes_iff {a b : Tri} : a.and b = .yes ↔ a = .yes ∧ b = .yes := by
  cases a <;> cases b <;> simp [Tri.and]

theorem and_no_iff {a b : Tri} : a.and b = .no ↔ a = .no ∨ b = .no := by
  cases a <;> cases b <;> simp [Tri.and]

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

theorem someT_no_intro {ts : List Tri} (h : ∀ t ∈ ts, t = .no) : someT true ts = .no := by
  unfold someT
  have hy : Tri.yes ∉ ts := fun hm => by cases h _ hm
  have ha : ts.all (· == .no) = true := by
    simp only [List.all_eq_true, beq_iff_eq]; exact h
  simp [hy, ha]

theorem reachT_yes {N : List Nat} {wh : Bool} {r : Nat → Nat → Tri} {x y : Nat}
    (h : reachT N wh r x y = .yes) : Path (fun a b => r a b = .yes) (· ∈ N) x y := by
  unfold reachT at h; split at h
  · assumption
  · split at h <;> cases h

theorem reachT_no {N : List Nat} {wh : Bool} {r : Nat → Nat → Tri} {x y : Nat}
    (h : reachT N wh r x y = .no) :
    wh = true ∧ ¬ Path (fun a b => r a b ≠ .no) (· ∈ N) x y := by
  unfold reachT at h; split at h
  · cases h
  · split at h
    · assumption
    · cases h

theorem reachT_yes_intro {N : List Nat} {wh : Bool} {r : Nat → Nat → Tri} {x y : Nat}
    (hp : Path (fun a b => r a b = .yes) (· ∈ N) x y) : reachT N wh r x y = .yes := by
  unfold reachT; simp only [hp, ↓reduceIte]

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

theorem le_yes' {a b : Tri} (h : a ≤ b) (ha : a = .yes) : b = .yes := by
  subst ha; revert h; cases b <;> decide

theorem le_no' {a b : Tri} (h : a ≤ b) (ha : a = .no) : b = .no := by
  subst ha; revert h; cases b <;> decide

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

theorem tri_ext {a b : Tri} (hy : a = .yes ↔ b = .yes) (hn : a = .no ↔ b = .no) : a = b := by
  cases a <;> cases b <;> simp_all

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

theorem Path.first {E : Nat → Nat → Prop} {N : Nat → Prop} {a c : Nat} (h : Path E N a c) :
    ∃ b, E a b := by
  cases h with
  | one h => exact ⟨_, h⟩
  | cons h _ _ => exact ⟨_, h⟩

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

theorem avoid_bwd {E : Nat → Nat → Prop} {N G : Nat → Prop} {x : Nat} :
    ∀ {a c : Nat}, Path E (fun b => N b ∧ ¬ G b) a c → (¬ G a ∨ a = x) →
      Path (fun a b => E a b ∧ (¬ G a ∨ a = x)) N a c := by
  intro a c hp
  induction hp with
  | one h => intro ha; exact .one ⟨h, ha⟩
  | cons h hb _ ih => intro ha; exact .cons ⟨h, ha⟩ hb.1 (ih (Or.inl hb.2))

/-- A path from `x` whose inner records are no `G` is a path over the links
whose source is no `G` or is `x` itself. The start may be a `G`: it is not an
inner record. (A link "whose source is no `G`" alone would lose the first hop
of a start that is one.) -/
theorem avoid_paths {E : Nat → Nat → Prop} {N G : Nat → Prop} {x y : Nat} :
    Path (fun a b => E a b ∧ (¬ G a ∨ a = x)) N x y ↔ Path E (fun b => N b ∧ ¬ G b) x y :=
  ⟨fun h => by rcases avoid_fwd h with h | h <;> exact h, fun h => avoid_bwd h (Or.inr rfl)⟩

/-- `x` reaches `y` over `E` with no inner record for which the unary atom
`g` holds. -/
def F.avoid (d : Nat) (E : F) (g : Nat) (x y : Nat) : F :=
  .reach d (.and E (F.or (.not (.un g 1)) (.same 1 (x + 2)))) x y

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

-- Which record an alias names, given every record: any function of the
-- records. The reader calls it only on a settled KB.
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

def fileBin (g : Files) (q a b : Nat) : Bool :=
  g.links.any fun l => l.1 == q && live g q l.2.1 l.2.2 && res al g l.2.1 a && res al g l.2.2 b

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

theorem unknown_le (t : Tri) : Tri.unknown ≤ t := by cases t <;> decide

theorem le_ofBool_iff {t : Tri} {b : Bool} :
    t ≤ ofBool b ↔ (t = .yes → b = true) ∧ (t = .no → b = false) := by
  cases t <;> cases b <;> decide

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

theorem aliasT_le {f g : Files} (hS : Settled f) (hF : Fills f g) (t a : Nat) :
    aliasT al f t a ≤ ofBool (al g.slot t a) := by
  unfold aliasT; split
  · next hs => rw [same_recs hS hF hs]; exact Tri.le_refl _
  · exact unknown_le _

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
what was read. With `eval_sound`: a rule's `yes` or `no` on the files as
they were read is its answer on the KB, whatever the unread files hold. -/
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

/-!
## Open

* No kernel: `rule::eval` in `crates/writfold-core` is not written. `reachT`
  is stated with a path and is not computed here; the kernel computes it by
  a search with fuel, from one start or back from a set of ends, and owes
  `reach_computes` (its answer is `reachT`'s when the fuel is the number of
  names) and its totality.
* The reader's functions (`resT`, `liveT`, `fileBinT`, `fieldBinT`, `unT`)
  are a model here; as kernels they are owed with a link to these. That the
  slots are what the files are (a listing, a parse, a name that is an ID or
  a triple) is tested, not proved.
* `al` is any function of the records. That the alias index of a settled
  KB is one is owed by the law for records under unread files (#1660).
* A field's link is live while its record reads; a relationship file of the
  same triple does not close it here. If it shall, `fieldBinT` reads that
  file's slot too and `Fills` is unchanged.
* `fieldBinT` puts the row of an unread record in doubt for every relation.
  Narrowing it to the relations a declared `ref` field can make needs the
  vocabulary in the model.
* The link to `Calculus.Instance`: that `un` and `bin` are `Where.lean`'s
  atoms, so that a rule and `find --where` read one record alike; `out:` and
  `in:` in a rule elaborate to `some` over `bin`, never to a second atom.
* Counting (`lone`, `one`) is written with `same`; that the kernel's count
  is that formula's answer (`lone_is_counted`) is not proved.
* The evaluation is not complete for certain answers (`lost_certain`); when
  it is (a rule that uses each doubt once) is not proved.
-/

end Calculus.Rule
