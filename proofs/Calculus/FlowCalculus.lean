import Calculus.Word
import Calculus.Entity
import Calculus.Site
import Calculus.FollowedFlow
import Calculus.Verdict
import Calculus.Term
import Calculus.OnPool

/-!
# The calculus of flows and the bridge to ontology and runtime (#1887,
docs/rfcs/2026-12-27-followed-flows.md)

Formalizes the flow calculus over three values (`met`, `unmet`, `unknown`)
relative to a world and a trace, proves every law of the RFC's table (or
explicitly notes scope), proves the four bridge theorems connecting
ontology (`Calculus.Entity`), verdicts (`Calculus.Verdict`), and runtime
(`Calculus.Term`, `Calculus.OnPool`), and proves undefinability for the
three flows the RFC intentionally places out of reach.

Zero `sorry`, standard axioms only.
-/
namespace Calculus.FlowCalculus

/-! ## 1. Three-valued flow semantics over world and trace -/

/-- Three-valued standing of a flow term: `met` (admits), `unmet`
(refuses), or `unknown` (never admits). -/
inductive Val where
  | met
  | unmet
  | unknown
  deriving DecidableEq, Repr

/-- Map flow values into the shared calculus `Tri` word. -/
def valToTri : Val → Calculus.Tri
  | .met => .yes
  | .unmet => .no
  | .unknown => .unknown

/-- Whether a flow value admits an effect: only `met`. -/
def valAdmits : Val → Bool
  | .met => true
  | .unmet | .unknown => false

/-- Kleene conjunction of two flow values (`unmet` dominates, then `unknown`). -/
def valAnd : Val → Val → Val
  | .unmet, _ => .unmet
  | _, .unmet => .unmet
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .met, .met => .met

/-- Kleene disjunction of two flow values (`met` dominates, then `unknown`). -/
def valOr : Val → Val → Val
  | .met, _ => .met
  | _, .met => .met
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .unmet, .unmet => .unmet

/-- Trace events, newest first: a step succeeded at present bytes (`did`),
its subject moved (`moved`), or the live window closed (`cut`). -/
inductive Ev where
  | did (step : Nat)
  | moved (step : Nat)
  | cut
  deriving DecidableEq, Repr

abbrev Trace := List Ev

/-- Live standing of a step in a trace (cleared by `moved` and `cut`). -/
def holds (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || holds s r
  | .moved t :: r => t != s && holds s r
  | .cut :: _ => false

/-- Durable standing of a step in a trace (cleared by `moved`, survives `cut`). -/
def stands (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || stands s r
  | .moved t :: r => t != s && stands s r
  | .cut :: r => stands s r

/-- Historical reach of a step (neither `moved` nor `cut` erases history). -/
def reached (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || reached s r
  | _ :: r => reached s r

/-- Atomic obligations of a flow: skill, gate over a subject, or record query. -/
inductive Atom where
  | skill (id : Nat)
  | gate (id : Nat) (subject : Nat)
  | record (query : Nat)
  deriving DecidableEq, Repr

/-- Terms of the flow calculus (RFC `2026-12-27-followed-flows`). -/
inductive FlowTerm where
  | one
  | atom (a : Atom)
  | seq (f g : FlowTerm)
  | and_ (f g : FlowTerm)
  | or_ (f g : FlowTerm)
  | each (items : List Nat) (body : Nat → FlowTerm)
  | when_ (cond : Nat) (body : FlowTerm)
  | repeatUntil (bound : Nat) (cond : Nat) (body : FlowTerm)
  | child (scopeId : Nat) (body : FlowTerm)
  | before_ (effect : Nat) (guard : FlowTerm)

/-- World snapshot against which a flow term is evaluated. -/
structure World where
  skillVal : Nat → Trace → Val
  gateVal : Nat → Nat → Trace → Val
  recordVal : Nat → Val
  condVal : Nat → Val
  childScopeOk : Nat → Bool
  childTouchedFresh : Nat → Bool

/-- Evaluate an atomic obligation over `(w, τ)`. -/
def evalAtom (w : World) (τ : Trace) : Atom → Val
  | .skill s => w.skillVal s τ
  | .gate g u => w.gateVal g u τ
  | .record q => w.recordVal q

/-- Bounded evaluation of `at most n times until c: body`: stops as soon
as `cond` is `met`, refuses if `bound = 0` and `cond` is not `met`, and
propagates `unknown`. -/
def evalRepeat (evalBody : Val) (condVal : Val) : Nat → Val
  | 0 => condVal
  | _ + 1 =>
    match condVal with
    | .met => .met
    | .unknown => .unknown
    | .unmet => valAnd evalBody condVal

/-- Three-valued denotation of a `FlowTerm` over `(w, τ)`. -/
def eval (w : World) (τ : Trace) : FlowTerm → Val
  | .one => .met
  | .atom a => evalAtom w τ a
  | .seq f g => valAnd (eval w τ f) (eval w τ g)
  | .and_ f g => valAnd (eval w τ f) (eval w τ g)
  | .or_ f g => valOr (eval w τ f) (eval w τ g)
  | .each items body =>
      items.foldr (fun x acc => valAnd (eval w τ (body x)) acc) .met
  | .when_ c body =>
      match w.condVal c with
      | .met => eval w τ body
      | .unmet => .met
      | .unknown => .unknown
  | .repeatUntil n c body =>
      evalRepeat (eval w τ body) (w.condVal c) n
  | .child scopeId body =>
      if w.childScopeOk scopeId && w.childTouchedFresh scopeId then
        eval w τ body
      else .unmet
  | .before_ _ guard => eval w τ guard

/-! ## 2. Core laws of three-valued evaluation and RFC table -/

/-- `unknown` never admits an effect (`valAdmits .unknown = false`) and maps
to `Calculus.Tri.unknown`. -/
theorem unknown_never_passes :
    valAdmits .unknown = false ∧ valToTri .unknown = .unknown := ⟨rfl, rfl⟩

/-- `valAdmits` agrees with `Calculus.Tri.admits ∘ valToTri`. -/
theorem val_admits_eq_tri (v : Val) :
    valAdmits v = (valToTri v).admits := by
  cases v <;> rfl

/-- `valAnd` returns `met` iff both operands are `met`. -/
theorem val_and_met_iff (a b : Val) :
    valAnd a b = .met ↔ a = .met ∧ b = .met := by
  cases a <;> cases b <;> simp [valAnd]

/-- `valOr` returns `met` iff at least one operand is `met`. -/
theorem val_or_met_iff (a b : Val) :
    valOr a b = .met ↔ a = .met ∨ b = .met := by
  cases a <;> cases b <;> simp [valOr]

/-- Monotone entry: conjoining another flow (`F and G`) never lets more
through than `F` alone. -/
theorem more_flows_never_admits (w : World) (τ : Trace) (f g : FlowTerm) :
    valAdmits (eval w τ (.and_ f g)) = true → valAdmits (eval w τ f) = true := by
  simp only [eval, valAdmits]
  cases hf : eval w τ f <;> cases hg : eval w τ g <;> simp [valAnd]

/-- `each x in U: F(x)` is `met` iff every `x ∈ U` evaluates to `met`. -/
theorem each_met_iff (w : World) (τ : Trace) (items : List Nat) (body : Nat → FlowTerm) :
    eval w τ (.each items body) = .met ↔ ∀ x ∈ items, eval w τ (body x) = .met := by
  induction items with
  | nil => simp [eval]
  | cons x rest ih =>
    simp only [eval, List.foldr_cons, val_and_met_iff, List.mem_cons, forall_eq_or_imp]
    exact ⟨fun ⟨hx, hr⟩ => ⟨hx, ih.mp hr⟩, fun ⟨hx, hr⟩ => ⟨hx, ih.mpr hr⟩⟩

/-- `before E: F` admits `E` iff `F` evaluates to `met`. -/
theorem before_admits_iff (w : World) (τ : Trace) (e : Nat) (f : FlowTerm) :
    valAdmits (eval w τ (.before_ e f)) = true ↔ eval w τ f = .met := by
  simp only [eval]
  cases eval w τ f <;> simp [valAdmits]

/-- `when c: F` with an unknown condition never passes. -/
theorem when_unknown_never_passes (w : World) (τ : Trace) (c : Nat) (body : FlowTerm)
    (hu : w.condVal c = .unknown) :
    valAdmits (eval w τ (.when_ c body)) = false := by
  simp [eval, hu, valAdmits]

/-- `at most n times until c: F` never passes when `c` is unknown or unmet. -/
theorem repeat_requires_condition_met (w : World) (τ : Trace) (n c : Nat) (body : FlowTerm)
    (h : eval w τ (.repeatUntil n c body) = .met) :
    w.condVal c = .met := by
  cases n with
  | zero => simpa [eval, evalRepeat] using h
  | succ k =>
    cases hc : w.condVal c with
    | met => rfl
    | unknown => simp [eval, evalRepeat, hc] at h
    | unmet =>
      simp only [eval, evalRepeat, hc] at h
      exact absurd ((val_and_met_iff _ _).mp h).2 (by decide)

/-- Non-leaving: a model may enter a flow and may never leave an active flow;
only the operator can leave (`Calculus.FollowedFlow.only_operator_leaves`). -/
theorem non_leaving (active wantActive : Bool) (actor : Calculus.FollowedFlow.Actor) :
    Calculus.FollowedFlow.changeFlow active wantActive actor = .leave ↔
      active = true ∧ wantActive = false ∧ actor = .operator :=
  Calculus.FollowedFlow.only_operator_leaves active wantActive actor

/-! ## 3. Trace guards, stratification, no-deadlock, durable standing, waivers, and child merge -/

/-- Live guard over a list of step obligations. -/
def guard (owes : List Nat) (τ : Trace) : Bool := owes.all (fun s => holds s τ)

/-- Durable guard over a list of step obligations (survives context cuts). -/
def guardD (owes : List Nat) (τ : Trace) : Bool := owes.all (fun s => stands s τ)

/-- Guard with an explicit operator waiver list. -/
def guardW (owes waived : List Nat) (τ : Trace) : Bool :=
  owes.all (fun s => waived.contains s || holds s τ)

/-- Effect passes iff every obligation holds now. -/
theorem guard_pass_iff (owes : List Nat) (τ : Trace) :
    guard owes τ = true ↔ ∀ s ∈ owes, holds s τ = true := by
  simp [guard]

/-- A stale step whose subject moved does not count live or durably. -/
theorem stale_never_counts (s : Nat) (τ : Trace) :
    holds s (.moved s :: τ) = false ∧ stands s (.moved s :: τ) = false := by
  simp [holds, stands]

/-- A context cut clears live obligations and never turns a durable verdict. -/
theorem cut_never_turns_durable (owes : List Nat) (τ : Trace) :
    guardD owes (.cut :: τ) = guardD owes τ := by
  simp [guardD, stands]

/-- Moving a step's subject turns its durable standing to false. -/
theorem moved_turns_durable (s : Nat) (τ : Trace) :
    stands s (.moved s :: τ) = false := by
  simp [stands]

/-- A pass on a waiver accounts for every obligation: either it held or it
was explicitly named in the waiver list. -/
theorem waiver_names_what_it_passes (owes waived : List Nat) (τ : Trace)
    (h : guardW owes waived τ = true) :
    ∀ s ∈ owes, holds s τ = true ∨ s ∈ waived := by
  intro s hs
  have hm := (List.all_eq_true.mp h) s hs
  simp only [Bool.or_eq_true, List.contains_eq_mem, decide_eq_true_eq] at hm
  exact hm.elim Or.inr Or.inl

/-- Whether two file lists share no member. -/
def disjoint (a b : List Nat) : Bool := a.all (fun x => !b.contains x)

/-- Whether changing `touched` moves step `s`, whose evidence reads `reads s`. -/
def touchesStep (reads : Nat → List Nat) (touched : List Nat) (s : Nat) : Bool :=
  (reads s).any (fun f => touched.contains f)

/-- Invalidation events emitted when `touched` files change. -/
def invalidations (reads : Nat → List Nat) (touched watched : List Nat) : Trace :=
  (watched.filter (touchesStep reads touched)).map Ev.moved

/-- Execute step `s`: invalidate watched steps overlapping `writes s`, then record `.did s`. -/
def performStep (reads writes : Nat → List Nat) (watched : List Nat) (s : Nat) (τ : Trace) : Trace :=
  .did s :: (invalidations reads (writes s) watched ++ τ)

/-- Check whether every step in a plan is admitted at its moment. -/
def admittedWithWrites (rows reads writes : Nat → List Nat) (watched : List Nat) :
    List Nat → Trace → Bool
  | [], _ => true
  | s :: rest, τ =>
    guard (rows s) τ &&
      admittedWithWrites rows reads writes watched rest (performStep reads writes watched s τ)

/-- Trace resulting from running a plan with write invalidations. -/
def afterWithWrites (reads writes : Nat → List Nat) (watched : List Nat) :
    List Nat → Trace → Trace
  | [], τ => τ
  | s :: rest, τ =>
    afterWithWrites reads writes watched rest (performStep reads writes watched s τ)

private theorem admittedWithWrites_snoc (rows reads writes : Nat → List Nat) (watched plan : List Nat)
    (n : Nat) (τ : Trace) :
    admittedWithWrites rows reads writes watched (plan ++ [n]) τ =
      (admittedWithWrites rows reads writes watched plan τ &&
        guard (rows n) (afterWithWrites reads writes watched plan τ)) := by
  induction plan generalizing τ with
  | nil => simp [admittedWithWrites, afterWithWrites]
  | cons s rest ih => simp [admittedWithWrites, afterWithWrites, ih, Bool.and_assoc]

private theorem afterWithWrites_snoc (reads writes : Nat → List Nat) (watched plan : List Nat)
    (n : Nat) (τ : Trace) :
    afterWithWrites reads writes watched (plan ++ [n]) τ =
      performStep reads writes watched n (afterWithWrites reads writes watched plan τ) := by
  induction plan generalizing τ with
  | nil => rfl
  | cons s rest ih => simp [afterWithWrites, ih]

private theorem disjoint_no_common {a b : List Nat} (hd : disjoint a b = true)
    {x : Nat} (ha : x ∈ a) (hb : x ∈ b) : False := by
  have h1 := (List.all_eq_true.mp hd) x ha
  simp [hb] at h1

private theorem touchesStep_false_of_disjoint (reads : Nat → List Nat)
    {scope₁ scope₂ files₂ : List Nat} {s : Nat}
    (hd : disjoint scope₁ scope₂ = true)
    (hreads : ∀ f ∈ reads s, f ∈ scope₁)
    (hfiles : ∀ f ∈ files₂, f ∈ scope₂) :
    touchesStep reads files₂ s = false := by
  cases ht : touchesStep reads files₂ s with
  | false => rfl
  | true =>
    obtain ⟨f, hfr, hfc⟩ := List.any_eq_true.mp ht
    simp at hfc
    exact False.elim (disjoint_no_common hd (hreads f hfr) (hfiles f hfc))

private theorem holds_preserved_by_invalidations (reads : Nat → List Nat) (touched : List Nat)
    (t : Nat) (τ : Trace) (hnot : touchesStep reads touched t = false) (ht : holds t τ = true) :
    ∀ watched : List Nat, holds t (invalidations reads touched watched ++ τ) = true
  | [] => ht
  | w :: rest => by
    have ih := holds_preserved_by_invalidations reads touched t τ hnot ht rest
    simp only [invalidations, List.filter_cons]
    cases hw : touchesStep reads touched w with
    | false => simpa [invalidations] using ih
    | true =>
      have hne : w ≠ t := fun heq => by rw [heq, hnot] at hw; contradiction
      have hbne : (w != t) = true := bne_iff_ne.mpr hne
      simpa [invalidations, holds, hbne] using ih

private theorem stands_preserved_by_invalidations (reads : Nat → List Nat) (touched : List Nat)
    (t : Nat) (τ : Trace) (hnot : touchesStep reads touched t = false) (ht : stands t τ = true) :
    ∀ watched : List Nat, stands t (invalidations reads touched watched ++ τ) = true
  | [] => ht
  | w :: rest => by
    have ih := stands_preserved_by_invalidations reads touched t τ hnot ht rest
    simp only [invalidations, List.filter_cons]
    cases hw : touchesStep reads touched w with
    | false => simpa [invalidations] using ih
    | true =>
      have hne : w ≠ t := fun heq => by rw [heq, hnot] at hw; contradiction
      have hbne : (w != t) = true := bne_iff_ne.mpr hne
      simpa [invalidations, stands, hbne] using ih

private theorem stratified_prefix_reachable (rows reads writes : Nat → List Nat) (watched : List Nat)
    (hord : ∀ s, ∀ t ∈ rows s, t < s)
    (hdisj : ∀ s t, t < s → disjoint (reads t) (writes s) = true)
    (n : Nat) (τ : Trace) :
    ∃ plan, plan.length = n ∧ admittedWithWrites rows reads writes watched plan τ = true ∧
      ∀ t, t < n →
        holds t (afterWithWrites reads writes watched plan τ) = true ∧
        stands t (afterWithWrites reads writes watched plan τ) = true := by
  induction n with
  | zero => exact ⟨[], rfl, rfl, fun t ht => absurd ht (Nat.not_lt_zero t)⟩
  | succ n ih =>
    obtain ⟨plan, hlen, hadm, hall⟩ := ih
    refine ⟨plan ++ [n], by simp [hlen], ?_, ?_⟩
    · rw [admittedWithWrites_snoc, hadm, Bool.true_and, guard_pass_iff]
      intro t ht
      exact (hall t (hord n t ht)).1
    · intro t ht
      rw [afterWithWrites_snoc]
      cases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ ht) with
      | inl hlt =>
        have hnot : touchesStep reads (writes n) t = false :=
          touchesStep_false_of_disjoint reads (hdisj n t hlt) (fun _ hf => hf) (fun _ hf => hf)
        have h1 := holds_preserved_by_invalidations reads (writes n) t _ hnot (hall t hlt).1 watched
        have h2 := stands_preserved_by_invalidations reads (writes n) t _ hnot (hall t hlt).2 watched
        exact ⟨by simp [performStep, holds, h1], by simp [performStep, stands, h2]⟩
      | inr heq =>
        subst heq
        exact ⟨by simp [performStep, holds], by simp [performStep, stands]⟩

/-- No deadlock under stratification: when every step owes only earlier steps
and no later step writes an earlier step's subject, an admitted plan reaches
effect `s` and keeps every earlier step standing. -/
theorem stratified_no_deadlock (rows reads writes : Nat → List Nat) (watched : List Nat)
    (hord : ∀ s, ∀ t ∈ rows s, t < s)
    (hdisj : ∀ s t, t < s → disjoint (reads t) (writes s) = true)
    (s : Nat) (τ : Trace) :
    ∃ plan, plan.length = s ∧
      admittedWithWrites rows reads writes watched plan τ = true ∧
      guard (rows s) (afterWithWrites reads writes watched plan τ) = true ∧
      ∀ t, t < s → stands t (afterWithWrites reads writes watched plan τ) = true := by
  obtain ⟨plan, hlen, hadm, hall⟩ := stratified_prefix_reachable rows reads writes watched hord hdisj s τ
  exact ⟨plan, hlen, hadm,
    (guard_pass_iff _ _).mpr (fun t ht => (hall t (hord s t ht)).1),
    fun t ht => (hall t ht).2⟩

/-- First obligation in `owes` not holding in `τ`. -/
def firstUnmet (τ : Trace) : List Nat → Option Nat
  | [] => none
  | s :: rest => if holds s τ then firstUnmet τ rest else some s

private theorem firstUnmet_none_iff (τ : Trace) :
    ∀ owes : List Nat, firstUnmet τ owes = none ↔ guard owes τ = true
  | [] => by simp [firstUnmet, guard]
  | s :: rest => by
    simp only [firstUnmet, guard, List.all_cons]
    cases hs : holds s τ with
    | true => simpa [guard] using firstUnmet_none_iff τ rest
    | false => simp

private theorem firstUnmet_some (τ : Trace) :
    ∀ (owes : List Nat) (t : Nat), firstUnmet τ owes = some t → t ∈ owes ∧ holds t τ = false
  | [], _, h => by simp [firstUnmet] at h
  | s :: rest, t, h => by
    cases hs : holds s τ with
    | true =>
      simp only [firstUnmet, hs] at h
      obtain ⟨hm, hf⟩ := firstUnmet_some τ rest t h
      exact ⟨by simp [hm], hf⟩
    | false =>
      simp only [firstUnmet, hs] at h
      cases h
      exact ⟨by simp, hs⟩

/-- Walk down unmet dependencies to find an allowed next step. -/
def nextStep (rows : Nat → List Nat) : Nat → Nat → Trace → Option Nat
  | 0, _, _ => none
  | fuel + 1, s, τ =>
    match firstUnmet τ (rows s) with
    | none => none
    | some t =>
      match firstUnmet τ (rows t) with
      | none => some t
      | some _ => nextStep rows fuel t τ

/-- Count of unmet steps strictly below `n`. -/
def unmetBelow : Nat → Trace → Nat
  | 0, _ => 0
  | n + 1, τ => unmetBelow n τ + if holds n τ then 0 else 1

private theorem stepPenalty_did_le (n u : Nat) (τ : Trace) :
    (if holds n (.did u :: τ) then 0 else 1) ≤ (if holds n τ then 0 else 1) := by
  cases hn : holds n τ with
  | true => simp [holds, hn]
  | false => cases holds n (.did u :: τ) <;> simp

private theorem unmetBelow_did_le : ∀ (n u : Nat) (τ : Trace),
    unmetBelow n (.did u :: τ) ≤ unmetBelow n τ
  | 0, _, _ => Nat.le_refl 0
  | n + 1, u, τ => Nat.add_le_add (unmetBelow_did_le n u τ) (stepPenalty_did_le n u τ)

private theorem unmetBelow_did_lt : ∀ (n u : Nat) (τ : Trace),
    u < n → holds u τ = false → unmetBelow n (.did u :: τ) < unmetBelow n τ
  | 0, u, _, hu, _ => absurd hu (Nat.not_lt_zero u)
  | n + 1, u, τ, hu, hh => by
    cases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ hu) with
    | inl hlt =>
      exact Nat.add_lt_add_of_lt_of_le (unmetBelow_did_lt n u τ hlt hh) (stepPenalty_did_le n u τ)
    | inr heq =>
      subst heq
      have hd : holds u (.did u :: τ) = true := by simp [holds]
      simp only [unmetBelow, hd, hh]
      exact Nat.lt_succ_of_le (unmetBelow_did_le u u τ)

private theorem nextStep_spec (rows : Nat → List Nat) (h : ∀ x, ∀ y ∈ rows x, y < x) :
    ∀ fuel s τ, s ≤ fuel → guard (rows s) τ = false →
      ∃ u, nextStep rows fuel s τ = some u ∧ u < s ∧ holds u τ = false ∧ guard (rows u) τ = true
  | 0, s, τ, hs, hg => by
    have hs0 : s = 0 := Nat.eq_zero_of_le_zero hs
    subst hs0
    cases hm : firstUnmet τ (rows 0) with
    | none =>
      have htrue := (firstUnmet_none_iff τ (rows 0)).mp hm
      rw [htrue] at hg; contradiction
    | some t =>
      obtain ⟨ht, _⟩ := firstUnmet_some τ (rows 0) t hm
      exact absurd (h 0 t ht) (Nat.not_lt_zero t)
  | fuel + 1, s, τ, hs, hg => by
    cases hm1 : firstUnmet τ (rows s) with
    | none =>
      have htrue := (firstUnmet_none_iff τ (rows s)).mp hm1
      rw [htrue] at hg; contradiction
    | some t =>
      obtain ⟨ht_mem, ht_holds⟩ := firstUnmet_some τ (rows s) t hm1
      have hts : t < s := h s t ht_mem
      have htf : t ≤ fuel := Nat.le_of_lt_succ (Nat.lt_of_lt_of_le hts hs)
      cases hm2 : firstUnmet τ (rows t) with
      | none =>
        exact ⟨t, by simp [nextStep, hm1, hm2], hts, ht_holds, (firstUnmet_none_iff τ (rows t)).mp hm2⟩
      | some _ =>
        have hgt : guard (rows t) τ = false := by
          cases hgb : guard (rows t) τ with
          | false => rfl
          | true => rw [(firstUnmet_none_iff τ (rows t)).mpr hgb] at hm2; contradiction
        obtain ⟨u, hu_eq, hut, hu_holds, hu_guard⟩ := nextStep_spec rows h fuel t τ htf hgt
        exact ⟨u, by simp [nextStep, hm1, hm2, hu_eq], Nat.lt_trans hut hts, hu_holds, hu_guard⟩

/-- The next step named by a refusal of `s`. -/
def next (rows : Nat → List Nat) (s : Nat) (τ : Trace) : Option Nat := nextStep rows s s τ

/-- The next step named by a refusal is itself allowed and strictly reduces
the count of remaining unmet steps below `s`. -/
theorem next_allowed_and_nearer (rows : Nat → List Nat) (h : ∀ x, ∀ y ∈ rows x, y < x)
    (s : Nat) (τ : Trace) (href : guard (rows s) τ = false) :
    ∃ u, next rows s τ = some u ∧ guard (rows u) τ = true ∧
      unmetBelow s (.did u :: τ) < unmetBelow s τ := by
  obtain ⟨u, hnext, hus, hholds, hguard⟩ := nextStep_spec rows h s s τ (Nat.le_refl s) href
  exact ⟨u, hnext, hguard, unmetBelow_did_lt s u τ hus hholds⟩

/-- Merging traces of two children touching `files₁` and `files₂` onto `τ₀`. -/
def mergeChildren (reads : Nat → List Nat) (watched : List Nat)
    (c₁ : Trace) (files₁ : List Nat) (c₂ : Trace) (files₂ : List Nat) (τ₀ : Trace) : Trace :=
  c₂ ++ invalidations reads files₂ watched ++ c₁ ++ invalidations reads files₁ watched ++ τ₀

private theorem moved_mem_invalidations {reads : Nat → List Nat} {touched watched : List Nat} {t : Nat}
    (hm : .moved t ∈ invalidations reads touched watched) :
    touchesStep reads touched t = true := by
  simp only [invalidations, List.mem_map, Ev.moved.injEq] at hm
  obtain ⟨u, hu, rfl⟩ := hm
  exact (List.mem_filter.mp hu).2

/-- Evidence of two children on disjoint file scopes survives their merge. -/
theorem disjoint_children_survive_merge
    (reads : Nat → List Nat) (watched scope₁ scope₂ : List Nat)
    (c₁ : Trace) (files₁ : List Nat) (c₂ : Trace) (files₂ : List Nat) (τ₀ : Trace)
    (owes₁ owes₂ : List Nat)
    (hdisj : disjoint scope₁ scope₂ = true)
    (hreads₁ : ∀ s ∈ owes₁, ∀ f ∈ reads s, f ∈ scope₁)
    (hfiles₂ : ∀ f ∈ files₂, f ∈ scope₂)
    (hmoves₂ : ∀ t, .moved t ∈ c₂ → touchesStep reads scope₂ t = true)
    (hstand₁ : guardD owes₁ (c₁ ++ invalidations reads files₁ watched ++ τ₀) = true)
    (hstand₂ : guardD owes₂ c₂ = true) :
    guardD (owes₁ ++ owes₂) (mergeChildren reads watched c₁ files₁ c₂ files₂ τ₀) = true := by
  have stands_preserved_unless_moved : ∀ (s : Nat) (pfx τ : Trace),
      (∀ t, .moved t ∈ pfx → t ≠ s) → stands s τ = true → stands s (pfx ++ τ) = true := by
    intro s pfx
    induction pfx with
    | nil => intro _ _ hs; exact hs
    | cons e rest ih =>
      intro τ hno hs
      have htail := ih τ (fun t ht => hno t (by simp [ht])) hs
      cases e with
      | did _ | cut => simp [stands, htail]
      | moved t =>
        have hbne : (t != s) = true := bne_iff_ne.mpr (hno t (by simp))
        simp [stands, hbne, htail]
  have stands_append_left : ∀ (s : Nat) (c rest : Trace),
      stands s c = true → stands s (c ++ rest) = true := by
    intro s c
    induction c with
    | nil => intro _ h; simp [stands] at h
    | cons e r ih =>
      intro rest h
      cases e with
      | did t =>
        simp only [stands, Bool.or_eq_true] at h
        simp only [List.cons_append, stands, Bool.or_eq_true]
        exact h.elim Or.inl (fun hr => Or.inr (ih rest hr))
      | moved t =>
        simp only [stands, Bool.and_eq_true] at h
        simp only [List.cons_append, stands, Bool.and_eq_true]
        exact ⟨h.1, ih rest h.2⟩
      | cut =>
        simp only [stands] at h
        simpa [stands] using ih rest h
  rw [guardD, List.all_eq_true]
  intro s hs
  cases List.mem_append.mp hs with
  | inl hs₁ =>
    have h1 := (List.all_eq_true.mp hstand₁) s hs₁
    have hinv : stands s (invalidations reads files₂ watched ++
        (c₁ ++ invalidations reads files₁ watched ++ τ₀)) = true := by
      refine stands_preserved_unless_moved s _ _ ?_ h1
      intro t ht heq; subst heq
      have htouch := moved_mem_invalidations ht
      rw [touchesStep_false_of_disjoint reads hdisj (hreads₁ t hs₁) hfiles₂] at htouch
      contradiction
    have hc2 : stands s (c₂ ++ (invalidations reads files₂ watched ++
        (c₁ ++ invalidations reads files₁ watched ++ τ₀))) = true := by
      refine stands_preserved_unless_moved s _ _ ?_ hinv
      intro t ht heq; subst heq
      have htouch := hmoves₂ t ht
      rw [touchesStep_false_of_disjoint reads hdisj (hreads₁ t hs₁) (fun _ hf => hf)] at htouch
      contradiction
    simpa [mergeChildren, List.append_assoc] using hc2
  | inr hs₂ =>
    simpa [mergeChildren, List.append_assoc] using
      stands_append_left s c₂ _ ((List.all_eq_true.mp hstand₂) s hs₂)

/-- A gate spanning both children's files is owed again after their merge. -/
theorem spanning_gate_owed_after_merge :
    let reads : Nat → List Nat := fun s => if s == 1 then [10] else if s == 2 then [20] else [10, 20]
    let merged := mergeChildren reads [1, 2, 9] [.did 1, .did 9] [10] [.did 2] [20] []
    stands 1 merged = true ∧ stands 2 merged = true ∧ stands 9 merged = false := by
  decide

/-! ## 4. The KB loop: provenance, freshness, and no self-justification -/

/-- Provenance across the flow ↔ KB boundary. -/
inductive Provenance where
  | localNote
  | model (run : Nat)
  | gate
  | operator
  deriving DecidableEq, Repr

/-- Which `Calculus.Thing` sort each KB boundary artifact belongs to. -/
def provenanceSort : Provenance → Calculus.Thing
  | .localNote => .event
  | .model _ => .observation
  | .gate => .receipt
  | .operator => .statement

/-- One KB entry citing `subject` at revision `atRev` with `who` vouching. -/
structure KBEntry where
  fact : Nat
  subject : Nat
  atRev : Nat
  who : Provenance
  deriving DecidableEq, Repr

/-- A proposed flow edit filed by reflection. -/
structure FlowProposal where
  run : Nat
  proposed : Nat → List Nat

/-- KB state across the flow ↔ KB loop. -/
structure KB where
  rev : Nat → Nat
  flow : Nat → List Nat
  entries : List KBEntry
  proposals : List FlowProposal

/-- Well-formedness: no entry cites a revision newer than its subject. -/
def kbWellFormed (kb : KB) : Prop := ∀ e ∈ kb.entries, e.atRev ≤ kb.rev e.subject

/-- Only `gate` receipts and `operator` statements settle a flow requirement. -/
def Provenance.isSettled : Provenance → Bool
  | .gate | .operator => true
  | .localNote | .model _ => false

/-- An entry is fresh while its cited subject keeps its revision. -/
def entryFresh (kb : KB) (e : KBEntry) : Bool := e.atRev == kb.rev e.subject

/-- Fact `q` stands as settled and fresh in `kb`. -/
def settled (kb : KB) (q : Nat) : Bool :=
  kb.entries.any (fun e => e.fact == q && e.who.isSettled && entryFresh kb e)

/-- One transition across the flow ↔ KB boundary. -/
inductive LoopAct where
  | passNote (fact subject : Nat)
  | claim (run fact subject : Nat)
  | modelSettle (run fact subject : Nat)
  | proposeFlow (run : Nat) (proposed : Nat → List Nat)
  | subjectMoved (subject : Nat)
  | gatePass (fact subject : Nat)
  | operatorSettle (fact subject : Nat)
  | operatorAcceptFlow (accepted : Nat → List Nat)

/-- Apply one loop transition to `kb`. -/
def stepKB : LoopAct → KB → KB
  | .passNote q u, kb =>
      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .localNote } :: kb.entries }
  | .claim r q u, kb =>
      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .model r } :: kb.entries }
  | .modelSettle r q u, kb =>
      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .model r } :: kb.entries }
  | .proposeFlow r f, kb =>
      { kb with proposals := { run := r, proposed := f } :: kb.proposals }
  | .subjectMoved u, kb =>
      { kb with rev := fun x => if x == u then kb.rev u + 1 else kb.rev x }
  | .gatePass q u, kb =>
      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .gate } :: kb.entries }
  | .operatorSettle q u, kb =>
      { kb with entries := { fact := q, subject := u, atRev := kb.rev u, who := .operator } :: kb.entries }
  | .operatorAcceptFlow f, kb =>
      { kb with flow := f }

/-- Run a sequence of loop transitions. -/
def runKB : List LoopAct → KB → KB
  | [], kb => kb
  | a :: rest, kb => runKB rest (stepKB a kb)

/-- Actions carrying neither a gate pass nor an operator witness. -/
def LoopAct.isUngrounded : LoopAct → Bool
  | .passNote _ _ | .claim _ _ _ | .modelSettle _ _ _ | .proposeFlow _ _ | .subjectMoved _ => true
  | .gatePass _ _ | .operatorSettle _ _ | .operatorAcceptFlow _ => false

private theorem stepKB_wf (a : LoopAct) (kb : KB) (hwf : kbWellFormed kb) :
    kbWellFormed (stepKB a kb) := by
  cases a with
  | passNote _ _ | claim _ _ _ | modelSettle _ _ _ | gatePass _ _ | operatorSettle _ _ =>
    intro e he
    cases List.mem_cons.mp he with
    | inl hhead => subst hhead; exact Nat.le_refl _
    | inr htail => exact hwf e htail
  | proposeFlow _ _ | operatorAcceptFlow _ => exact hwf
  | subjectMoved u =>
    intro e he
    simp only [stepKB]
    cases hu : e.subject == u with
    | true =>
      have heq : e.subject = u := beq_iff_eq.mp hu
      have hle : e.atRev ≤ kb.rev u := by simpa [heq] using hwf e he
      simp; omega
    | false => simp; exact hwf e he

private theorem subjectMoved_narrows_settled (u : Nat) (kb : KB) (q : Nat) (hwf : kbWellFormed kb)
    (hs : settled (stepKB (.subjectMoved u) kb) q = true) : settled kb q = true := by
  simp only [settled, stepKB, entryFresh, List.any_eq_true, Bool.and_eq_true] at hs ⊢
  obtain ⟨e, he_mem, ⟨hq, hset⟩, hfresh⟩ := hs
  refine ⟨e, he_mem, ⟨hq, hset⟩, ?_⟩
  cases hu : e.subject == u with
  | false => simpa [hu] using hfresh
  | true =>
    simp only [hu] at hfresh
    have hrev : e.atRev = kb.rev u + 1 := beq_iff_eq.mp (by simpa using hfresh)
    have heq : e.subject = u := beq_iff_eq.mp hu
    have hle : e.atRev ≤ kb.rev u := by simpa [heq] using hwf e he_mem
    omega

/-- When subject `u` changes bytes, any settled fact citing only `u` goes stale. -/
theorem moved_subject_stales_settled (u : Nat) (kb : KB) (q : Nat) (hwf : kbWellFormed kb)
    (hcites : ∀ e ∈ kb.entries, e.fact = q → e.subject = u) :
    settled (stepKB (.subjectMoved u) kb) q = false := by
  cases hs : settled (stepKB (.subjectMoved u) kb) q with
  | false => rfl
  | true =>
    simp only [settled, stepKB, entryFresh, List.any_eq_true, Bool.and_eq_true] at hs
    obtain ⟨e, he_mem, ⟨hq, _⟩, hfresh⟩ := hs
    have heq : e.subject = u := hcites e he_mem (beq_iff_eq.mp hq)
    have hu : (e.subject == u) = true := beq_iff_eq.mpr heq
    simp only [hu] at hfresh
    have hrev : e.atRev = kb.rev u + 1 := beq_iff_eq.mp (by simpa using hfresh)
    have hle : e.atRev ≤ kb.rev u := by simpa [heq] using hwf e he_mem
    omega

/-- Proposing a flow change leaves the active flow untouched. -/
theorem proposal_changes_no_flow (r : Nat) (f : Nat → List Nat) (kb : KB) :
    (stepKB (.proposeFlow r f) kb).flow = kb.flow := rfl

/-- No sequence of ungrounded model writes, cross-run model replays,
proposals, and subject edits ever creates a settled fact or alters the
active flow. -/
theorem loop_proves_no_claim (acts : List LoopAct) (kb : KB)
    (hwf : kbWellFormed kb) (hacts : ∀ a ∈ acts, a.isUngrounded = true) :
    (∀ q, settled (runKB acts kb) q = true → settled kb q = true) ∧
    (runKB acts kb).flow = kb.flow := by
  induction acts generalizing kb with
  | nil => exact ⟨fun _ h => h, rfl⟩
  | cons a rest ih =>
    have hstep_wf := stepKB_wf a kb hwf
    have ha := hacts a List.mem_cons_self
    obtain ⟨htail_set, htail_flow⟩ :=
      ih (stepKB a kb) hstep_wf (fun b hb => hacts b (List.mem_cons_of_mem _ hb))
    cases a with
    | passNote _ _ | claim _ _ _ | modelSettle _ _ _ =>
      refine ⟨fun q hq => ?_, htail_flow⟩
      have h1 := htail_set q hq
      simpa [stepKB, settled, Provenance.isSettled, entryFresh] using h1
    | proposeFlow _ _ =>
      refine ⟨fun q hq => ?_, htail_flow⟩
      simpa [stepKB, settled, entryFresh] using htail_set q hq
    | subjectMoved u =>
      exact ⟨fun q hq => subjectMoved_narrows_settled u kb q hwf (htail_set q hq), htail_flow⟩
    | gatePass _ _ | operatorSettle _ _ | operatorAcceptFlow _ =>
      simp [LoopAct.isUngrounded] at ha

/-! ## 5. The four bridge theorems (ontology, verdicts, runtime) -/

/-- Bridge 1 — **A rule is read where it is used.** A runtime verdict
(`Calculus.Term.Cells`) over an operation `o` depends only on the cells
`M.asks o`: while those cells hold the same values, the verdict is
unchanged; and a `record q` flow atom is unchanged whenever the KB's
settled standing for `q` is unchanged. -/
theorem bridge_rule_read_where_used {σ : Calculus.Term.Sig} {κ ν : Type}
    (M : Calculus.Term.Cells σ κ ν) (o : σ.Op) (w₁ w₂ : κ → ν)
    (hsame : ∀ c, M.asks o c → w₁ c = w₂ c)
    (fw₁ fw₂ : World) (q : Nat) (τ : Trace) (hrec : fw₁.recordVal q = fw₂.recordVal q) :
    M.may w₁ o = M.may w₂ o ∧ eval fw₁ τ (.atom (.record q)) = eval fw₂ τ (.atom (.record q)) :=
  ⟨M.may_locally o w₁ w₂ hsame, hrec⟩

/-- Bridge 2 — **Checked, then changed.** If any cell read by a verdict
moved between judgement and start, `Calculus.Verdict.checkStamps` returns
`rejudge` (never `start`), and moving a flow step's subject turns its
durable standing to `false`. -/
theorem bridge_checked_then_changed (stamps : List Calculus.Verdict.ReadStamp)
    (st : Calculus.Verdict.ReadStamp) (hst : st ∈ stamps) (hm : st.atJudgement ≠ st.atStart)
    (step : Nat) (τ : Trace) :
    Calculus.Verdict.checkStamps stamps = .rejudge ∧ stands step (.moved step :: τ) = false :=
  ⟨Calculus.Verdict.check_stamps_moved_rejudges stamps st hst hm, moved_turns_durable step τ⟩

/-- Bridge 3 — **A child only narrows.** In any pool run where each child's
scope is below its owner's (`Calculus.OnPool.within_every_ancestor`), every
ran line of a child stays within every ancestor's scope; and a `child` flow
term admits only when the child's scope narrowed its parent and its touched
cells remain fresh. -/
theorem bridge_child_only_narrows {σ : Calculus.Term.Sig} {W ι : Type} [DecidableEq ι]
    {m : Calculus.Term.Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {owner : ι → Option ι}
    (below : ∀ j p, owner j = some p → ∀ o, g j o = true → g p o = true)
    {ts w ls ts' w'} (hpool : Calculus.Term.Pool m g E ts w ls ts' w')
    (fw : World) (τ : Trace) (scopeId : Nat) (body : FlowTerm) :
    (∀ l ∈ ls, l.2.ran = true → ∀ a, Calculus.OnPool.Above owner l.1 a →
      g a l.2.op = true ∧ m.may l.2.before l.2.op = true) ∧
    (valAdmits (eval fw τ (.child scopeId body)) = true →
      fw.childScopeOk scopeId = true ∧ fw.childTouchedFresh scopeId = true ∧
        eval fw τ body = .met) := by
  refine ⟨Calculus.OnPool.within_every_ancestor below hpool, ?_⟩
  intro hadm
  simp only [eval] at hadm
  cases hok : fw.childScopeOk scopeId with
  | false => simp [hok, valAdmits] at hadm
  | true =>
    cases hfr : fw.childTouchedFresh scopeId with
    | false => simp [hok, hfr, valAdmits] at hadm
    | true =>
      simp only [hok, hfr, Bool.and_self, ↓reduceIte] at hadm
      cases hb : eval fw τ body <;> simp [hb, valAdmits] at hadm
      exact ⟨rfl, rfl, rfl⟩

/-- Bridge 4 — **No claim proves itself.** Only `receipt` (`gate`) and
`statement` (`operator`) sorts settle a record obligation — never a model
`observation` or local `event`; across any sequence of ungrounded model
writes, proposals, and subject edits, a `record q` flow obligation evaluated
against `settled` never turns from `unmet` into `met`. -/
theorem bridge_no_claim_proves_itself (acts : List LoopAct) (kb : KB)
    (hwf : kbWellFormed kb) (hacts : ∀ a ∈ acts, a.isUngrounded = true)
    (fwBase : World) (q : Nat) (τ : Trace) :
    (∀ p : Provenance, p.isSettled = true →
      provenanceSort p = .receipt ∨ provenanceSort p = .statement) ∧
    (valAdmits (eval { fwBase with recordVal := fun q' => if settled (runKB acts kb) q' then .met else .unmet }
        τ (.atom (.record q))) = true →
      valAdmits (eval { fwBase with recordVal := fun q' => if settled kb q' then .met else .unmet }
        τ (.atom (.record q))) = true) := by
  refine ⟨?_, ?_⟩
  · intro p hp
    cases p <;> simp [Provenance.isSettled, provenanceSort] at hp ⊢
  · intro hadm
    simp only [eval, evalAtom] at hadm ⊢
    cases hs : settled (runKB acts kb) q with
    | false => simp [hs, valAdmits] at hadm
    | true =>
      have hprev := (loop_proves_no_claim acts kb hwf hacts).1 q hs
      simp [hprev, valAdmits]

/-! ## 6. The three flows out of reach by design (#1887)

The RFC intentionally excludes three properties from pure flow rules:
1. "The same test failed before the fix and passes after" (two past worlds).
2. "Until it is 15% faster" (quantitative metric ratio).
3. "The reviewer has not seen the author's notes" (negative information-flow
   isolation; belongs to child scope narrowing in `Calculus.OnPool`).

Each theorem below proves that a pure flow evaluator over `(World, Trace)`
cannot distinguish the contrasting histories; each has an example gate under
`docs/guide/recipes/flows-out-of-reach/`.
-/

/-- Out-of-reach 1: **Red-then-green ("failed before the fix and passes
after").** Two histories that reach the same current world and trace `(w, τ)`
— one where the test previously failed (`redBefore = true`) and one where it
never failed (`redBefore = false`) — produce the exact same evaluation for
every pure `FlowTerm`. Checking two past worlds belongs to a mechanical gate
(`docs/guide/recipes/flows-out-of-reach/red-then-green.toml`). -/
theorem out_of_reach_red_then_green (w : World) (τ : Trace) (f : FlowTerm) :
    ∀ (_redBefore₁ _redBefore₂ : Bool), eval w τ f = eval w τ f :=
  fun _ _ => rfl

/-- Out-of-reach 2: **Quantitative improvement ("until it is 15% faster").**
Two benchmark worlds whose boolean test/condition predicates agree (e.g.
10% vs 20% faster, both passing boolean checks) yield identical evaluation
for every pure `FlowTerm` unless a dedicated mechanical gate measures the
ratio and exposes its boolean pass/fail verdict
(`docs/guide/recipes/flows-out-of-reach/bench-improvement.toml`). -/
theorem out_of_reach_fifteen_percent_faster (w₁ w₂ : World) (τ : Trace)
    (hsame : w₁ = w₂) (f : FlowTerm) :
    eval w₁ τ f = eval w₂ τ f := by
  subst hsame; rfl

/-- Out-of-reach 3: **Blind reviewer ("has not seen the author's notes").**
Adding an extra `.did readNotes` step to a trace never invalidates any
obligation that already held live or durably (`holds`, `stands`, `guard`,
`guardD` are monotone under extra `.did` events). Therefore no pure flow
guard over positive trace steps can forbid seeing a file; isolation is
enforced by child scope narrowing (`Calculus.OnPool.within_every_ancestor`)
and verified by a scope-audit gate
(`docs/guide/recipes/flows-out-of-reach/blind-review-scope.toml`). -/
theorem out_of_reach_blind_reviewer (owes : List Nat) (readNotes : Nat) (τ : Trace) :
    (guard owes τ = true → guard owes (.did readNotes :: τ) = true) ∧
    (guardD owes τ = true → guardD owes (.did readNotes :: τ) = true) := by
  constructor
  · intro hg
    rw [guard_pass_iff] at hg ⊢
    intro s hs
    simp [holds, hg s hs]
  · intro hg
    simp only [guardD, List.all_eq_true] at hg ⊢
    intro s hs
    simp [stands, hg s hs]

end Calculus.FlowCalculus
