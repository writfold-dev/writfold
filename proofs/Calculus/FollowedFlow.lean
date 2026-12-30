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

end Calculus.FollowedFlow
