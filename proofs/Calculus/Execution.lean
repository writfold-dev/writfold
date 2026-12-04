import Calculus.Account
import Calculus.Counted
import Calculus.Evidence
/-!
# The execution view (#332, RFC 2026-12-02-execution-vocabulary-view)

A derived view of Writfold's own tools, skills, profiles, plans, steps,
gates, invocations and evidence, built from the definitions and records
that already exist. Three statements come before the view is built:

- **An asserted edge has a source** (`execution_edge_has_source`). Every
  edge the view asserts is the edge of an authored field or a recorded
  event it was given; a definition whose name merely matches asserts
  nothing. A resolved edge points at the one definition of the expected
  sort with that identifier (`execution_reference_unique`, law R), and a
  reference that does not resolve stays in the view as an unresolved edge
  (`execution_unresolved_kept`).
- **"No edge" needs the whole (law U)** (`execution_absence_needs_whole`).
  A scope is accounted: each definition root that was read is judged; an
  unread, missing or ambiguous root, and each reference that did not
  resolve, is left over. "There is no such edge" is said only over a scope
  with nothing left over; a witness is enough in any scope.
- **A class is never promoted (law P)** (`execution_class_not_promoted`).
  An edge's evidence is a declaration (an authored grant, requirement or
  obligation), an observation (a recorded event, a worker's report) or a
  record that stands (a receipt or statement of a class). The standing the
  view shows stands on the class of its source: a declaration has none, an
  observation is reported, and a record stands as `stand` says.

A fourth comes with the question the view answers (stage 9 of the journey,
#358): **a question is `out:R` over the view's edges**
(`execution_ask_end_has_source`, `execution_ask_none_needs_whole`). It
asks of one node and one relation which ends its edges of that relation
reach; every end is the target of such an edge, a witness is enough in any
scope, and "none" needs the scope read whole and every such edge resolved.

Reading the files, naming the identities, walking the run and rendering the
view are tested IO (`writfold-kb`'s `execution` module). The Rust says the
second statement through the proved `account::whole` and `account::search`,
and copies each standing from the existing judgment.
-/
namespace Calculus.Execution

/-! ## An asserted edge has a source -/

/-- A definition the view can point at: its sort (`tool`, `skill`,
`agent`, `template`, ...) and its identifier. -/
structure Def where
  sort : String
  id : String
  deriving DecidableEq, Repr

/-- What resolving one reference found. -/
inductive Target where
  | one (d : Def)
  | none
  | ambiguous
  deriving DecidableEq, Repr

/-- The definitions of the expected sort with that identifier. -/
def matching (ds : List Def) (sort id : String) : List Def :=
  ds.filter fun d => d.sort == sort && d.id == id

/-- A reference resolves when exactly one definition of the expected sort
has its identifier; none is unresolved, more than one is ambiguous. -/
def resolveRef (ds : List Def) (sort id : String) : Target :=
  match matching ds sort id with
  | [d] => .one d
  | [] => .none
  | _ => .ambiguous

/-- One source of an edge: an authored field (a file and its key) or a
recorded event (its file), the relation it states, the sort it expects and
the identifier it names. -/
structure Field where
  site : String
  rel : String
  sort : String
  ref : String
  deriving DecidableEq, Repr

/-- An edge of the view: where it was read, what it relates, and what its
reference resolved to. -/
structure Edge where
  site : String
  rel : String
  ref : String
  target : Target
  deriving DecidableEq, Repr

/-- The edge a field states. -/
def Field.edge (ds : List Def) (f : Field) : Edge :=
  ⟨f.site, f.rel, f.ref, resolveRef ds f.sort f.ref⟩

/-- The view's edges: one for each field, and none for a matching name. -/
def edges (ds : List Def) (fs : List Field) : List Edge := fs.map (Field.edge ds)

/-- Whether an edge's reference resolved. -/
def Edge.resolved (e : Edge) : Bool :=
  match e.target with
  | .one _ => true
  | _ => false

/-- The edges the view asserts: those that resolved. -/
def asserted (ds : List Def) (fs : List Field) : List Edge :=
  (edges ds fs).filter Edge.resolved

/-- Every edge the view asserts is the edge of a field it was given: its
site, relation and reference are that field's. -/
theorem execution_edge_has_source (ds : List Def) (fs : List Field) (e : Edge)
    (h : e ∈ asserted ds fs) : ∃ f ∈ fs, f.site = e.site ∧ f.rel = e.rel ∧ f.ref = e.ref := by
  simp only [asserted, edges, List.mem_filter, List.mem_map] at h
  obtain ⟨⟨f, hf, rfl⟩, _⟩ := h
  exact ⟨f, hf, rfl, rfl, rfl⟩

/-- A reference that does not resolve is not deleted: each field's edge is
in the view, resolved or not. -/
theorem execution_unresolved_kept (ds : List Def) (fs : List Field) (f : Field)
    (h : f ∈ fs) : f.edge ds ∈ edges ds fs :=
  List.mem_map_of_mem h

/-- A resolved reference points at the one definition of the expected sort
with that identifier. -/
theorem execution_reference_unique (ds : List Def) (sort id : String) (d : Def)
    (h : resolveRef ds sort id = .one d) :
    d ∈ ds ∧ d.sort = sort ∧ d.id = id ∧
      ∀ d' ∈ ds, d'.sort = sort → d'.id = id → d' = d := by
  have hm : matching ds sort id = [d] := by
    unfold resolveRef at h
    split at h
    · cases h; assumption
    · cases h
    · cases h
  have hin : d ∈ matching ds sort id := by rw [hm]; exact List.mem_singleton_self _
  simp only [matching, List.mem_filter, Bool.and_eq_true, beq_iff_eq] at hin
  refine ⟨hin.1, hin.2.1, hin.2.2, fun d' hd' hs hi => ?_⟩
  have : d' ∈ matching ds sort id := by
    simp only [matching, List.mem_filter, Bool.and_eq_true, beq_iff_eq]
    exact ⟨hd', hs, hi⟩
  rw [hm] at this
  exact List.mem_singleton.mp this

/-! ## "No edge" needs the whole (law U) -/

/-- How a definition root (the KB root, a repository in view) or a run was
read. -/
inductive Root where
  | read
  | unread
  | missing
  | ambiguous
  deriving DecidableEq, Repr

/-- A root that was read is judged; any other is left over. -/
def Root.member : Root → Member
  | .read => .judged
  | .unread | .missing | .ambiguous => .remainder

/-- A scope the view answers over: its roots, and how many of the
references read from them did not resolve. -/
structure Scope where
  roots : List Root
  unresolved : Nat
  deriving DecidableEq, Repr

/-- What the scope leaves over: each root not read, each unresolved
reference. -/
def Scope.members (s : Scope) : List Member :=
  s.roots.map Root.member ++ List.replicate s.unresolved Member.remainder

/-- "Is there such an edge": a search over the scope. -/
def anyEdge (s : Scope) (found : Bool) : Tri := search (whole s.members) found

/-- An edge found is found in any scope, whole or not. -/
theorem execution_edge_witness (s : Scope) : anyEdge s true = .yes := by
  simp [anyEdge, search]

/-- A scope with every root read and every reference resolved that found
nothing says there is none. -/
theorem execution_whole_none (s : Scope) (hr : ∀ r ∈ s.roots, r = .read)
    (hu : s.unresolved = 0) : anyEdge s false = .no := by
  have hw : whole s.members = true := by
    rw [whole_iff_no_remainder]
    simp only [Scope.members, hu, List.replicate_zero, List.append_nil, List.mem_map]
    rintro ⟨r, hm, he⟩
    rw [hr r hm] at he
    cases he
  simp [anyEdge, search, hw]

/-- Law U: "there is no such edge" is said only over a scope with nothing
left over. -/
theorem execution_absence_needs_whole (s : Scope) (f : Bool) (h : anyEdge s f = .no) :
    whole s.members = true :=
  absence_needs_whole _ _ h

/-- An unread, missing or ambiguous root never lets the view say there is
no such edge. -/
theorem execution_unread_root_never_none (s : Scope) (f : Bool) (r : Root)
    (hm : r ∈ s.roots) (hr : r ≠ .read) : anyEdge s f ≠ .no := by
  intro hn
  have hw := (whole_iff_no_remainder _).mp (execution_absence_needs_whole s f hn)
  apply hw
  simp only [Scope.members, List.mem_append, List.mem_map]
  refine Or.inl ⟨r, hm, ?_⟩
  cases r <;> simp_all [Root.member]

/-- A reference that did not resolve leaves "none" untold. -/
theorem execution_unresolved_never_none (s : Scope) (f : Bool) (h : 0 < s.unresolved) :
    anyEdge s f ≠ .no := by
  intro hn
  have hw := (whole_iff_no_remainder _).mp (execution_absence_needs_whole s f hn)
  apply hw
  simp only [Scope.members, List.mem_append, List.mem_replicate]
  right
  exact ⟨by omega, trivial⟩

/-! ## A class is never promoted (law P) -/

/-- Where an edge's evidence comes from: an authored declaration (a grant,
a requirement, an obligation), an observation (a recorded event, a
worker's report), or a record that stands (a receipt or a statement), of
its class, about the present or not, with its outcome. -/
inductive Source where
  | declaration
  | observation
  | record (c : Class) (aboutPresent : Bool) (outcome : Tri)

/-- The class an edge's source carries: a declaration none, an observation
the reported class, a record its own. -/
def Source.cls : Source → Option Class
  | .declaration => none
  | .observation => some .reported
  | .record c _ _ => some c

/-- The standing the view shows for an edge: none for a declaration, which
says what may happen and not what did; reported for an observation; for a
record, what `stand` gives it. -/
def Source.standing : Source → Option Standing
  | .declaration => none
  | .observation => some .reported
  | .record c p o => some (stand c p o)

/-- Law P said of the view: the standing shown for an edge stands on the
class of its source and no other. -/
theorem execution_class_not_promoted (s : Source) (c : Class)
    (h : s.standing.bind Standing.cls = some c) : s.cls = some c := by
  cases s with
  | declaration => cases h
  | observation => simpa [Source.standing, Source.cls, Standing.cls] using h
  | record c' p o =>
    simp only [Source.standing, Option.bind_some, Source.cls] at h ⊢
    rw [class_never_promoted c' p o c h]

/-- A grant is never an observed call: a declaration has no standing. -/
theorem execution_grant_never_observed : Source.declaration.standing = none := rfl

/-- An observation meets no policy: a reported call is not checked
evidence. -/
theorem execution_observation_never_met (a : Accept) (st : Standing)
    (h : Source.observation.standing = some st) : met st a = false := by
  simp only [Source.standing, Option.some.injEq] at h
  subst h
  exact reported_never_met a

/-- Only a current mechanical pass of a checked record is satisfied. -/
theorem execution_satisfied_only_checked (s : Source) (h : s.standing = some .satisfied) :
    ∃ p o, s = .record .checked p o ∧ p = true ∧ o = .yes := by
  cases s with
  | declaration => cases h
  | observation => cases h
  | record c p o =>
    simp only [Source.standing, Option.some.injEq] at h
    obtain ⟨hc, hp, ho⟩ := satisfied_only_by_current_pass c p o h
    exact ⟨p, o, by rw [hc], hp, ho⟩

/-! ## A question is `out:R` over the view's edges (stage 9, #358)

`writfold kb agent view --from NODE --rel REL [--to NODE]` asks of one node
and one relation: which ends do its edges of that relation reach, is there
one, and is a named one among them. It is law V's `out:R` (`atLeastOne`)
read over the view's edges, and the Rust asks the one judgment `find
--where`'s `out:R` reads (`instance::interpret`, #357); the link is
`Writfold/Conform/Execution.lean`. The scope is the node's: the definitions
for a definition, the run for a run's record, and `calls` for `called`,
whose root nothing reads, so whether a tool was called is never "no". -/

/-- Whether a reference resolved to one definition. -/
def Target.isOne : Target → Bool
  | .one _ => true
  | .none | .ambiguous => false

/-- One edge as a question reads it: the node it is from, its relation and
what its reference resolved to. -/
structure Hop where
  src : String
  rel : String
  target : Target
  deriving DecidableEq, Repr

/-- One edge read into the ends of `src` over `rel`: a resolved one adds the
definition it names; one that did not resolve leaves the ends not whole; any
other edge changes nothing. -/
def askStep (src rel : String) (acc : List Def × Bool) (h : Hop) : List Def × Bool :=
  if h.src = src ∧ h.rel = rel then
    match h.target with
    | .one d => (acc.1 ++ [d], acc.2)
    | .none => (acc.1, false)
    | .ambiguous => (acc.1, false)
  else acc

/-- The ends of `src` over `rel` in edge order, and whether they are all of
them: the scope was read whole and every such edge resolved. -/
def askEnds (whole : Bool) (hs : List Hop) (src rel : String) : List Def × Bool :=
  hs.foldl (askStep src rel) ([], whole)

/-- "Is there an edge `rel` from `src`": `out:R` over its ends (law V). -/
def ask (whole : Bool) (hs : List Hop) (src rel : String) : Tri :=
  atLeastOne (askEnds whole hs src rel).2 (askEnds whole hs src rel).1

/-- "Does an edge `rel` from `src` reach `d`": a search over the same ends. -/
def askTo (whole : Bool) (hs : List Hop) (src rel : String) (d : Def) : Tri :=
  search (askEnds whole hs src rel).2 ((askEnds whole hs src rel).1.contains d)

/-- An end of the fold is one it started with or the target of a resolved
edge of the relation from the node. -/
theorem askStep_fold_mem (s r : String) (d : Def) :
    ∀ (hs : List Hop) (acc : List Def × Bool),
      d ∈ (hs.foldl (askStep s r) acc).1 ↔
        d ∈ acc.1 ∨ ∃ h ∈ hs, h.src = s ∧ h.rel = r ∧ h.target = .one d
  | [], acc => by simp
  | h :: hs, acc => by
    rw [List.foldl_cons, askStep_fold_mem s r d hs]
    unfold askStep
    by_cases hc : h.src = s ∧ h.rel = r
    · rw [if_pos hc]
      cases ht : h.target with
      | one e =>
        simp only [List.mem_append, List.mem_cons, List.not_mem_nil, or_false]
        constructor
        · rintro ((h1 | rfl) | ⟨k, hk, hk1⟩)
          · exact Or.inl h1
          · exact Or.inr ⟨h, Or.inl rfl, hc.1, hc.2, ht⟩
          · exact Or.inr ⟨k, Or.inr hk, hk1⟩
        · rintro (h1 | ⟨k, (rfl | hk), hk1⟩)
          · exact Or.inl (Or.inl h1)
          · rw [ht] at hk1
            exact Or.inl (Or.inr (Target.one.inj hk1.2.2).symm)
          · exact Or.inr ⟨k, hk, hk1⟩
      | none =>
        simp only [List.mem_cons]
        constructor
        · rintro (h1 | ⟨k, hk, hk1⟩)
          · exact Or.inl h1
          · exact Or.inr ⟨k, Or.inr hk, hk1⟩
        · rintro (h1 | ⟨k, (rfl | hk), hk1⟩)
          · exact Or.inl h1
          · rw [ht] at hk1; cases hk1.2.2
          · exact Or.inr ⟨k, hk, hk1⟩
      | ambiguous =>
        simp only [List.mem_cons]
        constructor
        · rintro (h1 | ⟨k, hk, hk1⟩)
          · exact Or.inl h1
          · exact Or.inr ⟨k, Or.inr hk, hk1⟩
        · rintro (h1 | ⟨k, (rfl | hk), hk1⟩)
          · exact Or.inl h1
          · rw [ht] at hk1; cases hk1.2.2
          · exact Or.inr ⟨k, hk, hk1⟩
    · rw [if_neg hc]
      simp only [List.mem_cons]
      constructor
      · rintro (h1 | ⟨k, hk, hk1⟩)
        · exact Or.inl h1
        · exact Or.inr ⟨k, Or.inr hk, hk1⟩
      · rintro (h1 | ⟨k, (rfl | hk), hk1⟩)
        · exact Or.inl h1
        · exact absurd ⟨hk1.1, hk1.2.1⟩ hc
        · exact Or.inr ⟨k, hk, hk1⟩

/-- The fold's ends are whole exactly when they started whole and every edge
of the relation from the node resolved. -/
theorem askStep_fold_whole (s r : String) :
    ∀ (hs : List Hop) (acc : List Def × Bool),
      (hs.foldl (askStep s r) acc).2 = true ↔
        acc.2 = true ∧ ∀ h ∈ hs, h.src = s → h.rel = r → h.target.isOne = true
  | [], acc => by simp
  | h :: hs, acc => by
    rw [List.foldl_cons, askStep_fold_whole s r hs]
    unfold askStep
    by_cases hc : h.src = s ∧ h.rel = r
    · rw [if_pos hc]
      cases ht : h.target with
      | one e =>
        simp only [List.mem_cons, forall_eq_or_imp, ht, Target.isOne]
        constructor
        · rintro ⟨h1, h2⟩; exact ⟨h1, fun _ _ => trivial, h2⟩
        · rintro ⟨h1, _, h2⟩; exact ⟨h1, h2⟩
      | none =>
        simp only [List.mem_cons, forall_eq_or_imp, ht, Target.isOne]
        constructor
        · rintro ⟨h1, _⟩; cases h1
        · rintro ⟨_, h2, _⟩; exact absurd (h2 hc.1 hc.2) (by simp)
      | ambiguous =>
        simp only [List.mem_cons, forall_eq_or_imp, ht, Target.isOne]
        constructor
        · rintro ⟨h1, _⟩; cases h1
        · rintro ⟨_, h2, _⟩; exact absurd (h2 hc.1 hc.2) (by simp)
    · rw [if_neg hc]
      simp only [List.mem_cons, forall_eq_or_imp]
      constructor
      · rintro ⟨h1, h2⟩; exact ⟨h1, fun h3 h4 => absurd ⟨h3, h4⟩ hc, h2⟩
      · rintro ⟨h1, _, h2⟩; exact ⟨h1, h2⟩

/-- Every end a question gives is the target of an edge of that relation
from that node: an end is never invented from a matching name (law R). -/
theorem execution_ask_end_has_source (w : Bool) (hs : List Hop) (s r : String) (d : Def)
    (h : d ∈ (askEnds w hs s r).1) :
    ∃ k ∈ hs, k.src = s ∧ k.rel = r ∧ k.target = .one d := by
  rw [askEnds, askStep_fold_mem] at h
  rcases h with h | h
  · cases h
  · exact h

/-- A resolved edge of the relation from the node is a witness, in any
scope, whole or not; and it answers the question about its own target. -/
theorem execution_ask_witness (w : Bool) (hs : List Hop) (s r : String) (d : Def)
    (h : ∃ k ∈ hs, k.src = s ∧ k.rel = r ∧ k.target = .one d) :
    ask w hs s r = .yes ∧ askTo w hs s r d = .yes := by
  have hm : d ∈ (askEnds w hs s r).1 := by
    rw [askEnds, askStep_fold_mem]; exact Or.inr h
  have hne : (askEnds w hs s r).1.isEmpty = false := by
    cases he : (askEnds w hs s r).1 with
    | nil => rw [he] at hm; cases hm
    | cons _ _ => rfl
  refine ⟨?_, ?_⟩
  · simp [ask, atLeastOne, search, hne]
  · simp [askTo, search, hm]

/-- Law U: "none" is said only over a scope read whole, with every edge of
the relation from the node resolved. -/
theorem execution_ask_none_needs_whole (w : Bool) (hs : List Hop) (s r : String)
    (h : ask w hs s r = .no) :
    w = true ∧ ∀ k ∈ hs, k.src = s → k.rel = r → k.target.isOne = true := by
  have hw := absence_needs_whole _ _ h
  rw [askEnds, askStep_fold_whole] at hw
  exact hw

/-- The same for a named end. -/
theorem execution_ask_to_none_needs_whole (w : Bool) (hs : List Hop) (s r : String) (d : Def)
    (h : askTo w hs s r d = .no) :
    w = true ∧ ∀ k ∈ hs, k.src = s → k.rel = r → k.target.isOne = true := by
  have hw := absence_needs_whole _ _ h
  rw [askEnds, askStep_fold_whole] at hw
  exact hw

/-- A scope not read whole (the `calls` scope among them) never says
"none": whether a tool was called is never "no" from a grant. -/
theorem execution_ask_unread_never_none (hs : List Hop) (s r : String) (d : Def) :
    ask false hs s r ≠ .no ∧ askTo false hs s r d ≠ .no := by
  refine ⟨fun h => ?_, fun h => ?_⟩
  · have := (execution_ask_none_needs_whole _ _ _ _ h).1; cases this
  · have := (execution_ask_to_none_needs_whole _ _ _ _ _ h).1; cases this

/-- An edge of the relation from the node that is missing or ambiguous
leaves "none" untold, for every end. -/
theorem execution_ask_unresolved_never_none (w : Bool) (hs : List Hop) (s r : String) (d : Def)
    (h : ∃ k ∈ hs, k.src = s ∧ k.rel = r ∧ k.target.isOne = false) :
    ask w hs s r ≠ .no ∧ askTo w hs s r d ≠ .no := by
  obtain ⟨k, hk, hs', hr, ho⟩ := h
  refine ⟨fun hn => ?_, fun hn => ?_⟩
  · have := (execution_ask_none_needs_whole _ _ _ _ hn).2 k hk hs' hr
    rw [ho] at this; cases this
  · have := (execution_ask_to_none_needs_whole _ _ _ _ _ hn).2 k hk hs' hr
    rw [ho] at this; cases this

/-- Over a whole scope with no edge of the relation from the node, the
answer is "none". -/
theorem execution_ask_whole_none (hs : List Hop) (s r : String)
    (h : ∀ k ∈ hs, k.src = s → k.rel ≠ r) : ask true hs s r = .no := by
  have he : (askEnds true hs s r).1 = [] := by
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro d hd
    obtain ⟨k, hk, h1, h2, _⟩ := execution_ask_end_has_source _ _ _ _ _ hd
    exact h k hk h1 h2
  have hw : (askEnds true hs s r).2 = true := by
    rw [askEnds, askStep_fold_whole]
    exact ⟨rfl, fun k hk h1 h2 => absurd h2 (h k hk h1)⟩
  simp [ask, atLeastOne, search, he, hw]

end Calculus.Execution
