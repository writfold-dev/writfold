import Calculus.Approval
import Extracted.WritfoldCore.Native.Approval
import Writfold.Guard
import Writfold.Conform.Words
import Writfold.Conform.Grants
import Writfold.Conform.Run

/-!
# What proceeds, what asks, what an operator's answer can do (#544)

`native::approval` implements `Calculus.Approval` for every mode, class,
standing, answer, standing list, word list and bound. Reading a call's
effects, the mode and the project file, and parsing a command into one
argv, are the host's (tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def approvalModeOf : native.approval.Mode → Calculus.Approval.Mode
  | .Auto => .auto
  | .Confirm => .confirm

def approvalClassOf : native.approval.Class → Calculus.Approval.Class
  | .Observe => .observe
  | .Change => .change
  | .Commit => .commit
  | .Reach => .reach
  | .Outside => .outside

def approvalStandingOf : native.approval.Standing → Calculus.Approval.Standing
  | .Held => .held
  | .Ask => .ask
  | .Off => .off

def approvalAnswerOf : native.approval.Answer → Calculus.Approval.Answer
  | .Once => .once
  | .Session => .session
  | .Refuse => .refuse

def approvalReachOf : native.approval.Reach → Calculus.Approval.Reach
  | .Network => .network
  | .Outside => .outside

def approvalOwedOf : native.approval.Owed → Calculus.Approval.Owed
  | .Clear => .clear
  | .Owing => .owing
  | .Passed => .passed

theorem approvalModeOf_onto (m : Calculus.Approval.Mode) : ∃ r, approvalModeOf r = m := by
  cases m
  exacts [⟨.Auto, rfl⟩, ⟨.Confirm, rfl⟩]

theorem approvalClassOf_onto (c : Calculus.Approval.Class) : ∃ r, approvalClassOf r = c := by
  cases c
  exacts [⟨.Observe, rfl⟩, ⟨.Change, rfl⟩, ⟨.Commit, rfl⟩, ⟨.Reach, rfl⟩, ⟨.Outside, rfl⟩]

theorem approvalStandingOf_onto (s : Calculus.Approval.Standing) :
    ∃ r, approvalStandingOf r = s := by
  cases s
  exacts [⟨.Held, rfl⟩, ⟨.Ask, rfl⟩, ⟨.Off, rfl⟩]

theorem approvalAnswerOf_onto (a : Calculus.Approval.Answer) : ∃ r, approvalAnswerOf r = a := by
  cases a
  exacts [⟨.Once, rfl⟩, ⟨.Session, rfl⟩, ⟨.Refuse, rfl⟩]

theorem approvalReachOf_onto (a : Calculus.Approval.Reach) : ∃ r, approvalReachOf r = a := by
  cases a
  exacts [⟨.Network, rfl⟩, ⟨.Outside, rfl⟩]

theorem approvalOwedOf_onto (a : Calculus.Approval.Owed) : ∃ r, approvalOwedOf r = a := by
  cases a
  exacts [⟨.Clear, rfl⟩, ⟨.Owing, rfl⟩, ⟨.Passed, rfl⟩]

/-- The effective standing, for every mode, class and declared standing. -/
@[step]
theorem approval_standing_implements (m : native.approval.Mode) (c : native.approval.Class)
    (s : native.approval.Standing) :
    native.approval.standing m c s ⦃ r =>
      approvalStandingOf r = Calculus.Approval.standing (approvalModeOf m) (approvalClassOf c)
        (approvalStandingOf s) ⦄ := by
  unfold native.approval.standing
  cases m <;> cases c <;> cases s <;>
    simp [WP.spec_ok, approvalStandingOf, approvalModeOf, approvalClassOf,
      Calculus.Approval.standing]

/-- The standing when a project and the operator each say one. -/
@[step]
theorem approval_effective_implements (p o : native.approval.Standing) :
    native.approval.effective p o ⦃ r =>
      approvalStandingOf r = Calculus.Approval.effective (approvalStandingOf p)
        (approvalStandingOf o) ⦄ := by
  unfold native.approval.effective
  cases p <;> cases o <;>
    simp [WP.spec_ok, approvalStandingOf, Calculus.Approval.effective, Calculus.Approval.Standing.rank]

/-- Whether a project file may declare a standing. -/
@[step]
theorem approval_project_ok_implements (s : native.approval.Standing) :
    native.approval.project_ok s ⦃ b => b = Calculus.Approval.projectOk (approvalStandingOf s) ⦄ := by
  unfold native.approval.project_ok
  cases s <;> simp [WP.spec_ok, approvalStandingOf, Calculus.Approval.projectOk]

/-- What a standing decides. -/
@[step]
theorem approval_decision_implements (s : native.approval.Standing) :
    native.approval.decision s ⦃ d => decisionOf d = Calculus.Approval.Standing.decision (approvalStandingOf s) ⦄ := by
  cases s <;> simp [native.approval.decision, WP.spec_ok, decisionOf, approvalStandingOf,
    Calculus.Approval.Standing.decision]

theorem approval_combine_join (x y : guard.Decision) :
    decisionOf (Core.Guard.combineOf x y) = Calculus.Decision.join (decisionOf x) (decisionOf y) := by
  cases x <;> cases y <;> rfl

/-- The loop: the site's decision joined with every standing's, in order. -/
theorem approval_need_loop_spec (stands : Slice native.approval.Standing) (d : guard.Decision) :
    native.approval.need_loop stands d 0#usize ⦃ r =>
      decisionOf r = (stands.val.map approvalStandingOf).foldl
        (fun acc s => Calculus.Decision.join acc s.decision) (decisionOf d) ⦄ := by
  unfold native.approval.need_loop
  apply loop.spec_decr_nat (fun p : guard.Decision × Usize => stands.val.length - p.2.val)
    (fun p : guard.Decision × Usize =>
      ((stands.val.drop p.2.val).map approvalStandingOf).foldl
        (fun acc s => Calculus.Decision.join acc s.decision) (decisionOf p.1) =
      (stands.val.map approvalStandingOf).foldl
        (fun acc s => Calculus.Decision.join acc s.decision) (decisionOf d))
  · rintro ⟨c, i⟩ inv
    unfold native.approval.need_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < stands.val.length := by scalar_tac
      step as ⟨row, hx⟩
      step with approval_decision_implements as ⟨dd, hd⟩
      step with Core.Guard.combine_spec as ⟨v, hv⟩
      step as ⟨j, hj⟩
      rw [List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.foldl_cons] at inv
      refine ⟨?_, by scalar_tac⟩
      have hvj : decisionOf v = Calculus.Decision.join (decisionOf c) (approvalStandingOf row).decision := by
        rw [hv, approval_combine_join, hd]
      simpa [hj, hvj] using inv
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- What a call needs, for every site decision, standing list and operator. -/
theorem approval_need_implements (site : guard.Decision) (stands : Slice native.approval.Standing)
    (present : Bool) :
    native.approval.need site stands present ⦃ r =>
      decisionOf r = Calculus.Approval.need (decisionOf site) (stands.val.map approvalStandingOf)
        present ⦄ := by
  unfold native.approval.need
  step with approval_need_loop_spec as ⟨d, hd⟩
  unfold Calculus.Approval.need Calculus.Approval.hold
  rw [← hd]
  cases d <;> cases present <;> simp [WP.spec_ok, decisionOf]

/-- What an answer does to a decision. -/
theorem approval_settle_implements (d : guard.Decision) (a : Option native.approval.Answer) :
    native.approval.settle d a ⦃ r =>
      decisionOf r = Calculus.Approval.settle (decisionOf d) (a.map approvalAnswerOf) ⦄ := by
  unfold native.approval.settle
  cases d <;> rcases a with _ | x <;> (try cases x) <;>
    simp [WP.spec_ok, decisionOf, approvalAnswerOf, Calculus.Approval.settle]

/-- The loop: the words compared one by one from an index. -/
theorem approval_prefix_loop_spec (words argv : Slice U64)
    (h : words.val.length ≤ argv.val.length) (same : Bool) :
    native.approval.prefix_loop words argv same 0#usize ⦃ r =>
      r = (same && Calculus.Approval.isPrefix (words.val.map (·.val)) (argv.val.map (·.val))) ⦄ := by
  unfold native.approval.prefix_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => words.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 && Calculus.Approval.isPrefix ((words.val.drop p.2.val).map (·.val))
        ((argv.val.drop p.2.val).map (·.val))) =
      (same && Calculus.Approval.isPrefix (words.val.map (·.val)) (argv.val.map (·.val))))
  · rintro ⟨c, i⟩ inv
    unfold native.approval.prefix_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < words.val.length := by scalar_tac
      have hia : i.val < argv.val.length := by scalar_tac
      step as ⟨x, hx⟩
      step as ⟨y, hy⟩
      rw [List.drop_eq_getElem_cons hil, List.drop_eq_getElem_cons hia, ← hx, ← hy,
        List.map_cons, List.map_cons] at inv
      simp only [Calculus.Approval.isPrefix] at inv
      by_cases hxy : x = y
      · subst hxy
        simp only [bne_self_eq_false, Bool.false_eq_true, ↓reduceIte, WP.spec_ok, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj] using inv
      · have hne : (x != y) = true := by simpa [bne_iff_ne] using hxy
        have hv : x.val ≠ y.val := by
          intro e
          apply hxy
          exact UScalar.eq_of_val_eq e
        simp only [hne, ↓reduceIte, WP.spec_ok, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simp [hj, ← inv, hv]
    · rw [List.drop_of_length_le (by scalar_tac)] at inv
      simpa [WP.spec_ok, Calculus.Approval.isPrefix] using inv
  · simp

theorem isPrefix_length (a b : List Nat) (h : Calculus.Approval.isPrefix a b = true) :
    a.length ≤ b.length := by
  rw [Calculus.Approval.isPrefix_iff] at h
  obtain ⟨r, rfl⟩ := h
  simp

/-- Whether the words begin the command, for every word list. -/
theorem approval_prefix_implements (words argv : Slice U64) :
    native.approval.prefix words argv ⦃ b =>
      b = Calculus.Approval.isPrefix (words.val.map (·.val)) (argv.val.map (·.val)) ⦄ := by
  unfold native.approval.prefix
  dsimp only
  split
  · rename_i hlt
    have : ¬ words.val.length ≤ argv.val.length := by scalar_tac
    have hf : Calculus.Approval.isPrefix (words.val.map (·.val)) (argv.val.map (·.val)) = false := by
      by_contra hc
      have := isPrefix_length _ _ (by simpa using hc)
      simp at this
      exact absurd this ‹_›
    simp [WP.spec_ok, hf]
  · rename_i hle
    have hl : words.val.length ≤ argv.val.length := by scalar_tac
    apply WP.spec_mono (approval_prefix_loop_spec words argv hl true)
    intro r hr
    simpa using hr

/-- Whether a session approval covers a call, for every reach, word list
and command. -/
theorem approval_covers_implements (g c : native.approval.Reach) (gl l : Bool) (words : Slice U64)
    (argv : Option (Slice U64)) :
    native.approval.covers g gl words c l argv ⦃ b =>
      b = Calculus.Approval.covers (approvalReachOf g) gl (words.val.map (·.val)) (approvalReachOf c) l
        (argv.map fun a => a.val.map (·.val)) ⦄ := by
  unfold native.approval.covers
  rcases argv with _ | a
  · simp [WP.spec_ok, Calculus.Approval.covers]
  · simp only
    step as ⟨e, he⟩
    split
    · rename_i hb
      have hw : words.val = [] := by simpa [he] using hb
      simp [WP.spec_ok, Calculus.Approval.covers, hw]
    · rename_i hb
      have hw : words.val ≠ [] := by simpa [he] using hb
      by_cases hn : words.val.length = a.val.length
      all_goals
        have hl : (Slice.len words = Slice.len a) ↔ words.val.length = a.val.length := by
          constructor <;> intro e <;> scalar_tac
        cases g <;> cases c <;> cases gl <;> cases l <;>
          first
          | (simp [WP.spec_ok, Calculus.Approval.covers, approvalReachOf, hw, hn, hl]; done)
          | (simp only [↓reduceIte, Bool.false_eq_true, reduceCtorEq, hn, hl, decide_true, decide_false]
             apply WP.spec_mono (approval_prefix_implements words a); intro r hr
             simp [Calculus.Approval.covers, approvalReachOf, hw, hn, hr])

def folderOf (f : native.approval.Folder) : Calculus.Approval.Folder :=
  ⟨f.path.val.map (·.val), f.write, f.secret⟩

def pathsOf (granted : Slice (alloc.vec.Vec U64)) : List (List Nat) :=
  granted.val.map fun p => p.val.map (·.val)

/-- Which folders a session approval may be given for. -/
theorem approval_grantable_implements (f : native.approval.Folder) :
    native.approval.grantable f ⦃ b => b = Calculus.Approval.grantable (folderOf f) ⦄ := by
  unfold native.approval.grantable
  cases hw : f.write <;> simp [WP.spec_ok, Calculus.Approval.grantable, folderOf, hw]

/-- The loop: one granted folder after another, by whole components. -/
theorem approval_within_loop_spec (granted : Slice (alloc.vec.Vec U64)) (path : Slice U64)
    (found : Bool) :
    native.approval.within_loop granted path found 0#usize ⦃ r =>
      r = (found || Calculus.Approval.within (pathsOf granted) (path.val.map (·.val))) ⦄ := by
  unfold native.approval.within_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => granted.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 || Calculus.Approval.within ((pathsOf granted).drop p.2.val) (path.val.map (·.val))) =
      (found || Calculus.Approval.within (pathsOf granted) (path.val.map (·.val))))
  · rintro ⟨c, i⟩ inv
    unfold native.approval.within_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < granted.val.length := by scalar_tac
      step as ⟨v, hv⟩
      step with approval_prefix_implements as ⟨begins, hb⟩
      have hd : (pathsOf granted).drop i.val =
          (v.val.map (·.val)) :: (pathsOf granted).drop (i.val + 1) := by
        rw [hv]; unfold pathsOf
        rw [← List.map_drop, ← List.map_drop, List.drop_eq_getElem_cons hil, List.map_cons]
      rw [hd] at inv
      simp only [Calculus.Approval.within, List.any_cons] at inv
      have hb' : begins = Calculus.Approval.isPrefix (v.val.map (·.val)) (path.val.map (·.val)) := by
        simpa [alloc.vec.Vec.deref] using hb
      cases hbg : begins
      · rw [← hb', hbg] at inv
        simp only [Bool.false_eq_true, ↓reduceIte, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj, Calculus.Approval.within] using inv
      · rw [← hb', hbg] at inv
        simp only [↓reduceIte]
        step as ⟨e, he⟩
        cases hem : e
        · have hne : v.val ≠ [] := by
            intro h; simp_all [alloc.vec.Vec.deref]
          simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨j, hj⟩
          refine ⟨?_, by scalar_tac⟩
          have key : (v.val.map (·.val)).isEmpty = false := by simp [hne]
          rw [key] at inv
          simp only [hj, Calculus.Approval.within, Bool.not_false, Bool.true_and, Bool.and_true,
            Bool.true_or, Bool.or_true] at inv ⊢
          exact inv
        · have hnil : v.val = [] := by simpa [he, alloc.vec.Vec.deref] using hem
          simp only [↓reduceIte, bind_tc_ok]
          step as ⟨j, hj⟩
          refine ⟨?_, by scalar_tac⟩
          have key : (v.val.map (·.val)).isEmpty = true := by simp [hnil]
          rw [key] at inv
          simp only [hj, Calculus.Approval.within, Bool.not_true, Bool.false_and,
            Bool.false_or] at inv ⊢
          exact inv
    · rw [List.drop_of_length_le (by simp [pathsOf]; scalar_tac)] at inv
      simpa [WP.spec_ok, Calculus.Approval.within] using inv
  · simp

/-- Whether a path is a granted folder or lies under one, for every input. -/
theorem approval_within_implements (granted : Slice (alloc.vec.Vec U64)) (path : Slice U64) :
    native.approval.within granted path ⦃ r =>
      r = Calculus.Approval.within (pathsOf granted) (path.val.map (·.val)) ⦄ := by
  unfold native.approval.within
  apply WP.spec_mono (approval_within_loop_spec granted path false)
  intro r hr
  simpa using hr

/-- Whether one approved folder covers, as the model reads it. -/
def heldFolder (granted stays : Slice (alloc.vec.Vec U64)) (lasting : Bool)
    (f : Calculus.Approval.Folder) : Bool :=
  Calculus.Approval.grantable f &&
    (if lasting then Calculus.Approval.within (pathsOf stays) f.path
     else Calculus.Approval.within (pathsOf granted) f.path ||
       Calculus.Approval.within (pathsOf stays) f.path)

/-- Whether the approved folders cover one folder. -/
theorem approval_covered_implements (granted stays : Slice (alloc.vec.Vec U64))
    (f : native.approval.Folder) (lasting : Bool) :
    native.approval.covered granted stays f lasting ⦃ b =>
      b = heldFolder granted stays lasting (folderOf f) ⦄ := by
  unfold native.approval.covered
  step with approval_grantable_implements as ⟨o, ho⟩
  unfold native.approval.within
  step with approval_within_loop_spec as ⟨brief, hb⟩
  step with approval_within_loop_spec as ⟨kept, hk⟩
  have hb' : brief = Calculus.Approval.within (pathsOf granted) (folderOf f).path := by
    simpa [alloc.vec.Vec.deref, folderOf] using hb
  have hk' : kept = Calculus.Approval.within (pathsOf stays) (folderOf f).path := by
    simpa [alloc.vec.Vec.deref, folderOf] using hk
  unfold heldFolder
  rw [← ho, ← hb', ← hk']
  cases lasting <;> cases brief <;> cases o <;> simp [WP.spec_ok]

theorem approval_covers_folders_loop_spec (granted stays : Slice (alloc.vec.Vec U64))
    (asked : Slice native.approval.Folder) (lasting : Bool) :
    native.approval.covers_folders_loop granted stays asked lasting true 0#usize ⦃ r =>
      r = (asked.val.map folderOf).all (heldFolder granted stays lasting) ⦄ := by
  unfold native.approval.covers_folders_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => asked.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 && ((asked.val.map folderOf).drop p.2.val).all (heldFolder granted stays lasting)) =
      (asked.val.map folderOf).all (heldFolder granted stays lasting))
  · rintro ⟨c, i⟩ inv
    unfold native.approval.covers_folders_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < asked.val.length := by scalar_tac
      step as ⟨f, hf⟩
      step with approval_covered_implements as ⟨b, hb⟩
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hf, List.map_cons, List.all_cons,
        ← hb, List.map_drop] at inv
      cases b <;> simp only [Bool.false_eq_true, ↓reduceIte, bind_tc_ok] <;>
        step as ⟨j, hj⟩ <;> refine ⟨?_, by scalar_tac⟩ <;> simpa [hj] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- Whether the approved folders cover a call's folders, for every list. -/
theorem approval_covers_folders_implements (granted stays : Slice (alloc.vec.Vec U64))
    (asked : Slice native.approval.Folder) (lasting : Bool) :
    native.approval.covers_folders granted stays asked lasting ⦃ b =>
      b = Calculus.Approval.coversFolders (pathsOf granted) (pathsOf stays) (asked.val.map folderOf)
        lasting ⦄ := by
  unfold native.approval.covers_folders
  step as ⟨e, he⟩
  cases hem : e
  · have hne : asked.val ≠ [] := by
      intro h; simp_all
    simp only [Bool.false_eq_true, ↓reduceIte]
    apply WP.spec_mono (approval_covers_folders_loop_spec granted stays asked lasting)
    intro r hr
    have held : heldFolder granted stays lasting = fun f => Calculus.Approval.grantable f &&
        (if lasting then Calculus.Approval.within (pathsOf stays) f.path
         else Calculus.Approval.within (pathsOf granted) f.path ||
           Calculus.Approval.within (pathsOf stays) f.path) := rfl
    rw [hr, held]
    simp [Calculus.Approval.coversFolders, hne]
  · have hnil : asked.val = [] := by simpa [he] using hem
    simp [WP.spec_ok, Calculus.Approval.coversFolders, hnil]

theorem approval_named_loop_spec (granted : Slice U64) (host : U64) :
    native.approval.named_loop granted host false 0#usize ⦃ r =>
      r = decide (host.val ∈ granted.val.map (·.val)) ⦄ := by
  unfold native.approval.named_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => granted.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 || decide (host.val ∈ (granted.val.map (·.val)).drop p.2.val)) =
      decide (host.val ∈ granted.val.map (·.val)))
  · rintro ⟨c, i⟩ inv
    unfold native.approval.named_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < granted.val.length := by scalar_tac
      step as ⟨x, hx⟩
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hx, List.map_cons,
        List.map_drop] at inv
      by_cases h : x = host
      · subst h
        simp only [↓reduceIte, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj] using inv
      · have hv : host.val ≠ x.val := by
          intro e
          apply h
          scalar_tac
        simp only [h, ↓reduceIte, bind_tc_ok]
        step as ⟨j, hj⟩
        refine ⟨?_, by scalar_tac⟩
        simpa [hj, hv] using inv
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- Whether a host is one of the approved, for every list. -/
theorem approval_named_implements (granted : Slice U64) (host : U64) :
    native.approval.named granted host ⦃ r =>
      r = decide (host.val ∈ granted.val.map (·.val)) ⦄ := by
  unfold native.approval.named
  exact approval_named_loop_spec granted host

/-- Whether an approved host covers, as the model reads it. -/
def heldHost (granted stays : Slice U64) (lasting : Bool) (h : Nat) : Bool :=
  if lasting then decide (h ∈ stays.val.map (·.val))
  else decide (h ∈ granted.val.map (·.val)) || decide (h ∈ stays.val.map (·.val))

theorem approval_covers_hosts_loop_spec (granted stays asked : Slice U64) (lasting : Bool) :
    native.approval.covers_hosts_loop granted stays asked lasting true 0#usize ⦃ r =>
      r = (asked.val.map (·.val)).all (heldHost granted stays lasting) ⦄ := by
  unfold native.approval.covers_hosts_loop
  apply loop.spec_decr_nat (fun p : Bool × Usize => asked.val.length - p.2.val)
    (fun p : Bool × Usize =>
      (p.1 && ((asked.val.map (·.val)).drop p.2.val).all (heldHost granted stays lasting)) =
      (asked.val.map (·.val)).all (heldHost granted stays lasting))
  · rintro ⟨c, i⟩ inv
    unfold native.approval.covers_hosts_loop.body
    dsimp only at inv ⊢
    split
    · have hil : i.val < asked.val.length := by scalar_tac
      step as ⟨x, hx⟩
      unfold native.approval.named
      step with approval_named_loop_spec as ⟨brief, hb⟩
      step with approval_named_loop_spec as ⟨kept, hk⟩
      have held : heldHost granted stays lasting x.val =
          (if lasting then kept else brief || kept) := by
        unfold heldHost; rw [hb, hk]
      rw [← List.map_drop, List.drop_eq_getElem_cons hil, ← hx, List.map_cons, List.all_cons,
        held, List.map_drop] at inv
      cases lasting <;> cases brief <;> cases kept
      all_goals simp only [Bool.false_eq_true, ↓reduceIte, Bool.or_self, Bool.or_false,
        Bool.false_or, Bool.true_or, Bool.or_true, Std.bind_ok] at inv ⊢
      all_goals (step as ⟨j, hj⟩; refine ⟨?_, by omega⟩; simpa only [hj, Bool.true_and, Bool.false_and, Bool.and_false, Bool.and_true] using inv)
    · rw [List.drop_of_length_le (by simp; scalar_tac)] at inv
      simpa [WP.spec_ok] using inv
  · simp

/-- Whether the approved hosts cover a call's hosts, for every list. -/
theorem approval_covers_hosts_implements (granted stays asked : Slice U64) (lasting : Bool) :
    native.approval.covers_hosts granted stays asked lasting ⦃ b =>
      b = Calculus.Approval.coversHosts (granted.val.map (·.val)) (stays.val.map (·.val))
        (asked.val.map (·.val)) lasting ⦄ := by
  unfold native.approval.covers_hosts
  step as ⟨e, he⟩
  cases hem : e
  · have hne : asked.val ≠ [] := by
      intro h; simp_all
    simp only [Bool.false_eq_true, ↓reduceIte]
    apply WP.spec_mono (approval_covers_hosts_loop_spec granted stays asked lasting)
    intro r hr
    have held : heldHost granted stays lasting = fun h =>
        if lasting then decide (h ∈ stays.val.map (·.val))
        else decide (h ∈ granted.val.map (·.val)) || decide (h ∈ stays.val.map (·.val)) := rfl
    rw [hr, held]
    simp [Calculus.Approval.coversHosts, hne]
  · have hnil : asked.val = [] := by simpa [he] using hem
    simp [WP.spec_ok, Calculus.Approval.coversHosts, hnil]

/-- Whether a declared prefix passes a command. -/
theorem approval_declared_implements (words : Slice U64) (argv : Option (Slice U64)) :
    native.approval.declared words argv ⦃ b =>
      b = Calculus.Approval.declared (words.val.map (·.val))
        (argv.map fun a => a.val.map (·.val)) ⦄ := by
  unfold native.approval.declared
  rcases argv with _ | a
  · simp [WP.spec_ok, Calculus.Approval.declared]
  · simp only
    step as ⟨e, he⟩
    cases hem : e
    · have hne : words.val ≠ [] := by
        intro h; simp_all
      simp only [Bool.false_eq_true, ↓reduceIte]
      apply WP.spec_mono (approval_prefix_implements words a)
      intro r hr
      simp [Calculus.Approval.declared, hne, hr]
    · have hnil : words.val = [] := by simpa [he] using hem
      simp [WP.spec_ok, Calculus.Approval.declared, hnil]

/-- The rungs the session's approvals clear. -/
theorem approval_session_rungs_implements (folders hosts : Bool) :
    native.approval.session_rungs folders hosts ⦃ a =>
      approvedOf a = Calculus.Approval.sessionRungs folders hosts ⦄ := by
  simp [native.approval.session_rungs, WP.spec_ok, approvedOf, Calculus.Approval.sessionRungs]

/-- What of its parent's cleared rungs a child gets. -/
theorem approval_child_rungs_implements (child : native.grants.Grants)
    (parent : native.run.Approved) :
    native.approval.child_rungs child parent ⦃ a =>
      approvedOf a = Calculus.Approval.childRungs (grantsOf child) (approvedOf parent) ⦄ := by
  unfold native.approval.child_rungs
  rcases parent with ⟨w, n, f, o⟩
  cases w <;> cases n <;> cases f <;>
    simp [WP.spec_ok, approvedOf, Calculus.Approval.childRungs, grantsOf]

/-- Whether the requirement is met after an answer. -/
theorem approval_met_after_implements (met : Bool) (a : Option native.approval.Answer) :
    native.approval.met_after met a ⦃ b =>
      b = Calculus.Approval.metAfter met (a.map approvalAnswerOf) ⦄ := by
  unfold native.approval.met_after
  rcases a with _ | x <;> (try cases x) <;> simp [WP.spec_ok, Calculus.Approval.metAfter]

/-- What an answer does to an owed step. -/
theorem approval_approve_implements (s : native.approval.Owed) (a : Option native.approval.Answer) :
    native.approval.approve s a ⦃ r =>
      approvalOwedOf r = Calculus.Approval.approve (approvalOwedOf s) (a.map approvalAnswerOf) ⦄ := by
  unfold native.approval.approve
  cases s <;> rcases a with _ | x <;> (try cases x) <;>
    simp [WP.spec_ok, approvalOwedOf, approvalAnswerOf, Calculus.Approval.approve]

/-- The step after its rule was judged again with no approval. -/
theorem approval_renew_implements (s : native.approval.Owed) (met : Bool) :
    native.approval.renew s met ⦃ r =>
      approvalOwedOf r = Calculus.Approval.renew (approvalOwedOf s) met ⦄ := by
  unfold native.approval.renew
  cases s <;> cases met <;> simp [WP.spec_ok, approvalOwedOf, Calculus.Approval.renew]

/-- Whether an owed step lets the turn settle. -/
theorem approval_settled_implements (s : native.approval.Owed) :
    native.approval.settled s ⦃ b => b = Calculus.Approval.settled (approvalOwedOf s) ⦄ := by
  cases s <;> simp [native.approval.settled, WP.spec_ok, approvalOwedOf, Calculus.Approval.settled]

end Writfold.Core.Conform
