import Calculus.Life
/-!
# Invariants of a lifecycle (docs/rfcs/2026-12-02-ontology-guardrails.md, #297)

A user's lifecycle table is finite, so an invariant a team declares on it
is decidable by a search over law T's `Along`: no path from one state to
another, every state reaches a final one, every path from one state to
another visits a third. The search is the rounds of the reached set with
fuel equal to the number of states, as `Calculus.isA` climbs a chain: a
round that adds no state is a fixed point, and a state can be added only
as often as there are states. A violation has a witness, a path the
reader can check.
-/
namespace Calculus

namespace Invariant

variable {S : Type} [DecidableEq S]

/-- A path over listed edges that visits only states `ok` allows: the
states it visits, in order, from `s` to `t`. -/
inductive Walk (es : List (S × S)) (ok : S → Bool) : List S → S → S → Prop where
  | refl {s : S} : ok s = true → Walk es ok [s] s s
  | step {s t u : S} {w : List S} :
      ok s = true → (s, t) ∈ es → Walk es ok w t u → Walk es ok (s :: w) s u

/-- Every state a path visits is allowed. -/
theorem Walk.ok_all {es : List (S × S)} {ok : S → Bool} {w : List S} {s t : S}
    (h : Walk es ok w s t) : ∀ x ∈ w, ok x = true := by
  induction h with
  | refl hs => simpa using hs
  | step hs _ _ ih =>
    intro x hx
    rcases List.mem_cons.mp hx with rfl | hx
    · exact hs
    · exact ih x hx

/-- A path starts at an allowed state. -/
theorem Walk.ok_left {es : List (S × S)} {ok : S → Bool} {w : List S} {s t : S}
    (h : Walk es ok w s t) : ok s = true := by
  cases h with
  | refl hs => exact hs
  | step hs _ _ => exact hs

/-- A path ends at an allowed state. -/
theorem Walk.ok_right {es : List (S × S)} {ok : S → Bool} {w : List S} {s t : S}
    (h : Walk es ok w s t) : ok t = true := by
  induction h with
  | refl hs => exact hs
  | step _ _ _ ih => exact ih

/-- A path continues over one more edge to an allowed state. -/
theorem Walk.snoc {es : List (S × S)} {ok : S → Bool} {w : List S} {x a t : S}
    (h : Walk es ok w x a) (he : (a, t) ∈ es) (ht : ok t = true) :
    Walk es ok (w ++ [t]) x t := by
  induction h with
  | refl hs => exact .step hs he (.refl ht)
  | step hs hse _ ih => exact .step hs hse (ih he)

/-- A path that visits only states a wider rule allows is a path under
that rule. -/
theorem Walk.mono_ok {es : List (S × S)} {ok ok' : S → Bool} {w : List S} {s t : S}
    (h : Walk es ok w s t) (hw : ∀ x ∈ w, ok' x = true) : Walk es ok' w s t := by
  induction h with
  | refl _ => exact .refl (hw _ (by simp))
  | step _ he _ ih =>
    exact .step (hw _ (by simp)) he (ih fun x hx => hw x (List.mem_cons_of_mem _ hx))

/-- A path from a listed state, over edges that end in listed states, ends
in a listed state. -/
theorem Walk.right_mem {es : List (S × S)} {ok : S → Bool} {w : List S} {s t : S}
    {states : List S} (hcl : ∀ e ∈ es, e.2 ∈ states) (h : Walk es ok w s t)
    (hs : s ∈ states) : t ∈ states := by
  induction h with
  | refl _ => exact hs
  | step _ he _ ih => exact ih (hcl _ he)

/-! ## The reached set, by rounds -/

/-- One round: a state is reached when it is allowed and was reached, or
an edge leads to it from a state that was. -/
def grow (es : List (S × S)) (ok : S → Bool) (seen : S → Bool) : S → Bool :=
  fun t => ok t && (seen t || es.any fun e => decide (e.2 = t) && seen e.1)

/-- The states reached in no change: the start, if it is allowed. -/
def seed (ok : S → Bool) (x : S) : S → Bool :=
  fun t => decide (t = x) && ok t

/-- The states reached after `k` rounds from `x`. -/
def iter (es : List (S × S)) (ok : S → Bool) (x : S) : Nat → S → Bool
  | 0 => seed ok x
  | k + 1 => grow es ok (iter es ok x k)

/-- A state reached is allowed. -/
theorem iter_ok (es : List (S × S)) (ok : S → Bool) (x : S) (k : Nat) (t : S)
    (h : iter es ok x k t = true) : ok t = true := by
  cases k with
  | zero => simp [iter, seed] at h; exact h.2
  | succ k => simp [iter, grow] at h; exact h.1

/-- A round never loses a state. -/
theorem iter_succ (es : List (S × S)) (ok : S → Bool) (x : S) (k : Nat) (t : S)
    (h : iter es ok x k t = true) : iter es ok x (k + 1) t = true := by
  have hok := iter_ok es ok x k t h
  simp [iter, grow, hok, h]

/-- Later rounds hold what earlier ones reached. -/
theorem iter_mono (es : List (S × S)) (ok : S → Bool) (x : S) {j k : Nat} (hjk : j ≤ k) (t : S)
    (h : iter es ok x j t = true) : iter es ok x k t = true := by
  obtain ⟨d, rfl⟩ := Nat.exists_eq_add_of_le hjk
  induction d with
  | zero => exact h
  | succ d ih => exact iter_succ es ok x (j + d) t (ih (by omega))

/-- A state reached by rounds ends a path from the start. -/
theorem iter_sound (es : List (S × S)) (ok : S → Bool) (x : S) (k : Nat) (t : S)
    (h : iter es ok x k t = true) : ∃ w, Walk es ok w x t := by
  induction k generalizing t with
  | zero =>
    simp [iter, seed] at h
    obtain ⟨rfl, hok⟩ := h
    exact ⟨[t], .refl hok⟩
  | succ k ih =>
    simp only [iter, grow, Bool.and_eq_true, Bool.or_eq_true, List.any_eq_true,
      decide_eq_true_eq] at h
    obtain ⟨hok, h | ⟨e, he, hed, hs⟩⟩ := h
    · exact ih t h
    · obtain ⟨w, hw⟩ := ih e.1 hs
      refine ⟨w ++ [t], ?_⟩
      have := hw.snoc (t := t) (by rw [← hed]; exact he) hok
      exact this

/-- A round adds no listed state: the reached set is closed. -/
def Stable (es : List (S × S)) (ok : S → Bool) (x : S) (states : List S) (k : Nat) : Prop :=
  ∀ t ∈ states, grow es ok (iter es ok x k) t = true → iter es ok x k t = true

/-- Counting: a predicate that holds of more of a list is true of more
elements. -/
theorem countP_lt_of {p q : S → Bool} (l : List S) (h : ∀ x ∈ l, p x = true → q x = true)
    {x : S} (hx : x ∈ l) (hq : q x = true) (hp : p x = false) :
    l.countP p < l.countP q := by
  induction l with
  | nil => simp at hx
  | cons y ys ih =>
    have hys : ∀ z ∈ ys, p z = true → q z = true := fun z hz => h z (List.mem_cons_of_mem _ hz)
    have hmono : ys.countP p ≤ ys.countP q := List.countP_mono_left hys
    rcases List.mem_cons.mp hx with rfl | hx
    · simp [hq, hp]; omega
    · have := ih hys hx
      by_cases hyp : p y = true
      · have hyq := h y (by simp) hyp
        simp [hyp, hyq]; omega
      · simp only [List.countP_cons, hyp]
        by_cases hyq : q y = true <;> simp [hyq] <;> omega

/-- Fuel equal to the number of states reaches a fixed point: some round
before then adds no listed state. -/
theorem exists_stable (es : List (S × S)) (ok : S → Bool) (x : S) (states : List S)
    (hx : x ∈ states) (hok : ok x = true) :
    ∃ j, j < states.length ∧ Stable es ok x states j := by
  refine Classical.byContradiction fun hno0 => ?_
  have hno : ∀ j, j < states.length → ¬ Stable es ok x states j :=
    fun j hj hs => hno0 ⟨j, hj, hs⟩
  have key : ∀ k, k ≤ states.length → k + 1 ≤ states.countP (iter es ok x k) := by
    intro k
    induction k with
    | zero =>
      intro _
      have : 0 < states.countP (iter es ok x 0) :=
        List.countP_pos_iff.mpr ⟨x, hx, by simp [iter, seed, hok]⟩
      omega
    | succ k ih =>
      intro hk
      have ih := ih (by omega)
      have hns := hno k (by omega)
      have hex : ∃ t, t ∈ states ∧ grow es ok (iter es ok x k) t = true ∧
          ¬ iter es ok x k t = true := by
        refine Classical.byContradiction fun hne => ?_
        apply hns
        intro t ht hg
        refine Classical.byContradiction fun hn => ?_
        exact hne ⟨t, ht, hg, hn⟩
      obtain ⟨t, ht, hg, hn⟩ := hex
      have hlt := countP_lt_of (p := iter es ok x k) (q := iter es ok x (k + 1)) states
        (fun z _ hz => iter_succ es ok x k z hz) ht hg (by simpa using hn)
      omega
  have h1 := key states.length (Nat.le_refl _)
  have h2 := List.countP_le_length (p := iter es ok x states.length) (l := states)
  omega

/-- At a fixed point the reached set holds every state a path from a
reached state arrives at. -/
theorem stable_closed (es : List (S × S)) (ok : S → Bool) (x : S) (states : List S) {j : Nat}
    (hs : Stable es ok x states j) (hcl : ∀ e ∈ es, e.2 ∈ states) {w : List S} {s y : S}
    (h : Walk es ok w s y) (hsr : iter es ok x j s = true) : iter es ok x j y = true := by
  induction h with
  | refl _ => exact hsr
  | @step s t u w hos he hw ih =>
    apply ih
    apply hs t (hcl _ he)
    have hot := hw.ok_left
    simp only [grow, Bool.and_eq_true, Bool.or_eq_true, List.any_eq_true, decide_eq_true_eq]
    exact ⟨hot, Or.inr ⟨(s, t), he, rfl, hsr⟩⟩

/-- Fuel equal to the number of states is enough: a state a path reaches
is reached within as many rounds as there are states. -/
theorem iter_complete (es : List (S × S)) (ok : S → Bool) (x : S) (states : List S)
    (hcl : ∀ e ∈ es, e.2 ∈ states) (hx : x ∈ states) {w : List S} {y : S}
    (h : Walk es ok w x y) : iter es ok x states.length y = true := by
  obtain ⟨j, hj, hs⟩ := exists_stable es ok x states hx h.ok_left
  have h0 : iter es ok x j x = true :=
    iter_mono es ok x (Nat.zero_le j) x (by simp [iter, seed, h.ok_left])
  exact iter_mono es ok x (Nat.le_of_lt hj) y (stable_closed es ok x states hs hcl h h0)

/-- Whether `b` is reached from `a` over `es`, through allowed states: the
rounds, with fuel equal to the number of states. -/
def reaches (es : List (S × S)) (states : List S) (ok : S → Bool) (a b : S) : Bool :=
  iter es ok a states.length b

/-- The search is sound and complete: `b` is reached exactly when a path
from `a` to it exists, and the path is a witness. -/
theorem reaches_iff (es : List (S × S)) (states : List S) (ok : S → Bool) (a b : S)
    (hcl : ∀ e ∈ es, e.2 ∈ states) (ha : a ∈ states) :
    reaches es states ok a b = true ↔ ∃ w, Walk es ok w a b :=
  ⟨iter_sound es ok a _ b, fun ⟨_, h⟩ => iter_complete es ok a states hcl ha h⟩

/-! ## A lifecycle's written changes -/

/-- The changes a lifecycle writes between listed states, as edges. -/
def edges (l : Life S) (states : List S) : List (S × S) :=
  states.flatMap fun s =>
    (states.filter fun t => decide (l.way s t ≠ .none)).map fun t => (s, t)

/-- The states a table names are listed. -/
def Covers (l : Life S) (states : List S) : Prop :=
  ∀ s t, l.way s t ≠ .none → s ∈ states ∧ t ∈ states

/-- An edge is a written change between listed states. -/
theorem mem_edges (l : Life S) (states : List S) (s t : S) :
    (s, t) ∈ edges l states ↔ s ∈ states ∧ t ∈ states ∧ l.way s t ≠ .none := by
  simp only [edges, List.mem_flatMap, List.mem_map, List.mem_filter, decide_eq_true_eq,
    Prod.mk.injEq]
  constructor
  · rintro ⟨s', hs', t', ⟨ht', hw⟩, rfl, rfl⟩; exact ⟨hs', ht', hw⟩
  · rintro ⟨hs, ht, hw⟩; exact ⟨s, hs, t, ⟨ht, hw⟩, rfl, rfl⟩

/-- Edges end in listed states. -/
theorem edges_closed (l : Life S) (states : List S) : ∀ e ∈ edges l states, e.2 ∈ states := by
  rintro ⟨s, t⟩ he
  exact ((mem_edges l states s t).mp he).2.1

/-- A written sequence of changes is a path over the edges, and the other
way: law T's `Along` is a path of the lifecycle's edges. -/
theorem along_iff_walk (l : Life S) (states : List S) (hc : Covers l states) (s t : S) :
    Life.Along l s t ↔ ∃ w, Walk (edges l states) (fun _ => true) w s t := by
  constructor
  · intro h
    induction h with
    | refl s => exact ⟨[s], .refl rfl⟩
    | @step s t u hw _ ih =>
      obtain ⟨w, hw'⟩ := ih
      exact ⟨s :: w, .step rfl ((mem_edges l states s t).mpr ⟨(hc s t hw).1, (hc s t hw).2, hw⟩) hw'⟩
  · rintro ⟨w, h⟩
    induction h with
    | refl _ => exact .refl _
    | step _ he _ ih => exact .step ((mem_edges l states _ _).mp he).2.2 ih

/-! ## The three invariants -/

/-- No path from `a` to `b`: holds when `b` is not reached. -/
def noPath (l : Life S) (states : List S) (a b : S) : Bool :=
  !reaches (edges l states) states (fun _ => true) a b

/-- A final state can be reached from `a`: holds when one is reached. -/
def canFinish (l : Life S) (states : List S) (a : S) : Bool :=
  states.any fun t => reaches (edges l states) states (fun _ => true) a t && l.final t

/-- Every path from `a` to `b` visits `z`: holds when `b` is not reached
from `a` by states other than `z`. -/
def passesVia (l : Life S) (states : List S) (a b z : S) : Bool :=
  !reaches (edges l states) states (fun t => decide (t ≠ z)) a b

/-- `never` holds exactly when no sequence of written changes leads from
`a` to `b`. -/
theorem noPath_iff (l : Life S) (states : List S) (hc : Covers l states) {a : S} (ha : a ∈ states)
    (b : S) : noPath l states a b = true ↔ ¬ Life.Along l a b := by
  unfold noPath
  rw [Bool.not_eq_true', ← Bool.not_eq_true, reaches_iff _ _ _ _ _ (edges_closed l states) ha,
    along_iff_walk l states hc]

/-- A broken `never` has a witness: a path of written changes from `a` to
`b`, each state a step, that is a real `Along` path. -/
theorem noPath_witness (l : Life S) (states : List S) (hc : Covers l states) {a : S}
    (ha : a ∈ states) (b : S) (h : noPath l states a b = false) :
    ∃ w, Walk (edges l states) (fun _ => true) w a b ∧ Life.Along l a b := by
  have : ¬ noPath l states a b = true := by simp [h]
  rw [noPath_iff l states hc ha, Classical.not_not] at this
  obtain ⟨w, hw⟩ := (along_iff_walk l states hc a b).mp this
  exact ⟨w, hw, this⟩

/-- `reachesFinal` holds exactly when some sequence of written changes
leads from `a` to a final state (possibly none: `a` is final). -/
theorem canFinish_iff (l : Life S) (states : List S) (hc : Covers l states) {a : S}
    (ha : a ∈ states) :
    canFinish l states a = true ↔ ∃ t, Life.Along l a t ∧ l.final t = true := by
  unfold canFinish
  simp only [List.any_eq_true, Bool.and_eq_true]
  constructor
  · rintro ⟨t, _, hr, hf⟩
    obtain ⟨w, hw⟩ := (reaches_iff _ _ _ _ _ (edges_closed l states) ha).mp hr
    exact ⟨t, (along_iff_walk l states hc a t).mpr ⟨w, hw⟩, hf⟩
  · rintro ⟨t, hal, hf⟩
    obtain ⟨w, hw⟩ := (along_iff_walk l states hc a t).mp hal
    exact ⟨t, hw.right_mem (edges_closed l states) ha,
      (reaches_iff _ _ _ _ _ (edges_closed l states) ha).mpr ⟨w, hw⟩, hf⟩

/-- A state with no way to a final state: when `reachesFinal` fails,
nothing `a` can reach is final. -/
theorem canFinish_fails (l : Life S) (states : List S) (hc : Covers l states) {a : S}
    (ha : a ∈ states) (h : canFinish l states a = false) :
    ∀ t, Life.Along l a t → l.final t = false := by
  intro t hal
  have hn : ¬ canFinish l states a = true := by simp [h]
  rw [canFinish_iff l states hc ha] at hn
  cases hf : l.final t
  · rfl
  · exact absurd ⟨t, hal, hf⟩ hn

/-- `through` holds exactly when every path of written changes from `a`
to `b` visits `z`. -/
theorem passesVia_iff (l : Life S) (states : List S) (hc : Covers l states) {a : S}
    (ha : a ∈ states) (b z : S) :
    passesVia l states a b z = true ↔
      ∀ w, Walk (edges l states) (fun _ => true) w a b → z ∈ w := by
  unfold passesVia
  rw [Bool.not_eq_true', ← Bool.not_eq_true,
    reaches_iff _ _ _ _ _ (edges_closed l states) ha]
  constructor
  · intro hn w hw
    refine Classical.byContradiction fun hz => ?_
    apply hn
    exact ⟨w, hw.mono_ok fun x hx => by
      simp only [decide_eq_true_eq]; rintro rfl; exact hz hx⟩
  · rintro h ⟨w, hw⟩
    have := h w (hw.mono_ok fun _ _ => rfl)
    have hz := hw.ok_all z this
    simp at hz

/-- A broken `through` has a witness: a path of written changes from `a`
to `b` that never visits `z`, a real `Along` path. -/
theorem passesVia_witness (l : Life S) (states : List S) (hc : Covers l states) {a : S}
    (ha : a ∈ states) (b z : S) (h : passesVia l states a b z = false) :
    ∃ w, Walk (edges l states) (fun _ => true) w a b ∧ z ∉ w ∧ Life.Along l a b := by
  have hn : ¬ passesVia l states a b z = true := by simp [h]
  rw [passesVia_iff l states hc ha] at hn
  have hex : ∃ w, Walk (edges l states) (fun _ => true) w a b ∧ z ∉ w := by
    refine Classical.byContradiction fun hne => ?_
    apply hn
    intro w hw
    refine Classical.byContradiction fun hz => ?_
    exact hne ⟨w, hw, hz⟩
  obtain ⟨w, hw, hz⟩ := hex
  exact ⟨w, hw, hz, (along_iff_walk l states hc a b).mpr ⟨w, hw⟩⟩

/-- A lifecycle invariant a team declares. -/
inductive Inv (S : Type) where
  /-- No path from one state to another. -/
  | never (a b : S)
  /-- A final state can be reached from a state. -/
  | reachesFinal (a : S)
  /-- Every path from one state to another visits a third. -/
  | through (a b z : S)

/-- Whether an invariant holds of a lifecycle. -/
def Inv.holds (l : Life S) (states : List S) : Inv S → Bool
  | .never a b => noPath l states a b
  | .reachesFinal a => canFinish l states a
  | .through a b z => passesVia l states a b z

/-- The state an invariant starts from. -/
def Inv.start : Inv S → S
  | .never a _ => a
  | .reachesFinal a => a
  | .through a _ _ => a

/-- Whether an invariant is broken: a sequence of written changes it
forbids, or, for `reachesFinal`, no sequence ending final. -/
def Inv.Broken (l : Life S) (states : List S) : Inv S → Prop
  | .never a b => Life.Along l a b
  | .reachesFinal a => ∀ t, Life.Along l a t → l.final t = false
  | .through a b z =>
    ∃ w, Walk (edges l states) (fun _ => true) w a b ∧ z ∉ w

/-- Sound and complete: an invariant holds exactly when no sequence of
written changes breaks it. -/
theorem Inv.holds_iff (l : Life S) (states : List S) (hc : Covers l states) (i : Inv S)
    (ha : i.start ∈ states) : i.holds l states = true ↔ ¬ i.Broken l states := by
  cases i with
  | never a b => exact noPath_iff l states hc ha b
  | reachesFinal a =>
    simp only [Inv.holds, Inv.Broken]
    rw [canFinish_iff l states hc (a := a) ha]
    constructor
    · rintro ⟨t, hal, hf⟩ h
      have := h t hal
      simp_all
    · intro h
      refine Classical.byContradiction fun hno => ?_
      apply h
      intro t hal
      cases hf : l.final t
      · rfl
      · exact absurd ⟨t, hal, hf⟩ hno
  | through a b z =>
    simp only [Inv.holds, Inv.Broken]
    rw [passesVia_iff l states hc (a := a) ha]
    constructor
    · intro h ⟨w, hw, hz⟩
      exact hz (h w hw)
    · intro h w hw
      refine Classical.byContradiction fun hz => ?_
      exact h ⟨w, hw, hz⟩

end Invariant

end Calculus
