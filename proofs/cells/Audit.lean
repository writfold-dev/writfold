import Lean
import Cells

/-!
# Axiom Audit for `writfold-cells` (#1400, #1923)

Every theorem under `Cells` is audited: its transitive axioms must be a subset
of Lean's standard three (`propext`, `Classical.choice`, `Quot.sound` — zero
`sorry`, zero `native_decide`, zero `ofReduceBool`), and every required headline
claim must exist.
-/
open Lean Elab Command

def allowedAxioms : List Name := [``propext, ``Classical.choice, ``Quot.sound]

def claims : List Name := [
  -- Cut laws (`writfold_cells::cut`)
  ``Cells.Cut.fits_all_iff,
  ``Cells.Cut.keep_back_spec,
  ``Cells.Cut.keep_front_spec,
  ``Cells.Cut.keep_whole,
  ``Cells.Cut.keep_fits,
  ``Cells.Cut.keep_most,
  -- Row laws (`writfold_cells::row`)
  ``Cells.Row.min_le_slot,
  ``Cells.Row.measure_le_width,
  ``Cells.Row.place_total,
  ``Cells.Row.place_within,
  ``Cells.Row.place_apart,
  ``Cells.Row.place_stays,
  ``Cells.Row.place_order,
  ``Cells.Row.place_still,
  -- Sticky prompt laws (`writfold_cells::sticky`)
  ``Cells.Sticky.latest_above_spec,
  ``Cells.Sticky.height_conserved,
  ``Cells.Sticky.body_floor,
  ``Cells.Sticky.pinned_is_strictly_above,
  ``Cells.Sticky.no_duplicate_with_visible_prompt,
  ``Cells.Sticky.never_occludes_any_prompt,
  ``Cells.Sticky.nearest_above_maximality,
  ``Cells.Sticky.monotone_in_scroll,
  ``Cells.Sticky.zero_jitter_stability,
  ``Cells.Sticky.empty_and_top_unpinned,
  ``Cells.Sticky.prev_prompt_spec,
  ``Cells.Sticky.next_prompt_spec,
  ``Cells.Sticky.jump_lands_unpinned,
  ``Cells.Sticky.pre_cut_iff,
  -- C4 readiness laws (`track::fill`, `track::stops`, `window::follow`)
  ``Cells.C4.trackFill_laws,
  ``Cells.C4.stopAt_in_bounds_and_mono,
  ``Cells.C4.windowFollow_in_window,
]

private def isThmInfo : ConstantInfo → Bool
  | .thmInfo _ => true
  | _ => false

def cellsTheorems (env : Environment) : Array Name :=
  (env.constants.fold (init := (#[] : Array Name)) fun acc decl info =>
    if (`Cells).isPrefixOf decl && decl.isInternal = false && isThmInfo info then acc.push decl
    else acc).qsort (fun a b => a.toString < b.toString)

def auditAxioms : CommandElabM Unit := do
  let env ← getEnv
  let sorted := cellsTheorems env
  if sorted.isEmpty then
    throwError "axiom audit: no theorems under Cells"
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
