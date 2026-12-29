/-!
# Who said it: the author of a statement (law W, #1717)
(docs/rfcs/2026-12-26-who-said-it.md)

Pure calculus of authorship:
1. `author`: whose word a record is, from who vouches for its filing and
   from nothing else. No `--by` text enters.
2. `classOf`: what each act that carries an author does to an obligation,
   in one closed table.
3. `takes`, `defaultTakes`, `hasKey`, `closed`, `inForce`, `counts`: whether
   a policy takes an author's word. An act without a key is judged by the
   default; no policy takes an unwitnessed settlement.
4. `kept`: the filter applied once before any fold.
5. `actOfStmt`, `countsStmt`, `skipRecorded`: pure statement and skip filters
   composed over extracted `gate::statements`, `gate::standing`, `policy::met`
   and `plan::skipped` in `Writfold.Author`.
6. `Decision`, `Kept`, `keep`, `create`, `keptOf`, `isKept`, `accepts`:
   acceptances from before authorship was recorded, kept once by ID and digest.
-/

namespace Calculus.Author

/-! ## 1. The author -/

/-- Who vouches for the act of filing one record. -/
inductive Witness where
  /-- A harness made the call for a model. -/
  | harness
  /-- The operator answered yes on a box that showed this text. -/
  | answer
  /-- The operator sent this line themselves. -/
  | typed
  /-- The command ran inside a session a hook started. -/
  | marker
  /-- Nobody vouches. -/
  | none
  deriving DecidableEq

/-- Whose word the record is. -/
inductive Author where
  | model | operator | unwitnessed
  deriving DecidableEq

/-- The author a record gets, from who vouches and nothing else. -/
def author : Witness → Author
  | .harness => .model
  | .answer => .operator
  | .typed => .operator
  | .marker => .model
  | .none => .unwitnessed

/-- Law W: no witness is never the operator. Only the operator's own answer
or own line is. -/
theorem no_witness_never_operator (w : Witness) :
    author w = .operator ↔ (w = .answer ∨ w = .typed) := by
  cases w <;> decide

/-- A session's marker, and a harness's own call, are a model's. -/
theorem marker_is_a_model (w : Witness) : author w = .model ↔ (w = .marker ∨ w = .harness) := by
  cases w <;> decide

/-- With nobody vouching the record is unwitnessed: not the operator's and
not a model's. -/
theorem none_is_unwitnessed (w : Witness) : author w = .unwitnessed ↔ w = .none := by
  cases w <;> decide

/-! ## 2. The acts, in one closed table -/

/-- What a word does to an obligation. -/
inductive Class where
  /-- It says the obligation was met. -/
  | meets
  /-- It says the obligation need not be met. -/
  | setsAside
  /-- It takes back a close. -/
  | reopens
  /-- It decides for the project: an acceptance, a consent. -/
  | decides
  /-- It settles what another session proposed. -/
  | settles
  deriving DecidableEq

/-- Every act that files a record with an author. Closed table. -/
inductive Act where
  | attest | coverSupported | coverNoneFound | posted | prepared | accept
  | waive | coverNotApplicable | skip | setAside | repin | adopt | withdraw | void
  | reopen | lifecycleBack
  | coverUnsupported | revise | report | lifecycleOn | decideOther
  | propose | dropOwn | settle | close | allowSecretShape | publish | allowPush
  deriving DecidableEq

/-- The class of each act; `none` for an act that can only lower or that
decides nothing, which is counted whoever filed it. -/
def classOf : Act → Option Class
  | .accept | .allowPush => some .decides
  | .attest | .coverSupported | .coverNoneFound | .posted | .prepared => some .meets
  | .waive | .coverNotApplicable | .skip | .setAside | .repin | .adopt
  | .allowSecretShape | .publish | .withdraw | .void =>
    some .setsAside
  | .reopen | .lifecycleBack => some .reopens
  | .coverUnsupported | .revise | .report | .lifecycleOn | .decideOther
  | .propose | .dropOwn | .close => none
  | .settle => some .settles

/-- The acts that set something aside, all of them. -/
theorem sets_aside_iff (a : Act) :
    classOf a = some .setsAside ↔
      a = .waive ∨ a = .coverNotApplicable ∨ a = .skip ∨ a = .setAside ∨ a = .repin ∨
      a = .adopt ∨ a = .withdraw ∨ a = .void ∨ a = .allowSecretShape ∨ a = .publish := by
  cases a <;> decide

/-- The acts that meet something, all of them. -/
theorem meets_iff (a : Act) :
    classOf a = some .meets ↔
      a = .attest ∨ a = .coverSupported ∨ a = .coverNoneFound ∨ a = .posted ∨ a = .prepared := by
  cases a <;> decide

/-- The acts that decide: a decision's acceptance, and the consent to push. -/
theorem decides_iff (a : Act) : classOf a = some .decides ↔ a = .accept ∨ a = .allowPush := by
  cases a <;> decide

/-- The one act that settles: another session's claim, accepted or dropped. -/
theorem settles_iff (a : Act) : classOf a = some .settles ↔ a = .settle := by
  cases a <;> decide

/-- The acts with no class, all of them: they lower or decide nothing. -/
theorem unclassed_iff (a : Act) :
    classOf a = none ↔
      a = .coverUnsupported ∨ a = .revise ∨ a = .report ∨ a = .lifecycleOn ∨ a = .decideOther ∨
      a = .propose ∨ a = .dropOwn ∨ a = .close := by
  cases a <;> decide

/-- The acts that take back a close, all of them. -/
theorem reopens_iff (a : Act) :
    classOf a = some .reopens ↔ a = .reopen ∨ a = .lifecycleBack := by
  cases a <;> decide

/-! ## 3. Whose word a policy takes -/

/-- The authors a policy takes. -/
structure Takes where
  model : Bool
  operator : Bool
  unwitnessed : Bool
  deriving DecidableEq

/-- Default `Takes` when no key is written. -/
def defaultTakes : Class → Takes
  | .meets => ⟨true, true, true⟩
  | .setsAside => ⟨false, true, false⟩
  | .reopens => ⟨true, true, true⟩
  | .decides => ⟨false, true, false⟩
  | .settles => ⟨true, true, false⟩

/-- Whether the policy takes this author's word. -/
def takes (a : Author) (t : Takes) : Bool :=
  match a with
  | .model => t.model
  | .operator => t.operator
  | .unwitnessed => t.unwitnessed

/-- `takes` reads the policy and nothing else. -/
theorem takes_reads_policy (t : Takes) :
    takes .model t = t.model ∧ takes .operator t = t.operator ∧
      takes .unwitnessed t = t.unwitnessed :=
  ⟨rfl, rfl, rfl⟩

/-- By default only the operator sets anything aside. -/
theorem default_only_operator_sets_aside (a : Author) :
    takes a (defaultTakes .setsAside) = true ↔ a = .operator := by
  cases a <;> decide

/-- By default only the operator accepts a decision. -/
theorem default_only_operator_decides (a : Author) :
    takes a (defaultTakes .decides) = true ↔ a = .operator := by
  cases a <;> decide

/-- By default the operator's word counts for every class. -/
theorem default_takes_the_operator (c : Class) : takes .operator (defaultTakes c) = true := by
  cases c <;> decide

/-- By default an unwitnessed word counts exactly where a model's does,
except for settlements. -/
theorem default_unwitnessed_as_model (c : Class) (h : c ≠ .settles) :
    takes .unwitnessed (defaultTakes c) = takes .model (defaultTakes c) := by
  cases c <;> first | decide | exact absurd rfl h

/-- By default nobody's unwitnessed word settles a claim. -/
theorem default_settles_not_unwitnessed : takes .unwitnessed (defaultTakes .settles) = false := by
  decide

/-- By default a model's statement on an attested gate counts. -/
theorem default_model_statement_counts : takes .model (defaultTakes .meets) = true := by
  decide

/-- Whether a project's file can say whose word an act takes. -/
def hasKey : Act → Bool
  | .attest | .coverSupported | .coverNoneFound => true   -- attested_from
  | .waive | .coverNotApplicable => true                  -- waived_from
  | .skip => true                                         -- skipped_from
  | .reopen | .lifecycleBack => true                      -- reopened_from
  | .accept => true                                       -- accepted_from
  | .settle => true                                       -- settled_from
  | .posted | .prepared => false
  | .setAside | .repin | .adopt | .withdraw | .void => false
  | .allowSecretShape | .publish | .allowPush => false
  | .coverUnsupported | .revise | .report | .lifecycleOn | .decideOther => false
  | .propose | .dropOwn | .close => false

/-- What no key can open: no policy takes an unwitnessed settlement. -/
def closed (c : Class) (t : Takes) : Takes :=
  match c with
  | .settles => { t with unwitnessed := false }
  | .meets | .setsAside | .reopens | .decides => t

/-- The `Takes` in force for an act of a class: the project's where the act
has a key, else the default, closed by `closed`. -/
def inForce (pol : Class → Takes) (act : Act) (c : Class) : Takes :=
  closed c (if hasKey act then pol c else defaultTakes c)

/-- Whether a filed record counts under `pol`. -/
def counts (pol : Class → Takes) (act : Act) (w : Witness) : Bool :=
  match classOf act with
  | none => true
  | some c => takes (author w) (inForce pol act c)

/-- The acts with a key, all of them. -/
theorem keyed_iff (a : Act) :
    hasKey a = true ↔
      a = .attest ∨ a = .coverSupported ∨ a = .coverNoneFound ∨ a = .waive ∨
      a = .coverNotApplicable ∨ a = .skip ∨ a = .reopen ∨ a = .lifecycleBack ∨
      a = .accept ∨ a = .settle := by
  cases a <;> decide

/-- An act without a key is opened by no policy: it counts as under the
defaults whatever the project wrote. -/
theorem no_key_no_policy (pol : Class → Takes) (act : Act) (w : Witness)
    (h : hasKey act = false) : counts pol act w = counts defaultTakes act w := by
  cases act <;> first | rfl | exact absurd h (by decide)

/-- An act without a key that sets aside or decides is the operator's alone
under every policy. -/
theorem keyless_needs_operator (pol : Class → Takes) (act : Act) (w : Witness)
    (hk : hasKey act = false)
    (hc : classOf act = some .setsAside ∨ classOf act = some .decides) :
    counts pol act w = true ↔ (w = .answer ∨ w = .typed) := by
  rw [no_key_no_policy pol act w hk]
  cases act <;> cases w <;> simp_all [counts, classOf, takes, author, defaultTakes, inForce, closed, hasKey]

/-- The consent to push, by name, under every policy. -/
theorem no_policy_opens_push_consent (pol : Class → Takes) (w : Witness) :
    counts pol .allowPush w = true ↔ (w = .answer ∨ w = .typed) :=
  keyless_needs_operator pol .allowPush w rfl (Or.inr rfl)

/-- Publishing a held commit, by name, under every policy. -/
theorem no_policy_opens_publish (pol : Class → Takes) (w : Witness) :
    counts pol .publish w = true ↔ (w = .answer ∨ w = .typed) :=
  keyless_needs_operator pol .publish w rfl (Or.inl rfl)

/-- Letting a write past the secret finder, by name, under every policy. -/
theorem no_policy_opens_secret_shape (pol : Class → Takes) (w : Witness) :
    counts pol .allowSecretShape w = true ↔ (w = .answer ∨ w = .typed) :=
  keyless_needs_operator pol .allowSecretShape w rfl (Or.inl rfl)

/-- A settlement with no session settles nothing, under every policy. -/
theorem no_session_settles_nothing (pol : Class → Takes) : counts pol .settle .none = false := by
  rfl

/-- With a session, a settlement follows the project's key. -/
theorem witnessed_settlement_follows_key (pol : Class → Takes) (w : Witness) (h : w ≠ .none) :
    counts pol .settle w = takes (author w) (pol .settles) := by
  cases w <;> first | rfl | exact absurd rfl h

/-- A word that can only lower counts whoever filed it. -/
theorem lowering_always_counts (pol : Class → Takes) (w : Witness) :
    counts pol .coverUnsupported w = true := by
  rfl

/-- Under the defaults no act that sets aside counts from anyone but the
operator. -/
theorem default_sets_aside_needs_operator (act : Act) (w : Witness)
    (h : classOf act = some .setsAside) :
    counts defaultTakes act w = true ↔ (w = .answer ∨ w = .typed) := by
  cases act <;> cases w <;> simp_all [counts, classOf, takes, author, defaultTakes, inForce, closed, hasKey]

/-- Under the defaults a word that decides counts from the operator alone. -/
theorem default_decides_needs_operator (act : Act) (w : Witness)
    (h : classOf act = some .decides) :
    counts defaultTakes act w = true ↔ (w = .answer ∨ w = .typed) := by
  cases act <;> cases w <;> simp_all [counts, classOf, takes, author, defaultTakes, inForce, closed, hasKey]

/-- An acceptance, by name: by default the operator's alone. -/
theorem default_acceptance_needs_operator (w : Witness) :
    counts defaultTakes .accept w = true ↔ (w = .answer ∨ w = .typed) :=
  default_decides_needs_operator .accept w rfl

/-- The consent to push, by name: by default the operator's alone. -/
theorem default_push_consent_needs_operator (w : Witness) :
    counts defaultTakes .allowPush w = true ↔ (w = .answer ∨ w = .typed) :=
  default_decides_needs_operator .allowPush w rfl

/-- By default another session's claim is settled by a model or by the
operator. -/
theorem default_settles_needs_a_witness (w : Witness) :
    counts defaultTakes .settle w = true ↔ w ≠ .none := by
  cases w <;> decide

/-! ## 4. The filter and pure statement/skip helpers -/

/-- The records a fold is given: those that count, in their order. -/
def kept {α : Type} (keep : α → Bool) (l : List α) : List α := l.filter keep

/-- A record that does not count changes nothing, wherever it was filed. -/
theorem untaken_changes_nothing {α : Type} (keep : α → Bool) (l₁ l₂ : List α) (x : α)
    (h : keep x = false) : kept keep (l₁ ++ x :: l₂) = kept keep (l₁ ++ l₂) := by
  simp [kept, List.filter_append, h]

/-- When every record counts the fold is given what it is given today. -/
theorem all_taken_is_today {α : Type} (keep : α → Bool) (l : List α)
    (h : ∀ x ∈ l, keep x = true) : kept keep l = l := by
  simpa [kept] using h

/-- When none counts the fold is given nothing. -/
theorem none_taken_is_empty {α : Type} (keep : α → Bool) (l : List α)
    (h : ∀ x ∈ l, keep x = false) : kept keep l = [] := by
  simpa [kept] using h

/-- The filter adds no record. -/
theorem kept_adds_nothing {α : Type} (keep : α → Bool) (l : List α) :
    ∀ x ∈ kept keep l, x ∈ l ∧ keep x = true := by
  intro x hx
  simpa [kept] using hx

/-- A statement's act from its `attested` bit. -/
def actOfStmt (attested : Bool) : Act := if attested then .attest else .waive

/-- Whether a statement counts under the gate's policy. -/
def countsStmt (pol : Class → Takes) (attested : Bool) (w : Witness) : Bool :=
  counts pol (actOfStmt attested) w

/-- An attested statement follows the `meets` policy. -/
theorem countsStmt_attested (pol : Class → Takes) (w : Witness) :
    countsStmt pol true w = takes (author w) (pol .meets) := by
  simp [countsStmt, actOfStmt, counts, classOf, inForce, closed, hasKey]

/-- A waiver follows the `setsAside` policy. -/
theorem countsStmt_waived (pol : Class → Takes) (w : Witness) :
    countsStmt pol false w = takes (author w) (pol .setsAside) := by
  simp [countsStmt, actOfStmt, counts, classOf, inForce, closed, hasKey]

/-- Whether a step has a recorded skip that counts: some skip record's
author is taken. -/
def skipRecorded (pol : Class → Takes) (skips : List Witness) : Bool :=
  !(kept (counts pol .skip) skips).isEmpty

/-- A step none of whose skips comes from a taken author has no counted skip. -/
theorem untaken_skip_unrecorded (pol : Class → Takes) (skips : List Witness)
    (h : ∀ w ∈ skips, takes (author w) (pol .setsAside) = false) :
    skipRecorded pol skips = false := by
  have : kept (counts pol .skip) skips = [] :=
    none_taken_is_empty _ _ (fun w hw => by simpa [counts, classOf, inForce, closed, hasKey] using h w hw)
  simp [skipRecorded, this]

/-! ## 5. Acceptances from before authorship was recorded -/

/-- A decision as a look reads it. -/
structure Decision (α : Type) where
  id : α
  digest : α
  accepted : Bool
  witness : Witness

/-- A keeping: decisions by ID, each with the digest of its bytes then. -/
abbrev Kept (α : Type) := List (α × α)

/-- What the update keeps: every decision that reads accepted at that
moment, and nothing else. -/
def keep {α : Type} (ds : List (Decision α)) : Kept α :=
  (ds.filter (·.accepted)).map (fun d => (d.id, d.digest))

/-- The one place of a KB's keeping: a path that can only be created. -/
def create {α : Type} (place : Option (Kept α)) (k : Kept α) : Option (Kept α) :=
  match place with
  | none => some k
  | some held => some held

/-- The keeping of a KB, from the keepings written to its one place. -/
def keptOf {α : Type} (written : List (Kept α)) : Kept α :=
  (written.foldl create none).getD []

/-- A keeping is never replaced. -/
theorem keeping_never_replaced {α : Type} (held k : Kept α) :
    create (some held) k = some held := by
  rfl

/-- Once held, any number of later keepings leave the first unchanged. -/
theorem held_stays {α : Type} (held : Kept α) (later : List (Kept α)) :
    later.foldl create (some held) = some held := by
  induction later with
  | nil => rfl
  | cons k ks ih => simpa [List.foldl, create] using ih

/-- Whether a decision is kept: its ID is listed with the digest of the
bytes it has now. -/
def isKept {α : Type} [BEq α] (k : Kept α) (d : Decision α) : Bool :=
  k.lookup d.id == some d.digest

/-- Whether a decision's acceptance counts: the policy takes the author of
its record, or it was kept. -/
def accepts {α : Type} [BEq α] (pol : Class → Takes) (k : Kept α) (d : Decision α) : Bool :=
  d.accepted && (counts pol .accept d.witness || isKept k d)

private theorem mem_of_lookup {α : Type} [BEq α] [LawfulBEq α]
    {l : Kept α} {a b : α} (h : l.lookup a = some b) : (a, b) ∈ l := by
  induction l with
  | nil => simp [List.lookup] at h
  | cons p t ih =>
    obtain ⟨x, y⟩ := p
    by_cases hx : a = x
    · subst hx
      simp [List.lookup] at h
      simp [h]
    · have hne : (a == x) = false := beq_false_of_ne hx
      simp only [List.lookup, hne] at h
      exact List.mem_cons_of_mem _ (ih h)

/-- The keeping adds none later: a second keeping, or any number of them,
changes nothing of what the first kept. -/
theorem later_keeping_adds_nothing {α : Type} [BEq α]
    (pol : Class → Takes) (k : Kept α) (later : List (Kept α)) (d : Decision α) :
    accepts pol (keptOf (k :: later)) d = accepts pol (keptOf [k]) d := by
  have h : keptOf (k :: later) = keptOf [k] := by
    simp [keptOf, List.foldl, create, held_stays]
  rw [h]

/-- A changed record falls out: a decision kept with one digest is not kept
with another. -/
theorem changed_falls_out {α : Type} [BEq α] [LawfulBEq α]
    (k : Kept α) (d d' : Decision α) (h : isKept k d = true)
    (hid : d'.id = d.id) (hd : d'.digest ≠ d.digest) : isKept k d' = false := by
  simp only [isKept, beq_iff_eq] at h
  simp only [isKept, hid, h]
  simp
  exact fun e => hd e.symm

/-- The keeping keeps what stood and nothing else. -/
theorem keeping_keeps_what_stood {α : Type} [BEq α] [LawfulBEq α]
    (ds : List (Decision α)) (d : Decision α) (h : isKept (keep ds) d = true) :
    ∃ e ∈ ds, e.accepted = true ∧ e.id = d.id ∧ e.digest = d.digest := by
  simp only [isKept, beq_iff_eq] at h
  have hm := mem_of_lookup h
  simp only [keep, List.mem_map, List.mem_filter, Prod.mk.injEq] at hm
  obtain ⟨e, ⟨he, hacc⟩, hid, hdg⟩ := hm
  exact ⟨e, he, hacc, hid, hdg⟩

/-- A KB that kept nothing keeps nothing: the strict start. -/
theorem empty_keeping_keeps_none {α : Type} [BEq α] (d : Decision α) :
    isKept (keptOf ([] : List (Kept α))) d = false := by
  rfl

/-- Under the defaults, a decision that is not kept is accepted only by the
operator. -/
theorem unkept_unwitnessed_accepts_nothing {α : Type} [BEq α]
    (k : Kept α) (d : Decision α)
    (hk : isKept k d = false) (h : accepts defaultTakes k d = true) :
    d.witness = .answer ∨ d.witness = .typed := by
  simp only [accepts, hk, Bool.or_false, Bool.and_eq_true] at h
  exact (default_acceptance_needs_operator d.witness).mp h.2

/-- Nothing that reads otherwise is accepted by a keeping or by an author. -/
theorem accepts_only_accepted {α : Type} [BEq α]
    (pol : Class → Takes) (k : Kept α) (d : Decision α)
    (h : accepts pol k d = true) : d.accepted = true := by
  simp only [accepts, Bool.and_eq_true] at h
  exact h.1

end Calculus.Author
