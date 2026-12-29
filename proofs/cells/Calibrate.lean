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
]

run_cmd runCalibrationChunks `Extracted [`Cells] [calSpecs]

end Cells.Calibrate
