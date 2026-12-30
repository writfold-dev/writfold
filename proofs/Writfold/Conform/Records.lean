import Extracted.WritfoldCore.Records
import Calculus.Records

/-!
# Conformance for `writfold_core::records` (#1757)

Links the byte-level path-identity and canonical relationship file-name kernels
in `crates/writfold-core/src/records.rs` to `Calculus.Records`.
-/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std Result writfold_core

/-- Lift a list of `U8` bytes to a list of `Nat` bytes (`< 256`). -/
def bytesOf (s : List U8) : List Nat := s.map (·.val)

/-- Lift a list of byte vectors to a list of `Nat` byte lists. -/
def bytesListOf (xs : List (alloc.vec.Vec U8)) : List (List Nat) :=
  xs.map (fun v => bytesOf v.val)

theorem bytesOf_ok (s : List U8) : Calculus.Records.BytesOk (bytesOf s) := by
  intro b hb
  obtain ⟨x, _, rfl⟩ := List.mem_map.mp hb
  scalar_tac

private theorem bytesOf_eq_iff (a b : List U8) : bytesOf a = bytesOf b ↔ a = b := by
  constructor
  · intro h
    apply List.ext_getElem
    · have := congrArg List.length h; simpa [bytesOf] using this
    · intro i h1 h2
      have := congrArg (fun l => l[i]?) h
      simp only [bytesOf, List.getElem?_map, List.getElem?_eq_getElem h1,
        List.getElem?_eq_getElem h2, Option.map_some, Option.some.injEq] at this
      scalar_tac
  · intro h; rw [h]

theorem records_is_escaped_char_spec (b : U8) :
    records.is_escaped_char b ⦃ r => r = Calculus.Records.isEscapedChar b.val ⦄ := by
  have hof : ∀ (c : U8), b.val = c.val → b = c := by
    intro c hc; cases b; cases c; congr; exact BitVec.eq_of_toNat_eq hc
  unfold records.is_escaped_char Calculus.Records.isEscapedChar
  split
  all_goals try (simp only [WP.spec_ok]; rfl)
  rename_i _ h1 h2 h3 h4 h5 h6 h7 h8 h9 h10
  simp only [WP.spec_ok]
  rw [eq_comm]
  simp only [Bool.or_eq_false_iff, beq_eq_false_iff_ne, ne_eq]
  exact ⟨⟨⟨⟨⟨⟨⟨⟨⟨fun h => h1 (hof 47#u8 h), fun h => h2 (hof 92#u8 h)⟩,
    fun h => h3 (hof 58#u8 h)⟩, fun h => h4 (hof 42#u8 h)⟩,
    fun h => h5 (hof 63#u8 h)⟩, fun h => h6 (hof 34#u8 h)⟩,
    fun h => h7 (hof 60#u8 h)⟩, fun h => h8 (hof 62#u8 h)⟩,
    fun h => h9 (hof 124#u8 h)⟩, fun h => h10 (hof 37#u8 h)⟩

theorem records_needs_escape_spec (raw : Slice U8) (i : Usize) (first_part : Bool)
    (hlen : raw.val.length < Usize.max) :
    records.needs_escape raw i first_part ⦃ r =>
      r = Calculus.Records.needsEscape (bytesOf raw.val) i.val first_part ⦄ := by
  unfold records.needs_escape Calculus.Records.needsEscape
  dsimp only
  split
  · rename_i hge
    have hge' : raw.val.length ≤ i.val := by scalar_tac
    have hnone : (bytesOf raw.val)[i.val]? = none :=
      List.getElem?_eq_none (by simp [bytesOf, hge'])
    simp [WP.spec_ok, hnone]
  · rename_i hlt
    have hil : i.val < raw.val.length := by scalar_tac
    have hget : (bytesOf raw.val)[i.val]? = some raw.val[i.val].val := by
      simp [bytesOf, List.getElem?_eq_getElem hil]
    rw [hget]
    step as ⟨b, hb⟩
    have hbv : b.val = raw.val[i.val].val := by rw [hb]
    split
    · rename_i hlt32
      have : raw.val[i.val].val < 32 := by scalar_tac
      simp [WP.spec_ok, this]
    · rename_i hge32
      have hge32' : ¬ raw.val[i.val].val < 32 := by scalar_tac
      split
      · rename_i hge127
        have : 127 ≤ raw.val[i.val].val := by scalar_tac
        simp [WP.spec_ok, this]
      · rename_i hlt127
        have hlt127' : ¬ 127 ≤ raw.val[i.val].val := by scalar_tac
        step with records_is_escaped_char_spec b as ⟨be, hbe⟩
        split
        · rename_i hesc
          have hesc' : Calculus.Records.isEscapedChar raw.val[i.val].val = true := by
            rw [← hbv, ← hbe]; exact hesc
          simp [WP.spec_ok, hesc']
        · rename_i hnesc
          have hnesc' : Calculus.Records.isEscapedChar raw.val[i.val].val = false := by
            rw [← hbv, ← hbe]; simpa using hnesc
          simp only [hge32', hlt127', hnesc', decide_false, Bool.or_false,
            Bool.false_eq_true, ↓reduceIte]
          split
          · rename_i h95
            have h95' : raw.val[i.val].val = 95 := by rw [← hbv, h95]; rfl
            simp only [h95', beq_self_eq_true, ↓reduceIte, bytesOf, List.length_map]
            split
            · rename_i h0
              have : i.val = 0 := by scalar_tac
              simp [WP.spec_ok, this]
            · rename_i hn0
              have hn0' : i.val ≠ 0 := by intro h; apply hn0; scalar_tac
              have hpos' : 0 < i.val := by omega
              step as ⟨i2, hi2⟩
              have hi2v : i2.val = i.val + 1 := by scalar_tac
              split
              · rename_i hend
                have hend' : i.val + 1 = raw.val.length := by scalar_tac
                simp [WP.spec_ok, hend']
              · rename_i hnend
                have hnend' : i.val + 1 ≠ raw.val.length := by intro hc; apply hnend; scalar_tac
                have hlt2' : i.val + 1 < raw.val.length := by omega
                have hposu : i > 0#usize := by scalar_tac
                simp only [hposu, ↓reduceIte]
                step as ⟨i4, hi4⟩
                have hi4v : i4.val = i.val - 1 := by scalar_tac
                step as ⟨i5, hi5⟩
                have hgetp : (raw.val.map (·.val))[i.val - 1]? = some i5.val := by
                  rw [List.getElem?_map, List.getElem?_eq_getElem (by omega)]
                  simp [← hi4v, hi5]
                split
                · rename_i hp95
                  have hp95' : i5.val = 95 := by rw [hp95]; rfl
                  simp [WP.spec_ok, hpos', hgetp, hp95']
                · rename_i hnp95
                  have hnp95' : i5.val ≠ 95 := by intro hc; apply hnp95; scalar_tac
                  have hlt2u : i2 < Slice.len raw := by scalar_tac
                  simp only [hlt2u, ↓reduceIte]
                  step as ⟨i7, hi7⟩
                  have hgetn : (raw.val.map (·.val))[i.val + 1]? = some i7.val := by
                    rw [List.getElem?_map, List.getElem?_eq_getElem hlt2']
                    simp [← hi2v, hi7]
                  simp only [WP.spec_ok, hn0', hnend', hpos', hgetp, hnp95', hgetn,
                    decide_false, decide_true, Bool.false_or, Bool.true_and, beq_iff_eq,
                    Option.some.injEq]
                  by_cases h7 : i7.val = 95
                  · have h7' : i7 = 95#u8 := by scalar_tac
                    simp [h7, h7']
                  · have h7' : i7 ≠ 95#u8 := by intro hc; apply h7; scalar_tac
                    simp [h7, h7', hnp95']
          · rename_i hn95
            have hn95' : raw.val[i.val].val ≠ 95 := by intro h; apply hn95; scalar_tac
            simp only [hn95', beq_iff_eq, ↓reduceIte]
            split
            · rename_i h46
              have h46' : raw.val[i.val].val = 46 := by rw [← hbv, h46]; rfl
              cases first_part with
              | false => simp [WP.spec_ok, h46']
              | true =>
                simp only [↓reduceIte, WP.spec_ok, h46', beq_self_eq_true, Bool.true_and]
                by_cases h0 : i.val = 0
                · have : i = 0#usize := by scalar_tac
                  simp [h0, this]
                · have : i ≠ 0#usize := by intro hc; apply h0; scalar_tac
                  simp [h0, this]
            · rename_i hn46
              have hn46' : raw.val[i.val].val ≠ 46 := by intro h; apply hn46; scalar_tac
              simp [WP.spec_ok, hn46']

theorem records_hex_upper_spec (nibble : U8) (h : nibble.val < 16) :
    records.hex_upper nibble ⦃ r => r.val = Calculus.Records.hexUpper nibble.val ⦄ := by
  unfold records.hex_upper Calculus.Records.hexUpper
  split
  · rename_i h10
    have h10' : nibble.val < 10 := by scalar_tac
    step as ⟨r, hr⟩
    simp [WP.spec_ok, h10']; scalar_tac
  · rename_i hge10
    have hge10' : ¬ nibble.val < 10 := by scalar_tac
    step as ⟨d, hd⟩
    step as ⟨r, hr⟩
    simp [WP.spec_ok, hge10']; scalar_tac

theorem records_hex_val_spec (b : U8) :
    records.hex_val b ⦃ r => r.map (·.val) = Calculus.Records.hexVal b.val ⦄ := by
  unfold records.hex_val Calculus.Records.hexVal
  by_cases h1 : 48 ≤ b.val ∧ b.val ≤ 57
  · have ha : b ≥ 48#u8 := by scalar_tac
    have hb : b ≤ 57#u8 := by scalar_tac
    simp only [ha, hb, ↓reduceIte, h1.1, h1.2, decide_true, Bool.and_self]
    step as ⟨r, hr⟩
    simp [WP.spec_ok]; scalar_tac
  · by_cases h2 : 65 ≤ b.val ∧ b.val ≤ 70
    · have ha : b ≥ 48#u8 := by scalar_tac
      have hnb : ¬ b ≤ 57#u8 := by scalar_tac
      have hc : b ≥ 65#u8 := by scalar_tac
      have hd : b ≤ 70#u8 := by scalar_tac
      have h1f : (decide (48 ≤ b.val) && decide (b.val ≤ 57)) = false := by
        simp; omega
      simp only [ha, hnb, hc, hd, ↓reduceIte, h1f, Bool.false_eq_true, h2.1, h2.2,
        decide_true, Bool.and_self]
      step as ⟨i, hi⟩
      step as ⟨i1, hi1⟩
      simp [WP.spec_ok]; scalar_tac
    · have h1f : (decide (48 ≤ b.val) && decide (b.val ≤ 57)) = false :=
        Bool.eq_false_iff.mpr (by simpa using h1)
      have h2f : (decide (65 ≤ b.val) && decide (b.val ≤ 70)) = false :=
        Bool.eq_false_iff.mpr (by simpa using h2)
      simp only [h1f, h2f, Bool.false_eq_true, ↓reduceIte]
      split
      · split
        · exfalso; apply h1; exact ⟨by scalar_tac, by scalar_tac⟩
        · split
          · split
            · exfalso; apply h2; exact ⟨by scalar_tac, by scalar_tac⟩
            · simp [WP.spec_ok]
          · simp [WP.spec_ok]
      · split
        · split
          · exfalso; apply h2; exact ⟨by scalar_tac, by scalar_tac⟩
          · simp [WP.spec_ok]
        · simp [WP.spec_ok]

private theorem encodeAt_len_le_3 (raw : List Nat) (f : Bool) (i : Nat) :
    (Calculus.Records.encodeAt raw f i).length ≤ 3 := by
  unfold Calculus.Records.encodeAt
  cases raw[i]? with
  | none => simp
  | some b => dsimp only; split <;> simp

private theorem encodePart_prefix_len (raw : List Nat) (f : Bool) :
    ∀ k, ((List.range k).flatMap (Calculus.Records.encodeAt raw f)).length ≤ 3 * k := by
  intro k
  induction k with
  | zero => simp
  | succ k ih =>
    rw [List.range_succ, List.flatMap_append, List.flatMap_singleton, List.length_append]
    have := encodeAt_len_le_3 raw f k
    omega

theorem records_encode_part_loop_spec (raw : Slice U8) (first_part : Bool)
    (out : alloc.vec.Vec U8) (i : Usize)
    (hi : i.val ≤ raw.val.length)
    (hroom : raw.val.length < Usize.max)
    (hcap : out.val.length + 3 * (raw.val.length - i.val) ≤ Usize.max)
    (hpref : bytesOf out.val = (List.range i.val).flatMap
      (Calculus.Records.encodeAt (bytesOf raw.val) first_part)) :
    records.encode_part_loop raw first_part out i ⦃ r =>
      bytesOf r.val = Calculus.Records.encodePart (bytesOf raw.val) first_part ⦄ := by
  unfold records.encode_part_loop
  apply loop.spec_decr_nat
    (fun x : alloc.vec.Vec U8 × Usize => raw.val.length - x.2.val)
    (fun x : alloc.vec.Vec U8 × Usize => x.2.val ≤ raw.val.length ∧
      x.1.val.length + 3 * (raw.val.length - x.2.val) ≤ Usize.max ∧
      bytesOf x.1.val = (List.range x.2.val).flatMap
        (Calculus.Records.encodeAt (bytesOf raw.val) first_part))
  · rintro ⟨acc, k⟩ ⟨hk, hkc, hkp⟩
    dsimp only at hk hkc hkp
    unfold records.encode_part_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < raw.val.length := by scalar_tac
      step as ⟨b, hb⟩
      step with records_needs_escape_spec raw k first_part hroom as ⟨esc, hesc⟩
      have hencAt : Calculus.Records.encodeAt (bytesOf raw.val) first_part k.val =
          if esc then [37, Calculus.Records.hexUpper (b.val / 16),
            Calculus.Records.hexUpper (b.val % 16)] else [b.val] := by
        unfold Calculus.Records.encodeAt
        rw [← hesc]
        simp only [bytesOf, List.getElem?_map, List.getElem?_eq_getElem hkl, Option.map_some, ← hb]
      have hpush :
          (if esc = true then do
             let out2 ← alloc.vec.Vec.push acc 37#u8
             let i2 ← b / 16#u8
             let i3 ← records.hex_upper i2
             let out3 ← alloc.vec.Vec.push out2 i3
             let i4 ← b % 16#u8
             let i5 ← records.hex_upper i4
             alloc.vec.Vec.push out3 i5
           else alloc.vec.Vec.push acc b) ⦃ acc' =>
            acc'.val.length ≤ acc.val.length + 3 ∧
            bytesOf acc'.val = bytesOf acc.val ++
              Calculus.Records.encodeAt (bytesOf raw.val) first_part k.val ⦄ := by
        cases esc with
        | true =>
          simp only [↓reduceIte, hencAt]
          have h1 : acc.val.length < Usize.max := by omega
          step as ⟨o2, ho2⟩
          step as ⟨q, hq⟩
          have hqv : q.val = b.val / 16 := by scalar_tac
          have hq16 : q.val < 16 := by scalar_tac
          step with records_hex_upper_spec q hq16 as ⟨hqh, hqhe⟩
          have h2 : o2.val.length < Usize.max := by rw [ho2]; simp; omega
          step as ⟨o3, ho3⟩
          step as ⟨rm, hrm⟩
          have hrmv : rm.val = b.val % 16 := by scalar_tac
          have hrm16 : rm.val < 16 := by scalar_tac
          step with records_hex_upper_spec rm hrm16 as ⟨hrmh, hrmhe⟩
          have h3 : o3.val.length < Usize.max := by rw [ho3, ho2]; simp; omega
          step as ⟨o4, ho4⟩
          simp only [ho4, ho3, ho2, bytesOf, List.map_append, List.map_cons,
            List.map_nil, List.length_append, List.length_singleton, List.append_assoc,
            hqhe, hrmhe, hqv, hrmv]
          exact ⟨by omega, by simp [List.cons_append]⟩
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, hencAt]
          have h1 : acc.val.length < Usize.max := by omega
          step as ⟨o2, ho2⟩
          simp only [ho2, bytesOf, List.map_append, List.map_cons, List.map_nil,
            List.length_append, List.length_singleton]
          exact ⟨by omega, trivial⟩
      step with hpush as ⟨acc', hlen', hbytes'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
      · have : k'.val = k.val + 1 := by scalar_tac
        omega
      · have hk1 : k'.val = k.val + 1 := by scalar_tac
        rw [hk1, List.range_succ, List.flatMap_append, List.flatMap_singleton, hbytes', hkp]
    · rename_i hge
      have hlen : k.val = raw.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hkp, hlen, Calculus.Records.encodePart]
      simp [bytesOf]
  · exact ⟨hi, hcap, hpref⟩

theorem records_encode_part_implements (raw : Slice U8) (first_part : Bool)
    (hcap : 3 * raw.val.length + 1 ≤ Usize.max) :
    records.encode_part raw first_part ⦃ r =>
      bytesOf r.val = Calculus.Records.encodePart (bytesOf raw.val) first_part ⦄ :=
  records_encode_part_loop_spec raw first_part (alloc.vec.Vec.new U8) 0#usize
    (by simp) (by omega) (by simp; omega) (by simp [bytesOf])

theorem records_decode_part_loop_spec (enc : Slice U8) (out : alloc.vec.Vec U8) (i : Usize)
    (hi : i.val ≤ enc.val.length)
    (hcap : out.val.length + (enc.val.length - i.val) ≤ Usize.max)
    (hroom : enc.val.length + 3 ≤ Usize.max) :
    records.decode_part_loop enc out i ⦃ r =>
      r.map (fun v => bytesOf v.val) =
        match Calculus.Records.decodePart ((bytesOf enc.val).drop i.val) with
        | some dt => some (bytesOf out.val ++ dt)
        | none => none ⦄ := by
  unfold records.decode_part_loop
  apply loop.spec_decr_nat
    (fun x : alloc.vec.Vec U8 × Usize => enc.val.length - x.2.val)
    (fun x : alloc.vec.Vec U8 × Usize => x.2.val ≤ enc.val.length ∧
      x.1.val.length + (enc.val.length - x.2.val) ≤ Usize.max ∧
      (match Calculus.Records.decodePart ((bytesOf enc.val).drop x.2.val) with
       | some dt => some (bytesOf x.1.val ++ dt)
       | none => none) =
      (match Calculus.Records.decodePart ((bytesOf enc.val).drop i.val) with
       | some dt => some (bytesOf out.val ++ dt)
       | none => none))
  · rintro ⟨acc, k⟩ ⟨hk, hkc, hinv⟩
    dsimp only at hk hkc hinv
    unfold records.decode_part_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < enc.val.length := by scalar_tac
      have hklm : k.val < (bytesOf enc.val).length := by simp [bytesOf, hkl]
      step as ⟨b, hb⟩
      have hdrop1 : (bytesOf enc.val).drop k.val = b.val :: (bytesOf enc.val).drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hklm]; simp [bytesOf, ← hb]
      split
      · rename_i h25
        have h25v : b.val = 37 := by rw [h25]; rfl
        step as ⟨i2, hi2⟩
        have hi2v : i2.val = k.val + 2 := by scalar_tac
        split
        · rename_i htrunc
          have hge : enc.val.length ≤ k.val + 2 := by scalar_tac
          have hrest : ∀ h l t, (bytesOf enc.val).drop (k.val + 1) ≠ h :: l :: t := by
            intro h l t heq
            have hlen := congrArg List.length heq
            simp only [List.length_drop, bytesOf, List.length_map, List.length_cons] at hlen
            omega
          have hnone : Calculus.Records.decodePart ((bytesOf enc.val).drop k.val) = none := by
            rw [hdrop1]
            cases hr : (bytesOf enc.val).drop (k.val + 1) with
            | nil => simp [Calculus.Records.decodePart, h25v]
            | cons h rest =>
              cases rest with
              | nil => simp [Calculus.Records.decodePart, h25v]
              | cons l t => exact absurd hr (hrest h l t)
          rw [hnone] at hinv
          simp [WP.spec_ok, ← hinv]
        · rename_i hfit
          have hfit' : k.val + 2 < enc.val.length := by scalar_tac
          step as ⟨i4, hi4⟩
          have hi4v : i4.val = k.val + 1 := by scalar_tac
          step as ⟨bh, hbh⟩
          step with records_hex_val_spec bh as ⟨oh, hoh⟩
          have hdrop2 : (bytesOf enc.val).drop (k.val + 1) =
              bh.val :: enc.val[k.val + 2].val :: (bytesOf enc.val).drop (k.val + 3) := by
            rw [List.drop_eq_getElem_cons (by simp [bytesOf]; omega),
                List.drop_eq_getElem_cons (by simp [bytesOf]; omega)]
            simp only [bytesOf, List.getElem_map, List.cons.injEq, true_and, and_true]
            rw [hbh]; simp [hi4v]
          have hdec : Calculus.Records.decodePart ((bytesOf enc.val).drop k.val) =
              match Calculus.Records.hexVal bh.val, Calculus.Records.hexVal enc.val[k.val + 2].val,
                Calculus.Records.decodePart ((bytesOf enc.val).drop (k.val + 3)) with
              | some hv, some lv, some dt => some ((hv * 16 + lv) :: dt)
              | _, _, _ => none := by
            rw [hdrop1, hdrop2, h25v]
            rfl
          cases oh with
          | none =>
            have hhv : Calculus.Records.hexVal bh.val = none := by simpa using hoh.symm
            rw [hhv] at hdec; dsimp only at hdec
            rw [hdec] at hinv
            simp [WP.spec_ok, ← hinv]
          | some hv =>
            have hhv : Calculus.Records.hexVal bh.val = some hv.val := by simpa using hoh.symm
            have hhv16 : hv.val < 16 := by
              unfold Calculus.Records.hexVal at hhv
              split at hhv
              · injection hhv with eq; rename_i hc; simp at hc; omega
              · split at hhv
                · injection hhv with eq; rename_i _ hc; simp at hc; omega
                · cases hhv
            step as ⟨bl, hbl⟩
            have hblv : bl.val = enc.val[k.val + 2].val := by
              rw [hbl]; simp [hi2v]
            step with records_hex_val_spec bl as ⟨ol, hol⟩
            cases ol with
            | none =>
              have hlv : Calculus.Records.hexVal enc.val[k.val + 2].val = none := by
                rw [← hblv]; simpa using hol.symm
              rw [hhv, hlv] at hdec; dsimp only at hdec
              rw [hdec] at hinv
              simp [WP.spec_ok, ← hinv]
            | some lv =>
              have hlv : Calculus.Records.hexVal enc.val[k.val + 2].val = some lv.val := by
                rw [← hblv]; simpa using hol.symm
              have hlv16 : lv.val < 16 := by
                unfold Calculus.Records.hexVal at hlv
                split at hlv
                · injection hlv with eq; rename_i hc; simp at hc; omega
                · split at hlv
                  · injection hlv with eq; rename_i _ hc; simp at hc; omega
                  · cases hlv
              step as ⟨i7, hi7⟩
              step as ⟨i8, hi8⟩
              have hi8v : i8.val = hv.val * 16 + lv.val := by scalar_tac
              have hpush_ok : acc.val.length < Usize.max := by omega
              step as ⟨acc', hacc'⟩
              step as ⟨k', hk'⟩
              have hk'v : k'.val = k.val + 3 := by scalar_tac
              refine ⟨by omega, ?_, ?_, by omega⟩
              · rw [hacc']; simp; omega
              · rw [hhv, hlv] at hdec
                rw [hdec] at hinv
                rw [hk'v, hacc']
                cases hd : Calculus.Records.decodePart ((bytesOf enc.val).drop (k.val + 3)) with
                | none => rw [hd] at hinv; simpa using hinv
                | some dt =>
                  rw [hd] at hinv
                  simpa [bytesOf, List.map_append, hi8v, List.append_assoc] using hinv
      · rename_i hn25
        have hn25v : b.val ≠ 37 := by intro hc; apply hn25; scalar_tac
        have hdec : Calculus.Records.decodePart ((bytesOf enc.val).drop k.val) =
            match Calculus.Records.decodePart ((bytesOf enc.val).drop (k.val + 1)) with
            | some dt => some (b.val :: dt)
            | none => none := by
          rw [hdrop1]
          have hne25b : (b.val == 37) = false := beq_false_of_ne hn25v
          conv => lhs; unfold Calculus.Records.decodePart
          simp only [hne25b, Bool.false_eq_true, ↓reduceIte]
          rfl
        have hpush_ok : acc.val.length < Usize.max := by omega
        step as ⟨acc', hacc'⟩
        step as ⟨k', hk'⟩
        have hk'v : k'.val = k.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, ?_, by omega⟩
        · rw [hacc']; simp; omega
        · rw [hdec] at hinv
          rw [hk'v, hacc']
          cases hd : Calculus.Records.decodePart ((bytesOf enc.val).drop (k.val + 1)) with
          | none => rw [hd] at hinv; simpa using hinv
          | some dt =>
            rw [hd] at hinv
            simpa [bytesOf, List.map_append, List.append_assoc] using hinv
    · rename_i hge
      have hlen : k.val = enc.val.length := by scalar_tac
      have hdrop_nil : (bytesOf enc.val).drop k.val = [] := by
        rw [List.drop_eq_nil_iff]; simp [bytesOf, hlen]
      rw [hdrop_nil, Calculus.Records.decodePart] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hi, hcap, rfl⟩

theorem records_decode_part_implements (enc : Slice U8) (hroom : enc.val.length + 3 ≤ Usize.max) :
    records.decode_part enc ⦃ r =>
      r.map (fun v => bytesOf v.val) = Calculus.Records.decodePart (bytesOf enc.val) ⦄ := by
  step with records_decode_part_loop_spec enc (alloc.vec.Vec.new U8) 0#usize
    (by simp) (by simp) hroom as ⟨r, hr⟩
  rw [hr]
  simp only [List.drop_zero, bytesOf, alloc.vec.Vec.new]
  cases Calculus.Records.decodePart (List.map (fun x => x.val) enc.val) <;> simp

theorem records_push_bytes_loop_spec (out : alloc.vec.Vec U8) (src : Slice U8) (i : Usize)
    (hi : i.val ≤ src.val.length)
    (hcap : out.val.length + (src.val.length - i.val) ≤ Usize.max) :
    records.push_bytes_loop out src i ⦃ r => r.val = out.val ++ src.val.drop i.val ⦄ := by
  unfold records.push_bytes_loop
  apply loop.spec_decr_nat
    (fun x : alloc.vec.Vec U8 × Usize => src.val.length - x.2.val)
    (fun x : alloc.vec.Vec U8 × Usize => x.2.val ≤ src.val.length ∧
      x.1.val.length + (src.val.length - x.2.val) ≤ Usize.max ∧
      x.1.val ++ src.val.drop x.2.val = out.val ++ src.val.drop i.val)
  · rintro ⟨acc, k⟩ ⟨hk, hkc, hinv⟩
    dsimp only at hk hkc hinv
    unfold records.push_bytes_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < src.val.length := by scalar_tac
      step as ⟨b, hb⟩
      have hpush_ok : acc.val.length < Usize.max := by omega
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
      · rw [hacc']; simp; omega
      · have hk1 : k'.val = k.val + 1 := by scalar_tac
        rw [hk1, hacc', List.append_assoc, List.singleton_append, hb,
          ← List.drop_eq_getElem_cons hkl, hinv]
    · rename_i hge
      have hlen : k.val = src.val.length := by scalar_tac
      rw [hlen, List.drop_length, List.append_nil] at hinv
      simp [WP.spec_ok, hinv]
  · exact ⟨hi, hcap, rfl⟩

theorem records_push_bytes_spec (out : alloc.vec.Vec U8) (src : Slice U8)
    (hcap : out.val.length + src.val.length ≤ Usize.max) :
    records.push_bytes out src ⦃ r => r.val = out.val ++ src.val ⦄ := by
  simpa using records_push_bytes_loop_spec out src 0#usize (by simp) (by simpa using hcap)

theorem records_link_name_implements (kind src dst : Slice U8)
    (hcap : 3 * (kind.val.length + src.val.length + dst.val.length) + 9 ≤ Usize.max) :
    records.link_name kind src dst ⦃ r =>
      r.map (fun v => bytesOf v.val) =
        Calculus.Records.linkName (bytesOf kind.val) (bytesOf src.val) (bytesOf dst.val) ⦄ := by
  unfold records.link_name Calculus.Records.linkName
  step as ⟨bk, hbk⟩
  have hbk' : bk = (bytesOf kind.val).isEmpty := by
    apply Bool.eq_iff_iff.mpr
    simp only [hbk, List.isEmpty_iff, bytesOf, List.map_eq_nil_iff, Slice.length,
      List.length_eq_zero_iff]
  split
  · rename_i hke; simp [WP.spec_ok, ← hbk', hke]
  · rename_i hkne
    step as ⟨bs, hbs⟩
    have hbs' : bs = (bytesOf src.val).isEmpty := by
      apply Bool.eq_iff_iff.mpr
      simp only [hbs, List.isEmpty_iff, bytesOf, List.map_eq_nil_iff, Slice.length,
        List.length_eq_zero_iff]
    split
    · rename_i hse; simp [WP.spec_ok, ← hbk', ← hbs', hse]
    · rename_i hsne
      step as ⟨bd, hbd⟩
      have hbd' : bd = (bytesOf dst.val).isEmpty := by
        apply Bool.eq_iff_iff.mpr
        simp only [hbd, List.isEmpty_iff, bytesOf, List.map_eq_nil_iff, Slice.length,
          List.length_eq_zero_iff]
      split
      · rename_i hde; simp [WP.spec_ok, ← hbk', ← hbs', ← hbd', hde]
      · rename_i hdne
        step with records_encode_part_implements kind true (by omega) as ⟨ek, hek⟩
        step with records_encode_part_implements src false (by omega) as ⟨es, hes⟩
        step with records_encode_part_implements dst false (by omega) as ⟨ed, hed⟩
        have hek_len : ek.val.length ≤ 3 * kind.val.length := by
          have h1 : ek.val.length = (Calculus.Records.encodePart (bytesOf kind.val) true).length := by
            have := congrArg List.length hek; simpa [bytesOf] using this
          have h2 := encodePart_prefix_len (bytesOf kind.val) true (bytesOf kind.val).length
          have h3 : (bytesOf kind.val).length = kind.val.length := by simp [bytesOf]
          rw [Calculus.Records.encodePart] at h1; omega
        have hes_len : es.val.length ≤ 3 * src.val.length := by
          have h1 : es.val.length = (Calculus.Records.encodePart (bytesOf src.val) false).length := by
            have := congrArg List.length hes; simpa [bytesOf] using this
          have h2 := encodePart_prefix_len (bytesOf src.val) false (bytesOf src.val).length
          have h3 : (bytesOf src.val).length = src.val.length := by simp [bytesOf]
          rw [Calculus.Records.encodePart] at h1; omega
        have hed_len : ed.val.length ≤ 3 * dst.val.length := by
          have h1 : ed.val.length = (Calculus.Records.encodePart (bytesOf dst.val) false).length := by
            have := congrArg List.length hed; simpa [bytesOf] using this
          have h2 := encodePart_prefix_len (bytesOf dst.val) false (bytesOf dst.val).length
          have h3 : (bytesOf dst.val).length = dst.val.length := by simp [bytesOf]
          rw [Calculus.Records.encodePart] at h1; omega
        step with records_push_bytes_spec (alloc.vec.Vec.new U8) (alloc.vec.Vec.deref ek)
          (by simp [alloc.vec.Vec.deref]) as ⟨o0, ho0⟩
        have ho0l : o0.val.length = ek.val.length := by simp [ho0, alloc.vec.Vec.deref]
        have hcap1 : o0.val.length < Usize.max := by omega
        step as ⟨o1, ho1⟩
        have hcap2 : o1.val.length < Usize.max := by rw [ho1]; simp; omega
        step as ⟨o2, ho2⟩
        step with records_push_bytes_spec o2 (alloc.vec.Vec.deref es)
          (by simp [ho2, ho1, ho0l, alloc.vec.Vec.deref]; omega) as ⟨o3, ho3⟩
        have ho3l : o3.val.length = ek.val.length + 2 + es.val.length := by
          simp [ho3, ho2, ho1, ho0l, alloc.vec.Vec.deref]; omega
        have hcap4 : o3.val.length < Usize.max := by omega
        step as ⟨o4, ho4⟩
        have hcap5 : o4.val.length < Usize.max := by rw [ho4]; simp; omega
        step as ⟨o5, ho5⟩
        step with records_push_bytes_spec o5 (alloc.vec.Vec.deref ed)
          (by simp [ho5, ho4, ho3l, alloc.vec.Vec.deref]; omega) as ⟨o6, ho6⟩
        have ho6l : o6.val.length = ek.val.length + 2 + es.val.length + 2 + ed.val.length := by
          simp [ho6, ho5, ho4, ho3l, alloc.vec.Vec.deref]; omega
        have hcap7 : o6.val.length < Usize.max := by omega
        step as ⟨o7, ho7⟩
        have hcap8 : o7.val.length < Usize.max := by rw [ho7]; simp; omega
        step as ⟨o8, ho8⟩
        have hcap9 : o8.val.length < Usize.max := by rw [ho8, ho7]; simp; omega
        step as ⟨o9, ho9⟩
        have hcap10 : o9.val.length < Usize.max := by rw [ho9, ho8, ho7]; simp; omega
        step as ⟨o10, ho10⟩
        have hcap11 : o10.val.length < Usize.max := by rw [ho10, ho9, ho8, ho7]; simp; omega
        step as ⟨o11, ho11⟩
        have hkf : (bytesOf kind.val).isEmpty = false := by rw [← hbk']; simpa using hkne
        have hsf : (bytesOf src.val).isEmpty = false := by rw [← hbs']; simpa using hsne
        have hdf : (bytesOf dst.val).isEmpty = false := by rw [← hbd']; simpa using hdne
        simp only [hkf, hsf, hdf, Bool.or_self, Bool.false_eq_true, ↓reduceIte,
          Option.map_some, Option.some.injEq]
        simp only [bytesOf] at hek hes hed
        simp [ho11, ho10, ho9, ho8, ho7, ho6, ho5, ho4, ho3, ho2, ho1, ho0,
          alloc.vec.Vec.deref, alloc.vec.Vec.new, bytesOf, hek, hes, hed,
          Calculus.Records.jsonSuffix, List.append_assoc]

theorem records_is_ascii_loop_spec (raw : Slice U8) (i : Usize) (hi : i.val ≤ raw.val.length) :
    records.is_ascii_loop raw i ⦃ r =>
      r = ((bytesOf raw.val).drop i.val).all (fun b => decide (b < 0x80)) ⦄ := by
  unfold records.is_ascii_loop
  apply loop.spec_decr_nat (fun k : Usize => raw.val.length - k.val)
    (fun k : Usize => k.val ≤ raw.val.length ∧
      ((bytesOf raw.val).drop k.val).all (fun b => decide (b < 0x80)) =
      ((bytesOf raw.val).drop i.val).all (fun b => decide (b < 0x80)))
  · intro k ⟨hk, hinv⟩
    unfold records.is_ascii_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < raw.val.length := by scalar_tac
      have hklm : k.val < (bytesOf raw.val).length := by simp [bytesOf, hkl]
      step as ⟨b, hb⟩
      have hdrop : (bytesOf raw.val).drop k.val = b.val :: (bytesOf raw.val).drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hklm]; simp [bytesOf, ← hb]
      rw [hdrop, List.all_cons] at hinv
      split
      · rename_i hge
        have hltf : decide (b.val < 0x80) = false := by
          simp; scalar_tac
        rw [hltf, Bool.false_and] at hinv
        simp [WP.spec_ok, ← hinv]
      · rename_i hltb
        have hltt : decide (b.val < 0x80) = true := by
          simp; scalar_tac
        rw [hltt, Bool.true_and] at hinv
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have : k'.val = k.val + 1 := by scalar_tac
        rw [this]; exact hinv
    · rename_i hge
      have hlen : k.val = raw.val.length := by scalar_tac
      have hnil : (bytesOf raw.val).drop k.val = [] := by
        rw [List.drop_eq_nil_iff]; simp [bytesOf, hlen]
      rw [hnil, List.all_nil] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hi, rfl⟩

theorem records_is_ascii_spec (raw : Slice U8) :
    records.is_ascii raw ⦃ r =>
      r = (bytesOf raw.val).all (fun b => decide (b < 0x80)) ⦄ := by
  simpa using records_is_ascii_loop_spec raw 0#usize (by simp)

theorem records_has_json_suffix_spec (nm : Slice U8) :
    records.has_json_suffix nm ⦃ r =>
      r = (decide (5 ≤ nm.val.length) &&
        ((bytesOf nm.val).drop (nm.val.length - 5) == Calculus.Records.jsonSuffix)) ⦄ := by
  unfold records.has_json_suffix
  dsimp only
  split
  · rename_i hlt
    have : ¬ 5 ≤ nm.val.length := by scalar_tac
    simp [WP.spec_ok, this]
  · rename_i hge
    have hge5 : 5 ≤ nm.val.length := by scalar_tac
    have hdrop : (bytesOf nm.val).drop (nm.val.length - 5) =
        [nm.val[nm.val.length - 5].val,
         nm.val[nm.val.length - 4].val,
         nm.val[nm.val.length - 3].val,
         nm.val[nm.val.length - 2].val,
         nm.val[nm.val.length - 1].val] := by
      have hlen : (bytesOf nm.val).length = nm.val.length := by simp [bytesOf]
      apply List.ext_getElem
      · simp [hlen]; omega
      · intro j hj1 hj2
        simp only [List.length_cons, List.length_nil] at hj2
        have hj5 : j < 5 := by omega
        simp only [List.getElem_drop, bytesOf, List.getElem_map]
        match j with
        | 0 => simp
        | 1 => simp [show nm.val.length - 5 + 1 = nm.val.length - 4 by omega]
        | 2 => simp [show nm.val.length - 5 + 2 = nm.val.length - 3 by omega]
        | 3 => simp [show nm.val.length - 5 + 3 = nm.val.length - 2 by omega]
        | 4 => simp [show nm.val.length - 5 + 4 = nm.val.length - 1 by omega]
    rw [hdrop]
    simp only [hge5, decide_true, Bool.true_and, Calculus.Records.jsonSuffix]
    step as ⟨i1, hi1⟩; step as ⟨b1, hb1⟩
    have hb1v : b1.val = nm.val[nm.val.length - 5].val := by
      have : i1.val = nm.val.length - 5 := by scalar_tac
      simpa [this] using congrArg UScalar.val hb1
    split
    · rename_i e1
      have e1v : nm.val[nm.val.length - 5].val = 46 := by rw [← hb1v, e1]; rfl
      step as ⟨i3, hi3⟩; step as ⟨b2, hb2⟩
      have hb2v : b2.val = nm.val[nm.val.length - 4].val := by
        have : i3.val = nm.val.length - 4 := by scalar_tac
        simpa [this] using congrArg UScalar.val hb2
      split
      · rename_i e2
        have e2v : nm.val[nm.val.length - 4].val = 106 := by rw [← hb2v, e2]; rfl
        step as ⟨i5, hi5⟩; step as ⟨b3, hb3⟩
        have hb3v : b3.val = nm.val[nm.val.length - 3].val := by
          have : i5.val = nm.val.length - 3 := by scalar_tac
          simpa [this] using congrArg UScalar.val hb3
        split
        · rename_i e3
          have e3v : nm.val[nm.val.length - 3].val = 115 := by rw [← hb3v, e3]; rfl
          step as ⟨i7, hi7⟩; step as ⟨b4, hb4⟩
          have hb4v : b4.val = nm.val[nm.val.length - 2].val := by
            have : i7.val = nm.val.length - 2 := by scalar_tac
            simpa [this] using congrArg UScalar.val hb4
          split
          · rename_i e4
            have e4v : nm.val[nm.val.length - 2].val = 111 := by rw [← hb4v, e4]; rfl
            step as ⟨i9, hi9⟩; step as ⟨b5, hb5⟩
            have hb5v : b5.val = nm.val[nm.val.length - 1].val := by
              have : i9.val = nm.val.length - 1 := by scalar_tac
              simpa [this] using congrArg UScalar.val hb5
            simp only [WP.spec_ok, e1v, e2v, e3v, e4v, ← hb5v]
            by_cases e5 : b5.val = 110
            · have e5' : b5 = 110#u8 := by scalar_tac
              simp [e5, e5']
            · have e5' : b5 ≠ 110#u8 := by intro hc; apply e5; scalar_tac
              simp [e5, e5']
          · rename_i ne4
            have ne4v : nm.val[nm.val.length - 2].val ≠ 111 := by intro h; apply ne4; scalar_tac
            simp [WP.spec_ok, ne4v]
        · rename_i ne3
          have ne3v : nm.val[nm.val.length - 3].val ≠ 115 := by intro h; apply ne3; scalar_tac
          simp [WP.spec_ok, ne3v]
      · rename_i ne2
        have ne2v : nm.val[nm.val.length - 4].val ≠ 106 := by intro h; apply ne2; scalar_tac
        simp [WP.spec_ok, ne2v]
    · rename_i ne1
      have ne1v : nm.val[nm.val.length - 5].val ≠ 46 := by intro h; apply ne1; scalar_tac
      simp [WP.spec_ok, ne1v]

theorem records_find_sep_loop_spec (raw : Slice U8) (limit i : Usize)
    (hi : i.val ≤ limit.val) (hlim : limit.val ≤ raw.val.length)
    (hroom : raw.val.length < Usize.max) :
    records.find_sep_loop raw limit i ⦃ r =>
      r.map (·.val) = Calculus.Records.findSepAux (bytesOf raw.val) limit.val (limit.val - i.val) i.val ⦄ := by
  unfold records.find_sep_loop
  apply loop.spec_decr_nat (fun k : Usize => limit.val - k.val)
    (fun k : Usize => k.val ≤ limit.val ∧
      Calculus.Records.findSepAux (bytesOf raw.val) limit.val (limit.val - k.val) k.val =
      Calculus.Records.findSepAux (bytesOf raw.val) limit.val (limit.val - i.val) i.val)
  · intro k ⟨hk, hinv⟩
    unfold records.find_sep_loop.body
    dsimp only
    step as ⟨k1, hk1⟩
    have hk1v : k1.val = k.val + 1 := by scalar_tac
    split
    · rename_i hlt1
      have hlt1' : k.val + 1 < limit.val := by scalar_tac
      have hfuel : limit.val - k.val = (limit.val - (k.val + 1)) + 1 := by omega
      rw [hfuel, Calculus.Records.findSepAux] at hinv
      have hlt2 : k1 < Slice.len raw := by scalar_tac
      have hlt2' : k.val + 1 < (bytesOf raw.val).length := by simp [bytesOf]; omega
      simp only [hlt2, ↓reduceIte]
      simp only [hlt1', hlt2', decide_true, Bool.and_self, ↓reduceIte] at hinv
      step as ⟨b0, hb0⟩
      have hget0 : (bytesOf raw.val)[k.val]? = some b0.val := by
        rw [bytesOf, List.getElem?_map, List.getElem?_eq_getElem (by omega)]; simp [hb0]
      rw [hget0] at hinv
      split
      · rename_i e0
        have e0v : b0.val = 95 := by rw [e0]; rfl
        step as ⟨b1, hb1⟩
        have hget1 : (bytesOf raw.val)[k.val + 1]? = some b1.val := by
          rw [bytesOf, List.getElem?_map, List.getElem?_eq_getElem (by omega)]
          simp [← hk1v, hb1]
        rw [hget1] at hinv
        split
        · rename_i e1
          have e1v : b1.val = 95 := by rw [e1]; rfl
          simp only [e0v, e1v, beq_self_eq_true, Bool.and_self, ↓reduceIte] at hinv
          simp [WP.spec_ok, ← hinv]
        · rename_i ne1
          have ne1v : b1.val ≠ 95 := by intro hc; apply ne1; scalar_tac
          have hne1b : (some b1.val == some 95) = false := by simp [ne1v]
          rw [e0v, hne1b] at hinv
          simp only [beq_self_eq_true, Bool.and_false, Bool.false_eq_true, ↓reduceIte] at hinv
          simp only [WP.spec_ok]
          refine ⟨by omega, ?_, by omega⟩
          rw [hk1v]; exact hinv
      · rename_i ne0
        have ne0v : b0.val ≠ 95 := by intro hc; apply ne0; scalar_tac
        have hne0b : (some b0.val == some 95) = false := by simp [ne0v]
        rw [hne0b] at hinv
        simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte] at hinv
        simp only [WP.spec_ok]
        refine ⟨by omega, ?_, by omega⟩
        rw [hk1v]; exact hinv
    · rename_i hge1
      have hge1' : ¬ k.val + 1 < limit.val := by scalar_tac
      have hnone : Calculus.Records.findSepAux (bytesOf raw.val) limit.val (limit.val - k.val) k.val = none := by
        cases hf : limit.val - k.val with
        | zero => rfl
        | succ m => unfold Calculus.Records.findSepAux; simp [hge1']
      rw [hnone] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hi, rfl⟩

theorem records_find_sep_spec (raw : Slice U8) (fromIdx limit : Usize)
    (hi : fromIdx.val ≤ limit.val) (hlim : limit.val ≤ raw.val.length)
    (hroom : raw.val.length < Usize.max) :
    records.find_sep raw fromIdx limit ⦃ r =>
      r.map (·.val) = Calculus.Records.findSep (bytesOf raw.val) fromIdx.val limit.val ⦄ :=
  records_find_sep_loop_spec raw limit fromIdx hi hlim hroom

theorem records_slice_bytes_loop_spec (raw : Slice U8) (endIdx : Usize)
    (out : alloc.vec.Vec U8) (i : Usize)
    (hi : i.val ≤ endIdx.val) (hend : endIdx.val ≤ raw.val.length)
    (hcap : out.val.length + (endIdx.val - i.val) ≤ Usize.max) :
    records.slice_bytes_loop raw endIdx out i ⦃ r =>
      r.val = out.val ++ (raw.val.drop i.val).take (endIdx.val - i.val) ⦄ := by
  unfold records.slice_bytes_loop
  apply loop.spec_decr_nat
    (fun x : alloc.vec.Vec U8 × Usize => endIdx.val - x.2.val)
    (fun x : alloc.vec.Vec U8 × Usize => x.2.val ≤ endIdx.val ∧
      x.1.val.length + (endIdx.val - x.2.val) ≤ Usize.max ∧
      x.1.val ++ (raw.val.drop x.2.val).take (endIdx.val - x.2.val) =
      out.val ++ (raw.val.drop i.val).take (endIdx.val - i.val))
  · rintro ⟨acc, k⟩ ⟨hk, hkc, hinv⟩
    dsimp only at hk hkc hinv
    unfold records.slice_bytes_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < endIdx.val := by scalar_tac
      have hklr : k < Slice.len raw := by scalar_tac
      simp only [hklr, ↓reduceIte]
      step as ⟨b, hb⟩
      have hpush_ok : acc.val.length < Usize.max := by omega
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      refine ⟨by omega, ?_, ?_, by omega⟩
      · rw [hacc']; simp; omega
      · have hstep : (raw.val.drop k.val).take (endIdx.val - k.val) =
            b :: (raw.val.drop (k.val + 1)).take (endIdx.val - (k.val + 1)) := by
          rw [List.drop_eq_getElem_cons (by omega),
              show endIdx.val - k.val = (endIdx.val - (k.val + 1)) + 1 by omega,
              List.take_succ_cons, ← hb]
        rw [hk1, hacc', List.append_assoc, List.singleton_append, ← hstep, hinv]
    · rename_i hge
      have heq : k.val = endIdx.val := by scalar_tac
      rw [heq, Nat.sub_self, List.take_zero, List.append_nil] at hinv
      simp [WP.spec_ok, hinv]
  · exact ⟨hi, hcap, rfl⟩

theorem records_slice_bytes_spec (raw : Slice U8) (start endIdx : Usize)
    (hi : start.val ≤ endIdx.val) (hend : endIdx.val ≤ raw.val.length) :
    records.slice_bytes raw start endIdx ⦃ r =>
      r.val = (raw.val.drop start.val).take (endIdx.val - start.val) ⦄ := by
  have hcap : 0 + (endIdx.val - start.val) ≤ Usize.max := by scalar_tac
  simpa using records_slice_bytes_loop_spec raw endIdx (alloc.vec.Vec.new U8) start hi hend hcap

theorem records_bytes_eq_loop_spec (a b : Slice U8) (i : Usize)
    (hlen : a.val.length = b.val.length) (hi : i.val ≤ a.val.length) :
    records.bytes_eq_loop a b i ⦃ r =>
      r = decide (a.val.drop i.val = b.val.drop i.val) ⦄ := by
  unfold records.bytes_eq_loop
  apply loop.spec_decr_nat (fun k : Usize => a.val.length - k.val)
    (fun k : Usize => k.val ≤ a.val.length ∧
      decide (a.val.drop k.val = b.val.drop k.val) =
      decide (a.val.drop i.val = b.val.drop i.val))
  · intro k ⟨hk, hinv⟩
    unfold records.bytes_eq_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < a.val.length := by scalar_tac
      have hklb : k.val < b.val.length := by omega
      step as ⟨x, hx⟩
      step as ⟨y, hy⟩
      have hda : a.val.drop k.val = x :: a.val.drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hkl, ← hx]
      have hdb : b.val.drop k.val = y :: b.val.drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons hklb, ← hy]
      rw [hda, hdb] at hinv
      split
      · rename_i hne
        have hne' : x ≠ y := by intro h; rw [h] at hne; simp at hne
        simp only [List.cons.injEq, hne', false_and, decide_false] at hinv
        simp [WP.spec_ok, ← hinv]
      · rename_i heq
        have heq' : x = y := by scalar_tac
        simp only [heq', List.cons.injEq, true_and] at hinv
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have : k'.val = k.val + 1 := by scalar_tac
        rw [this]; exact hinv
    · rename_i hge
      have hlenk : k.val = a.val.length := by scalar_tac
      rw [hlenk, List.drop_length, hlen, List.drop_length] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hi, rfl⟩

theorem records_bytes_eq_spec (a b : Slice U8) :
    records.bytes_eq a b ⦃ r => r = decide (bytesOf a.val = bytesOf b.val) ⦄ := by
  unfold records.bytes_eq
  dsimp only
  split
  · rename_i hne
    have hnel : a.val.length ≠ b.val.length := by
      have : a.len ≠ b.len := by intro h; rw [h] at hne; simp at hne
      intro h; apply this; scalar_tac
    have hne' : bytesOf a.val ≠ bytesOf b.val := by
      intro h; apply hnel; have := congrArg List.length h; simpa [bytesOf] using this
    simp [WP.spec_ok, hne']
  · rename_i heq
    have hlen : a.val.length = b.val.length := by scalar_tac
    step with records_bytes_eq_loop_spec a b 0#usize hlen (by simp) as ⟨r, hr⟩
    simp only [WP.spec_ok, hr, List.drop_zero]
    by_cases h : a.val = b.val
    · simp [h]
    · have hb : bytesOf a.val ≠ bytesOf b.val := mt (bytesOf_eq_iff a.val b.val).mp h
      simp [h, hb]

private theorem decodePart_len_le : ∀ xs ys,
    Calculus.Records.decodePart xs = some ys → ys.length ≤ xs.length
  | [], _, h => by simp [Calculus.Records.decodePart] at h; subst h; simp
  | b :: rest, ys, h => by
    unfold Calculus.Records.decodePart at h
    split at h
    · cases rest with
      | nil => cases h
      | cons h1 r1 =>
        cases r1 with
        | nil => cases h
        | cons l1 tail =>
          dsimp only at h
          cases hhv : Calculus.Records.hexVal h1 with
          | none => rw [hhv] at h; cases h
          | some hv =>
            cases hlv : Calculus.Records.hexVal l1 with
            | none => rw [hhv, hlv] at h; cases h
            | some lv =>
              cases hdt : Calculus.Records.decodePart tail with
              | none => rw [hhv, hlv, hdt] at h; cases h
              | some dt =>
                rw [hhv, hlv, hdt] at h
                injection h with eq; subst eq
                have ih := decodePart_len_le tail dt hdt
                simp; omega
    · cases hdt : Calculus.Records.decodePart rest with
      | none => rw [hdt] at h; cases h
      | some dt =>
        rw [hdt] at h
        injection h with eq; subst eq
        have ih := decodePart_len_le rest dt hdt
        simp; omega

private theorem findSepAux_lt (xs : List Nat) (limit : Nat) :
    ∀ fuel i p, Calculus.Records.findSepAux xs limit fuel i = some p → i ≤ p ∧ p + 1 < limit := by
  intro fuel
  induction fuel with
  | zero => intro i p h; cases h
  | succ fuel ih =>
    intro i p h
    unfold Calculus.Records.findSepAux at h
    split at h
    · rename_i hlt
      simp only [Bool.and_eq_true, decide_eq_true_eq] at hlt
      split at h
      · injection h with eq; subst eq; exact ⟨Nat.le_refl _, hlt.1⟩
      · have ⟨h1, h2⟩ := ih (i + 1) p h; omega
    · cases h

theorem records_names_implements (nm : Slice U8)
    (hroom : 3 * nm.val.length + 9 ≤ Usize.max) :
    records.names nm ⦃ r =>
      r.map (fun t => (bytesOf t.1.val, bytesOf t.2.1.val, bytesOf t.2.2.val)) =
        Calculus.Records.names (bytesOf nm.val) ⦄ := by
  unfold records.names Calculus.Records.names
  step with records_has_json_suffix_spec nm as ⟨hsuf, hhsuf⟩
  have hlenMap : (bytesOf nm.val).length = nm.val.length := by simp [bytesOf]
  split
  · rename_i hsufT
    rw [hsufT] at hhsuf
    have hge5 : 5 ≤ nm.val.length := by
      cases h5 : decide (5 ≤ nm.val.length) <;> simp_all
    have hjsEq : ((bytesOf nm.val).drop (nm.val.length - 5) == Calculus.Records.jsonSuffix) = true := by
      cases h5 : decide (5 ≤ nm.val.length) <;> simp_all
    have hnotLt5 : ¬ (bytesOf nm.val).length < 5 := by omega
    have hjsNeF : ((bytesOf nm.val).drop ((bytesOf nm.val).length - 5) != Calculus.Records.jsonSuffix) = false := by
      rw [hlenMap]; simp [bne, hjsEq]
    simp only [hnotLt5, hjsNeF, Bool.false_eq_true, ↓reduceIte]
    step with records_is_ascii_spec nm as ⟨hasc, hhasc⟩
    split
    · rename_i hascT
      rw [hascT] at hhasc
      simp only [← hhasc, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
      step as ⟨stem, hstem⟩
      have hstemv : stem.val = nm.val.length - 5 := by scalar_tac
      have hroom1 : nm.val.length < Usize.max := by omega
      step with records_find_sep_spec nm 0#usize stem (by simp) (by omega) hroom1 as ⟨o1, ho1⟩
      rw [hlenMap, ← hstemv]
      cases o1 with
      | none =>
        have hf1 : Calculus.Records.findSep (bytesOf nm.val) 0 stem.val = none := by
          simpa using ho1.symm
        rw [hf1]; simp [WP.spec_ok]
      | some p1 =>
        have hf1 : Calculus.Records.findSep (bytesOf nm.val) 0 stem.val = some p1.val := by
          simpa using ho1.symm
        have ⟨_, hp1lt⟩ := findSepAux_lt (bytesOf nm.val) stem.val (stem.val - 0) 0 p1.val hf1
        rw [hf1]; dsimp only
        step as ⟨i1, hi1⟩
        have hi1v : i1.val = p1.val + 2 := by scalar_tac
        step with records_find_sep_spec nm i1 stem (by omega) (by omega) hroom1 as ⟨o2, ho2⟩
        cases o2 with
        | none =>
          have hf2 : Calculus.Records.findSep (bytesOf nm.val) (p1.val + 2) stem.val = none := by
            rw [← hi1v]; simpa using ho2.symm
          rw [hf2]; simp [WP.spec_ok]
        | some p2 =>
          have hf2 : Calculus.Records.findSep (bytesOf nm.val) (p1.val + 2) stem.val = some p2.val := by
            rw [← hi1v]; simpa using ho2.symm
          have ⟨hp12, hp2lt⟩ := findSepAux_lt (bytesOf nm.val) stem.val (stem.val - (p1.val + 2)) (p1.val + 2) p2.val hf2
          rw [hf2]; dsimp only
          step as ⟨i2, hi2⟩
          have hi2v : i2.val = p2.val + 2 := by scalar_tac
          step with records_find_sep_spec nm i2 stem (by omega) (by omega) hroom1 as ⟨o3, ho3⟩
          cases o3 with
          | some p3 =>
            have hf3 : Calculus.Records.findSep (bytesOf nm.val) (p2.val + 2) stem.val = some p3.val := by
              rw [← hi2v]; simpa using ho3.symm
            rw [hf3]; simp [WP.spec_ok, core.option.Option.is_some]
          | none =>
            have hf3 : Calculus.Records.findSep (bytesOf nm.val) (p2.val + 2) stem.val = none := by
              rw [← hi2v]; simpa using ho3.symm
            rw [hf3]; dsimp only
            simp only [core.option.Option.is_some, Option.isSome, Bool.false_eq_true, ↓reduceIte]
            step with records_slice_bytes_spec nm 0#usize p1 (by simp) (by omega) as ⟨s1, hs1⟩
            step with records_slice_bytes_spec nm i1 p2 (by omega) (by omega) as ⟨s2, hs2⟩
            step with records_slice_bytes_spec nm i2 stem (by omega) (by omega) as ⟨s3, hs3⟩
            have hs1b : bytesOf s1.val = (bytesOf nm.val).take p1.val := by
              simp [hs1, bytesOf, List.map_take]
            have hs2b : bytesOf s2.val = ((bytesOf nm.val).drop (p1.val + 2)).take (p2.val - (p1.val + 2)) := by
              simp [hs2, hi1v, bytesOf, List.map_take, List.map_drop]
            have hs3b : bytesOf s3.val = ((bytesOf nm.val).drop (p2.val + 2)).take (stem.val - (p2.val + 2)) := by
              simp [hs3, hi2v, bytesOf, List.map_take, List.map_drop]
            have hs1l : s1.val.length ≤ p1.val := by rw [hs1]; simp
            have hs2l : s2.val.length ≤ p2.val - (p1.val + 2) := by rw [hs2, hi1v]; simp
            have hs3l : s3.val.length ≤ stem.val - (p2.val + 2) := by rw [hs3, hi2v]; simp
            step with records_decode_part_implements (alloc.vec.Vec.deref s1) (by simp [alloc.vec.Vec.deref]; omega) as ⟨ok1, hok1⟩
            cases ok1 with
            | none =>
              have hd1 : Calculus.Records.decodePart ((bytesOf nm.val).take p1.val) = none := by
                rw [← hs1b]; simpa [alloc.vec.Vec.deref] using hok1.symm
              rw [hd1]; simp [WP.spec_ok]
            | some k =>
              have hd1 : Calculus.Records.decodePart ((bytesOf nm.val).take p1.val) = some (bytesOf k.val) := by
                rw [← hs1b]; simpa [alloc.vec.Vec.deref] using hok1.symm
              have hkl : k.val.length ≤ p1.val := by
                have := decodePart_len_le _ _ hd1
                simp only [bytesOf, List.length_map, List.length_take] at this
                omega
              step with records_decode_part_implements (alloc.vec.Vec.deref s2) (by simp [alloc.vec.Vec.deref]; omega) as ⟨ok2, hok2⟩
              cases ok2 with
              | none =>
                have hd2 : Calculus.Records.decodePart (((bytesOf nm.val).drop (p1.val + 2)).take (p2.val - (p1.val + 2))) = none := by
                  rw [← hs2b]; simpa [alloc.vec.Vec.deref] using hok2.symm
                rw [hd1, hd2]; simp [WP.spec_ok]
              | some s =>
                have hd2 : Calculus.Records.decodePart (((bytesOf nm.val).drop (p1.val + 2)).take (p2.val - (p1.val + 2))) = some (bytesOf s.val) := by
                  rw [← hs2b]; simpa [alloc.vec.Vec.deref] using hok2.symm
                have hsl : s.val.length ≤ p2.val - (p1.val + 2) := by
                  have := decodePart_len_le _ _ hd2
                  simp only [bytesOf, List.length_map, List.length_take] at this
                  omega
                step with records_decode_part_implements (alloc.vec.Vec.deref s3) (by simp [alloc.vec.Vec.deref]; omega) as ⟨ok3, hok3⟩
                cases ok3 with
                | none =>
                  have hd3 : Calculus.Records.decodePart (((bytesOf nm.val).drop (p2.val + 2)).take (stem.val - (p2.val + 2))) = none := by
                    rw [← hs3b]; simpa [alloc.vec.Vec.deref] using hok3.symm
                  rw [hd1, hd2, hd3]; simp [WP.spec_ok]
                | some d =>
                  have hd3 : Calculus.Records.decodePart (((bytesOf nm.val).drop (p2.val + 2)).take (stem.val - (p2.val + 2))) = some (bytesOf d.val) := by
                    rw [← hs3b]; simpa [alloc.vec.Vec.deref] using hok3.symm
                  have hdl : d.val.length ≤ stem.val - (p2.val + 2) := by
                    have := decodePart_len_le _ _ hd3
                    simp only [bytesOf, List.length_map, List.length_take] at this
                    omega
                  rw [hd1, hd2, hd3]; dsimp only
                  have hcapL : 3 * (k.val.length + s.val.length + d.val.length) + 9 ≤ Usize.max := by omega
                  step with records_link_name_implements (alloc.vec.Vec.deref k)
                    (alloc.vec.Vec.deref s) (alloc.vec.Vec.deref d)
                    (by simpa [alloc.vec.Vec.deref] using hcapL) as ⟨oln, holn⟩
                  cases oln with
                  | none =>
                    have hln : Calculus.Records.linkName (bytesOf k.val) (bytesOf s.val) (bytesOf d.val) = none := by
                      simpa [alloc.vec.Vec.deref] using holn.symm
                    rw [hln]; simp [WP.spec_ok]
                  | some canon =>
                    have hln : Calculus.Records.linkName (bytesOf k.val) (bytesOf s.val) (bytesOf d.val) = some (bytesOf canon.val) := by
                      simpa [alloc.vec.Vec.deref] using holn.symm
                    rw [hln]; dsimp only
                    step with records_bytes_eq_spec (alloc.vec.Vec.deref canon) nm as ⟨beq, hbeq⟩
                    have hbeq' : beq = (bytesOf canon.val == bytesOf nm.val) := by
                      rw [hbeq]; simp only [alloc.vec.Vec.deref]
                      apply Bool.eq_iff_iff.mpr; simp
                    cases beq with
                    | true => simp [WP.spec_ok, ← hbeq']
                    | false => simp [WP.spec_ok, ← hbeq']
    · rename_i hascF
      have hascF' : (bytesOf nm.val).all (fun b => decide (b < 0x80)) = false := by
        rw [← hhasc]; simpa using hascF
      simp [WP.spec_ok, hascF']
  · rename_i hsufF
    have hsufF' : (decide (5 ≤ nm.val.length) &&
        ((bytesOf nm.val).drop (nm.val.length - 5) == Calculus.Records.jsonSuffix)) = false := by
      rw [← hhsuf]; simpa using hsufF
    by_cases h5 : nm.val.length < 5
    · simp [WP.spec_ok, hlenMap, h5]
    · have hge5 : 5 ≤ nm.val.length := by omega
      simp only [hge5, decide_true, Bool.true_and] at hsufF'
      have hne : ((bytesOf nm.val).drop (nm.val.length - 5) != Calculus.Records.jsonSuffix) = true := by
        simp [bne, hsufF']
      simp only [WP.spec_ok, hlenMap, h5, hne, ↓reduceIte]
      rfl

theorem records_fold_byte_spec (b : U8) :
    records.fold_byte b ⦃ r => r.val = Calculus.Records.foldByte b.val ⦄ := by
  unfold records.fold_byte Calculus.Records.foldByte
  by_cases h : 65 ≤ b.val ∧ b.val ≤ 90
  · have ha : b ≥ 65#u8 := by scalar_tac
    have hb : b ≤ 90#u8 := by scalar_tac
    simp only [ha, hb, ↓reduceIte, h.1, h.2, decide_true, Bool.and_self]
    step as ⟨r, hr⟩
    scalar_tac
  · have hf : (decide (65 ≤ b.val) && decide (b.val ≤ 90)) = false :=
      Bool.eq_false_iff.mpr (by simpa using h)
    simp only [hf, Bool.false_eq_true, ↓reduceIte]
    split
    · split
      · exfalso; apply h; exact ⟨by scalar_tac, by scalar_tac⟩
      · simp [WP.spec_ok]
    · simp [WP.spec_ok]

theorem records_fold_ascii_loop_spec (raw : Slice U8) (out : alloc.vec.Vec U8) (i : Usize)
    (hi : i.val ≤ raw.val.length)
    (hcap : out.val.length + (raw.val.length - i.val) ≤ Usize.max) :
    records.fold_ascii_loop raw out i ⦃ r =>
      bytesOf r.val = bytesOf out.val ++ Calculus.Records.foldAscii ((bytesOf raw.val).drop i.val) ⦄ := by
  unfold records.fold_ascii_loop
  apply loop.spec_decr_nat
    (fun x : alloc.vec.Vec U8 × Usize => raw.val.length - x.2.val)
    (fun x : alloc.vec.Vec U8 × Usize => x.2.val ≤ raw.val.length ∧
      x.1.val.length + (raw.val.length - x.2.val) ≤ Usize.max ∧
      bytesOf x.1.val ++ Calculus.Records.foldAscii ((bytesOf raw.val).drop x.2.val) =
      bytesOf out.val ++ Calculus.Records.foldAscii ((bytesOf raw.val).drop i.val))
  · rintro ⟨acc, k⟩ ⟨hk, hkc, hinv⟩
    dsimp only at hk hkc hinv
    unfold records.fold_ascii_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < raw.val.length := by scalar_tac
      have hklm : k.val < (bytesOf raw.val).length := by simp [bytesOf, hkl]
      step as ⟨b, hb⟩
      step with records_fold_byte_spec b as ⟨fb, hfb⟩
      have hpush_ok : acc.val.length < Usize.max := by omega
      step as ⟨acc', hacc'⟩
      step as ⟨k', hk'⟩
      refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
      · rw [hacc']; simp; omega
      · have hk1 : k'.val = k.val + 1 := by scalar_tac
        have hdrop : (bytesOf raw.val).drop k.val = b.val :: (bytesOf raw.val).drop (k.val + 1) := by
          rw [List.drop_eq_getElem_cons hklm]; simp [bytesOf, ← hb]
        rw [hdrop, Calculus.Records.foldAscii, List.map_cons] at hinv
        rw [hk1, hacc', bytesOf, List.map_append, List.map_singleton, hfb,
          List.append_assoc, List.singleton_append]
        exact hinv
    · rename_i hge
      have hlen : k.val = raw.val.length := by scalar_tac
      have hnil : (bytesOf raw.val).drop k.val = [] := by
        rw [List.drop_eq_nil_iff]; simp [bytesOf, hlen]
      rw [hnil, Calculus.Records.foldAscii, List.map_nil, List.append_nil] at hinv
      simp [WP.spec_ok, hinv]
  · exact ⟨hi, hcap, rfl⟩

theorem records_fold_ascii_implements (raw : Slice U8) :
    records.fold_ascii raw ⦃ r =>
      bytesOf r.val = Calculus.Records.foldAscii (bytesOf raw.val) ⦄ := by
  have hcap : 0 + raw.val.length ≤ Usize.max := by scalar_tac
  simpa [bytesOf, alloc.vec.Vec.new] using
    records_fold_ascii_loop_spec raw (alloc.vec.Vec.new U8) 0#usize (by simp) hcap

theorem records_same_folded_loop_spec (a b : Slice U8) (i : Usize)
    (hlen : a.val.length = b.val.length) (hi : i.val ≤ a.val.length) :
    records.same_folded_loop a b i ⦃ r =>
      r = decide (Calculus.Records.foldAscii ((bytesOf a.val).drop i.val) =
        Calculus.Records.foldAscii ((bytesOf b.val).drop i.val)) ⦄ := by
  unfold records.same_folded_loop
  apply loop.spec_decr_nat (fun k : Usize => a.val.length - k.val)
    (fun k : Usize => k.val ≤ a.val.length ∧
      decide (Calculus.Records.foldAscii ((bytesOf a.val).drop k.val) =
        Calculus.Records.foldAscii ((bytesOf b.val).drop k.val)) =
      decide (Calculus.Records.foldAscii ((bytesOf a.val).drop i.val) =
        Calculus.Records.foldAscii ((bytesOf b.val).drop i.val)))
  · intro k ⟨hk, hinv⟩
    unfold records.same_folded_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < a.val.length := by scalar_tac
      have hklb : k.val < b.val.length := by omega
      step as ⟨x, hx⟩
      step with records_fold_byte_spec x as ⟨fx, hfx⟩
      step as ⟨y, hy⟩
      step with records_fold_byte_spec y as ⟨fy, hfy⟩
      have hda : (bytesOf a.val).drop k.val = x.val :: (bytesOf a.val).drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons (by simp [bytesOf, hkl])]; simp [bytesOf, ← hx]
      have hdb : (bytesOf b.val).drop k.val = y.val :: (bytesOf b.val).drop (k.val + 1) := by
        rw [List.drop_eq_getElem_cons (by simp [bytesOf, hklb])]; simp [bytesOf, ← hy]
      rw [hda, hdb] at hinv
      simp only [Calculus.Records.foldAscii, List.map_cons, ← hfx, ← hfy] at hinv
      split
      · rename_i hne
        have hne' : fx.val ≠ fy.val := by
          have : fx ≠ fy := by intro h; rw [h] at hne; simp at hne
          intro hc; apply this; scalar_tac
        simp only [List.cons.injEq, hne', false_and, decide_false] at hinv
        simp only [WP.spec_ok]
        exact hinv
      · rename_i heq
        have heq' : fx.val = fy.val := by scalar_tac
        simp only [heq', List.cons.injEq, true_and] at hinv
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have : k'.val = k.val + 1 := by scalar_tac
        rw [this]; exact hinv
    · rename_i hge
      have hlenk : k.val = a.val.length := by scalar_tac
      have hna : (bytesOf a.val).drop k.val = [] := by
        rw [List.drop_eq_nil_iff]; simp [bytesOf, hlenk]
      have hnb : (bytesOf b.val).drop k.val = [] := by
        rw [List.drop_eq_nil_iff]; simp [bytesOf, hlenk, hlen]
      rw [hna, hnb] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hi, rfl⟩

theorem records_same_folded_spec (a b : Slice U8) :
    records.same_folded a b ⦃ r =>
      r = decide (Calculus.Records.foldAscii (bytesOf a.val) =
        Calculus.Records.foldAscii (bytesOf b.val)) ⦄ := by
  unfold records.same_folded
  dsimp only
  split
  · rename_i hne
    have hnel : a.val.length ≠ b.val.length := by
      have : a.len ≠ b.len := by intro h; rw [h] at hne; simp at hne
      intro hc; apply this; scalar_tac
    have hnef : Calculus.Records.foldAscii (bytesOf a.val) ≠
        Calculus.Records.foldAscii (bytesOf b.val) := by
      intro h; apply hnel
      have := congrArg List.length h
      simpa [Calculus.Records.foldAscii, bytesOf] using this
    simp [WP.spec_ok, hnef]
  · rename_i heq
    have hlen : a.val.length = b.val.length := by scalar_tac
    simpa using records_same_folded_loop_spec a b 0#usize hlen (by simp)

theorem records_bytes_lt_loop_spec (a b : Slice U8) (i : Usize)
    (hi : i.val ≤ min a.val.length b.val.length) :
    records.bytes_lt_loop a b i ⦃ r =>
      r = Calculus.Records.bytesLt ((bytesOf a.val).drop i.val) ((bytesOf b.val).drop i.val) ⦄ := by
  unfold records.bytes_lt_loop
  apply loop.spec_decr_nat (fun k : Usize => min a.val.length b.val.length - k.val)
    (fun k : Usize => k.val ≤ min a.val.length b.val.length ∧
      Calculus.Records.bytesLt ((bytesOf a.val).drop k.val) ((bytesOf b.val).drop k.val) =
      Calculus.Records.bytesLt ((bytesOf a.val).drop i.val) ((bytesOf b.val).drop i.val))
  · intro k ⟨hk, hinv⟩
    unfold records.bytes_lt_loop.body
    dsimp only
    split
    · rename_i hlta
      have hkla : k.val < a.val.length := by scalar_tac
      split
      · rename_i hltb
        have hklb : k.val < b.val.length := by scalar_tac
        step as ⟨x, hx⟩
        step as ⟨y, hy⟩
        have hda : (bytesOf a.val).drop k.val = x.val :: (bytesOf a.val).drop (k.val + 1) := by
          rw [List.drop_eq_getElem_cons (by simp [bytesOf, hkla])]; simp [bytesOf, ← hx]
        have hdb : (bytesOf b.val).drop k.val = y.val :: (bytesOf b.val).drop (k.val + 1) := by
          rw [List.drop_eq_getElem_cons (by simp [bytesOf, hklb])]; simp [bytesOf, ← hy]
        rw [hda, hdb, Calculus.Records.bytesLt] at hinv
        split
        · rename_i hne
          have hne' : x.val ≠ y.val := by
            have : x ≠ y := by intro h; rw [h] at hne; simp at hne
            intro hc; apply this; scalar_tac
          simp only [bne_iff_ne, ne_eq, hne', not_false_eq_true, ↓reduceIte] at hinv
          have hcmp : decide (x < y) = decide (x.val < y.val) := by
            by_cases h : x.val < y.val
            · have : x < y := by scalar_tac
              simp [h, this]
            · have : ¬ x < y := by scalar_tac
              simp [h, this]
          simp [WP.spec_ok, ← hinv, hcmp]
        · rename_i heq
          have heq' : x.val = y.val := by scalar_tac
          simp only [heq', bne_self_eq_false, Bool.false_eq_true, ↓reduceIte] at hinv
          step as ⟨k', hk'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          have : k'.val = k.val + 1 := by scalar_tac
          rw [this]; exact hinv
      · rename_i hgeb
        have hkb : k.val = b.val.length := by scalar_tac
        have hda : (bytesOf a.val).drop k.val = a.val[k.val].val :: (bytesOf a.val).drop (k.val + 1) := by
          rw [List.drop_eq_getElem_cons (by simp [bytesOf, hkla])]; simp [bytesOf]
        have hdb : (bytesOf b.val).drop k.val = [] := by
          rw [List.drop_eq_nil_iff]; simp [bytesOf, hkb]
        rw [hda, hdb, Calculus.Records.bytesLt] at hinv
        have hnf : ¬ Slice.len a < Slice.len b := by scalar_tac
        simp [WP.spec_ok, ← hinv, hnf]
    · rename_i hgea
      have hka : k.val = a.val.length := by scalar_tac
      have hda : (bytesOf a.val).drop k.val = [] := by
        rw [List.drop_eq_nil_iff]; simp [bytesOf, hka]
      rw [hda] at hinv
      by_cases hltb : a.val.length < b.val.length
      · have hdb : (bytesOf b.val).drop k.val = b.val[k.val].val :: (bytesOf b.val).drop (k.val + 1) := by
          rw [List.drop_eq_getElem_cons (by simp [bytesOf]; omega)]; simp [bytesOf]
        rw [hdb, Calculus.Records.bytesLt] at hinv
        have hlt' : Slice.len a < Slice.len b := by scalar_tac
        simp [WP.spec_ok, ← hinv, hlt']
      · have hdb : (bytesOf b.val).drop k.val = [] := by
          rw [List.drop_eq_nil_iff]; simp [bytesOf]; omega
        rw [hdb, Calculus.Records.bytesLt] at hinv
        have hnf : ¬ Slice.len a < Slice.len b := by scalar_tac
        simp [WP.spec_ok, ← hinv, hnf]
  · exact ⟨hi, rfl⟩

theorem records_bytes_lt_implements (a b : Slice U8) :
    records.bytes_lt a b ⦃ r =>
      r = Calculus.Records.bytesLt (bytesOf a.val) (bytesOf b.val) ⦄ := by
  simpa using records_bytes_lt_loop_spec a b 0#usize (by simp)

theorem records_agrees_implements (path_id content_id : Slice U8) :
    records.agrees path_id content_id ⦃ r =>
      r = Calculus.Records.agrees (bytesOf path_id.val) (bytesOf content_id.val) ⦄ :=
  records_bytes_eq_spec path_id content_id

theorem records_valid_record_implements (path_has_id content_agrees is_holder : Bool) :
    records.valid_record path_has_id content_agrees is_holder ⦃ r =>
      r = Calculus.Records.validRecord path_has_id content_agrees is_holder ⦄ := by
  cases path_has_id <;> cases content_agrees <;> cases is_holder <;>
    simp [records.valid_record, Calculus.Records.validRecord, WP.spec_ok]

theorem records_holder_loop_spec (paths : Slice (alloc.vec.Vec U8)) (best i : Usize)
    (hbest : best.val < paths.val.length) (hi : i.val ≤ paths.val.length) :
    records.holder_loop paths best i ⦃ r =>
      r.val = Calculus.Records.holderLoop (bytesListOf paths.val) best.val i.val ⦄ := by
  unfold records.holder_loop
  apply loop.spec_decr_nat
    (fun x : Usize × Usize => paths.val.length - x.2.val)
    (fun x : Usize × Usize => x.1.val < paths.val.length ∧ x.2.val ≤ paths.val.length ∧
      Calculus.Records.holderLoop (bytesListOf paths.val) x.1.val x.2.val =
      Calculus.Records.holderLoop (bytesListOf paths.val) best.val i.val)
  · rintro ⟨b, k⟩ ⟨hb, hk, hinv⟩
    dsimp only at hb hk hinv
    unfold records.holder_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < paths.val.length := by scalar_tac
      have hklm : k.val < (bytesListOf paths.val).length := by simp [bytesListOf, hkl]
      step as ⟨vk, hvk⟩
      step as ⟨vb, hvb⟩
      step with records_bytes_lt_implements (alloc.vec.Vec.deref vk) (alloc.vec.Vec.deref vb) as ⟨lt, hlt_eq⟩
      rw [Calculus.Records.holderLoop] at hinv
      simp only [hklm, ↓reduceDIte] at hinv
      have hgetk : (bytesListOf paths.val)[k.val] = bytesOf vk.val := by
        simp [bytesListOf, hvk]
      have hgetb : (bytesListOf paths.val).getD b.val [] = bytesOf vb.val := by
        rw [List.getD_eq_getElem?_getD, bytesListOf, List.getElem?_map,
          List.getElem?_eq_getElem hb]; simp [hvb]
      rw [hgetk, hgetb] at hinv
      have hlt_eq' : lt = Calculus.Records.bytesLt (bytesOf vk.val) (bytesOf vb.val) := by
        simpa [alloc.vec.Vec.deref] using hlt_eq
      rw [← hlt_eq'] at hinv
      cases lt with
      | true =>
        simp only [↓reduceIte] at hinv ⊢
        step as ⟨k', hk'⟩
        refine ⟨hkl, by scalar_tac, ?_, by scalar_tac⟩
        have : k'.val = k.val + 1 := by scalar_tac
        rw [this]; exact hinv
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte] at hinv ⊢
        step as ⟨k', hk'⟩
        refine ⟨hb, by scalar_tac, ?_, by scalar_tac⟩
        have : k'.val = k.val + 1 := by scalar_tac
        rw [this]; exact hinv
    · rename_i hge
      have hlen : k.val = paths.val.length := by scalar_tac
      rw [Calculus.Records.holderLoop] at hinv
      have hnot : ¬ k.val < (bytesListOf paths.val).length := by simp [bytesListOf, hlen]
      simp only [hnot, ↓reduceDIte] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hbest, hi, rfl⟩

theorem records_holder_implements (paths : Slice (alloc.vec.Vec U8)) :
    records.holder paths ⦃ r =>
      r.map (·.val) = Calculus.Records.holder (bytesListOf paths.val) ⦄ := by
  unfold records.holder Calculus.Records.holder
  step as ⟨b, hb⟩
  have hb' : b = (bytesListOf paths.val).isEmpty := by
    apply Bool.eq_iff_iff.mpr
    simp only [hb, List.isEmpty_iff, bytesListOf, List.map_eq_nil_iff, Slice.length,
      List.length_eq_zero_iff]
  split
  · rename_i hemp
    simp [WP.spec_ok, ← hb', hemp]
  · rename_i hne
    have hpos : 0 < paths.val.length := by
      cases h : paths.val with
      | nil => simp [h] at hb; rw [hb] at hne; exact absurd rfl hne
      | cons _ _ => simp
    have hne' : (bytesListOf paths.val).isEmpty = false := by rw [← hb']; simpa using hne
    step with records_holder_loop_spec paths 0#usize 1#usize hpos (by scalar_tac) as ⟨best, hbest⟩
    simp [WP.spec_ok, hne', hbest]

/-- Whether `ids[i]` shares a case-folded key with a distinct entry at index `j ≥ start`. -/
def casePartnerFrom (ids : List (List Nat)) (i start : Nat) : Bool :=
  (List.range ids.length).any fun j =>
    decide (start ≤ j) && decide (ids.getD i [] ≠ ids.getD j []) &&
      decide (Calculus.Records.foldAscii (ids.getD i []) = Calculus.Records.foldAscii (ids.getD j []))

private theorem casePartnerFrom_step (ids : List (List Nat)) (i k : Nat) (hk : k < ids.length) :
    casePartnerFrom ids i k =
      ((decide (ids.getD i [] ≠ ids.getD k []) &&
        decide (Calculus.Records.foldAscii (ids.getD i []) = Calculus.Records.foldAscii (ids.getD k []))) ||
       casePartnerFrom ids i (k + 1)) := by
  apply Bool.eq_iff_iff.mpr
  simp only [casePartnerFrom, Bool.or_eq_true, Bool.and_eq_true, List.any_eq_true,
    List.mem_range, decide_eq_true_eq]
  constructor
  · rintro ⟨j, hj, ⟨hkj, hne⟩, hfold⟩
    by_cases hjk : j = k
    · subst hjk; exact Or.inl ⟨hne, hfold⟩
    · exact Or.inr ⟨j, hj, ⟨by omega, hne⟩, hfold⟩
  · rintro (⟨hne, hfold⟩ | ⟨j, hj, ⟨hkj, hne⟩, hfold⟩)
    · exact ⟨k, hk, ⟨Nat.le_refl _, hne⟩, hfold⟩
    · exact ⟨j, hj, ⟨by omega, hne⟩, hfold⟩

private theorem casePartnerFrom_ge (ids : List (List Nat)) (i k : Nat) (hk : ids.length ≤ k) :
    casePartnerFrom ids i k = false := by
  rw [Bool.eq_false_iff]; intro h
  simp only [casePartnerFrom, List.any_eq_true, List.mem_range, Bool.and_eq_true,
    decide_eq_true_eq] at h
  obtain ⟨j, hj, ⟨hkj, _⟩, _⟩ := h
  omega

theorem records_has_case_partner_loop_spec (ids : Slice (alloc.vec.Vec U8)) (i j : Usize)
    (hi : i.val < ids.val.length) (hj : j.val ≤ ids.val.length) :
    records.has_case_partner_loop ids i j ⦃ r =>
      r = casePartnerFrom (bytesListOf ids.val) i.val j.val ⦄ := by
  unfold records.has_case_partner_loop
  apply loop.spec_decr_nat (fun k : Usize => ids.val.length - k.val)
    (fun k : Usize => k.val ≤ ids.val.length ∧
      casePartnerFrom (bytesListOf ids.val) i.val k.val =
      casePartnerFrom (bytesListOf ids.val) i.val j.val)
  · intro k ⟨hk, hinv⟩
    unfold records.has_case_partner_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < ids.val.length := by scalar_tac
      have hklm : k.val < (bytesListOf ids.val).length := by simp [bytesListOf, hkl]
      step as ⟨vi, hvi⟩
      step as ⟨vk, hvk⟩
      step with records_bytes_eq_spec (alloc.vec.Vec.deref vi) (alloc.vec.Vec.deref vk) as ⟨beq, hbeq⟩
      have hgi : (bytesListOf ids.val).getD i.val [] = bytesOf vi.val := by
        rw [List.getD_eq_getElem?_getD, bytesListOf, List.getElem?_map,
          List.getElem?_eq_getElem hi]; simp [hvi]
      have hgk : (bytesListOf ids.val).getD k.val [] = bytesOf vk.val := by
        rw [List.getD_eq_getElem?_getD, bytesListOf, List.getElem?_map,
          List.getElem?_eq_getElem hkl]; simp [hvk]
      rw [casePartnerFrom_step _ _ _ hklm, hgi, hgk] at hinv
      have hbeq' : beq = decide (bytesOf vi.val = bytesOf vk.val) := by
        simpa [alloc.vec.Vec.deref] using hbeq
      split
      · rename_i heq
        have heqv : bytesOf vi.val = bytesOf vk.val := by
          rw [heq] at hbeq'; exact of_decide_eq_true hbeq'.symm
        simp only [heqv, ne_eq, not_true_eq_false, decide_false, Bool.false_and,
          Bool.false_or] at hinv
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        have : k'.val = k.val + 1 := by scalar_tac
        rw [this]; exact hinv
      · rename_i hne
        have hnev : bytesOf vi.val ≠ bytesOf vk.val := by
          have : beq = false := by simpa using hne
          rw [this] at hbeq'; exact of_decide_eq_false hbeq'.symm
        step with records_same_folded_spec (alloc.vec.Vec.deref vi) (alloc.vec.Vec.deref vk) as ⟨sf, hsf⟩
        have hsf' : sf = decide (Calculus.Records.foldAscii (bytesOf vi.val) =
            Calculus.Records.foldAscii (bytesOf vk.val)) := by
          simpa [alloc.vec.Vec.deref] using hsf
        simp only [hnev, ne_eq, not_false_eq_true, decide_true, Bool.true_and, ← hsf'] at hinv
        split
        · rename_i hsfT
          rw [hsfT, Bool.true_or] at hinv
          simp [WP.spec_ok, ← hinv]
        · rename_i hsfF
          have : sf = false := by simpa using hsfF
          rw [this, Bool.false_or] at hinv
          step as ⟨k', hk'⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          have : k'.val = k.val + 1 := by scalar_tac
          rw [this]; exact hinv
    · rename_i hge
      have hlen : k.val = ids.val.length := by scalar_tac
      have hcf : casePartnerFrom (bytesListOf ids.val) i.val k.val = false :=
        casePartnerFrom_ge _ _ _ (by simp [bytesListOf, hlen])
      rw [hcf] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hj, rfl⟩

theorem records_has_case_partner_spec (ids : Slice (alloc.vec.Vec U8)) (i : Usize)
    (hi : i.val < ids.val.length) :
    records.has_case_partner ids i ⦃ r =>
      r = casePartnerFrom (bytesListOf ids.val) i.val (i.val + 1) ⦄ := by
  unfold records.has_case_partner
  step as ⟨j, hj⟩
  have hjv : j.val = i.val + 1 := by scalar_tac
  rw [← hjv]
  exact records_has_case_partner_loop_spec ids i j hi (by omega)

/-- Whether any pair `(i, j)` with `start ≤ i < j` is a case defect. -/
def hasCaseDefectFrom (ids : List (List Nat)) (start : Nat) : Bool :=
  (List.range ids.length).any fun i =>
    decide (start ≤ i) && casePartnerFrom ids i (i + 1)

private theorem hasCaseDefectFrom_step (ids : List (List Nat)) (k : Nat) (hk : k < ids.length) :
    hasCaseDefectFrom ids k = (casePartnerFrom ids k (k + 1) || hasCaseDefectFrom ids (k + 1)) := by
  apply Bool.eq_iff_iff.mpr
  simp only [hasCaseDefectFrom, Bool.or_eq_true, Bool.and_eq_true, List.any_eq_true,
    List.mem_range, decide_eq_true_eq]
  constructor
  · rintro ⟨i, hi, hki, hp⟩
    by_cases hik : i = k
    · subst hik; exact Or.inl hp
    · exact Or.inr ⟨i, hi, by omega, hp⟩
  · rintro (hp | ⟨i, hi, hki, hp⟩)
    · exact ⟨k, hk, Nat.le_refl _, hp⟩
    · exact ⟨i, hi, by omega, hp⟩

private theorem hasCaseDefectFrom_zero (ids : List (List Nat)) :
    hasCaseDefectFrom ids 0 = Calculus.Records.hasCaseDefect ids := by
  apply Bool.eq_iff_iff.mpr
  simp only [hasCaseDefectFrom, casePartnerFrom, Calculus.Records.hasCaseDefect,
    List.any_eq_true, List.mem_range, Bool.and_eq_true, decide_eq_true_eq]
  constructor
  · rintro ⟨i, hi, _, j, hj, ⟨hij, hne⟩, hfold⟩
    exact ⟨i, hi, j, hj, ⟨by omega, hne⟩, hfold⟩
  · rintro ⟨i, hi, j, hj, ⟨hij, hne⟩, hfold⟩
    exact ⟨i, hi, Nat.zero_le _, j, hj, ⟨by omega, hne⟩, hfold⟩

theorem records_has_case_defect_loop_spec (ids : Slice (alloc.vec.Vec U8)) (i : Usize)
    (hi : i.val ≤ ids.val.length) :
    records.has_case_defect_loop ids i ⦃ r =>
      r = hasCaseDefectFrom (bytesListOf ids.val) i.val ⦄ := by
  unfold records.has_case_defect_loop
  apply loop.spec_decr_nat (fun k : Usize => ids.val.length - k.val)
    (fun k : Usize => k.val ≤ ids.val.length ∧
      hasCaseDefectFrom (bytesListOf ids.val) k.val =
      hasCaseDefectFrom (bytesListOf ids.val) i.val)
  · intro k ⟨hk, hinv⟩
    unfold records.has_case_defect_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < ids.val.length := by scalar_tac
      have hklm : k.val < (bytesListOf ids.val).length := by simp [bytesListOf, hkl]
      step with records_has_case_partner_spec ids k hkl as ⟨p, hp⟩
      rw [hasCaseDefectFrom_step _ _ hklm, ← hp] at hinv
      split
      · rename_i hpT
        rw [hpT, Bool.true_or] at hinv
        simp [WP.spec_ok, ← hinv]
      · rename_i hpF
        have : p = false := by simpa using hpF
        rw [this, Bool.false_or] at hinv
        step as ⟨k', hk'⟩
        have hk1 : k'.val = k.val + 1 := by omega
        refine ⟨by omega, ?_, by omega⟩
        rw [hk1]; exact hinv
    · rename_i hge
      have hlen : k.val = ids.val.length := by scalar_tac
      have hhf : hasCaseDefectFrom (bytesListOf ids.val) k.val = false := by
        rw [Bool.eq_false_iff]; intro h
        simp only [hasCaseDefectFrom, List.any_eq_true, List.mem_range, Bool.and_eq_true,
          decide_eq_true_eq] at h
        obtain ⟨x, hx, hkx, _⟩ := h
        simp only [bytesListOf, List.length_map] at hx; omega
      rw [hhf] at hinv
      simp [WP.spec_ok, ← hinv]
  · exact ⟨hi, rfl⟩

theorem records_has_case_defect_implements (ids : Slice (alloc.vec.Vec U8)) :
    records.has_case_defect ids ⦃ r =>
      r = Calculus.Records.hasCaseDefect (bytesListOf ids.val) ⦄ := by
  rw [← hasCaseDefectFrom_zero]
  exact records_has_case_defect_loop_spec ids 0#usize (by simp)

end Writfold.Core.Conform
