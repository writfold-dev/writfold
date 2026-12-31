import Calculus.Term

/-!
# Agents and messages on the pool (#1842, docs/rfcs/2026-12-27-agents-and-messages.md)

Builds on the pool of the harness calculus (`Calculus.Term`, section 10:
`Pool`, `Line`, `StepsE`, `pool_projects`, `left_is_resume`) without
modifying `Calculus.Term`. Zero `sorry`, standard axioms only.

Sections:
1. Rely and guarantee for a pool (`pool_keep`), and rights only narrow
   down the tree (`pool_sound`, `within_every_ancestor`).
2. Frame and verdicts (`pool_frame`, `verdict_fixed`, `tell_keeps_verdict`).
3. Locality and mid-run births (`pool_local`, `born_projects`).
4. Handle lifecycle as a cell (`handle_moves_forward`).
5. Licensed births (`LicensedPool`, `licensed_to_pool`,
   `born_only_after_owner_start`, `start_and_birth_are_one_event`): a
   narrower pool relation where every birth is licensed by a passed `start`
   line of `owner j` and coincides with the handle's `.start` transition.
6. Fuel as a cell of the pool (`pool_fuel_conserved`,
   `pool_never_exceeds_granted`).
7. The swap lifted to the pool (`pool_swap_ran`, `pool_swap_apart`): two
   adjacent independent lines of distinct agents (including verdict reads)
   commute on the pool.
8. A `tell` only turns a verdict towards refusal
   (`tell_only_towards_refusal`, `pool_tell_never_raises_verdict`).
-/

open Calculus.Term

namespace Calculus.OnPool

variable {σ : Sig} {W : Type} {ι : Type} [DecidableEq ι]

/-! ## 1. Rely and guarantee, and rights only narrow down the tree -/

/-- Rely and guarantee for a whole pool: any reflexive-transitive relation
preserved by environment moves, passed lines, and refusal notes holds from
start to end of any pool run. -/
theorem pool_keep {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop} (Q : W → W → Prop)
    (refl : ∀ w, Q w w) (trans : ∀ u v w, Q u v → Q v w → Q u w)
    (rely : ∀ w v, E w v → Q w v)
    (ours : ∀ i o a w, g i o = true → m.may w o = true → m.can o w a → Q w (m.apply o a w))
    (notes : ∀ o w, Q w (m.note o w))
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') : Q w w' := by
  induction h with
  | here ts w => exact refl w
  | world e _ ih => exact trans _ _ _ (rely _ _ e) ih
  | born _ _ _ _ ih => exact ih
  | ran i _ hg hm hc _ ih => exact trans _ _ _ (ours i _ _ _ hg hm hc) ih
  | refused _ _ _ _ ih => exact trans _ _ _ (notes _ _) ih

/-- Every line of a pool that ran was passed by its own agent's scope and
by the judge in the world it ran in. -/
theorem pool_sound {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ∀ l ∈ ls, l.2.ran = true → g l.1 l.2.op = true ∧ m.may l.2.before l.2.op = true := by
  induction h with
  | here => intro l hl; cases hl
  | world _ _ ih => exact ih
  | born _ _ _ _ ih => exact ih
  | ran i _ hg hm _ _ ih =>
    intro l hl hr
    cases hl with
    | head => exact ⟨hg, hm⟩
    | tail _ hl => exact ih l hl hr
  | refused i _ _ _ ih =>
    intro l hl hr
    cases hl with
    | head => cases hr
    | tail _ hl => exact ih l hl hr

omit [DecidableEq ι] in
/-- `Above owner j a`: `a` is `j`, or its owner, or an owner of that. -/
inductive Above (owner : ι → Option ι) : ι → ι → Prop
  | self (i : ι) : Above owner i i
  | up {j p a : ι} : owner j = some p → Above owner p a → Above owner j a

omit [DecidableEq ι] in
/-- A scope below its owner's is below every ancestor's. -/
theorem narrow {owner : ι → Option ι} {g : ι → σ.Op → Bool}
    (below : ∀ j p, owner j = some p → ∀ o, g j o = true → g p o = true)
    {j a : ι} (up : Above owner j a) : ∀ o, g j o = true → g a o = true := by
  induction up with
  | self => intro o h; exact h
  | up e _ ih => intro o h; exact ih o (below _ _ e o h)

/-- Rights only narrow down the agent tree: if each agent's scope is below
its owner's, every line that ran in any pool interleaving was within the
scope of every ancestor of the agent that asked for it. -/
theorem within_every_ancestor {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {owner : ι → Option ι}
    (below : ∀ j p, owner j = some p → ∀ o, g j o = true → g p o = true)
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ∀ l ∈ ls, l.2.ran = true → ∀ a, Above owner l.1 a →
      g a l.2.op = true ∧ m.may l.2.before l.2.op = true := by
  intro l hl hr a up
  have ⟨hg, hm⟩ := pool_sound h l hl hr
  exact ⟨narrow below up _ hg, hm⟩

/-! ## 2. Frame and verdicts -/

variable {κ ν : Type}

/-- The frame of a pool: a cell preserved by environment moves, unwritten
by every agent's scope, and unmarked by every refusal is unchanged across
any pool run. -/
theorem pool_frame (M : Cells σ κ ν) {g : ι → σ.Op → Bool} {E : (κ → ν) → (κ → ν) → Prop}
    (c : κ) (rely : ∀ w v, E w v → v c = w c)
    (unwritten : ∀ i o, g i o = true → ¬ M.writes o c) (unmarked : ∀ o, ¬ M.marks o c)
    {ts w ls ts' w'} (h : Pool M.toModel g E ts w ls ts' w') : w' c = w c :=
  pool_keep (m := M.toModel) (fun w v => v c = w c) (fun _ => rfl)
    (fun _ _ _ h₁ h₂ => h₂.trans h₁) rely
    (fun i o a w hg _ _ => M.frame o a w c (unwritten i o hg))
    (fun o w => M.note_frame o w c (unmarked o)) h

/-- A verdict that asks only cells preserved by environment moves and
unwritten/unmarked by every agent is unchanged after any run of the pool. -/
theorem verdict_fixed (M : Cells σ κ ν) {g : ι → σ.Op → Bool} {E : (κ → ν) → (κ → ν) → Prop}
    (o : σ.Op) (rely : ∀ c, M.asks o c → ∀ w v, E w v → v c = w c)
    (unwritten : ∀ c, M.asks o c → ∀ i o', g i o' = true → ¬ M.writes o' c)
    (unmarked : ∀ c, M.asks o c → ∀ o', ¬ M.marks o' c)
    {ts w ls ts' w'} (h : Pool M.toModel g E ts w ls ts' w') : M.may w' o = M.may w o :=
  M.may_locally o w' w
    (fun c hc => pool_frame M c (rely c hc) (unwritten c hc) (unmarked c hc) h)

/-- One message line that writes no cell a verdict asks leaves that verdict
unchanged. -/
theorem tell_keeps_verdict (M : Cells σ κ ν) (t o : σ.Op)
    (apart : ∀ c, M.asks o c → ¬ M.writes t c) (a : σ.Ans) (w : κ → ν) :
    M.may (M.apply t a w) o = M.may w o :=
  M.may_locally o _ w (fun c hc => M.frame t a w c (apart c hc))

/-! ## 3. Locality and mid-run births -/

/-- Locality: an agent starting with the same term in two pools and shown
the same on its own lines ends with the same remaining term, regardless of
other agents or interleavings. -/
theorem pool_local {W₁ W₂ : Type} {m₁ : Model σ W₁} {m₂ : Model σ W₂}
    {g₁ g₂ : ι → σ.Op → Bool} {E₁ : W₁ → W₁ → Prop} {E₂ : W₂ → W₂ → Prop} (i : ι) (t : Term σ)
    {ts₁ ts₂ w₁ w₂ ls₁ ls₂ ts₁' ts₂' w₁' w₂'}
    (h₁ : Pool m₁ g₁ E₁ ts₁ w₁ ls₁ ts₁' w₁') (h₂ : Pool m₂ g₂ E₂ ts₂ w₂ ls₂ ts₂' w₂')
    (e₁ : ts₁ i = some t) (e₂ : ts₂ i = some t)
    (same : (mine i ls₁).map Did.said = (mine i ls₂).map Did.said) :
    ts₁' i = ts₂' i := by
  have ⟨t₁, a₁, s₁⟩ := pool_projects i h₁ t e₁
  have ⟨t₂, a₂, s₂⟩ := pool_projects i h₂ t e₂
  rw [a₁, a₂, left_is_resume s₁, left_is_resume s₂, same]

/-- An agent born in the middle of a pool run projects to a `StepsE` run
beside others from the world it was born in. -/
theorem born_projects {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop} (j : ι)
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ts j = none → ∀ t', ts' j = some t' →
      ∃ t w₀, StepsE m (g j) (Others m g E j) t w₀ (mine j ls) t' w' := by
  induction h with
  | here ts w => intro e t' e'; rw [e] at e'; cases e'
  | world _ _ ih => exact ih
  | @born ts w ls ts' w' k t hk rest ih =>
    intro e t' e'
    by_cases c : j = k
    · have ⟨t'', a, s⟩ := pool_projects j rest t (by simp [setAt, c])
      rw [a] at e'
      cases e'
      exact ⟨t, w, s⟩
    · exact ih (by simp [setAt, c, e]) t' e'
  | @ran ts w ls ts' w' i o k a hi _ _ _ _ ih =>
    intro e t' e'
    have c : i ≠ j := by intro c; rw [c, e] at hi; cases hi
    have c' : j ≠ i := fun x => c x.symm
    have em : mine j ((i, (⟨o, m.shows o a, true, w⟩ : Did σ W)) :: ls) = mine j ls := by
      simp [mine, c]
    rw [em]
    exact ih (by simp [setAt, c', e]) t' e'
  | @refused ts w ls ts' w' i o k hi _ _ ih =>
    intro e t' e'
    have c : i ≠ j := by intro c; rw [c, e] at hi; cases hi
    have c' : j ≠ i := fun x => c x.symm
    have em : mine j ((i, (⟨o, m.no o, false, w⟩ : Did σ W)) :: ls) = mine j ls := by
      simp [mine, c]
    rw [em]
    exact ih (by simp [setAt, c', e]) t' e'

/-! ## 4. Handle lifecycle as a cell of the pool -/

/-- Stage of one started handle (turn, task, or question). -/
inductive Stage where
  | none | live | ended | told
  deriving DecidableEq, Repr

/-- How a started thing ended. -/
inductive How where
  | settled | unsettled | stopped | lost
  deriving DecidableEq, Repr

/-- Result carried by an ended handle. -/
structure HandleResult where
  how : How
  said : Option Nat
  deriving DecidableEq, Repr

/-- Acts that move a handle along its lifecycle. -/
inductive HandleAct where
  | start
  | say (n : Nat)
  | pass
  | cease
  | stop
  | hostStopped
  | release
  deriving DecidableEq, Repr

/-- State of one handle cell in the world. -/
structure Handle where
  stage : Stage
  said : Option Nat
  result : Option HandleResult
  started : Nat
  ended : Nat
  told : Nat
  deriving DecidableEq, Repr

/-- One lifecycle transition on a handle. -/
def Handle.step (h : Handle) : HandleAct → Handle
  | .start =>
    match h.stage with
    | .none => { h with stage := .live, started := h.started + 1 }
    | _ => h
  | .say n =>
    match h.stage with
    | .live => { h with said := some n }
    | _ => h
  | .pass =>
    match h.stage, h.said with
    | .live, some n =>
      { h with stage := .ended, result := some ⟨.settled, some n⟩, ended := h.ended + 1 }
    | _, _ => h
  | .cease =>
    match h.stage with
    | .live => { h with stage := .ended, result := some ⟨.unsettled, h.said⟩, ended := h.ended + 1 }
    | _ => h
  | .stop =>
    match h.stage with
    | .live => { h with stage := .ended, result := some ⟨.stopped, h.said⟩, ended := h.ended + 1 }
    | _ => h
  | .hostStopped =>
    match h.stage with
    | .live => { h with stage := .ended, result := some ⟨.lost, h.said⟩, ended := h.ended + 1 }
    | _ => h
  | .release =>
    match h.stage with
    | .ended => { h with stage := .told, told := h.told + 1 }
    | _ => h

/-- Run a sequence of acts on a handle. -/
def Handle.run (h : Handle) (acts : List HandleAct) : Handle := acts.foldl Handle.step h

/-- Result well-formedness on a handle. -/
def Handle.Fits (h : Handle) : Prop :=
  match h.result with
  | none => False
  | some r => r.said = h.said ∧ (r.how = .settled → h.said ≠ none)

/-- Stage and count invariant of a handle. -/
def Handle.Ok (h : Handle) : Prop :=
  match h.stage with
  | .none => h.started = 0 ∧ h.ended = 0 ∧ h.told = 0 ∧ h.result = none ∧ h.said = none
  | .live => h.started = 1 ∧ h.ended = 0 ∧ h.told = 0 ∧ h.result = none
  | .ended => h.started = 1 ∧ h.ended = 1 ∧ h.told = 0 ∧ h.Fits
  | .told => h.started = 1 ∧ h.ended = 1 ∧ h.told = 1 ∧ h.Fits

/-- Whether a handle has ended (ended or already told). -/
def Handle.Over (h : Handle) : Prop := h.stage = .ended ∨ h.stage = .told

/-- One handle reaches another by lifecycle acts. -/
def HandleReach (a b : Handle) : Prop := ∃ acts, Handle.run a acts = b

private theorem handle_step_ok (h : Handle) (a : HandleAct) (ok : h.Ok) : (h.step a).Ok := by
  obtain ⟨s, sd, r, n1, n2, n3⟩ := h
  cases a <;> cases s <;> cases sd <;> cases r <;> simp_all [Handle.Ok, Handle.Fits, Handle.step]

private theorem handle_run_ok (h : Handle) (acts : List HandleAct) (ok : h.Ok) :
    (h.run acts).Ok := by
  induction acts generalizing h with
  | nil => exact ok
  | cons a rest ih => exact ih (h.step a) (handle_step_ok h a ok)

private theorem handle_step_keeps (h : Handle) (a : HandleAct) (over : h.Over) :
    (h.step a).Over ∧ (h.step a).result = h.result ∧ (h.step a).said = h.said := by
  obtain ⟨s, sd, r, n1, n2, n3⟩ := h
  cases a <;> cases s <;> cases sd <;> simp_all [Handle.Over, Handle.step]

private theorem handle_result_fixed (h : Handle) (acts : List HandleAct) (over : h.Over) :
    (h.run acts).result = h.result := by
  induction acts generalizing h with
  | nil => rfl
  | cons a rest ih =>
    have keeps := handle_step_keeps h a over
    show (Handle.run (h.step a) rest).result = h.result
    rw [ih (h.step a) keeps.1, keeps.2.1]

/-- A handle cell that only moves by lifecycle acts stays well formed and
keeps its result once ended across every pool interleaving. -/
theorem handle_moves_forward {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    (cell : W → Handle)
    (rely : ∀ w v, E w v → HandleReach (cell w) (cell v))
    (ours : ∀ i o a w, g i o = true → m.may w o = true → m.can o w a →
      HandleReach (cell w) (cell (m.apply o a w)))
    (notes : ∀ o w, HandleReach (cell w) (cell (m.note o w)))
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ((cell w).Ok → (cell w').Ok) ∧
    ((cell w).Over → (cell w').result = (cell w).result) := by
  have ⟨acts, e⟩ := pool_keep (fun w v => HandleReach (cell w) (cell v))
    (fun w => ⟨[], rfl⟩)
    (fun _ _ _ ⟨xs, hx⟩ ⟨ys, hy⟩ =>
      ⟨xs ++ ys, by simp [Handle.run, List.foldl_append] at *; rw [hx, hy]⟩)
    rely ours notes h
  constructor
  · intro ok; rw [← e]; exact handle_run_ok _ acts ok
  · intro over; rw [← e]; exact handle_result_fixed _ acts over

/-! ## 5. Licensed births: owner's passed `start` line and handle start are one event (#1842) -/

/-- A narrower pool relation beside `Calculus.Term.Pool`: no free `born`.
An agent `j` enters `ts` only on a passed `start` line of `owner j`, which
simultaneously transitions `handle j` from `.none` by `.start`. -/
inductive LicensedPool (m : Model σ W) (g : ι → σ.Op → Bool) (E : W → W → Prop)
    (owner : ι → Option ι) (isStart : ι → σ.Op → Prop) (handle : ι → W → Handle) :
    (ι → Option (Term σ)) → W → List (ι × Did σ W) → (ι → Option (Term σ)) → W → Prop
  | here (ts : ι → Option (Term σ)) (w : W) :
      LicensedPool m g E owner isStart handle ts w [] ts w
  | world {ts w v ls ts' w'} : E w v →
      LicensedPool m g E owner isStart handle ts v ls ts' w' →
      LicensedPool m g E owner isStart handle ts w ls ts' w'
  | startBorn {ts w ls ts' w'} (p j : ι) {o k a} (t : Term σ) :
      owner j = some p →
      isStart j o →
      ts p = some (.call o k) →
      ts j = none →
      g p o = true → m.may w o = true → m.can o w a →
      (handle j w).stage = .none →
      handle j (m.apply o a w) = (handle j w).step .start →
      LicensedPool m g E owner isStart handle
        (setAt (setAt ts p (k (m.shows o a))) j t) (m.apply o a w) ls ts' w' →
      LicensedPool m g E owner isStart handle
        ts w ((p, ⟨o, m.shows o a, true, w⟩) :: ls) ts' w'
  | ran {ts w ls ts' w'} (i : ι) {o k a} :
      ts i = some (.call o k) → g i o = true → m.may w o = true → m.can o w a →
      LicensedPool m g E owner isStart handle
        (setAt ts i (k (m.shows o a))) (m.apply o a w) ls ts' w' →
      LicensedPool m g E owner isStart handle
        ts w ((i, ⟨o, m.shows o a, true, w⟩) :: ls) ts' w'
  | refused {ts w ls ts' w'} (i : ι) {o k} :
      ts i = some (.call o k) → (g i o && m.may w o) = false →
      LicensedPool m g E owner isStart handle
        (setAt ts i (k (m.no o))) (m.note o w) ls ts' w' →
      LicensedPool m g E owner isStart handle
        ts w ((i, ⟨o, m.no o, false, w⟩) :: ls) ts' w'

/-- Every `LicensedPool` run maps directly into `Calculus.Term.Pool`,
carrying all `OnPool` laws over without modifying `Calculus.Term`. -/
theorem licensed_to_pool {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {owner : ι → Option ι} {isStart : ι → σ.Op → Prop} {handle : ι → W → Handle}
    {ts w ls ts' w'} (h : LicensedPool m g E owner isStart handle ts w ls ts' w') :
    Pool m g E ts w ls ts' w' := by
  induction h with
  | here ts w => exact .here ts w
  | world e _ ih => exact .world e ih
  | @startBorn ts w ls ts' w' p j o k a t _ _ hp hj hg hm hc _ _ _ ih =>
    have hne : j ≠ p := by intro hjp; rw [hjp, hp] at hj; cases hj
    have hj' : setAt ts p (k (m.shows o a)) j = none := by simp [setAt, hne, hj]
    exact .ran p hp hg hm hc (.born j t hj' ih)
  | ran i hi hg hm hc _ ih => exact .ran i hi hg hm hc ih
  | refused i hi hno _ ih => exact .refused i hi hno ih

/-- An agent appears in a `LicensedPool` only after a passed `start` line of
its owner, and the handle's `.start` transition (`none → live`, `started + 1`)
and the birth are one single event. -/
theorem born_only_after_owner_start {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {owner : ι → Option ι} {isStart : ι → σ.Op → Prop} {handle : ι → W → Handle}
    {ts w ls ts' w'} (h : LicensedPool m g E owner isStart handle ts w ls ts' w')
    (j : ι) (t' : Term σ) (habsent : ts j = none) (hpresent : ts' j = some t') :
    ∃ p l w₁,
      owner j = some p ∧
      l ∈ ls ∧
      l.1 = p ∧
      isStart j l.2.op ∧
      l.2.ran = true ∧
      (handle j l.2.before).stage = .none ∧
      (handle j w₁).stage = .live ∧
      (handle j w₁).started = (handle j l.2.before).started + 1 := by
  induction h with
  | here ts w =>
    rw [habsent] at hpresent
    cases hpresent
  | world _ _ ih =>
    exact ih habsent hpresent
  | @startBorn ts w ls ts' w' p j₀ o k a t hown hstart hp hj₀ hg hm hc hstage hstep rest ih =>
    by_cases heq : j = j₀
    · subst heq
      refine ⟨p, (p, ⟨o, m.shows o a, true, w⟩), m.apply o a w,
        hown, List.mem_cons_self, rfl, hstart, rfl, hstage, ?_, ?_⟩
      · rw [hstep]; simp [Handle.step, hstage]
      · rw [hstep]; simp [Handle.step, hstage]
    · have hpj : j ≠ p := by intro hjp; rw [hjp, hp] at habsent; cases habsent
      have habsent' : setAt (setAt ts p (k (m.shows o a))) j₀ t j = none := by
        simp [setAt, heq, hpj, habsent]
      obtain ⟨p', l, w₁, hown', hl, hlp, hs, hr, hst0, hst1, hcnt⟩ := ih habsent' hpresent
      exact ⟨p', l, w₁, hown', List.mem_cons_of_mem _ hl, hlp, hs, hr, hst0, hst1, hcnt⟩
  | @ran ts w ls ts' w' i o k a hi _ _ _ _ ih =>
    have hij : j ≠ i := by intro hji; rw [hji, hi] at habsent; cases habsent
    have habsent' : setAt ts i (k (m.shows o a)) j = none := by simp [setAt, hij, habsent]
    obtain ⟨p', l, w₁, hown', hl, hlp, hs, hr, hst0, hst1, hcnt⟩ := ih habsent' hpresent
    exact ⟨p', l, w₁, hown', List.mem_cons_of_mem _ hl, hlp, hs, hr, hst0, hst1, hcnt⟩
  | @refused ts w ls ts' w' i o k hi _ _ ih =>
    have hij : j ≠ i := by intro hji; rw [hji, hi] at habsent; cases habsent
    have habsent' : setAt ts i (k (m.no o)) j = none := by simp [setAt, hij, habsent]
    obtain ⟨p', l, w₁, hown', hl, hlp, hs, hr, hst0, hst1, hcnt⟩ := ih habsent' hpresent
    exact ⟨p', l, w₁, hown', List.mem_cons_of_mem _ hl, hlp, hs, hr, hst0, hst1, hcnt⟩

/-- Every `OnPool` tree-narrowing law holds on `LicensedPool` via
`licensed_to_pool`. -/
theorem licensed_within_every_ancestor {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {owner : ι → Option ι} {isStart : ι → σ.Op → Prop} {handle : ι → W → Handle}
    (below : ∀ j p, owner j = some p → ∀ o, g j o = true → g p o = true)
    {ts w ls ts' w'} (h : LicensedPool m g E owner isStart handle ts w ls ts' w') :
    ∀ l ∈ ls, l.2.ran = true → ∀ a, Above owner l.1 a →
      g a l.2.op = true ∧ m.may l.2.before l.2.op = true :=
  within_every_ancestor below (licensed_to_pool h)

/-! ## 6. Fuel as a cell of the pool (#1842) -/

/-- Sum `f 0 + ... + f (n - 1)`. -/
def sumTo : Nat → (Nat → Nat) → Nat
  | 0, _ => 0
  | n + 1, f => sumTo n f + f n

/-- Pointwise update of a natural-valued map. -/
def setNat (f : Nat → Nat) (i v : Nat) : Nat → Nat := fun j => if j = i then v else f j

private theorem sumTo_set_ge (n : Nat) (f : Nat → Nat) (i v : Nat) (h : n ≤ i) :
    sumTo n (setNat f i v) = sumTo n f := by
  induction n with
  | zero => rfl
  | succ m ih =>
    have hm : m ≠ i := by omega
    simp [sumTo, setNat, hm, ih (by omega)]

private theorem sumTo_set (n : Nat) (f : Nat → Nat) (i v : Nat) (h : i < n) :
    sumTo n (setNat f i v) + f i = sumTo n f + v := by
  induction n with
  | zero => omega
  | succ m ih =>
    by_cases hm : m = i
    · subst hm
      have same := sumTo_set_ge m f m v (Nat.le_refl m)
      simp [sumTo, setNat, same]
      omega
    · have below := ih (by omega)
      simp [sumTo, setNat, hm]
      omega

/-- Fuel state of the agent tree held as a cell of the pool world. -/
structure Purse where
  next : Nat
  fuel : Nat → Nat
  spent : Nat
  granted : Nat

/-- Total requests held across all agents plus requests spent. -/
def purseTotal (p : Purse) : Nat := sumTo p.next p.fuel + p.spent

/-- One fuel-preserving transition on the purse cell. -/
inductive FuelMove : Purse → Purse → Prop where
  | keep (p : Purse) : FuelMove p p
  | start (p : Purse) (parent g : Nat) (hp : parent < p.next) (hg : g ≤ p.fuel parent) :
      FuelMove p ⟨p.next + 1, setNat (setNat p.fuel parent (p.fuel parent - g)) p.next g,
        p.spent, p.granted⟩
  | spend (p : Purse) (a : Nat) (ha : a < p.next) (hf : 0 < p.fuel a) :
      FuelMove p ⟨p.next, setNat p.fuel a (p.fuel a - 1), p.spent + 1, p.granted⟩
  | back (p : Purse) (child parent : Nat) (hc : child < p.next) (hp : parent < p.next)
      (ne : child ≠ parent) :
      FuelMove p ⟨p.next, setNat (setNat p.fuel child 0) parent (p.fuel parent + p.fuel child),
        p.spent, p.granted⟩
  | grant (p : Purse) (n : Nat) (h : 0 < p.next) :
      FuelMove p ⟨p.next, setNat p.fuel 0 (p.fuel 0 + n), p.spent, p.granted + n⟩

/-- Every single `FuelMove` conserves `purseTotal` relative to `granted`. -/
theorem fuel_move_total (p q : Purse) (m : FuelMove p q) :
    purseTotal q + p.granted = purseTotal p + q.granted := by
  cases m with
  | keep => rfl
  | start parent g hp hg =>
    have h1 := sumTo_set p.next p.fuel parent (p.fuel parent - g) hp
    have h2 := sumTo_set_ge p.next (setNat p.fuel parent (p.fuel parent - g)) p.next g (Nat.le_refl _)
    simp only [purseTotal, sumTo, h2]
    simp [setNat]
    omega
  | spend a ha hf =>
    have h1 := sumTo_set p.next p.fuel a (p.fuel a - 1) ha
    simp only [purseTotal]
    omega
  | back child parent hc hp ne =>
    have h1 := sumTo_set p.next p.fuel child 0 hc
    have h2 := sumTo_set p.next (setNat p.fuel child 0) parent (p.fuel parent + p.fuel child) hp
    have h3 : setNat p.fuel child 0 parent = p.fuel parent := by
      simp [setNat]; intro h; exact absurd h.symm ne
    simp only [purseTotal]
    omega
  | grant n h =>
    have h1 := sumTo_set p.next p.fuel 0 (p.fuel 0 + n) h
    simp only [purseTotal]
    omega

/-- Fuel is conserved across every step of a pool run: whenever the purse
cell moves only by `FuelMove` on environment steps, passed lines, and
refusal notes, held fuel plus spent requests equals granted requests at
the end of any interleaving, and spent never exceeds granted. -/
theorem pool_fuel_conserved {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    (purse : W → Purse)
    (rely : ∀ w v, E w v → FuelMove (purse w) (purse v))
    (ours : ∀ i o a w, g i o = true → m.may w o = true → m.can o w a →
      FuelMove (purse w) (purse (m.apply o a w)))
    (notes : ∀ o w, FuelMove (purse w) (purse (m.note o w)))
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w')
    (heven : purseTotal (purse w) = (purse w).granted) :
    purseTotal (purse w') = (purse w').granted ∧ (purse w').spent ≤ (purse w').granted := by
  have hbal : purseTotal (purse w') = (purse w').granted :=
    pool_keep (fun u v => purseTotal (purse u) = (purse u).granted →
        purseTotal (purse v) = (purse v).granted)
      (fun _ h => h)
      (fun _ _ _ h₁ h₂ hu => h₂ (h₁ hu))
      (fun u v e hu => by have := fuel_move_total _ _ (rely u v e); omega)
      (fun i o a u hg hm hc hu => by have := fuel_move_total _ _ (ours i o a u hg hm hc); omega)
      (fun o u hu => by have := fuel_move_total _ _ (notes o u); omega)
      h heven
  refine ⟨hbal, ?_⟩
  simp only [purseTotal] at hbal
  omega

/-! ## 7. The swap lifted from one run to the pool (#1842) -/

private theorem setAt_comm (ts : ι → Option (Term σ)) {i₁ i₂ : ι} (hne : i₁ ≠ i₂)
    (t₁ t₂ : Term σ) :
    setAt (setAt ts i₁ t₁) i₂ t₂ = setAt (setAt ts i₂ t₂) i₁ t₁ := by
  funext j
  simp only [setAt]
  by_cases h1 : j = i₁ <;> by_cases h2 : j = i₂
  · exact absurd (h1.symm.trans h2) hne
  · subst h1; simp [hne]
  · subst h2; simp [hne.symm]
  · simp [h1, h2]

/-- Two adjacent ran lines of two distinct agents whose operations are
independent (`Indep`, including verdict reads) give valid pool runs in
either order reaching the exact same final terms and final world. -/
theorem pool_swap_ran (M : Cells σ κ ν) {g : ι → σ.Op → Bool}
    {E : (κ → ν) → (κ → ν) → Prop} {ts ts' : ι → Option (Term σ)}
    {i₁ i₂ : ι} (hne : i₁ ≠ i₂) {o₁ o₂ : σ.Op} {k₁ k₂ : σ.Obs → Term σ}
    {w w' : κ → ν} {a₁ a₂ : σ.Ans} {ls : List (ι × Did σ (κ → ν))}
    (hi₁ : ts i₁ = some (.call o₁ k₁))
    (hi₂ : ts i₂ = some (.call o₂ k₂))
    (hind : Indep M o₁ o₂)
    (h₁ : g i₁ o₁ = true ∧ M.may w o₁ = true ∧ M.can o₁ w a₁)
    (h₂ : g i₂ o₂ = true ∧ M.may w o₂ = true ∧ M.can o₂ w a₂)
    (rest : Pool M.toModel g E
      (setAt (setAt ts i₁ (k₁ (M.shows o₁ a₁))) i₂ (k₂ (M.shows o₂ a₂)))
      (M.apply o₂ a₂ (M.apply o₁ a₁ w)) ls ts' w') :
    Pool M.toModel g E ts w
      ((i₁, ⟨o₁, M.shows o₁ a₁, true, w⟩) ::
       (i₂, ⟨o₂, M.shows o₂ a₂, true, M.apply o₁ a₁ w⟩) :: ls) ts' w' ∧
    Pool M.toModel g E ts w
      ((i₂, ⟨o₂, M.shows o₂ a₂, true, w⟩) ::
       (i₁, ⟨o₁, M.shows o₁ a₁, true, M.apply o₂ a₂ w⟩) :: ls) ts' w' := by
  constructor
  · exact .ran i₁ hi₁ h₁.1 h₁.2.1 h₁.2.2
      (.ran i₂ (by simp [setAt, hne.symm, hi₂]) h₂.1
        (hind.may₁ a₁ w h₂.2.1) ((hind.can₁ a₁ a₂ w).mpr h₂.2.2) rest)
  · exact .ran i₂ (k := k₂) hi₂ h₂.1 h₂.2.1 h₂.2.2
      (.ran i₁ (k := k₁) (by simp [setAt, hne, hi₁]) h₁.1
        (hind.may₂ a₂ w h₁.2.1) ((hind.can₂ a₁ a₂ w).mpr h₁.2.2)
        (by
          rw [setAt_comm ts hne.symm (k₂ (M.shows o₂ a₂)) (k₁ (M.shows o₁ a₁)),
            ← hind.world a₁ a₂ w]
          exact rest))

/-- Corollary for `Apart`: two adjacent lines of distinct agents that are
apart on declared cells (including verdict reads `M.asks`) commute on the
pool. -/
theorem pool_swap_apart (M : Cells σ κ ν) {g : ι → σ.Op → Bool}
    {E : (κ → ν) → (κ → ν) → Prop} {ts ts' : ι → Option (Term σ)}
    {i₁ i₂ : ι} (hne : i₁ ≠ i₂) {o₁ o₂ : σ.Op} {k₁ k₂ : σ.Obs → Term σ}
    {w w' : κ → ν} {a₁ a₂ : σ.Ans} {ls : List (ι × Did σ (κ → ν))}
    (hi₁ : ts i₁ = some (.call o₁ k₁))
    (hi₂ : ts i₂ = some (.call o₂ k₂))
    (hapart : Apart M o₁ o₂)
    (h₁ : g i₁ o₁ = true ∧ M.may w o₁ = true ∧ M.can o₁ w a₁)
    (h₂ : g i₂ o₂ = true ∧ M.may w o₂ = true ∧ M.can o₂ w a₂)
    (rest : Pool M.toModel g E
      (setAt (setAt ts i₁ (k₁ (M.shows o₁ a₁))) i₂ (k₂ (M.shows o₂ a₂)))
      (M.apply o₂ a₂ (M.apply o₁ a₁ w)) ls ts' w') :
    Pool M.toModel g E ts w
      ((i₁, ⟨o₁, M.shows o₁ a₁, true, w⟩) ::
       (i₂, ⟨o₂, M.shows o₂ a₂, true, M.apply o₁ a₁ w⟩) :: ls) ts' w' ∧
    Pool M.toModel g E ts w
      ((i₂, ⟨o₂, M.shows o₂ a₂, true, w⟩) ::
       (i₁, ⟨o₁, M.shows o₁ a₁, true, M.apply o₂ a₂ w⟩) :: ls) ts' w' :=
  pool_swap_ran M hne hi₁ hi₂ (apart_indep M hapart) h₁ h₂ rest

/-! ## 8. A `tell` only turns a verdict towards refusal (#1842) -/

/-- A world change `w ↦ v` only clears witness cells among the cells `o`
asks: every asked cell either stays equal or is a witness cell set to its
cleared value. -/
def OnlyClearsWitness (M : Cells σ κ ν) (o : σ.Op) (isWitness : κ → Prop) (cleared : κ → ν)
    (w v : κ → ν) : Prop :=
  ∀ c, M.asks o c → v c = w c ∨ (isWitness c ∧ v c = cleared c)

/-- A judge is monotone in witness cells for `o`: clearing witness cells
never turns a refusal into a pass. -/
def WitnessMonotone (M : Cells σ κ ν) (o : σ.Op) (isWitness : κ → Prop) (cleared : κ → ν) : Prop :=
  ∀ w v, OnlyClearsWitness M o isWitness cleared w v → M.may w o = false → M.may v o = false

/-- A `tell` (such as `mail` clearing a goal-check witness) only turns a
verdict towards refusal: if every cell `o` asks that `t` writes is a
witness cell cleared by `t`, and the judge is monotone in witness cells,
then `t` can turn a pass into a refusal and never a refusal into a pass. -/
theorem tell_only_towards_refusal (M : Cells σ κ ν) (t o : σ.Op)
    (isWitness : κ → Prop) (cleared : κ → ν)
    (hmono : WitnessMonotone M o isWitness cleared)
    (htell : ∀ c, M.asks o c → M.writes t c → isWitness c ∧ ∀ a w, M.apply t a w c = cleared c)
    (a : σ.Ans) (w : κ → ν) :
    (M.may w o = false → M.may (M.apply t a w) o = false) ∧
    (M.may (M.apply t a w) o = true → M.may w o = true) := by
  have hclears : OnlyClearsWitness M o isWitness cleared w (M.apply t a w) := by
    intro c hc
    by_cases hw : M.writes t c
    · exact Or.inr ⟨(htell c hc hw).1, (htell c hc hw).2 a w⟩
    · exact Or.inl (M.frame t a w c hw)
  have href : M.may w o = false → M.may (M.apply t a w) o = false := hmono w (M.apply t a w) hclears
  refine ⟨href, fun hpass => ?_⟩
  cases h : M.may w o with
  | true => rfl
  | false =>
    have hf := href h
    rw [hf] at hpass
    cases hpass

/-- Lifted to a whole pool: if every environment move, every passed line of
every agent, and every refusal note only clears witness cells among what
`o` asks, then no pool run ever turns a refusal on `o` into a pass. -/
theorem pool_tell_never_raises_verdict (M : Cells σ κ ν) {g : ι → σ.Op → Bool}
    {E : (κ → ν) → (κ → ν) → Prop} (o : σ.Op) (isWitness : κ → Prop) (cleared : κ → ν)
    (hmono : WitnessMonotone M o isWitness cleared)
    (rely : ∀ w v, E w v → OnlyClearsWitness M o isWitness cleared w v)
    (ours : ∀ i t, g i t = true → ∀ c, M.asks o c → M.writes t c →
      isWitness c ∧ ∀ a w, M.apply t a w c = cleared c)
    (notes : ∀ t w, OnlyClearsWitness M o isWitness cleared w (M.note t w))
    {ts w ls ts' w'} (h : Pool M.toModel g E ts w ls ts' w') :
    M.may w' o = true → M.may w o = true := by
  exact pool_keep (m := M.toModel) (fun u v => M.may v o = true → M.may u o = true)
    (fun _ h => h)
    (fun _ _ _ h₁ h₂ hv => h₁ (h₂ hv))
    (fun u v e hv => by
      cases hu : M.may u o with
      | true => rfl
      | false =>
        have hf := hmono u v (rely u v e) hu
        rw [hf] at hv; cases hv)
    (fun i t a u hg _ _ hv => (tell_only_towards_refusal M t o isWitness cleared hmono
      (ours i t hg) a u).2 hv)
    (fun t u hv => by
      cases hu : M.may u o with
      | true => rfl
      | false =>
        have hf := hmono u (M.note t u) (notes t u) hu
        rw [hf] at hv; cases hv)
    h

end Calculus.OnPool
