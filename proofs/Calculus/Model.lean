/-!
# Which model, and at what effort, a child runs on (#974,
docs/rfcs/2026-12-22-child-models.md)

Three sources may name a child's model and effort: the `spawn` call, the
child's profile and the session. A name is used only where the operator's
list allows it, and a project's list can only remove from that list. The
session's own model is always allowed. Model names are numbers.
-/
namespace Calculus.Model

/-- An effort a provider knows by name, from least to most. -/
inductive Effort where
  | off | minimal | low | medium | high | xhigh | max
  deriving DecidableEq

/-- Every named effort, least first. -/
def efforts : List Effort := [.off, .minimal, .low, .medium, .high, .xhigh, .max]

/-- An effort as somebody stated it. -/
inductive Stated where
  | unset
  | word (e : Effort)
  | other
  deriving DecidableEq

/-- What one model may be asked for. -/
structure Efforts where
  unset : Bool
  has : Effort → Bool

/-- Whether a set allows what was stated. -/
def takes (set : Efforts) : Stated → Bool
  | .unset => set.unset
  | .word e => set.has e
  | .other => false

/-- What both allow. -/
def both (a b : Efforts) : Efforts := ⟨a.unset && b.unset, fun e => a.has e && b.has e⟩

/-- Whether a set allows anything at all. -/
def opens (set : Efforts) : Bool := set.unset || efforts.any set.has

/-- The effort a child's requests state. -/
inductive Sent where
  | session
  | unset
  | word (e : Effort)
  deriving DecidableEq

/-- The least effort a set names, or none stated. -/
def least (set : Efforts) : Sent :=
  match efforts.find? set.has with
  | some e => .word e
  | none => .unset

/-- One model of a list. -/
structure Row where
  model : Nat
  efforts : Efforts

/-- What the first row of a model allows. -/
def row : List Row → Nat → Option Efforts
  | [], _ => none
  | r :: rest, m => if r.model = m then some r.efforts else row rest m

/-- What one of the operator's rows allows after the project's list. -/
def kept (mine : Row) (project : Option (List Row)) (keep : Nat) : Option Efforts :=
  match project with
  | none => some mine.efforts
  | some theirs =>
    match row theirs mine.model with
    | some e => some (both mine.efforts e)
    | none => if mine.model = keep then some mine.efforts else none

/-- One row of the operator's list after the project's, if it stays. -/
def keptRow (project : Option (List Row)) (keep : Nat) (mine : Row) : Option Row :=
  (kept mine project keep).map fun e => ⟨mine.model, e⟩

/-- The operator's list met with a project's, which can only remove. -/
def narrow (operator : List Row) (project : Option (List Row)) (keep : Nat) : List Row :=
  operator.filterMap (keptRow project keep)

/-- The main agent's choice, and what its model takes where no list says. -/
structure Session where
  model : Nat
  effort : Stated
  takes : Efforts

/-- What a `spawn` call or a profile asks for. -/
structure Request where
  model : Option Nat
  effort : Option Stated

/-- What the session's model may be asked for. -/
def own (s : Session) (allowed : List Row) : Efforts := (row allowed s.model).getD s.takes

/-- What a model may be asked for, or none when a child may not have it. -/
def usable (s : Session) (allowed : List Row) (m : Nat) : Option Efforts :=
  if m = s.model then some (own s allowed)
  else (row allowed m).bind fun e => if opens e then some e else none

/-- One row of the list as a name a refusal carries, if it does. -/
def otherRow (s : Session) (allowed : List Row) (r : Row) : Option Row :=
  if r.model = s.model then none
  else (usable s allowed r.model).map fun e => ⟨r.model, e⟩

/-- The allowed models other than the session's. -/
def others (s : Session) (allowed : List Row) : List Row := allowed.filterMap (otherRow s allowed)

/-- Who named the model. -/
inductive Source where
  | spawn | profile | session
  deriving DecidableEq

/-- What a refusal is about. -/
inductive Unallowed where
  | spawnModel | spawnEffort | profileModel | profileEffort
  deriving DecidableEq

/-- What a child runs on, or why it does not start. -/
inductive Chosen where
  | use (model : Nat) (effort : Sent) (source : Source) (droppedModel droppedEffort : Bool)
  | refused (why : Unallowed) (session : Efforts) (others : List Row)

/-- The model half of the decision. -/
inductive Picked where
  | use (model : Nat) (efforts : Efforts) (source : Source) (dropped : Bool)
  | refused (why : Unallowed)

/-- The model: the `spawn` call's, else the profile's, else the session's. -/
def pickModel (spawn profile : Option Nat) (s : Session) (allowed : List Row) (strict : Bool) :
    Picked :=
  match spawn with
  | some m =>
    match usable s allowed m with
    | some e => .use m e .spawn false
    | none => .refused .spawnModel
  | none =>
    match profile with
    | some m =>
      match usable s allowed m with
      | some e => .use m e .profile false
      | none =>
        if strict then .refused .profileModel
        else .use s.model (own s allowed) .session true
    | none => .use s.model (own s allowed) .session false

/-- The effort of a model when nobody names one. -/
def inherited (s : Session) (m : Nat) (set : Efforts) : Sent :=
  if m = s.model then .session
  else if takes set s.effort then .session
  else if set.unset then .unset
  else least set

/-- The profile's effort, where it applies to the model in use. -/
def profiles (profile : Request) (m : Nat) : Option Stated :=
  match profile.model with
  | none => profile.effort
  | some named => if named = m then profile.effort else none

/-- A stated effort as the one to send. -/
def sent : Stated → Sent
  | .word e => .word e
  | .unset => .unset
  | .other => .unset

/-- A refusal, with every allowed name. -/
def refusal (why : Unallowed) (s : Session) (allowed : List Row) : Chosen :=
  .refused why (own s allowed) (others s allowed)

/-- What a child runs on. -/
def choose (spawn profile : Request) (s : Session) (allowed : List Row) (strict : Bool) : Chosen :=
  match pickModel spawn.model profile.model s allowed strict with
  | .refused why => refusal why s allowed
  | .use m set source dropped =>
    match spawn.effort with
    | some w =>
      if takes set w then .use m (sent w) source dropped false
      else refusal .spawnEffort s allowed
    | none =>
      match profiles profile m with
      | some w =>
        if takes set w then .use m (sent w) source dropped false
        else if strict then refusal .profileEffort s allowed
        else .use m (inherited s m set) source dropped true
      | none => .use m (inherited s m set) source dropped false

/-- The effort a child's requests end up stating. -/
def resolved (s : Session) : Sent → Stated
  | .session => s.effort
  | .unset => .unset
  | .word e => .word e

/-- Everything `a` allows, `b` allows. -/
def Within (a b : Efforts) : Prop := ∀ w, takes a w = true → takes b w = true

/-- The meet allows what was stated exactly when both sides do. -/
theorem both_exact (a b : Efforts) (w : Stated) :
    takes (both a b) w = true ↔ takes a w = true ∧ takes b w = true := by
  cases w <;> simp [takes, both]

/-- A set is open exactly when something stated is allowed by it. -/
theorem opens_iff (set : Efforts) : opens set = true ↔ ∃ w, takes set w = true := by
  constructor
  · intro h
    simp only [opens, Bool.or_eq_true, List.any_eq_true] at h
    rcases h with hu | ⟨e, _, hh⟩
    · exact ⟨.unset, hu⟩
    · exact ⟨.word e, hh⟩
  · rintro ⟨w, hw⟩
    cases w with
    | unset => simp only [takes] at hw; simp [opens, hw]
    | other => simp [takes] at hw
    | word e =>
      simp only [takes] at hw
      simp only [opens, Bool.or_eq_true, List.any_eq_true]
      exact Or.inr ⟨e, by cases e <;> simp [efforts], hw⟩

/-- What the row of a model allows is a row of the list. -/
theorem row_mem (rows : List Row) (m : Nat) (e : Efforts) (h : row rows m = some e) :
    ⟨m, e⟩ ∈ rows := by
  induction rows with
  | nil => simp [row] at h
  | cons r rest ih =>
    simp only [row] at h
    split at h
    · rename_i hm
      cases h
      subst hm
      exact List.mem_cons_self
    · exact List.mem_cons_of_mem _ (ih h)

/-- What a kept row allows, the operator's row it came from allows. -/
theorem kept_within (r : Row) (project : Option (List Row)) (keep : Nat) (e : Efforts)
    (h : kept r project keep = some e) : Within e r.efforts := by
  unfold kept at h
  split at h
  · cases h
    exact fun _ hw => hw
  · split at h
    · cases h
      exact fun w hw => ((both_exact _ _ w).mp hw).1
    · split at h
      · cases h
        exact fun _ hw => hw
      · cases h

/-- What a narrowed list says of a model is what the operator's first row of
it keeps: a project adds no row. -/
theorem row_narrow (operator : List Row) (project : Option (List Row)) (keep m : Nat) :
    row (narrow operator project keep) m =
      (row operator m).bind fun e => kept ⟨m, e⟩ project keep := by
  induction operator with
  | nil => rfl
  | cons r rest ih =>
    by_cases hm : r.model = m
    · subst hm
      have hr : row (r :: rest) r.model = some r.efforts := by simp [row]
      rw [hr, Option.bind_some]
      have hkr : kept ⟨r.model, r.efforts⟩ project keep = kept r project keep := rfl
      rw [hkr]
      cases hk : kept r project keep with
      | some e => simp [narrow, keptRow, hk, row]
      | none =>
        have hn : narrow (r :: rest) project keep = narrow rest project keep := by
          simp [narrow, keptRow, hk]
        rw [hn, ih]
        cases hrest : row rest r.model with
        | none => rfl
        | some e =>
          simp only [Option.bind_some]
          unfold kept at hk ⊢
          cases project with
          | none => cases hk
          | some theirs =>
            dsimp only at hk ⊢
            cases ht : row theirs r.model with
            | some _ => simp [ht] at hk
            | none =>
              simp only [ht] at hk ⊢
              split at hk
              · cases hk
              · rename_i hne
                exact if_neg hne
    · have hr : row (r :: rest) m = row rest m := by simp [row, hm]
      rw [hr, ← ih]
      cases hk : kept r project keep with
      | some e => simp [narrow, keptRow, hk, row, hm]
      | none => simp [narrow, keptRow, hk]

/-- Narrowing by a project's list gives no model, and no effort of a model,
that the operator's list did not give: a repository cannot widen what the
operator allows, not even by leaving a model out. -/
theorem project_never_widens (s : Session) (operator : List Row) (project : Option (List Row))
    (m : Nat) (e : Efforts)
    (h : usable s (narrow operator project s.model) m = some e) :
    ∃ e', usable s operator m = some e' ∧ Within e e' := by
  unfold usable at h ⊢
  split at h
  · rename_i hm
    refine ⟨own s operator, by simp [hm], ?_⟩
    cases h
    unfold own
    rw [row_narrow]
    cases hr : row operator s.model with
    | none => exact fun _ hw => hw
    | some mine =>
      have : ∃ k, kept ⟨s.model, mine⟩ project s.model = some k := by
        unfold kept
        cases project with
        | none => exact ⟨_, rfl⟩
        | some theirs =>
          dsimp only
          split
          · exact ⟨_, rfl⟩
          · exact ⟨_, if_pos rfl⟩
      obtain ⟨k, hk⟩ := this
      simp only [Option.bind_some, hk, Option.getD_some]
      exact kept_within _ _ _ _ hk
  · rename_i hm
    rw [row_narrow] at h
    cases hr : row operator m with
    | none => simp [hr] at h
    | some mine =>
      cases hk : kept ⟨m, mine⟩ project s.model with
      | none => simp [hr, hk] at h
      | some k =>
        simp only [hr, hk, Option.bind_some] at h
        split at h
        · rename_i ho
          cases h
          have hw := kept_within _ _ _ _ hk
          exact ⟨mine, by simp [hm, (opens_iff _).mpr (((opens_iff _).mp ho).imp fun w h => hw w h)], hw⟩
        · cases h

/-- A project that has a list leaves a child only the models it names, with
no more efforts than it gives each: the session's model alone is not the
project's to remove. -/
theorem project_only_keeps_named (s : Session) (operator theirs : List Row) (m : Nat)
    (e : Efforts) (hm : m ≠ s.model)
    (h : usable s (narrow operator (some theirs) s.model) m = some e) :
    ∃ e', row theirs m = some e' ∧ Within e e' := by
  unfold usable at h
  simp only [hm, if_false] at h
  rw [row_narrow] at h
  cases hr : row operator m with
  | none => simp [hr] at h
  | some mine =>
    cases ht : row theirs m with
    | none => simp [hr, kept, ht, hm] at h
    | some named =>
      simp only [hr, kept, ht, Option.bind_some] at h
      split at h
      · cases h
        refine ⟨named, rfl, ?_⟩
        intro w hw
        cases w <;> simp_all [takes, both]
      · cases h

/-- The session's model is always usable, with its row's cap or what it
takes. -/
theorem own_is_usable (s : Session) (allowed : List Row) :
    usable s allowed s.model = some (own s allowed) := by
  simp [usable]

/-- A model that is not the session's and has no row is not one a child may
have. -/
theorem usable_unlisted (s : Session) (allowed : List Row) (m : Nat) (hm : m ≠ s.model)
    (hr : row allowed m = none) : usable s allowed m = none := by
  simp [usable, hm, hr]

/-- The session's model, and any model that takes the session's effort, keeps
the session's effort when nobody names one. -/
theorem inherited_keeps_the_session (s : Session) (m : Nat) (set : Efforts)
    (h : m = s.model ∨ takes set s.effort = true) : inherited s m set = .session := by
  unfold inherited
  split
  · rfl
  · rename_i hm
    rcases h with h | h
    · exact absurd h hm
    · simp [h]

/-- A profile's effort is for the model the profile names, or for any where
it names none. -/
theorem profiles_only_its_model (p : Request) (m : Nat) (w : Stated) (h : profiles p m = some w) :
    p.effort = some w ∧ (p.model = none ∨ p.model = some m) := by
  unfold profiles at h
  split at h
  · exact ⟨h, Or.inl ‹_›⟩
  · split at h
    · subst m
      exact ⟨h, Or.inr ‹_›⟩
    · cases h

/-- The model the decision takes is one a child may have, with the set it may
be asked for. -/
theorem pickModel_usable (spawn profile : Option Nat) (s : Session) (allowed : List Row)
    (strict : Bool) (m : Nat) (set : Efforts) (source : Source) (dropped : Bool)
    (h : pickModel spawn profile s allowed strict = .use m set source dropped) :
    usable s allowed m = some set := by
  unfold pickModel at h
  split at h
  · split at h
    · rename_i hu
      cases h
      exact hu
    · cases h
  · split at h
    · split at h
      · rename_i hu
        cases h
        exact hu
      · split at h
        · cases h
        · cases h
          simp [usable]
    · cases h
      simp [usable]

/-- A choice comes from the model half, with an effort of its set or an
inherited one. -/
theorem choose_use (spawn profile : Request) (s : Session) (allowed : List Row) (strict : Bool)
    (m : Nat) (effort : Sent) (source : Source) (dm de : Bool)
    (h : choose spawn profile s allowed strict = .use m effort source dm de) :
    ∃ set, pickModel spawn.model profile.model s allowed strict = .use m set source dm ∧
      ((∃ w, takes set w = true ∧ effort = sent w) ∨ effort = inherited s m set) := by
  unfold choose at h
  split at h
  · cases h
  · rename_i m' set source' dropped hp
    split at h
    · split at h
      · rename_i w _ ht
        cases h
        exact ⟨set, hp, Or.inl ⟨w, ht, rfl⟩⟩
      · cases h
    · split at h
      · split at h
        · rename_i w _ ht
          cases h
          exact ⟨set, hp, Or.inl ⟨w, ht, rfl⟩⟩
        · split at h
          · cases h
          · cases h
            exact ⟨set, hp, Or.inr rfl⟩
      · cases h
        exact ⟨set, hp, Or.inr rfl⟩

/-- The model a child runs on is the session's or one the list allows. -/
theorem never_outside_allowed (spawn profile : Request) (s : Session) (allowed : List Row)
    (strict : Bool) (m : Nat) (effort : Sent) (source : Source) (dm de : Bool)
    (h : choose spawn profile s allowed strict = .use m effort source dm de) :
    m = s.model ∨ ∃ r ∈ allowed, r.model = m ∧ opens r.efforts = true := by
  obtain ⟨set, hp, _⟩ := choose_use _ _ _ _ _ _ _ _ _ _ h
  have hu := pickModel_usable _ _ _ _ _ _ _ _ _ hp
  unfold usable at hu
  split at hu
  · exact Or.inl ‹_›
  · cases hr : row allowed m with
    | none => simp [hr] at hu
    | some e =>
      simp only [hr, Option.bind_some] at hu
      split at hu
      · exact Or.inr ⟨⟨m, e⟩, row_mem _ _ _ hr, rfl, ‹_›⟩
      · cases hu

/-- A stated effort that is allowed is still allowed as sent. -/
theorem takes_sent (set : Efforts) (s : Session) (w : Stated) (h : takes set w = true) :
    takes set (resolved s (sent w)) = true := by
  cases w <;> simp_all [sent, resolved, takes]

/-- The least effort of an open set that allows no unstated one is allowed. -/
theorem takes_least (set : Efforts) (s : Session) (ho : opens set = true)
    (hu : set.unset = false) : takes set (resolved s (least set)) = true := by
  unfold least
  split
  · rename_i e he
    have := List.find?_some he
    simpa [resolved, takes] using this
  · rename_i hn
    simp only [opens, hu, Bool.false_or, List.any_eq_true] at ho
    obtain ⟨e, he, hh⟩ := ho
    exact absurd hh (by simpa using List.find?_eq_none.mp hn e he)

/-- The effort a child states is one the list allows its model, or it is the
session's own on the session's own model. -/
theorem effort_within (spawn profile : Request) (s : Session) (allowed : List Row)
    (strict : Bool) (m : Nat) (effort : Sent) (source : Source) (dm de : Bool)
    (h : choose spawn profile s allowed strict = .use m effort source dm de) :
    ∃ set, usable s allowed m = some set ∧
      (takes set (resolved s effort) = true ∨ (m = s.model ∧ effort = .session)) := by
  obtain ⟨set, hp, he⟩ := choose_use _ _ _ _ _ _ _ _ _ _ h
  have hu := pickModel_usable _ _ _ _ _ _ _ _ _ hp
  refine ⟨set, hu, ?_⟩
  rcases he with ⟨w, ht, rfl⟩ | rfl
  · exact Or.inl (takes_sent _ _ _ ht)
  · unfold inherited
    split
    · exact Or.inr ⟨‹_›, rfl⟩
    · rename_i hm
      split
      · exact Or.inl ‹_›
      · split
        · exact Or.inl (by simpa [resolved, takes])
        · rename_i hun
          have ho : opens set = true := by
            unfold usable at hu
            simp only [hm, if_false] at hu
            cases hr : row allowed m with
            | none => simp [hr] at hu
            | some e =>
              simp only [hr, Option.bind_some] at hu
              split at hu
              · cases hu
                assumption
              · cases hu
          exact Or.inl (takes_least _ _ ho (by simpa using hun))

/-- The most specific name wins, and `source` says whose it was: the `spawn`
call's, else the profile's where it is allowed, else the session's. -/
theorem spawn_over_profile_over_session (spawn profile : Request) (s : Session)
    (allowed : List Row) (strict : Bool) (m : Nat) (effort : Sent) (source : Source)
    (dm de : Bool)
    (h : choose spawn profile s allowed strict = .use m effort source dm de) :
    (∀ x, spawn.model = some x → m = x ∧ source = .spawn) ∧
    (∀ x, spawn.model = none → profile.model = some x → (usable s allowed x).isSome = true →
      m = x ∧ source = .profile) ∧
    (spawn.model = none → (∀ x, profile.model = some x → usable s allowed x = none) →
      m = s.model ∧ source = .session) ∧
    (∀ w, spawn.effort = some w → effort = sent w) := by
  obtain ⟨set, hp, _⟩ := choose_use _ _ _ _ _ _ _ _ _ _ h
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro x hx
    rw [hx] at hp
    unfold pickModel at hp
    dsimp only at hp
    split at hp
    · cases hp
      exact ⟨rfl, rfl⟩
    · cases hp
  · intro x hs hx hu
    rw [hs, hx] at hp
    unfold pickModel at hp
    dsimp only at hp
    cases hux : usable s allowed x with
    | none => simp [hux] at hu
    | some e =>
      simp only [hux] at hp
      cases hp
      exact ⟨rfl, rfl⟩
  · intro hs hnone
    rw [hs] at hp
    cases hpm : profile.model with
    | none =>
      rw [hpm] at hp
      simp only [pickModel] at hp
      cases hp
      exact ⟨rfl, rfl⟩
    | some x =>
      rw [hpm] at hp
      simp only [pickModel, hnone x hpm] at hp
      split at hp
      · cases hp
      · cases hp
        exact ⟨rfl, rfl⟩
  · intro w hw
    unfold choose at h
    rw [hp] at h
    simp only [hw] at h
    split at h
    · cases h
      rfl
    · cases h

/-- With no model and no effort named anywhere, a child runs on exactly the
session's choice. -/
theorem inherit_when_unnamed (s : Session) (allowed : List Row) (strict : Bool) :
    choose ⟨none, none⟩ ⟨none, none⟩ s allowed strict =
      .use s.model .session .session false false := by
  simp [choose, pickModel, profiles, inherited]

/-- A `spawn` name that is not allowed is refused, never replaced. -/
theorem spawn_outside_refused (spawn profile : Request) (s : Session) (allowed : List Row)
    (strict : Bool) (x : Nat) (hx : spawn.model = some x) (hu : usable s allowed x = none) :
    choose spawn profile s allowed strict = refusal .spawnModel s allowed := by
  simp [choose, pickModel, hx, hu]

/-- A `spawn` effort the model may not be asked for is refused, never
replaced. -/
theorem spawn_effort_refused (spawn profile : Request) (s : Session) (allowed : List Row)
    (strict : Bool) (m : Nat) (set : Efforts) (source : Source) (dropped : Bool) (w : Stated)
    (hp : pickModel spawn.model profile.model s allowed strict = .use m set source dropped)
    (hw : spawn.effort = some w) (ht : takes set w = false) :
    choose spawn profile s allowed strict = refusal .spawnEffort s allowed := by
  simp [choose, hp, hw, ht]

/-- A profile's name that is not allowed gives the session's choice, and
says so: a repository's profile does not stop an operator who has no list. -/
theorem profile_outside_falls_back (profile : Request) (s : Session) (allowed : List Row)
    (x : Nat) (hx : profile.model = some x) (hu : usable s allowed x = none) :
    choose ⟨none, none⟩ profile s allowed false =
      .use s.model .session .session true false := by
  have hne : x ≠ s.model := by
    intro e
    simp [usable, e] at hu
  simp [choose, pickModel, profiles, inherited, hx, hu, hne]

/-- Where the operator is strict, a profile's name that is not allowed is
refused. -/
theorem strict_refuses_a_profile (spawn profile : Request) (s : Session) (allowed : List Row)
    (x : Nat) (hs : spawn.model = none) (hx : profile.model = some x)
    (hu : usable s allowed x = none) :
    choose spawn profile s allowed true = refusal .profileModel s allowed := by
  simp [choose, pickModel, hs, hx, hu]

/-- What a grandchild is given, its parent could have been given: the set
passed down only narrows. -/
theorem child_never_widens (spawn profile : Request) (s : Session) (parent : List Row)
    (project : Option (List Row)) (strict : Bool) (m : Nat) (effort : Sent) (source : Source)
    (dm de : Bool)
    (h : choose spawn profile s (narrow parent project s.model) strict =
      .use m effort source dm de) :
    ∃ set, usable s parent m = some set ∧
      (takes set (resolved s effort) = true ∨ (m = s.model ∧ effort = .session)) := by
  obtain ⟨set, hu, he⟩ := effort_within _ _ _ _ _ _ _ _ _ _ h
  obtain ⟨wider, hw, hin⟩ := project_never_widens _ _ _ _ _ hu
  exact ⟨wider, hw, he.imp (hin _) id⟩

/-- The names a refusal carries are exactly the allowed ones. -/
theorem others_exact (s : Session) (allowed : List Row) (m : Nat) (e : Efforts) :
    ⟨m, e⟩ ∈ others s allowed ↔ m ≠ s.model ∧ usable s allowed m = some e := by
  unfold others
  rw [List.mem_filterMap]
  constructor
  · rintro ⟨r, _, hr⟩
    unfold otherRow at hr
    split at hr
    · cases hr
    · rename_i hne
      cases hu : usable s allowed r.model with
      | none => simp [hu] at hr
      | some e' =>
        simp only [hu, Option.map_some, Option.some.injEq, Row.mk.injEq] at hr
        obtain ⟨rfl, rfl⟩ := hr
        exact ⟨hne, hu⟩
  · rintro ⟨hne, hu⟩
    have hr : ∃ mine, row allowed m = some mine := by
      unfold usable at hu
      simp only [hne, if_false] at hu
      cases hr : row allowed m with
      | none => simp [hr] at hu
      | some mine => exact ⟨mine, rfl⟩
    obtain ⟨mine, hr⟩ := hr
    exact ⟨⟨m, mine⟩, row_mem _ _ _ hr, by simp [otherRow, hne, hu]⟩

/-- A refusal carries what the session's model may be asked for and every
other allowed model, and no other. -/
theorem refusal_names_the_set (spawn profile : Request) (s : Session) (allowed : List Row)
    (strict : Bool) (why : Unallowed) (mine : Efforts) (names : List Row)
    (h : choose spawn profile s allowed strict = .refused why mine names) :
    usable s allowed s.model = some mine ∧
      ∀ m e, ⟨m, e⟩ ∈ names ↔ m ≠ s.model ∧ usable s allowed m = some e := by
  have key : mine = own s allowed ∧ names = others s allowed := by
    unfold choose refusal at h
    split at h
    · cases h
      exact ⟨rfl, rfl⟩
    · split at h
      · split at h
        · cases h
        · cases h
          exact ⟨rfl, rfl⟩
      · split at h
        · split at h
          · cases h
          · split at h
            · cases h
              exact ⟨rfl, rfl⟩
            · cases h
        · cases h
  obtain ⟨rfl, rfl⟩ := key
  exact ⟨by simp [usable], others_exact s allowed⟩

end Calculus.Model
