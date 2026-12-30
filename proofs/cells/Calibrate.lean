import Lean
import Aeneas
import Cells
import TautenMachine.Calibrate

/-!
# In-Lean proof calibration for `writfold-cells` (#1400)

Kernel-replayed perturbation calibration over all 15 extracted functions in
`Extracted.WritfoldCells` and their specs/headline theorems in `Cells`,
using `TautenMachine.Calibrate.runCalibrationChunks`.
-/

open Lean Elab Command Tauten.Calibrate

namespace Cells.Calibrate

private def calSpecs : List ClaimSpec := [
  { fn := `writfold_cells.cut.fits_all, theorems := [`Cells.Cut.fits_all_spec, `Cells.Cut.fits_all_loop_spec], total := some `Cells.Cut.fits_all_spec },
  { fn := `writfold_cells.cut.keep_back, theorems := [`Cells.Cut.keep_back_spec, `Cells.Cut.keep_back_loop_spec], total := some `Cells.Cut.keep_back_spec },
  { fn := `writfold_cells.cut.keep_front, theorems := [`Cells.Cut.keep_front_spec, `Cells.Cut.keep_front_loop_spec], total := some `Cells.Cut.keep_front_spec },
  { fn := `writfold_cells.cut.keep, theorems := [`Cells.Cut.keep_spec, `Cells.Cut.keep_total, `Cells.Cut.keep_whole, `Cells.Cut.keep_fits, `Cells.Cut.keep_most], total := some `Cells.Cut.keep_total },
  { fn := `writfold_cells.row.slot_width, theorems := [`Cells.Row.slot_width_spec], total := some `Cells.Row.slot_width_spec },
  { fn := `writfold_cells.row.min_width, theorems := [`Cells.Row.min_width_spec], total := some `Cells.Row.min_width_spec },
  { fn := `writfold_cells.row.can_give_way, theorems := [`Cells.Row.can_give_way_spec], total := some `Cells.Row.can_give_way_spec },
  { fn := `writfold_cells.row.measure, theorems := [`Cells.Row.measure_spec, `Cells.Row.measure_loop_spec], total := some `Cells.Row.measure_spec },
  { fn := `writfold_cells.row.initial_widths, theorems := [`Cells.Row.initial_widths_spec], total := some `Cells.Row.initial_widths_spec },
  { fn := `writfold_cells.row.set_at, theorems := [`Cells.Row.set_at_spec], total := some `Cells.Row.set_at_spec },
  { fn := `writfold_cells.row.pick_victim, theorems := [`Cells.Row.pick_victim_spec], total := some `Cells.Row.pick_victim_spec },
  { fn := `writfold_cells.row.step_victim, theorems := [`Cells.Row.step_victim_spec], total := some `Cells.Row.step_victim_spec },
  { fn := `writfold_cells.row.emit_spans, theorems := [`Cells.Row.emit_spans_spec], total := some `Cells.Row.emit_spans_spec },
  { fn := `writfold_cells.row.fallback_stays, theorems := [`Cells.Row.fallback_stays_spec], total := some `Cells.Row.fallback_stays_spec },
  { fn := `writfold_cells.row.place, theorems := [`Cells.Row.place_spec, `Cells.Row.place_loop_spec, `Cells.Row.place_total, `Cells.Row.place_within, `Cells.Row.place_apart, `Cells.Row.place_stays, `Cells.Row.place_order, `Cells.Row.place_still], total := some `Cells.Row.place_total },
  { fn := `writfold_cells.sticky.latest_above, theorems := [`Cells.Sticky.latest_above_spec, `Cells.Sticky.latest_above_loop_spec], total := some `Cells.Sticky.latest_above_spec },
  { fn := `writfold_cells.sticky.resolve, theorems := [`Cells.Sticky.resolve_spec, `Cells.Sticky.resolve_total, `Cells.Sticky.height_conserved, `Cells.Sticky.body_floor, `Cells.Sticky.pinned_is_strictly_above, `Cells.Sticky.no_duplicate_with_visible_prompt, `Cells.Sticky.never_occludes_any_prompt, `Cells.Sticky.nearest_above_maximality, `Cells.Sticky.monotone_in_scroll, `Cells.Sticky.zero_jitter_stability, `Cells.Sticky.empty_and_top_unpinned], total := some `Cells.Sticky.resolve_total },
  { fn := `writfold_cells.sticky.prev_prompt, theorems := [`Cells.Sticky.prev_prompt_spec, `Cells.Sticky.prev_prompt_loop_spec, `Cells.Sticky.jump_lands_unpinned], total := some `Cells.Sticky.prev_prompt_spec },
  { fn := `writfold_cells.sticky.next_prompt, theorems := [`Cells.Sticky.next_prompt_spec, `Cells.Sticky.next_prompt_loop_spec, `Cells.Sticky.jump_lands_unpinned], total := some `Cells.Sticky.next_prompt_spec },
  { fn := `writfold_cells.sticky.is_pre_cut, theorems := [`Cells.Sticky.pre_cut_iff], total := some `Cells.Sticky.pre_cut_iff },
]

run_cmd runCalibrationChunks `Extracted [`Cells] [calSpecs]

end Cells.Calibrate
