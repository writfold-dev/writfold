import Lean
import Cells

/-!
# Axiom audit for `writfold-cells` (#1400, RFC 2026-12-24-layout-kernel)

Every theorem under `Cells` is audited: its transitive axioms must be a subset
of Lean's standard three (`propext`, `Classical.choice`, `Quot.sound`), and
every required headline claim and helper spec must exist.
-/
open Lean Elab Command

def allowedAxioms : List Name := [``propext, ``Classical.choice, ``Quot.sound]

def claims : List Name := [
  -- Cut laws (`writfold_cells::cut`)
  ``Cells.Cut.fits_all_loop_spec,
  ``Cells.Cut.fits_all_spec,
  ``Cells.Cut.keep_back_loop_spec,
  ``Cells.Cut.keep_back_spec,
  ``Cells.Cut.keep_front_loop_spec,
  ``Cells.Cut.keep_front_spec,
  ``Cells.Cut.keep_spec,
  ``Cells.Cut.keep_total,
  ``Cells.Cut.keep_whole,
  ``Cells.Cut.keep_fits,
  ``Cells.Cut.keep_most,
  -- Row laws (`writfold_cells::row`)
  ``Cells.Row.slot_width_spec,
  ``Cells.Row.min_width_spec,
  ``Cells.Row.can_give_way_spec,
  ``Cells.Row.measure_loop_spec,
  ``Cells.Row.measure_spec,
  ``Cells.Row.initial_widths_spec,
  ``Cells.Row.set_at_spec,
  ``Cells.Row.pick_victim_spec,
  ``Cells.Row.step_victim_spec,
  ``Cells.Row.emit_spans_spec,
  ``Cells.Row.fallback_stays_spec,
  ``Cells.Row.place_loop_spec,
  ``Cells.Row.place_spec,
  ``Cells.Row.place_total,
  ``Cells.Row.place_within,
  ``Cells.Row.place_apart,
  ``Cells.Row.place_stays,
  ``Cells.Row.place_order,
  ``Cells.Row.place_still,
]

def cellsTheorems (env : Environment) : Array Name :=
  (env.constants.fold (init := (#[] : Array Name)) fun acc decl info =>
    if (`Cells).isPrefixOf decl && decl.isInternal = false && info.isThm then acc.push decl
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
