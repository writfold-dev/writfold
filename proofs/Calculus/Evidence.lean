import Calculus.Word
import Calculus.Account
/-!
# Evidence: classes, policy, one record decides (calculus.md 3.2 to 3.4, 3.13)
-/
namespace Calculus

/-- How a fact came to be recorded. `reported` is what a harness said
happened (law S); it is the weakest class and no policy takes it. -/
inductive Class where
  | checked | attested | waived | reported
  deriving DecidableEq, Repr

/-- What the deciding record of an obligation says now. -/
inductive Standing where
  | satisfied            -- a mechanical pass about the present
  | attested | waived | reported
  | unmet                -- open, stale or failed
  | unknown
  deriving DecidableEq, Repr

/-- The class a standing stands on, when it stands. -/
def Standing.cls : Standing → Option Class
  | .satisfied => some .checked
  | .attested => some .attested
  | .waived => some .waived
  | .reported => some .reported
  | _ => none

/-- 3.3 in one definition: the standing a record of class `c` can reach.
A record that is not about the present reaches none. -/
def stand (c : Class) (aboutPresent : Bool) (outcome : Tri) : Standing :=
  if !aboutPresent then .unmet
  else match c, outcome with
    | .checked, .yes => .satisfied
    | .checked, .no => .unmet
    | .checked, .unknown => .unknown
    | .attested, _ => .attested
    | .waived, _ => .waived
    | .reported, _ => .reported

/-- A class is never promoted. -/
theorem class_never_promoted (c : Class) (p : Bool) (o : Tri) (c' : Class)
    (h : (stand c p o).cls = some c') : c' = c := by
  revert h; cases c <;> cases p <;> cases o <;> simp [stand, Standing.cls] <;> exact fun h => h.symm

/-- Only a current mechanical pass is satisfied. -/
theorem satisfied_only_by_current_pass (c : Class) (p : Bool) (o : Tri)
    (h : stand c p o = .satisfied) : c = .checked ∧ p = true ∧ o = .yes := by
  revert h; cases c <;> cases p <;> cases o <;> simp [stand]

/-- A policy: the standings an obligation takes. There is no field for
`reported`, so no policy can take it. -/
structure Accept where
  satisfied : Bool
  attested : Bool
  waived : Bool
  deriving DecidableEq, Repr

def Accept.top : Accept := ⟨true, true, true⟩
def Accept.inf (a b : Accept) : Accept :=
  ⟨a.satisfied && b.satisfied, a.attested && b.attested, a.waived && b.waived⟩
def Accept.le (a b : Accept) : Prop :=
  (a.satisfied → b.satisfied) ∧ (a.attested → b.attested) ∧ (a.waived → b.waived)

/-- L2: does this standing meet the obligation? -/
def met (s : Standing) (a : Accept) : Bool :=
  match s with
  | .satisfied => a.satisfied
  | .attested => a.attested
  | .waived => a.waived
  | _ => false

/-- 3.4: narrowing is a meet, exactly. -/
theorem met_inf (s : Standing) (a b : Accept) : met s (a.inf b) = (met s a && met s b) := by
  cases s <;> simp [met, Accept.inf]

/-- A narrower policy meets no more than a wider one. -/
theorem met_narrows (s : Standing) {a b : Accept} (h : a.le b) : met s a = true → met s b = true := by
  cases s <;> simp [met] <;> first | exact h.1 | exact h.2.1 | exact h.2.2

/-- Law S: a reported fact meets no policy. -/
theorem reported_never_met (a : Accept) : met .reported a = false := rfl
/-- Unknown meets no policy. -/
theorem unknown_never_met (a : Accept) : met .unknown a = false := rfl

/-- Narrowing does not depend on order. -/
theorem inf_comm (a b : Accept) : a.inf b = b.inf a := by
  cases a; cases b; simp [Accept.inf, Bool.and_comm]
/-- Narrowing groups freely. -/
theorem inf_assoc (a b c : Accept) : (a.inf b).inf c = a.inf (b.inf c) := by
  cases a; cases b; cases c; simp [Accept.inf, Bool.and_assoc]
/-- Narrowing by the same policy changes nothing. -/
theorem inf_idem (a : Accept) : a.inf a = a := by cases a; simp [Accept.inf]
/-- Narrowing by the widest policy changes nothing. -/
theorem inf_top (a : Accept) : a.inf .top = a := by cases a; simp [Accept.inf, Accept.top]

/-- 3.2: of the records that count (bound, intact, of this subject), the
one with the greatest `seq` decides; a later one wins a tie. -/
def deciding {α : Type} (seq : α → Nat) (counts : α → Bool) (rs : List α) : Option α :=
  (rs.filter counts).foldl
    (fun best r => match best with
      | none => some r
      | some b => if seq b ≤ seq r then some r else some b) none

/-- No record decides exactly when none counts. -/
theorem deciding_none_iff {α : Type} (seq : α → Nat) (counts : α → Bool) (rs : List α) :
    deciding seq counts rs = none ↔ ∀ r ∈ rs, counts r = false := by
  unfold deciding
  have key : ∀ (l : List α) (init : Option α),
      l.foldl (fun best r => match best with
        | none => some r
        | some b => if seq b ≤ seq r then some r else some b) init = none ↔ init = none ∧ l = [] := by
    intro l
    induction l with
    | nil => intro init; simp
    | cons x xs ih =>
      intro init
      rw [List.foldl_cons, ih]
      cases init <;> simp <;> split <;> simp
  rw [key]
  simp [List.filter_eq_nil_iff]

/-- A record that does not count never changes which record decides. -/
theorem uncounted_never_decides {α : Type} (seq : α → Nat) (counts : α → Bool)
    (rs : List α) (r : α) (h : counts r = false) :
    deciding seq counts (r :: rs) = deciding seq counts rs := by
  simp [deciding, h]

/-- The deciding record is one of the records that count. -/
theorem deciding_mem {α : Type} (seq : α → Nat) (counts : α → Bool) (rs : List α) (r : α)
    (h : deciding seq counts rs = some r) : r ∈ rs ∧ counts r = true := by
  unfold deciding at h
  have key : ∀ (l : List α) (init : Option α) (x : α),
      l.foldl (fun best r => match best with
        | none => some r
        | some b => if seq b ≤ seq r then some r else some b) init = some x →
      x ∈ l ∨ init = some x := by
    intro l
    induction l with
    | nil => intro init x h; exact Or.inr h
    | cons y ys ih =>
      intro init x h
      rw [List.foldl_cons] at h
      rcases ih _ x h with hx | hx
      · exact Or.inl (List.mem_cons_of_mem _ hx)
      · cases init with
        | none => simp at hx; exact Or.inl (by simp [hx])
        | some b =>
          simp only at hx
          split at hx
          · simp at hx; exact Or.inl (by simp [hx])
          · exact Or.inr hx
  rcases key _ none r h with hm | hm
  · exact ⟨(List.mem_filter.mp hm).1, by simpa using (List.mem_filter.mp hm).2⟩
  · cases hm

/-- 3.2: the deciding record is the newest of those that count. -/
theorem deciding_is_newest {α : Type} (seq : α → Nat) (counts : α → Bool) (rs : List α) (r : α)
    (h : deciding seq counts rs = some r) : ∀ r' ∈ rs, counts r' = true → seq r' ≤ seq r := by
  unfold deciding at h
  have key : ∀ (l : List α) (init : Option α) (x : α),
      l.foldl (fun best r => match best with
        | none => some r
        | some b => if seq b ≤ seq r then some r else some b) init = some x →
      (∀ y ∈ l, seq y ≤ seq x) ∧ (∀ b, init = some b → seq b ≤ seq x) := by
    intro l
    induction l with
    | nil => intro init x h; simp at h; subst h; exact ⟨by simp, fun b hb => by simp_all⟩
    | cons y ys ih =>
      intro init x h
      rw [List.foldl_cons] at h
      obtain ⟨hl, hi⟩ := ih _ x h
      cases init with
      | none =>
        simp only at hi
        refine ⟨?_, by simp⟩
        intro z hz
        rcases List.mem_cons.mp hz with rfl | hz
        · exact hi z rfl
        · exact hl z hz
      | some b =>
        simp only at hi
        split at hi
        · rename_i hle
          refine ⟨?_, fun b' hb' => ?_⟩
          · intro z hz
            rcases List.mem_cons.mp hz with rfl | hz
            · exact hi z rfl
            · exact hl z hz
          · simp at hb'; subst hb'; exact Nat.le_trans hle (hi _ rfl)
        · rename_i hle
          refine ⟨?_, fun b' hb' => ?_⟩
          · intro z hz
            rcases List.mem_cons.mp hz with rfl | hz
            · have := hi b rfl; omega
            · exact hl z hz
          · simp at hb'; subst hb'; exact hi _ rfl
  intro r' hr' hc
  exact (key _ none r h).1 r' (List.mem_filter.mpr ⟨hr', by simpa using hc⟩)

/-- 3.2: a record that counts never loses to an older one. -/
theorem older_never_outvotes {α : Type} (seq : α → Nat) (counts : α → Bool) (rs : List α)
    (newer older : α) (hn : newer ∈ rs) (hc : counts newer = true) (hlt : seq older < seq newer) :
    deciding seq counts rs ≠ some older := by
  intro h
  have := deciding_is_newest seq counts rs older h newer hn hc
  omega

/-! ## Law P, provenance (RFC 2026-11-29-evidence-provenance) -/

/-- Who issued a cited reference. Writfold ran a command (`check`) or
compared bytes (`citation`); a worker's report bound to a prepared
invocation (`report`); a recorded look, which is its recorder's word
(`look`); a statement (`statement`). Fixed by the reference's form, never
by what it says. -/
inductive Issuer where
  | check | citation | report | look | statement
  deriving DecidableEq, Repr

/-- The class an issuer's reference reaches when it grounds (3.3, as
built: `ground` gives a look and a report the checked class). -/
def Issuer.cls : Issuer → Class
  | .statement => .attested
  | _ => .checked

/-- Only a statement stands on the attested class; every other issuer's
reference is checked when it grounds. -/
theorem attested_only_statement (i : Issuer) : i.cls = .attested ↔ i = .statement := by
  cases i <;> simp [Issuer.cls]

/-- What a reference was made for, seen from the obligation citing it. -/
inductive Aim where
  | this | other | nobody
  deriving DecidableEq, Repr

/-- How an obligation asks its references to be bound to it: any grounded
reference; evidence of its own; only evidence it names. A chain:
`named ≤ own ≤ any`. -/
inductive Binding where
  | named | own | any
  deriving DecidableEq, Repr

/-- A binding's place in the chain `named ≤ own ≤ any`. -/
def Binding.rank : Binding → Nat
  | .named => 0
  | .own => 1
  | .any => 2

/-- The tighter of two bindings. -/
def Binding.min (a b : Binding) : Binding := if a.rank ≤ b.rank then a else b

/-- What an item asks of its references (`evidence = "own"` on the gate,
the item in `own_evidence`, an `evidence_from` entry naming its evidence):
listed as its own, it asks for its own; naming its evidence, only what it
names; else the gate's default. -/
def Binding.need (defaultOwn listedOwn named : Bool) : Binding :=
  if listedOwn then .own else if named then .named else if defaultOwn then .own else .any

/-- A gate's default of own evidence only narrows what an item takes. -/
theorem need_default_narrows (o n : Bool) :
    (Binding.need true o n).rank ≤ (Binding.need false o n).rank := by
  cases o <;> cases n <;> simp [Binding.need, Binding.rank]

/-- A gate's default never loosens an item that names its evidence. -/
theorem need_default_keeps_named : Binding.need true false true = .named := rfl

/-- One cited reference, as the caller found it. `named`: the obligation
names it (a gate, an agent profile). -/
structure Cited where
  grounds : Bool
  issuer : Issuer
  aim : Aim
  named : Bool

/-- What an obligation wants of the references cited for it. -/
structure Want where
  takes : Issuer → Bool
  binding : Binding

/-- The widest want: any grounded reference of any issuer. -/
def Want.top : Want := ⟨fun _ => true, .any⟩

/-- Narrowing two wants: an issuer both take, the tighter binding. -/
def Want.inf (a b : Want) : Want := ⟨fun i => a.takes i && b.takes i, a.binding.min b.binding⟩

/-- `a` is at least as narrow as `b`. -/
def Want.le (a b : Want) : Prop :=
  (∀ i, a.takes i = true → b.takes i = true) ∧ a.binding.rank ≤ b.binding.rank

/-- How a reference made for `aim`, named or not, relates to an obligation:
the classes `answers` tells apart. Made for another obligation wins over
being named. -/
inductive Tie where
  | named | this | other | unbound
  deriving DecidableEq, Repr

/-- The tie of a reference. -/
def Tie.of (named : Bool) (aim : Aim) : Tie :=
  match aim, named with
  | .other, _ => .other
  | _, true => .named
  | .this, false => .this
  | .nobody, false => .unbound

/-- Made for another obligation wins over being named. -/
theorem tie_other_wins (named : Bool) : Tie.of named .other = .other := rfl

/-- Only a reference the obligation names is tied as named. -/
theorem tie_named_needs_naming (named : Bool) (aim : Aim) (h : Tie.of named aim = .named) :
    named = true := by
  cases aim <;> cases named <;> simp_all [Tie.of]

/-- Whether a reference tied this way is bound as a binding asks. -/
def Tie.bound : Binding → Tie → Bool
  | .any, _ => true
  | .own, .named | .own, .this => true
  | .own, _ => false
  | .named, .named => true
  | .named, _ => false

/-- Law P: a cited reference answers an obligation only when it grounds,
its issuer is one the obligation takes, and it is bound as the obligation
asks: not made for another obligation, and named where the obligation
names its evidence. -/
def answers (w : Want) (c : Cited) : Bool :=
  c.grounds && w.takes c.issuer && (Tie.of c.named c.aim).bound w.binding

/-- An obligation is answered when some cited reference answers it. -/
def answered (w : Want) (cs : List Cited) : Bool := cs.any (answers w)

/-- The aim of a reference made for `m`, seen from obligation `i`. -/
def aimOf {ι : Type} [DecidableEq ι] (m : Option ι) (i : ι) : Aim :=
  match m with
  | none => .nobody
  | some j => if j = i then .this else .other

/-- An ungrounded reference answers nothing. -/
theorem answers_needs_ground (w : Want) (c : Cited) (h : c.grounds = false) :
    answers w c = false := by simp [answers, h]

/-- A reference of an issuer the obligation does not take answers nothing. -/
theorem answers_needs_taken (w : Want) (c : Cited) (h : w.takes c.issuer = false) :
    answers w c = false := by simp [answers, h]

/-- Evidence made for another obligation answers none that asks for its own
or names its evidence, whoever issued it. -/
theorem other_never_answers_bound (w : Want) (c : Cited) (hb : w.binding ≠ .any)
    (ha : c.aim = .other) : answers w c = false := by
  cases hw : w.binding <;> simp_all [answers, Tie.of, Tie.bound]

/-- The bindings form a chain: what a tighter binding takes, a looser one
takes too. -/
theorem bound_mono (t : Tie) {a b : Binding} (h : a.rank ≤ b.rank) :
    t.bound a = true → t.bound b = true := by
  cases a <;> cases b <;> cases t <;> simp_all [Tie.bound, Binding.rank]

/-- Narrowing is a meet, exactly: a reference answers the narrowed want when
it answers both. -/
theorem answers_inf (a b : Want) (c : Cited) :
    answers (a.inf b) c = (answers a c && answers b c) := by
  simp only [answers, Want.inf, Binding.min]
  cases c.grounds <;> cases a.takes c.issuer <;> cases b.takes c.issuer <;> simp
  cases ha : a.binding <;> cases hb : b.binding <;> cases Tie.of c.named c.aim <;>
    simp [Tie.bound, Binding.rank]

/-- A narrower want is answered by no more references. -/
theorem want_narrows {a b : Want} (h : a.le b) (c : Cited) :
    answers a c = true → answers b c = true := by
  simp only [answers, Bool.and_eq_true]
  intro ⟨⟨g, t⟩, bd⟩
  exact ⟨⟨g, h.1 _ t⟩, bound_mono _ h.2 bd⟩

/-- The widest want is answered by any grounded reference (the rule before
binding existed). -/
theorem want_top (c : Cited) : answers .top c = c.grounds := by
  cases h : Tie.of c.named c.aim <;> simp [answers, Want.top, Tie.bound, h]

/-- An obligation is answered exactly when some cited reference answers it:
`Calculus.search` over the cited references, found by a witness. -/
theorem answered_iff_witness (w : Want) (cs : List Cited) :
    answered w cs = true ↔ ∃ c ∈ cs, answers w c = true := by
  simp [answered, List.any_eq_true]

/-- `answered` is the existential word: its yes is `search_yes_iff`. -/
theorem answered_is_search (w : Want) (cs : List Cited) (isWhole : Bool) :
    search isWhole (answered w cs) = .yes ↔ ∃ c ∈ cs, answers w c = true := by
  rw [search_yes_iff, answered_iff_witness]

/-- A reference made for one obligation and named by none answers at most
one obligation that asks for its own evidence. -/
theorem own_is_unshared {ι : Type} [DecidableEq ι] (m : Option ι) (i j : ι)
    (g : Bool) (is : Issuer) (w v : Want) (hw : w.binding = .own) (hv : v.binding = .own)
    (hi : answers w ⟨g, is, aimOf m i, false⟩ = true)
    (hj : answers v ⟨g, is, aimOf m j, false⟩ = true) : i = j := by
  cases m with
  | none => simp [answers, aimOf, Tie.of, Tie.bound, hw] at hi
  | some k =>
    by_cases hki : k = i <;> by_cases hkj : k = j <;>
      simp_all [answers, aimOf, Tie.of, Tie.bound]

/-- The standing a grounded reference of a class reaches. -/
def Class.standing : Class → Standing
  | .checked => .satisfied
  | .attested => .attested
  | .waived => .waived
  | .reported => .reported

/-- The issuers whose class a policy accepts. -/
def Accept.issuers (a : Accept) (i : Issuer) : Bool := met i.cls.standing a

/-- Taking exactly the issuers whose class a policy accepts answers as
accepting by class does: `takes` is `Accept` one level down. -/
theorem issuer_refines_class (a : Accept) (b : Binding) (c : Cited) :
    answers ⟨a.issuers, b⟩ c =
      (c.grounds && met c.issuer.cls.standing a && (Tie.of c.named c.aim).bound b) := rfl

/-- The widest policy takes every issuer. -/
theorem issuers_top (i : Issuer) : Accept.top.issuers i = true := by
  cases i <;> rfl

/-- A reference as it grounds now. -/
def Cited.ground (c : Cited) (g : Bool) : Cited := { c with grounds := g }

/-- Grounding never changes a reference's issuer, nor the class it can
stand on. -/
theorem issuer_never_promoted (c : Cited) (g : Bool) (p : Bool) (o : Tri) (k : Class)
    (h : (stand (c.ground g).issuer.cls p o).cls = some k) :
    (c.ground g).issuer = c.issuer ∧ k = c.issuer.cls :=
  ⟨rfl, class_never_promoted _ p o k h⟩

end Calculus
