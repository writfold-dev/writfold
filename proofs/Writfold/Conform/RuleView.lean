import Extracted.WritfoldCore.Rule.View
import Extracted.WritfoldCore.Rule.View.Types
import Writfold.Conform.RuleBase

/-!
# Conformance for `writfold_core::rule::view` (#1757)

Links the three-valued file-reader kernels (`of_bool`, `alias_t`, `res_t`,
`live_t`, `or_t`, `file_bin_t`, `field_bin_t`, `un_t`) to `Calculus.Rule.Reader`.
-/

namespace Writfold.Core.Conform

open Aeneas Aeneas.Std Result writfold_core

/-- Project a `Calculus.Rule.Slot` to its `rule.view.ViewSlot` tag. -/
def viewSlotOf {α : Type} : Calculus.Rule.Slot α → rule.view.ViewSlot
  | .absent => .Absent
  | .unread => .Unread
  | .read _ => .Read

/-- Project a `Calculus.Rule.Slot Body` to its `valid` flag (`false` if not read). -/
def slotValid : Calculus.Rule.Slot Calculus.Rule.Body → Bool
  | .read b => b.valid
  | _ => false

/-- Project a `Calculus.Rule.Slot Bool` to its `live` flag (`false` if not read). -/
def slotLive : Calculus.Rule.Slot Bool → Bool
  | .read l => l
  | _ => false

/-- Project a `Calculus.Rule.Slot Body` to its `un p` flag (`false` if not read). -/
def slotUn (p : Nat) : Calculus.Rule.Slot Calculus.Rule.Body → Bool
  | .read b => b.un p
  | _ => false

theorem rule_view_of_bool_implements (b : Bool) :
    rule.view.of_bool b ⦃ r => ruleFactOf r = Calculus.Rule.ofBool b ⦄ := by
  cases b <;> simp [rule.view.of_bool, WP.spec_ok, ruleFactOf, Calculus.Rule.ofBool]

theorem rule_view_alias_t_implements
    (al : (Nat → Calculus.Rule.Slot Calculus.Rule.Body) → Nat → Nat → Bool)
    (f : Calculus.Rule.Files) (t a : Nat) :
    rule.view.alias_t f.settled (al f.slot t a) ⦃ r =>
      ruleFactOf r = Calculus.Rule.aliasT al f t a ⦄ := by
  unfold rule.view.alias_t Calculus.Rule.aliasT
  cases hs : f.settled with
  | false => simp [WP.spec_ok, ruleFactOf]
  | true =>
    simp only [↓reduceIte]
    exact rule_view_of_bool_implements (al f.slot t a)

theorem rule_view_res_t_implements
    (al : (Nat → Calculus.Rule.Slot Calculus.Rule.Body) → Nat → Nat → Bool)
    (f : Calculus.Rule.Files) (t a : Nat) :
    rule.view.res_t (viewSlotOf (f.slot t)) (slotValid (f.slot t)) (decide (t = a))
      f.settled (al f.slot t a) ⦃ r =>
        ruleFactOf r = Calculus.Rule.resT al f t a ⦄ := by
  unfold rule.view.res_t Calculus.Rule.resT
  cases hslot : f.slot t with
  | absent =>
    simp only [viewSlotOf, slotValid]
    exact rule_view_alias_t_implements al f t a
  | unread =>
    simp [viewSlotOf, WP.spec_ok, ruleFactOf]
  | read b =>
    simp only [viewSlotOf, slotValid]
    by_cases hv : b.valid = true
    · simp only [hv, ↓reduceIte]
      have heq : (t == a) = decide (t = a) := by
        by_cases h : t = a <;> simp [h]
      rw [heq]
      exact rule_view_of_bool_implements (decide (t = a))
    · simp only [hv, ↓reduceIte]
      exact rule_view_alias_t_implements al f t a

theorem rule_view_live_t_implements (f : Calculus.Rule.Files) (q s d : Nat) :
    rule.view.live_t (viewSlotOf (f.link q s d)) (slotLive (f.link q s d)) f.linksWhole ⦃ r =>
      ruleFactOf r = Calculus.Rule.liveT f q s d ⦄ := by
  unfold rule.view.live_t Calculus.Rule.liveT
  cases hl : f.link q s d with
  | absent =>
    simp only [viewSlotOf]
    cases f.linksWhole <;> simp [WP.spec_ok, ruleFactOf]
  | unread =>
    simp [viewSlotOf, WP.spec_ok, ruleFactOf]
  | read l =>
    simp only [viewSlotOf, slotLive]
    exact rule_view_of_bool_implements l

theorem rule_view_or_t_implements (a b : guard.Fact) :
    rule.view.or_t a b ⦃ r =>
      ruleFactOf r = Calculus.Rule.orT (ruleFactOf a) (ruleFactOf b) ⦄ := by
  cases a <;> cases b <;>
    simp [rule.view.or_t, rule.not_t, rule.and_t, WP.spec_ok, ruleFactOf,
      Calculus.Rule.orT, Calculus.Tri.not, Calculus.Tri.and]

/-- Meaning of a single `FileLinkTerm` in `Calculus.Tri`. -/
def fileLinkTermTri (t : rule.view.FileLinkTerm) : Calculus.Tri :=
  if t.same_rel then
    ((ruleFactOf t.live).and (ruleFactOf t.src_match)).and (ruleFactOf t.dst_match)
  else .no

theorem rule_view_file_bin_t_loop_spec (linksWhole : Bool)
    (terms : Slice rule.view.FileLinkTerm) (allNo : Bool) (i : Usize)
    (hi : i.val ≤ terms.val.length)
    (hnoYes : ∀ j (hj : j < i.val) (hj' : j < terms.val.length),
      fileLinkTermTri terms.val[j] ≠ .yes)
    (hall : allNo = true ↔
      ∀ j (hj : j < i.val) (hj' : j < terms.val.length),
        fileLinkTermTri terms.val[j] = .no) :
    rule.view.file_bin_t_loop linksWhole terms allNo i ⦃ r =>
      ruleFactOf r = Calculus.Rule.someT linksWhole (terms.val.map fileLinkTermTri) ⦄ := by
  unfold rule.view.file_bin_t_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => terms.val.length - x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ terms.val.length ∧
      (∀ j (hj : j < x.2.val) (hj' : j < terms.val.length),
        fileLinkTermTri terms.val[j] ≠ .yes) ∧
      (x.1 = true ↔
        ∀ j (hj : j < x.2.val) (hj' : j < terms.val.length),
          fileLinkTermTri terms.val[j] = .no))
  · rintro ⟨an, k⟩ ⟨hk, hny, han⟩
    dsimp only at hk hny han
    unfold rule.view.file_bin_t_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < terms.val.length := by scalar_tac
      step as ⟨t, ht⟩
      have hterm :
          (if t.same_rel = true then do
              let f ← rule.and_t t.live t.src_match
              rule.and_t f t.dst_match
            else ok guard.Fact.Unmet) ⦃ v =>
              ruleFactOf v = fileLinkTermTri terms.val[k.val] ⦄ := by
        rw [← ht]
        unfold fileLinkTermTri
        cases hs : t.same_rel with
        | false => simp [WP.spec_ok, ruleFactOf]
        | true =>
          simp only [↓reduceIte]
          step with rule_and_t_implements t.live t.src_match as ⟨f1, hf1⟩
          step with rule_and_t_implements f1 t.dst_match as ⟨f2, hf2⟩
          simp [WP.spec_ok, hf2, hf1]
      step with hterm as ⟨v, hv⟩
      cases v with
      | Met =>
        simp only [WP.spec_ok, ruleFactOf]
        symm
        apply Calculus.Rule.someT_yes.mpr
        have htr : fileLinkTermTri terms.val[k.val] = .yes := by
          simpa [ruleFactOf] using hv.symm
        exact List.mem_map.mpr ⟨terms.val[k.val], List.getElem_mem hkl, htr⟩
      | Unmet =>
        step as ⟨k', hk'⟩
        have htr : fileLinkTermTri terms.val[k.val] = .no := by
          simpa [ruleFactOf] using hv.symm
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hny j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [htr]; intro h; cases h
        · rw [han]
          constructor
          · intro h j hj hj'
            by_cases hjk : j < k.val
            · exact h j hjk hj'
            · have : j = k.val := by scalar_tac
              subst this; exact htr
          · intro h j hj hj'
            exact h j (by omega) hj'
      | Unknown =>
        step as ⟨k', hk'⟩
        have htr : fileLinkTermTri terms.val[k.val] = .unknown := by
          simpa [ruleFactOf] using hv.symm
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hny j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [htr]; intro h; cases h
        · simp only [Bool.false_eq_true, false_iff]
          intro h
          have := h k.val (by scalar_tac) hkl
          rw [htr] at this; cases this
    · rename_i hge
      have hlen : k.val = terms.val.length := by scalar_tac
      have hno : Calculus.Tri.yes ∉ terms.val.map fileLinkTermTri := by
        intro hm
        obtain ⟨t, ht, hrt⟩ := List.mem_map.mp hm
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem ht
        exact hny j (by omega) hj hrt
      cases linksWhole with
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf,
          Calculus.Rule.someT, hno, Bool.false_and]
      | true =>
        cases an with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, ruleFactOf]
          symm
          apply Calculus.Rule.someT_no_intro
          intro x hx
          obtain ⟨t, ht, rfl⟩ := List.mem_map.mp hx
          obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem ht
          exact han.mp rfl j (by omega) hj
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf,
            Calculus.Rule.someT, hno, Bool.true_and]
          cases ha : (terms.val.map fileLinkTermTri).all (· == .no) with
          | false => rfl
          | true =>
            exfalso
            have halln : ∀ j (hj : j < k.val) (hj' : j < terms.val.length),
                fileLinkTermTri terms.val[j] = .no := by
              intro j _ hj'
              have h1 := List.all_eq_true.mp ha (fileLinkTermTri terms.val[j])
                (List.mem_map.mpr ⟨terms.val[j], List.getElem_mem hj', rfl⟩)
              simpa using h1
            have := han.mpr halln
            cases this
  · exact ⟨hi, hnoYes, hall⟩

theorem rule_view_file_bin_t_implements
    (al : (Nat → Calculus.Rule.Slot Calculus.Rule.Body) → Nat → Nat → Bool)
    (f : Calculus.Rule.Files) (q a b : Nat)
    (terms : Slice rule.view.FileLinkTerm)
    (hmap : terms.val.map fileLinkTermTri =
      f.links.map fun l =>
        if l.1 = q then
          ((Calculus.Rule.liveT f q l.2.1 l.2.2).and
            (Calculus.Rule.resT al f l.2.1 a)).and
            (Calculus.Rule.resT al f l.2.2 b)
        else .no) :
    rule.view.file_bin_t f.linksWhole terms ⦃ r =>
      ruleFactOf r = Calculus.Rule.fileBinT al f q a b ⦄ := by
  unfold rule.view.file_bin_t Calculus.Rule.fileBinT
  rw [← hmap]
  exact rule_view_file_bin_t_loop_spec f.linksWhole terms true 0#usize (by simp)
    (by intro j hj; simp at hj) (by simp)

/-- Meaning of a single `FieldRefTerm` in `Calculus.Tri`. -/
def fieldRefTermTri (r : rule.view.FieldRefTerm) : Calculus.Tri :=
  if r.same_rel then ruleFactOf r.dst_match else .no

theorem rule_view_field_bin_t_loop_spec
    (refs : Slice rule.view.FieldRefTerm) (allNo : Bool) (i : Usize)
    (hi : i.val ≤ refs.val.length)
    (hnoYes : ∀ j (hj : j < i.val) (hj' : j < refs.val.length),
      fieldRefTermTri refs.val[j] ≠ .yes)
    (hall : allNo = true ↔
      ∀ j (hj : j < i.val) (hj' : j < refs.val.length),
        fieldRefTermTri refs.val[j] = .no) :
    rule.view.field_bin_t_loop refs allNo i ⦃ r =>
      ruleFactOf r = Calculus.Rule.someT true (refs.val.map fieldRefTermTri) ⦄ := by
  unfold rule.view.field_bin_t_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => refs.val.length - x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ refs.val.length ∧
      (∀ j (hj : j < x.2.val) (hj' : j < refs.val.length),
        fieldRefTermTri refs.val[j] ≠ .yes) ∧
      (x.1 = true ↔
        ∀ j (hj : j < x.2.val) (hj' : j < refs.val.length),
          fieldRefTermTri refs.val[j] = .no))
  · rintro ⟨an, k⟩ ⟨hk, hny, han⟩
    dsimp only at hk hny han
    unfold rule.view.field_bin_t_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < refs.val.length := by scalar_tac
      step as ⟨t, ht⟩
      have hterm :
          (if t.same_rel = true then ok t.dst_match else ok guard.Fact.Unmet) ⦃ v =>
            ruleFactOf v = fieldRefTermTri refs.val[k.val] ⦄ := by
        rw [← ht]
        unfold fieldRefTermTri
        cases t.same_rel <;> simp [WP.spec_ok, ruleFactOf]
      step with hterm as ⟨v, hv⟩
      cases v with
      | Met =>
        simp only [WP.spec_ok, ruleFactOf]
        symm
        apply Calculus.Rule.someT_yes.mpr
        have htr : fieldRefTermTri refs.val[k.val] = .yes := by
          simpa [ruleFactOf] using hv.symm
        exact List.mem_map.mpr ⟨refs.val[k.val], List.getElem_mem hkl, htr⟩
      | Unmet =>
        step as ⟨k', hk'⟩
        have htr : fieldRefTermTri refs.val[k.val] = .no := by
          simpa [ruleFactOf] using hv.symm
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hny j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [htr]; intro h; cases h
        · rw [han]
          constructor
          · intro h j hj hj'
            by_cases hjk : j < k.val
            · exact h j hjk hj'
            · have : j = k.val := by scalar_tac
              subst this; exact htr
          · intro h j hj hj'
            exact h j (by omega) hj'
      | Unknown =>
        step as ⟨k', hk'⟩
        have htr : fieldRefTermTri refs.val[k.val] = .unknown := by
          simpa [ruleFactOf] using hv.symm
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · intro j hj hj'
          by_cases hjk : j < k.val
          · exact hny j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [htr]; intro h; cases h
        · simp only [Bool.false_eq_true, false_iff]
          intro h
          have := h k.val (by scalar_tac) hkl
          rw [htr] at this; cases this
    · rename_i hge
      have hlen : k.val = refs.val.length := by scalar_tac
      have hno : Calculus.Tri.yes ∉ refs.val.map fieldRefTermTri := by
        intro hm
        obtain ⟨t, ht, hrt⟩ := List.mem_map.mp hm
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem ht
        exact hny j (by omega) hj hrt
      cases an with
      | true =>
        simp only [↓reduceIte, WP.spec_ok, ruleFactOf]
        symm
        apply Calculus.Rule.someT_no_intro
        intro x hx
        obtain ⟨t, ht, rfl⟩ := List.mem_map.mp hx
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem ht
        exact han.mp rfl j (by omega) hj
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, ruleFactOf,
          Calculus.Rule.someT, hno, Bool.true_and]
        cases ha : (refs.val.map fieldRefTermTri).all (· == .no) with
        | false => rfl
        | true =>
          exfalso
          have halln : ∀ j (hj : j < k.val) (hj' : j < refs.val.length),
              fieldRefTermTri refs.val[j] = .no := by
            intro j _ hj'
            have h1 := List.all_eq_true.mp ha (fieldRefTermTri refs.val[j])
              (List.mem_map.mpr ⟨refs.val[j], List.getElem_mem hj', rfl⟩)
            simpa using h1
          have := han.mpr halln
          cases this
  · exact ⟨hi, hnoYes, hall⟩

theorem rule_view_field_bin_t_implements
    (al : (Nat → Calculus.Rule.Slot Calculus.Rule.Body) → Nat → Nat → Bool)
    (f : Calculus.Rule.Files) (q a b : Nat)
    (refs : Slice rule.view.FieldRefTerm)
    (hmap : ∀ body, f.slot a = .read body →
      refs.val.map fieldRefTermTri =
        body.refs.map fun r => if r.1 = q then Calculus.Rule.resT al f r.2 b else .no) :
    rule.view.field_bin_t (viewSlotOf (f.slot a)) (slotValid (f.slot a)) f.settled refs ⦃ r =>
      ruleFactOf r = Calculus.Rule.fieldBinT al f q a b ⦄ := by
  unfold rule.view.field_bin_t Calculus.Rule.fieldBinT
  cases hslot : f.slot a with
  | absent =>
    simp only [viewSlotOf]
    cases f.settled <;> simp [WP.spec_ok, ruleFactOf]
  | unread =>
    simp [viewSlotOf, WP.spec_ok, ruleFactOf]
  | read body =>
    simp only [viewSlotOf, slotValid]
    by_cases hv : body.valid = true
    · simp only [hv, ↓reduceIte]
      rw [← hmap body hslot]
      exact rule_view_field_bin_t_loop_spec refs true 0#usize (by simp)
        (by intro j hj; simp at hj) (by simp)
    · simp [hv, WP.spec_ok, ruleFactOf]

theorem rule_view_un_t_implements (f : Calculus.Rule.Files) (p n : Nat) :
    rule.view.un_t (viewSlotOf (f.slot n)) (slotValid (f.slot n))
      (p == Calculus.Rule.isRecord) (slotUn p (f.slot n)) f.settled ⦃ r =>
        ruleFactOf r = Calculus.Rule.unT f p n ⦄ := by
  unfold rule.view.un_t Calculus.Rule.unT
  cases hslot : f.slot n with
  | absent =>
    simp only [viewSlotOf]
    cases f.settled <;> simp [WP.spec_ok, ruleFactOf]
  | unread =>
    simp [viewSlotOf, WP.spec_ok, ruleFactOf]
  | read b =>
    simp only [viewSlotOf, slotValid, slotUn]
    by_cases hv : b.valid = true <;> by_cases hp : (p == Calculus.Rule.isRecord) = true <;>
      by_cases hu : b.un p = true <;>
      simp [hv, hp, hu, rule.view.of_bool, WP.spec_ok, ruleFactOf, Calculus.Rule.ofBool]

end Writfold.Core.Conform
