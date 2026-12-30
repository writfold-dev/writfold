import Calculus.Mail
import Extracted.WritfoldCore.Native.Mail

/-!
# Where mail goes and the two-step mail queue (#528, #1844)

`native::mail::{route, accept_send, can_take, partition_held, close_box}`
implement `Calculus.Mail` for every input.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def mailRoute : native.mail.Route → Calculus.Mail.Route
  | .Queue => .queue
  | .Unknown => .unknown
  | .Ambiguous => .ambiguous
  | .Ended => .ended

theorem mailRoute_onto (r : Calculus.Mail.Route) : ∃ x, mailRoute x = r := by
  cases r
  exacts [⟨.Queue, rfl⟩, ⟨.Unknown, rfl⟩, ⟨.Ambiguous, rfl⟩, ⟨.Ended, rfl⟩]

theorem route_implements (live ended : U32) :
    native.mail.route live ended ⦃ r =>
      mailRoute r = Calculus.Mail.route live.val ended.val ⦄ := by
  unfold native.mail.route Calculus.Mail.route
  split <;> rename_i h1
  · have : live.val = 1 := by simp [h1]
    simp [WP.spec_ok, mailRoute, this]
  · have h1' : live.val ≠ 1 := fun h => h1 (UScalar.eq_of_val_eq (by simpa using h))
    split <;> rename_i h2
    · have : 1 < live.val := by simpa using h2
      simp [WP.spec_ok, mailRoute, this]
    · have h2' : ¬ 1 < live.val := by simpa using h2
      split <;> rename_i h3
      · have : 0 < ended.val := by simpa using h3
        simp [WP.spec_ok, mailRoute, h1', h2', this]
      · have h3' : ¬ 0 < ended.val := by simpa using h3
        simp [WP.spec_ok, mailRoute, h1', h2', h3']

theorem accept_send_implements (isOpen : Bool) (waitingLen bound : Usize) :
    native.mail.accept_send isOpen waitingLen bound ⦃ b =>
      b = Calculus.Mail.acceptSend isOpen waitingLen.val bound.val ⦄ := by
  unfold native.mail.accept_send Calculus.Mail.acceptSend
  cases isOpen with
  | false => simp [WP.spec_ok]
  | true =>
    simp only [ite_true, WP.spec_ok, Bool.true_and]
    by_cases h : waitingLen.val < bound.val
    · have h' : waitingLen < bound := by scalar_tac
      simp [h, h']
    · have h' : ¬ waitingLen < bound := by scalar_tac
      simp [h, h']

theorem accept_quota_implements (isOpen privileged : Bool)
    (waitingLen otherLen senderLen bound reserve perSender : Usize) :
    native.mail.accept_quota isOpen privileged waitingLen otherLen senderLen
      bound reserve perSender ⦃ b =>
        b = Calculus.Mail.acceptQuota isOpen privileged waitingLen.val otherLen.val
          senderLen.val bound.val reserve.val perSender.val ⦄ := by
  unfold native.mail.accept_quota Calculus.Mail.acceptQuota
  step with accept_send_implements isOpen waitingLen bound as ⟨ok0, hok0⟩
  cases ok0 with
  | false =>
    simp [WP.spec_ok, ← hok0]
  | true =>
    simp only [← hok0, Bool.true_eq_false, ite_false, ite_true]
    cases privileged with
    | true => simp [WP.spec_ok]
    | false =>
      simp only [Bool.false_eq_true, ite_false]
      apply WP.spec_bind (Pₘ := fun cap : Usize => cap.val = bound.val - reserve.val)
      · split
        · rename_i hge
          have hge' : reserve.val ≤ bound.val := by scalar_tac
          step as ⟨d, hd⟩
          scalar_tac
        · rename_i hlt
          have hlt' : bound.val < reserve.val := by scalar_tac
          simp only [WP.spec_ok]
          scalar_tac
      intro otherCap hcap
      by_cases ho : otherLen < otherCap
      · have ho' : otherLen.val < bound.val - reserve.val := by rw [← hcap]; scalar_tac
        simp only [ho, ho', ite_true, decide_true, Bool.true_and, WP.spec_ok]
        by_cases hs : senderLen < perSender
        · have hs' : senderLen.val < perSender.val := by scalar_tac
          simp [hs, hs']
        · have hs' : ¬ senderLen.val < perSender.val := by scalar_tac
          simp [hs, hs']
      · have ho' : ¬ otherLen.val < bound.val - reserve.val := by rw [← hcap]; scalar_tac
        simp [ho, ho', WP.spec_ok]

theorem can_take_implements (heldLen : Usize) :
    native.mail.can_take heldLen ⦃ b =>
      b = Calculus.Mail.canTake heldLen.val ⦄ := by
  unfold native.mail.can_take Calculus.Mail.canTake
  simp only [WP.spec_ok]
  by_cases h : heldLen.val = 0
  · have h' : heldLen = 0#usize := UScalar.eq_of_val_eq (by simpa using h)
    simp [h, h']
  · have h' : heldLen ≠ 0#usize := fun e => h (by simp [e])
    simp [h', h]

private theorem list_drop_eq_cons {α : Type} {l : List α} {k : Nat} (hk : k < l.length) :
    l.drop k = l[k] :: l.drop (k + 1) := by
  rw [List.drop_eq_getElem_cons hk]

theorem partition_held_implements (held : Slice U32) (pass : Slice Bool) :
    native.mail.partition_held held pass ⦃ res =>
      (res.1.val.map (·.val), res.2.val.map (·.val)) =
      Calculus.Mail.partitionHeld (held.val.map (·.val)) pass.val ⦄ := by
  unfold native.mail.partition_held native.mail.partition_held_loop
  apply loop.spec_decr_nat
    (fun q : alloc.vec.Vec U32 × alloc.vec.Vec U32 × Usize => held.val.length - q.2.2.val)
    (fun q : alloc.vec.Vec U32 × alloc.vec.Vec U32 × Usize =>
      q.2.2.val ≤ held.val.length ∧
      q.1.val.length + q.2.1.val.length = q.2.2.val ∧
      let rem := Calculus.Mail.partitionHeld ((held.val.drop q.2.2.val).map (·.val)) (pass.val.drop q.2.2.val)
      (q.1.val.map (·.val) ++ rem.1, q.2.1.val.map (·.val) ++ rem.2) =
      Calculus.Mail.partitionHeld (held.val.map (·.val)) pass.val)
  · rintro ⟨del, ret, i⟩ ⟨hi, hlen, hinv⟩
    dsimp only at hi hlen hinv
    unfold native.mail.partition_held_loop.body
    dsimp only
    split
    · rename_i hlt
      have hilt : i.val < held.val.length := by scalar_tac
      have hdrop_h : held.val.drop i.val = held.val[i.val] :: held.val.drop (i.val + 1) :=
        list_drop_eq_cons hilt
      have hdel_lt : del.val.length < Usize.max := by scalar_tac
      have hret_lt : ret.val.length < Usize.max := by scalar_tac
      by_cases hp : i < Slice.len pass
      · have hplt : i.val < pass.val.length := by scalar_tac
        have hdrop_p : pass.val.drop i.val = pass.val[i.val] :: pass.val.drop (i.val + 1) :=
          list_drop_eq_cons hplt
        simp only [hp, ite_true]
        step as ⟨ok1, hok1⟩
        cases ok1 with
        | true =>
          simp only [ite_true]
          step as ⟨m, hm⟩
          step with alloc.vec.Vec.push_spec as ⟨del', hdel'⟩
          step as ⟨i', hi'⟩
          have hiv : i'.val = i.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, ?_, by omega⟩
          · simp [hdel', hiv]; omega
          · rw [hdrop_h, hdrop_p, List.map_cons] at hinv
            simp only [Calculus.Mail.partitionHeld, hok1.symm, ite_true] at hinv
            simpa [hdel', hiv, hm, List.map_append, List.append_assoc] using hinv
        | false =>
          simp only [Bool.false_eq_true, ite_false]
          step as ⟨m, hm⟩
          step with alloc.vec.Vec.push_spec as ⟨ret', hret'⟩
          step as ⟨i', hi'⟩
          have hiv : i'.val = i.val + 1 := by scalar_tac
          refine ⟨by omega, ?_, ?_, by omega⟩
          · simp [hret', hiv]; omega
          · rw [hdrop_h, hdrop_p, List.map_cons] at hinv
            simp only [Calculus.Mail.partitionHeld, hok1.symm, Bool.false_eq_true, ite_false] at hinv
            simpa [hret', hiv, hm, List.map_append, List.append_assoc] using hinv
      · have hpge : pass.val.length ≤ i.val := by scalar_tac
        have hdrop_p : pass.val.drop i.val = [] := List.drop_eq_nil_of_le hpge
        have hdrop_p1 : pass.val.drop (i.val + 1) = [] := List.drop_eq_nil_of_le (by omega)
        simp only [hp, ite_false, bind_ok, Bool.false_eq_true]
        step as ⟨m, hm⟩
        step with alloc.vec.Vec.push_spec as ⟨ret', hret'⟩
        step as ⟨i', hi'⟩
        have hiv : i'.val = i.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, ?_, by omega⟩
        · simp [hret', hiv]; omega
        · rw [hdrop_h, hdrop_p, List.map_cons] at hinv
          simp only [Calculus.Mail.partitionHeld] at hinv
          simpa [hret', hiv, hm, hdrop_p1, List.map_append, List.append_assoc] using hinv
    · rename_i hge
      have hieq : i.val = held.val.length := by scalar_tac
      simp only [WP.spec_ok]
      have hdrop_h : held.val.drop i.val = [] := List.drop_eq_nil_of_le (by omega)
      rw [hdrop_h] at hinv
      simpa [Calculus.Mail.partitionHeld] using hinv
  · refine ⟨Nat.zero_le _, by simp, ?_⟩
    simp [alloc.vec.Vec.new]

theorem close_box_implements (held waiting : Slice U32)
    (hbound : held.val.length + waiting.val.length ≤ Usize.max) :
    native.mail.close_box held waiting ⦃ res =>
      res.val.map (·.val) =
      Calculus.Mail.closeBox (held.val.map (·.val)) (waiting.val.map (·.val)) ⦄ := by
  unfold native.mail.close_box
  have hloop0 :
      native.mail.close_box_loop0 held (alloc.vec.Vec.new U32) 0#usize ⦃ ret0 =>
        ret0.val = held.val ⦄ := by
    unfold native.mail.close_box_loop0
    apply loop.spec_decr_nat
      (fun q : alloc.vec.Vec U32 × Usize => held.val.length - q.2.val)
      (fun q : alloc.vec.Vec U32 × Usize =>
        q.2.val ≤ held.val.length ∧ q.1.val = held.val.take q.2.val)
    · rintro ⟨ret, i⟩ ⟨hi, hret⟩
      dsimp only at hi hret
      unfold native.mail.close_box_loop0.body
      dsimp only
      split
      · rename_i hlt
        have hilt : i.val < held.val.length := by scalar_tac
        have hlen : ret.val.length < Usize.max := by
          rw [hret, List.length_take]; omega
        step as ⟨m, hm⟩
        step with alloc.vec.Vec.push_spec as ⟨ret', hret'⟩
        step as ⟨i', hi'⟩
        have hiv : i'.val = i.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, by omega⟩
        rw [hret', hret, hiv, hm, List.take_succ_eq_append_getElem hilt]
      · rename_i hge
        have hieq : i.val = held.val.length := by scalar_tac
        simp only [WP.spec_ok]
        rw [hret, hieq, List.take_length]
    · exact ⟨Nat.zero_le _, by simp [alloc.vec.Vec.new]⟩
  step with hloop0 as ⟨ret0, hret0⟩
  unfold native.mail.close_box_loop1
  apply loop.spec_decr_nat
    (fun q : alloc.vec.Vec U32 × Usize => waiting.val.length - q.2.val)
    (fun q : alloc.vec.Vec U32 × Usize =>
      q.2.val ≤ waiting.val.length ∧ q.1.val = held.val ++ waiting.val.take q.2.val)
  · rintro ⟨ret, j⟩ ⟨hj, hret⟩
    dsimp only at hj hret
    unfold native.mail.close_box_loop1.body
    dsimp only
    split
    · rename_i hlt
      have hjlt : j.val < waiting.val.length := by scalar_tac
      have hlen : ret.val.length < Usize.max := by
        rw [hret, List.length_append, List.length_take]; omega
      step as ⟨m, hm⟩
      step with alloc.vec.Vec.push_spec as ⟨ret', hret'⟩
      step as ⟨j', hj'⟩
      have hjv : j'.val = j.val + 1 := by scalar_tac
      refine ⟨by omega, ?_, by omega⟩
      rw [hret', hret, hjv, hm, List.take_succ_eq_append_getElem hjlt, List.append_assoc]
    · rename_i hge
      have hjeq : j.val = waiting.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hret, hjeq, List.take_length, List.map_append]
      rfl
  · exact ⟨Nat.zero_le _, by simp [hret0]⟩

end Writfold.Core.Conform
