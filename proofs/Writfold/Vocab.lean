import Extracted.WritfoldCore.Vocab
import Extracted.WritfoldCore.Vocab.Value
import Extracted.WritfoldCore.Guard.Types
import Extracted.WritfoldCore.Vocab.Types
import Writfold.Account

/-!
# Law V as kernels (#275)

`placed_spec`, `all_spec`, `admits_spec`, `conforms_spec`: each kernel is
its table. From them: `free_only_when_undeclared` (a place reads free only
when no declaration speaks of it), `misfit_never_admitted`,
`untyped_never_admitted`, `empty_never_conforms`.
-/

open Aeneas Aeneas.Std Result
open writfold_core

deriving instance DecidableEq for writfold_core.vocab.Fit
deriving instance DecidableEq for writfold_core.guard.Fact

namespace Writfold.Core.Vocab

/-- The table of `placed`. -/
def placedOf : guard.Fact → guard.Fact → vocab.Fit
  | .Unmet, _ => .Free
  | .Unknown, _ => .Untyped
  | .Met, .Met => .Fits
  | .Met, .Unmet => .Misfit
  | .Met, .Unknown => .Untyped

theorem placed_spec (d l : guard.Fact) : vocab.placed d l ⦃ r => r = placedOf d l ⦄ := by
  unfold vocab.placed
  cases d <;> cases l <;> simp [placedOf]

/-- A place reads free only when no declaration speaks of it. -/
theorem free_only_when_undeclared (d l : guard.Fact) :
    vocab.placed d l ⦃ r => r = .Free → d = .Unmet ⦄ := by
  apply WP.spec_mono (placed_spec d l)
  intro r hr; subst hr
  cases d <;> cases l <;> simp [placedOf]

def rankN : vocab.Fit → Nat
  | .Free => 0
  | .Fits => 1
  | .Misfit => 3
  | .Untyped => 2

theorem rank_spec (f : vocab.Fit) : vocab.rank f ⦃ r => r.val = rankN f ⦄ := by
  unfold vocab.rank
  cases f <;> simp [rankN]

theorem rankN_inj {a b : vocab.Fit} (h : rankN a = rankN b) : a = b := by
  cases a <;> cases b <;> simp_all [rankN]

theorem absent_loop_spec (xs : Slice vocab.Fit) (w : vocab.Fit) (i : Usize)
    (hi : i.val ≤ xs.val.length)
    (hprefix : ∀ j (hj : j < i.val) (hj' : j < xs.val.length), xs.val[j] ≠ w) :
    vocab.absent_loop xs w i ⦃ b => b = true ↔ w ∉ xs.val ⦄ := by
  unfold vocab.absent_loop
  apply loop.spec_decr_nat (fun i : Usize => xs.val.length - i.val)
    (fun i : Usize => i.val ≤ xs.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < xs.val.length), xs.val[j] ≠ w)
  · intro i ⟨hi, hprefix⟩
    unfold vocab.absent_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ x, hx ⟩
      step with rank_spec as ⟨ a, ha ⟩
      step with rank_spec as ⟨ b, hb ⟩
      split
      · rename_i heq
        simp only [WP.spec_ok, Bool.false_eq_true, false_iff, not_not]
        have : x = w := rankN_inj (by rw [← ha, ← hb, heq])
        rw [← this, hx]; exact List.getElem_mem _
      · rename_i hne
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hji : j < i.val
        · exact hprefix j hji hj'
        · have : j = i.val := by scalar_tac
          subst this
          rw [← hx]
          intro hxw
          apply hne
          apply UScalar.eq_of_val_eq
          rw [ha, hb, hxw]
    · rename_i hge
      simp only [WP.spec_ok, true_iff]
      intro he
      obtain ⟨j, hj, hjw⟩ := List.getElem_of_mem he
      exact hprefix j (by scalar_tac) hj hjw
  · exact ⟨hi, hprefix⟩

theorem absent_spec (xs : Slice vocab.Fit) (w : vocab.Fit) :
    vocab.absent xs w ⦃ b => b = true ↔ w ∉ xs.val ⦄ := by
  unfold vocab.absent
  exact absent_loop_spec xs w 0#usize (by simp) (by intro j hj; simp at hj)

/-- The table of `all`. -/
def allOf (ps : List vocab.Fit) : vocab.Fit :=
  if .Misfit ∈ ps then .Misfit
  else if .Untyped ∈ ps then .Untyped
  else if .Fits ∈ ps then .Fits
  else .Free

theorem all_spec (ps : Slice vocab.Fit) : vocab.all ps ⦃ r => r = allOf ps.val ⦄ := by
  unfold vocab.all
  step with absent_spec as ⟨ b, hb ⟩
  split
  · rename_i h1
    have hm : vocab.Fit.Misfit ∉ ps.val := hb.mp h1
    step with absent_spec as ⟨ b1, hb1 ⟩
    split
    · rename_i h2
      have hu : vocab.Fit.Untyped ∉ ps.val := hb1.mp h2
      step with absent_spec as ⟨ b2, hb2 ⟩
      split
      · rename_i h3
        simp [allOf, hm, hu, hb2.mp h3]
      · rename_i h3
        have hf : vocab.Fit.Fits ∈ ps.val := by
          by_contra hc; exact h3 (hb2.mpr hc)
        simp [allOf, hm, hu, hf]
    · rename_i h2
      have hu : vocab.Fit.Untyped ∈ ps.val := by
        by_contra hc; exact h2 (hb1.mpr hc)
      simp [allOf, hm, hu]
  · rename_i h1
    have hm : vocab.Fit.Misfit ∈ ps.val := by
      by_contra hc; exact h1 (hb.mpr hc)
    simp [allOf, hm]

/-- The table of `admits`. -/
def admitsOf : vocab.Fit → Bool
  | .Free => true
  | .Fits => true
  | _ => false

theorem admits_spec (f : vocab.Fit) : vocab.admits f ⦃ b => b = admitsOf f ⦄ := by
  unfold vocab.admits
  cases f <;> simp [admitsOf]

theorem misfit_never_admitted : vocab.admits .Misfit ⦃ b => b = false ⦄ := by
  unfold vocab.admits; simp

theorem untyped_never_admitted : vocab.admits .Untyped ⦃ b => b = false ⦄ := by
  unfold vocab.admits; simp

/-- The table of `conforms`. -/
def conformsOf (f m u : Nat) : guard.Fact :=
  if m > 0 then .Unmet else if u > 0 then .Unknown else if f = 0 then .Unknown else .Met

theorem conforms_spec (f m u : Usize) :
    vocab.conforms f m u ⦃ r => r = conformsOf f.val m.val u.val ⦄ := by
  unfold vocab.conforms conformsOf
  by_cases h1 : m.val > 0
  · have : m > 0#usize := by scalar_tac
    simp [this, h1]
  · have hm : ¬ m > 0#usize := by scalar_tac
    by_cases h2 : u.val > 0
    · have : u > 0#usize := by scalar_tac
      simp [hm, h1, this, h2]
    · have hu : ¬ u > 0#usize := by scalar_tac
      by_cases h3 : f.val = 0
      · have : f = 0#usize := by scalar_tac
        simp [hm, h1, hu, h2, this, h3]
      · have : f ≠ 0#usize := by intro hf; apply h3; rw [hf]; rfl
        simp [hm, h1, hu, h2, this, h3]

/-- Nothing judged never conforms. -/
theorem empty_never_conforms :
    vocab.conforms 0#usize 0#usize 0#usize ⦃ r => r ≠ .Met ⦄ := by
  unfold vocab.conforms; simp

/-! ## #292, #298: a chain, a typed value, a namespace -/

/-- A kind's parent; an index outside the kinds is an unread kind. -/
def upAt (ups : List vocab.Up) (i : Nat) : vocab.Up := ups.getD i .Unread

/-- Whether a kind is listed; one past the end of `listed` is not. -/
def listedAt (l : List Bool) (i : Nat) : Bool := l.getD i false

/-- `is_a` as a table: the fuel left, the kind at, and whether a listed
kind was seen on the way. -/
def isAFrom (ups : List vocab.Up) (l : List Bool) : Nat → Nat → Bool → guard.Fact
  | 0, a, found => Account.searchF false (found || listedAt l a)
  | n + 1, a, found =>
    match upAt ups a with
    | .Root => Account.searchF true (found || listedAt l a)
    | .Unread => Account.searchF false (found || listedAt l a)
    | .Parent p => isAFrom ups l n p (found || listedAt l a)

theorem is_a_loop_spec (up : Slice vocab.Up) (listed : Slice Bool) (a fuel : Usize) (found : Bool) :
    vocab.is_a_loop up listed a fuel found ⦃ r =>
      r = isAFrom up.val listed.val fuel.val a.val found ⦄ := by
  unfold vocab.is_a_loop
  apply loop.spec_decr_nat (fun x : Usize × Usize × Bool => x.2.1.val)
    (fun x : Usize × Usize × Bool =>
      isAFrom up.val listed.val x.2.1.val x.1.val x.2.2 =
        isAFrom up.val listed.val fuel.val a.val found)
  · rintro ⟨a1, f1, fd1⟩ hinv
    dsimp only at hinv ⊢
    unfold vocab.is_a_loop.body
    dsimp only
    have hL : (Slice.len listed).val = listed.val.length := by simp
    have hU : (Slice.len up).val = up.val.length := by simp
    have hf : (if a1 < Slice.len listed then
          (do let b ← Slice.index_usize listed a1; if b then ok true else ok fd1)
        else ok fd1 : Result Bool) ⦃ r => r = (fd1 || listedAt listed.val a1.val) ⦄ := by
      by_cases hl : a1 < Slice.len listed
      · have hl' : a1.val < listed.val.length := by scalar_tac
        rw [if_pos hl]
        step as ⟨b, hb⟩
        simp only [listedAt, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hl', Option.getD_some]
        rw [← hb]
        cases b <;> simp
      · have hl' : ¬ a1.val < listed.val.length := by scalar_tac
        rw [if_neg hl]
        simp only [WP.spec_ok]
        simp [listedAt, List.getD_eq_getElem?_getD, List.getElem?_eq_none (by omega : listed.val.length ≤ a1.val)]
    step with hf as ⟨found1, hf1⟩
    subst hf1
    rw [← hinv]
    obtain ⟨n, hn⟩ : ∃ n, f1.val = n := ⟨_, rfl⟩
    split
    · rename_i h0
      have h0' : f1.val = 0 := by scalar_tac
      step with Core.Account.search_spec as ⟨ f, hf ⟩
      simp [h0', isAFrom, hf, Core.Account.searchF]
    · rename_i h0
      have h0' : f1.val ≠ 0 := by scalar_tac
      obtain ⟨m, hm⟩ : ∃ m, f1.val = m + 1 := ⟨f1.val - 1, by omega⟩
      split
      · rename_i hge
        have hge' : up.val.length ≤ a1.val := by scalar_tac
        step with Core.Account.search_spec as ⟨ f, hf ⟩
        simp [hm, isAFrom, upAt, hf, List.getD_eq_getElem?_getD,
          List.getElem?_eq_none hge']
      · rename_i hlt
        have hlt' : a1.val < up.val.length := by scalar_tac
        step as ⟨ st, hst ⟩
        have hup : upAt up.val a1.val = st := by
          simp [upAt, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hlt', hst]
        cases st with
        | Root =>
          step with Core.Account.search_spec as ⟨ f, hf ⟩
          simp [hm, isAFrom, hup, hf]
        | Unread =>
          step with Core.Account.search_spec as ⟨ f, hf ⟩
          simp [hm, isAFrom, hup, hf]
        | Parent p =>
          step as ⟨ fuel1, hfuel1 ⟩
          have : fuel1.val = m := by scalar_tac
          simp [hm, isAFrom, hup, this]
  · rfl

theorem is_a_spec (up : Slice vocab.Up) (listed : Slice Bool) (kind : Usize) :
    vocab.is_a up listed kind ⦃ r => r = isAFrom up.val listed.val up.val.length kind.val false ⦄ := by
  unfold vocab.is_a
  step with is_a_loop_spec as ⟨ r, hr ⟩
  simpa using hr

/-- `within`: each bound that is there holds; a missing one is open. -/
def inRangeOf (lo hi : Option Std.I64) (i : Std.I64) : Bool :=
  (match lo with | none => true | some l => decide (l.val ≤ i.val)) &&
  (match hi with | none => true | some h => decide (i.val ≤ h.val))

theorem within_spec (lo hi : Option Std.I64) (i : Std.I64) :
    vocab.within lo hi i ⦃ b => b = inRangeOf lo hi i ⦄ := by
  unfold vocab.within inRangeOf
  cases lo <;> cases hi <;> simp [IScalar.le_equiv]
  all_goals (split <;> simp_all [WP.spec_ok])

/-- The table of `typed`. -/
def typedOf : vocab.Shape → vocab.Seen → Bool → guard.Fact
  | _, .Unread, _ => .Unknown
  | .Text, .Text, _ => .Met
  | .Int lo hi, .Int i, _ => if inRangeOf lo hi i then .Met else .Unmet
  | .Bool, .Bool, _ => .Met
  | .OneOf, .Text, a => if a then .Met else .Unmet
  | _, _, _ => .Unmet

theorem typed_spec (s : vocab.Shape) (v : vocab.Seen) (a : Bool) :
    vocab.typed s v a ⦃ r => r = typedOf s v a ⦄ := by
  unfold vocab.typed
  cases v <;> cases s <;> simp [typedOf]
  all_goals (try step with within_spec as ⟨ b, hb ⟩)
  all_goals (split <;> simp_all [WP.spec_ok])

/-- An unread value is never told. -/
theorem unread_value_unknown (s : vocab.Shape) (a : Bool) :
    vocab.typed s .Unread a ⦃ r => r = .Unknown ⦄ := by
  unfold vocab.typed; simp

/-- The table of `scoped`. -/
def scopedOf (own root : Nat) : vocab.Scope :=
  if own = 1 then .Own else if own > 1 then .Ambiguous
  else if root = 1 then .Root else if root > 1 then .Ambiguous else .Missing

theorem scoped_spec (own root : Usize) :
    vocab.scoped own root ⦃ r => r = scopedOf own.val root.val ⦄ := by
  unfold vocab.scoped scopedOf
  split
  · rename_i h; simp [UScalar.val_eq_of_eq h]
  · rename_i h1
    have h1' : own.val ≠ 1 := fun e => h1 (UScalar.eq_of_val_eq (by simpa using e))
    split
    · rename_i h2
      have : own.val > 1 := by scalar_tac
      simp [h1', this]
    · rename_i h2
      have h2' : ¬ own.val > 1 := by scalar_tac
      split
      · rename_i h3; simp [h1', h2', UScalar.val_eq_of_eq h3]
      · rename_i h3
        have h3' : root.val ≠ 1 := fun e => h3 (UScalar.eq_of_val_eq (by simpa using e))
        split
        · rename_i h4
          have : root.val > 1 := by scalar_tac
          simp [h1', h2', h3', this]
        · rename_i h4
          have h4' : ¬ root.val > 1 := by scalar_tac
          simp [h1', h2', h3', h4']

/-- The table of `link_end` (#343). -/
def linkEndOf (id : Bool) (named : Nat) : vocab.End :=
  if id then .Id else if named = 1 then .Name else if named > 1 then .Ambiguous else .Missing

theorem link_end_spec (id : Bool) (named : Usize) :
    vocab.link_end id named ⦃ r => r = linkEndOf id named.val ⦄ := by
  unfold vocab.link_end linkEndOf
  cases id
  · simp only [Bool.false_eq_true, ite_false]
    split
    · rename_i h; simp [UScalar.val_eq_of_eq h]
    · rename_i h1
      have h1' : named.val ≠ 1 := fun e => h1 (UScalar.eq_of_val_eq (by simpa using e))
      split
      · rename_i h2
        have : named.val > 1 := by scalar_tac
        simp [h1', this]
      · rename_i h2
        have h2' : ¬ named.val > 1 := by scalar_tac
        simp [h1', h2']
  · simp

/-- An ID decides alone, whatever other names say. -/
theorem id_decides (named : Usize) : vocab.link_end true named ⦃ r => r = .Id ⦄ := by
  unfold vocab.link_end; simp

/-- The table of `link_end_told` (#1789). -/
def linkEndToldOf (claimed whole id : Bool) (named : Nat) : vocab.End :=
  if claimed then .Ambiguous
  else if id then .Id
  else if whole then linkEndOf false named
  else .Ambiguous

theorem link_end_told_spec (claimed whole id : Bool) (named : Usize) :
    vocab.link_end_told claimed whole id named ⦃ r =>
      r = linkEndToldOf claimed whole id named.val ⦄ := by
  unfold vocab.link_end_told linkEndToldOf
  cases claimed
  · simp only [Bool.false_eq_true, ↓reduceIte]
    cases id
    · simp only [Bool.false_eq_true, ↓reduceIte]
      cases whole
      · simp
      · simp only [↓reduceIte]
        exact link_end_spec false named
    · simp
  · simp


/-- Whether two ends differ, found by one pass against the first. -/
theorem differs_loop_spec (xs : Slice Usize) (i : Usize) (hi : 1 ≤ i.val)
    (hprefix : ∀ j, 1 ≤ j → j < i.val → j < xs.val.length → xs.val[j]? = xs.val[0]?) :
    vocab.differs_loop xs i ⦃ b => b = true ↔
      ∃ j, 1 ≤ j ∧ j < xs.val.length ∧ xs.val[j]? ≠ xs.val[0]? ⦄ := by
  unfold vocab.differs_loop
  apply loop.spec_decr_nat (fun i : Usize => xs.val.length - i.val)
    (fun i : Usize => 1 ≤ i.val ∧
      ∀ j, 1 ≤ j → j < i.val → j < xs.val.length → xs.val[j]? = xs.val[0]?)
  · intro i ⟨hi, hprefix⟩
    unfold vocab.differs_loop.body
    dsimp only
    split
    · rename_i hlt
      step as ⟨ first, hfirst ⟩
      step as ⟨ here, hhere ⟩
      split
      · rename_i hne
        simp only [WP.spec_ok, true_iff]
        refine ⟨i.val, hi, by scalar_tac, ?_⟩
        have h0 : xs.val[0]? = some first := by
          rw [List.getElem?_eq_getElem (by scalar_tac)]; simp [hfirst]
        have h1 : xs.val[i.val]? = some here := by
          rw [List.getElem?_eq_getElem (by scalar_tac)]; simp [hhere]
        rw [h0, h1]
        intro h
        have : here = first := by injection h with h
        subst this
        simp at hne
      · rename_i heq
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj1 hj2 hj3
        by_cases hji : j < i.val
        · exact hprefix j hj1 hji hj3
        · have : j = i.val := by scalar_tac
          subst this
          have h0 : xs.val[0]? = some first := by
            rw [List.getElem?_eq_getElem (by scalar_tac)]; simp [hfirst]
          have h1 : xs.val[i.val]? = some here := by
            rw [List.getElem?_eq_getElem (by scalar_tac)]; simp [hhere]
          rw [h0, h1]
          have : first = here := UScalar.eq_of_val_eq (by simpa using heq)
          simp [this]
    · rename_i hge
      simp only [WP.spec_ok]
      have hl : xs.val.length ≤ i.val := by scalar_tac
      refine ⟨fun h => by simp at h, ?_⟩
      rintro ⟨j, hj1, hj2, hj3⟩
      exact absurd (hprefix j hj1 (lt_of_lt_of_le hj2 hl) hj2) hj3
  · exact ⟨hi, hprefix⟩

/-- `differs` says whether two ends differ. -/
theorem differs_spec (xs : Slice Usize) :
    vocab.differs xs ⦃ b => b = true ↔ ∃ x ∈ xs.val, ∃ y ∈ xs.val, x ≠ y ⦄ := by
  unfold vocab.differs
  apply WP.spec_mono (differs_loop_spec xs 1#usize (by simp) (by intro j h1 h2; simp at h2; omega))
  intro b hb
  rw [hb]
  constructor
  · rintro ⟨j, hj1, hj2, hj3⟩
    have hz : 0 < xs.val.length := by omega
    refine ⟨xs.val[j], List.getElem_mem _, xs.val[0], List.getElem_mem _, ?_⟩
    intro h
    apply hj3
    rw [List.getElem?_eq_getElem hj2, List.getElem?_eq_getElem hz, h]
  · rintro ⟨x, hx, y, hy, hxy⟩
    obtain ⟨a, ha, rfl⟩ := List.getElem_of_mem hx
    obtain ⟨b, hb, rfl⟩ := List.getElem_of_mem hy
    have hz : 0 < xs.val.length := by omega
    by_cases hb0 : xs.val[b] = xs.val[0]
    · have ha0 : xs.val[a] ≠ xs.val[0] := by rw [← hb0]; exact hxy
      have : a ≠ 0 := by rintro rfl; exact ha0 rfl
      exact ⟨a, by omega, ha, by rw [List.getElem?_eq_getElem ha, List.getElem?_eq_getElem hz]; simpa using ha0⟩
    · have : b ≠ 0 := by rintro rfl; exact hb0 rfl
      exact ⟨b, by omega, hb, by rw [List.getElem?_eq_getElem hb, List.getElem?_eq_getElem hz]; simpa using hb0⟩

/-- A count's tables: a search, and the negation of one. -/
def notF : guard.Fact → guard.Fact
  | .Met => .Unmet
  | .Unmet => .Met
  | .Unknown => .Unknown

/-- Both hold: a refusal wins, then a doubt. -/
def bothF : guard.Fact → guard.Fact → guard.Fact
  | .Unmet, _ => .Unmet
  | .Met, m => m
  | .Unknown, .Unmet => .Unmet
  | .Unknown, _ => .Unknown

/-- The table of `counted`, given whether there is an end and whether two differ. -/
def countedOf (ask : vocab.Ask) (w some differ : Bool) : guard.Fact :=
  match ask with
  | .Some => Core.Account.searchF w some
  | .AtMostOne => notF (Core.Account.searchF w differ)
  | .One => bothF (Core.Account.searchF w some) (notF (Core.Account.searchF w differ))

theorem counted_spec (ask : vocab.Ask) (w : Bool) (ends : Slice Usize) :
    vocab.counted ask w ends ⦃ r => ∀ d : Bool,
      (d = true ↔ ∃ x ∈ ends.val, ∃ y ∈ ends.val, x ≠ y) →
        r = countedOf ask w (!ends.val.isEmpty) d ⦄ := by
  unfold vocab.counted
  step with core.slice.Slice.is_empty_spec as ⟨ e, he ⟩
  step with Core.Account.search_spec as ⟨ some1, hs ⟩
  step with differs_spec as ⟨ b1, hb1 ⟩
  step with Core.Account.search_spec as ⟨ seen, hseen ⟩
  have he' : e = ends.val.isEmpty := by
    cases e <;> cases h : ends.val.isEmpty <;> simp_all [Slice.length]
  subst he'
  subst hs
  subst hseen
  refine WP.spec_mono (P₀ := fun r => r = countedOf ask w (!ends.val.isEmpty) b1) ?_ ?_
  · cases ask <;> cases w <;> cases b1 <;> cases hn : ends.val.isEmpty <;>
      simp [Core.Account.searchF, hn, countedOf, notF, bothF]
  · intro r hr d hd
    have hdb : b1 = d := Bool.eq_iff_iff.mpr (hb1.trans hd.symm)
    subst hdb; exact hr

/-- An excess is never hidden by a partial universe. -/
theorem excess_never_hidden (w : Bool) (ends : Slice Usize) {x y : Usize}
    (hx : x ∈ ends.val) (hy : y ∈ ends.val) (hxy : x ≠ y) :
    vocab.counted .AtMostOne w ends ⦃ r => r = .Unmet ⦄ := by
  apply WP.spec_mono (counted_spec .AtMostOne w ends)
  intro r hr
  have := hr true ⟨fun _ => ⟨x, hx, y, hy, hxy⟩, fun _ => rfl⟩
  rw [this]
  simp [countedOf, Core.Account.searchF, notF]

/-! ## The words the readers share (#340) -/

/-- The table of `live`. -/
def liveOf (closed told last : Bool) : guard.Fact :=
  if closed then .Unmet else if told then (if last then .Unmet else .Met) else .Unknown

theorem live_spec (c t l : Bool) : vocab.live c t l ⦃ r => r = liveOf c t l ⦄ := by
  unfold vocab.live liveOf
  cases c <;> cases t <;> cases l <;> simp

/-- A closed link never counts, whatever its lifecycle says. -/
theorem closed_never_live (t l : Bool) : vocab.live true t l ⦃ r => r = .Unmet ⦄ := by
  unfold vocab.live; simp

/-- The table of `present`. -/
def presentOf : vocab.Held → Bool → Bool
  | .Text, _ => true
  | .Number, _ => true
  | .List t, _ => t
  | .Bool, typed => typed
  | _, _ => false

theorem present_spec (h : vocab.Held) (t : Bool) : vocab.present h t ⦃ r => r = presentOf h t ⦄ := by
  unfold vocab.present
  cases h <;> simp [presentOf]

/-- The table of `fit_is`. -/
def fitIsOf (f w : vocab.Fit) : guard.Fact :=
  if f = w then .Met else if f = .Untyped then .Unknown else .Unmet

theorem fit_is_spec (f w : vocab.Fit) : vocab.fit_is f w ⦃ r => r = fitIsOf f w ⦄ := by
  unfold vocab.fit_is
  cases f <;> cases w <;> simp [vocab.rank, fitIsOf]

/-- The table of `valued`. -/
def valuedOf (n : Bool) (s : vocab.Shape) (v : vocab.Seen) (a : Bool) : guard.Fact :=
  match v with
  | .Null => if n then .Met else .Unmet
  | v => typedOf s v a

theorem valued_spec (n : Bool) (s : vocab.Shape) (v : vocab.Seen) (a : Bool) :
    vocab.value.valued n s v a ⦃ r => r = valuedOf n s v a ⦄ := by
  unfold vocab.value.valued
  cases v
  case Null => cases n <;> simp [valuedOf]
  all_goals exact typed_spec _ _ _

/-- The table of a list's items: one bad item, then one unread one. -/
def itemsOf (xs : List guard.Fact) : guard.Fact :=
  if .Unmet ∈ xs then .Unmet else if .Unknown ∈ xs then .Unknown else .Met

theorem each_loop_spec (xs : Slice guard.Fact) (unread : Bool) (i : Usize)
    (hi : i.val ≤ xs.val.length) (hno : .Unmet ∉ xs.val.take i.val)
    (hu : unread = true ↔ .Unknown ∈ xs.val.take i.val) :
    vocab.value.each_loop xs unread i ⦃ r => r = itemsOf xs.val ⦄ := by
  unfold vocab.value.each_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => xs.val.length - x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ xs.val.length ∧ .Unmet ∉ xs.val.take x.2.val ∧
      (x.1 = true ↔ .Unknown ∈ xs.val.take x.2.val))
  · rintro ⟨u, j⟩ ⟨hj, hn, hk⟩
    dsimp only at hj hn hk ⊢
    unfold vocab.value.each_loop.body
    dsimp only
    split
    · rename_i hlt
      have hlt' : j.val < xs.val.length := by scalar_tac
      step as ⟨ f, hf ⟩
      have htake : xs.val.take (j.val + 1) = xs.val.take j.val ++ [f] := by
        rw [List.take_succ_eq_append_getElem hlt', hf]
      cases f with
      | Met =>
        step as ⟨ j', hj' ⟩
        have e : j'.val = j.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, ?_, by omega⟩ <;> simp [e, htake, hn, hk]
      | Unmet =>
        have : guard.Fact.Unmet ∈ xs.val := by rw [hf]; exact List.getElem_mem _
        simp [itemsOf, this]
      | Unknown =>
        step as ⟨ j', hj' ⟩
        have e : j'.val = j.val + 1 := by scalar_tac
        refine ⟨by omega, ?_, ?_, by omega⟩ <;> simp [e, htake, hn]
    · rename_i hge
      have hall : xs.val.take j.val = xs.val := List.take_of_length_le (by scalar_tac)
      rw [hall] at hn hk
      split
      · rename_i h
        simp [itemsOf, hn, hk.1 h]
      · rename_i h
        have : guard.Fact.Unknown ∉ xs.val := fun m => h (hk.2 m)
        simp [itemsOf, hn, this]
  · exact ⟨hi, hno, hu⟩

/-- The table of `each`. -/
def eachOf (list : Bool) (xs : List guard.Fact) : guard.Fact :=
  if list then itemsOf xs else .Unmet

theorem each_spec (list : Bool) (xs : Slice guard.Fact) :
    vocab.value.each list xs ⦃ r => r = eachOf list xs.val ⦄ := by
  unfold vocab.value.each
  cases list
  · simp [eachOf]
  · simp only [if_true, eachOf]
    exact each_loop_spec xs false 0#usize (by simp) (by simp) (by simp)

/-- A pair that could still take a link: neither side refuses it. -/
def openPair (p : guard.Fact × guard.Fact) : Bool := p.1 != .Unmet && p.2 != .Unmet

/-- The table of `paired`: a pair that takes both, else one still open. -/
def pairedOf (ps : List (guard.Fact × guard.Fact)) : guard.Fact :=
  if (.Met, .Met) ∈ ps then .Met else if ps.any openPair then .Unknown else .Unmet

theorem paired_loop_spec (ps : Slice (guard.Fact × guard.Fact)) («open» : Bool) (i : Usize)
    (hi : i.val ≤ ps.val.length) (hmet : (guard.Fact.Met, guard.Fact.Met) ∉ ps.val.take i.val)
    (ho : «open» = (ps.val.take i.val).any openPair) :
    vocab.value.paired_loop ps «open» i ⦃ r => r = pairedOf ps.val ⦄ := by
  unfold vocab.value.paired_loop
  apply loop.spec_decr_nat (fun x : Bool × Usize => ps.val.length - x.2.val)
    (fun x : Bool × Usize => x.2.val ≤ ps.val.length ∧
      (guard.Fact.Met, guard.Fact.Met) ∉ ps.val.take x.2.val ∧
      x.1 = (ps.val.take x.2.val).any openPair)
  · rintro ⟨o, j⟩ ⟨hj, hm, hk⟩
    dsimp only at hj hm hk ⊢
    unfold vocab.value.paired_loop.body
    dsimp only
    split
    · rename_i hlt
      have hlt' : j.val < ps.val.length := by scalar_tac
      step as ⟨ p, hp ⟩
      have htake : ps.val.take (j.val + 1) = ps.val.take j.val ++ [p] := by
        rw [List.take_succ_eq_append_getElem hlt', hp]
      obtain ⟨a, b⟩ := p
      cases a <;> cases b <;> (try dsimp only) <;>
        first
        | (have : (guard.Fact.Met, guard.Fact.Met) ∈ ps.val := by
             rw [hp]; exact List.getElem_mem _
           simp [pairedOf, this]
           done)
        | ((try simp only [bind_tc_ok])
           step as ⟨ j', hj' ⟩
           have e : j'.val = j.val + 1 := by scalar_tac
           refine ⟨by omega, ?_, ?_, by omega⟩ <;>
             simp [e, htake, hm, hk, openPair, List.any_append])
    · rename_i hge
      have hall : ps.val.take j.val = ps.val := List.take_of_length_le (by scalar_tac)
      rw [hall] at hm hk
      subst hk
      split <;> rename_i h <;> simp [pairedOf, hm, h]
  · exact ⟨hi, hmet, ho⟩

/-- The table of `presence` (#1660). -/
def presenceOf (h : vocab.Held) (typed whole : Bool) : guard.Fact :=
  let read := presentOf h typed
  if typed || whole || read == presentOf h true then
    if read then .Met else .Unmet
  else .Unknown

theorem presence_spec (h : vocab.Held) (typed whole : Bool) :
    vocab.presence h typed whole ⦃ r => r = presenceOf h typed whole ⦄ := by
  cases h with
  | List b =>
    cases b <;> cases typed <;> cases whole <;>
      simp [vocab.presence, vocab.present, account.search, presenceOf, presentOf, WP.spec_ok]
  | _ =>
    cases typed <;> cases whole <;>
      simp [vocab.presence, vocab.present, account.search, presenceOf, presentOf, WP.spec_ok]

/-- The table of `count_fit` (#1660). -/
def countFitOf (takes count : guard.Fact) : vocab.Fit :=
  match takes with
  | .Met => placedOf .Met count
  | .Unknown => .Untyped
  | .Unmet => .Free

theorem count_fit_spec (takes count : guard.Fact) :
    vocab.count_fit takes count ⦃ r => r = countFitOf takes count ⦄ := by
  cases takes <;> cases count <;>
    simp [vocab.count_fit, vocab.placed, countFitOf, placedOf, WP.spec_ok]

theorem paired_spec (ps : Slice (guard.Fact × guard.Fact)) :
    vocab.value.paired ps ⦃ r => r = pairedOf ps.val ⦄ := by
  unfold vocab.value.paired
  exact paired_loop_spec ps false 0#usize (by simp) (by simp) (by simp)

end Writfold.Core.Vocab
