import Calculus.Word
import Calculus.Query
/-!
# A rule over the records, on a KB that was partly read (law Q; a design draft)

RFC 2026-12-26-rules-over-records. A draft kept beside the RFC and not under
`proofs/`: it is in no import list, no kernel is linked to it and
`laws/laws.toml` has no row for it. Lean 4 checks it against the calculus of
`main` (copy it to `proofs/Calculus/Rule.lean`, build `Calculus`, then
`lake env lean Calculus/Rule.lean`): no error, no `sorry`, and the axioms of
its theorems are Lean's standard three. What is open is listed at the end.

A rule is a formula of relational logic with one closure, the logic of
Alloy's kernel, said of one finite KB instead of searched for within a
bound. The KB is a `View`: the records that read, what each atom says of
them in three values, and whether the list of records is whole. A `World`
is a KB with nothing unread. A world completes a view when it has the
view's records, no other record where the view is whole, and gives every
atom the view decided the same answer.

Four laws, each proved here:

* `eval_sound`: a `yes` holds in every world that completes the view, and
  a `no` fails in every one. Nothing is said of `unknown`: the evaluation
  may leave a rule undecided that every completion agrees on (`lost_certain`).
* `eval_whole`: on a whole view no rule is undecided.
* `hiding_never_flips`: a view that knows less answers the same or `unknown`.
* `all_no_witness`, `cycle_is_witness`: a broken rule names a record.

Every quantifier ranges over the records of the view, so no formula needs a
safety or a stratification check, and the only fixed point is the closure.
-/
namespace Calculus.Rule

/-- A boolean as a told answer. -/
def ofBool (b : Bool) : Tri := if b then .yes else .no

/-- A KB as it was read. `un p a`: what the unary atom `p` (a kind, a
state, a field against a literal) says of record `a`. `bin q a b`: what the
binary atom `q` (a live link of a relation, a field of `a` equal to a field
of `b`) says of the pair. `whole`: the list of records has no remainder. A
file that did not read and whose name gives its record or its ends is a
record or a pair with `unknown` atoms, and leaves `whole` up. -/
structure View where
  recs : List Nat
  whole : Bool
  un : Nat → Nat → Tri
  bin : Nat → Nat → Nat → Tri

/-- A KB with nothing unread. -/
structure World where
  recs : List Nat
  un : Nat → Nat → Bool
  bin : Nat → Nat → Nat → Bool

/-- A formula. Variables are positions in the environment, the innermost
quantifier first. `all`, `or` and `implies` are written with these. -/
inductive F where
  | un (p x : Nat)
  | bin (q x y : Nat)
  | same (x y : Nat)
  | not (f : F)
  | and (f g : F)
  | some (f : F)
  | reach (f : F) (x y : Nat)
  deriving Repr

/-- Every record: no record fails. -/
def F.all (f : F) : F := .not (.some (.not f))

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
noncomputable def reachT (v : View) (r : Nat → Nat → Tri) (x y : Nat) : Tri :=
  if Path (fun a b => r a b = .yes) (· ∈ v.recs) x y then .yes
  else if v.whole = true ∧ ¬ Path (fun a b => r a b ≠ .no) (· ∈ v.recs) x y then .no
  else .unknown

/-- What a rule says of a view. -/
noncomputable def eval (v : View) : F → List Nat → Tri
  | .un p x, e => v.un p (e.getD x 0)
  | .bin q x y, e => v.bin q (e.getD x 0) (e.getD y 0)
  | .same x y, e => ofBool (e.getD x 0 == e.getD y 0)
  | .not f, e => (eval v f e).not
  | .and f g, e => (eval v f e).and (eval v g e)
  | .some f, e => someT v.whole (v.recs.map fun a => eval v f (a :: e))
  | .reach f x y, e => reachT v (fun a b => eval v f (b :: a :: e)) (e.getD x 0) (e.getD y 0)

/-- What a rule says of a world: two values, the usual meaning. -/
def sat (w : World) : F → List Nat → Prop
  | .un p x, e => w.un p (e.getD x 0) = true
  | .bin q x y, e => w.bin q (e.getD x 0) (e.getD y 0) = true
  | .same x y, e => e.getD x 0 = e.getD y 0
  | .not f, e => ¬ sat w f e
  | .and f g, e => sat w f e ∧ sat w g e
  | .some f, e => ∃ a ∈ w.recs, sat w f (a :: e)
  | .reach f x y, e =>
      Path (fun a b => sat w f (b :: a :: e)) (· ∈ w.recs) (e.getD x 0) (e.getD y 0)

/-- A world completes a view: the view's records are in it, a whole view
has no other, and each told atom is the world's. -/
structure Completes (v : View) (w : World) : Prop where
  recs : ∀ a ∈ v.recs, a ∈ w.recs
  whole : v.whole = true → ∀ a ∈ w.recs, a ∈ v.recs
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

theorem reachT_yes {v : View} {r : Nat → Nat → Tri} {x y : Nat} (h : reachT v r x y = .yes) :
    Path (fun a b => r a b = .yes) (· ∈ v.recs) x y := by
  unfold reachT at h; split at h
  · assumption
  · split at h <;> cases h

theorem reachT_no {v : View} {r : Nat → Nat → Tri} {x y : Nat} (h : reachT v r x y = .no) :
    v.whole = true ∧ ¬ Path (fun a b => r a b ≠ .no) (· ∈ v.recs) x y := by
  unfold reachT at h; split at h
  · cases h
  · split at h
    · assumption
    · cases h

theorem reachT_yes_intro {v : View} {r : Nat → Nat → Tri} {x y : Nat}
    (hp : Path (fun a b => r a b = .yes) (· ∈ v.recs) x y) : reachT v r x y = .yes := by
  unfold reachT; simp only [hp, ↓reduceIte]

theorem reachT_no_intro {v : View} {r : Nat → Nat → Tri} {x y : Nat}
    (hm : ¬ Path (fun a b => r a b = .yes) (· ∈ v.recs) x y) (hw : v.whole = true)
    (hn : ¬ Path (fun a b => r a b ≠ .no) (· ∈ v.recs) x y) : reachT v r x y = .no := by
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
  | some f ih =>
    intro e; simp only [eval, sat]
    constructor
    · intro hy
      obtain ⟨a, ha, hya⟩ := List.mem_map.mp (someT_yes.mp hy)
      exact ⟨a, h.recs a ha, (ih _).1 hya⟩
    · intro hn ⟨a, ha, hs⟩
      obtain ⟨hw, hall⟩ := someT_no hn
      exact (ih _).2 (hall _ (List.mem_map.mpr ⟨a, h.whole hw a ha, rfl⟩)) hs
  | reach f x y ih =>
    intro e; simp only [eval, sat]
    constructor
    · intro hy
      exact (reachT_yes hy).mono (fun a b hab => (ih _).1 hab) (fun b hb => h.recs b hb)
    · intro hn hp
      obtain ⟨hw, hnone⟩ := reachT_no hn
      exact hnone (hp.mono (fun a b hab hno => (ih _).2 hno hab) (fun b hb => h.whole hw b hb))

/-- Law 3.5 for a rule: only `yes` admits, so a rule that could not be
decided never lets a change through. -/
theorem unknown_never_admits (v : View) (f : F) (e : List Nat) (h : eval v f e = .unknown) :
    (eval v f e).admits = false := by rw [h]; rfl

/-! ## Hiding never flips -/

/-- `h` is `v` with something unread: fewer records, a list that is whole
only where `v`'s is and is then the same list, and atoms that say the same
or `unknown`. -/
structure Hides (h v : View) : Prop where
  recs : ∀ a ∈ h.recs, a ∈ v.recs
  whole : h.whole = true → v.whole = true ∧ h.recs = v.recs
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
  | some f ih =>
    intro e; simp only [eval]
    apply le_of_told
    · intro hy
      obtain ⟨a, ha, hya⟩ := List.mem_map.mp (someT_yes.mp hy)
      exact someT_yes.mpr (List.mem_map.mpr ⟨a, hh.recs a ha, le_yes' (ih _) hya⟩)
    · intro hn
      obtain ⟨hw, hall⟩ := someT_no hn
      obtain ⟨hvw, hrecs⟩ := hh.whole hw
      rw [hvw]; apply someT_no_intro
      intro t ht
      obtain ⟨a, ha, rfl⟩ := List.mem_map.mp ht
      exact le_no' (ih _) (hall _ (List.mem_map.mpr ⟨a, hrecs ▸ ha, rfl⟩))
  | reach f x y ih =>
    intro e; simp only [eval]
    apply le_of_told
    · intro hy
      exact reachT_yes_intro ((reachT_yes hy).mono (fun a b hab => le_yes' (ih _) hab)
        (fun b hb => hh.recs b hb))
    · intro hn
      obtain ⟨hw, hnone⟩ := reachT_no hn
      obtain ⟨hvw, hrecs⟩ := hh.whole hw
      have hnone' : ¬ Path (fun a b => eval v f (b :: a :: e) ≠ .no) (· ∈ v.recs)
          (e.getD x 0) (e.getD y 0) :=
        fun hp => hnone (hp.mono (fun a b hab hno => hab (le_no' (ih _) hno))
          (fun b hb => hrecs ▸ hb))
      have hmust : ¬ Path (fun a b => eval v f (b :: a :: e) = .yes) (· ∈ v.recs)
          (e.getD x 0) (e.getD y 0) :=
        fun hp => hnone' (hp.mono (fun a b hab hno => by rw [hab] at hno; cases hno) (fun _ hb => hb))
      exact reachT_no_intro hmust hvw hnone'

/-! ## A whole view is decided -/

/-- Nothing unread: the list of records is whole and every atom is told. -/
structure Whole (v : View) : Prop where
  whole : v.whole = true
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
  | some f ih =>
    intro e; simp only [eval, hw.whole]
    apply someT_whole
    intro t ht
    obtain ⟨a, _, rfl⟩ := List.mem_map.mp ht
    exact ih _
  | reach f x y ih =>
    intro e; simp only [eval]
    by_cases hp : Path (fun a b => eval v f (b :: a :: e) = .yes) (· ∈ v.recs)
        (e.getD x 0) (e.getD y 0)
    · rw [reachT_yes_intro hp]; exact fun h => by cases h
    · have hmay : ¬ Path (fun a b => eval v f (b :: a :: e) ≠ .no) (· ∈ v.recs)
          (e.getD x 0) (e.getD y 0) :=
        fun h => hp (h.mono (fun a b hab => by
          have := ih (b :: a :: e)
          cases hb : eval v f (b :: a :: e) <;> simp_all) (fun _ hb => hb))
      rw [reachT_no_intro hp hw.whole hmay]; exact fun h => by cases h

/-! ## What a broken rule names -/

/-- A rule over every record that is broken names a record that breaks it. -/
theorem all_no_witness {v : View} {f : F} {e : List Nat} (h : eval v (F.all f) e = .no) :
    ∃ a ∈ v.recs, eval v f (a :: e) = .no := by
  simp only [F.all, eval, not_no] at h
  obtain ⟨t, ht, hy⟩ := List.mem_map.mp (someT_yes.mp h)
  exact ⟨t, ht, not_yes.mp hy⟩

/-- A rule over every record holds only of a whole list, and of each. -/
theorem all_yes_whole {v : View} {f : F} {e : List Nat} (h : eval v (F.all f) e = .yes) :
    v.whole = true ∧ ∀ a ∈ v.recs, eval v f (a :: e) = .yes := by
  simp only [F.all, eval, not_yes] at h
  obtain ⟨hw, hall⟩ := someT_no h
  exact ⟨hw, fun a ha => not_no.mp (hall _ (List.mem_map.mpr ⟨a, ha, rfl⟩))⟩

/-- A relation with no cycle: no record reaches itself. -/
def acyclic (q : Nat) : F := F.all (.not (.reach (.bin q 1 0) 0 0))

/-- A relation that is said to have a cycle has one, over links that are
certainly there, and it starts at a record that read. -/
theorem cycle_is_witness {v : View} {q : Nat} {e : List Nat} (h : eval v (acyclic q) e = .no) :
    ∃ a ∈ v.recs, Path (fun x y => v.bin q x y = .yes) (· ∈ v.recs) a a := by
  obtain ⟨a, ha, hn⟩ := all_no_witness h
  simp only [eval, not_no] at hn
  have hp := reachT_yes hn
  exact ⟨a, ha, by simpa [eval] using hp⟩

/-- "No cycle" is said only when the list of records is whole. -/
theorem acyclic_needs_whole {v : View} {q : Nat} {e : List Nat} (h : eval v (acyclic q) e = .yes) :
    v.whole = true := (all_yes_whole h).1

/-! ## What the evaluation does not do -/

/-- One record, one atom in doubt. -/
def doubt : View := { recs := [0], whole := true, un := fun _ _ => .unknown, bin := fun _ _ _ => .no }

/-- A rule every completion agrees on, left undecided: "it is so or it is
not" of an atom in doubt. The evaluation is sound and not complete; a rule
that uses one doubt twice can lose a certain answer. -/
theorem lost_certain : eval doubt (F.or (.un 0 0) (.not (.un 0 0))) [0] = .unknown ∧
    ∀ w : World, sat w (F.or (.un 0 0) (.not (.un 0 0))) [0] := by
  refine ⟨by simp [eval, F.or, doubt, Tri.not, Tri.and], fun w => ?_⟩
  simp only [F.or, sat]
  intro ⟨h1, h2⟩; exact h2 h1

/-! ## Planted mistakes: each breaks the law named -/

/-- "Not found" read as absent: a doubt negated to a yes. -/
def notBad : Tri → Tri
  | .yes => .no
  | _ => .yes

theorem notBad_breaks : ¬ ∀ t, notBad t = .unknown ↔ t = .unknown := by
  intro h; have := (h .unknown).mpr rfl; cases this

/-- "None" said of a list that is not whole. -/
def someBad (_whole : Bool) (ts : List Tri) : Tri :=
  if .yes ∈ ts then .yes else if ts.all (· == .no) then .no else .unknown

theorem someBad_breaks : ¬ ∀ w ts, someBad w ts = .no → w = true := by
  intro h; have := h false [] (by decide); cases this

/-- A doubt among the records read as a "no": the rule over every record
then holds of a record it could not judge. -/
def someLoose (whole : Bool) (ts : List Tri) : Tri :=
  if .yes ∈ ts then .yes else if whole then .no else .unknown

theorem someLoose_breaks : ¬ ∀ ts, someLoose true ts = .no → ∀ t ∈ ts, t = .no := by
  intro h; have := h [.unknown] (by decide) .unknown (by simp); cases this

open Classical in
/-- "No path" told from the links that are certain, with the links in doubt
left out. -/
noncomputable def reachBad (v : View) (q x y : Nat) : Tri :=
  if Path (fun a b => v.bin q a b = .yes) (· ∈ v.recs) x y then .yes
  else if v.whole = true then .no else .unknown

/-- Two records and one link in doubt between them. -/
def doubtLink : View :=
  { recs := [0, 1], whole := true, un := fun _ _ => .no,
    bin := fun _ a b => if a = 0 ∧ b = 1 then .unknown else .no }

theorem reachBad_breaks : reachBad doubtLink 0 0 1 = .no ∧
    Path (fun a b => doubtLink.bin 0 a b ≠ .no) (· ∈ doubtLink.recs) 0 1 := by
  refine ⟨?_, .one (by simp [doubtLink])⟩
  have hnone : ¬ Path (fun a b => doubtLink.bin 0 a b = .yes) (· ∈ doubtLink.recs) 0 1 := by
    intro hp
    cases hp with
    | one h => simp [doubtLink] at h
    | cons h _ _ => simp only [doubtLink] at h; split at h <;> cases h
  unfold reachBad; simp only [hnone, ↓reduceIte]; simp [doubtLink]

/-!
## Open

* No kernel: `rule::eval` in `crates/writfold-core` is not written. `reachT`
  is stated with a path and is not computed here; the kernel computes it by
  a search with fuel and owes `reach_computes` (its answer is `reachT`'s when
  the fuel is the number of records) and its totality.
* `View` is given, not built: that the reader's view of a KB is completed by
  every KB that agrees with what was read (`interpret_completes`), and that
  an unread file whose name gives its ends is one pair in doubt and no more
  (`named_file_bounds_doubt`), are stated in the RFC and not here.
* The link to `Calculus.Instance`: that `un` and `bin` are `Where.lean`'s
  atoms (`outAtom`, `hasAtom`, `Query.holds`), so that a rule and
  `find --where` read one record alike.
* The closure is of a formula with two free variables, so "not through a
  gateway" is the closure of "a link whose source is no gateway". Its cost in
  the kernel is one search per start record; the bound is in the RFC.
* Counting (`lone`, `one`) is written with `same` and is not proved equal to
  `Counted.counted`.
* The evaluation is not complete for certain answers (`lost_certain`); when
  it is (a rule that uses each doubt once) is not proved.
-/

end Calculus.Rule
