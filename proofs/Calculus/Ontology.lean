import Calculus.Kinds
import Calculus.Counted
import Calculus.Life
/-!
# A whole vocabulary and when it is well formed (#300, RFC 2026-12-02)

The three vocabulary directories are judged by kernels that each take a
table. This file says what the whole thing is (kinds, relations and
lifecycles, as the readers keep them) and when one is well formed: the
names are unique, every name used is declared, every chain of parents ends
at a root, and each lifecycle and field is sound in itself. `check` lists
what is wrong; it is proved against the statement, not the other way round.

No kernel assumes `WF`: each shipped kernel holds for any table, so a sema
pass that misses a mistake costs a worse message, not a wrong answer. What
`WF` buys is in `Instance.lean`: with a well-formed vocabulary, read whole,
a closed record is decided.

Names are the qualified names the loader interned; resolving a short name
to one is `Namespaces.lean`'s `scoped`, upstream of this file.
-/
namespace Calculus.Ontology

/-- A qualified name: `ns/short`, or `short` in the root namespace. -/
abbrev Name := String

/-- What a field declares: its key, the shape of its value, and for an
enum the words it takes. -/
structure FieldDecl where
  key : String
  shape : Shape
  words : List String := []
  deriving DecidableEq, Repr

/-- A kind: its parent, the lifecycle it names, the keys it requires and
its typed fields. -/
structure KindDecl where
  name : Name
  parent : Option Name := none
  lifecycle : Option Name := none
  required : List String := []
  fields : List FieldDecl := []
  deriving DecidableEq, Repr

/-- A relation: the kinds at its ends (none: any), the count it asks of
each subject, and its lifecycle. -/
structure RelationDecl where
  name : Name
  src : Option (List Name) := none
  dst : Option (List Name) := none
  each : Option Ask := none
  lifecycle : Option Name := none
  deriving DecidableEq, Repr

/-- A lifecycle: its states, the edges taken on the record and the edges
taken only after the fact, the states it calls final, and the words an
edge needs. -/
structure LifeDecl where
  name : Name
  states : List String
  edges : List (String × String) := []
  past : List (String × String) := []
  final : List String := []
  needs : List ((String × String) × List String) := []
  deriving DecidableEq, Repr

/-- Every declaration that read. Each directory has its own `whole` flag:
listed and every file in it read, so a name with no declaration there is
absent and not merely unread (#1660). -/
structure Vocabulary where
  kinds : List KindDecl
  relations : List RelationDecl
  lifecycles : List LifeDecl
  kindsWhole : Bool := true
  relationsWhole : Bool := true
  lifecyclesWhole : Bool := true
  deriving DecidableEq, Repr

/-- Whether all three directories were read whole. -/
def Vocabulary.whole (v : Vocabulary) : Bool :=
  v.kindsWhole && v.relationsWhole && v.lifecyclesWhole

/-- The kind names of a vocabulary. -/
def Vocabulary.kindNames (v : Vocabulary) : List Name := v.kinds.map (·.name)

/-- The relation names of a vocabulary. -/
def Vocabulary.relationNames (v : Vocabulary) : List Name := v.relations.map (·.name)

/-- The lifecycle names of a vocabulary. -/
def Vocabulary.lifeNames (v : Vocabulary) : List Name := v.lifecycles.map (·.name)

/-- What the kind named `k` says of its parent: a name with no declaration
climbs to `unread`, never to `root`, so an undeclared parent can leave a
place untyped and cannot make a "no". -/
def Vocabulary.up (v : Vocabulary) (k : Name) : Up Name :=
  match v.kinds.find? (fun d => d.name = k) with
  | none => .unread
  | some d => match d.parent with
    | none => .root
    | some p => .parent p

/-- The lifecycle as law T takes it: the table is data, and a state called
final has no edge out, whatever the file lists, through the shipped
`Life.ofTable`. -/
def LifeDecl.life (l : LifeDecl) : Life String :=
  Life.ofTable (fun s t => decide ((s, t) ∈ l.edges)) (fun s t => decide ((s, t) ∈ l.past))
    (fun s => decide (s ∈ l.final))

/-- A shape whose bounds are both given and the wrong way round. -/
def _root_.Calculus.Shape.inverted : Shape → Bool
  | .int (some lo) (some hi) => decide (hi < lo)
  | _ => false

/-- The kinds from `k` upward, as the climb sees them, by name. -/
def Vocabulary.chain (v : Vocabulary) (k : Name) : List Name :=
  (climb v.up v.kinds.length k).1

/-- The chain from a declared kind: its first declaration, if any. -/
def Vocabulary.kindDecl (v : Vocabulary) (k : Name) : Option KindDecl :=
  v.kinds.find? (fun d => d.name = k)

/-- The lifecycle declaration named `l`. -/
def Vocabulary.lifeDecl (v : Vocabulary) (l : Name) : Option LifeDecl :=
  v.lifecycles.find? (fun d => d.name = l)

/-- The relation declaration named `r`. -/
def Vocabulary.relationDecl (v : Vocabulary) (r : Name) : Option RelationDecl :=
  v.relations.find? (fun d => d.name = r)

/-! ## Well-formedness -/

/-- A vocabulary is well formed when every clause holds. A warning of the
sema (an unreachable state, a dead end, `required` naming no field, a
field no value can meet once ancestors conjoin) is outside it. -/
structure WF (v : Vocabulary) : Prop where
  /-- A name is declared once, in each directory. -/
  names_unique : (v.kinds.map (·.name)).Nodup ∧ (v.relations.map (·.name)).Nodup ∧
    (v.lifecycles.map (·.name)).Nodup
  /-- Every `is_a` names a declared kind. -/
  parents_declared : ∀ k ∈ v.kinds, ∀ p, k.parent = some p → p ∈ v.kindNames
  /-- Every chain of parents reaches a root within the fuel, so it is a
  chain and not a loop. -/
  chains_whole : ∀ k ∈ v.kinds, (climb v.up v.kinds.length k.name).2 = true
  /-- Every lifecycle a kind or a relation names is declared. -/
  lives_declared : (∀ k ∈ v.kinds, ∀ l, k.lifecycle = some l → l ∈ v.lifeNames) ∧
    (∀ r ∈ v.relations, ∀ l, r.lifecycle = some l → l ∈ v.lifeNames)
  /-- A given `from` or `to` is not empty, lists a kind once and lists
declared kinds only. -/
  ends_declared : ∀ r ∈ v.relations, ∀ ends, (r.src = some ends ∨ r.dst = some ends) →
    ends ≠ [] ∧ ends.Nodup ∧ ∀ n ∈ ends, n ∈ v.kindNames
  /-- A kind's field keys are distinct, a pair of bounds is not inverted
and an enum is not empty and lists no word twice. -/
  fields_sound : ∀ k ∈ v.kinds, (k.fields.map (·.key)).Nodup ∧
    ∀ f ∈ k.fields, f.shape.inverted = false ∧ (f.shape = .oneOf → f.words ≠ [] ∧ f.words.Nodup)
  /-- A kind and the kinds above it never name two lifecycles. -/
  one_lifecycle : ∀ k ∈ v.kinds, ∀ a ∈ v.kinds, a.name ∈ v.chain k.name →
    ∀ l m, k.lifecycle = some l → a.lifecycle = some m → l = m
  /-- A lifecycle has states, none twice; each edge of either list joins
two different states and does not leave a final one; neither list has an
edge twice; `final` lists states, none twice; a `[needs]` key is an edge. -/
  lives_sound : ∀ l ∈ v.lifecycles, l.states ≠ [] ∧ l.states.Nodup ∧
    (∀ e ∈ l.edges ++ l.past, e.1 ∈ l.states ∧ e.2 ∈ l.states ∧ e.1 ≠ e.2 ∧ e.1 ∉ l.final) ∧
    l.edges.Nodup ∧ l.past.Nodup ∧ (∀ s ∈ l.final, s ∈ l.states) ∧ l.final.Nodup ∧
    ∀ n ∈ l.needs, n.1 ∈ l.edges ++ l.past

/-! ## The checker -/

/-- One mistake, naming what it is about; one constructor per fault of
a clause. -/
inductive Fault where
  | kindTwice (n : Name)
  | relationTwice (n : Name)
  | lifecycleTwice (n : Name)
  | parentUndeclared (k p : Name)
  | chainBroken (k : Name)
  | kindLifeUndeclared (k l : Name)
  | relationLifeUndeclared (r l : Name)
  | endEmpty (r : Name)
  | endUndeclared (r n : Name)
  | endTwice (r n : Name)
  | keyTwice (k key : String)
  | boundsInverted (k key : String)
  | enumEmpty (k key : String)
  | enumTwice (k key w : String)
  | lifeConflict (k a : Name)
  | statesEmpty (l : Name)
  | stateTwice (l s : String)
  | edgeUndeclared (l a b : String)
  | edgeSelf (l s : String)
  | edgeFromFinal (l a b : String)
  | edgeTwice (l a b : String)
  | finalUndeclared (l s : String)
  | finalTwice (l s : String)
  | needsNotEdge (l a b : String)
  deriving DecidableEq, Repr

/-- Whether a fault is true of the vocabulary: the declaration it names,
looked for by name, is as it says. -/
def Fault.bad (v : Vocabulary) : Fault → Bool
  | .kindTwice n => decide (1 < (v.kinds.map (·.name)).count n)
  | .relationTwice n => decide (1 < (v.relations.map (·.name)).count n)
  | .lifecycleTwice n => decide (1 < (v.lifecycles.map (·.name)).count n)
  | .parentUndeclared k p =>
    v.kindsWhole && v.kinds.any (fun d => d.name = k ∧ d.parent = some p) &&
      decide (p ∉ v.kindNames)
  | .chainBroken k =>
    v.kindsWhole && v.kinds.any (fun d => d.name = k ∧ (climb v.up v.kinds.length k).2 = false)
  | .kindLifeUndeclared k l =>
    v.lifecyclesWhole && v.kinds.any (fun d => d.name = k ∧ d.lifecycle = some l) &&
      decide (l ∉ v.lifeNames)
  | .relationLifeUndeclared r l =>
    v.lifecyclesWhole && v.relations.any (fun d => d.name = r ∧ d.lifecycle = some l) &&
      decide (l ∉ v.lifeNames)
  | .endEmpty r => v.relations.any (fun d => d.name = r ∧ (d.src = some [] ∨ d.dst = some []))
  | .endUndeclared r n =>
    v.kindsWhole && v.relations.any (fun d => d.name = r ∧ (n ∈ d.src.getD [] ∨ n ∈ d.dst.getD [])) &&
      decide (n ∉ v.kindNames)
  | .endTwice r n =>
    v.relations.any (fun d => d.name = r ∧
      (1 < (d.src.getD []).count n ∨ 1 < (d.dst.getD []).count n))
  | .keyTwice k key =>
    v.kinds.any (fun d => d.name = k ∧ 1 < (d.fields.map (·.key)).count key)
  | .boundsInverted k key =>
    v.kinds.any (fun d => d.name = k ∧ d.fields.any (fun f => f.key = key ∧ f.shape.inverted = true))
  | .enumEmpty k key =>
    v.kinds.any (fun d => d.name = k ∧
      d.fields.any (fun f => f.key = key ∧ f.shape = .oneOf ∧ f.words = []))
  | .enumTwice k key w =>
    v.kinds.any (fun d => d.name = k ∧
      d.fields.any (fun f => f.key = key ∧ f.shape = .oneOf ∧ 1 < f.words.count w))
  | .lifeConflict k a =>
    v.kinds.any (fun d => d.name = k ∧ v.kinds.any (fun e => e.name = a ∧ a ∈ v.chain k ∧
      d.lifecycle ≠ none ∧ e.lifecycle ≠ none ∧ d.lifecycle ≠ e.lifecycle))
  | .statesEmpty l => v.lifecycles.any (fun d => d.name = l ∧ d.states = [])
  | .stateTwice l s => v.lifecycles.any (fun d => d.name = l ∧ 1 < d.states.count s)
  | .edgeUndeclared l a b =>
    v.lifecycles.any (fun d => d.name = l ∧ (a, b) ∈ d.edges ++ d.past ∧
      (a ∉ d.states ∨ b ∉ d.states))
  | .edgeSelf l s => v.lifecycles.any (fun d => d.name = l ∧ (s, s) ∈ d.edges ++ d.past)
  | .edgeFromFinal l a b =>
    v.lifecycles.any (fun d => d.name = l ∧ (a, b) ∈ d.edges ++ d.past ∧ a ∈ d.final)
  | .edgeTwice l a b =>
    v.lifecycles.any (fun d => d.name = l ∧
      (1 < d.edges.count (a, b) ∨ 1 < d.past.count (a, b)))
  | .finalUndeclared l s =>
    v.lifecycles.any (fun d => d.name = l ∧ s ∈ d.final ∧ s ∉ d.states)
  | .finalTwice l s => v.lifecycles.any (fun d => d.name = l ∧ 1 < d.final.count s)
  | .needsNotEdge l a b =>
    v.lifecycles.any (fun d => d.name = l ∧ (a, b) ∈ d.needs.map (·.1) ∧
      (a, b) ∉ d.edges ++ d.past)

/-- A fault holds of a vocabulary. -/
def Fault.Holds (f : Fault) (v : Vocabulary) : Prop := f.bad v = true

/-- Every fault a declaration could be accused of. -/
def kindCandidates (v : Vocabulary) (d : KindDecl) : List Fault :=
  [.kindTwice d.name, .chainBroken d.name] ++
  d.parent.toList.map (.parentUndeclared d.name) ++
  d.lifecycle.toList.map (.kindLifeUndeclared d.name) ++
  v.kinds.map (fun a => .lifeConflict d.name a.name) ++
  d.fields.flatMap (fun f =>
    [.keyTwice d.name f.key, .boundsInverted d.name f.key, .enumEmpty d.name f.key] ++
    f.words.map (.enumTwice d.name f.key))

/-- Every fault a relation could be accused of. -/
def relationCandidates (v : Vocabulary) (d : RelationDecl) : List Fault :=
  [.relationTwice d.name, .endEmpty d.name] ++
  d.lifecycle.toList.map (.relationLifeUndeclared d.name) ++
  (d.src.getD [] ++ d.dst.getD []).flatMap (fun n =>
    [.endUndeclared d.name n, .endTwice d.name n])

/-- Every fault a lifecycle could be accused of. -/
def lifeCandidates (d : LifeDecl) : List Fault :=
  [.lifecycleTwice d.name, .statesEmpty d.name] ++
  d.states.map (.stateTwice d.name) ++
  (d.edges ++ d.past).flatMap (fun e =>
    [.edgeUndeclared d.name e.1 e.2, .edgeFromFinal d.name e.1 e.2, .edgeTwice d.name e.1 e.2]) ++
  (d.edges ++ d.past).map (fun e => .edgeSelf d.name e.1) ++
  d.final.flatMap (fun s => [.finalUndeclared d.name s, .finalTwice d.name s]) ++
  d.needs.map (fun n => .needsNotEdge d.name n.1.1 n.1.2)

/-- All the faults worth asking about. -/
def candidates (v : Vocabulary) : List Fault :=
  v.kinds.flatMap (kindCandidates v) ++ v.relations.flatMap (relationCandidates v) ++
    v.lifecycles.flatMap lifeCandidates

/-- What is wrong with a vocabulary: the candidates that hold. -/
def check (v : Vocabulary) : List Fault := (candidates v).filter (·.bad v)

/-- A reported fault is true of the vocabulary: no false positive. -/
theorem check_witness (v : Vocabulary) (f : Fault) (h : f ∈ check v) : f.Holds v := by
  unfold check at h
  exact (List.mem_filter.mp h).2

/-- A well-formed vocabulary has nothing to report. -/
theorem check_complete (v : Vocabulary) (h : WF v) : check v = [] := by
  have getD_mem : ∀ (o : Option (List Name)) (n : Name), n ∈ o.getD [] →
      ∃ e, o = some e ∧ n ∈ e := by
    intro o n hh
    clear h
    cases o <;> simp_all
  have getD_count : ∀ (o : Option (List Name)) (n : Name), 1 < (o.getD []).count n →
      ∃ e, o = some e ∧ 1 < e.count n := by
    intro o n hh
    clear h
    cases o <;> simp_all
  have bad_false : ∀ f : Fault, f.bad v = false := by
    intro f
    obtain ⟨⟨hk, hr, hl⟩, hp, hc, ⟨hlk, hlr⟩, he, hf, ho, hs⟩ := h
    rw [← Bool.not_eq_true]
    intro hb
    cases f <;> simp only [Fault.bad] at hb
    · have := List.nodup_iff_count.mp hk ‹_›; simp at hb; omega
    · have := List.nodup_iff_count.mp hr ‹_›; simp at hb; omega
    · have := List.nodup_iff_count.mp hl ‹_›; simp at hb; omega
    all_goals simp [List.any_eq_true] at hb
    · obtain ⟨⟨_, d, hd, _, hdp⟩, hnp⟩ := hb
      exact hnp (hp d hd _ hdp)
    · obtain ⟨_, d, hd, hdn, hcl⟩ := hb
      have := hc d hd
      rw [hdn] at this
      simp [this] at hcl
    · obtain ⟨⟨_, d, hd, _, hd2⟩, hn⟩ := hb
      exact hn (hlk d hd _ hd2)
    · obtain ⟨⟨_, d, hd, _, hd2⟩, hn⟩ := hb
      exact hn (hlr d hd _ hd2)
    · obtain ⟨d, hd, _, h2⟩ := hb
      rcases h2 with h2 | h2
      · exact (he d hd [] (Or.inl h2)).1 rfl
      · exact (he d hd [] (Or.inr h2)).1 rfl
    · obtain ⟨⟨_, d, hd, _, h2⟩, hn⟩ := hb
      rcases h2 with h2 | h2
      · obtain ⟨e, he1, hm⟩ := getD_mem _ _ h2
        exact hn ((he d hd e (Or.inl he1)).2.2 _ hm)
      · obtain ⟨e, he1, hm⟩ := getD_mem _ _ h2
        exact hn ((he d hd e (Or.inr he1)).2.2 _ hm)
    · obtain ⟨d, hd, _, h2⟩ := hb
      rcases h2 with h2 | h2
      · obtain ⟨e, he1, hm⟩ := getD_count _ _ h2
        have := List.nodup_iff_count.mp (he d hd e (Or.inl he1)).2.1 ‹_›
        omega
      · obtain ⟨e, he1, hm⟩ := getD_count _ _ h2
        have := List.nodup_iff_count.mp (he d hd e (Or.inr he1)).2.1 ‹_›
        omega
    · obtain ⟨d, hd, _, h2⟩ := hb
      have := List.nodup_iff_count.mp (hf d hd).1 ‹_›
      omega
    · obtain ⟨d, hd, _, f, hfm, _, hinv⟩ := hb
      have := ((hf d hd).2 f hfm).1
      rw [this] at hinv
      cases hinv
    · obtain ⟨d, hd, _, f, hfm, _, hsh, hw⟩ := hb
      exact (((hf d hd).2 f hfm).2 hsh).1 hw
    · obtain ⟨d, hd, _, f, hfm, _, hsh, hw⟩ := hb
      have := List.nodup_iff_count.mp (((hf d hd).2 f hfm).2 hsh).2 ‹_›
      omega
    · obtain ⟨d, hd, hdn, e, he', hen, hch, hdn', hen', hne⟩ := hb
      cases hl1 : d.lifecycle with
      | none => exact hdn' hl1
      | some l =>
        cases hl2 : e.lifecycle with
        | none => exact hen' hl2
        | some m =>
          have hm := ho d hd e he' (by rw [hen, hdn]; exact hch) l m hl1 hl2
          apply hne
          rw [hl1, hl2, hm]
    · obtain ⟨d, hd, _, h2⟩ := hb
      exact (hs d hd).1 h2
    · obtain ⟨d, hd, _, h2⟩ := hb
      have := List.nodup_iff_count.mp (hs d hd).2.1 ‹_›
      omega
    · rename_i l a b
      obtain ⟨d, hd, _, h2, h3⟩ := hb
      have hm : (a, b) ∈ d.edges ++ d.past := by simpa [List.mem_append] using h2
      have := (hs d hd).2.2.1 _ hm
      rcases h3 with h3 | h3
      · exact h3 this.1
      · exact h3 this.2.1
    · rename_i l a
      obtain ⟨d, hd, _, h2⟩ := hb
      have hm : (a, a) ∈ d.edges ++ d.past := by simpa [List.mem_append] using h2
      exact ((hs d hd).2.2.1 _ hm).2.2.1 rfl
    · rename_i l a b
      obtain ⟨d, hd, _, h2, h3⟩ := hb
      have hm : (a, b) ∈ d.edges ++ d.past := by simpa [List.mem_append] using h2
      exact ((hs d hd).2.2.1 _ hm).2.2.2 h3
    · rename_i l a b
      obtain ⟨d, hd, _, h2⟩ := hb
      rcases h2 with h2 | h2
      · have := List.nodup_iff_count.mp (hs d hd).2.2.2.1 (a, b)
        omega
      · have := List.nodup_iff_count.mp (hs d hd).2.2.2.2.1 (a, b)
        omega
    · obtain ⟨d, hd, _, h2, h3⟩ := hb
      exact h3 ((hs d hd).2.2.2.2.2.1 _ h2)
    · obtain ⟨d, hd, _, h2⟩ := hb
      have := List.nodup_iff_count.mp (hs d hd).2.2.2.2.2.2.1 ‹_›
      omega
    · obtain ⟨d, hd, _, ⟨g, h2⟩, h3⟩ := hb
      have hm := (hs d hd).2.2.2.2.2.2.2 _ h2
      simp only [List.mem_append] at hm
      rcases hm with hm | hm
      · exact h3.1 hm
      · exact h3.2 hm
  unfold check
  rw [List.filter_eq_nil_iff]
  intro f _
  simp [bad_false f]

/-- A vocabulary read whole with nothing to report is well formed. -/
theorem check_sound (v : Vocabulary) (hv : v.whole = true) (h : check v = []) : WF v := by
  have hwk : v.kindsWhole = true := by
    simp only [Vocabulary.whole, Bool.and_eq_true] at hv; exact hv.1.1
  have hwl : v.lifecyclesWhole = true := by
    simp only [Vocabulary.whole, Bool.and_eq_true] at hv; exact hv.2
  have cand_kind : ∀ (d : KindDecl) (f : Fault), d ∈ v.kinds → f ∈ kindCandidates v d →
      f ∈ candidates v := by
    intro d f hd hf
    simp only [candidates, List.mem_append]
    exact Or.inl (Or.inl (List.mem_flatMap.mpr ⟨d, hd, hf⟩))
  have cand_relation : ∀ (d : RelationDecl) (f : Fault), d ∈ v.relations →
      f ∈ relationCandidates v d → f ∈ candidates v := by
    intro d f hd hf
    simp only [candidates, List.mem_append]
    exact Or.inl (Or.inr (List.mem_flatMap.mpr ⟨d, hd, hf⟩))
  have cand_life : ∀ (d : LifeDecl) (f : Fault), d ∈ v.lifecycles → f ∈ lifeCandidates d →
      f ∈ candidates v := by
    intro d f hd hf
    simp only [candidates, List.mem_append]
    exact Or.inr (List.mem_flatMap.mpr ⟨d, hd, hf⟩)
  have hno : ∀ f ∈ candidates v, f.bad v = false := by
    unfold check at h
    rw [List.filter_eq_nil_iff] at h
    intro f hf
    have := h f hf
    simpa using this
  refine ⟨⟨?_, ?_, ?_⟩, ?_, ?_, ⟨?_, ?_⟩, ?_, ?_, ?_, ?_⟩
  · rw [List.nodup_iff_count]
    intro n
    refine Classical.byContradiction fun hlt => ?_
    have hmem : n ∈ v.kinds.map (·.name) := List.count_pos_iff.mp (by omega)
    obtain ⟨d, hd, rfl⟩ := List.mem_map.mp hmem
    have := hno (.kindTwice d.name) (cand_kind _ _ hd (by simp [kindCandidates]))
    simp [Fault.bad] at this
    omega
  · rw [List.nodup_iff_count]
    intro n
    refine Classical.byContradiction fun hlt => ?_
    have hmem : n ∈ v.relations.map (·.name) := List.count_pos_iff.mp (by omega)
    obtain ⟨d, hd, rfl⟩ := List.mem_map.mp hmem
    have := hno (.relationTwice d.name) (cand_relation _ _ hd (by simp [relationCandidates]))
    simp [Fault.bad] at this
    omega
  · rw [List.nodup_iff_count]
    intro n
    refine Classical.byContradiction fun hlt => ?_
    have hmem : n ∈ v.lifecycles.map (·.name) := List.count_pos_iff.mp (by omega)
    obtain ⟨d, hd, rfl⟩ := List.mem_map.mp hmem
    have := hno (.lifecycleTwice d.name) (cand_life _ _ hd (by simp [lifeCandidates]))
    simp [Fault.bad] at this
    omega
  · intro k hk p hpar
    have := hno (.parentUndeclared k.name p) (cand_kind _ _ hk (by simp [kindCandidates, hpar]))
    simp [Fault.bad, hwk, List.any_eq_true] at this
    exact this k hk rfl hpar
  · intro k hk
    have := hno (.chainBroken k.name) (cand_kind _ _ hk (by simp [kindCandidates]))
    simp [Fault.bad, hwk, List.any_eq_true] at this
    exact this k hk rfl
  · intro k hk l hl
    have := hno (.kindLifeUndeclared k.name l) (cand_kind _ _ hk (by simp [kindCandidates, hl]))
    simp [Fault.bad, hwl, List.any_eq_true] at this
    exact this k hk rfl hl
  · intro r hr l hl
    have := hno (.relationLifeUndeclared r.name l) (cand_relation _ _ hr (by simp [relationCandidates, hl]))
    simp [Fault.bad, hwl, List.any_eq_true] at this
    exact this r hr rfl hl
  · intro r hr ends hends
    refine ⟨?_, ?_, ?_⟩
    · intro hne
      subst hne
      have := hno (.endEmpty r.name) (cand_relation _ _ hr (by simp [relationCandidates]))
      simp [Fault.bad, List.any_eq_true] at this
      have := this r hr rfl
      rcases hends with h | h
      · exact this.1 h
      · exact this.2 h
    · rw [List.nodup_iff_count]
      intro n
      refine Classical.byContradiction fun hlt => ?_
      have hmem : n ∈ ends := List.count_pos_iff.mp (by omega)
      have hin : n ∈ r.src.getD [] ++ r.dst.getD [] := by
        rcases hends with h | h <;> simp [h, hmem]
      have := hno (.endTwice r.name n) (cand_relation _ _ hr (by simp [relationCandidates]; simpa using hin))
      simp [Fault.bad, List.any_eq_true] at this
      rcases hends with h | h
      · have := this r hr rfl; simp [h] at this; omega
      · have := this r hr rfl; simp [h] at this; omega
    · intro n hn
      refine Classical.byContradiction fun hnk => ?_
      have hin : n ∈ r.src.getD [] ++ r.dst.getD [] := by
        rcases hends with h | h <;> simp [h, hn]
      have := hno (.endUndeclared r.name n) (cand_relation _ _ hr (by simp [relationCandidates]; simpa using hin))
      simp [Fault.bad, hwk, List.any_eq_true] at this
      have hd2 : n ∈ r.src.getD [] ∨ n ∈ r.dst.getD [] := by
        rcases hends with h | h <;> simp [h, hn]
      exact hnk (this r hr rfl hd2)
  · intro k hk
    refine ⟨?_, ?_⟩
    · rw [List.nodup_iff_count]
      intro n
      refine Classical.byContradiction fun hlt => ?_
      have hmem : n ∈ k.fields.map (·.key) := List.count_pos_iff.mp (by omega)
      obtain ⟨f, hf, rfl⟩ := List.mem_map.mp hmem
      have := hno (.keyTwice k.name f.key) (cand_kind _ _ hk (by simp [kindCandidates]; exact ⟨f, hf, by simp⟩))
      simp [Fault.bad, List.any_eq_true] at this
      have := this k hk rfl
      omega
    · intro f hf
      refine ⟨?_, ?_⟩
      · refine Classical.byContradiction fun hn => ?_
        have hn' : f.shape.inverted = true := by simpa using hn
        have := hno (.boundsInverted k.name f.key) (cand_kind _ _ hk (by simp [kindCandidates]; exact ⟨f, hf, by simp⟩))
        simp [Fault.bad, List.any_eq_true] at this
        have := this k hk rfl f hf rfl
        simp [hn'] at this
      · intro hsh
        refine ⟨?_, ?_⟩
        · intro hw
          have := hno (.enumEmpty k.name f.key) (cand_kind _ _ hk (by simp [kindCandidates]; exact ⟨f, hf, by simp⟩))
          simp [Fault.bad, List.any_eq_true] at this
          exact this k hk rfl f hf rfl hsh hw
        · rw [List.nodup_iff_count]
          intro w
          refine Classical.byContradiction fun hlt => ?_
          have hmem : w ∈ f.words := List.count_pos_iff.mp (by omega)
          have := hno (.enumTwice k.name f.key w) (cand_kind _ _ hk (by simp [kindCandidates]; exact ⟨f, hf, by simp [hmem]⟩))
          simp [Fault.bad, List.any_eq_true] at this
          have := this k hk rfl f hf rfl hsh
          omega
  · intro k hk a ha hch l m hl hm
    refine Classical.byContradiction fun hne => ?_
    have := hno (.lifeConflict k.name a.name) (cand_kind _ _ hk (by simp [kindCandidates]; exact ⟨a, ha, rfl⟩))
    simp [Fault.bad, List.any_eq_true] at this
    have := this k hk rfl a ha rfl hch
    simp [hl, hm] at this
    exact hne this
  · intro d hd
    have hmem : ∀ f, f ∈ lifeCandidates d → f ∈ candidates v := fun f hf => cand_life _ _ hd hf
    refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro hemp
      have := hno (.statesEmpty d.name) (hmem _ (by simp [lifeCandidates]))
      simp [Fault.bad, List.any_eq_true] at this
      exact this d hd rfl hemp
    · rw [List.nodup_iff_count]
      intro s
      refine Classical.byContradiction fun hlt => ?_
      have hs' : s ∈ d.states := List.count_pos_iff.mp (by omega)
      have := hno (.stateTwice d.name s) (hmem _ (by simp [lifeCandidates, hs']))
      simp [Fault.bad, List.any_eq_true] at this
      have := this d hd rfl
      omega
    · intro e he'
      have hm : (e.1, e.2) ∈ d.edges ∨ (e.1, e.2) ∈ d.past := by simpa [List.mem_append] using he'
      have hcand : ∀ g, g ∈ [Fault.edgeUndeclared d.name e.1 e.2, .edgeFromFinal d.name e.1 e.2,
          .edgeTwice d.name e.1 e.2] → g ∈ candidates v := by
        intro g hg
        apply hmem
        simp only [lifeCandidates, List.mem_append, List.mem_flatMap]
        exact Or.inl (Or.inl (Or.inl (Or.inr ⟨e, List.mem_append.mp he', hg⟩)))
      have hself : Fault.edgeSelf d.name e.1 ∈ candidates v := by
        apply hmem
        simp only [lifeCandidates, List.mem_append, List.mem_map]
        exact Or.inl (Or.inl (Or.inr ⟨e, List.mem_append.mp he', rfl⟩))
      refine ⟨?_, ?_, ?_, ?_⟩
      · refine Classical.byContradiction fun hn => ?_
        have := hno _ (hcand (.edgeUndeclared d.name e.1 e.2) (by simp))
        simp [Fault.bad, List.any_eq_true] at this
        exact hn ((this d hd rfl hm).1)
      · refine Classical.byContradiction fun hn => ?_
        have := hno _ (hcand (.edgeUndeclared d.name e.1 e.2) (by simp))
        simp [Fault.bad, List.any_eq_true] at this
        exact hn ((this d hd rfl hm).2)
      · intro heq
        have := hno _ hself
        simp [Fault.bad, List.any_eq_true] at this
        rw [← heq] at hm
        have h3 := this d hd rfl
        rcases hm with hm | hm
        · first | exact h3 (Or.inl hm) | exact h3.1 hm
        · first | exact h3 (Or.inr hm) | exact h3.2 hm
      · intro hf
        have := hno _ (hcand (.edgeFromFinal d.name e.1 e.2) (by simp))
        simp [Fault.bad, List.any_eq_true] at this
        exact this d hd rfl hm hf
    · rw [List.nodup_iff_count]
      intro p
      refine Classical.byContradiction fun hlt => ?_
      have hmem' : p ∈ d.edges := List.count_pos_iff.mp (by omega)
      have := hno (.edgeTwice d.name p.1 p.2) (hmem _ (by
        simp only [lifeCandidates, List.mem_append, List.mem_flatMap]
        exact Or.inl (Or.inl (Or.inl (Or.inr ⟨p, Or.inl hmem', by simp⟩)))))
      simp [Fault.bad, List.any_eq_true] at this
      have h3 := this d hd rfl
      have hp : (p.1, p.2) = p := rfl
      rw [hp] at h3
      omega
    · rw [List.nodup_iff_count]
      intro p
      refine Classical.byContradiction fun hlt => ?_
      have hmem' : p ∈ d.past := List.count_pos_iff.mp (by omega)
      have := hno (.edgeTwice d.name p.1 p.2) (hmem _ (by
        simp only [lifeCandidates, List.mem_append, List.mem_flatMap]
        exact Or.inl (Or.inl (Or.inl (Or.inr ⟨p, Or.inr hmem', by simp⟩)))))
      simp [Fault.bad, List.any_eq_true] at this
      have h3 := this d hd rfl
      have hp : (p.1, p.2) = p := rfl
      rw [hp] at h3
      omega
    · intro s hs'
      refine Classical.byContradiction fun hn => ?_
      have := hno (.finalUndeclared d.name s) (hmem _ (by
        simp only [lifeCandidates, List.mem_append, List.mem_flatMap]
        exact Or.inl (Or.inr ⟨s, hs', by simp⟩)))
      simp [Fault.bad, List.any_eq_true] at this
      exact hn (this d hd rfl hs')
    · rw [List.nodup_iff_count]
      intro p
      refine Classical.byContradiction fun hlt => ?_
      have hmem' : p ∈ d.final := List.count_pos_iff.mp (by omega)
      have := hno (.finalTwice d.name p) (hmem _ (by
        simp only [lifeCandidates, List.mem_append, List.mem_flatMap]
        exact Or.inl (Or.inr ⟨p, hmem', by simp⟩)))
      simp [Fault.bad, List.any_eq_true] at this
      have := this d hd rfl
      omega
    · intro n hn
      refine Classical.byContradiction fun hne => ?_
      have := hno (.needsNotEdge d.name n.1.1 n.1.2) (hmem _ (by
        simp only [lifeCandidates, List.mem_append, List.mem_map]
        exact Or.inr ⟨n, hn, rfl⟩))
      simp [Fault.bad, List.any_eq_true] at this
      have hne' : ¬ n.1 ∈ d.edges ∧ ¬ n.1 ∈ d.past := by simpa [List.mem_append] using hne
      have h4 := this d hd rfl n.2 hn
      have hp : (n.1.1, n.1.2) = n.1 := rfl
      rw [hp] at h4
      exact hne'.2 (h4 hne'.1)



/-! ## The worked vocabulary

The harbor estate of the ontology ladder: a workload, a service under it
with a lifecycle and typed fields, a database, and a `depends-on` relation
asked once per service. `check` is computable, so `decide` runs it. -/

/-- The harbor vocabulary. -/
def harbor : Vocabulary where
  kinds := [
    { name := "workload", required := ["locator"] },
    { name := "service", parent := some "workload", lifecycle := some "service",
      required := ["criticality"],
      fields := [{ key := "latency_budget_ms", shape := .int (some 0) none },
                 { key := "criticality", shape := .oneOf, words := ["low", "medium", "high"] }] },
    { name := "database" }]
  relations := [
    { name := "depends-on", src := some ["service"], dst := some ["workload", "database"],
      each := some .some }]
  lifecycles := [
    { name := "service", states := ["draft", "live", "retired"],
      edges := [("draft", "live"), ("live", "retired")], final := ["retired"] }]


/-- The harbor vocabulary has nothing to report: `WF` is decidable, by
running `check`. -/
theorem harbor_wf : check harbor = [] := by decide

end Calculus.Ontology
