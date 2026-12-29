import Writfold.Ontology
import Calculus.Ontology
import Calculus.Query
import Writfold.Conform.Words
import Writfold.Conform.WordsVocab

/-!
# The vocabulary checker implements `Calculus.Ontology.check` (#331)

A translated vocabulary names everything by an index; `absVocab σ` reads
each index `x` as the name `σ x`. For any interning `σ` that never gives
two indices one name, the faults `ontology.candidates.check` returns,
read through `σ`, are `Calculus.Ontology.check` of the vocabulary read
through `σ`, in its order (`wf_check_implements`; cut at `Usize.max`,
which no list in memory reaches). From that and the calculus's
`check_sound`, `check_complete` and `check_witness`: an empty list is
exactly `WF` (`wf_check_sound`, `wf_check_complete`), each fault returned
holds (`wf_fault_witness`), and the answer does not depend on which
interning was chosen (`wf_alpha_invariant`). The verdict word
`ontology.well_formed` is `Tri.not` of `search` over the faults
(`well_formed_implements`): a vocabulary not read whole is never yes.
-/

open Aeneas Aeneas.Std Result
open writfold_core
open Writfold.Core.Ontology

namespace Writfold.Core.Conform

section
variable (σ : Nat → String)

/-- A name, as the interning reads it. -/
def nm (x : Usize) : String := σ x.val

/-- An edge, as the interning reads it. -/
def absEdge (p : Usize × Usize) : String × String := (nm σ p.1, nm σ p.2)

def absField (g : ontology.Field) : Calculus.Ontology.FieldDecl where
  key := nm σ g.key
  shape := shapeOf g.shape
  words := g.words.val.map (nm σ)

def absKind (d : ontology.Kind) : Calculus.Ontology.KindDecl where
  «name» := nm σ d.name
  parent := d.parent.map (nm σ)
  lifecycle := d.lifecycle.map (nm σ)
  required := []
  fields := d.fields.val.map (absField σ)

def absRelation (d : ontology.Relation) : Calculus.Ontology.RelationDecl where
  «name» := nm σ d.name
  src := d.src.map (fun e => e.val.map (nm σ))
  dst := d.dst.map (fun e => e.val.map (nm σ))
  each := none
  lifecycle := d.lifecycle.map (nm σ)

def absLife (d : ontology.Lifecycle) : Calculus.Ontology.LifeDecl where
  «name» := nm σ d.name
  states := d.states.val.map (nm σ)
  edges := d.edges.val.map (absEdge σ)
  past := d.past.val.map (absEdge σ)
  final := d.finals.val.map (nm σ)
  needs := d.needs.val.map (fun p => (absEdge σ p, []))

/-- The vocabulary, read through the interning. -/
def absVocab (v : ontology.Vocabulary) : Calculus.Ontology.Vocabulary where
  kinds := v.kinds.val.map (absKind σ)
  relations := v.relations.val.map (absRelation σ)
  lifecycles := v.lifecycles.val.map (absLife σ)
  kindsWhole := v.kinds_whole
  relationsWhole := v.relations_whole
  lifecyclesWhole := v.lifecycles_whole

/-- A fault, read through the interning. -/
def absFault : ontology.Fault → Calculus.Ontology.Fault
  | .KindTwice n => .kindTwice (nm σ n)
  | .RelationTwice n => .relationTwice (nm σ n)
  | .LifecycleTwice n => .lifecycleTwice (nm σ n)
  | .ParentUndeclared k p => .parentUndeclared (nm σ k) (nm σ p)
  | .ChainBroken k => .chainBroken (nm σ k)
  | .KindLifeUndeclared k l => .kindLifeUndeclared (nm σ k) (nm σ l)
  | .RelationLifeUndeclared r l => .relationLifeUndeclared (nm σ r) (nm σ l)
  | .EndEmpty r => .endEmpty (nm σ r)
  | .EndUndeclared r n => .endUndeclared (nm σ r) (nm σ n)
  | .EndTwice r n => .endTwice (nm σ r) (nm σ n)
  | .KeyTwice k key => .keyTwice (nm σ k) (nm σ key)
  | .BoundsInverted k key => .boundsInverted (nm σ k) (nm σ key)
  | .EnumEmpty k key => .enumEmpty (nm σ k) (nm σ key)
  | .EnumTwice k key w => .enumTwice (nm σ k) (nm σ key) (nm σ w)
  | .LifeConflict k a => .lifeConflict (nm σ k) (nm σ a)
  | .StatesEmpty l => .statesEmpty (nm σ l)
  | .StateTwice l s => .stateTwice (nm σ l) (nm σ s)
  | .EdgeUndeclared l a b => .edgeUndeclared (nm σ l) (nm σ a) (nm σ b)
  | .EdgeSelf l s => .edgeSelf (nm σ l) (nm σ s)
  | .EdgeFromFinal l a b => .edgeFromFinal (nm σ l) (nm σ a) (nm σ b)
  | .EdgeTwice l a b => .edgeTwice (nm σ l) (nm σ a) (nm σ b)
  | .FinalUndeclared l s => .finalUndeclared (nm σ l) (nm σ s)
  | .FinalTwice l s => .finalTwice (nm σ l) (nm σ s)
  | .NeedsNotEdge l a b => .needsNotEdge (nm σ l) (nm σ a) (nm σ b)

/-- A parent step, as the interning reads it. -/
def upAbs : vocab.Up → Calculus.Up String
  | .Root => .root
  | .Parent p => .parent (nm σ p)
  | .Unread => .unread

end

/-! ## Transport through an interning that keeps names apart -/

theorem usize_beq (x y : Usize) : (x == y) = decide (x = y) :=
  Bool.eq_iff_iff.mpr (by simp [beq_iff_eq])

theorem usize_beq' (x y : Usize) : (x == y) = decide (y = x) := by
  rw [usize_beq]
  exact Bool.eq_iff_iff.mpr (by simp only [decide_eq_true_eq]; exact eq_comm)

theorem usize_val_eq (x y : Usize) : x.val = y.val ↔ x = y :=
  ⟨UScalar.eq_of_val_eq, fun h => by rw [h]⟩

theorem optIs_eq (o : Option Usize) (x : Usize) : optIs o x = decide (o = some x) := by
  cases o <;> simp [optIs]

theorem cnt_eq (xs : alloc.vec.Vec Usize) (x : Usize) : cnt xs x = xs.val.count x := rfl

theorem pairIs_eq (a b : Usize) (p : Usize × Usize) : pairIs a b p = decide (p = (a, b)) := by
  rcases p with ⟨x, y⟩
  simp [pairIs, usize_beq]

theorem pcnt_eq (xs : alloc.vec.Vec (Usize × Usize)) (a b : Usize) :
    pcnt xs a b = xs.val.count (a, b) := by
  unfold pcnt List.count
  apply List.countP_congr
  intro p _
  rw [pairIs_eq]
  simp [beq_iff_eq]

theorem endEmpty_iff (e : Option (alloc.vec.Vec Usize)) :
    endEmpty e = true ↔ ∃ a, e = some a ∧ a.val = [] := by
  cases e <;> simp [endEmpty]

theorem inverted_abs (s : vocab.Shape) : (shapeOf s).inverted = invertedB s := by
  rcases s with _ | ⟨lo, hi⟩ | _ | _ <;> try rfl
  rcases lo with _ | lo <;> rcases hi with _ | hi <;> try rfl
  all_goals simp [shapeOf, Calculus.Shape.inverted, invertedB]

theorem oneOf_iff (s : vocab.Shape) : shapeOf s = .oneOf ↔ isOneOf s = true := by
  cases s <;> simp [shapeOf, isOneOf]

section
variable {σ : Nat → String} (hσ : Function.Injective σ)
include hσ

theorem nm_eq {x y : Usize} : nm σ x = nm σ y ↔ x = y := by
  constructor
  · intro h
    exact UScalar.eq_of_val_eq (hσ h)
  · intro h; rw [h]

theorem nm_inj : Function.Injective (nm σ) := fun _ _ h => (nm_eq hσ).mp h

theorem count_nm {α : Type} (l : List α) (g : α → Usize) (x : Usize) :
    (l.map (fun d => nm σ (g d))).count (nm σ x) = l.countP (fun d => g d == x) := by
  rw [List.count, List.countP_map]
  apply List.countP_congr
  intro d _
  simp [nm_eq hσ]

theorem count_map_nm (l : List Usize) (x : Usize) :
    (l.map (nm σ)).count (nm σ x) = l.count x :=
  List.count_map_of_injective l (nm σ) (nm_inj hσ) x

theorem absEdge_inj : Function.Injective (absEdge σ) := by
  intro p q h
  rcases p with ⟨a, b⟩
  rcases q with ⟨c, d⟩
  simp only [absEdge, Prod.mk.injEq] at h
  rw [(nm_eq hσ).mp h.1, (nm_eq hσ).mp h.2]

theorem count_map_edge (l : List (Usize × Usize)) (a b : Usize) :
    (l.map (absEdge σ)).count (nm σ a, nm σ b) = l.count (a, b) :=
  List.count_map_of_injective l (absEdge σ) (absEdge_inj hσ) (a, b)

theorem endCount_abs (e : Option (alloc.vec.Vec Usize)) (n : Usize) :
    endCount e n = ((e.map (fun x => x.val.map (nm σ))).getD []).count (nm σ n) := by
  cases e with
  | none => simp [endCount]
  | some e => simp only [endCount, Option.map_some, Option.getD_some, count_map_nm hσ]; rfl

theorem differB_abs (a b : Option Usize) :
    differB a b = true ↔ ¬a = none ∧ ¬b = none ∧ ¬a.map (nm σ) = b.map (nm σ) := by
  cases a <;> cases b <;> simp [differB, nm_eq hσ]

theorem absEdge_pair_eq (x y a b : Usize) :
    absEdge σ (x, y) = (nm σ a, nm σ b) ↔ x = a ∧ y = b := by
  simp [absEdge, nm_eq hσ]

theorem mem_map_edge (l : List (Usize × Usize)) (a b : Usize) :
    (nm σ a, nm σ b) ∈ l.map (absEdge σ) ↔ (a, b) ∈ l := by
  rw [show (nm σ a, nm σ b) = absEdge σ (a, b) from rfl]
  constructor
  · intro h
    obtain ⟨p, hp, he⟩ := List.mem_map.mp h
    rw [← absEdge_inj hσ he]
    exact hp
  · intro h
    exact List.mem_map.mpr ⟨_, h, rfl⟩

theorem count_edge (l : List (Usize × Usize)) (a b : Usize) :
    (l.map (absEdge σ)).count (nm σ a, nm σ b) = l.countP (pairIs a b) := by
  rw [List.count, List.countP_map]
  apply List.countP_congr
  intro d _
  simp [absEdge, pairIs, nm_eq hσ]

theorem up_abs (v : ontology.Vocabulary) (x : Usize) :
    (absVocab σ v).up (nm σ x) = upAbs σ (upM v.kinds.val x) := by
  unfold Calculus.Ontology.Vocabulary.up upM
  simp only [absVocab, List.find?_map]
  have : ((fun d => decide (d.name = nm σ x)) ∘ absKind σ) = (fun d : ontology.Kind => d.name == x) := by
    funext d
    simp [absKind, nm_eq hσ, usize_beq]
  rw [this]
  cases h : v.kinds.val.find? (·.name == x) with
  | none => simp [upAbs]
  | some d => cases hp : d.parent <;> simp [absKind, hp, upAbs]

theorem climb_abs (v : ontology.Vocabulary) (a : Usize) (n : Nat) :
    ∀ cur found, climbM v.kinds.val a n cur found =
      (found || decide (nm σ a ∈ (Calculus.climb (absVocab σ v).up n (nm σ cur)).1),
       (Calculus.climb (absVocab σ v).up n (nm σ cur)).2) := by
  induction n with
  | zero =>
    intro cur found
    simp [climbM, Calculus.climb, nm_eq hσ, usize_beq']
  | succ n ih =>
    intro cur found
    have hu := up_abs hσ v cur
    cases hm : upM v.kinds.val cur with
    | Root =>
      have : (absVocab σ v).up (nm σ cur) = .root := by rw [hu, hm]; rfl
      rw [Calculus.climb_root _ n _ this]
      simp [climbM, hm, nm_eq hσ, usize_beq']
    | Unread =>
      have : (absVocab σ v).up (nm σ cur) = .unread := by rw [hu, hm]; rfl
      rw [Calculus.climb_unread _ n _ this]
      simp [climbM, hm, nm_eq hσ, usize_beq']
    | Parent p =>
      have : (absVocab σ v).up (nm σ cur) = .parent (nm σ p) := by rw [hu, hm]; rfl
      rw [Calculus.climb_parent _ n _ _ this]
      simp only [climbM, hm, ih]
      simp [nm_eq hσ, usize_beq', Bool.or_assoc]

theorem bad_abs (v : ontology.Vocabulary) (f : ontology.Fault) :
    (absFault σ f).bad (absVocab σ v) = badM v f := by
  have hlen : (absVocab σ v).kinds.length = v.kinds.val.length := by simp [absVocab]
  have hch : ∀ k a : Usize, (nm σ a ∈ (absVocab σ v).chain (nm σ k)) ↔
      (climbM v.kinds.val a v.kinds.val.length k false).1 = true := by
    intro k a
    rw [climb_abs hσ v a]
    simp [Calculus.Ontology.Vocabulary.chain, hlen]
  have hwh : ∀ k : Usize, (Calculus.climb (absVocab σ v).up v.kinds.val.length (nm σ k)).2 =
      (climbM v.kinds.val k v.kinds.val.length k false).2 := by
    intro k
    rw [climb_abs hσ v k]
  simp only [absVocab] at hch hwh
  cases f <;> simp only [absFault, Calculus.Ontology.Fault.bad, badM] <;> apply Bool.eq_iff_iff.mpr
  all_goals simp only [List.any_eq_true, decide_eq_true_eq, Bool.and_eq_true, Bool.or_eq_true,
    Bool.not_eq_true', decide_eq_false_iff_not]
  all_goals simp [absVocab, absKind, absRelation, absLife, absField, kindHit, relationHit,
    lifeHit, fieldHit, conflictHit, Calculus.Ontology.Vocabulary.kindNames,
    Calculus.Ontology.Vocabulary.lifeNames, List.any_eq_true, nm_eq hσ, count_nm hσ,
    count_map_nm hσ, count_map_edge hσ, optIs_eq, usize_beq, List.map_map,
    Function.comp_def, endEmpty_iff, endCount_abs hσ, listedB, pcnt_eq, cnt_eq, hch, hwh,
    differB_abs hσ, inverted_abs, oneOf_iff, List.count_eq_zero, mem_map_edge hσ,
    absEdge_pair_eq hσ]
  all_goals try simp only [decide_eq_true_iff, decide_eq_false_iff_not, List.count, usize_beq]
  all_goals try simp only [decide_eq_true_eq, decide_eq_false_iff_not]
  all_goals aesop

theorem flatMap_single {α β : Type} (f : α → β) (l : List α) :
    l.flatMap (fun a => [f a]) = l.map f := by
  induction l <;> simp_all

theorem cand_abs (v : ontology.Vocabulary) :
    (candM v).map (absFault σ) = Calculus.Ontology.candidates (absVocab σ v) := by
  have hk : ∀ d : ontology.Kind, (kindC v d).map (absFault σ) =
      Calculus.Ontology.kindCandidates (absVocab σ v) (absKind σ d) := by
    intro d
    rcases hp : d.parent with _ | p <;> rcases hl : d.lifecycle with _ | l <;>
      simp [kindC, fieldC, Calculus.Ontology.kindCandidates, absKind, absField, absFault, absVocab,
        hp, hl, List.map_flatMap, List.flatMap_map, Function.comp_def, flatMap_single]
  have hr : ∀ d : ontology.Relation, (relC d).map (absFault σ) =
      Calculus.Ontology.relationCandidates (absVocab σ v) (absRelation σ d) := by
    intro d
    rcases hl : d.lifecycle with _ | l <;> rcases hs : d.src with _ | s <;>
      rcases ht : d.dst with _ | t <;>
      simp [relC, optList, Calculus.Ontology.relationCandidates, absRelation, absFault, hl, hs, ht,
        List.map_flatMap, List.flatMap_map, Function.comp_def, flatMap_single]
  have hl : ∀ d : ontology.Lifecycle, (lifeC d).map (absFault σ) =
      Calculus.Ontology.lifeCandidates (absLife σ d) := by
    intro d
    simp [lifeC, Calculus.Ontology.lifeCandidates, absLife, absFault, absEdge,
      List.map_flatMap, List.flatMap_map, Function.comp_def, flatMap_single]
  simp only [candM, Calculus.Ontology.candidates, List.map_append, List.map_flatMap, absVocab,
    List.flatMap_map]
  congr 1
  · congr 1
    · apply List.flatMap_congr
      intro d _
      exact hk d
    · apply List.flatMap_congr
      intro d _
      exact hr d
  · apply List.flatMap_congr
    intro d _
    exact hl d

/-- The checker over the indices, read through the interning, is the
calculus's `check`. -/
theorem check_abs (v : ontology.Vocabulary) :
    Calculus.Ontology.check (absVocab σ v) = ((candM v).filter (badM v)).map (absFault σ) := by
  unfold Calculus.Ontology.check
  rw [← cand_abs hσ, List.filter_map]
  congr 1
  apply List.filter_congr
  intro f _
  simp [bad_abs hσ]

end

/-! ## Keeping, cut at the longest list -/

theorem run_eq (B : ontology.Fault → Bool) (cs : List ontology.Fault) :
    ∀ out : List ontology.Fault, out.length ≤ Usize.max →
      run B out cs = (out ++ cs.filter B).take Usize.max := by
  induction cs with
  | nil =>
    intro out h
    simp [run, List.take_of_length_le h]
  | cons f cs ih =>
    intro out h
    simp only [run, List.foldl_cons] at ih ⊢
    by_cases hb : B f = true
    · by_cases hl : out.length < Usize.max
      · have : keepM B out f = out ++ [f] := by simp [keepM, hb, hl]
        rw [this, ih (out ++ [f]) (by simp; omega)]
        simp [List.filter_cons, hb]
      · have : keepM B out f = out := by simp [keepM, hb, hl]
        have heq : out.length = Usize.max := by omega
        rw [this, ih out h]
        rw [List.take_append_of_le_length (by omega), List.take_append_of_le_length (by omega)]
    · have : keepM B out f = out := by simp [keepM, hb]
      rw [this, ih out h]
      simp [List.filter_cons, hb]

/-! ## The checker implements `Calculus.Ontology.check` -/

section
variable {σ : Nat → String} (hσ : Function.Injective σ)
include hσ

/-- The faults returned, read through the interning, are the calculus's
`check`, in its order; a list as long as a list can be is cut there. -/
theorem wf_check_implements (v : ontology.Vocabulary) :
    ontology.candidates.check v ⦃ res =>
      res.val.map (absFault σ) = (Calculus.Ontology.check (absVocab σ v)).take Usize.max ⦄ := by
  apply WP.spec_mono (check_spec v)
  intro res hres
  rw [hres, run_eq _ _ [] (by simp), check_abs hσ, List.nil_append, List.map_take]

/-- An empty list of faults on a vocabulary read whole is well formed. -/
theorem wf_check_sound (v : ontology.Vocabulary)
    (hv : (v.kinds_whole && v.relations_whole && v.lifecycles_whole) = true) :
    ontology.candidates.check v ⦃ res =>
      res.val = [] → Calculus.Ontology.WF (absVocab σ v) ⦄ := by
  apply WP.spec_mono (wf_check_implements hσ v)
  intro res hres hnil
  apply Calculus.Ontology.check_sound _ (by simpa [absVocab, Calculus.Ontology.Vocabulary.whole] using hv)
  rw [hnil, List.map_nil] at hres
  have := List.take_eq_nil_iff.mp hres.symm
  rcases this with h | h
  · have : 0 < Usize.max := by scalar_tac
    omega
  · exact h

/-- A well-formed vocabulary has no fault. -/
theorem wf_check_complete (v : ontology.Vocabulary) :
    ontology.candidates.check v ⦃ res =>
      Calculus.Ontology.WF (absVocab σ v) → res.val = [] ⦄ := by
  apply WP.spec_mono (wf_check_implements hσ v)
  intro res hres hwf
  rw [Calculus.Ontology.check_complete _ hwf, List.take_nil] at hres
  exact List.map_eq_nil_iff.mp hres

/-- Every fault returned holds of the vocabulary: it witnesses the clause
of `WF` its constructor names. -/
theorem wf_fault_witness (v : ontology.Vocabulary) :
    ontology.candidates.check v ⦃ res =>
      ∀ f ∈ res.val, (absFault σ f).Holds (absVocab σ v) ⦄ := by
  apply WP.spec_mono (wf_check_implements hσ v)
  intro res hres f hf
  apply Calculus.Ontology.check_witness
  have : absFault σ f ∈ res.val.map (absFault σ) := List.mem_map_of_mem hf
  rw [hres] at this
  exact List.mem_of_mem_take this

/-- `WF` of a vocabulary read whole, as the pure models decide it, for any
interning that keeps names apart. -/
theorem wf_iff (v : ontology.Vocabulary)
    (hv : (v.kinds_whole && v.relations_whole && v.lifecycles_whole) = true) :
    Calculus.Ontology.WF (absVocab σ v) ↔ (candM v).filter (badM v) = [] := by
  constructor
  · intro h
    have := Calculus.Ontology.check_complete _ h
    rw [check_abs hσ] at this
    exact List.map_eq_nil_iff.mp this
  · intro h
    apply Calculus.Ontology.check_sound _ (by simpa [absVocab, Calculus.Ontology.Vocabulary.whole] using hv)
    rw [check_abs hσ, h, List.map_nil]

end

/-- Whether a vocabulary read whole is well formed does not depend on how its
names were interned: two internings that each keep names apart agree. -/
theorem wf_alpha_invariant {σ τ : Nat → String} (hσ : Function.Injective σ)
    (hτ : Function.Injective τ) (v : ontology.Vocabulary)
    (hv : (v.kinds_whole && v.relations_whole && v.lifecycles_whole) = true) :
    Calculus.Ontology.WF (absVocab σ v) ↔ Calculus.Ontology.WF (absVocab τ v) := by
  rw [wf_iff hσ v hv, wf_iff hτ v hv]

/-- The verdict word is `Tri.not` of `search`: no fault and read whole is
yes, a fault is no, otherwise unknown. -/
theorem well_formed_implements (whole faulty : Bool) :
    ontology.well_formed whole faulty ⦃ r =>
      factTri r = (Calculus.search whole faulty).not ⦄ := by
  apply WP.spec_mono (well_formed_spec whole faulty)
  intro r hr
  subst hr
  cases whole <;> cases faulty <;> rfl

/-- Yes exactly when read whole and well formed. -/
theorem wf_verdict_yes_iff {σ : Nat → String} (hσ : Function.Injective σ)
    (v : ontology.Vocabulary) :
    ontology.candidates.check v ⦃ res =>
      (wellFormedOf (v.kinds_whole && v.relations_whole && v.lifecycles_whole) (!res.val.isEmpty) = .Met ↔
        (v.kinds_whole && v.relations_whole && v.lifecycles_whole) = true ∧
          Calculus.Ontology.WF (absVocab σ v)) ⦄ := by
  apply WP.spec_mono (check_spec v)
  intro res hres
  cases hw : (v.kinds_whole && v.relations_whole && v.lifecycles_whole)
  · cases hr : res.val <;> simp [wellFormedOf]
  · have hiff : res.val = [] ↔ Calculus.Ontology.WF (absVocab σ v) := by
      have hpos : Usize.max ≠ 0 := by scalar_tac
      rw [wf_iff hσ v hw, hres, run_eq _ _ [] (by simp), List.nil_append, List.take_eq_nil_iff]
      simp [hpos]
    rw [← hiff]
    cases hr : res.val <;> simp [wellFormedOf]

end Writfold.Core.Conform
