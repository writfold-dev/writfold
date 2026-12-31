import Calculus.Change
import Extracted.WritfoldCore.Native.Change
import Extracted.WritfoldCore.Native.Change.Cell

/-!
# Multi-file change admission, recovery report, and observed view renewal
(#1736, #1740)

`native::change::{observed, admits_named, admits_whole, renew_observed,
observed_saw, move_cells, admit, stands}` implement `Calculus.Change` for
every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def changeHeldOf : native.change.Held → Calculus.Change.Held
  | .None => .none
  | .Lost => .lost
  | .Named g => .named g.val
  | .Whole g => .whole g.val

def changeStandingOf : native.change.Standing → Calculus.Change.Standing
  | .Absent => .absent
  | .Stands h g => .stands (changeHeldOf h) g.val
  | .Moved => .moved
  | .Unknown => .unknown

def changeWantOf : native.change.Want → Calculus.Change.Want
  | .Absent => .absent
  | .Whole a => .whole a
  | .Named => .named
  | .Found => .found

def changeEntryOf (e : native.change.Entry) : Calculus.Change.Entry :=
  ⟨e.cell.val, changeWantOf e.want, changeStandingOf e.standing⟩

def changeMoveCellsOf (m : native.change.MoveCells) : Calculus.Change.MoveCells :=
  ⟨changeEntryOf m.first, changeEntryOf m.second⟩

def changeRefusalOf : native.change.Refusal → Calculus.Change.Refusal
  | .Empty => .empty
  | .Duplicate => .duplicate
  | .Unknown => .unknown
  | .Exists => .exists_
  | .Missing => .missing
  | .Lost => .lost
  | .Stale => .stale
  | .NotWhole => .notWhole

def changeAdmittedOf : native.change.Admitted → Calculus.Change.Admitted
  | .Yes => .yes
  | .Refused i why => .refused i.val (changeRefusalOf why)

def changeFoundOf : native.change.Found → Calculus.Change.Found
  | .New => .new
  | .Old => .old
  | .Other => .other

def changeStandsOf : native.change.Stands → Calculus.Change.Stands
  | .All => .all
  | .Some n => .some n.val
  | .None => .none

theorem change_observed_implements (g : U64) :
    native.change.observed g ⦃ r => changeHeldOf r = Calculus.Change.observed g.val ⦄ := by
  simp [native.change.observed, changeHeldOf, Calculus.Change.observed]

theorem change_admits_named_implements (h : native.change.Held) (g : U64) :
    native.change.admits_named h g ⦃ r =>
      r = Calculus.Change.admitsNamed (changeHeldOf h) g.val ⦄ := by
  cases h with
  | None => simp [native.change.admits_named, changeHeldOf, Calculus.Change.admitsNamed]
  | Lost => simp [native.change.admits_named, changeHeldOf, Calculus.Change.admitsNamed]
  | Named g0 =>
    simp only [native.change.admits_named, WP.spec_ok, changeHeldOf, Calculus.Change.admitsNamed]
    by_cases he : g0 = g
    · subst he; simp
    · have hne : g0.val ≠ g.val := fun hv => he (UScalar.eq_of_val_eq hv)
      simp [he, hne]
  | Whole g0 =>
    simp only [native.change.admits_named, WP.spec_ok, changeHeldOf, Calculus.Change.admitsNamed]
    by_cases he : g0 = g
    · subst he; simp
    · have hne : g0.val ≠ g.val := fun hv => he (UScalar.eq_of_val_eq hv)
      simp [he, hne]

theorem change_admits_whole_implements (h : native.change.Held) (g : U64) :
    native.change.admits_whole h g ⦃ r =>
      r = Calculus.Change.admitsWhole (changeHeldOf h) g.val ⦄ := by
  cases h with
  | None => simp [native.change.admits_whole, changeHeldOf, Calculus.Change.admitsWhole]
  | Lost => simp [native.change.admits_whole, changeHeldOf, Calculus.Change.admitsWhole]
  | Named _ => simp [native.change.admits_whole, changeHeldOf, Calculus.Change.admitsWhole]
  | Whole g0 =>
    simp only [native.change.admits_whole, WP.spec_ok, changeHeldOf, Calculus.Change.admitsWhole]
    by_cases he : g0 = g
    · subst he; simp
    · have hne : g0.val ≠ g.val := fun hv => he (UScalar.eq_of_val_eq hv)
      simp [he, hne]

theorem change_renew_observed_implements (h : native.change.Held) (fg : U64) (mb : Bool) (ng : U64) :
    native.change.renew_observed h fg mb ng ⦃ r =>
      changeHeldOf r = Calculus.Change.renewObserved (changeHeldOf h) fg.val mb ng.val ⦄ := by
  cases h with
  | None =>
    simp [native.change.renew_observed, native.change.observed, changeHeldOf,
      Calculus.Change.renewObserved, Calculus.Change.observed]
  | Lost =>
    simp [native.change.renew_observed, changeHeldOf, Calculus.Change.renewObserved]
  | Named g =>
    unfold native.change.renew_observed Calculus.Change.renewObserved
    simp only [changeHeldOf]
    by_cases he : g = fg
    · subst he
      cases mb <;> simp [native.change.observed, Calculus.Change.observed]
    · have hne : g.val ≠ fg.val := fun hv => he (UScalar.eq_of_val_eq hv)
      simp [he, hne]
  | Whole g =>
    unfold native.change.renew_observed Calculus.Change.renewObserved
    simp only [changeHeldOf]
    by_cases he : g = fg
    · subst he
      cases mb <;> simp [native.change.observed, Calculus.Change.observed]
    · have hne : g.val ≠ fg.val := fun hv => he (UScalar.eq_of_val_eq hv)
      simp [he, hne]

theorem change_observed_saw_implements (h : native.change.Held) (rec whole : Bool) :
    native.change.observed_saw h rec whole ⦃ r =>
      r = Calculus.Change.observedSaw (changeHeldOf h) rec whole ⦄ := by
  simp [native.change.observed_saw, Calculus.Change.observedSaw]

theorem change_move_cells_implements (src dst : U64)
    (srcS dstS : native.change.Standing) :
    native.change.move_cells src dst srcS dstS ⦃ r =>
      changeMoveCellsOf r =
        Calculus.Change.moveCells src.val dst.val (changeStandingOf srcS) (changeStandingOf dstS) ⦄ := by
  simp [native.change.move_cells, changeMoveCellsOf, changeEntryOf, changeWantOf,
    Calculus.Change.moveCells]

theorem change_check_one_spec (want : native.change.Want) (standing : native.change.Standing) :
    native.change.check_one want standing ⦃ r =>
      r.map changeRefusalOf =
        Calculus.Change.checkOne (changeWantOf want) (changeStandingOf standing) ⦄ := by
  cases standing with
  | Unknown =>
    simp [native.change.check_one, changeStandingOf, changeRefusalOf, Calculus.Change.checkOne]
  | Absent =>
    cases want with
    | Absent => simp [native.change.check_one, changeWantOf, changeStandingOf, Calculus.Change.checkOne]
    | Whole a =>
      cases a <;> simp [native.change.check_one, changeWantOf, changeStandingOf, changeRefusalOf,
        Calculus.Change.checkOne]
    | Named => simp [native.change.check_one, changeWantOf, changeStandingOf, changeRefusalOf,
        Calculus.Change.checkOne]
    | Found => simp [native.change.check_one, changeWantOf, changeStandingOf, changeRefusalOf,
        Calculus.Change.checkOne]
  | Moved =>
    cases want <;> simp [native.change.check_one, changeWantOf, changeStandingOf, changeRefusalOf,
      Calculus.Change.checkOne]
  | Stands h g =>
    cases want with
    | Absent =>
      simp [native.change.check_one, changeWantOf, changeStandingOf, changeRefusalOf,
        Calculus.Change.checkOne]
    | Whole a =>
      unfold native.change.check_one Calculus.Change.checkOne
      simp only [changeWantOf, changeStandingOf]
      cases h with
      | Lost => simp [changeHeldOf, changeRefusalOf, Calculus.Change.admitsWhole]
      | None | Named _ | Whole _ =>
        step with change_admits_whole_implements as ⟨b, hb⟩
        cases b
        · simp only [← hb, Bool.false_eq_true, ↓reduceIte]; simp [changeHeldOf, changeRefusalOf]
        · simp [← hb]
    | Named =>
      unfold native.change.check_one Calculus.Change.checkOne
      simp only [changeWantOf, changeStandingOf]
      cases h with
      | Lost => simp [changeHeldOf, changeRefusalOf, Calculus.Change.admitsNamed]
      | None | Named _ | Whole _ =>
        step with change_admits_named_implements as ⟨b, hb⟩
        cases b
        · simp only [← hb, Bool.false_eq_true, ↓reduceIte]; simp [changeHeldOf, changeRefusalOf]
        · simp [← hb]
    | Found =>
      unfold native.change.check_one Calculus.Change.checkOne
      simp only [changeWantOf, changeStandingOf]
      cases h with
      | Lost => simp [changeHeldOf, changeRefusalOf, Calculus.Change.admitsNamed]
      | None | Named _ | Whole _ =>
        step with change_admits_named_implements as ⟨b, hb⟩
        cases b
        · simp only [← hb, Bool.false_eq_true, ↓reduceIte]; simp [changeHeldOf, changeRefusalOf]
        · simp [← hb]

theorem change_seen_before_loop_spec (entries : Slice native.change.Entry) (before : Usize)
    (cell : U64) (j : Usize) (hj : j.val ≤ before.val) (hbl : before.val ≤ entries.val.length)
    (hpre : ∀ k, k < j.val → (entries.val.map changeEntryOf)[k]?.map (·.cell) ≠ some cell.val) :
    native.change.seen_before_loop entries before cell j ⦃ r =>
      r = Calculus.Change.seenBefore (entries.val.map changeEntryOf) before.val cell.val ⦄ := by
  unfold native.change.seen_before_loop
  apply loop.spec_decr_nat (fun j : Usize => before.val - j.val)
    (fun j : Usize => j.val ≤ before.val ∧
      ∀ k, k < j.val → (entries.val.map changeEntryOf)[k]?.map (·.cell) ≠ some cell.val)
  · rintro j ⟨hj, hpre⟩
    unfold native.change.seen_before_loop.body
    dsimp only
    split
    · rename_i hjb
      have hjl : j.val < entries.val.length := by scalar_tac
      split
      · step as ⟨e, he⟩
        split
        · rename_i heq
          simp only [WP.spec_ok]
          symm
          unfold Calculus.Change.seenBefore
          rw [List.any_eq_true]
          have hmem : changeEntryOf e ∈ (entries.val.map changeEntryOf).take before.val := by
            have hjlt : j.val < ((entries.val.map changeEntryOf).take before.val).length := by
              simp; scalar_tac
            have hget : ((entries.val.map changeEntryOf).take before.val)[j.val] = changeEntryOf e := by
              rw [List.getElem_take, List.getElem_map]
              congr 1
              exact he.symm
            rw [← hget]
            exact List.getElem_mem hjlt
          exact ⟨changeEntryOf e, hmem, decide_eq_true (by simp [changeEntryOf, heq])⟩
        · rename_i hne
          step as ⟨j1, hj1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro k hk
          by_cases hkj : k < j.val
          · exact hpre k hkj
          · have : k = j.val := by scalar_tac
            subst this
            rw [List.getElem?_eq_getElem (by simp; exact hjl), List.getElem_map]
            simp only [Option.map_some, changeEntryOf]
            intro hv
            apply hne
            rw [he]
            exact UScalar.eq_of_val_eq (Option.some.inj hv)
      · rename_i hge
        exfalso; apply hge; simp only [Slice.len]; scalar_tac
    · rename_i hge
      have hje : j.val = before.val := by scalar_tac
      simp only [WP.spec_ok]
      symm
      unfold Calculus.Change.seenBefore
      rw [List.any_eq_false]
      intro e hm
      rw [decide_eq_true_eq]
      obtain ⟨k, hk, rfl⟩ := List.mem_iff_getElem.mp hm
      have hkb : k < before.val := by simp at hk; omega
      have hkl : k < entries.val.length := by omega
      have := hpre k (by omega)
      rw [List.getElem?_eq_getElem (by simp; exact hkl)] at this
      simp only [Option.map_some, List.getElem_take] at this ⊢
      intro hv
      exact this (congrArg some hv)
  · exact ⟨hj, hpre⟩

theorem change_seen_before_spec (entries : Slice native.change.Entry) (before : Usize) (cell : U64)
    (hbl : before.val ≤ entries.val.length) :
    native.change.seen_before entries before cell ⦃ r =>
      r = Calculus.Change.seenBefore (entries.val.map changeEntryOf) before.val cell.val ⦄ := by
  apply change_seen_before_loop_spec entries before cell 0#usize (by simp) hbl
  intro k hk; simp at hk

theorem change_admit_loop_spec (entries : Slice native.change.Entry) (i : Usize)
    (T : Calculus.Change.Admitted) (hi : i.val ≤ entries.val.length)
    (hT : Calculus.Change.admitFrom (entries.val.map changeEntryOf) i.val = T) :
    native.change.admit_loop entries i ⦃ r => changeAdmittedOf r = T ⦄ := by
  unfold native.change.admit_loop
  apply loop.spec_decr_nat (fun i : Usize => entries.val.length - i.val)
    (fun i : Usize => i.val ≤ entries.val.length ∧
      Calculus.Change.admitFrom (entries.val.map changeEntryOf) i.val = T)
  · rintro i ⟨hi, hT⟩
    unfold native.change.admit_loop.body
    dsimp only at hi hT ⊢
    split
    · rename_i hlt
      have hil : i.val < entries.val.length := by scalar_tac
      have himap : i.val < (entries.val.map changeEntryOf).length := by simp; exact hil
      step as ⟨e, he⟩
      step with (change_seen_before_spec entries i e.cell (by omega)) as ⟨dup, hdup⟩
      have hemap : (entries.val.map changeEntryOf)[i.val] = changeEntryOf e := by
        rw [List.getElem_map]; congr 1; exact he.symm
      rw [Calculus.Change.admitFrom.eq_def] at hT
      simp only [himap, ↓reduceDIte, hemap] at hT
      split
      · rename_i hdupt
        have hdupt' : Calculus.Change.seenBefore (entries.val.map changeEntryOf) i.val
            (changeEntryOf e).cell = true := by
          simpa [changeEntryOf, hdupt] using hdup.symm
        simp only [hdupt', ↓reduceIte] at hT
        simp only [WP.spec_ok, changeAdmittedOf, changeRefusalOf, ← hT]
      · rename_i hdupf
        have hdup0 : Calculus.Change.seenBefore (entries.val.map changeEntryOf) i.val
            (changeEntryOf e).cell = false := by
          simpa [changeEntryOf, hdupf] using hdup.symm
        simp only [hdup0, Bool.false_eq_true, ↓reduceIte] at hT
        step with change_check_one_spec as ⟨o, ho⟩
        cases o with
        | none =>
          have ho' : Calculus.Change.checkOne (changeEntryOf e).want (changeEntryOf e).standing =
              none := by simpa [changeEntryOf] using ho.symm
          simp only [ho'] at hT
          step as ⟨i1, hi1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          have : i1.val = i.val + 1 := by scalar_tac
          rw [this]; exact hT
        | some why =>
          have ho' : Calculus.Change.checkOne (changeEntryOf e).want (changeEntryOf e).standing =
              some (changeRefusalOf why) := by simpa [changeEntryOf] using ho.symm
          simp only [ho'] at hT
          simp only [WP.spec_ok, changeAdmittedOf, ← hT]
    · rename_i hge
      have himap : ¬ i.val < (entries.val.map changeEntryOf).length := by simp; scalar_tac
      rw [Calculus.Change.admitFrom.eq_def] at hT
      simp only [himap, ↓reduceDIte] at hT
      simp only [WP.spec_ok, changeAdmittedOf, ← hT]
  · exact ⟨hi, hT⟩

/-- `native::change::admit` implements `Calculus.Change.admit` for every entry slice. -/
theorem change_admit_implements (entries : Slice native.change.Entry) :
    native.change.admit entries ⦃ r =>
      changeAdmittedOf r = Calculus.Change.admit (entries.val.map changeEntryOf) ⦄ := by
  unfold native.change.admit Calculus.Change.admit
  step with core.slice.Slice.is_empty_spec as ⟨e, he⟩
  split
  · rename_i hemp
    have : entries.val = [] := by
      have h0 : entries.val.length = 0 := by simpa [Slice.length, hemp] using he.symm
      exact List.length_eq_zero_iff.mp h0
    simp [WP.spec_ok, changeAdmittedOf, changeRefusalOf, this]
  · rename_i hemp
    have hne : entries.val ≠ [] := by
      intro h'; apply hemp; simpa [Slice.length, h'] using he
    have hne' : entries.val.map changeEntryOf ≠ [] := by simpa using hne
    simp only [hne', ↓reduceIte]
    exact change_admit_loop_spec entries 0#usize _ (by simp) rfl

theorem change_stands_loop_spec (found : Slice native.change.Found) :
    native.change.stands_loop found 0#usize 0#usize ⦃ hold =>
      hold.val = ((found.val.map changeFoundOf).filter (fun f => decide (f = .new))).length ⦄ := by
  unfold native.change.stands_loop
  let cnt := fun n =>
    (((found.val.map changeFoundOf).take n).filter (fun f => decide (f = .new))).length
  have step_take : ∀ k (h : k < found.val.length),
      cnt (k + 1) = cnt k + (if changeFoundOf found.val[k] = .new then 1 else 0) := by
    intro k h
    have h' : k < (found.val.map changeFoundOf).length := by simpa using h
    simp only [cnt, List.take_succ_eq_append_getElem h', List.filter_append, List.length_append,
      List.getElem_map]
    cases changeFoundOf found.val[k] <;> simp
  apply loop.spec_decr_nat (fun s : Usize × Usize => found.val.length - s.2.val)
    (fun s : Usize × Usize => s.2.val ≤ found.val.length ∧ s.1.val = cnt s.2.val ∧
      s.1.val ≤ s.2.val)
  · rintro ⟨hold, i⟩ ⟨hi, hcnt, hle⟩
    unfold native.change.stands_loop.body
    dsimp only at hi hcnt hle ⊢
    split
    · rename_i hlt
      have hil : i.val < found.val.length := by scalar_tac
      step as ⟨f, hf⟩
      have hstep := step_take i.val hil
      rw [← hf] at hstep
      cases f with
      | New =>
        step as ⟨h1, hh1⟩
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
        have : i1.val = i.val + 1 := by scalar_tac
        rw [this, hstep]
        simp [changeFoundOf] at *
        scalar_tac
      | Old =>
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
        have : i1.val = i.val + 1 := by scalar_tac
        rw [this, hstep]
        simp [changeFoundOf, hcnt]
      | Other =>
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
        have : i1.val = i.val + 1 := by scalar_tac
        rw [this, hstep]
        simp [changeFoundOf, hcnt]
    · rename_i hge
      have hlen : i.val = found.val.length := by scalar_tac
      have hall : (found.val.map changeFoundOf).take i.val = found.val.map changeFoundOf :=
        List.take_of_length_le (by simp [hlen])
      simp only [WP.spec_ok]
      simpa only [cnt, hall] using hcnt
  · simp [cnt]

/-- `native::change::stands` implements `Calculus.Change.stands` for every slice. -/
theorem change_stands_implements (found : Slice native.change.Found) :
    native.change.stands found ⦃ r =>
      changeStandsOf r = Calculus.Change.stands (found.val.map changeFoundOf) ⦄ := by
  unfold native.change.stands Calculus.Change.stands
  step with change_stands_loop_spec as ⟨hold, hhold⟩
  simp only [List.length_map]
  split
  · rename_i hz
    have : hold.val = 0 := by simp [hz]
    rw [hhold] at this
    simp [WP.spec_ok, changeStandsOf, this]
  · rename_i hnz
    have hnz' : ((found.val.map changeFoundOf).filter (fun f => decide (f = .new))).length ≠ 0 := by
      rw [← hhold]; intro h; apply hnz; exact UScalar.eq_of_val_eq h
    simp only [hnz', ↓reduceIte]
    split
    · rename_i hall
      have : hold.val = found.val.length := by simpa [Slice.len] using congrArg UScalar.val hall
      rw [hhold] at this
      simp [WP.spec_ok, changeStandsOf, this]
    · rename_i hpart
      have hne : ((found.val.map changeFoundOf).filter (fun f => decide (f = .new))).length ≠
          found.val.length := by
        rw [← hhold]; intro h; apply hpart; apply UScalar.eq_of_val_eq; simpa [Slice.len] using h
      simp [WP.spec_ok, changeStandsOf, hne, hhold]

/-! ## Unified single-cell admission and post-stop standing (#1737) -/

def changeRuleOf : native.change.cell.Rule → Calculus.Change.Rule
  | .Put => .put
  | .Splice => .splice
  | .Delete => .delete
  | .Move => .move
  | .Append => .append

def changeCellWantOf : native.change.cell.CellWant → Calculus.Change.CellWant
  | .Absent => .absent
  | .View whole => .view whole
  | .Bytes => .bytes
  | .Digest d => .digest d.val

def changeCellStandingOf : native.change.cell.CellStanding → Calculus.Change.CellStanding
  | .Absent => .absent
  | .Stands d h g => .stands d.val (changeHeldOf h) g.val
  | .Moved => .moved
  | .Unknown => .unknown

def changeCellRefusalOf : native.change.cell.CellRefusal → Calculus.Change.CellRefusal
  | .OutOfScope => .outOfScope
  | .Unknown => .unknown
  | .Exists => .exists_
  | .Missing => .missing
  | .Lost => .lost
  | .Stale => .stale
  | .NotWhole => .notWhole

def changeCellAdmitOf : native.change.cell.CellAdmit → Calculus.Change.CellAdmit
  | .Admit => .admit
  | .Refused why => .refused (changeCellRefusalOf why)

def changeCellOutcomeOf (c : native.change.cell.CellOutcome) : Calculus.Change.CellOutcome :=
  ⟨c.expected.val, c.actual.val, c.is_ancestor, c.readable⟩

/-- `native::change::cell::admit_cell` implements `Calculus.Change.admitCell`
for every scope, want, rule, and standing. -/
theorem change_admit_cell_implements (inScope : Bool) (want : native.change.cell.CellWant)
    (rule : native.change.cell.Rule) (standing : native.change.cell.CellStanding) :
    native.change.cell.admit_cell inScope want rule standing ⦃ r =>
      changeCellAdmitOf r =
        Calculus.Change.admitCell inScope (changeCellWantOf want) (changeRuleOf rule)
          (changeCellStandingOf standing) ⦄ := by
  cases standing with
  | Unknown =>
    simp [native.change.cell.admit_cell, changeCellStandingOf, changeCellAdmitOf,
      changeCellRefusalOf, Calculus.Change.admitCell]
  | Absent =>
    cases inScope with
    | false =>
      simp [native.change.cell.admit_cell, changeCellStandingOf, changeCellAdmitOf,
        changeCellRefusalOf, Calculus.Change.admitCell]
    | true =>
      cases want with
      | Absent =>
        cases rule <;> simp [native.change.cell.admit_cell, native.change.cell.admit_absent,
          changeCellWantOf, changeRuleOf, changeCellStandingOf, changeCellAdmitOf,
          changeCellRefusalOf, Calculus.Change.admitCell]
      | View b =>
        cases b <;> cases rule <;>
          simp [native.change.cell.admit_cell, native.change.cell.admit_absent,
            changeCellWantOf, changeRuleOf, changeCellStandingOf, changeCellAdmitOf,
            changeCellRefusalOf, Calculus.Change.admitCell]
      | Bytes | Digest _ =>
        simp [native.change.cell.admit_cell, native.change.cell.admit_absent,
          changeCellWantOf, changeCellStandingOf, changeCellAdmitOf, changeCellRefusalOf,
          Calculus.Change.admitCell]
  | Moved =>
    cases inScope <;> cases want <;>
      simp [native.change.cell.admit_cell, changeCellWantOf, changeCellStandingOf,
        changeCellAdmitOf, changeCellRefusalOf, Calculus.Change.admitCell]
  | Stands d h g =>
    cases inScope with
    | false =>
      simp [native.change.cell.admit_cell, changeCellStandingOf, changeCellAdmitOf,
        changeCellRefusalOf, Calculus.Change.admitCell]
    | true =>
      cases want with
      | Absent =>
        simp [native.change.cell.admit_cell, native.change.cell.admit_stands,
          changeCellWantOf, changeCellStandingOf, changeCellAdmitOf, changeCellRefusalOf,
          Calculus.Change.admitCell]
      | View b =>
        cases b with
        | true =>
          unfold native.change.cell.admit_cell native.change.cell.admit_stands
            native.change.cell.admit_stands_whole Calculus.Change.admitCell
          simp only [↓reduceIte, Bool.not_true, Bool.false_eq_true, changeCellWantOf,
            changeCellStandingOf]
          step with change_admits_whole_implements as ⟨okw, hokw⟩
          cases okw with
          | true => simp [← hokw, changeCellAdmitOf]
          | false =>
            simp only [← hokw, Bool.false_eq_true, ↓reduceIte]
            cases h <;> simp [changeHeldOf, changeCellAdmitOf, changeCellRefusalOf]
        | false =>
          unfold native.change.cell.admit_cell native.change.cell.admit_stands
            native.change.cell.admit_stands_named Calculus.Change.admitCell
          simp only [↓reduceIte, Bool.not_true, Bool.false_eq_true, changeCellWantOf,
            changeCellStandingOf]
          step with change_admits_named_implements as ⟨okn, hokn⟩
          cases okn with
          | true => simp [← hokn, changeCellAdmitOf]
          | false =>
            simp only [← hokn, Bool.false_eq_true, ↓reduceIte]
            cases h <;> simp [changeHeldOf, changeCellAdmitOf, changeCellRefusalOf]
      | Bytes =>
        unfold native.change.cell.admit_cell native.change.cell.admit_stands
          native.change.cell.admit_stands_named Calculus.Change.admitCell
        simp only [↓reduceIte, Bool.not_true, Bool.false_eq_true, changeCellWantOf,
          changeCellStandingOf]
        step with change_admits_named_implements as ⟨okn, hokn⟩
        cases okn with
        | true => simp [← hokn, changeCellAdmitOf]
        | false =>
          simp only [← hokn, Bool.false_eq_true, ↓reduceIte]
          cases h <;> simp [changeHeldOf, changeCellAdmitOf, changeCellRefusalOf]
      | Digest expected =>
        unfold native.change.cell.admit_cell native.change.cell.admit_stands Calculus.Change.admitCell
        simp only [↓reduceIte, Bool.not_true, Bool.false_eq_true, changeCellWantOf,
          changeCellStandingOf]
        cases h with
        | Lost => simp [changeHeldOf, changeCellAdmitOf, changeCellRefusalOf]
        | None | Named _ | Whole _ =>
          simp only [changeHeldOf]
          by_cases hd : d = expected
          · subst hd
            simp only [↓reduceIte, true_and]
            step with change_admits_named_implements as ⟨okn, hokn⟩
            simp only [changeHeldOf] at hokn
            cases okn <;> simp [← hokn, changeCellAdmitOf, changeCellRefusalOf]
          · have hne : d.val ≠ expected.val := fun hv => hd (UScalar.eq_of_val_eq hv)
            simp [hd, hne, changeCellAdmitOf, changeCellRefusalOf]

theorem change_stands_after_loop_spec (cells : Slice native.change.cell.CellOutcome) :
    native.change.cell.stands_after_loop cells 0#usize 0#usize ⦃ hold =>
      hold.val = ((cells.val.map changeCellOutcomeOf).filter Calculus.Change.outcomeHolds).length ⦄ := by
  unfold native.change.cell.stands_after_loop
  let cnt := fun n =>
    (((cells.val.map changeCellOutcomeOf).take n).filter Calculus.Change.outcomeHolds).length
  have step_take : ∀ k (h : k < cells.val.length),
      cnt (k + 1) = cnt k + (if Calculus.Change.outcomeHolds (changeCellOutcomeOf cells.val[k]) then 1 else 0) := by
    intro k h
    have h' : k < (cells.val.map changeCellOutcomeOf).length := by simpa using h
    simp only [cnt, List.take_succ_eq_append_getElem h', List.filter_append, List.length_append,
      List.getElem_map]
    cases hc : Calculus.Change.outcomeHolds (changeCellOutcomeOf cells.val[k]) <;> simp [hc]
  apply loop.spec_decr_nat (fun s : Usize × Usize => cells.val.length - s.2.val)
    (fun s : Usize × Usize => s.2.val ≤ cells.val.length ∧ s.1.val = cnt s.2.val ∧
      s.1.val ≤ s.2.val)
  · rintro ⟨hold, i⟩ ⟨hi, hcnt, hle⟩
    unfold native.change.cell.stands_after_loop.body
    dsimp only at hi hcnt hle ⊢
    split
    · rename_i hlt
      have hil : i.val < cells.val.length := by scalar_tac
      step as ⟨c, hc⟩
      have hstep := step_take i.val hil
      rw [← hc] at hstep
      rcases c with ⟨exp, act, anc, rd⟩
      cases rd with
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨i1, hi1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
        have : i1.val = i.val + 1 := by scalar_tac
        rw [this, hstep]
        simp [changeCellOutcomeOf, Calculus.Change.outcomeHolds, hcnt]
      | true =>
        simp only [↓reduceIte]
        by_cases heq : act = exp
        · subst heq
          simp only [↓reduceIte]
          step as ⟨h1, hh1⟩
          step as ⟨i1, hi1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
          have : i1.val = i.val + 1 := by scalar_tac
          rw [this, hstep]
          simp [changeCellOutcomeOf, Calculus.Change.outcomeHolds] at *
          scalar_tac
        · have hne : act.val ≠ exp.val := fun hv => heq (UScalar.eq_of_val_eq hv)
          simp only [heq, ↓reduceIte]
          cases anc with
          | true =>
            simp only [↓reduceIte]
            step as ⟨h1, hh1⟩
            step as ⟨i1, hi1⟩
            refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
            have : i1.val = i.val + 1 := by scalar_tac
            rw [this, hstep]
            simp [changeCellOutcomeOf, Calculus.Change.outcomeHolds] at *
            scalar_tac
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte]
            step as ⟨i1, hi1⟩
            refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
            have : i1.val = i.val + 1 := by scalar_tac
            rw [this, hstep]
            simp [changeCellOutcomeOf, Calculus.Change.outcomeHolds, hne, hcnt]
    · rename_i hge
      have hlen : i.val = cells.val.length := by scalar_tac
      have hall : (cells.val.map changeCellOutcomeOf).take i.val = cells.val.map changeCellOutcomeOf :=
        List.take_of_length_le (by simp [hlen])
      simp only [WP.spec_ok]
      simpa only [cnt, hall] using hcnt
  · simp [cnt]

/-- `native::change::cell::stands_after` implements `Calculus.Change.standsAfter`
for every outcome slice. -/
theorem change_stands_after_implements (cells : Slice native.change.cell.CellOutcome) :
    native.change.cell.stands_after cells ⦃ r =>
      changeStandsOf r = Calculus.Change.standsAfter (cells.val.map changeCellOutcomeOf) ⦄ := by
  unfold native.change.cell.stands_after Calculus.Change.standsAfter
  step with change_stands_after_loop_spec as ⟨hold, hhold⟩
  simp only [List.length_map]
  split
  · rename_i hz
    have : hold.val = 0 := by simp [hz]
    rw [hhold] at this
    simp [WP.spec_ok, changeStandsOf, this]
  · rename_i hnz
    have hnz' : ((cells.val.map changeCellOutcomeOf).filter Calculus.Change.outcomeHolds).length ≠ 0 := by
      rw [← hhold]; intro h; apply hnz; exact UScalar.eq_of_val_eq h
    simp only [hnz', ↓reduceIte]
    split
    · rename_i hall
      have : hold.val = cells.val.length := by simpa [Slice.len] using congrArg UScalar.val hall
      rw [hhold] at this
      simp [WP.spec_ok, changeStandsOf, this]
    · rename_i hpart
      have hne : ((cells.val.map changeCellOutcomeOf).filter Calculus.Change.outcomeHolds).length ≠
          cells.val.length := by
        rw [← hhold]; intro h; apply hpart; apply UScalar.eq_of_val_eq; simpa [Slice.len] using h
      simp [WP.spec_ok, changeStandsOf, hne, hhold]

end Writfold.Core.Conform
