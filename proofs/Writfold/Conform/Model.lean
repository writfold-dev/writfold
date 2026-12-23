import Calculus.Model
import Extracted.WritfoldCore.Native.Model

/-!
# Which model a child runs on (#974)

`native::model` implements `Calculus.Model` for every request, session and
list. Reading the operator's and the project's files, giving model names
numbers and saying which efforts a model takes are the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def effortOf : native.model.efforts.Effort → Calculus.Model.Effort
  | .Off => .off
  | .Minimal => .minimal
  | .Low => .low
  | .Medium => .medium
  | .High => .high
  | .Xhigh => .xhigh
  | .Max => .max

def statedOf : native.model.efforts.Stated → Calculus.Model.Stated
  | .Unset => .unset
  | .Word e => .word (effortOf e)
  | .Other => .other

def sentOf : native.model.efforts.Sent → Calculus.Model.Sent
  | .Session => .session
  | .Unset => .unset
  | .Word e => .word (effortOf e)

def effortsOf (g : native.model.efforts.Efforts) : Calculus.Model.Efforts :=
  ⟨g.unset, fun
    | .off => g.off
    | .minimal => g.minimal
    | .low => g.low
    | .medium => g.medium
    | .high => g.high
    | .xhigh => g.xhigh
    | .max => g.max⟩

def modelRowOf (r : native.model.Row) : Calculus.Model.Row :=
  ⟨r.model.val, effortsOf r.efforts⟩

def modelRowsOf (rows : Slice native.model.Row) : List Calculus.Model.Row :=
  rows.val.map modelRowOf

def modelSessionOf (s : native.model.Session) : Calculus.Model.Session :=
  ⟨s.model.val, statedOf s.effort, effortsOf s.takes⟩

def modelRequestOf (r : native.model.Request) : Calculus.Model.Request :=
  ⟨r.model.map (·.val), r.effort.map statedOf⟩

def modelSourceOf : native.model.Source → Calculus.Model.Source
  | .Spawn => .spawn
  | .Profile => .profile
  | .Session => .session

def unallowedOf : native.model.Unallowed → Calculus.Model.Unallowed
  | .SpawnModel => .spawnModel
  | .SpawnEffort => .spawnEffort
  | .ProfileModel => .profileModel
  | .ProfileEffort => .profileEffort

def chosenOf : native.model.Chosen → Calculus.Model.Chosen
  | .Use m effort source dm de => .use m.val (sentOf effort) (modelSourceOf source) dm de
  | .Refused why mine names =>
    .refused (unallowedOf why) (effortsOf mine) (names.val.map modelRowOf)

def pickedOf : native.model.Model → Calculus.Model.Picked
  | .Use m set source dropped => .use m.val (effortsOf set) (modelSourceOf source) dropped
  | .Refused why => .refused (unallowedOf why)

private theorem u64_eq (a b : U64) : (a = b) ↔ a.val = b.val :=
  ⟨fun h => by rw [h], UScalar.eq_of_val_eq⟩

/-- One field of the meet, as the translation writes `&&`. -/
private theorem field (x : Bool) (b : native.model.efforts.Efforts) (f : Bool) :
    (if x = true then ok (b, f) else ok (b, false) :
        Result (native.model.efforts.Efforts × Bool)) = ok (b, x && f) := by
  cases x <;> rfl

@[step]
theorem model_both_implements (a b : native.model.efforts.Efforts) :
    native.model.efforts.both a b ⦃ r =>
      effortsOf r = Calculus.Model.both (effortsOf a) (effortsOf b) ⦄ := by
  unfold native.model.efforts.both
  simp [field]
  split <;>
  · simp only [WP.spec_ok, effortsOf, Calculus.Model.both, Calculus.Model.Efforts.mk.injEq]
    refine ⟨by simp_all, ?_⟩
    funext e
    cases e <;> simp_all

@[step]
theorem model_takes_implements (set : native.model.efforts.Efforts)
    (stated : native.model.efforts.Stated) :
    native.model.efforts.takes set stated ⦃ b =>
      b = Calculus.Model.takes (effortsOf set) (statedOf stated) ⦄ := by
  unfold native.model.efforts.takes
  cases stated with
  | Word e => cases e <;> simp [WP.spec_ok, effortsOf, statedOf, effortOf, Calculus.Model.takes]
  | _ => simp [WP.spec_ok, effortsOf, statedOf, Calculus.Model.takes]

@[step]
theorem model_open_implements (set : native.model.efforts.Efforts) :
    native.model.efforts.open set ⦃ b => b = Calculus.Model.opens (effortsOf set) ⦄ := by
  unfold native.model.efforts.open
  obtain ⟨u, o, mn, l, md, hi, x, mx⟩ := set
  cases u <;> cases o <;> cases mn <;> cases l <;> cases md <;> cases hi <;> cases x <;>
    cases mx <;> simp [WP.spec_ok, effortsOf, Calculus.Model.opens, Calculus.Model.efforts]

@[step]
theorem model_least_implements (set : native.model.efforts.Efforts) :
    native.model.efforts.least set ⦃ r =>
      sentOf r = Calculus.Model.least (effortsOf set) ⦄ := by
  unfold native.model.efforts.least
  obtain ⟨u, o, mn, l, md, hi, x, mx⟩ := set
  cases o <;> cases mn <;> cases l <;> cases md <;> cases hi <;> cases x <;>
    cases mx <;> simp [WP.spec_ok, effortsOf, sentOf, effortOf, Calculus.Model.least,
      Calculus.Model.efforts]

/-- The loop: the first row of the model from an index. -/
theorem model_row_loop_spec (rows : Slice native.model.Row) (model : U64) :
    native.model.row_loop rows model 0#usize ⦃ r =>
      r.map effortsOf = Calculus.Model.row (modelRowsOf rows) model.val ⦄ := by
  unfold native.model.row_loop
  apply loop.spec_decr_nat (fun i : Usize => rows.val.length - i.val)
    (fun i : Usize =>
      Calculus.Model.row ((rows.val.drop i.val).map modelRowOf) model.val =
      Calculus.Model.row (modelRowsOf rows) model.val)
  · intro i inv
    unfold native.model.row_loop.body
    dsimp only
    split
    · have hil : i.val < rows.val.length := by scalar_tac
      step as ⟨x, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons] at inv
      simp only [Calculus.Model.row, modelRowOf] at inv
      split
      · rename_i he
        simp only [(u64_eq _ _).mp he, ↓reduceIte] at inv
        simpa [WP.spec_ok] using inv
      · rename_i he
        have hne : ¬x.model.val = model.val := fun h => he ((u64_eq _ _).mpr h)
        simp only [hne, ↓reduceIte] at inv
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        rw [hj]
        exact inv
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok, Calculus.Model.row] using inv
  · simp [modelRowsOf]

@[step]
theorem model_row_implements (rows : Slice native.model.Row) (model : U64) :
    native.model.row rows model ⦃ r =>
      r.map effortsOf = Calculus.Model.row (modelRowsOf rows) model.val ⦄ :=
  model_row_loop_spec rows model

@[step]
theorem model_kept_implements (mine : native.model.Row)
    (project : Option (Slice native.model.Row)) (keep : U64) :
    native.model.kept mine project keep ⦃ r =>
      r.map effortsOf = Calculus.Model.kept (modelRowOf mine) (project.map modelRowsOf)
        keep.val ⦄ := by
  unfold native.model.kept Calculus.Model.kept
  rcases project with _ | theirs
  · simp [WP.spec_ok, modelRowOf]
  · simp only [Option.map_some]
    step as ⟨o, ho⟩
    have hm : (modelRowOf mine).model = mine.model.val := rfl
    rw [hm, ← ho]
    rcases o with _ | e
    · simp only [Option.map_none]
      split
      · rename_i he
        simp [WP.spec_ok, (u64_eq _ _).mp he, modelRowOf]
      · rename_i he
        have : mine.model.val ≠ keep.val := fun h => he ((u64_eq _ _).mpr h)
        simp [WP.spec_ok, this]
    · simp only [Option.map_some]
      step as ⟨b, hb⟩
      simpa [modelRowOf] using hb

/-- The loop: the operator's rows that stay, in order. -/
theorem model_narrow_loop_spec (operator : Slice native.model.Row)
    (project : Option (Slice native.model.Row)) (keep : U64) :
    native.model.narrow_loop operator project keep (alloc.vec.Vec.new native.model.Row) 0#usize
      ⦃ r => r.val.map modelRowOf =
        Calculus.Model.narrow (modelRowsOf operator) (project.map modelRowsOf) keep.val ⦄ := by
  unfold native.model.narrow_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec native.model.Row × Usize => operator.val.length - p.2.val)
    (fun p : alloc.vec.Vec native.model.Row × Usize =>
      p.1.val.length ≤ p.2.val ∧
      p.1.val.map modelRowOf ++ ((operator.val.drop p.2.val).map modelRowOf).filterMap
        (Calculus.Model.keptRow (project.map modelRowsOf) keep.val) =
      Calculus.Model.narrow (modelRowsOf operator) (project.map modelRowsOf) keep.val)
  · rintro ⟨left, i⟩ ⟨hlen, inv⟩
    unfold native.model.narrow_loop.body
    dsimp only at hlen inv ⊢
    split
    · have hil : i.val < operator.val.length := by scalar_tac
      have hroom : left.val.length < Usize.max := by scalar_tac
      step as ⟨mine, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.filterMap_cons] at inv
      step as ⟨o, ho⟩
      have hk : Calculus.Model.keptRow (project.map modelRowsOf) keep.val (modelRowOf mine) =
          o.map fun e => ⟨mine.model.val, effortsOf e⟩ := by
        unfold Calculus.Model.keptRow
        rw [← ho]
        cases o <;> rfl
      rw [hk] at inv
      rcases o with _ | e
      · simp only [bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hj]
        exact inv
      · step as ⟨left1, h1⟩
        step as ⟨j, hj⟩
        refine ⟨by simp [h1, hj]; omega, ?_, by scalar_tac⟩
        rw [h1, hj]
        simpa [modelRowOf] using inv
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · exact ⟨by simp, by simp [modelRowsOf, Calculus.Model.narrow]⟩

/-- The operator's list met with a project's, for every pair of lists. -/
theorem model_narrow_implements (operator : Slice native.model.Row)
    (project : Option (Slice native.model.Row)) (keep : U64) :
    native.model.narrow operator project keep ⦃ r =>
      r.val.map modelRowOf =
        Calculus.Model.narrow (modelRowsOf operator) (project.map modelRowsOf) keep.val ⦄ :=
  model_narrow_loop_spec operator project keep

@[step]
theorem model_own_implements (s : native.model.Session) (allowed : Slice native.model.Row) :
    native.model.own s allowed ⦃ r =>
      effortsOf r = Calculus.Model.own (modelSessionOf s) (modelRowsOf allowed) ⦄ := by
  unfold native.model.own Calculus.Model.own
  step as ⟨o, ho⟩
  have hm : (modelSessionOf s).model = s.model.val := rfl
  rw [hm, ← ho]
  rcases o with _ | e <;> simp [WP.spec_ok, modelSessionOf]

@[step]
theorem model_usable_implements (s : native.model.Session) (allowed : Slice native.model.Row)
    (model : U64) :
    native.model.usable s allowed model ⦃ r =>
      r.map effortsOf =
        Calculus.Model.usable (modelSessionOf s) (modelRowsOf allowed) model.val ⦄ := by
  unfold native.model.usable Calculus.Model.usable
  have hm : (modelSessionOf s).model = s.model.val := rfl
  rw [hm]
  split
  · rename_i he
    step as ⟨e, hh⟩
    rw [ite_eq_left ((u64_eq _ _).mp he)]
    simp [hh]
  · rename_i he
    rw [ite_eq_right (fun h => he ((u64_eq _ _).mpr h))]
    step as ⟨o, ho⟩
    rw [← ho]
    rcases o with _ | e
    · simp [WP.spec_ok]
    · simp only [Option.map_some, Option.bind_some]
      step as ⟨b, hb⟩
      rw [← hb]
      cases b <;> simp [WP.spec_ok]

/-- The loop: the other allowed rows, in order. -/
theorem model_others_loop_spec (s : native.model.Session) (allowed : Slice native.model.Row) :
    native.model.others_loop s allowed (alloc.vec.Vec.new native.model.Row) 0#usize
      ⦃ r => r.val.map modelRowOf =
        Calculus.Model.others (modelSessionOf s) (modelRowsOf allowed) ⦄ := by
  unfold native.model.others_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec native.model.Row × Usize => allowed.val.length - p.2.val)
    (fun p : alloc.vec.Vec native.model.Row × Usize =>
      p.1.val.length ≤ p.2.val ∧
      p.1.val.map modelRowOf ++ ((allowed.val.drop p.2.val).map modelRowOf).filterMap
        (Calculus.Model.otherRow (modelSessionOf s) (modelRowsOf allowed)) =
      Calculus.Model.others (modelSessionOf s) (modelRowsOf allowed))
  · rintro ⟨names, i⟩ ⟨hlen, inv⟩
    unfold native.model.others_loop.body
    dsimp only at hlen inv ⊢
    split
    · have hil : i.val < allowed.val.length := by scalar_tac
      have hroom : names.val.length < Usize.max := by scalar_tac
      step as ⟨x, hx⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.filterMap_cons] at inv
      have hm : (modelRowOf x).model = x.model.val := rfl
      have hs : (modelSessionOf s).model = s.model.val := rfl
      by_cases he : x.model = s.model
      · have hk : Calculus.Model.otherRow (modelSessionOf s) (modelRowsOf allowed)
            (modelRowOf x) = none := by
          unfold Calculus.Model.otherRow
          rw [hm, hs]
          exact ite_eq_left ((u64_eq _ _).mp he)
        rw [hk] at inv
        have hb : (x.model != s.model) = false := by simp [he]
        simp only [hb, Bool.false_eq_true, ↓reduceIte, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hj]
        exact inv
      · have hb : (x.model != s.model) = true := by simpa [bne_iff_ne] using he
        simp only [hb, ↓reduceIte]
        step as ⟨o, ho⟩
        have hk : Calculus.Model.otherRow (modelSessionOf s) (modelRowsOf allowed)
            (modelRowOf x) = o.map fun e => ⟨x.model.val, effortsOf e⟩ := by
          unfold Calculus.Model.otherRow
          rw [hm, hs, ite_eq_right (fun h => he ((u64_eq _ _).mpr h)), ← ho]
          cases o <;> rfl
        rw [hk] at inv
        rcases o with _ | e
        · simp only [bind_tc_ok]
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hj]
          exact inv
        · step as ⟨names1, h1⟩
          step as ⟨j, hj⟩
          refine ⟨by simp [h1, hj]; omega, ?_, by scalar_tac⟩
          rw [h1, hj]
          simpa [modelRowOf] using inv
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · exact ⟨by simp, by simp [modelRowsOf, Calculus.Model.others]⟩

@[step]
theorem model_others_implements (s : native.model.Session) (allowed : Slice native.model.Row) :
    native.model.others s allowed ⦃ r =>
      r.val.map modelRowOf =
        Calculus.Model.others (modelSessionOf s) (modelRowsOf allowed) ⦄ :=
  model_others_loop_spec s allowed

@[step]
theorem model_pick_implements (spawn profile : Option U64) (s : native.model.Session)
    (allowed : Slice native.model.Row) (strict : Bool) :
    native.model.model spawn profile s allowed strict ⦃ r =>
      pickedOf r = Calculus.Model.pickModel (spawn.map (·.val)) (profile.map (·.val))
        (modelSessionOf s) (modelRowsOf allowed) strict ⦄ := by
  unfold native.model.model Calculus.Model.pickModel
  rcases spawn with _ | a
  · rcases profile with _ | b
    · simp only [Option.map_none]
      step as ⟨e, he⟩
      simp [pickedOf, he, modelSourceOf, modelSessionOf]
    · simp only [Option.map_none, Option.map_some]
      step as ⟨o, ho⟩
      rw [← ho]
      rcases o with _ | e
      · simp only [Option.map_none]
        cases strict
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨e, he⟩
          simp [pickedOf, he, modelSourceOf, modelSessionOf]
        · simp [WP.spec_ok, pickedOf, unallowedOf]
      · simp [WP.spec_ok, pickedOf, modelSourceOf]
  · simp only [Option.map_some]
    step as ⟨o, ho⟩
    rw [← ho]
    rcases o with _ | e <;> simp [WP.spec_ok, pickedOf, unallowedOf, modelSourceOf]

@[step]
theorem model_inherited_implements (s : native.model.Session) (model : U64)
    (set : native.model.efforts.Efforts) :
    native.model.inherited s model set ⦃ r =>
      sentOf r = Calculus.Model.inherited (modelSessionOf s) model.val (effortsOf set) ⦄ := by
  unfold native.model.inherited Calculus.Model.inherited
  have hm : (modelSessionOf s).model = s.model.val := rfl
  have he : (modelSessionOf s).effort = statedOf s.effort := rfl
  have hu : (effortsOf set).unset = set.unset := rfl
  rw [hm, he, hu]
  split
  · rename_i h
    rw [ite_eq_left ((u64_eq _ _).mp h)]
    simp [WP.spec_ok, sentOf]
  · rename_i h
    rw [ite_eq_right (fun e => h ((u64_eq _ _).mpr e))]
    step as ⟨b, hb⟩
    rw [← hb]
    cases b
    · simp only [Bool.false_eq_true, ↓reduceIte]
      cases hun : set.unset
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨r, hr⟩
        exact hr
      · simp [WP.spec_ok, sentOf]
    · simp [WP.spec_ok, sentOf]

@[step]
theorem model_profiles_implements (profile : native.model.Request) (model : U64) :
    native.model.profiles profile model ⦃ r =>
      r.map statedOf = Calculus.Model.profiles (modelRequestOf profile) model.val ⦄ := by
  unfold native.model.profiles Calculus.Model.profiles modelRequestOf
  rcases profile with ⟨named, effort⟩
  rcases named with _ | n
  · simp [WP.spec_ok]
  · simp only [Option.map_some]
    split
    · rename_i h
      simp [WP.spec_ok, (u64_eq _ _).mp h]
    · rename_i h
      have : n.val ≠ model.val := fun e => h ((u64_eq _ _).mpr e)
      simp [WP.spec_ok, this]

@[step]
theorem model_sent_implements (stated : native.model.efforts.Stated) :
    native.model.sent stated ⦃ r => sentOf r = Calculus.Model.sent (statedOf stated) ⦄ := by
  cases stated <;>
    simp [native.model.sent, WP.spec_ok, sentOf, statedOf, Calculus.Model.sent]

@[step]
theorem model_refused_implements (why : native.model.Unallowed) (s : native.model.Session)
    (allowed : Slice native.model.Row) :
    native.model.refused why s allowed ⦃ r =>
      chosenOf r = Calculus.Model.refusal (unallowedOf why) (modelSessionOf s)
        (modelRowsOf allowed) ⦄ := by
  unfold native.model.refused Calculus.Model.refusal
  step as ⟨e, he⟩
  step as ⟨v, hv⟩
  simp [chosenOf, he, hv]

/-- What a child runs on, for every request, session, list and strictness. -/
theorem model_choose_implements (spawn profile : native.model.Request)
    (s : native.model.Session) (allowed : Slice native.model.Row) (strict : Bool) :
    native.model.choose spawn profile s allowed strict ⦃ r =>
      chosenOf r = Calculus.Model.choose (modelRequestOf spawn) (modelRequestOf profile)
        (modelSessionOf s) (modelRowsOf allowed) strict ⦄ := by
  unfold native.model.choose Calculus.Model.choose
  have hsm : (modelRequestOf spawn).model = spawn.model.map (·.val) := rfl
  have hpm : (modelRequestOf profile).model = profile.model.map (·.val) := rfl
  have hse : (modelRequestOf spawn).effort = spawn.effort.map statedOf := rfl
  rw [hsm, hpm, hse]
  step as ⟨m, hm⟩
  rw [← hm]
  cases m with
  | Refused why =>
    simp only [pickedOf]
    step as ⟨r, hr⟩
    exact hr
  | Use model set source dropped =>
    simp only [pickedOf]
    rcases spawn.effort with _ | stated
    · simp only [Option.map_none]
      step as ⟨o, ho⟩
      rw [← ho]
      rcases o with _ | w
      · simp only [Option.map_none]
        step as ⟨e, he⟩
        simp [chosenOf, he]
      · simp only [Option.map_some]
        step as ⟨b, hb⟩
        rw [← hb]
        cases b
        · simp only [Bool.false_eq_true, ↓reduceIte]
          cases strict
          · simp only [Bool.false_eq_true, ↓reduceIte]
            step as ⟨e, he⟩
            simp [chosenOf, he]
          · simp only [↓reduceIte]
            step as ⟨r, hr⟩
            exact hr
        · simp only [↓reduceIte]
          step as ⟨e, he⟩
          simp [chosenOf, he]
    · simp only [Option.map_some]
      step as ⟨b, hb⟩
      rw [← hb]
      cases b
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨r, hr⟩
        exact hr
      · simp only [↓reduceIte]
        step as ⟨e, he⟩
        simp [chosenOf, he]

end Writfold.Core.Conform
