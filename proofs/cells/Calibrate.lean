import Lean
import Cells
import TautenMachine.Calibrate

/-!
# Single-Session In-Lean Proof Calibration for `writfold-cells` (#1400, #1923)

Kernel-replayed perturbation calibration over all pure-integer layout functions
in `Cells.{Cut,Row,Sticky,C4}` and their domain theorems, using
`TautenMachine.Calibrate.runCalibration` (zero Aeneas/WP boilerplate).
-/

open Lean Elab Command Tauten.Calibrate

namespace Cells.Calibrate

private def calSpecs : List ClaimSpec := [
  -- Cut (`Cells.Cut`)
  { fn := `Cells.Cut.fitsAll, theorems := [`Cells.Cut.fits_all_iff] },
  { fn := `Cells.Cut.keepBack, theorems := [`Cells.Cut.keep_back_spec] },
  { fn := `Cells.Cut.keepFront, theorems := [`Cells.Cut.keep_front_spec] },
  { fn := `Cells.Cut.keep, theorems := [`Cells.Cut.keep_whole, `Cells.Cut.keep_fits, `Cells.Cut.keep_most] },
  -- Row (`Cells.Row`)
  { fn := `Cells.Row.slotWidth, theorems := [`Cells.Row.min_le_slot, `Cells.Row.place_still] },
  { fn := `Cells.Row.minWidth, theorems := [`Cells.Row.min_le_slot, `Cells.Row.place_stays] },
  { fn := `Cells.Row.canGiveWay, theorems := [`Cells.Row.place_order] },
  { fn := `Cells.Row.measure, theorems := [`Cells.Row.measure_le_width, `Cells.Row.place_apart] },
  { fn := `Cells.Row.pickVictim, theorems := [`Cells.Row.place_stays, `Cells.Row.place_order] },
  { fn := `Cells.Row.stepVictim, theorems := [`Cells.Row.place_stays, `Cells.Row.place_order] },
  { fn := `Cells.Row.emitSpans, theorems := [`Cells.Row.place_total, `Cells.Row.place_within, `Cells.Row.place_apart] },
  { fn := `Cells.Row.fallbackStays, theorems := [`Cells.Row.place_total, `Cells.Row.place_within, `Cells.Row.place_apart] },
  { fn := `Cells.Row.place, theorems := [`Cells.Row.place_total, `Cells.Row.place_within, `Cells.Row.place_apart, `Cells.Row.place_stays, `Cells.Row.place_still] },
  -- Sticky (`Cells.Sticky`)
  { fn := `Cells.Sticky.latestAbove, theorems := [`Cells.Sticky.latest_above_spec] },
  { fn := `Cells.Sticky.resolve, theorems := [
      `Cells.Sticky.height_conserved,
      `Cells.Sticky.body_floor,
      `Cells.Sticky.pinned_is_strictly_above,
      `Cells.Sticky.no_duplicate_with_visible_prompt,
      `Cells.Sticky.never_occludes_any_prompt,
      `Cells.Sticky.nearest_above_maximality,
      `Cells.Sticky.monotone_in_scroll,
      `Cells.Sticky.zero_jitter_stability,
      `Cells.Sticky.empty_and_top_unpinned,
    ] },
  { fn := `Cells.Sticky.prevPrompt, theorems := [`Cells.Sticky.prev_prompt_spec, `Cells.Sticky.jump_lands_unpinned] },
  { fn := `Cells.Sticky.nextPrompt, theorems := [`Cells.Sticky.next_prompt_spec, `Cells.Sticky.jump_lands_unpinned] },
  { fn := `Cells.Sticky.isPreCut, theorems := [`Cells.Sticky.pre_cut_iff] },
  -- C4 readiness (`Cells.C4`)
  { fn := `Cells.C4.trackFill, theorems := [`Cells.C4.trackFill_laws] },
  { fn := `Cells.C4.stopAt, theorems := [`Cells.C4.stopAt_in_bounds_and_mono] },
  { fn := `Cells.C4.windowFollow, theorems := [`Cells.C4.windowFollow_in_window] },
]

run_cmd runCalibration `Cells `Cells calSpecs

end Cells.Calibrate
