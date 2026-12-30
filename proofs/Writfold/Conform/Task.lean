import Calculus.Task
import Writfold.Conform.Authority
import Writfold.Conform.Receipt
import Extracted.WritfoldCore.Native.Task

/-!
# Background tasks (#951, #1745)

`native::task` implements `Calculus.Task` for every task, event, permit,
roster and sitting. Starting and killing the process is the host's and is
tested.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def taskKindOf : native.task.Kind → Calculus.Task.Kind
  | .Task => .task
  | .Child => .child
  | .Question => .question

def taskStopperOf : native.task.Stopper → Calculus.Task.Stopper
  | .Agent n => .agent n.val
  | .Operator => .operator

def taskHowOf : native.task.How → Calculus.Task.How
  | .Exit code whole => .exit code.val whole
  | .Stopped who => .stopped (taskStopperOf who)
  | .OwnerEnded => .ownerEnded
  | .SessionEnded => .sessionEnded
  | .Limit => .limit
  | .Lost => .lost
  | .NotStarted => .notStarted

def taskStateOf : native.task.State → Calculus.Task.State
  | .Running => .running
  | .Ended how => .ended (taskHowOf how)

def taskOf (t : native.task.Task) : Calculus.Task.Task :=
  ⟨t.id.val, t.owner.val, taskKindOf t.kind, taskStateOf t.state, t.told, t.marked, t.attended⟩

def taskEventOf : native.task.Event → Calculus.Task.Event
  | .Exit id code whole => .exit id.val code.val whole
  | .Stop id who => .stop id.val (taskStopperOf who)
  | .OwnerEnded owner => .ownerEnded owner.val
  | .SessionEnded => .sessionEnded
  | .NotStarted id => .notStarted id.val
  | .Clock id ran limit => .clock id.val ran.val limit.val

theorem task_u64_val (a b : U64) : a.val = b.val ↔ a = b :=
  ⟨fun h => UScalar.eq_of_val_eq h, fun h => h ▸ rfl⟩

theorem task_after_implements (t : native.task.Task) (e : native.task.Event) :
    native.task.after t e ⦃ s =>
      taskStateOf s = Calculus.Task.after (taskOf t) (taskEventOf e) ⦄ := by
  unfold native.task.after
  cases e with
  | Exit id code whole =>
    by_cases h : id = t.id <;>
      simp [WP.spec_ok, taskStateOf, taskHowOf, taskEventOf, taskOf, Calculus.Task.after, task_u64_val, h]
  | Stop id who =>
    by_cases h : id = t.id <;>
      simp [WP.spec_ok, taskStateOf, taskHowOf, taskEventOf, taskOf, Calculus.Task.after, task_u64_val, h]
  | OwnerEnded owner =>
    by_cases h : owner = t.owner <;>
      simp [WP.spec_ok, taskStateOf, taskHowOf, taskEventOf, taskOf, Calculus.Task.after, task_u64_val, h]
  | SessionEnded =>
    simp [WP.spec_ok, taskStateOf, taskHowOf, taskEventOf, Calculus.Task.after]
  | NotStarted id =>
    by_cases h : id = t.id <;>
      simp [WP.spec_ok, taskStateOf, taskHowOf, taskEventOf, taskOf, Calculus.Task.after, task_u64_val, h]
  | Clock id ran limit =>
    by_cases h : id = t.id
    · by_cases hl : limit.val ≤ ran.val
      · have : ran ≥ limit := by scalar_tac
        simp [WP.spec_ok, taskStateOf, taskHowOf, taskEventOf, taskOf, Calculus.Task.after, h, hl, this]
      · have : ¬ ran ≥ limit := by scalar_tac
        simp [WP.spec_ok, taskStateOf, taskHowOf, taskEventOf, taskOf, Calculus.Task.after, h, hl, this]
    · simp [WP.spec_ok, taskStateOf, taskEventOf, taskOf, Calculus.Task.after, task_u64_val, h]

theorem task_apply_implements (t : native.task.Task) (e : native.task.Event) :
    native.task.apply t e ⦃ r => taskOf r = Calculus.Task.apply (taskOf t) (taskEventOf e) ⦄ := by
  unfold native.task.apply
  cases h : t.state with
  | Running =>
    simp only
    step with task_after_implements as ⟨s, hs⟩
    simp only [Calculus.Task.apply, taskOf, taskStateOf, h] at hs ⊢
    simp [hs]
  | Ended how => simp [WP.spec_ok, Calculus.Task.apply, taskOf, taskStateOf, h]

theorem task_takes_implements (t : native.task.Task) :
    native.task.takes t ⦃ b => b = Calculus.Task.takes (taskOf t) ⦄ := by
  unfold native.task.takes
  cases h : t.state <;> simp [WP.spec_ok, Calculus.Task.takes, taskOf, taskStateOf, h]

theorem task_may_loop_spec (actor : U64) (above : Slice U64) (found : Bool) :
    native.task.may_loop actor above found 0#usize ⦃ r =>
      r = (found || decide (actor.val ∈ above.val.map (·.val))) ⦄ := by
  unfold native.task.may_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => above.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 || decide (actor.val ∈ (above.val.map (·.val)).drop p.2.val)) =
      (found || decide (actor.val ∈ above.val.map (·.val))))
  · rintro ⟨c, i⟩ inv
    unfold native.task.may_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < above.val.length := by scalar_tac
      step as ⟨x, hx⟩
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.map_drop] at inv
      by_cases h : x = actor
      · subst h
        simp only [↓reduceIte, Std.bind_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by omega⟩
        simpa [hj] using inv
      · have hv : actor.val ≠ x.val := fun e => h ((task_u64_val _ _).1 e.symm)
        simp only [h, ↓reduceIte, Std.bind_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by omega⟩
        simpa [hj, hv] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

theorem task_may_implements (actor owner : U64) (above : Slice U64) :
    native.task.may actor owner above ⦃ b =>
      b = Calculus.Task.may actor.val owner.val (above.val.map (·.val)) ⦄ := by
  unfold native.task.may
  apply WP.spec_mono (task_may_loop_spec actor above _)
  intro r hr
  simp [hr, Calculus.Task.may, task_u64_val]

theorem task_lower_implements (project : Option Usize) (operator : Usize) :
    native.task.lower project operator ⦃ r =>
      r.val = Calculus.Task.lower (project.map (·.val)) operator.val ⦄ := by
  unfold native.task.lower
  rcases project with _ | l
  · simp [WP.spec_ok, Calculus.Task.lower]
  · by_cases h : l.val < operator.val
    · have : l < operator := by scalar_tac
      simp [WP.spec_ok, Calculus.Task.lower, h, this]
    · have : ¬ l < operator := by scalar_tac
      simp [WP.spec_ok, Calculus.Task.lower, h, this]

theorem task_writes_loop_spec (binds : Slice native.authority.again.Bind) (found : Bool) :
    native.task.writes_loop binds found 0#usize ⦃ r =>
      r = (found || Calculus.Task.writes (binds.val.map bindOf)) ⦄ := by
  unfold native.task.writes_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => binds.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 || ((binds.val.map bindOf).drop p.2.val).any (·.write)) =
      (found || Calculus.Task.writes (binds.val.map bindOf)))
  · rintro ⟨c, i⟩ inv
    unfold native.task.writes_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < binds.val.length := by scalar_tac
      step as ⟨b, hb⟩
      have hw : (bindOf b).write = b.write := rfl
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hb, List.map_cons, List.any_cons, hw,
        List.map_drop] at inv
      cases h : b.write <;> simp only [h, Bool.false_eq_true, ↓reduceIte, Std.bind_ok] at inv ⊢
      all_goals (step as ⟨j, hj⟩; refine ⟨?_, by omega⟩; simpa [hj] using inv)
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp [Calculus.Task.writes]

theorem task_writes_implements (binds : Slice native.authority.again.Bind) :
    native.task.writes binds ⦃ r => r = Calculus.Task.writes (binds.val.map bindOf) ⦄ := by
  unfold native.task.writes
  apply WP.spec_mono (task_writes_loop_spec binds false)
  intro r hr
  simpa using hr

def taskRoster (roster : Slice native.task.Task) : List Calculus.Task.Task := roster.val.map taskOf

/-- Running tasks, all and the owner's, among those given. -/
def taskCounts (owner : Nat) (l : List Calculus.Task.Task) : Nat × Nat :=
  (Calculus.Task.running l, Calculus.Task.runningFor l owner)

theorem task_counts_cons (owner : Nat) (t : Calculus.Task.Task) (l : List Calculus.Task.Task) :
    taskCounts owner (t :: l) =
      ((taskCounts owner l).1 + (if Calculus.Task.takes t = true then 1 else 0),
       (taskCounts owner l).2 + (if Calculus.Task.takes t = true ∧ t.owner = owner then 1 else 0)) := by
  simp [taskCounts, Calculus.Task.running, Calculus.Task.runningFor, List.countP_cons]

theorem task_running_loop_spec (roster : Slice native.task.Task) (owner : U64) :
    native.task.running_loop roster owner 0#usize 0#usize 0#usize ⦃ r =>
      (r.1.val, r.2.val) = taskCounts owner.val (taskRoster roster) ⦄ := by
  unfold native.task.running_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize × Usize => roster.val.length - p.2.2.val)
    (fun p : Usize × Usize × Usize =>
      p.1.val + (taskCounts owner.val ((taskRoster roster).drop p.2.2.val)).1 =
        (taskCounts owner.val (taskRoster roster)).1 ∧
      p.2.1.val + (taskCounts owner.val ((taskRoster roster).drop p.2.2.val)).2 =
        (taskCounts owner.val (taskRoster roster)).2 ∧
      p.1.val ≤ p.2.2.val ∧ p.2.1.val ≤ p.2.2.val)
  · rintro ⟨all, own, i⟩ ⟨ha, ho, hai, hoi⟩
    unfold native.task.running_loop.body
    dsimp only at ha ho hai hoi ⊢
    split
    · have hil : i.val < roster.val.length := by scalar_tac
      have hmax : roster.val.length ≤ Usize.max := roster.property
      step as ⟨t, ht⟩
      step with task_takes_implements as ⟨b, hb⟩
      have hd : (taskRoster roster).drop i.val = taskOf t :: (taskRoster roster).drop (i.val + 1) := by
        unfold taskRoster
        rw [← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil, ← ht, List.map_cons]
      rw [hd, task_counts_cons, ← hb] at ha ho
      have hown : (taskOf t).owner = owner.val ↔ t.owner = owner := task_u64_val _ _
      cases hbv : b
      · simp only [hbv, Bool.false_eq_true, false_and, ↓reduceIte, Nat.add_zero, Std.bind_ok] at ha ho ⊢
        step as ⟨j, hj⟩
        refine ⟨by rw [hj]; exact ha, by rw [hj]; exact ho, by omega, by omega, by omega⟩
      · simp only [hbv, true_and, ↓reduceIte, hown] at ha ho ⊢
        step as ⟨all2, h2⟩
        by_cases h : t.owner = owner
        · simp only [h, ↓reduceIte] at ho ⊢
          step as ⟨own2, h3⟩
          step as ⟨j, hj⟩
          refine ⟨by rw [hj]; omega, by rw [hj]; omega, by omega, by omega, by omega⟩
        · simp only [h, ↓reduceIte, Nat.add_zero, Std.bind_ok] at ho ⊢
          step as ⟨j, hj⟩
          refine ⟨by rw [hj]; omega, by rw [hj]; exact ho, by omega, by omega, by omega⟩
    · have hn : (taskRoster roster).drop i.val = [] :=
        List.drop_of_length_le (by simp [taskRoster]; scalar_tac)
      rw [hn] at ha ho
      simp [taskCounts, Calculus.Task.running, Calculus.Task.runningFor] at ha ho
      simp [WP.spec_ok, taskCounts, Calculus.Task.running, Calculus.Task.runningFor, ha, ho]
  · simp

theorem task_running_implements (roster : Slice native.task.Task) (owner : U64) :
    native.task.running roster owner ⦃ r =>
      r.1.val = Calculus.Task.running (taskRoster roster) ∧
      r.2.val = Calculus.Task.runningFor (taskRoster roster) owner.val ⦄ := by
  unfold native.task.running
  apply WP.spec_mono (task_running_loop_spec roster owner)
  intro r hr
  simp only [taskCounts, Prod.mk.injEq] at hr
  exact hr

theorem task_highest_loop_spec (roster : Slice native.task.Task) :
    native.task.highest_loop roster 0#u64 0#usize ⦃ r =>
      r.val = Calculus.Task.highest (taskRoster roster) ⦄ := by
  unfold native.task.highest_loop
  apply loop.spec_decr_nat (fun p : U64 × Usize => roster.val.length - p.2.val)
    (fun p : U64 × Usize =>
      ((taskRoster roster).drop p.2.val).foldl (fun h t => max h t.id) p.1.val =
        Calculus.Task.highest (taskRoster roster))
  · rintro ⟨c, i⟩ inv
    unfold native.task.highest_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < roster.val.length := by scalar_tac
      step as ⟨t, ht⟩
      have hd : (taskRoster roster).drop i.val = taskOf t :: (taskRoster roster).drop (i.val + 1) := by
        unfold taskRoster
        rw [← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil, ← ht, List.map_cons]
      rw [hd, List.foldl_cons] at inv
      have hid : (taskOf t).id = t.id.val := rfl
      rw [hid] at inv
      by_cases h : t.id > c
      · have hm : max c.val t.id.val = t.id.val := by
          have : c.val < t.id.val := by scalar_tac
          omega
        rw [hm] at inv
        simp only [h, ↓reduceIte, Std.bind_ok]
        step as ⟨j, hj⟩
        refine ⟨by rw [hj]; exact inv, by omega⟩
      · have hm : max c.val t.id.val = c.val := by
          have : ¬ c.val < t.id.val := by scalar_tac
          omega
        rw [hm] at inv
        simp only [h, ↓reduceIte, Std.bind_ok]
        step as ⟨j, hj⟩
        refine ⟨by rw [hj]; exact inv, by omega⟩
    · have hn : (taskRoster roster).drop i.val = [] :=
        List.drop_of_length_le (by simp [taskRoster]; scalar_tac)
      rw [hn] at inv
      simpa [WP.spec_ok] using inv
  · simp [Calculus.Task.highest]

theorem task_highest_implements (roster : Slice native.task.Task) :
    native.task.highest roster ⦃ r => r.val = Calculus.Task.highest (taskRoster roster) ⦄ := by
  unfold native.task.highest
  exact task_highest_loop_spec roster

theorem task_first_loop_spec (ignored : Slice U64) (taken : alloc.vec.Vec U64) (ht : taken.val = []) :
    native.task.first_loop ignored taken 0#usize ⦃ r => r.val = ignored.val.take 16 ⦄ := by
  unfold native.task.first_loop
  apply loop.spec_decr_nat
    (fun p : alloc.vec.Vec U64 × Usize => ignored.val.length - p.2.val)
    (fun p : alloc.vec.Vec U64 × Usize =>
      p.1.val = ignored.val.take p.2.val ∧ p.2.val ≤ 16 ∧ p.2.val ≤ ignored.val.length)
  · rintro ⟨v, i⟩ ⟨hv, h16, hlen⟩
    unfold native.task.first_loop.body
    dsimp only at hv h16 hlen ⊢
    have hf : native.task.FOLDERS.val = 16 := by simp [native.task.FOLDERS]
    split
    · have hil : i.val < ignored.val.length := by scalar_tac
      split
      · have hi : i.val < 16 := by scalar_tac
        have hroom : v.val.length < Usize.max := by
          have : v.val.length ≤ 16 := by rw [hv, List.length_take]; omega
          scalar_tac
        step as ⟨x, hx⟩
        step as ⟨w, hw⟩
        step as ⟨j, hj⟩
        refine ⟨?_, by omega, by omega, by omega⟩
        rw [hw, hv, hj, List.take_succ_eq_append_getElem hil, hx]
      · have hi : i.val = 16 := by
          have : ¬ i.val < 16 := by scalar_tac
          omega
        simp [WP.spec_ok, hv, hi]
    · have hi : i.val = ignored.val.length := by
        have : ¬ i.val < ignored.val.length := by scalar_tac
        omega
      simp only [WP.spec_ok]
      rw [hv, hi, List.take_length, List.take_of_length_le (by omega)]
  · simp [ht]

theorem task_first_implements (ignored : Slice U64) :
    native.task.first ignored ⦃ r =>
      r.val.map (·.val) = Calculus.Task.first (ignored.val.map (·.val)) ⦄ := by
  unfold native.task.first
  apply WP.spec_mono (task_first_loop_spec ignored _ (by simp))
  intro r hr
  simp [hr, Calculus.Task.first, Calculus.Task.folders, List.map_take]

def taskRefusalOf : native.task.Refusal → Calculus.Task.Refusal
  | .Run b => .run (bindsNoStartOf b)
  | .Outside => .outside
  | .Writes => .writes
  | .OwnerEnded => .ownerEnded
  | .SessionEnded => .sessionEnded
  | .SessionFull => .sessionFull
  | .AgentFull => .agentFull
  | .NoNumber => .noNumber

def taskStartOf : native.task.Launch → Calculus.Task.Start
  | .Started id contained writable network =>
    .started id.val contained (writable.val.map (·.val)) network
  | .Refused why => .refused (taskRefusalOf why)

def taskPlaceOf (p : native.task.Place) : Calculus.Task.Place :=
  ⟨p.owner.val, p.owner_live, p.session_live, ⟨p.limits.session.val, p.limits.agent.val⟩⟩

private theorem task_free_by_open_iff (free_by : Option native.authority.By) :
    (free_by.map byOf = some (.mode .open)) ↔ free_by = some (.Mode .Open) := by
  cases free_by with
  | none => simp
  | some b =>
    cases b with
    | Mode m => cases m <;> simp [byOf, approvalModeOf]
    | _ => simp [byOf]

/-- Whether a command may be left running, for every permit and roster. -/
theorem task_start_implements (held : Slice native.authority.Effect)
    (free_by : Option native.authority.By) (contained : guard.Fact) (ignored : Slice U64)
    (roster : Slice native.task.Task) (p : native.task.Place) :
    native.task.start held free_by contained ignored roster p ⦃ r =>
      taskStartOf r = Calculus.Task.start U64.rMax (held.val.map effectOfKernel)
        (free_by.map byOf) (factTri contained) (ignored.val.map (·.val))
        (taskRoster roster) (taskPlaceOf p) ⦄ := by
  unfold native.task.start Calculus.Task.start
  step with authority_binds_implements as ⟨s, hs⟩
  rw [← hs]
  cases s with
  | Refused why => simp [WP.spec_ok, bindsStartOf, taskStartOf, taskRefusalOf]
  | Free =>
    simp only [bindsStartOf]
    have hopen : free_by.map byOf = some (.mode .open) ↔ free_by = some (.Mode .Open) :=
      task_free_by_open_iff free_by
    cases free_by with
    | none => simp [WP.spec_ok, taskStartOf, taskRefusalOf]
    | some b1 =>
      cases b1 with
      | Mode m =>
        cases m with
        | Confirm => simp [WP.spec_ok, byOf, approvalModeOf, taskStartOf, taskRefusalOf]
        | Auto => simp [WP.spec_ok, byOf, approvalModeOf, taskStartOf, taskRefusalOf]
        | Flow => simp [WP.spec_ok, byOf, approvalModeOf, taskStartOf, taskRefusalOf]
        | Open =>
          simp only [Std.bind_ok, ↓reduceIte, byOf, approvalModeOf, Option.map_some,
            Calculus.Task.admitPlace]
          have hs : (taskPlaceOf p).sessionLive = p.session_live := rfl
          have hl : (taskPlaceOf p).ownerLive = p.owner_live := rfl
          rw [hs, hl]
          cases p.session_live
          · simp [WP.spec_ok, taskStartOf, taskRefusalOf]
          cases p.owner_live
          · simp [WP.spec_ok, taskStartOf, taskRefusalOf]
          simp only [↓reduceIte, Bool.true_eq_false]
          step with task_running_implements as ⟨all, own, hall, hown⟩
          have hsl : (taskPlaceOf p).limits.session = p.limits.session.val := rfl
          have hal : (taskPlaceOf p).limits.agent = p.limits.agent.val := rfl
          have how : (taskPlaceOf p).owner = p.owner.val := rfl
          rw [hsl, hal, how, ← hall, ← hown]
          by_cases hfull : p.limits.session.val ≤ all.val
          · have : all ≥ p.limits.session := by scalar_tac
            simp [WP.spec_ok, taskStartOf, taskRefusalOf, hfull, this]
          have : ¬ all ≥ p.limits.session := by scalar_tac
          simp only [this, hfull, ↓reduceIte]
          by_cases hmine : p.limits.agent.val ≤ own.val
          · have : own ≥ p.limits.agent := by scalar_tac
            simp [WP.spec_ok, taskStartOf, taskRefusalOf, hmine, this]
          have : ¬ own ≥ p.limits.agent := by scalar_tac
          simp only [this, hmine, ↓reduceIte]
          step with task_highest_implements as ⟨last, hlast⟩
          rw [← hlast]
          have hmax : (core.num.U64.MAX).val = U64.rMax := by simp [core.num.U64.MAX]
          by_cases htop : last.val = U64.rMax
          · have : last = core.num.U64.MAX := (task_u64_val _ _).1 (by rw [hmax]; exact htop)
            simp [WP.spec_ok, taskStartOf, taskRefusalOf, this]
          have hne : last ≠ core.num.U64.MAX := fun e => htop (by rw [e, hmax])
          have hroom : last.val + 1 ≤ U64.max := by
            have : last.val ≤ U64.max := by scalar_tac
            have : last.val ≠ U64.max := by
              simp [U64.max, U64.numBits, U64.rMax] at htop ⊢
              exact htop
            omega
          simp only [hne, htop, ↓reduceIte]
          step as ⟨id⟩
          simp_all [taskStartOf]
      | Rule _ | OwnFile | Project | Parent | Reserved | Answer _ | NoOperator | Nobody =>
        simp [WP.spec_ok, byOf, taskStartOf, taskRefusalOf]
  | Contained write network binds =>
    simp only [bindsStartOf]
    step with task_writes_implements as ⟨w, hw⟩
    have hdv : (alloc.vec.Vec.deref binds).val = binds.val := by simp [alloc.vec.Vec.deref]
    rw [hdv] at hw
    rw [← hw]
    cases w
    swap
    · simp [WP.spec_ok, taskStartOf, taskRefusalOf]
    simp only [Bool.false_eq_true, ↓reduceIte, Calculus.Task.admitPlace]
    have hs : (taskPlaceOf p).sessionLive = p.session_live := rfl
    have hl : (taskPlaceOf p).ownerLive = p.owner_live := rfl
    rw [hs, hl]
    cases p.session_live
    · simp [WP.spec_ok, taskStartOf, taskRefusalOf]
    cases p.owner_live
    · simp [WP.spec_ok, taskStartOf, taskRefusalOf]
    simp only [↓reduceIte, Bool.true_eq_false]
    step with task_running_implements as ⟨all, own, hall, hown⟩
    have hsl : (taskPlaceOf p).limits.session = p.limits.session.val := rfl
    have hal : (taskPlaceOf p).limits.agent = p.limits.agent.val := rfl
    have how : (taskPlaceOf p).owner = p.owner.val := rfl
    rw [hsl, hal, how, ← hall, ← hown]
    by_cases hfull : p.limits.session.val ≤ all.val
    · have : all ≥ p.limits.session := by scalar_tac
      simp [WP.spec_ok, taskStartOf, taskRefusalOf, hfull, this]
    have : ¬ all ≥ p.limits.session := by scalar_tac
    simp only [this, hfull, ↓reduceIte]
    by_cases hmine : p.limits.agent.val ≤ own.val
    · have : own ≥ p.limits.agent := by scalar_tac
      simp [WP.spec_ok, taskStartOf, taskRefusalOf, hmine, this]
    have : ¬ own ≥ p.limits.agent := by scalar_tac
    simp only [this, hmine, ↓reduceIte]
    step with task_highest_implements as ⟨last, hlast⟩
    rw [← hlast]
    have hmax : (core.num.U64.MAX).val = U64.rMax := by simp [core.num.U64.MAX]
    by_cases htop : last.val = U64.rMax
    · have : last = core.num.U64.MAX := (task_u64_val _ _).1 (by rw [hmax]; exact htop)
      simp [WP.spec_ok, taskStartOf, taskRefusalOf, this]
    have hne : last ≠ core.num.U64.MAX := fun e => htop (by rw [e, hmax])
    have hroom : last.val + 1 ≤ U64.max := by
      have : last.val ≤ U64.max := by scalar_tac
      have : last.val ≠ U64.max := by
        simp [U64.max, U64.numBits, U64.rMax] at htop ⊢
        exact htop
      omega
    simp only [hne, htop, ↓reduceIte]
    cases write
    · simp only [Bool.false_eq_true, ↓reduceIte, Std.bind_ok]
      step as ⟨id⟩
      simp_all [taskStartOf]
    · simp only [↓reduceIte]
      step with task_first_implements as ⟨taken, htaken⟩
      step as ⟨id⟩
      simp_all [taskStartOf]

theorem task_due_implements (t : native.task.Task) (reader : U64) :
    native.task.due t reader ⦃ b => b = Calculus.Task.due (taskOf t) reader.val ⦄ := by
  unfold native.task.due
  step with task_takes_implements as ⟨b, hb⟩
  have htold : (taskOf t).told = t.told := rfl
  have howner : (taskOf t).owner = t.owner.val := rfl
  unfold Calculus.Task.due
  rw [← hb, htold, howner]
  cases b <;> cases h : t.told <;> simp [WP.spec_ok, task_u64_val]

theorem task_noted_implements (t : native.task.Task) (reader : U64) :
    native.task.noted t reader ⦃ r => taskOf r = Calculus.Task.noted (taskOf t) reader.val ⦄ := by
  unfold native.task.noted
  cases h : t.told
  · simp only [Bool.false_eq_true, ↓reduceIte]
    step with task_due_implements as ⟨b, hb⟩
    simp only [Calculus.Task.noted, taskOf, h, Bool.false_or] at hb ⊢
    simp [hb]
  · simp [WP.spec_ok, Calculus.Task.noted, taskOf, h]

theorem task_resumed_implements (t : native.task.Task) (live : Bool) :
    native.task.resumed t live ⦃ r => taskOf r = Calculus.Task.resumed (taskOf t) live ⦄ := by
  unfold native.task.resumed
  cases live <;> cases h : t.state <;>
    simp [WP.spec_ok, Calculus.Task.resumed, taskOf, taskStateOf, taskHowOf, h,
      native.task.MAIN, Calculus.Task.main]

theorem task_cover_implements (t : native.task.Task) (run : native.receipt.Cover) :
    native.task.cover t run ⦃ c => coverOf c = Calculus.Task.cover (taskOf t) (coverOf run) ⦄ := by
  unfold native.task.cover
  step with task_takes_implements as ⟨b, hb⟩
  unfold Calculus.Task.cover
  rw [← hb]
  cases b <;> simp [WP.spec_ok, coverOf]

def taskSittingOf : native.task.Sitting → Calculus.Task.Sitting
  | .Terminal => .terminal
  | .Driven => .driven
  | .Headless => .headless

def taskLastOf : native.task.Last → Calculus.Task.Last
  | .ByItself => .byItself
  | .Stopped => .stopped
  | .Failed => .failed

def taskQuietOf (q : native.task.Quiet) : Calculus.Task.Quiet :=
  ⟨taskSittingOf q.sitting, q.idle, taskLastOf q.last, q.wakes.val, q.limit.val, q.on⟩

theorem task_waking_implements (project operator : Bool) :
    native.task.waking project operator ⦃ b => b = Calculus.Task.waking project operator ⦄ := by
  unfold native.task.waking
  cases project <;> simp [WP.spec_ok, Calculus.Task.waking]

theorem task_counts_wake_implements (t : native.task.Task) :
    native.task.counts_wake t ⦃ b => b = Calculus.Task.countsWake (taskOf t) ⦄ := by
  unfold native.task.counts_wake Calculus.Task.countsWake
  cases h : t.attended <;> simp [WP.spec_ok, taskOf, h]

set_option maxHeartbeats 2000000 in
theorem task_wakes_implements (t : native.task.Task) (q : native.task.Quiet) :
    native.task.wakes t q ⦃ b => b = Calculus.Task.wakes (taskOf t) (taskQuietOf q) ⦄ := by
  rcases q with ⟨sitting, idle, last, wakes, limit, on⟩
  have hm : native.task.MAIN.val = Calculus.Task.main := by simp [native.task.MAIN, Calculus.Task.main]
  have hst : (taskOf t).state = taskStateOf t.state := rfl
  have hmk : (taskOf t).marked = t.marked := rfl
  have hat : (taskOf t).attended = t.attended := rfl
  unfold native.task.wakes
  -- The state first, so that whatever reads it in the translation reduces.
  cases hs : t.state <;> (try cases ‹native.task.How›) <;> (try cases ‹native.task.Stopper›)
  all_goals
    cases sitting <;> cases last <;> cases on <;> cases idle <;> cases hmk_v : t.marked <;>
      cases hat_v : t.attended <;>
      simp [WP.spec_ok, Calculus.Task.wakes, taskQuietOf, taskSittingOf, taskLastOf, taskStateOf,
        taskHowOf, taskStopperOf, hs, hst, hmk, hat, hmk_v, hat_v]
  all_goals
    first
    | (step with task_due_implements as ⟨d, hd⟩ <;>
        (try rw [← hs] at hd
         rw [hm] at hd
         change d = Calculus.Task.due (taskOf t) Calculus.Task.main at hd
         cases d <;> (try rw [← hd]) <;> simp [WP.spec_ok]))
    | (by_cases h : wakes.val < limit.val
       · simp only [h, ↓reduceIte, decide_true, Bool.true_and]
         step with task_due_implements as ⟨d, hd⟩ <;>
           (try rw [← hs] at hd
            rw [hm] at hd
            change d = Calculus.Task.due (taskOf t) Calculus.Task.main at hd
            cases d <;> (try rw [← hd]) <;> simp [WP.spec_ok])
       · simp [WP.spec_ok, h])

theorem task_counted_implements (wakes : U32) (byOperator anyUnattended : Bool) :
    native.task.counted wakes byOperator anyUnattended ⦃ r =>
      r.val = Calculus.Task.counted U32.rMax wakes.val byOperator anyUnattended ⦄ := by
  unfold native.task.counted Calculus.Task.counted
  cases byOperator
  swap
  · simp [WP.spec_ok]
  simp only [Bool.false_eq_true, ↓reduceIte]
  cases anyUnattended
  · simp [WP.spec_ok]
  simp only [↓reduceIte, true_and]
  have hmax : (core.num.U32.MAX).val = U32.rMax := by simp [core.num.U32.MAX]
  by_cases h : wakes.val < U32.rMax
  · have : wakes < core.num.U32.MAX := by scalar_tac
    simp only [this, h, ↓reduceIte]
    have hroom : wakes.val + 1 ≤ U32.max := by
      simp [U32.max, U32.numBits, U32.rMax] at h ⊢
      omega
    step as ⟨r⟩
    scalar_tac
  · have : ¬ wakes < core.num.U32.MAX := by scalar_tac
    simp [WP.spec_ok, this, h]

def wakeSourceOf : native.task.WakeSource → Calculus.Task.WakeSource
  | .MarkedTask => .markedTask
  | .HandedOver => .handedOver
  | .OutsideMail => .outsideMail

theorem task_can_wake_any_implements (src : native.task.WakeSource) (enabled idle : Bool)
    (last : native.task.Last) (wakes limit : U32) :
    native.task.can_wake_any src enabled idle last wakes limit ⦃ b =>
      b = Calculus.Task.canWakeAny (wakeSourceOf src) enabled idle (taskLastOf last)
        wakes.val limit.val ⦄ := by
  unfold native.task.can_wake_any Calculus.Task.canWakeAny
  cases last <;> cases enabled <;> cases idle <;>
    simp [taskLastOf, WP.spec_ok]

theorem task_step_wake_implements (wakes : U32) (byOperator woke : Bool) :
    native.task.step_wake wakes byOperator woke ⦃ r =>
      r.val = Calculus.Task.stepWake U32.rMax wakes.val byOperator woke ⦄ := by
  unfold native.task.step_wake Calculus.Task.stepWake
  cases byOperator
  swap
  · simp [WP.spec_ok]
  simp only [Bool.false_eq_true, ↓reduceIte]
  cases woke
  · simp [WP.spec_ok]
  simp only [↓reduceIte, true_and]
  have hmax : (core.num.U32.MAX).val = U32.rMax := by simp [core.num.U32.MAX]
  by_cases h : wakes.val < U32.rMax
  · have : wakes < core.num.U32.MAX := by scalar_tac
    simp only [this, h, ↓reduceIte]
    have hroom : wakes.val + 1 ≤ U32.max := by
      simp [U32.max, U32.numBits, U32.rMax] at h ⊢
      omega
    step as ⟨r⟩
    scalar_tac
  · have : ¬ wakes < core.num.U32.MAX := by scalar_tac
    simp [WP.spec_ok, this, h]

end Writfold.Core.Conform
