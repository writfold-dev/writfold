/-! A flow as obligations over a trace and across the knowledge-base boundary: the laws that
Writfold's proofs do not hold yet.
Beside `../2026-12-27-followed-flows.md`. Core Lean 4.35 only, no `sorry`.
Checked by `sh check.sh lean` (together with twelve planted mistakes in `mutants.py`).
The laws that exist (`admit_pass_iff`, `more_never_admits`, `unknown_never_passes`,
`stale_load_never_meets`, `flow_adds_no_pass`, `stop_bounded`) are restated here only as far
as the new ones (`no_deadlock`, `next_allowed_and_nearer`, `disjoint_children_survive_merge`,
`stratified_no_deadlock`, `loop_proves_no_claim`) need them. -/
namespace FollowedFlow

/-- An event of the trace, newest first. A step is a number; a larger number is a later
step. `did s`: the host reported step `s` at the bytes of now. `moved s`: what step `s` is
about changed (a guideline was edited, the state moved on). `cut`: the window closes
(a compaction, or a new prompt for an obligation that is owed since the prompt). -/
inductive Ev where
  | did (step : Nat)
  | moved (step : Nat)
  | cut
  deriving DecidableEq, Repr

abbrev Trace := List Ev

/-- Step `s` holds: a report of it is found before any change of its subject and before
the window's edge. -/
def holds (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || holds s r
  | .moved t :: r => t != s && holds s r
  | .cut :: _ => false

/-- The guard at an effect that owes `owes`. -/
def guard (owes : List Nat) (τ : Trace) : Bool := owes.all (fun s => holds s τ)

/-- L1. An effect passes exactly when every obligation holds at that moment. -/
theorem guard_pass_iff (owes : List Nat) (τ : Trace) :
    guard owes τ = true ↔ ∀ s ∈ owes, holds s τ = true := by
  simp [guard]

/-- L2. Flows compose by putting their rows together, and more rows never let more through.
Entering a flow is adding rows, so an entry only narrows. -/
theorem more_never_passes (a b : List Nat) (τ : Trace) :
    guard (a ++ b) τ = true → guard a τ = true := by
  simp only [guard_pass_iff]
  intro h s hs
  exact h s (List.mem_append_left b hs)

/-- L3. A stale step does not count. -/
theorem stale_never_counts (s : Nat) (τ : Trace) : holds s (.moved s :: τ) = false := by
  simp [holds]

/-- L3'. Nothing from before the window's edge counts: a narrower window never lets more
through. -/
theorem cut_forgets (s : Nat) (τ : Trace) : holds s (.cut :: τ) = false := rfl

theorem did_keeps (s t : Nat) (τ : Trace) (h : holds s τ = true) :
    holds s (.did t :: τ) = true := by
  simp [holds, h]

theorem did_meets (s : Nat) (τ : Trace) : holds s (.did s :: τ) = true := by
  simp [holds]

/-- A plan of steps, each admitted at its own moment: step `s` is itself an effect, guarded
by `rows s`. -/
def admitted (rows : Nat → List Nat) : List Nat → Trace → Bool
  | [], _ => true
  | s :: rest, τ => guard (rows s) τ && admitted rows rest (.did s :: τ)

/-- The trace after a plan. -/
def after : List Nat → Trace → Trace
  | [], τ => τ
  | s :: rest, τ => after rest (.did s :: τ)

theorem admitted_snoc (rows : Nat → List Nat) (plan : List Nat) (n : Nat) (τ : Trace) :
    admitted rows (plan ++ [n]) τ = (admitted rows plan τ && guard (rows n) (after plan τ)) := by
  induction plan generalizing τ with
  | nil => simp [admitted, after]
  | cons s rest ih => simp [admitted, after, ih, Bool.and_assoc]

theorem after_snoc (plan : List Nat) (n : Nat) (τ : Trace) :
    after (plan ++ [n]) τ = .did n :: after plan τ := by
  induction plan generalizing τ with
  | nil => rfl
  | cons s rest ih => simp [after, ih]

theorem prefix_reachable (rows : Nat → List Nat) (h : ∀ s, ∀ t ∈ rows s, t < s)
    (n : Nat) (τ : Trace) :
    ∃ plan, plan.length = n ∧ admitted rows plan τ = true ∧
      ∀ t, t < n → holds t (after plan τ) = true := by
  induction n with
  | zero => exact ⟨[], rfl, rfl, fun t ht => absurd ht (Nat.not_lt_zero t)⟩
  | succ n ih =>
    obtain ⟨plan, hlen, hadm, hall⟩ := ih
    refine ⟨plan ++ [n], by simp [hlen], ?_, ?_⟩
    · rw [admitted_snoc, hadm, Bool.true_and, guard_pass_iff]
      intro t ht
      exact hall t (h n t ht)
    · intro t ht
      rw [after_snoc]
      cases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ ht) with
      | inl hlt => exact did_keeps t n _ (hall t hlt)
      | inr heq => subst heq; exact did_meets t _

/-- L5, new. No deadlock: when every step owes only earlier steps, then from ANY trace
(stale, cut, empty) there is a plan of at most `s` steps, each admitted when it is made,
after which the effect `s` passes. So a refusal can always name a next step that will
itself not be refused. The premises are what a lint has to check: the "owes" relation has
no cycle, counting what each step itself does as an effect (`rows t` guards step `t`); no
step is a `moved` of another; and no `cut` falls inside the plan (the texts one write owes
live must fit what a compaction keeps). It does not say that a step succeeds. -/
theorem no_deadlock (rows : Nat → List Nat) (h : ∀ s, ∀ t ∈ rows s, t < s)
    (s : Nat) (τ : Trace) :
    ∃ plan, plan.length = s ∧ admitted rows plan τ = true ∧
      guard (rows s) (after plan τ) = true := by
  obtain ⟨plan, hlen, hadm, hall⟩ := prefix_reachable rows h s τ
  exact ⟨plan, hlen, hadm, (guard_pass_iff _ _).mpr (fun t ht => hall t (h s t ht))⟩

/-- The premise is needed: two steps that owe each other. Neither can be made first. -/
def cyc : Nat → List Nat
  | 1 => [2]
  | 2 => [1]
  | _ => []

example : admitted cyc [1] [] = false ∧ admitted cyc [2] [] = false ∧
    admitted cyc [3, 1] [] = false := by decide

/-! ### L5': The named next step is allowed and leads nearer -/

/-- First obligation in `owes` that does not hold now. -/
def firstUnmet (τ : Trace) : List Nat → Option Nat
  | [] => none
  | s :: rest => if holds s τ then firstUnmet τ rest else some s

theorem firstUnmet_none_iff (τ : Trace) :
    ∀ owes : List Nat, firstUnmet τ owes = none ↔ guard owes τ = true
  | [] => by simp [firstUnmet, guard]
  | s :: rest => by
    simp only [firstUnmet, guard, List.all_cons]
    cases hs : holds s τ with
    | true => simpa [guard] using firstUnmet_none_iff τ rest
    | false => simp

theorem firstUnmet_some (τ : Trace) :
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

/-- Walk down the first unmet obligation until reaching one whose own obligations all hold. -/
def nextStep (rows : Nat → List Nat) : Nat → Nat → Trace → Option Nat
  | 0, _, _ => none
  | fuel + 1, s, τ =>
    match firstUnmet τ (rows s) with
    | none => none
    | some t =>
      match firstUnmet τ (rows t) with
      | none => some t
      | some _ => nextStep rows fuel t τ

theorem nextStep_spec (rows : Nat → List Nat) (h : ∀ x, ∀ y ∈ rows x, y < x) :
    ∀ fuel s τ, s ≤ fuel → guard (rows s) τ = false →
      ∃ u, nextStep rows fuel s τ = some u ∧ u < s ∧ holds u τ = false ∧ guard (rows u) τ = true
  | 0, s, τ, hs, hg => by
    have hs0 : s = 0 := Nat.eq_zero_of_le_zero hs
    subst hs0
    cases hm : firstUnmet τ (rows 0) with
    | none =>
      have htrue := (firstUnmet_none_iff τ (rows 0)).mp hm
      rw [htrue] at hg
      contradiction
    | some t =>
      obtain ⟨ht, _⟩ := firstUnmet_some τ (rows 0) t hm
      exact absurd (h 0 t ht) (Nat.not_lt_zero t)
  | fuel + 1, s, τ, hs, hg => by
    cases hm1 : firstUnmet τ (rows s) with
    | none =>
      have htrue := (firstUnmet_none_iff τ (rows s)).mp hm1
      rw [htrue] at hg
      contradiction
    | some t =>
      obtain ⟨ht_mem, ht_holds⟩ := firstUnmet_some τ (rows s) t hm1
      have hts : t < s := h s t ht_mem
      have htf : t ≤ fuel := Nat.le_of_lt_succ (Nat.lt_of_lt_of_le hts hs)
      cases hm2 : firstUnmet τ (rows t) with
      | none =>
        refine ⟨t, ?_, hts, ht_holds, (firstUnmet_none_iff τ (rows t)).mp hm2⟩
        simp [nextStep, hm1, hm2]
      | some _ =>
        have hgt : guard (rows t) τ = false := by
          cases hgb : guard (rows t) τ with
          | false => rfl
          | true =>
            have hnone := (firstUnmet_none_iff τ (rows t)).mpr hgb
            rw [hnone] at hm2
            contradiction
        obtain ⟨u, hu_eq, hut, hu_holds, hu_guard⟩ := nextStep_spec rows h fuel t τ htf hgt
        refine ⟨u, ?_, Nat.lt_trans hut hts, hu_holds, hu_guard⟩
        simp [nextStep, hm1, hm2, hu_eq]

/-- Number of steps below `n` that do not hold now. -/
def unmetBelow : Nat → Trace → Nat
  | 0, _ => 0
  | n + 1, τ => unmetBelow n τ + if holds n τ then 0 else 1

theorem stepPenalty_did_le (n u : Nat) (τ : Trace) :
    (if holds n (.did u :: τ) then 0 else 1) ≤ (if holds n τ then 0 else 1) := by
  cases hn : holds n τ with
  | true =>
    have hd : holds n (.did u :: τ) = true := did_keeps n u τ hn
    simp [hd]
  | false =>
    cases hd : holds n (.did u :: τ) <;> simp

theorem unmetBelow_did_le : ∀ (n u : Nat) (τ : Trace),
    unmetBelow n (.did u :: τ) ≤ unmetBelow n τ
  | 0, _, _ => Nat.le_refl 0
  | n + 1, u, τ =>
    Nat.add_le_add (unmetBelow_did_le n u τ) (stepPenalty_did_le n u τ)

theorem unmetBelow_did_lt : ∀ (n u : Nat) (τ : Trace),
    u < n → holds u τ = false → unmetBelow n (.did u :: τ) < unmetBelow n τ
  | 0, u, _, hu, _ => absurd hu (Nat.not_lt_zero u)
  | n + 1, u, τ, hu, hh => by
    cases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ hu) with
    | inl hlt =>
      exact Nat.add_lt_add_of_lt_of_le
        (unmetBelow_did_lt n u τ hlt hh)
        (stepPenalty_did_le n u τ)
    | inr heq =>
      subst heq
      have hd : holds u (.did u :: τ) = true := did_meets u τ
      simp only [unmetBelow, hd, hh]
      exact Nat.lt_succ_of_le (unmetBelow_did_le u u τ)

/-- The step a refusal names next. -/
def next (rows : Nat → List Nat) (s : Nat) (τ : Trace) : Option Nat :=
  nextStep rows s s τ

/-- L5'. When effect `s` is refused and steps owe only earlier steps, `next rows s τ` names an
earlier step `u` whose own guard passes right now and whose execution strictly reduces the
remaining unmet steps below `s`. -/
theorem next_allowed_and_nearer (rows : Nat → List Nat) (h : ∀ x, ∀ y ∈ rows x, y < x)
    (s : Nat) (τ : Trace) (href : guard (rows s) τ = false) :
    ∃ u, next rows s τ = some u ∧ guard (rows u) τ = true ∧
      unmetBelow s (.did u :: τ) < unmetBelow s τ := by
  obtain ⟨u, hnext, hus, hholds, hguard⟩ := nextStep_spec rows h s s τ (Nat.le_refl s) href
  exact ⟨u, hnext, hguard, unmetBelow_did_lt s u τ hus hholds⟩

/-! ### Durable standing and waivers -/

/-- A step was reached: the host recorded it on the run when it saw the witness. That is
history: neither a cut nor a later change of the step's subject undoes it. -/
def reached (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || reached s r
  | _ :: r => reached s r

/-- A recorded step stands: it was reached and its subject has not changed since. A cut
does not touch it. (Carbon, round 2: a commit that trusted `reached` alone would take
bytes changed after the check.) -/
def stands (s : Nat) : Trace → Bool
  | [] => false
  | .did t :: r => t == s || stands s r
  | .moved t :: r => t != s && stands s r
  | .cut :: r => stands s r

/-- The guard of a durable act (a commit, a push): it owes steps that stand. -/
def guardD (owes : List Nat) (τ : Trace) : Bool := owes.all (fun s => stands s τ)

/-- Done is history: no later event undoes a reached step. -/
theorem reached_is_history (s : Nat) (e : Ev) (τ : Trace) (h : reached s τ = true) :
    reached s (e :: τ) = true := by
  cases e <;> simp [reached, h]

/-- What holds now was reached: the live reading is the narrower one. -/
theorem live_was_reached (s : Nat) (τ : Trace) (h : holds s τ = true) : reached s τ = true := by
  induction τ with
  | nil => simp [holds] at h
  | cons e r ih =>
    cases e with
    | did t =>
      simp only [holds, Bool.or_eq_true] at h
      simp only [reached, Bool.or_eq_true]
      exact h.elim Or.inl (fun hr => Or.inr (ih hr))
    | moved t =>
      simp only [holds, Bool.and_eq_true] at h
      simpa [reached] using ih h.2
    | cut => simp [holds] at h

/-- L9. A cut never changes the verdict of an act that owes recorded steps only: a
compaction before the commit does not make the agent load everything again. -/
theorem cut_never_turns_durable (owes : List Nat) (τ : Trace) :
    guardD owes (.cut :: τ) = guardD owes τ := by
  simp [guardD, stands]

/-- L9'. A change of the step's subject does: the check is owed again. -/
theorem moved_turns_durable (s : Nat) (τ : Trace) : stands s (.moved s :: τ) = false := by
  simp [stands]

/-- History is not enough for a commit: checked, then changed. -/
example : reached 5 [.moved 5, .did 5] = true ∧ stands 5 [.moved 5, .did 5] = false := by decide

/-- A person's waiver names obligations; the guard passes them and nothing else. -/
def guardW (owes waived : List Nat) (τ : Trace) : Bool :=
  owes.all (fun s => waived.contains s || holds s τ)

/-- L6. With no waiver the guard is the guard. -/
theorem no_waiver_is_guard (owes : List Nat) (τ : Trace) : guardW owes [] τ = guard owes τ := by
  simp [guardW, guard]

/-- L6'. A pass on a waiver accounts for itself: each obligation held or was named. -/
theorem waiver_names_what_it_passes (owes waived : List Nat) (τ : Trace)
    (h : guardW owes waived τ = true) : ∀ s ∈ owes, holds s τ = true ∨ s ∈ waived := by
  intro s hs
  have := (List.all_eq_true.mp h) s hs
  simp at this
  cases this with
  | inl hw => exact Or.inr hw
  | inr hh => exact Or.inl hh

/-! ### L10: Two children on disjoint file scopes -/

/-- Whether two file lists share no member. -/
def disjoint (a b : List Nat) : Bool :=
  a.all (fun x => !b.contains x)

/-- Whether changing `touched` moves step `s`, whose evidence reads `reads s`. -/
def touchesStep (reads : Nat → List Nat) (touched : List Nat) (s : Nat) : Bool :=
  (reads s).any (fun f => touched.contains f)

/-- Invalidation events emitted for `watched` steps when `touched` files change. -/
def invalidations (reads : Nat → List Nat) (touched : List Nat) (watched : List Nat) : Trace :=
  (watched.filter (touchesStep reads touched)).map Ev.moved

/-- Merging two children (`c₁` touching `files₁`, `c₂` touching `files₂`) onto `τ₀`. -/
def mergeChildren (reads : Nat → List Nat) (watched : List Nat)
    (c₁ : Trace) (files₁ : List Nat) (c₂ : Trace) (files₂ : List Nat) (τ₀ : Trace) : Trace :=
  c₂ ++ invalidations reads files₂ watched ++ c₁ ++ invalidations reads files₁ watched ++ τ₀

theorem disjoint_no_common {a b : List Nat} (hd : disjoint a b = true)
    {x : Nat} (ha : x ∈ a) (hb : x ∈ b) : False := by
  have h1 := (List.all_eq_true.mp hd) x ha
  simp [hb] at h1

theorem touchesStep_false_of_disjoint (reads : Nat → List Nat)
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

theorem stands_preserved_unless_moved (s : Nat) :
    ∀ (pfx τ : Trace), (∀ t, .moved t ∈ pfx → t ≠ s) → stands s τ = true →
      stands s (pfx ++ τ) = true
  | [], _, _, hs => hs
  | e :: rest, τ, hno, hs => by
    have htail : stands s (rest ++ τ) = true :=
      stands_preserved_unless_moved s rest τ (fun t ht => hno t (by simp [ht])) hs
    cases e with
    | did t => simp [stands, htail]
    | cut => simp [stands, htail]
    | moved t =>
      have hne : t ≠ s := hno t (by simp)
      have hbne : (t != s) = true := bne_iff_ne.mpr hne
      simp [stands, hbne, htail]

theorem stands_append_left (s : Nat) :
    ∀ (c rest : Trace), stands s c = true → stands s (c ++ rest) = true
  | [], _, h => by simp [stands] at h
  | .did t :: r, rest, h => by
    simp only [stands, Bool.or_eq_true] at h
    simp only [List.cons_append, stands, Bool.or_eq_true]
    exact h.elim Or.inl (fun hr => Or.inr (stands_append_left s r rest hr))
  | .moved t :: r, rest, h => by
    simp only [stands, Bool.and_eq_true] at h
    simp only [List.cons_append, stands, Bool.and_eq_true]
    exact ⟨h.1, stands_append_left s r rest h.2⟩
  | .cut :: r, rest, h => by
    simp only [stands] at h
    simpa [stands] using stands_append_left s r rest h

theorem moved_mem_invalidations {reads : Nat → List Nat} {touched watched : List Nat} {t : Nat}
    (hm : .moved t ∈ invalidations reads touched watched) :
    touchesStep reads touched t = true := by
  simp only [invalidations, List.mem_map, Ev.moved.injEq] at hm
  obtain ⟨u, hu, rfl⟩ := hm
  exact (List.mem_filter.mp hu).2

/-- L10. Evidence of two children on disjoint file scopes survives their merge: child 1's
standing steps (reading inside `scope₁`) are untouched by child 2's writes and moves (inside
`scope₂`), while child 2's own standing steps hold at the head of the merged trace. -/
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
  rw [guardD, List.all_eq_true]
  intro s hs
  cases List.mem_append.mp hs with
  | inl hs₁ =>
    have h1 : stands s (c₁ ++ invalidations reads files₁ watched ++ τ₀) = true :=
      (List.all_eq_true.mp hstand₁) s hs₁
    have hinv : stands s (invalidations reads files₂ watched ++
        (c₁ ++ invalidations reads files₁ watched ++ τ₀)) = true := by
      refine stands_preserved_unless_moved s _ _ ?_ h1
      intro t ht heq
      subst heq
      have htouch := moved_mem_invalidations ht
      have hfalse := touchesStep_false_of_disjoint reads hdisj (hreads₁ t hs₁) hfiles₂
      rw [hfalse] at htouch
      contradiction
    have hc2 : stands s (c₂ ++ (invalidations reads files₂ watched ++
        (c₁ ++ invalidations reads files₁ watched ++ τ₀))) = true := by
      refine stands_preserved_unless_moved s _ _ ?_ hinv
      intro t ht heq
      subst heq
      have htouch := hmoves₂ t ht
      have hfalse := touchesStep_false_of_disjoint reads hdisj (hreads₁ t hs₁) (fun _ hf => hf)
      rw [hfalse] at htouch
      contradiction
    simpa [mergeChildren, List.append_assoc] using hc2
  | inr hs₂ =>
    have h2 : stands s c₂ = true := (List.all_eq_true.mp hstand₂) s hs₂
    simpa [mergeChildren, List.append_assoc] using stands_append_left s c₂ _ h2

/-- L10'. A gate whose subject spans both children's files does not survive the second child's
merge: it is owed again on the merged tree. -/
theorem spanning_gate_owed_after_merge :
    let reads : Nat → List Nat := fun s => if s == 1 then [10] else if s == 2 then [20] else [10, 20]
    let merged := mergeChildren reads [1, 2, 9] [.did 1, .did 9] [10] [.did 2] [20] []
    stands 1 merged = true ∧ stands 2 merged = true ∧ stands 9 merged = false := by
  decide

/-! ### L11: The loop between flows and the knowledge base -/

/-- Who vouches for an entry written during or between runs.
- `localNote`: written in passing (ledger, scratch, hook draft); stays local.
- `model r`: a finding or claim filed by a model in run `r` (or replayed by another model in `r`).
- `gate`: verified by a mechanical gate receipt at the cited subject's bytes.
- `operator`: settled or accepted by a witnessed person (`answer` or `typed`). -/
inductive Provenance where
  | localNote
  | model (run : Nat)
  | gate
  | operator
  deriving DecidableEq, Repr

/-- One entry in or beside the knowledge base: says `fact`, cites `subject` at byte revision
`atRev`, and carries `who` vouches for it. -/
structure Entry where
  fact : Nat
  subject : Nat
  atRev : Nat
  who : Provenance
  deriving DecidableEq, Repr

/-- A proposed change to the active flow table (`step → obligations`), filed by reflection. -/
structure FlowProposal where
  run : Nat
  proposed : Nat → List Nat

/-- State across the loop between flows and the knowledge base. -/
structure KB where
  rev : Nat → Nat
  flow : Nat → List Nat
  entries : List Entry
  proposals : List FlowProposal

/-- Every recorded entry cites a byte revision no newer than its subject's present revision. -/
def kbWellFormed (kb : KB) : Prop :=
  ∀ e ∈ kb.entries, e.atRev ≤ kb.rev e.subject

/-- Provenance that settles a claim for a flow requirement: a gate or a person, never a model's
word alone and never a local note. -/
def Provenance.isSettled : Provenance → Bool
  | .gate => true
  | .operator => true
  | .localNote => false
  | .model _ => false

/-- An entry is fresh while the subject it cites keeps the byte revision it cited. -/
def entryFresh (kb : KB) (e : Entry) : Bool :=
  e.atRev == kb.rev e.subject

/-- Fact `q` stands as settled in `kb`: some entry for `q` has settled provenance and cites a
subject whose bytes have not moved since. -/
def settled (kb : KB) (q : Nat) : Bool :=
  kb.entries.any (fun e => e.fact == q && e.who.isSettled && entryFresh kb e)

/-- Run `r` has recorded a tracked, fresh sourced claim in `kb` (what `grow-kb` asks of the
finishing run, without treating that claim as settled knowledge). -/
def runRecordedClaim (kb : KB) (r : Nat) : Bool :=
  kb.entries.any (fun e => e.who == .model r && entryFresh kb e)

/-- Durable guard across the bridge: every trace obligation of the active flow stands, and every
required KB premise holds as settled and fresh. -/
def bridgeGuard (kb : KB) (act : Nat) (premises : List Nat) (τ : Trace) : Bool :=
  guardD (kb.flow act) τ && premises.all (settled kb)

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

def runKB : List LoopAct → KB → KB
  | [], kb => kb
  | a :: rest, kb => runKB rest (stepKB a kb)

/-- Pure model writes into or beside the KB (notes, claims, cross-run model replays, flow
proposals), with no subject edit. -/
def LoopAct.isModelWrite : LoopAct → Bool
  | .passNote _ _ => true
  | .claim _ _ _ => true
  | .modelSettle _ _ _ => true
  | .proposeFlow _ _ => true
  | _ => false

/-- Actions carrying neither a gate receipt nor an operator witness: model writes and code edits. -/
def LoopAct.isUngrounded : LoopAct → Bool
  | .passNote _ _ => true
  | .claim _ _ _ => true
  | .modelSettle _ _ _ => true
  | .proposeFlow _ _ => true
  | .subjectMoved _ => true
  | .gatePass _ _ => false
  | .operatorSettle _ _ => false
  | .operatorAcceptFlow _ => false

theorem stepKB_wf (a : LoopAct) (kb : KB) (hwf : kbWellFormed kb) :
    kbWellFormed (stepKB a kb) := by
  cases a with
  | passNote q u | claim _ q u | modelSettle _ q u | gatePass q u | operatorSettle q u =>
    intro e he
    cases List.mem_cons.mp he with
    | inl hhead => subst hhead; exact Nat.le_refl _
    | inr htail => exact hwf e htail
  | proposeFlow _ _ | operatorAcceptFlow _ =>
    exact hwf
  | subjectMoved u =>
    intro e he
    simp only [stepKB]
    cases hu : e.subject == u with
    | true =>
      have heq : e.subject = u := beq_iff_eq.mp hu
      have hle : e.atRev ≤ kb.rev u := by simpa [heq] using hwf e he
      simp
      omega
    | false =>
      simp
      exact hwf e he

theorem model_write_step_keeps_settled (a : LoopAct) (kb : KB) (q : Nat)
    (ha : a.isModelWrite = true) :
    settled (stepKB a kb) q = settled kb q ∧ (stepKB a kb).flow = kb.flow := by
  cases a with
  | passNote _ _ | claim _ _ _ | modelSettle _ _ _ =>
    simp [stepKB, settled, Provenance.isSettled, entryFresh]
  | proposeFlow _ _ =>
    simp [stepKB, settled, entryFresh]
  | subjectMoved _ | gatePass _ _ | operatorSettle _ _ | operatorAcceptFlow _ =>
    simp [LoopAct.isModelWrite] at ha

/-- L11a. Across any number of runs, model writes (passing notes, `grow-kb` claims, cross-run
model settlements, and `reflect` flow proposals) change no settled answer and leave the active
flow untouched. -/
theorem model_writes_keep_settled (acts : List LoopAct) (kb : KB) (q : Nat)
    (hacts : ∀ a ∈ acts, a.isModelWrite = true) :
    settled (runKB acts kb) q = settled kb q ∧ (runKB acts kb).flow = kb.flow := by
  induction acts generalizing kb with
  | nil => exact ⟨rfl, rfl⟩
  | cons a rest ih =>
    have hstep := model_write_step_keeps_settled a kb q (hacts a (by simp))
    have hrest := ih (stepKB a kb) (fun b hb => hacts b (by simp [hb]))
    exact ⟨hrest.1.trans hstep.1, hrest.2.trans hstep.2⟩

theorem subjectMoved_narrows_settled (u : Nat) (kb : KB) (q : Nat) (hwf : kbWellFormed kb)
    (hs : settled (stepKB (.subjectMoved u) kb) q = true) :
    settled kb q = true := by
  simp only [settled, stepKB, entryFresh, List.any_eq_true, Bool.and_eq_true] at hs ⊢
  obtain ⟨e, he_mem, ⟨hq, hset⟩, hfresh⟩ := hs
  refine ⟨e, he_mem, ⟨hq, hset⟩, ?_⟩
  cases hu : e.subject == u with
  | false =>
    simpa [hu] using hfresh
  | true =>
    simp only [hu] at hfresh
    have hrev : e.atRev = kb.rev u + 1 := beq_iff_eq.mp (by simpa using hfresh)
    have heq : e.subject = u := beq_iff_eq.mp hu
    have hle : e.atRev ≤ kb.rev u := by simpa [heq] using hwf e he_mem
    omega

/-- L11b. When subject `u` changes bytes, any fact `q` whose entries all cite `u` ceases to
stand as settled — even if a gate or an operator settled it before the edit. -/
theorem moved_subject_stales_settled (u : Nat) (kb : KB) (q : Nat)
    (hwf : kbWellFormed kb)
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

theorem ungrounded_step_no_gain (a : LoopAct) (kb : KB) (q : Nat)
    (hwf : kbWellFormed kb) (ha : a.isUngrounded = true) :
    (settled (stepKB a kb) q = true → settled kb q = true) ∧
      (stepKB a kb).flow = kb.flow := by
  cases a with
  | passNote q₀ u =>
    have h := model_write_step_keeps_settled (.passNote q₀ u) kb q rfl
    exact ⟨fun hs => h.1.symm.trans hs, h.2⟩
  | claim r q₀ u =>
    have h := model_write_step_keeps_settled (.claim r q₀ u) kb q rfl
    exact ⟨fun hs => h.1.symm.trans hs, h.2⟩
  | modelSettle r q₀ u =>
    have h := model_write_step_keeps_settled (.modelSettle r q₀ u) kb q rfl
    exact ⟨fun hs => h.1.symm.trans hs, h.2⟩
  | proposeFlow r f =>
    have h := model_write_step_keeps_settled (.proposeFlow r f) kb q rfl
    exact ⟨fun hs => h.1.symm.trans hs, h.2⟩
  | subjectMoved u =>
    exact ⟨subjectMoved_narrows_settled u kb q hwf, rfl⟩
  | gatePass _ _ | operatorSettle _ _ | operatorAcceptFlow _ =>
    simp [LoopAct.isUngrounded] at ha

/-- L11. The loop makes none of its own claims true: across any number of runs, no sequence of
local notes, model findings, cross-run model settlements, flow proposals and subject edits ever
creates a settled fact or weakens the active flow. Any bridge guard that passes after such a
loop already passed before it. -/
theorem loop_proves_no_claim (acts : List LoopAct) (kb : KB)
    (hwf : kbWellFormed kb) (hacts : ∀ a ∈ acts, a.isUngrounded = true) :
    (∀ q, settled (runKB acts kb) q = true → settled kb q = true) ∧
      (runKB acts kb).flow = kb.flow ∧
      (∀ act premises τ,
        bridgeGuard (runKB acts kb) act premises τ = true →
          bridgeGuard kb act premises τ = true) := by
  have hcore :
      (∀ q, settled (runKB acts kb) q = true → settled kb q = true) ∧
        (runKB acts kb).flow = kb.flow := by
    induction acts generalizing kb with
    | nil => exact ⟨fun _ h => h, rfl⟩
    | cons a rest ih =>
      have hstep_wf : kbWellFormed (stepKB a kb) := stepKB_wf a kb hwf
      have ha : a.isUngrounded = true := hacts a (by simp)
      obtain ⟨htail_set, htail_flow⟩ :=
        ih (stepKB a kb) hstep_wf (fun b hb => hacts b (by simp [hb]))
      refine ⟨fun q hq => ?_, htail_flow.trans (ungrounded_step_no_gain a kb 0 hwf ha).2⟩
      exact (ungrounded_step_no_gain a kb q hwf ha).1 (htail_set q hq)
  refine ⟨hcore.1, hcore.2, ?_⟩
  intro act premises τ hbg
  simp only [bridgeGuard, Bool.and_eq_true, List.all_eq_true] at hbg ⊢
  rw [hcore.2] at hbg
  exact ⟨hbg.1, fun q hq => hcore.1 q (hbg.2 q hq)⟩

/-- L11c. Proposing a change to a flow in `reflect` leaves the active flow unchanged; only a
person's `operatorAcceptFlow` replaces it. -/
theorem proposal_changes_no_flow (r : Nat) (f : Nat → List Nat) (kb : KB) :
    (stepKB (.proposeFlow r f) kb).flow = kb.flow := rfl

/-- A passing local note neither settles a fact nor counts as a run's recorded claim. -/
theorem local_note_meets_nothing (q u r : Nat) (kb : KB) :
    settled (stepKB (.passNote q u) kb) q = settled kb q ∧
      runRecordedClaim (stepKB (.passNote q u) kb) r = runRecordedClaim kb r := by
  simp [stepKB, settled, runRecordedClaim, Provenance.isSettled, entryFresh]

/-- A model's sourced claim meets `learn`'s own window check for that run while leaving every
settled answer unchanged. -/
theorem claim_meets_learn_not_settled (r q u q' : Nat) (kb : KB) :
    runRecordedClaim (stepKB (.claim r q u) kb) r = true ∧
      settled (stepKB (.claim r q u) kb) q' = settled kb q' := by
  simp [stepKB, runRecordedClaim, settled, Provenance.isSettled, entryFresh]

/-! ### L11d: Growing the KB and reflection run as ordinary flows without self-undo -/

/-- Executing step `s` invalidates any watched step whose `reads` overlaps `writes s`, then
records `.did s`. -/
def performStep (reads writes : Nat → List Nat) (watched : List Nat) (s : Nat) (τ : Trace) : Trace :=
  .did s :: (invalidations reads (writes s) watched ++ τ)

def admittedWithWrites (rows reads writes : Nat → List Nat) (watched : List Nat) :
    List Nat → Trace → Bool
  | [], _ => true
  | s :: rest, τ =>
    guard (rows s) τ &&
      admittedWithWrites rows reads writes watched rest (performStep reads writes watched s τ)

def afterWithWrites (reads writes : Nat → List Nat) (watched : List Nat) :
    List Nat → Trace → Trace
  | [], τ => τ
  | s :: rest, τ =>
    afterWithWrites reads writes watched rest (performStep reads writes watched s τ)

theorem admittedWithWrites_snoc (rows reads writes : Nat → List Nat) (watched plan : List Nat)
    (n : Nat) (τ : Trace) :
    admittedWithWrites rows reads writes watched (plan ++ [n]) τ =
      (admittedWithWrites rows reads writes watched plan τ &&
        guard (rows n) (afterWithWrites reads writes watched plan τ)) := by
  induction plan generalizing τ with
  | nil => simp [admittedWithWrites, afterWithWrites]
  | cons s rest ih => simp [admittedWithWrites, afterWithWrites, ih, Bool.and_assoc]

theorem afterWithWrites_snoc (reads writes : Nat → List Nat) (watched plan : List Nat)
    (n : Nat) (τ : Trace) :
    afterWithWrites reads writes watched (plan ++ [n]) τ =
      performStep reads writes watched n (afterWithWrites reads writes watched plan τ) := by
  induction plan generalizing τ with
  | nil => rfl
  | cons s rest ih => simp [afterWithWrites, ih]

theorem holds_preserved_by_invalidations (reads : Nat → List Nat) (touched : List Nat)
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

theorem stands_preserved_by_invalidations (reads : Nat → List Nat) (touched : List Nat)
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

theorem stratified_prefix_reachable (rows reads writes : Nat → List Nat) (watched : List Nat)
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
        obtain ⟨hh, hs⟩ := hall t hlt
        have hno : touchesStep reads (writes n) t = false :=
          touchesStep_false_of_disjoint reads (hdisj n t hlt) (fun _ hf => hf) (fun _ hf => hf)
        refine ⟨?_, ?_⟩
        · exact did_keeps t n _ (holds_preserved_by_invalidations reads (writes n) t _ hno hh watched)
        · have hs' := stands_preserved_by_invalidations reads (writes n) t _ hno hs watched
          simp [performStep, stands, hs']
      | inr heq =>
        subst heq
        simp [performStep, holds, stands]

/-- L11d. When steps owe only earlier steps and no later step writes a subject an earlier step
reads — as `learn` (`grow-kb`, `reflect`) writes run records and claims disjoint from code gates
and pinned `.writfold/` files — an allowed plan reaches `s` and leaves all earlier steps both
live and durably standing. -/
theorem stratified_no_deadlock (rows reads writes : Nat → List Nat) (watched : List Nat)
    (hord : ∀ s, ∀ t ∈ rows s, t < s)
    (hdisj : ∀ s t, t < s → disjoint (reads t) (writes s) = true)
    (s : Nat) (τ : Trace) :
    ∃ plan, plan.length = s ∧ admittedWithWrites rows reads writes watched plan τ = true ∧
      guard (rows s) (afterWithWrites reads writes watched plan τ) = true ∧
      guardD (rows s) (afterWithWrites reads writes watched plan τ) = true := by
  obtain ⟨plan, hlen, hadm, hall⟩ :=
    stratified_prefix_reachable rows reads writes watched hord hdisj s τ
  refine ⟨plan, hlen, hadm, ?_, ?_⟩
  · exact (guard_pass_iff _ _).mpr (fun t ht => (hall t (hord s t ht)).1)
  · rw [guardD, List.all_eq_true]
    intro t ht
    exact (hall t (hord s t ht)).2

/-- Without subject separation — if `learn` (step 1) wrote into the subject `[10]` that
`change` (step 0) verified — running `[0, 1]` is admitted step by step yet undoes step 0's
standing and blocks the final durable check `[0, 1]`. -/
theorem unstratified_learn_undoes_verified :
    let rows : Nat → List Nat := fun s => if s == 1 then [0] else if s == 2 then [0, 1] else []
    let reads : Nat → List Nat := fun s => if s == 0 then [10] else []
    let writes : Nat → List Nat := fun s => if s == 1 then [10] else []
    admittedWithWrites rows reads writes [0, 1] [0, 1] [] = true ∧
      guardD (rows 2) (afterWithWrites reads writes [0, 1] [0, 1] []) = false := by
  decide

end FollowedFlow
