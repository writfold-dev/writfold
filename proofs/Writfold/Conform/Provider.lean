import Calculus.Provider
import Extracted.WritfoldCore.Native.Provider

/-!
# Several providers (#1118)

`native::provider` implements `Calculus.Provider` for every list, host,
session and text. Numbering origins and providers, reading the operator's
list and putting a header on a request are the host's (tested). The two
functions that join texts ask that the result fits a `usize`, which every
allocation does.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def providerWearOf : native.provider.Wear → Calculus.Provider.Wear
  | .Attach => .attach
  | .Bare => .bare

def providerGoesOf : native.provider.Goes → Calculus.Provider.Goes
  | .Send => .send
  | .Ask => .ask
  | .Refuse => .refuse

/-- A list of numbers, or the bytes of a text, as the calculus reads them. -/
def providerNatsOf (list : Slice U64) : List Nat := list.val.map (·.val)

def providerBytesOf (text : List U8) : List Nat := text.map (·.val)

def providerNamesOf (known : Slice (alloc.vec.Vec U8)) : List (List Nat) :=
  known.val.map fun n => providerBytesOf n.val

def providerNamedOf (answer : native.provider.Named) : Nat × List Nat :=
  (answer.provider.val, providerBytesOf answer.id.val)

private theorem byte_eq (a b : U8) : (a = b) ↔ a.val = b.val :=
  ⟨fun h => by rw [h], UScalar.eq_of_val_eq⟩

private theorem number_eq (a b : U64) : (a = b) ↔ a.val = b.val :=
  ⟨fun h => by rw [h], UScalar.eq_of_val_eq⟩

theorem provider_holds_spec (list : Slice U64) (wanted : U64) :
    native.provider.holds list wanted ⦃ b => b = decide (wanted.val ∈ providerNatsOf list) ⦄ := by
  unfold native.provider.holds native.provider.holds_loop
  apply loop.spec_decr_nat (fun i : Usize => list.val.length - i.val)
    (fun i : Usize =>
      (wanted.val ∈ (providerNatsOf list).drop i.val) ↔ (wanted.val ∈ providerNatsOf list))
  · intro i inv
    unfold native.provider.holds_loop.body
    dsimp only
    split
    · have hil : i.val < list.val.length := by scalar_tac
      have hin : i.val < (providerNatsOf list).length := by simpa [providerNatsOf] using hil
      step as ⟨x, hx⟩
      have head : (providerNatsOf list)[i.val] = x.val := by simp [providerNatsOf, hx]
      rw [List.drop_eq_getElem_cons hin, head, List.mem_cons] at inv
      split
      · rename_i he
        have : wanted.val ∈ providerNatsOf list := inv.mp (Or.inl ((number_eq _ _).mp he).symm)
        simp [WP.spec_ok, this]
      · rename_i he
        have hne : wanted.val ≠ x.val := fun h => he ((number_eq _ _).mpr h.symm)
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        rw [hj]
        simpa [hne] using inv
    · rw [List.drop_of_length_le (by simp [providerNatsOf]; scalar_tac)] at inv
      have : wanted.val ∉ providerNatsOf list := fun h => List.not_mem_nil (inv.mpr h)
      simp [WP.spec_ok, this]
  · simp

theorem provider_attach_implements (own : Slice U64) (host : U64) :
    native.provider.attach own host ⦃ r =>
      providerWearOf r = Calculus.Provider.attach (providerNatsOf own) host.val ⦄ := by
  unfold native.provider.attach
  apply WP.spec_bind (provider_holds_spec own host)
  intro b hb
  subst hb
  by_cases h : host.val ∈ providerNatsOf own <;>
    simp [h, WP.spec_ok, providerWearOf, Calculus.Provider.attach]

theorem provider_goes_implements (dest session : U64) (allowed : Slice U64) (operator : Bool) :
    native.provider.goes dest session allowed operator ⦃ r =>
      providerGoesOf r = Calculus.Provider.goes dest.val session.val (providerNatsOf allowed) operator ⦄ := by
  unfold native.provider.goes Calculus.Provider.goes
  split
  · rename_i he
    simp [WP.spec_ok, providerGoesOf, (number_eq _ _).mp he]
  · rename_i he
    have hne : dest.val ≠ session.val := fun h => he ((number_eq _ _).mpr h)
    apply WP.spec_bind (provider_holds_spec allowed dest)
    intro b hb
    subst hb
    by_cases h : dest.val ∈ providerNatsOf allowed
    · simp [h, WP.spec_ok, providerGoesOf]
    · cases operator <;> simp [h, hne, WP.spec_ok, providerGoesOf]

/-- The place of the first `/`, or the length. -/
theorem provider_slash_spec (text : Slice U8) :
    native.provider.slash text ⦃ r =>
      r.val = ((providerBytesOf text.val).takeWhile (· != Calculus.Provider.slash)).length ⦄ := by
  unfold native.provider.slash native.provider.slash_loop
  apply loop.spec_decr_nat (fun i : Usize => text.val.length - i.val)
    (fun i : Usize => i.val ≤ text.val.length ∧
      i.val + (((providerBytesOf text.val).drop i.val).takeWhile (· != Calculus.Provider.slash)).length =
        ((providerBytesOf text.val).takeWhile (· != Calculus.Provider.slash)).length)
  · rintro i ⟨le, inv⟩
    unfold native.provider.slash_loop.body
    dsimp only
    split
    · have hil : i.val < text.val.length := by scalar_tac
      have hin : i.val < (providerBytesOf text.val).length := by simpa [providerBytesOf] using hil
      step as ⟨x, hx⟩
      have head : (providerBytesOf text.val)[i.val] = x.val := by simp [providerBytesOf, hx]
      rw [List.drop_eq_getElem_cons hin, head, List.takeWhile_cons] at inv
      split
      · rename_i he
        have : x.val = Calculus.Provider.slash := by rw [he]; rfl
        simp [this] at inv
        simpa [WP.spec_ok] using inv
      · rename_i he
        have hne : x.val ≠ Calculus.Provider.slash := fun h =>
          he ((byte_eq _ _).mpr (by simpa [Calculus.Provider.slash] using h))
        step as ⟨j, hj⟩
        simp [hne] at inv
        have next : j.val +
            (((providerBytesOf text.val).drop j.val).takeWhile (· != Calculus.Provider.slash)).length =
            ((providerBytesOf text.val).takeWhile (· != Calculus.Provider.slash)).length := by
          rw [hj]
          omega
        repeat' constructor
        all_goals first
          | exact next
          | scalar_tac
    · have : i.val = text.val.length := by scalar_tac
      rw [List.drop_of_length_le (by simp [providerBytesOf]; omega)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- Whether the first `len` bytes are the name. -/
theorem provider_heads_spec (held text : Slice U8) (len : Usize)
    (fits : len.val ≤ text.val.length) :
    native.provider.heads held text len ⦃ b =>
      b = decide (providerBytesOf held.val = (providerBytesOf text.val).take len.val) ⦄ := by
  unfold native.provider.heads
  dsimp only
  split
  · rename_i he
    have : providerBytesOf held.val ≠ (providerBytesOf text.val).take len.val := by
      intro same
      have := congrArg List.length same
      simp [providerBytesOf, Nat.min_eq_left fits] at this
      apply (bne_iff_ne.mp he)
      scalar_tac
    simp [WP.spec_ok, this]
  · rename_i he
    have long : held.val.length = len.val := by simpa using he
    split
    · scalar_tac
    · unfold native.provider.heads_loop
      apply loop.spec_decr_nat (fun i : Usize => len.val - i.val)
        (fun i : Usize => i.val ≤ len.val ∧
          (providerBytesOf held.val).take i.val = (providerBytesOf text.val).take i.val)
      · rintro i ⟨le, inv⟩
        unfold native.provider.heads_loop.body
        split
        · have hn : i.val < held.val.length := by scalar_tac
          have ht : i.val < text.val.length := by scalar_tac
          step as ⟨x, hx⟩
          step as ⟨y, hy⟩
          split
          · rename_i ne
            have : providerBytesOf held.val ≠ (providerBytesOf text.val).take len.val := by
              intro same
              have at_ := congrArg (fun l => l[i.val]?) same
              have less : i.val < len.val := by scalar_tac
              simp [providerBytesOf, less, hn, ht] at at_
              apply (bne_iff_ne.mp ne)
              apply (byte_eq _ _).mpr
              simpa [hx, hy] using at_
            simp [WP.spec_ok, this]
          · rename_i eq
            have same : x = y := UScalar.eq_of_val_eq (by simpa using eq)
            step as ⟨j, hj⟩
            have next : (providerBytesOf held.val).take j.val = (providerBytesOf text.val).take j.val := by
              have hn' : i.val < (providerBytesOf held.val).length := by simpa [providerBytesOf] using hn
              have ht' : i.val < (providerBytesOf text.val).length := by simpa [providerBytesOf] using ht
              have head : (providerBytesOf held.val)[i.val]'hn' = (providerBytesOf text.val)[i.val]'ht' := by
                simp [providerBytesOf, ← hx, ← hy, same]
              rw [hj, List.take_succ_eq_append_getElem hn', List.take_succ_eq_append_getElem ht',
                inv, head]
            repeat' constructor
            all_goals first
              | exact next
              | scalar_tac
        · have : i.val = len.val := by scalar_tac
          rw [this, List.take_of_length_le (by simp [providerBytesOf]; omega)] at inv
          simp [WP.spec_ok, inv]
      · simp

/-- `heads` never fails, whatever length it is asked about. -/
theorem provider_heads_total (held text : Slice U8) (len : Usize) :
    native.provider.heads held text len ⦃ _ => True ⦄ := by
  by_cases fits : len.val ≤ text.val.length
  · exact WP.spec_mono (provider_heads_spec held text len fits) (fun _ _ => trivial)
  · unfold native.provider.heads
    dsimp only
    split
    · simp [WP.spec_ok]
    · split
      · simp [WP.spec_ok]
      · scalar_tac

/-- The place of the first name that heads the text, or the number of them. -/
theorem provider_find_spec (known : Slice (alloc.vec.Vec U8)) (text : Slice U8) (len : Usize)
    (fits : len.val ≤ text.val.length) :
    native.provider.find known text len ⦃ r =>
      r.val = (providerNamesOf known).findIdx (· == (providerBytesOf text.val).take len.val) ⦄ := by
  unfold native.provider.find native.provider.find_loop
  apply loop.spec_decr_nat (fun i : Usize => known.val.length - i.val)
    (fun i : Usize => i.val ≤ known.val.length ∧
      i.val + ((providerNamesOf known).drop i.val).findIdx (· == (providerBytesOf text.val).take len.val) =
        (providerNamesOf known).findIdx (· == (providerBytesOf text.val).take len.val))
  · rintro i ⟨le, inv⟩
    unfold native.provider.find_loop.body
    dsimp only
    split
    · have hil : i.val < known.val.length := by scalar_tac
      have hin : i.val < (providerNamesOf known).length := by simpa [providerNamesOf] using hil
      step as ⟨held, hname⟩
      apply WP.spec_bind (provider_heads_spec _ text len fits)
      intro b hb
      have head : (providerNamesOf known)[i.val]'hin = providerBytesOf held.val := by
        have row : (providerNamesOf known)[i.val]'hin = providerBytesOf (known.val[i.val]'hil).val := by
          simp [providerNamesOf]
        rw [row, ← hname]
      have same : providerBytesOf (alloc.vec.Vec.deref held).val = providerBytesOf held.val := by
        simp [alloc.vec.Vec.deref]
      rw [same] at hb
      rw [List.drop_eq_getElem_cons hin, head, List.findIdx_cons] at inv
      subst hb
      split
      · rename_i yes
        have : (providerBytesOf held.val == (providerBytesOf text.val).take len.val) = true := by
          simpa using yes
        simp [this] at inv
        simpa [WP.spec_ok] using inv
      · rename_i no
        have : (providerBytesOf held.val == (providerBytesOf text.val).take len.val) = false := by
          simpa using no
        simp [this] at inv
        step as ⟨j, hj⟩
        have next : j.val + ((providerNamesOf known).drop j.val).findIdx
            (· == (providerBytesOf text.val).take len.val) =
            (providerNamesOf known).findIdx (· == (providerBytesOf text.val).take len.val) := by
          rw [hj]
          omega
        repeat' constructor
        all_goals first
          | exact next
          | scalar_tac
    · have : i.val = known.val.length := by scalar_tac
      rw [List.drop_of_length_le (by simp [providerNamesOf]; omega)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- `find` never fails, whatever length it is asked about. -/
theorem provider_find_total (known : Slice (alloc.vec.Vec U8)) (text : Slice U8) (len : Usize) :
    native.provider.find known text len ⦃ _ => True ⦄ := by
  unfold native.provider.find native.provider.find_loop
  apply loop.spec_decr_nat (fun i : Usize => known.val.length - i.val)
    (fun i : Usize => i.val ≤ known.val.length)
  · intro i le
    unfold native.provider.find_loop.body
    dsimp only
    split
    · have hil : i.val < known.val.length := by scalar_tac
      step as ⟨held, hname⟩
      apply WP.spec_bind (provider_heads_total _ text len)
      intro b _
      -- Either branch may return: the total holds whichever answer ends it.
      split
      all_goals first
        | (simp [WP.spec_ok]; done)
        | (step as ⟨j, hj⟩
           repeat' constructor
           all_goals scalar_tac)
    · simp [WP.spec_ok]
  · simp

/-- The text from a place on. -/
theorem provider_rest_spec (text : Slice U8) (start : Usize) :
    native.provider.rest text start ⦃ r => r.val = text.val.drop start.val ⦄ := by
  unfold native.provider.rest native.provider.rest_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec U8 × Usize => text.val.length - p.2.val)
    (fun p : alloc.vec.Vec U8 × Usize =>
      p.1.val.length ≤ p.2.val ∧ p.1.val ++ text.val.drop p.2.val = text.val.drop start.val)
  · rintro ⟨left, i⟩ ⟨short, inv⟩
    unfold native.provider.rest_loop.body
    dsimp only
    split
    · have hil : i.val < text.val.length := by scalar_tac
      step as ⟨x, hx⟩
      step as ⟨left1, hleft⟩
      step as ⟨j, hj⟩
      have longer : left1.val.length ≤ j.val := by
        have : left.val.length ≤ i.val := short
        rw [hleft, List.length_append, List.length_singleton]
        omega
      have still : left1.val ++ text.val.drop j.val = text.val.drop start.val := by
        rw [hleft, hj, List.append_assoc]
        rw [List.drop_eq_getElem_cons hil, ← hx] at inv
        simpa using inv
      repeat' constructor
      all_goals first
        | exact longer
        | exact still
        | scalar_tac
    · rw [List.drop_of_length_le (by scalar_tac), List.append_nil] at inv
      simpa [WP.spec_ok] using inv
  · simp

theorem provider_split_implements (text : Slice U8) (known : Slice (alloc.vec.Vec U8))
    (session : Usize) :
    native.provider.split text known session ⦃ r =>
      providerNamedOf r = Calculus.Provider.split (providerBytesOf text.val) (providerNamesOf known) session.val ⦄ := by
  unfold native.provider.split
  apply WP.spec_bind (provider_slash_spec text)
  intro cut hcut
  have whole : (providerBytesOf text.val).takeWhile (· != Calculus.Provider.slash) =
      (providerBytesOf text.val).take cut.val := by
    rw [hcut]
    exact List.prefix_iff_eq_take.mp (List.takeWhile_prefix _)
  have after : (providerBytesOf text.val).dropWhile (· != Calculus.Provider.slash) =
      (providerBytesOf text.val).drop cut.val := by
    have := List.takeWhile_append_dropWhile (p := (· != Calculus.Provider.slash))
      (l := providerBytesOf text.val)
    have twice := List.take_append_drop cut.val (providerBytesOf text.val)
    rw [← whole] at twice
    exact List.append_cancel_left (this.trans twice.symm)
  have bare : ∀ v : alloc.vec.Vec U8, v.val = text.val.drop (0#usize).val →
      providerBytesOf v.val = providerBytesOf text.val := by
    intro v h
    simp [h]
  dsimp only
  split
  · rename_i inside
    have less : cut.val < (providerBytesOf text.val).length := by
      have : cut.val < (Slice.len text).val := inside
      simpa [providerBytesOf] using this
    have fits : cut.val ≤ text.val.length := by
      have : cut.val < (Slice.len text).val := inside
      simp at this
      omega
    apply WP.spec_bind (provider_find_spec known text cut fits)
    intro p hp
    unfold Calculus.Provider.split
    rw [after, List.drop_eq_getElem_cons less, whole]
    dsimp only
    split
    · rename_i found
      have there : (providerNamesOf known).findIdx (· == (providerBytesOf text.val).take cut.val) <
          (providerNamesOf known).length := by
        rw [← hp]
        have : p.val < (Slice.len known).val := found
        simpa [providerNamesOf] using this
      have some_ : (providerNamesOf known).findIdx? (· == (providerBytesOf text.val).take cut.val) =
          some p.val := by
        rw [List.findIdx?_eq_some_iff_findIdx_eq]
        exact ⟨hp ▸ there, hp.symm⟩
      step as ⟨next, hnext⟩
      apply WP.spec_bind (provider_rest_spec text next)
      intro v hv
      simp only [WP.spec_ok, providerNamedOf, some_]
      simp [hv, hnext, providerBytesOf]
    · rename_i missing
      have none_ : (providerNamesOf known).findIdx? (· == (providerBytesOf text.val).take cut.val) = none := by
        rw [List.findIdx?_eq_none_iff_findIdx_eq, ← hp]
        have := List.findIdx_le_length (xs := providerNamesOf known)
          (p := (· == (providerBytesOf text.val).take cut.val))
        rw [← hp] at this
        have over : ¬p.val < (Slice.len known).val := missing
        simp [providerNamesOf] at this over ⊢
        omega
      apply WP.spec_bind (provider_rest_spec text 0#usize)
      intro v hv
      simp [WP.spec_ok, providerNamedOf, none_, bare v hv]
  · rename_i outside
    have none_ : (providerBytesOf text.val).drop cut.val = [] := by
      apply List.drop_of_length_le
      have : ¬cut.val < (Slice.len text).val := outside
      simp [providerBytesOf] at this ⊢
      omega
    unfold Calculus.Provider.split
    rw [after, none_]
    apply WP.spec_bind (provider_rest_spec text 0#usize)
    intro v hv
    simp [WP.spec_ok, providerNamedOf, bare v hv]

theorem provider_show_implements (provider id : Slice U8)
    (fits : provider.val.length + 1 + id.val.length ≤ Usize.max) :
    native.provider.show provider id ⦃ r =>
      providerBytesOf r.val = Calculus.Provider.shown (providerBytesOf provider.val) (providerBytesOf id.val) ⦄ := by
  unfold native.provider.show
  apply WP.spec_bind (provider_rest_spec provider 0#usize)
  intro head hhead
  have start : head.val = provider.val := by simpa using hhead
  step as ⟨text, htext⟩
  have room : text.length + id.length ≤ Usize.max := by
    have : text.val.length = provider.val.length + 1 := by simp [htext, start]
    scalar_tac
  unfold alloc.vec.Vec.extend_from_slice
  rw [dif_pos room]
  apply WP.spec_bind (List.clone_spec (clone := core.clone.CloneU8.clone) (l := id.val)
    (by intro x _; simp [core.clone.CloneU8, liftFun1]))
  intro copied hcopied
  simp [WP.spec_ok, htext, start, hcopied.1, providerBytesOf, Calculus.Provider.shown, Calculus.Provider.slash]

theorem provider_short_implements (provider id : Slice U8)
    (known : Slice (alloc.vec.Vec U8)) (own : Bool)
    (fits : provider.val.length + 1 + id.val.length ≤ Usize.max) :
    native.provider.short provider id known own ⦃ r =>
      providerBytesOf r.val = Calculus.Provider.short (providerBytesOf provider.val) (providerBytesOf id.val)
        (providerNamesOf known) own ⦄ := by
  unfold native.provider.short
  apply WP.spec_bind (provider_slash_spec id)
  intro cut hcut
  have whole : (providerBytesOf id.val).takeWhile (· != Calculus.Provider.slash) =
      (providerBytesOf id.val).take cut.val := by
    rw [hcut]
    exact List.prefix_iff_eq_take.mp (List.takeWhile_prefix _)
  have bounded : cut.val ≤ id.val.length := by
    have := (List.takeWhile_prefix (l := providerBytesOf id.val) (· != Calculus.Provider.slash)).length_le
    rw [← hcut] at this
    simpa [providerBytesOf] using this
  have slashed : Calculus.Provider.slash ∈ providerBytesOf id.val ↔ cut.val < id.val.length := by
    constructor
    · intro mine
      refine Nat.lt_of_le_of_ne bounded fun full => ?_
      rw [full, List.take_of_length_le (by simp [providerBytesOf])] at whole
      have := List.all_takeWhile (l := providerBytesOf id.val) (p := (· != Calculus.Provider.slash))
      rw [whole, List.all_eq_true] at this
      simpa using this _ mine
    · intro less
      have short_ : (providerBytesOf id.val).takeWhile (· != Calculus.Provider.slash) ≠
          providerBytesOf id.val := by
        intro same
        have := congrArg List.length same
        rw [← hcut] at this
        simp [providerBytesOf] at this
        omega
      apply Classical.byContradiction
      intro absent
      apply short_
      have all : ∀ x ∈ providerBytesOf id.val, (x != Calculus.Provider.slash) = true := by
        intro x mine
        simp only [bne_iff_ne]
        exact fun same => absent (same ▸ mine)
      have := List.takeWhile_append_of_pos (l₂ := []) all
      simpa using this
  have kept : ∀ v : alloc.vec.Vec U8, v.val = id.val.drop (0#usize).val →
      own = true → Calculus.Provider.prefixed (providerBytesOf id.val) (providerNamesOf known) = false →
      providerBytesOf v.val = Calculus.Provider.short (providerBytesOf provider.val) (providerBytesOf id.val)
        (providerNamesOf known) own := by
    intro v h mine free
    simp [Calculus.Provider.short, mine, free, h]
  have full : Calculus.Provider.short (providerBytesOf provider.val) (providerBytesOf id.val)
        (providerNamesOf known) own =
        Calculus.Provider.shown (providerBytesOf provider.val) (providerBytesOf id.val) →
      native.provider.show provider id ⦃ r => providerBytesOf r.val =
        Calculus.Provider.short (providerBytesOf provider.val) (providerBytesOf id.val) (providerNamesOf known) own ⦄ := by
    intro h
    rw [h]
    exact provider_show_implements provider id fits
  split
  · rename_i mine
    dsimp only
    split
    · rename_i outside
      have free : Calculus.Provider.prefixed (providerBytesOf id.val) (providerNamesOf known) = false := by
        have : Calculus.Provider.slash ∉ providerBytesOf id.val := by
          rw [slashed]
          have : (Slice.len id).val ≤ cut.val := outside
          simp at this
          omega
        simp [Calculus.Provider.prefixed, this]
      apply WP.spec_mono (provider_rest_spec id 0#usize)
      intro v hv
      exact kept v hv mine free
    · rename_i inside
      have less : cut.val < id.val.length := by
        have : ¬(Slice.len id).val ≤ cut.val := inside
        simp at this
        omega
      apply WP.spec_bind (provider_find_spec known id cut bounded)
      intro p hp
      have named : Calculus.Provider.prefixed (providerBytesOf id.val) (providerNamesOf known) =
          decide (p.val < (providerNamesOf known).length) := by
        simp only [Calculus.Provider.prefixed, slashed.mpr less, decide_true, Bool.true_and,
          whole, hp, List.findIdx_lt_length, beq_iff_eq, exists_eq_right]
      split
      · rename_i missing
        have free : Calculus.Provider.prefixed (providerBytesOf id.val) (providerNamesOf known) = false := by
          rw [named]
          have : (Slice.len known).val ≤ p.val := missing
          simp [providerNamesOf] at this ⊢
          omega
        apply WP.spec_mono (provider_rest_spec id 0#usize)
        intro v hv
        exact kept v hv mine free
      · rename_i found
        have taken : Calculus.Provider.prefixed (providerBytesOf id.val) (providerNamesOf known) = true := by
          rw [named]
          have : ¬(Slice.len known).val ≤ p.val := found
          simp [providerNamesOf] at this ⊢
          omega
        apply full
        simp [Calculus.Provider.short, taken]
  · rename_i other
    apply full
    simp [Calculus.Provider.short, other]

end Writfold.Core.Conform
