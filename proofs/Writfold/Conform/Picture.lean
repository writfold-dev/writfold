import Calculus.Picture
import Extracted.WritfoldCore.Native.Picture

/-!
# Pictures as content (#1576)

`native::picture::{carry, admit, after, again, resumed, shed, size}` implement
`Calculus.Picture` for every request, model row, picture state, limit, fault,
count and list of pictures, and none fails. Reading image headers, file IO and
wire encoding are the host's and are tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def picTakesOf : native.picture.Takes → Calculus.Picture.Takes
  | .Yes => .yes
  | .No => .no
  | .Unstated => .unstated

def picForOf : native.picture.For → Calculus.Picture.For
  | .Turn => .turn
  | .Summary => .summary

def picWhyOf : native.picture.Why → Calculus.Picture.Why
  | .Model => .model
  | .Summary => .summary
  | .Refused => .refused
  | .Failed => .failed
  | .Unknown => .unknown
  | .Room => .room
  | .Missing => .missing

def picStandingOf : native.picture.Standing → Calculus.Picture.Standing
  | .Held => .held
  | .Left w => .left (picWhyOf w)

def picSentOf : native.picture.Sent → Calculus.Picture.Sent
  | .Bytes => .bytes
  | .Words w => .words (picWhyOf w)

def picKindOf : native.picture.Kind → Calculus.Picture.Kind
  | .Png => .png
  | .Other => .other

def picLimitsOf (l : native.picture.Limits) : Calculus.Picture.Limits :=
  ⟨l.bytes.val, l.side.val, l.pixels.val, l.store.val, l.fresh.val, l.bar.val⟩

def picRefusedOf : native.picture.Refused → Calculus.Picture.Refused
  | .Barred => .barred
  | .Large => .large
  | .Unread => .unread
  | .Wide => .wide
  | .Crowded => .crowded
  | .Full => .full

def picAdmitOf : native.picture.Admit → Calculus.Picture.Admit
  | .Store => .store
  | .PathOnly => .pathOnly
  | .Refuse r => .refuse (picRefusedOf r)

def picFaultOf : native.picture.Fault → Calculus.Picture.Fault
  | .Unsent => .unsent
  | .Unjudged => .unjudged
  | .Stopped => .stopped
  | .Refused => .refused
  | .Other => .other

def picNextOf : native.picture.Next → Calculus.Picture.Next
  | .Stay => .stay
  | .Leave => .leave

def picOf (p : native.picture.Pic) : Calculus.Picture.Pic :=
  ⟨p.tokens.val, p.held⟩

def picDimsOf : Option (U64 × U64) → Option (Nat × Nat)
  | none => none
  | some (w, h) => some (w.val, h.val)

theorem picture_carry_implements (f : native.picture.For) (t : native.picture.Takes)
    (s : native.picture.Standing) :
    native.picture.carry f t s ⦃ r =>
      picSentOf r = Calculus.Picture.carry (picForOf f) (picTakesOf t) (picStandingOf s) ⦄ := by
  unfold native.picture.carry
  cases f <;> cases t <;> cases s <;>
    simp [WP.spec_ok, picSentOf, picForOf, picTakesOf, picStandingOf, picWhyOf,
      Calculus.Picture.carry]

private theorem div_lt_iff_mul_gt (p w h : Nat) (hh : 0 < h) :
    p / h < w ↔ p < w * h := by
  have hdm : h * (p / h) + p % h = p := Nat.div_add_mod p h
  have hmod : p % h < h := Nat.mod_lt p hh
  constructor
  · intro hlt
    have h1 : (p / h + 1) * h ≤ w * h := Nat.mul_le_mul_right h hlt
    have h2 : (p / h + 1) * h = h * (p / h) + h := by
      rw [Nat.add_mul, Nat.one_mul, Nat.mul_comm]
    omega
  · intro hlt
    by_contra hle
    have h1 : w ≤ p / h := Nat.le_of_not_lt hle
    have h2 : w * h ≤ (p / h) * h := Nat.mul_le_mul_right h h1
    have h3 : (p / h) * h = h * (p / h) := Nat.mul_comm _ _
    omega

theorem picture_admit_implements (limits : native.picture.Limits) (takes : native.picture.Takes)
    (kind : native.picture.Kind) (bytes : U64) (dims : Option (U64 × U64))
    (stored : U64) (fresh : Usize) (failures : U32) :
    native.picture.admit limits takes kind bytes dims stored fresh failures ⦃ r =>
      picAdmitOf r = Calculus.Picture.admit (picLimitsOf limits) (picTakesOf takes)
        (picKindOf kind) bytes.val (picDimsOf dims) stored.val fresh.val failures.val ⦄ := by
  rcases limits with ⟨lbytes, lside, lpixels, lstore, lfresh, lbar⟩
  unfold native.picture.admit Calculus.Picture.admit
  cases takes with
  | No => simp [WP.spec_ok, picAdmitOf, picTakesOf]
  | Unstated => simp [WP.spec_ok, picAdmitOf, picTakesOf]
  | Yes =>
    cases kind with
    | Other => simp [WP.spec_ok, picAdmitOf, picTakesOf, picKindOf]
    | Png =>
      simp only [picTakesOf, picKindOf, ne_eq, not_true_eq_false, ↓reduceIte, reduceCtorEq]
      have hL_bar : (picLimitsOf ⟨lbytes, lside, lpixels, lstore, lfresh, lbar⟩).bar = lbar.val := rfl
      have hL_bytes : (picLimitsOf ⟨lbytes, lside, lpixels, lstore, lfresh, lbar⟩).bytes = lbytes.val := rfl
      have hL_side : (picLimitsOf ⟨lbytes, lside, lpixels, lstore, lfresh, lbar⟩).side = lside.val := rfl
      have hL_pixels : (picLimitsOf ⟨lbytes, lside, lpixels, lstore, lfresh, lbar⟩).pixels = lpixels.val := rfl
      have hL_fresh : (picLimitsOf ⟨lbytes, lside, lpixels, lstore, lfresh, lbar⟩).fresh = lfresh.val := rfl
      have hL_store : (picLimitsOf ⟨lbytes, lside, lpixels, lstore, lfresh, lbar⟩).store = lstore.val := rfl
      by_cases hbar : lbar.val ≤ failures.val
      · have hbar' : failures ≥ lbar := by scalar_tac
        simp [WP.spec_ok, picAdmitOf, picRefusedOf, hL_bar, hbar, hbar']
      have hbar' : ¬ failures ≥ lbar := by scalar_tac
      simp only [ge_iff_le, hL_bar, hbar, hbar', ↓reduceIte]
      by_cases hbytes : lbytes.val < bytes.val
      · have hbytes' : bytes > lbytes := by scalar_tac
        simp [WP.spec_ok, picAdmitOf, picRefusedOf, hL_bytes, hbytes, hbytes']
      have hbytes' : ¬ bytes > lbytes := by scalar_tac
      simp only [gt_iff_lt, hL_bytes, hbytes, hbytes', ↓reduceIte]
      cases dims with
      | none => simp [WP.spec_ok, picAdmitOf, picRefusedOf, picDimsOf]
      | some p =>
        rcases p with ⟨w, h⟩
        simp only [picDimsOf]
        change (if w = 0#u64 then ok (native.picture.Admit.Refuse native.picture.Refused.Unread)
          else if h = 0#u64 then ok (native.picture.Admit.Refuse native.picture.Refused.Unread)
          else if lside < w then ok (native.picture.Admit.Refuse native.picture.Refused.Wide)
          else if lside < h then ok (native.picture.Admit.Refuse native.picture.Refused.Wide)
          else do
            let i ← lpixels / h
            if i < w then ok (native.picture.Admit.Refuse native.picture.Refused.Wide)
            else if lfresh ≤ fresh then ok (native.picture.Admit.Refuse native.picture.Refused.Crowded)
            else if lstore < stored then ok (native.picture.Admit.Refuse native.picture.Refused.Full)
            else do
              let i1 ← lstore - stored
              if i1 < bytes then ok (native.picture.Admit.Refuse native.picture.Refused.Full)
              else ok native.picture.Admit.Store) ⦃ _ => _ ⦄
        by_cases hw0' : w = 0#u64
        · simp [WP.spec_ok, picAdmitOf, picRefusedOf, hw0']
        · have hw0 : w.val ≠ 0 := by scalar_tac
          simp only [hw0, hw0', false_or, ↓reduceIte]
          by_cases hh0' : h = 0#u64
          · simp [WP.spec_ok, picAdmitOf, picRefusedOf, hh0']
          · have hh0 : h.val ≠ 0 := by scalar_tac
            simp only [hh0, hh0', ↓reduceIte]
            by_cases hwside' : lside < w
            · have hwside : lside.val < w.val := by scalar_tac
              simp [WP.spec_ok, picAdmitOf, picRefusedOf, hL_side, hwside, hwside']
            · have hwside : ¬ lside.val < w.val := by scalar_tac
              simp only [hL_side, hwside, hwside', false_or, ↓reduceIte]
              by_cases hhside' : lside < h
              · have hhside : lside.val < h.val := by scalar_tac
                simp [WP.spec_ok, picAdmitOf, picRefusedOf, hhside, hhside']
              · have hhside : ¬ lside.val < h.val := by scalar_tac
                simp only [hhside, hhside', false_or, ↓reduceIte]
                have hhpos : 0 < h.val := by omega
                step as ⟨q, hq⟩
                have hqv : q.val = lpixels.val / h.val := by scalar_tac
                have hmul : lpixels.val < w.val * h.val ↔ q.val < w.val := by
                  rw [hqv]
                  exact (div_lt_iff_mul_gt lpixels.val w.val h.val hhpos).symm
                by_cases hpix' : q < w
                · have hpix : lpixels.val < w.val * h.val := hmul.mpr (by scalar_tac)
                  simp [WP.spec_ok, picAdmitOf, picRefusedOf, hL_pixels, hpix, hpix']
                · have hpix : ¬ lpixels.val < w.val * h.val := fun hc =>
                    hpix' (by have := hmul.mp hc; scalar_tac)
                  simp only [hL_pixels, hpix, hpix', ↓reduceIte]
                  by_cases hfresh' : lfresh ≤ fresh
                  · have hfresh : lfresh.val ≤ fresh.val := by scalar_tac
                    simp [WP.spec_ok, picAdmitOf, picRefusedOf, hL_fresh, hfresh, hfresh']
                  · have hfresh : ¬ lfresh.val ≤ fresh.val := by scalar_tac
                    simp only [hL_fresh, hfresh, hfresh', ↓reduceIte]
                    by_cases hst' : lstore < stored
                    · have hsum : lstore.val < stored.val + bytes.val := by scalar_tac
                      simp [WP.spec_ok, picAdmitOf, picRefusedOf, hL_store, hst', hsum]
                    · have hle : stored.val ≤ lstore.val := by scalar_tac
                      simp only [hst', ↓reduceIte]
                      step as ⟨rem, hrem⟩
                      have hremv : rem.val = lstore.val - stored.val := by scalar_tac
                      by_cases hrem_lt : rem < bytes
                      · have hsum : lstore.val < stored.val + bytes.val := by scalar_tac
                        simp [WP.spec_ok, picAdmitOf, picRefusedOf, hL_store, hsum, hrem_lt]
                      · have hsum : ¬ lstore.val < stored.val + bytes.val := by scalar_tac
                        simp [WP.spec_ok, picAdmitOf, hL_store, hsum, hrem_lt]

theorem picture_after_implements (accepted : Bool) (fault : native.picture.Fault) :
    native.picture.after accepted fault ⦃ r =>
      picNextOf r = Calculus.Picture.after accepted (picFaultOf fault) ⦄ := by
  unfold native.picture.after Calculus.Picture.after
  cases accepted <;> cases fault <;> simp [WP.spec_ok, picNextOf, picFaultOf]

theorem picture_again_implements (fault : native.picture.Fault) (left : Usize) :
    native.picture.again fault left ⦃ b =>
      b = Calculus.Picture.again (picFaultOf fault) left.val ⦄ := by
  unfold native.picture.again Calculus.Picture.again
  cases fault with
  | Refused =>
    by_cases h : 0 < left.val
    · have h' : left > 0#usize := by scalar_tac
      simp [WP.spec_ok, picFaultOf, h, h']
    · have h' : ¬ left > 0#usize := by scalar_tac
      simp [WP.spec_ok, picFaultOf, h, h']
  | Unsent | Unjudged | Stopped | Other => simp [WP.spec_ok, picFaultOf]

theorem picture_resumed_implements (accepted sent closed : Bool) :
    native.picture.resumed accepted sent closed ⦃ r =>
      picNextOf r = Calculus.Picture.resumed accepted sent closed ⦄ := by
  unfold native.picture.resumed Calculus.Picture.resumed
  cases accepted <;> cases sent <;> cases closed <;> simp [WP.spec_ok, picNextOf]

theorem picture_shed_implements (most few carried : Usize) :
    native.picture.shed most few carried ⦃ r =>
      r.val = Calculus.Picture.shed most.val few.val carried.val ⦄ := by
  unfold native.picture.shed Calculus.Picture.shed
  by_cases hm : carried.val ≤ most.val
  · have hm' : carried ≤ most := by scalar_tac
    simp [WP.spec_ok, hm, hm']
  have hm' : ¬ carried ≤ most := by scalar_tac
  simp only [hm, hm', ↓reduceIte]
  by_cases hf : few.val < carried.val
  · have hf' : carried > few := by scalar_tac
    simp only [gt_iff_lt, hf', ↓reduceIte]
    step as ⟨d, hd⟩
    scalar_tac
  · have hf' : ¬ carried > few := by scalar_tac
    have hzero : carried.val - few.val = 0 := by omega
    simp [WP.spec_ok, hf', hzero]

private theorem pic_weight_cons (p : Calculus.Picture.Pic) (ps : List Calculus.Picture.Pic) :
    Calculus.Picture.weight (p :: ps) =
      (if p.held then p.tokens else 0) + Calculus.Picture.weight ps := rfl

private theorem u64_max_eq_rMax : U64.max = 18446744073709551615 := by
  simp [U64.max, U64.numBits]

theorem picture_weight_loop_spec (pics : Slice native.picture.Pic) :
    native.picture.weight_loop pics 0#u64 0#usize ⦃ r =>
      r.val = min U64.rMax (Calculus.Picture.weight (pics.val.map picOf)) ⦄ := by
  set l := pics.val.map picOf
  have hmax : core.num.U64.MAX.val = U64.rMax := by simp [core.num.U64.MAX]
  have hmax_num : U64.rMax = 18446744073709551615 := by simp [U64.rMax]
  unfold native.picture.weight_loop
  apply loop.spec_decr_nat
    (fun s : U64 × Usize => pics.val.length - s.2.val)
    (fun s : U64 × Usize =>
      s.2.val ≤ pics.val.length ∧
      min U64.rMax (s.1.val + Calculus.Picture.weight (l.drop s.2.val)) =
        min U64.rMax (Calculus.Picture.weight l))
  · rintro ⟨tot, i⟩ ⟨hi, hinv⟩
    unfold native.picture.weight_loop.body
    dsimp only at hi hinv ⊢
    split
    · have hil : i.val < pics.val.length := by scalar_tac
      step as ⟨p, hp⟩
      have hd : l.drop i.val = picOf p :: l.drop (i.val + 1) := by
        unfold l
        rw [← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil, ← hp, List.map_cons]
      rw [hd, pic_weight_cons] at hinv
      have htot_le : tot.val ≤ core.num.U64.MAX.val := by
        rw [hmax, hmax_num]; scalar_tac
      cases hheld : p.held
      · simp only [hheld, picOf, Bool.false_eq_true, ↓reduceIte, Nat.zero_add, Std.bind_ok] at hinv ⊢
        step as ⟨j, hj⟩
        refine ⟨by omega, ?_, by omega⟩
        rw [hj]; exact hinv
      · simp only [hheld, picOf, ↓reduceIte] at hinv ⊢
        step as ⟨rem, hrem⟩
        have hremv : rem.val = U64.rMax - tot.val := by rw [← hmax]; scalar_tac
        by_cases hov : p.tokens > rem
        · have hovv : U64.rMax < tot.val + p.tokens.val := by scalar_tac
          simp only [hov, ↓reduceIte, Std.bind_ok]
          step as ⟨j, hj⟩
          refine ⟨by omega, ?_, by omega⟩
          rw [hj, hmax]
          omega
        · have hovv : tot.val + p.tokens.val ≤ U64.rMax := by scalar_tac
          have hroom : tot.val + p.tokens.val ≤ U64.max := by rw [u64_max_eq_rMax]; omega
          simp only [hov, ↓reduceIte]
          step as ⟨tot1, htot1⟩
          step as ⟨j, hj⟩
          refine ⟨by omega, ?_, by omega⟩
          rw [hj]
          have htot1v : tot1.val = tot.val + p.tokens.val := by scalar_tac
          rw [htot1v]
          simpa [Nat.add_assoc] using hinv
    · have hieq : i.val = pics.val.length := by scalar_tac
      have hdrop : l.drop i.val = [] := List.drop_of_length_le (by simp [l, hieq])
      rw [hdrop] at hinv
      simp only [Calculus.Picture.weight, Nat.add_zero] at hinv
      have htot_le : tot.val ≤ U64.rMax := by rw [hmax_num]; scalar_tac
      simp only [WP.spec_ok]
      omega
  · simp

@[step]
theorem picture_weight_implements (pics : Slice native.picture.Pic) :
    native.picture.weight pics ⦃ r =>
      r.val = min U64.rMax (Calculus.Picture.weight (pics.val.map picOf)) ⦄ := by
  unfold native.picture.weight
  exact picture_weight_loop_spec pics

theorem picture_size_implements (text : U64) (pics : Slice native.picture.Pic) :
    native.picture.size text pics ⦃ r =>
      r.val = min U64.rMax (Calculus.Picture.size text.val (pics.val.map picOf)) ⦄ := by
  unfold native.picture.size Calculus.Picture.size
  have hmax : core.num.U64.MAX.val = U64.rMax := by simp [core.num.U64.MAX]
  have hmax_num : U64.rMax = 18446744073709551615 := by simp [U64.rMax]
  step with picture_weight_implements as ⟨w, hw⟩
  step as ⟨lim, hlim⟩
  have hlimv : lim.val = U64.rMax / 4 := by rw [← hmax]; scalar_tac
  have htext_le : text.val ≤ core.num.U64.MAX.val := by rw [hmax, hmax_num]; scalar_tac
  have hpc_step :
      (if w > lim then ok core.num.U64.MAX else 4#u64 * w) ⦃ pc =>
        pc.val = min U64.rMax (4 * Calculus.Picture.weight (pics.val.map picOf)) ⦄ := by
    by_cases hov : w > lim
    · have hovv : U64.rMax / 4 < w.val := by scalar_tac
      simp only [hov, ↓reduceIte, WP.spec_ok, hmax]
      omega
    · have hovv : w.val ≤ U64.rMax / 4 := by scalar_tac
      have hmul_le : 4 * w.val ≤ U64.max := by rw [u64_max_eq_rMax]; omega
      simp only [hov, ↓reduceIte]
      step as ⟨pc, hpc⟩
      have hpcv : pc.val = 4 * w.val := by scalar_tac
      omega
  step with hpc_step as ⟨pc, hpc⟩
  step as ⟨rem, hrem⟩
  have hremv : rem.val = U64.rMax - text.val := by rw [← hmax]; scalar_tac
  by_cases hov : pc > rem
  · have hovv : U64.rMax < text.val + pc.val := by scalar_tac
    simp only [hov, ↓reduceIte, WP.spec_ok, hmax]
    omega
  · have hovv : text.val + pc.val ≤ U64.rMax := by scalar_tac
    have hadd_le : text.val + pc.val ≤ U64.max := by rw [u64_max_eq_rMax]; omega
    simp only [hov, ↓reduceIte]
    step as ⟨tot, htot⟩
    have htotv : tot.val = text.val + pc.val := by scalar_tac
    omega

end Writfold.Core.Conform
