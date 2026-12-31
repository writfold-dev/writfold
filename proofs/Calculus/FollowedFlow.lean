/-!
# Followed flows: entry, monotonic tightening, derived pipeline, similar places, and guidelines (#1883, #1884, #1885)

Pure specification of followed-flow decisions (RFC `2026-12-27-followed-flows`):

- **Flow entry and leaving (`entryWay`, `changeFlow`, #1883):**
  - Explicit operator `flow: none` disables automatic entry (`explicit_none_wins`).
  - Named `/flow` takes precedence over open-run, matched, and effect (`named_entry_precedence`).
  - The model can enter a flow (`model_can_enter`), cannot leave an active flow
    (`model_cannot_leave`), and only the operator can leave (`only_operator_leaves`).
- **Derived pipeline state and monotone restriction (`stepHolds`, `stepStands`, `allHold`, `admitWithFlow`, `stepMark`, #1883):**
  - A moved step holds neither live (`moved_clears_live`) nor durably (`moved_clears_durable`),
    and immediately loses its `✓` mark (`moved_loses_met_mark`).
  - A context cut clears live obligations (`cut_clears_live`) but preserves durable standing
    (`cut_keeps_durable`).
  - `allHold` passes iff every owed step holds live (`all_hold_iff`).
  - Entering a flow never lets more through than before (`flow_monotone_tightening`).
- **Similar-places check (`checkSimilar`, #1884):**
  - A cited place is accepted iff it exists, was in search hits, was read, and its bytes still match
    (`cited_requires_all_conditions`).
  - Each failure mode yields a distinct refusal reason (`cited_distinguishes_missing_and_hits`).
  - `none similar` requires a non-empty reason (`none_similar_needs_reason`).
  - `none found` after a cut search is marked partial (`none_found_cut_is_partial`).
- **Guideline `applies_to` coverage (`guidelineMet`, `allGuidelinesMet`, #1885):**
  - Unmatched guidelines are never owed; a matching guideline must be live at its current digest
    (`guideline_met_iff`).
  - Every matching guideline for a file must be live at its present version (`all_guidelines_met_iff`).
-/
namespace Calculus.FollowedFlow

/-- How a session entered its active flow. -/
inductive Entry where
  | named | matched | effect | openRun | none
  deriving DecidableEq

/-- Who requests a flow transition. -/
inductive Actor where
  | operator | model | host
  deriving DecidableEq

/-- Result of asking to enter or leave a flow. -/
inductive Transition where
  | keep | enter | leave | refused
  deriving DecidableEq

/-- One trace event, newest first. -/
inductive StepEvent where
  | did (step : Nat)
  | moved (step : Nat)
  | cut
  deriving DecidableEq

/-- Status-line mark for a pipeline step. -/
inductive StepMark where
  | met | current | pending
  deriving DecidableEq

/-- Kind of similar-places statement. -/
inductive SimilarKind where
  | cited | noneSimilar | noneFound
  deriving DecidableEq

/-- Verdict on a similar-places statement. -/
inductive SimilarVerdict where
  | accepted | partialResult | missingPlace | notInHits | notRead | staleRead | emptyReason
  deriving DecidableEq

/-- Guideline status relative to a guarded write. -/
structure GuidelineStatus where
  matchesFile : Bool
  live : Bool
  digestMatches : Bool
  deriving DecidableEq

/-- Choose how a flow is entered. -/
def entryWay (explicitNone named openRun matched effect : Bool) : Entry :=
  if explicitNone then .none
  else if named then .named
  else if openRun then .openRun
  else if matched then .matched
  else if effect then .effect
  else .none

/-- Explicit `flow: none` overrides every automatic flow entry. -/
theorem explicit_none_wins (named openRun matched effect : Bool) :
    entryWay true named openRun matched effect = .none := by
  simp [entryWay]

/-- Without explicit `flow: none`, a named `/flow` entry wins over open-run, matched, and effect. -/
theorem named_entry_precedence (openRun matched effect : Bool) :
    entryWay false true openRun matched effect = .named := by
  simp [entryWay]

/-- Decide a flow transition requested by `actor`. -/
def changeFlow (active wantActive : Bool) (actor : Actor) : Transition :=
  if !active && wantActive then .enter
  else if active && !wantActive then
    match actor with
    | .operator => .leave
    | .model | .host => .refused
  else .keep

/-- A model can enter a flow when none is active. -/
theorem model_can_enter :
    changeFlow false true .model = .enter := rfl

/-- A model cannot leave an active flow. -/
theorem model_cannot_leave :
    changeFlow true false .model = .refused := rfl

/-- Only the operator can leave an active flow. -/
theorem only_operator_leaves (active wantActive : Bool) (actor : Actor) :
    changeFlow active wantActive actor = .leave ↔
      active = true ∧ wantActive = false ∧ actor = .operator := by
  cases active <;> cases wantActive <;> cases actor <;> simp [changeFlow]

/-- Whether `step` holds live in `trace` (newest first). -/
def stepHolds (step : Nat) : List StepEvent → Bool
  | [] => false
  | .did t :: rest => if t = step then true else stepHolds step rest
  | .moved t :: rest => if t = step then false else stepHolds step rest
  | .cut :: _ => false

/-- Moving a step's subject clears its live standing immediately. -/
theorem moved_clears_live (step : Nat) (trace : List StepEvent) :
    stepHolds step (.moved step :: trace) = false := by
  simp [stepHolds]

/-- A context cut clears live obligations from before the cut. -/
theorem cut_clears_live (step : Nat) (trace : List StepEvent) :
    stepHolds step (.cut :: trace) = false := rfl

/-- Whether `step` stands durably in `trace` (surviving cuts, cleared by move). -/
def stepStands (step : Nat) : List StepEvent → Bool
  | [] => false
  | .did t :: rest => if t = step then true else stepStands step rest
  | .moved t :: rest => if t = step then false else stepStands step rest
  | .cut :: rest => stepStands step rest

/-- Moving a step's subject clears its durable standing immediately. -/
theorem moved_clears_durable (step : Nat) (trace : List StepEvent) :
    stepStands step (.moved step :: trace) = false := by
  simp [stepStands]

/-- A context cut preserves durable standing. -/
theorem cut_keeps_durable (step : Nat) (trace : List StepEvent) :
    stepStands step (.cut :: trace) = stepStands step trace := rfl

/-- Whether every step in `owes` holds live in `trace`. -/
def allHold (owes : List Nat) (trace : List StepEvent) : Bool :=
  match owes with
  | [] => true
  | s :: rest => stepHolds s trace && allHold rest trace

/-- `allHold` passes iff every owed step holds live in `trace`. -/
theorem all_hold_iff (owes : List Nat) (trace : List StepEvent) :
    allHold owes trace = true ↔ ∀ s ∈ owes, stepHolds s trace = true := by
  induction owes with
  | nil => simp [allHold]
  | cons s rest ih =>
    simp [allHold, ih]

/-- Joining a flow onto a base admission decision: monotone tightening. -/
def admitWithFlow (baseAdmit : Bool) (flowOwes : List Nat) (trace : List StepEvent) : Bool :=
  baseAdmit && allHold flowOwes trace

/-- Entering a flow never lets more through than before. -/
theorem flow_monotone_tightening (baseAdmit : Bool) (flowOwes : List Nat) (trace : List StepEvent) :
    admitWithFlow baseAdmit flowOwes trace = true → baseAdmit = true := by
  cases baseAdmit <;> simp [admitWithFlow]

/-- Derived pipeline mark for a step (no stored cursor). -/
def stepMark (step : Nat) (priorAllMet : Bool) (trace : List StepEvent) : StepMark :=
  if stepStands step trace then .met
  else if priorAllMet then .current
  else .pending

/-- A step whose subject moved loses its `✓` (`met`) mark immediately. -/
theorem moved_loses_met_mark (step : Nat) (priorAllMet : Bool) (trace : List StepEvent) :
    stepMark step priorAllMet (.moved step :: trace) ≠ .met := by
  cases priorAllMet <;> simp [stepMark, moved_clears_durable]

/-- Verify a similar-places statement (#1884). -/
def checkSimilar (kind : SimilarKind) (existsPlace inHits read bytesMatch reasonNonempty searchCut : Bool) :
    SimilarVerdict :=
  match kind with
  | .cited =>
    if !existsPlace then .missingPlace
    else if !inHits then .notInHits
    else if !read then .notRead
    else if !bytesMatch then .staleRead
    else .accepted
  | .noneSimilar =>
    if !reasonNonempty then .emptyReason else .accepted
  | .noneFound =>
    if searchCut then .partialResult else .accepted

/-- A cited similar place is accepted iff it exists, was in search hits, was read, and its bytes still match. -/
theorem cited_requires_all_conditions (existsPlace inHits read bytesMatch reasonNonempty searchCut : Bool) :
    checkSimilar .cited existsPlace inHits read bytesMatch reasonNonempty searchCut = .accepted ↔
      existsPlace = true ∧ inHits = true ∧ read = true ∧ bytesMatch = true := by
  cases existsPlace <;> cases inHits <;> cases read <;> cases bytesMatch <;> simp [checkSimilar]

/-- Refusal of a cited place distinguishes missing place, not in search hits, not read, and stale bytes. -/
theorem cited_distinguishes_causes (inHits read bytesMatch reasonNonempty searchCut : Bool) :
    checkSimilar .cited false inHits read bytesMatch reasonNonempty searchCut = .missingPlace ∧
    checkSimilar .cited true false read bytesMatch reasonNonempty searchCut = .notInHits ∧
    checkSimilar .cited true true false bytesMatch reasonNonempty searchCut = .notRead ∧
    checkSimilar .cited true true true false reasonNonempty searchCut = .staleRead := by
  simp [checkSimilar]

/-- `none similar` is accepted iff a non-empty reason is given. -/
theorem none_similar_needs_reason (e h r b reasonNonempty cut : Bool) :
    checkSimilar .noneSimilar e h r b reasonNonempty cut = .accepted ↔ reasonNonempty = true := by
  cases reasonNonempty <;> simp [checkSimilar]

/-- `none found` after a cut/truncated search is marked partial. -/
theorem none_found_cut_is_partial (e h r b reasonNonempty : Bool) :
    checkSimilar .noneFound e h r b reasonNonempty true = .partialResult := rfl

/-- Whether one guideline's obligation is met for a guarded write (#1885). -/
def guidelineMet (g : GuidelineStatus) : Bool :=
  !g.matchesFile || (g.live && g.digestMatches)

/-- A guideline is met iff it does not apply to the file or is live at its present digest. -/
theorem guideline_met_iff (g : GuidelineStatus) :
    guidelineMet g = true ↔ g.matchesFile = false ∨ (g.live = true ∧ g.digestMatches = true) := by
  cases g with
  | mk m l d => cases m <;> cases l <;> cases d <;> simp [guidelineMet]

/-- Whether every matching live guideline is loaded at its present digest. -/
def allGuidelinesMet : List GuidelineStatus → Bool
  | [] => true
  | g :: rest => guidelineMet g && allGuidelinesMet rest

/-- A guarded write passes iff every matching guideline is live and at its present digest. -/
theorem all_guidelines_met_iff (items : List GuidelineStatus) :
    allGuidelinesMet items = true ↔
      ∀ g ∈ items, g.matchesFile = true → g.live = true ∧ g.digestMatches = true := by
  induction items with
  | nil => simp [allGuidelinesMet]
  | cons g rest ih =>
    simp only [allGuidelinesMet, Bool.and_eq_true, guideline_met_iff, ih, List.mem_cons, forall_eq_or_imp]
    constructor
    · rintro ⟨hg, hr⟩
      refine ⟨?_, hr⟩
      intro hm
      cases hg with
      | inl hfalse => rw [hm] at hfalse; contradiction
      | inr hok => exact hok
    · rintro ⟨hg, hr⟩
      refine ⟨?_, hr⟩
      cases hm : g.matchesFile with
      | false => exact Or.inl rfl
      | true => exact Or.inr (hg hm)

/-- When the host considers running step gates (#1886). -/
inductive GateTrigger where
  | stepEnd | beforeAct | afterEdit
  deriving DecidableEq

/-- Kind of dependency or subject-undo edge between two unfolded steps (#1886). -/
inductive EdgeKind where
  | owes | undoes
  deriving DecidableEq

/-- One directed edge between two step indices in an unfolded flow (#1886). -/
structure StepEdge where
  src : Nat
  dst : Nat
  kind : EdgeKind
  deriving DecidableEq

/-- Verdict of the flow deadlock and subject-undo lint (#1886). -/
inductive DeadlockVerdict where
  | stratified | owesNotEarlier | undoesEarlier
  deriving DecidableEq

/-- Whether the host runs step gates at `trigger`: when a step ends or before a guarded act,
never after each edit (#1886). -/
def hostGateRuns : GateTrigger → Bool
  | .stepEnd => true
  | .beforeAct => true
  | .afterEdit => false

/-- Step gates run when a step ends (#1886). -/
theorem host_gate_runs_at_step_end : hostGateRuns .stepEnd = true := rfl

/-- Step gates run before a guarded act (#1886). -/
theorem host_gate_runs_before_act : hostGateRuns .beforeAct = true := rfl

/-- Step gates never run automatically after each edit (#1886). -/
theorem host_gate_never_runs_after_edit : hostGateRuns .afterEdit = false := rfl

/-- Whether `flowId` is already on the active unfolding stack (a flow cycle, #1886). -/
def flowCycle (flowId : Nat) : List Nat → Bool
  | [] => false
  | x :: rest => if x = flowId then true else flowCycle flowId rest

/-- `flowCycle` detects membership in the active unfolding stack exactly (#1886). -/
theorem flow_cycle_iff (flowId : Nat) (stack : List Nat) :
    flowCycle flowId stack = true ↔ flowId ∈ stack := by
  induction stack with
  | nil => simp [flowCycle]
  | cons x rest ih =>
    simp only [flowCycle, List.mem_cons]
    by_cases h : x = flowId
    · subst h; simp
    · have hne : flowId ≠ x := Ne.symm h
      simp [h, hne, ih]

/-- Check whether one edge obeys stratification: `owes` requires `dst < src`;
`undoes` forbids `dst < src` (#1886). -/
def edgeOk (e : StepEdge) : DeadlockVerdict :=
  match e.kind with
  | .owes => if e.dst < e.src then .stratified else .owesNotEarlier
  | .undoes => if e.dst < e.src then .undoesEarlier else .stratified

/-- An edge is stratified iff an `owes` edge points strictly earlier and an `undoes` edge does not (#1886). -/
theorem edge_ok_stratified_iff (e : StepEdge) :
    edgeOk e = .stratified ↔
      (e.kind = .owes → e.dst < e.src) ∧ (e.kind = .undoes → ¬(e.dst < e.src)) := by
  cases e with
  | mk src dst kind =>
    cases kind with
    | owes =>
      by_cases h : dst < src <;> simp [edgeOk, h]
    | undoes =>
      by_cases h : dst < src <;> simp [edgeOk, h]

/-- A step that owes itself is rejected as `owesNotEarlier` (#1886). -/
theorem self_owes_rejected (s : Nat) :
    edgeOk ⟨s, s, .owes⟩ = .owesNotEarlier := by
  simp [edgeOk]

/-- A later step writing an earlier step's subject is rejected as `undoesEarlier` (#1886). -/
theorem later_undoes_earlier_rejected (s t : Nat) (h : t < s) :
    edgeOk ⟨s, t, .undoes⟩ = .undoesEarlier := by
  simp [edgeOk, h]

/-- Check all edges of an unfolded flow for deadlock or subject undo (#1886). -/
def checkStratified : List StepEdge → DeadlockVerdict
  | [] => .stratified
  | e :: rest =>
    match edgeOk e with
    | .stratified => checkStratified rest
    | v => v

/-- An unfolded flow is stratified iff every edge passes `edgeOk` (#1886). -/
theorem check_stratified_iff (edges : List StepEdge) :
    checkStratified edges = .stratified ↔ ∀ e ∈ edges, edgeOk e = .stratified := by
  induction edges with
  | nil => simp [checkStratified]
  | cons e rest ih =>
    simp only [checkStratified, List.mem_cons, forall_eq_or_imp]
    cases hv : edgeOk e with
    | stratified => simpa using ih
    | owesNotEarlier => simp
    | undoesEarlier => simp

/-- First unmet `owes` dependency of `step` in `edges` under `trace` (#1886). -/
def firstUnmetDep (step : Nat) (edges : List StepEdge) (trace : List StepEvent) : Option Nat :=
  match edges with
  | [] => none
  | e :: rest =>
    match e.kind with
    | .owes =>
      if e.src = step then
        if stepHolds e.dst trace then firstUnmetDep step rest trace else some e.dst
      else firstUnmetDep step rest trace
    | .undoes => firstUnmetDep step rest trace

/-- `firstUnmetDep` is `none` iff every `owes` dependency of `step` holds in `trace` (#1886). -/
theorem first_unmet_dep_none_iff (step : Nat) (edges : List StepEdge) (trace : List StepEvent) :
    firstUnmetDep step edges trace = none ↔
      ∀ e ∈ edges, e.kind = .owes → e.src = step → stepHolds e.dst trace = true := by
  induction edges with
  | nil => simp [firstUnmetDep]
  | cons e rest ih =>
    simp only [firstUnmetDep, List.mem_cons, forall_eq_or_imp]
    cases hk : e.kind with
    | undoes => simpa [hk] using ih
    | owes =>
      by_cases hs : e.src = step
      · cases hh : stepHolds e.dst trace with
        | true => simpa [hs, hh] using ih
        | false => simp [hs]
      · simp [hs, ih]

/-- Any step returned by `firstUnmetDep` is an unmet `owes` dependency of `step` (#1886). -/
theorem first_unmet_dep_some (step : Nat) (edges : List StepEdge) (trace : List StepEvent) (t : Nat)
    (h : firstUnmetDep step edges trace = some t) :
    ∃ e ∈ edges, e.kind = .owes ∧ e.src = step ∧ e.dst = t ∧ stepHolds t trace = false := by
  induction edges with
  | nil => simp [firstUnmetDep] at h
  | cons e rest ih =>
    simp only [firstUnmetDep] at h
    cases hk : e.kind with
    | undoes =>
      simp only [hk] at h
      obtain ⟨e', hm, hk', hs', hd', hh'⟩ := ih h
      exact ⟨e', List.mem_cons_of_mem e hm, hk', hs', hd', hh'⟩
    | owes =>
      simp only [hk] at h
      by_cases hs : e.src = step
      · simp only [hs, ite_true] at h
        cases hh : stepHolds e.dst trace with
        | true =>
          simp only [hh, ite_true] at h
          obtain ⟨e', hm, hk', hs', hd', hh'⟩ := ih h
          exact ⟨e', List.mem_cons_of_mem e hm, hk', hs', hd', hh'⟩
        | false =>
          simp only [hh, Bool.false_eq_true, ite_false, Option.some.injEq] at h
          subst h
          exact ⟨e, List.mem_cons_self, hk, hs, rfl, hh⟩
      · simp only [hs, ite_false] at h
        obtain ⟨e', hm, hk', hs', hd', hh'⟩ := ih h
        exact ⟨e', List.mem_cons_of_mem e hm, hk', hs', hd', hh'⟩

/-- Bounded walk from an unmet step `cur` to an unmet step whose own `owes` dependencies all hold (#1886). -/
def nextAllowedWalk (edges : List StepEdge) (trace : List StepEvent) : Nat → Nat → Option Nat
  | cur, 0 =>
    match firstUnmetDep cur edges trace with
    | none => some cur
    | some _ => none
  | cur, fuel + 1 =>
    match firstUnmetDep cur edges trace with
    | none => some cur
    | some deeper => nextAllowedWalk edges trace deeper fuel

/-- The next step a refusal of `target` names: walks down unmet `owes` edges until reaching
an unmet step that is itself allowed (#1886). -/
def nextAllowedStep (target : Nat) (edges : List StepEdge) (trace : List StepEvent) (fuel : Nat) :
    Option Nat :=
  match firstUnmetDep target edges trace with
  | none => none
  | some t => nextAllowedWalk edges trace t fuel

private theorem nextAllowedWalk_sound (edges : List StepEdge) (trace : List StepEvent) :
    ∀ fuel cur u,
      stepHolds cur trace = false →
      nextAllowedWalk edges trace cur fuel = some u →
      stepHolds u trace = false ∧ firstUnmetDep u edges trace = none
  | 0, cur, u, hcur, hw => by
    simp only [nextAllowedWalk] at hw
    cases hm : firstUnmetDep cur edges trace with
    | none =>
      simp only [hm, Option.some.injEq] at hw
      subst hw
      exact ⟨hcur, hm⟩
    | some _ => simp [hm] at hw
  | fuel + 1, cur, u, hcur, hw => by
    simp only [nextAllowedWalk] at hw
    cases hm : firstUnmetDep cur edges trace with
    | none =>
      simp only [hm, Option.some.injEq] at hw
      subst hw
      exact ⟨hcur, hm⟩
    | some deeper =>
      simp only [hm] at hw
      obtain ⟨_, _, _, _, _, hdeeper⟩ := first_unmet_dep_some cur edges trace deeper hm
      exact nextAllowedWalk_sound edges trace fuel deeper u hdeeper hw

/-- Soundness: whenever `nextAllowedStep` names a step `u`, `u` is unmet and every `owes`
dependency of `u` already holds in `trace`, so `u` is itself allowed (#1886). -/
theorem next_allowed_step_is_allowed
    (target : Nat) (edges : List StepEdge) (trace : List StepEvent) (fuel u : Nat)
    (h : nextAllowedStep target edges trace fuel = some u) :
    stepHolds u trace = false ∧ firstUnmetDep u edges trace = none := by
  simp only [nextAllowedStep] at h
  cases hm : firstUnmetDep target edges trace with
  | none => simp [hm] at h
  | some t =>
    simp only [hm] at h
    obtain ⟨_, _, _, _, _, ht⟩ := first_unmet_dep_some target edges trace t hm
    exact nextAllowedWalk_sound edges trace fuel t u ht h

private theorem nextAllowedWalk_complete (edges : List StepEdge) (trace : List StepEvent)
    (hstrat : ∀ e ∈ edges, edgeOk e = .stratified) :
    ∀ fuel cur, cur ≤ fuel → stepHolds cur trace = false →
      ∃ u, nextAllowedWalk edges trace cur fuel = some u ∧ u ≤ cur ∧
        stepHolds u trace = false ∧ firstUnmetDep u edges trace = none
  | 0, cur, hle, hcur => by
    have h0 : cur = 0 := Nat.eq_zero_of_le_zero hle
    subst h0
    cases hm : firstUnmetDep 0 edges trace with
    | none => exact ⟨0, by simp [nextAllowedWalk, hm], Nat.le_refl 0, hcur, hm⟩
    | some deeper =>
      obtain ⟨e, he_mem, hk, hs, hd, _⟩ := first_unmet_dep_some 0 edges trace deeper hm
      have hlt : e.dst < e.src := ((edge_ok_stratified_iff e).mp (hstrat e he_mem)).1 hk
      rw [hs, hd] at hlt
      exact absurd hlt (Nat.not_lt_zero deeper)
  | fuel + 1, cur, hle, hcur => by
    cases hm : firstUnmetDep cur edges trace with
    | none => exact ⟨cur, by simp [nextAllowedWalk, hm], Nat.le_refl cur, hcur, hm⟩
    | some deeper =>
      obtain ⟨e, he_mem, hk, hs, hd, hdeeper⟩ := first_unmet_dep_some cur edges trace deeper hm
      have hlt : deeper < cur := by
        have := ((edge_ok_stratified_iff e).mp (hstrat e he_mem)).1 hk
        simpa [hs, hd] using this
      have hdf : deeper ≤ fuel := Nat.le_of_lt_succ (Nat.lt_of_lt_of_le hlt hle)
      obtain ⟨u, hw, hule, huh, hunone⟩ := nextAllowedWalk_complete edges trace hstrat fuel deeper hdf hdeeper
      exact ⟨u, by simp [nextAllowedWalk, hm, hw], Nat.le_trans hule (Nat.le_of_lt hlt), huh, hunone⟩

/-- Completeness under stratification: when `edges` is stratified and `target` has an unmet
dependency `t ≤ fuel`, `nextAllowedStep` always names an earlier step `u < target` that is
unmet and itself allowed right now (#1886). -/
theorem next_allowed_step_stratified_complete
    (target : Nat) (edges : List StepEdge) (trace : List StepEvent) (fuel t : Nat)
    (hstrat : checkStratified edges = .stratified)
    (hunmet : firstUnmetDep target edges trace = some t)
    (hfuel : t ≤ fuel) :
    ∃ u, nextAllowedStep target edges trace fuel = some u ∧ u < target ∧
      stepHolds u trace = false ∧ firstUnmetDep u edges trace = none := by
  have hall := (check_stratified_iff edges).mp hstrat
  obtain ⟨e, he_mem, hk, hs, hd, ht⟩ := first_unmet_dep_some target edges trace t hunmet
  have hlt : t < target := by
    have := ((edge_ok_stratified_iff e).mp (hall e he_mem)).1 hk
    simpa [hs, hd] using this
  obtain ⟨u, hw, hule, huh, hunone⟩ := nextAllowedWalk_complete edges trace hall fuel t hfuel ht
  exact ⟨u, by simp [nextAllowedStep, hunmet, hw], Nat.lt_of_le_of_lt hule hlt, huh, hunone⟩

end Calculus.FollowedFlow
