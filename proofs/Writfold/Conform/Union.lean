import Calculus.Union
import Writfold.Union

/-!
# Causal-head union kernels linked to `Calculus.Union` (#1818)

Links `order.old_saw`, `order.is_head`, `order.heads`, `order.deciding`,
`gate.heads.outcome_rank`, and `gate.heads.state_heads` to
`Calculus.Union.{OldSaw, Head, Withheld, Granted, Out.rank}`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-- Map a `gate.Outcome` to `Calculus.Union.Out`. -/
def unionOutOf : gate.Outcome → Calculus.Union.Out
  | .Pass => .pass
  | .Unknown => .unknown
  | .Fail => .fail

theorem unionOutOf_onto (o : Calculus.Union.Out) : ∃ x, unionOutOf x = o := by
  cases o
  · exact ⟨.Pass, rfl⟩
  · exact ⟨.Unknown, rfl⟩
  · exact ⟨.Fail, rfl⟩

/-- `gate.heads.outcome_rank` implements `Calculus.Union.Out.rank`. -/
theorem outcome_rank_implements (o : gate.Outcome) :
    gate.heads.outcome_rank o ⦃ r => r.val = Calculus.Union.Out.rank (unionOutOf o) ⦄ := by
  apply WP.spec_mono (Core.Union.outcome_rank_spec o)
  intro r hr; rw [hr]
  cases o <;> rfl

/-- `order.old_saw` implements `Calculus.Union.OldSaw` on the whole readable
series when no receipt file failed to read (#1818). -/
theorem old_saw_implements (seqs : Slice U64) (all : List Calculus.Union.Old)
    (r q : Usize) (hr : r.val < all.length) (hq : q.val < all.length)
    (hseq : seqs.val.map (fun x => x.val) = all.map (·.seq))
    (hid : ∀ i (hi : i < all.length), all[i].id = i) :
    order.old_saw seqs false r q ⦃ b =>
      b = true ↔ all[q.val].seq > 0 ∧ Calculus.Union.OldSaw all all[r.val] all[q.val] ⦄ := by
  have hlen : seqs.val.length = all.length := by
    have := congrArg List.length hseq; simpa using this
  have hget : ∀ i (hi : i < all.length), (seqs.val[i]'(by omega)).val = all[i].seq := by
    intro i hi
    have := congrArg (fun l => l[i]?) hseq
    simp [List.getElem?_eq_getElem hi, List.getElem?_eq_getElem (by omega : i < seqs.val.length)] at this
    exact this
  apply WP.spec_mono (Core.Union.old_saw_spec seqs false r q)
  intro b hb
  rw [hb]
  unfold Core.Union.OldSawSpec Calculus.Union.OldSaw Calculus.Union.Alone
  constructor
  · rintro ⟨_, _, _, hpos, hsucc, hall⟩
    refine ⟨by rw [← hget q.val hq]; exact hpos,
      by rw [← hget q.val hq, ← hget r.val hr]; exact hsucc, ?_⟩
    intro p hp hpseq
    obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem hp
    have hpeq : seqs.val[i]'(by omega) = seqs.val[q.val]'(by omega) := by
      apply UScalar.eq_of_val_eq
      rw [hget i hi, hget q.val hq]; exact hpseq
    have := hall i (by omega) hpeq
    rw [hid i hi, hid q.val hq, this]
  · rintro ⟨hpos, hsucc, hall⟩
    refine ⟨rfl, by omega, by omega,
      by rw [hget q.val hq]; exact hpos,
      by rw [hget q.val hq, hget r.val hr]; exact hsucc, ?_⟩
    intro p hp hpeq
    have hp' : p < all.length := by omega
    have hseqEq : all[p].seq = all[q.val].seq := by
      rw [← hget p hp', ← hget q.val hq, hpeq]
    have hidEq := hall all[p] (List.getElem_mem hp') hseqEq
    rw [hid p hp', hid q.val hq] at hidEq
    exact hidEq

/-- The `Calculus.Union.Rec` corresponding to index `i` of a series. -/
def seriesRec (seqs : List U64) (has_saw : List Bool) (edges : List order.Seen)
    (any_unread : Bool) (ranks : List U8) (i : Nat) : Calculus.Union.Rec :=
  { id := i
    saw := fun j => Core.Union.SeenRel seqs has_saw edges any_unread i j
    rank := (ranks.getD i 0#u8).val }

/-- Membership predicate of all records in the series. -/
def inSeries (seqs : List U64) (has_saw : List Bool) (edges : List order.Seen)
    (any_unread : Bool) (ranks : List U8) (x : Calculus.Union.Rec) : Prop :=
  ∃ i, i < seqs.length ∧ x = seriesRec seqs has_saw edges any_unread ranks i

/-- `order.is_head` implements `Calculus.Union.Head` (#1818). -/
theorem is_head_implements (seqs : Slice U64) (has_saw : Slice Bool) (edges : Slice order.Seen)
    (any_unread : Bool) (ranks : List U8) (q : Usize) :
    order.is_head seqs has_saw edges any_unread q ⦃ b =>
      b = true ↔ Calculus.Union.Head (inSeries seqs.val has_saw.val edges.val any_unread ranks)
        (seriesRec seqs.val has_saw.val edges.val any_unread ranks q.val) ⦄ := by
  apply WP.spec_mono (Core.Union.is_head_spec seqs has_saw edges any_unread q)
  intro b hb
  rw [hb]
  unfold Calculus.Union.Head inSeries seriesRec
  constructor
  · rintro ⟨hq, hnone⟩
    refine ⟨⟨q.val, hq, rfl⟩, ?_⟩
    rintro _ ⟨r, hr, rfl⟩ hseen
    exact hnone r hr hseen
  · rintro ⟨⟨r, hr, hreq⟩, hnone⟩
    have hid : q.val = r := by
      have := congrArg Calculus.Union.Rec.id hreq
      exact this
    subst hid
    refine ⟨hr, ?_⟩
    intro i hi hseen
    exact hnone _ ⟨i, hi, rfl⟩ hseen

/-- `order.heads` computes `Calculus.Union.Head` for every index in the series (#1818). -/
theorem heads_implements (seqs : Slice U64) (has_saw : Slice Bool) (edges : Slice order.Seen)
    (any_unread : Bool) (ranks : List U8) :
    order.heads seqs has_saw edges any_unread ⦃ v =>
      v.val.length = seqs.val.length ∧
      ∀ j (hj : j < seqs.val.length), v.val.getD j false = true ↔
        Calculus.Union.Head (inSeries seqs.val has_saw.val edges.val any_unread ranks)
          (seriesRec seqs.val has_saw.val edges.val any_unread ranks j) ⦄ := by
  apply WP.spec_mono (Core.Union.heads_spec seqs has_saw edges any_unread)
  intro v ⟨hlen, hall⟩
  refine ⟨hlen, fun j hj => ?_⟩
  rw [hall j hj]
  unfold Calculus.Union.Head inSeries seriesRec
  constructor
  · intro hnone
    refine ⟨⟨j, hj, rfl⟩, ?_⟩
    rintro _ ⟨r, hr, rfl⟩ hseen
    exact hnone r hr hseen
  · rintro ⟨_, hnone⟩ r hr hseen
    exact hnone _ ⟨r, hr, rfl⟩ hseen

/-- Membership predicate of standing heads (represented as `Calculus.Union.Rec`
with empty `saw`, since heads are already filtered). -/
def headRec (ranks : List U8) (i : Nat) : Calculus.Union.Rec :=
  { id := i, saw := fun _ => False, rank := Core.Union.rankNat ranks i }

def standingHeads (heads stands : List Bool) (ranks : List U8) (x : Calculus.Union.Rec) : Prop :=
  ∃ i, i < min heads.length (min stands.length ranks.length) ∧
    heads.getD i false = true ∧ stands.getD i false = true ∧ x = headRec ranks i

/-- `order.deciding` implements `Calculus.Union.Granted` / `Withheld` over
the standing heads (#1818): it returns a rank-0 head iff `Granted`, and
returns a head of rank ≥ n whenever `Withheld n`. -/
theorem deciding_implements (heads stands : Slice Bool) (ranks : Slice U8) :
    order.deciding heads stands ranks ⦃ r =>
      (Calculus.Union.Granted (standingHeads heads.val stands.val ranks.val) ↔
        ∃ b, r = some b ∧ Core.Union.rankNat ranks.val b.val = 0) ∧
      (∀ n, Calculus.Union.Withheld (standingHeads heads.val stands.val ranks.val) n ↔
        ∃ b, r = some b ∧ n ≤ Core.Union.rankNat ranks.val b.val) ⦄ := by
  apply WP.spec_mono (Core.Union.deciding_spec heads stands ranks)
  intro r hr
  have hhead : ∀ x, Calculus.Union.Head (standingHeads heads.val stands.val ranks.val) x ↔
      standingHeads heads.val stands.val ranks.val x := by
    intro x
    constructor
    · exact fun h => h.1
    · intro hx; refine ⟨hx, ?_⟩; rintro _ ⟨_, _, _, _, rfl⟩ h; exact h
  cases r with
  | none =>
    simp only [Core.Union.DecidingSpec] at hr
    constructor
    · simp only [reduceCtorEq, false_and, exists_false, iff_false]
      rintro ⟨⟨x, hx⟩, _⟩
      obtain ⟨i, hi, hh, hs, _⟩ := (hhead x).mp hx
      have := hr i hi hh; rw [this] at hs; cases hs
    · intro n
      simp only [reduceCtorEq, false_and, exists_false, iff_false]
      rintro ⟨x, hx, _⟩
      obtain ⟨i, hi, hh, hs, _⟩ := (hhead x).mp hx
      have := hr i hi hh; rw [this] at hs; cases hs
  | some b =>
    obtain ⟨hb, hhb, hsb, hmax⟩ := hr
    constructor
    · simp only [Option.some.injEq, exists_eq_left']
      constructor
      · intro ⟨_, hall⟩
        exact hall (headRec ranks.val b.val) ((hhead _).mpr ⟨b.val, hb, hhb, hsb, rfl⟩)
      · intro h0
        refine ⟨⟨headRec ranks.val b.val, (hhead _).mpr ⟨b.val, hb, hhb, hsb, rfl⟩⟩, ?_⟩
        intro x hx
        obtain ⟨i, hi, hh, hs, rfl⟩ := (hhead x).mp hx
        have hle := hmax i hi hh hs
        simp [headRec]; omega
    · intro n
      simp only [Option.some.injEq, exists_eq_left']
      constructor
      · rintro ⟨x, hx, hn⟩
        obtain ⟨i, hi, hh, hs, rfl⟩ := (hhead x).mp hx
        have hle := hmax i hi hh hs
        exact Nat.le_trans hn hle
      · intro hn
        exact ⟨headRec ranks.val b.val, (hhead _).mpr ⟨b.val, hb, hhb, hsb, rfl⟩, hn⟩

/-- Membership predicate of current heads of a gate receipt list. -/
def currentHeadRecs (rs : List gate.Evidence) (hs : List Bool) (x : Calculus.Union.Rec) : Prop :=
  ∃ i, ∃ hi : i < min hs.length rs.length, hs.getD i false = true ∧
    Gate.isCurrent (rs[i]'(by omega)) = true ∧
    x = { id := i, saw := fun _ => False,
          rank := Calculus.Union.Out.rank (unionOutOf (rs[i]'(by omega)).outcome) }

/-- `gate.heads.state_heads` implements `Calculus.Union.Granted` / `Withheld`
for receipt outcomes (#1818): a withholding current head (`Withheld 1`) is
never `Satisfied`, and a `Fail` current head (`Withheld 2`) is always `Failed`. -/
theorem state_heads_implements (rs : Slice gate.Evidence) (hs sb : Slice Bool) (any_unread : Bool) :
    gate.heads.state_heads rs hs sb any_unread ⦃ res =>
      (res.1 = .Satisfied → Calculus.Union.Granted (currentHeadRecs rs.val hs.val) ∧ any_unread = false) ∧
      (Calculus.Union.Withheld (currentHeadRecs rs.val hs.val) 1 → res.1 ≠ .Satisfied) ∧
      (Calculus.Union.Withheld (currentHeadRecs rs.val hs.val) 2 → res.1 = .Failed) ⦄ := by
  apply WP.spec_mono (Core.Union.state_heads_spec rs hs sb any_unread)
  intro res ⟨hsat, hfail⟩
  have hhead : ∀ x, Calculus.Union.Head (currentHeadRecs rs.val hs.val) x ↔
      currentHeadRecs rs.val hs.val x := by
    intro x
    constructor
    · exact fun h => h.1
    · intro hx; refine ⟨hx, ?_⟩; rintro _ ⟨_, _, _, _, rfl⟩ h; exact h
  refine ⟨?_, ?_, ?_⟩
  · intro h
    obtain ⟨hun, ⟨i, hi, hhi, hci⟩, hall, _⟩ := hsat h
    refine ⟨⟨⟨_, (hhead _).mpr ⟨i, hi, hhi, hci, rfl⟩⟩, ?_⟩, hun⟩
    intro x hx
    obtain ⟨j, hj, hhj, hcj, rfl⟩ := (hhead x).mp hx
    have hp := hall j hj hhj hcj
    simp [hp, unionOutOf, Calculus.Union.Out.rank]
  · intro hw h
    obtain ⟨_, _, hall, _⟩ := hsat h
    obtain ⟨x, hx, hn⟩ := hw
    obtain ⟨j, hj, hhj, hcj, rfl⟩ := (hhead x).mp hx
    have hp := hall j hj hhj hcj
    simp [hp, unionOutOf, Calculus.Union.Out.rank] at hn
  · intro hw
    obtain ⟨x, hx, hn⟩ := hw
    obtain ⟨j, hj, hhj, hcj, rfl⟩ := (hhead x).mp hx
    have hfo : (rs.val[j]'(by omega)).outcome = .Fail := by
      cases ho : (rs.val[j]'(by omega)).outcome <;>
        simp [ho, unionOutOf, Calculus.Union.Out.rank] at hn ⊢
    exact hfail ⟨j, hj, hhj, hcj, hfo⟩

end Writfold.Core.Conform
