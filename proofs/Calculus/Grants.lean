import Calculus.Word
/-!
# What an agent may do, and what a subagent inherits (#478,
docs/rfcs/2026-12-18-harness-effect-kernels.md)

A grant set says, for each kind of effect, whether an agent holds it. A
child's grants are the meet of what its spawn asked for and what its parent
holds, so no descendant, at any depth, holds an effect an ancestor lacks.
-/
namespace Calculus.Grants

/-- One kind of effect a call can have. -/
inductive Effect where
  | read | write | shell | network | kb | gate | plan | skill | spawn | mail | deliver | publish | commit | ask
  deriving DecidableEq

/-- The effects an agent holds. -/
abbrev Grants := Effect → Bool

/-- What both allow. -/
def meet (asked parent : Grants) : Grants := fun e => asked e && parent e

/-- A child's grants, or none when the parent may not spawn. -/
def child (parent asked : Grants) : Option Grants :=
  if parent .spawn then some (meet asked parent) else none

/-- The meet allows an effect exactly when both sides do. -/
theorem meet_exact (asked parent : Grants) (e : Effect) :
    meet asked parent e = true ↔ asked e = true ∧ parent e = true := by
  simp [meet]

/-- Whatever a child is allowed, its parent is allowed. -/
theorem grants_narrow (parent asked c : Grants) (h : child parent asked = some c) (e : Effect)
    (he : c e = true) : parent e = true := by
  unfold child at h
  split at h
  · cases h; exact ((meet_exact _ _ _).mp he).2
  · cases h

/-- Whatever a child is allowed, it asked for. -/
theorem never_more_than_asked (parent asked c : Grants) (h : child parent asked = some c)
    (e : Effect) (he : c e = true) : asked e = true := by
  unfold child at h
  split at h
  · cases h; exact ((meet_exact _ _ _).mp he).1
  · cases h

/-- A profile cannot grant (#531): whatever a child spawned by a profile is
allowed, the profile's asks named it and its parent was allowed it. The
profile says only what the child asks for. -/
theorem profile_only_asks (parent asks c : Grants) (h : child parent asks = some c) (e : Effect)
    (he : c e = true) : asks e = true ∧ parent e = true :=
  ⟨never_more_than_asked parent asks c h e he, grants_narrow parent asks c h e he⟩

/-- Only a parent allowed to spawn has a child. -/
theorem spawn_needs_spawn (parent asked c : Grants) (h : child parent asked = some c) :
    parent .spawn = true := by
  unfold child at h
  split at h
  · assumption
  · cases h

/-- A line of descent: each spawn's answer from the previous agent's grants. -/
def descend : Grants → List Grants → Option Grants
  | g, [] => some g
  | g, a :: rest => (child g a).bind (fun c => descend c rest)

/-- A descendant at any depth is allowed only what its first ancestor is. -/
theorem narrow_trans (root : Grants) (asks : List Grants) (d : Grants)
    (h : descend root asks = some d) (e : Effect) (he : d e = true) : root e = true := by
  induction asks generalizing root with
  | nil => simp [descend] at h; subst h; exact he
  | cons a rest ih =>
    simp only [descend, Option.bind_eq_some_iff] at h
    obtain ⟨c, hc, hd⟩ := h
    exact grants_narrow root a c hc e (ih c hd)

/-- A child's grants and what its parent keeps while the child lives: the
plan effect is lent, so when the child holds it the parent does not. -/
def lend (parent asked : Grants) : Option (Grants × Grants) :=
  if parent .spawn then
    let kid := meet asked parent
    if kid .plan then some (fun e => if e = .plan then false else parent e, kid)
    else some (parent, kid)
  else none

/-- What a parent holds again when its child ended: the plan returns if the
child held it. -/
def giveBack (kept kid : Grants) : Grants := fun e =>
  if e = .plan then kept .plan || kid .plan else kept e

/-- A site's decision about a call, bounded by what the agent holds. -/
def within (site : Decision) (held : Grants) (e : Effect) : Decision :=
  if held e then site else .deny

/-- A call whose effect its agent does not hold is denied whatever its site
said. -/
theorem call_within_grants (site : Decision) (held : Grants) (e : Effect)
    (h : held e = false) : within site held e = .deny := by
  simp [within, h]

/-- A call passes only if its agent holds its effect and its site passed. -/
theorem pass_needs_grant (site : Decision) (held : Grants) (e : Effect)
    (h : within site held e = .pass) : held e = true ∧ site = .pass := by
  unfold within at h
  cases hh : held e <;> simp [hh] at h
  exact ⟨rfl, h⟩

/-- The plan effect is lent, never copied: after a spawn at most one of the
parent and the child holds it. -/
theorem one_plan_writer (parent asked kept kid : Grants)
    (h : lend parent asked = some (kept, kid)) : ¬(kept .plan = true ∧ kid .plan = true) := by
  unfold lend at h
  split at h
  · simp only at h
    split at h
    · rename_i hk
      cases h
      simp [hk]
    · rename_i hk
      cases h
      simp at hk
      simp [hk]
  · cases h

/-- Only a parent allowed to spawn lends. -/
theorem lend_needs_spawn (parent asked kept kid : Grants)
    (h : lend parent asked = some (kept, kid)) : parent .spawn = true := by
  unfold lend at h
  split at h
  · assumption
  · cases h

/-- A child holds the plan effect only if its spawn asked for it and its
parent held it. -/
theorem plan_needs_ask_and_parent (parent asked kept kid : Grants)
    (h : lend parent asked = some (kept, kid)) (hp : kid .plan = true) :
    asked .plan = true ∧ parent .plan = true := by
  unfold lend at h
  split at h
  · simp only at h
    split at h <;> cases h <;> simpa [meet] using hp
  · cases h

/-- Every other effect: the child holds it only if asked and the parent
holds it, and the parent keeps at most what it held. -/
theorem lend_narrow (parent asked kept kid : Grants)
    (h : lend parent asked = some (kept, kid)) (e : Effect) :
    (kid e = true → asked e = true ∧ parent e = true) ∧ (kept e = true → parent e = true) := by
  unfold lend at h
  split at h
  · simp only at h
    split at h <;> cases h
    · refine ⟨fun he => by simpa [meet] using he, fun he => ?_⟩
      by_cases hp : e = .plan <;> simp_all
    · exact ⟨fun he => by simpa [meet] using he, id⟩
  · cases h

/-- Spawning and then ending gives the parent back exactly what it held:
the plan is not lost and not made twice. -/
theorem lend_then_give_back (parent asked kept kid : Grants)
    (h : lend parent asked = some (kept, kid)) : giveBack kept kid = parent := by
  funext e
  unfold lend at h
  split at h
  · simp only at h
    split at h
    · rename_i hk
      cases h
      by_cases he : e = .plan
      · subst he
        have : parent .plan = true := by simpa [meet] using (by simpa [meet] using hk : asked .plan = true ∧ parent .plan = true).2
        simp [giveBack, hk, this]
      · simp [giveBack, he]
    · cases h
      by_cases he : e = .plan
      · subst he
        simp_all [giveBack, meet]
      · simp [giveBack, he]
  · cases h

/-- The reading verbs of `kb`, `gate run`, and `plan`/`checkpoint`. -/
inductive Verb where
  | read | gate | plan
  deriving DecidableEq

/-- The kind of a call, as the grants see it. -/
inductive Class where
  | read | write | shell | kb | skill | spawn | mail | deliver | publish | commit | ask
  deriving DecidableEq

/-- The effect of a call: its kind's, and for `kb` its verb's. -/
def effectOf : Class → Verb → Effect
  | .read, _ => .read
  | .write, _ => .write
  | .shell, _ => .shell
  | .kb, .read => .kb
  | .kb, .gate => .gate
  | .kb, .plan => .plan
  | .skill, _ => .skill
  | .spawn, _ => .spawn
  | .mail, _ => .mail
  | .deliver, _ => .deliver
  | .publish, _ => .publish
  | .commit, _ => .commit
  | .ask, _ => .ask

/-- What a child may ask the operator for (#552): the meet of what its
spawn asked and what its parent may ask, under a parent that may spawn. -/
def askableChild (parent parentAskable asked : Grants) : Option Grants :=
  if parent .spawn then some (meet asked parentAskable) else none

/-- A child's askable set is the meet of what its spawn asked and what its
parent may ask: whatever a child may ask for, its parent may ask for and its
spawn named. -/
theorem askable_narrow (parent parentAskable asked c : Grants)
    (h : askableChild parent parentAskable asked = some c) (e : Effect) (he : c e = true) :
    parentAskable e = true ∧ asked e = true := by
  unfold askableChild at h
  split at h
  · cases h; exact ⟨((meet_exact _ _ _).mp he).2, ((meet_exact _ _ _).mp he).1⟩
  · cases h

/-- At any depth: a descendant may ask for nothing an ancestor may not. -/
def descendAskable : Grants → Grants → List (Grants × Grants) → Option Grants
  | _, a, [] => some a
  | g, a, (asked, askedAskable) :: rest =>
    (child g asked).bind (fun kid =>
      (askableChild g a askedAskable).bind (fun ka => descendAskable kid ka rest))

/-- At any depth, through a line of spawns: what a descendant may ask for,
the root may ask for. -/
theorem askable_narrow_trans (grants askable : Grants) (asks : List (Grants × Grants))
    (d : Grants) (h : descendAskable grants askable asks = some d) (e : Effect)
    (he : d e = true) : askable e = true := by
  induction asks generalizing grants askable with
  | nil => simp [descendAskable] at h; subst h; exact he
  | cons a rest ih =>
    obtain ⟨asked, askedAskable⟩ := a
    simp only [descendAskable, Option.bind_eq_some_iff] at h
    obtain ⟨kid, _, ka, hka, hd⟩ := h
    exact (askable_narrow grants askable askedAskable ka hka e (ih kid ka hd)).1

/-- A site's `ask` decision about a call, bounded by what its agent may ask
for: a request outside the set is denied, so no box is raised. -/
def requestWithin (site : Decision) (askable : Grants) (e : Effect) : Decision :=
  within site askable e

/-- A permission request is raised only for an effect its agent may ask for. -/
theorem request_within_askable (askable : Grants) (e : Effect)
    (h : requestWithin .ask askable e = .ask) : askable e = true := by
  unfold requestWithin within at h
  cases hh : askable e <;> simp [hh] at h
  rfl

/-- A request for an effect outside the set is denied whatever the site said. -/
theorem request_outside_denied (site : Decision) (askable : Grants) (e : Effect)
    (h : askable e = false) : requestWithin site askable e = .deny := by
  simp [requestWithin, within, h]

/-- An `ask` call by an agent without the `ask` effect is denied: an instance
of `call_within_grants`. -/
theorem ask_needs_ask (site : Decision) (held : Grants) (h : held .ask = false) :
    within site held (effectOf .ask .read) = .deny :=
  call_within_grants site held _ (by simpa [effectOf] using h)

/-- `kb` is three effects: its verbs differ, so a child that may only read
cannot advance the plan or run a gate. -/
theorem kb_is_three_effects :
    effectOf .kb .read ≠ effectOf .kb .gate ∧ effectOf .kb .gate ≠ effectOf .kb .plan ∧
      effectOf .kb .read ≠ effectOf .kb .plan := by
  simp [effectOf]

/-- Whatever the verb, only a `kb` call can have the plan effect. -/
theorem plan_effect_is_a_plan_verb (c : Class) (v : Verb) (h : effectOf c v = .plan) :
    c = .kb ∧ v = .plan := by
  cases c <;> cases v <;> simp [effectOf] at h ⊢

end Calculus.Grants
