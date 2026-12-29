import Lean
import Owner

/-!
# Axiom audit for `crates/writfold-harness-view/src/owner` (#1795)

Every theorem under `Calculus.Screen` is audited: its transitive axioms must
be a subset of Lean's standard three (`propext`, `Classical.choice`,
`Quot.sound`), and all 59 required theorems (42 laws and 17 equations/lemmas)
must exist.
-/
open Lean Elab Command

def allowedAxioms : List Name := [``propext, ``Classical.choice, ``Quot.sound]

def claims : List Name := [
  ``Calculus.Screen.step_key_drop,
  ``Calculus.Screen.step_key_route,
  ``Calculus.Screen.route_none,
  ``Calculus.Screen.route_early,
  ``Calculus.Screen.route_back,
  ``Calculus.Screen.route_take,
  ``Calculus.Screen.route_box,
  ``Calculus.Screen.route_prompt,
  ``Calculus.Screen.raise_le,
  ``Calculus.Screen.drops_enter,
  ``Calculus.Screen.toggle_is_not_dropped,
  ``Calculus.Screen.box_seen_first,
  ``Calculus.Screen.older_never_answers,
  ``Calculus.Screen.enter_after_a_box_is_dropped,
  ``Calculus.Screen.held_enter_stays_dropped,
  ``Calculus.Screen.only_enter_is_guarded,
  ``Calculus.Screen.edit_box,
  ``Calculus.Screen.settle_gave,
  ``Calculus.Screen.prompt_gave,
  ``Calculus.Screen.route_gave,
  ``Calculus.Screen.only_a_word_gives,
  ``Calculus.Screen.word_gives_what_was_drawn,
  ``Calculus.Screen.stale_word_gives_nothing,
  ``Calculus.Screen.said_when_ripe,
  ``Calculus.Screen.ripe_is_quiet,
  ``Calculus.Screen.sound_settle,
  ``Calculus.Screen.sound_route,
  ``Calculus.Screen.sound_step,
  ``Calculus.Screen.sound_run,
  ``Calculus.Screen.box_leaves_a_draft,
  ``Calculus.Screen.drawn_settle,
  ``Calculus.Screen.drawn_route,
  ``Calculus.Screen.drawn_step,
  ``Calculus.Screen.drawn_run,
  ``Calculus.Screen.answer_is_drawn,
  ``Calculus.Screen.list_takes_the_keyboard,
  ``Calculus.Screen.down_takes_the_keyboard,
  ``Calculus.Screen.prompt_takes_back,
  ``Calculus.Screen.waits_sticks,
  ``Calculus.Screen.typed_text_locks,
  ``Calculus.Screen.asked_over_a_draft_waits,
  ``Calculus.Screen.next_box_starts_again,
  ``Calculus.Screen.ctrl_g_gives,
  ``Calculus.Screen.ctrl_g_gives_back,
  ``Calculus.Screen.ctrl_g_was_seen,
  ``Calculus.Screen.old_ctrl_g_gives_nothing,
  ``Calculus.Screen.enter_after_an_old_ctrl_g_is_dropped,
  ``Calculus.Screen.back_starts_again,
  ``Calculus.Screen.unread_key_answers_nothing_after_the_return,
  ``Calculus.Screen.enter_older_than_the_return_is_dropped,
  ``Calculus.Screen.stood_starts_again,
  ``Calculus.Screen.stood_keeps_what_ctrl_g_gave,
  ``Calculus.Screen.run_append,
  ``Calculus.Screen.still_before_due,
  ``Calculus.Screen.ripe_at_due,
  ``Calculus.Screen.nothing_due_nothing_changes,
  ``Calculus.Screen.alone_has_a_timer,
  ``Calculus.Screen.locked_has_no_timer,
  ``Calculus.Screen.rest_has_no_timer,
]

def isTheorem : ConstantInfo → Bool
  | .thmInfo _ => true
  | _ => false

def ownerTheorems (env : Environment) : Array Name :=
  (env.constants.fold (init := (#[] : Array Name)) fun acc decl info =>
    if (`Calculus.Screen).isPrefixOf decl && decl.isInternal = false && isTheorem info then
      acc.push decl
    else acc).qsort (fun a b => a.toString < b.toString)

def auditAxioms : CommandElabM Unit := do
  let env ← getEnv
  let sorted := ownerTheorems env
  if sorted.isEmpty then
    throwError "axiom audit: no theorems under Calculus.Screen"
  for decl in sorted do
    let axioms := (← collectAxioms decl).qsort (fun a b => a.toString < b.toString)
    for ax in axioms do
      unless allowedAxioms.contains ax do
        throwError "axiom audit: {decl} depends on {ax}, which is not a standard Lean axiom"
  for claim in claims do
    unless sorted.contains claim do
      throwError "axiom audit: required claim {claim} is missing or is not a theorem"
  logInfo m!"AXIOM_AUDIT ok: {sorted.size} theorems, {claims.length} required claims, axioms ⊆ {allowedAxioms}"

run_cmd auditAxioms
