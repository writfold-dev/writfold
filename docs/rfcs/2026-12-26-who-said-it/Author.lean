import Writfold.Current
import Writfold.Policy
import Writfold.Plan

/-!
# Who said it: the draft laws (law W)
(docs/rfcs/2026-12-26-who-said-it.md)

A draft, checked inside the proof project: it imports the theorems over the
Aeneas translation of `writfold_core::gate`, `policy` and `plan`, and states
its laws over those extracted functions. Nothing of the existing kernels is
restated by hand here. (The first draft restated `policy::met` and proved a
law about a function, `counted`, that no caller could have called rightly;
the second reading found it.)

What is new, and so has no Rust to link yet, is small and is defined here as
the kernel will be written:

1. `author`: whose word a record is, from who vouches for its filing and
   from nothing else. No text is an input: what `--by` says is in no
   definition here.
2. `classOf`: what each act that carries an author does to an obligation,
   in one closed table.
3. `takes`, `defaultTakes`: whether a policy takes an author's word.
   `hasKey`: which acts a project's file can speak for; an act without a
   key is judged by the default. `closed`: what no key opens.
4. `counted`: the filter. A filed record takes part in a fold only when the
   policy of its class takes its author. It is applied once, to the list a
   fold is given, before any flag or standing is made.

The laws are then about the present kernels given the filtered list:
`gate::statements`, `gate::standing`, `Standing::met`, `policy::met`,
`plan::skipped`.

The facts are inputs: that a harness made the call, that the operator
answered a box showing this text or sent this line, that a session's marker
was in the environment. That a host tells the truth about them is not proved
here.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Draft.Who

open Writfold.Core.Gate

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
not a model's. Core's reader cannot tell a file its writer made from one a
shell made, so this is what an old record and a hand-made one both are. -/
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

/-- Every act that files a record with an author. The table is closed: a
new verb that writes one does not build until it has a row here. -/
inductive Act where
  | attest | coverSupported | coverNoneFound | posted | prepared | accept
  | waive | coverNotApplicable | skip | setAside | repin | adopt | withdraw | void
  | reopen | lifecycleBack
  | coverUnsupported | revise | report | lifecycleOn | decideOther
  -- The acts of the designs accepted beside this one.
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

/-- With no key written. A word that sets aside is the operator's alone
(the owner's ruling of 2026-12-26: an unwitnessed word sets nothing aside
unless the project says so in one line). An acceptance is the operator's
alone as well: one that is found only in a file has no witness, and counts
only when a verb with a witness makes it. -/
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

/-- By default an unwitnessed word counts exactly where a model's does:
nobody vouches for it, so it is worth no more than the least author who
could have filed it. A settlement is the one exception, by the same
reason: there the least author is the session that proposed the claim,
whose own settlement settles nothing. -/
theorem default_unwitnessed_as_model (c : Class) (h : c ≠ .settles) :
    takes .unwitnessed (defaultTakes c) = takes .model (defaultTakes c) := by
  cases c <;> first | decide | exact absurd rfl h

/-- By default nobody's unwitnessed word settles a claim. -/
theorem default_settles_not_unwitnessed : takes .unwitnessed (defaultTakes .settles) = false := by
  decide

/-- By default a model's statement on an attested gate counts. -/
theorem default_model_statement_counts : takes .model (defaultTakes .meets) = true := by
  decide

/-- Whether a project's file can say whose word an act takes: the acts
that have a key. A match with no wildcard. An act without a key is judged
by `defaultTakes`, whatever the project wrote for its class. -/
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

/-- What no key can open. A settlement that carries no session cannot be
told from the proposer's own, and a session's own settlement settles
nothing: so no policy takes an unwitnessed settlement. -/
def closed (c : Class) (t : Takes) : Takes :=
  match c with
  | .settles => { t with unwitnessed := false }
  | .meets | .setsAside | .reopens | .decides => t

/-- The `Takes` in force for an act of a class: the project's, where the
act has a key; the default, where it has none. -/
def inForce (pol : Class → Takes) (act : Act) (c : Class) : Takes :=
  closed c (if hasKey act then pol c else defaultTakes c)

/-- Whether a filed record counts: an act with no class always does; any
other when the policy in force for it takes its author. `pol` gives what
the project's files say for a class (the key, else `defaultTakes`). -/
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

/-- An act without a key is opened by no policy: it counts exactly as
under the defaults, whatever the project wrote. -/
theorem no_key_no_policy (pol : Class → Takes) (act : Act) (w : Witness)
    (h : hasKey act = false) : counts pol act w = counts defaultTakes act w := by
  cases act <;> first | rfl | exact absurd h (by decide)

/-- So an act without a key that sets aside or decides is the operator's
alone under every policy: the consent to push, publishing a held commit,
letting a write past the secret finder, a repin, an adoption, a set-aside,
a withdrawal and a void. -/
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
operator: every row of the table, none forgotten. -/
theorem default_sets_aside_needs_operator (act : Act) (w : Witness)
    (h : classOf act = some .setsAside) :
    counts defaultTakes act w = true ↔ (w = .answer ∨ w = .typed) := by
  cases act <;> cases w <;> simp_all [counts, classOf, takes, author, defaultTakes, inForce, closed, hasKey]

/-- Under the defaults a word that decides counts from the operator alone:
one nobody vouches for, or a model's, accepts nothing and consents to
nothing. Every row of the class. -/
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
operator: by anyone a host vouches for. -/
theorem default_settles_needs_a_witness (w : Witness) :
    counts defaultTakes .settle w = true ↔ w ≠ .none := by
  cases w <;> decide

/-! ## 4. The filter -/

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

/-! ## 5. A gate's statements -/

/-- One statement as filed: what Core's `gate::Said` holds, and who vouches. -/
structure Filed where
  said : gate.Said
  witness : Witness

/-- A statement's act. -/
def actOf (f : Filed) : Act := if f.said.attested then .attest else .waive

/-- Whether a filed statement counts under the gate's policy. -/
def countsS (pol : Class → Takes) (f : Filed) : Bool := counts pol (actOf f) f.witness

/-- The statements `gate::statements` is given. -/
def counted (pol : Class → Takes) (l : List Filed) : List gate.Said :=
  (kept (countsS pol) l).map (·.said)

theorem countsS_attested (pol : Class → Takes) (f : Filed) (h : f.said.attested = true) :
    countsS pol f = takes (author f.witness) (pol .meets) := by
  simp [countsS, actOf, h, counts, classOf, inForce, closed, hasKey]

theorem countsS_waived (pol : Class → Takes) (f : Filed) (h : f.said.attested = false) :
    countsS pol f = takes (author f.witness) (pol .setsAside) := by
  simp [countsS, actOf, h, counts, classOf, inForce, closed, hasKey]

theorem mem_counted (pol : Class → Takes) (l : List Filed) (s : gate.Said) :
    s ∈ counted pol l ↔ ∃ f ∈ l, countsS pol f = true ∧ f.said = s := by
  simp [counted, kept, and_assoc]

/-- What `gate::statements` answers on the counted statements: each flag is
raised only by a statement whose author the policyicy takes. Over the extracted
function, through `statements_spec`. -/
theorem counted_statements_spec (pol : Class → Takes) (l : List Filed)
    (fs : Slice gate.Said) (hfs : fs.val = counted pol l) (d c : Slice U8) :
    gate.statements fs d c ⦃ s =>
      (s.attested_current = true ↔ ∃ f ∈ l, takes (author f.witness) (pol .meets) = true ∧
        f.said.attested = true ∧ AboutS d.val c.val f.said) ∧
      (s.waived_current = true ↔ ∃ f ∈ l, takes (author f.witness) (pol .setsAside) = true ∧
        f.said.attested = false ∧ AboutS d.val c.val f.said) ∧
      (s.attested_any = true ↔ ∃ f ∈ l, takes (author f.witness) (pol .meets) = true ∧
        f.said.attested = true ∧ f.said.bound = true) ⦄ := by
  apply WP.spec_mono (statements_spec fs d c)
  rintro s ⟨hac, hwc, haa⟩
  rw [hfs] at hac hwc haa
  refine ⟨hac.trans ?_, hwc.trans ?_, haa.trans ?_⟩
  · constructor
    · rintro ⟨g, hg, ha, hab⟩
      obtain ⟨f, hf, hk, rfl⟩ := (mem_counted pol l g).mp hg
      exact ⟨f, hf, by rw [← countsS_attested pol f ha]; exact hk, ha, hab⟩
    · rintro ⟨f, hf, ht, ha, hab⟩
      exact ⟨f.said, (mem_counted pol l _).mpr
        ⟨f, hf, by rw [countsS_attested pol f ha]; exact ht, rfl⟩, ha, hab⟩
  · constructor
    · rintro ⟨g, hg, ha, hab⟩
      obtain ⟨f, hf, hk, rfl⟩ := (mem_counted pol l g).mp hg
      exact ⟨f, hf, by rw [← countsS_waived pol f ha]; exact hk, ha, hab⟩
    · rintro ⟨f, hf, ht, ha, hab⟩
      exact ⟨f.said, (mem_counted pol l _).mpr
        ⟨f, hf, by rw [countsS_waived pol f ha]; exact ht, rfl⟩, ha, hab⟩
  · constructor
    · rintro ⟨g, hg, ha, hb⟩
      obtain ⟨f, hf, hk, rfl⟩ := (mem_counted pol l g).mp hg
      exact ⟨f, hf, by rw [← countsS_attested pol f ha]; exact hk, ha, hb⟩
    · rintro ⟨f, hf, ht, ha, hb⟩
      exact ⟨f.said, (mem_counted pol l _).mpr
        ⟨f, hf, by rw [countsS_attested pol f ha]; exact ht, rfl⟩, ha, hb⟩

/-- A statement that does not count changes no standing: the fold is given
the same list with it and without it. -/
theorem untaken_statement_changes_nothing (pol : Class → Takes) (l₁ l₂ : List Filed)
    (x : Filed) (h : countsS pol x = false) :
    counted pol (l₁ ++ x :: l₂) = counted pol (l₁ ++ l₂) := by
  unfold counted
  rw [untaken_changes_nothing (countsS pol) l₁ l₂ x h]

/-- With every author taken the fold is given today's list. -/
theorem all_taken_statements_are_today (pol : Class → Takes) (l : List Filed)
    (h : ∀ f ∈ l, countsS pol f = true) : counted pol l = l.map (·.said) := by
  unfold counted
  rw [all_taken_is_today (countsS pol) l h]

/-- The run of the RFC, as a law over the extracted kernels: a checked gate
none of whose waivers comes from an author the policyicy takes is met only by
its check, whatever `accept` says and whatever was filed. -/
theorem untaken_waiver_is_owed (pol : Class → Takes) (l : List Filed)
    (fs : Slice gate.Said) (hfs : fs.val = counted pol l) (d c : Slice U8)
    (s : gate.State) (a : policy.Accept)
    (h : ∀ f ∈ l, f.said.attested = false → takes (author f.witness) (pol .setsAside) = false) :
    (do let st ← gate.statements fs d c
        let x ← gate.standing false s st
        policy.met x a) ⦃ b => b = true → s = .Satisfied ∧ a.satisfied = true ⦄ := by
  step with counted_statements_spec pol l fs hfs d c as ⟨ st, _, hwc, _ ⟩
  have hw : st.waived_current = false := by
    cases hst : st.waived_current
    · rfl
    · obtain ⟨f, hf, ht, ha, _⟩ := hwc.mp hst
      rw [h f hf ha] at ht
      exact absurd ht (by decide)
  step with standing_spec as ⟨ x, hx ⟩
  apply WP.spec_mono (Writfold.Core.Policy.met_spec x a)
  intro b hb hbt
  have hm := hb.mp hbt
  subst hx
  rcases st with ⟨ac', aa, wc⟩
  simp only at hw
  subst hw
  unfold standingOf at hm
  cases s <;> simp_all

/-- An attested gate none of whose statements comes from an author the
policy takes is met by no attestation: it stands on a taken waiver or is
owed. -/
theorem untaken_attestation_never_attests (pol : Class → Takes) (l : List Filed)
    (fs : Slice gate.Said) (hfs : fs.val = counted pol l) (d c : Slice U8) (s : gate.State)
    (h : ∀ f ∈ l, f.said.attested = true → takes (author f.witness) (pol .meets) = false) :
    (do let st ← gate.statements fs d c
        gate.standing true s st) ⦃ x => x ≠ .Attested ∧ x ≠ .Checked .Stale ⦄ := by
  step with counted_statements_spec pol l fs hfs d c as ⟨ st, hac, _, haa ⟩
  have h1 : st.attested_current = false := by
    cases hst : st.attested_current
    · rfl
    · obtain ⟨f, hf, ht, ha, _⟩ := hac.mp hst
      rw [h f hf ha] at ht
      exact absurd ht (by decide)
  have h2 : st.attested_any = false := by
    cases hst : st.attested_any
    · rfl
    · obtain ⟨f, hf, ht, ha, _⟩ := haa.mp hst
      rw [h f hf ha] at ht
      exact absurd ht (by decide)
  apply WP.spec_mono (standing_spec true s st)
  intro x hx
  subst hx
  rcases st with ⟨ac', aa, wc⟩
  simp only at h1 h2
  subst h1; subst h2
  unfold standingOf
  cases wc <;> simp

/-- Counting by author raises no flag that the recorded statements do not
raise. -/
theorem counted_raises_no_flag (pol : Class → Takes) (l : List Filed)
    (fs gs : Slice gate.Said) (hfs : fs.val = counted pol l) (hgs : gs.val = l.map (·.said))
    (d c : Slice U8) :
    (do let a ← gate.statements fs d c
        let b ← gate.statements gs d c
        ok (a, b)) ⦃ r =>
      (r.1.attested_current = true → r.2.attested_current = true) ∧
      (r.1.waived_current = true → r.2.waived_current = true) ∧
      (r.1.attested_any = true → r.2.attested_any = true) ⦄ := by
  step with counted_statements_spec pol l fs hfs d c as ⟨ a, hac, hwc, haa ⟩
  step with statements_spec gs d c as ⟨ b, hac', hwc', haa' ⟩
  rw [hgs] at hac' hwc' haa'
  refine ⟨fun h => ?_, fun h => ?_, fun h => ?_⟩
  · obtain ⟨f, hf, _, ha, hab⟩ := hac.mp h
    exact hac'.mpr ⟨f.said, List.mem_map.mpr ⟨f, hf, rfl⟩, ha, hab⟩
  · obtain ⟨f, hf, _, ha, hab⟩ := hwc.mp h
    exact hwc'.mpr ⟨f.said, List.mem_map.mpr ⟨f, hf, rfl⟩, ha, hab⟩
  · obtain ⟨f, hf, _, ha, hb⟩ := haa.mp h
    exact haa'.mpr ⟨f.said, List.mem_map.mpr ⟨f, hf, rfl⟩, ha, hb⟩

/-- So what is met on the counted statements, by `Standing::met`, was met on
the recorded ones: under a gate that accepts every standing the author adds
no pass. -/
theorem counted_met_was_met (ac : Bool) (s : gate.State) (x y : gate.Statements)
    (h1 : x.attested_current = true → y.attested_current = true)
    (h2 : x.waived_current = true → y.waived_current = true) :
    Met (standingOf ac s x) → Met (standingOf ac s y) := by
  rw [standingOf_met, standingOf_met]
  cases ac
  · simp only [Bool.false_eq_true, ↓reduceIte]
    rintro (h | h)
    · exact Or.inl h
    · exact Or.inr (h2 h)
  · simp only [↓reduceIte]
    rintro (h | h)
    · exact Or.inl (h1 h)
    · exact Or.inr (h2 h)

/-! ## 6. A plan's skips -/

/-- Whether a step has a recorded skip that counts: some skip record's
author is taken. Each record is one witness. -/
def skipRecorded (pol : Class → Takes) (skips : List Witness) : Bool :=
  !(kept (counts pol .skip) skips).isEmpty

/-- A step none of whose skips comes from a taken author is not skipped.
Over the extracted `plan::skipped`. -/
theorem untaken_skip_closes_nothing (pol : Class → Takes) (skips : List Witness) (locked : Bool)
    (h : ∀ w ∈ skips, takes (author w) (pol .setsAside) = false) :
    plan.skipped (skipRecorded pol skips) locked ⦃ b => b = false ⦄ := by
  apply WP.spec_mono (Writfold.Core.Plan.skipped_spec _ locked)
  intro b hb
  have : kept (counts pol .skip) skips = [] :=
    none_taken_is_empty _ _ (fun w hw => by simpa [counts, classOf, inForce, closed, hasKey] using h w hw)
  simp [hb, skipRecorded, this]

/-- The author closes no step that its record alone did not close, and
never a locked one. -/
theorem author_closes_no_step (pol : Class → Takes) (skips : List Witness) (locked : Bool) :
    plan.skipped (skipRecorded pol skips) locked ⦃ b =>
      b = true → skips ≠ [] ∧ locked = false ⦄ := by
  apply WP.spec_mono (Writfold.Core.Plan.skipped_spec _ locked)
  intro b hb hbt
  rw [hb] at hbt
  cases locked
  · refine ⟨?_, rfl⟩
    rintro rfl
    simp [skipRecorded, kept] at hbt
  · simp at hbt

/-! ## 7. Acceptances from before authorship was recorded -/

/-- A decision as a look reads it. `witness` is that of the record of its
acceptance; `.none` when the acceptance is only in the decision's file. -/
structure Decision where
  id : Nat
  digest : Nat
  accepted : Bool
  witness : Witness

/-- A keeping: decisions by ID, each with the digest of its bytes then. -/
abbrev Kept := List (Nat × Nat)

/-- What the update keeps: every decision that reads accepted at that
moment, and nothing else. -/
def keep (ds : List Decision) : Kept :=
  (ds.filter (·.accepted)).map (fun d => (d.id, d.digest))

/-- The one place of a KB's keeping: a path that can only be created.
Empty, it takes the keeping; holding one, it keeps the one it holds. -/
def create (place : Option Kept) (k : Kept) : Option Kept :=
  match place with
  | none => some k
  | some held => some held

/-- The keeping of a KB, from the keepings that were written to its one
place, in any number: what the place holds, and nothing where it is
empty. -/
def keptOf (written : List Kept) : Kept := (written.foldl create none).getD []

/-- A keeping is never replaced. -/
theorem keeping_never_replaced (held k : Kept) : create (some held) k = some held := by
  rfl

theorem held_stays (held : Kept) (later : List Kept) :
    later.foldl create (some held) = some held := by
  induction later with
  | nil => rfl
  | cons k ks ih => simpa [List.foldl, create] using ih

/-- Whether a decision is kept: its ID is listed with the digest of the
bytes it has now. -/
def isKept (k : Kept) (d : Decision) : Bool := k.lookup d.id == some d.digest

/-- Whether a decision's acceptance counts: the policy takes the author of
its record, or it was kept. -/
def accepts (pol : Class → Takes) (k : Kept) (d : Decision) : Bool :=
  d.accepted && (counts pol .accept d.witness || isKept k d)

theorem mem_of_lookup {l : Kept} {a b : Nat} (h : l.lookup a = some b) : (a, b) ∈ l := by
  induction l with
  | nil => simp [List.lookup] at h
  | cons p t ih =>
    obtain ⟨x, y⟩ := p
    by_cases hx : a = x
    · subst hx
      simp [List.lookup] at h
      simp [h]
    · have hne : (a == x) = false := by simp [hx]
      simp only [List.lookup, hne] at h
      exact List.mem_cons_of_mem _ (ih h)

/-- The keeping adds none later: a second keeping, or any number of them,
changes nothing of what the first kept. -/
theorem later_keeping_adds_nothing (pol : Class → Takes) (k : Kept) (later : List Kept)
    (d : Decision) : accepts pol (keptOf (k :: later)) d = accepts pol (keptOf [k]) d := by
  have h : keptOf (k :: later) = keptOf [k] := by
    simp [keptOf, List.foldl, create, held_stays]
  rw [h]

/-- A changed record falls out: a decision kept with one digest is not kept
with another. -/
theorem changed_falls_out (k : Kept) (d d' : Decision) (h : isKept k d = true)
    (hid : d'.id = d.id) (hd : d'.digest ≠ d.digest) : isKept k d' = false := by
  simp only [isKept, beq_iff_eq] at h
  simp only [isKept, hid, h]
  simp
  exact fun e => hd e.symm

/-- The keeping keeps what stood and nothing else: a kept decision read
accepted, with these bytes, at the moment of the keeping. So a keeping is
worth the same whoever filed it. -/
theorem keeping_keeps_what_stood (ds : List Decision) (d : Decision)
    (h : isKept (keep ds) d = true) :
    ∃ e ∈ ds, e.accepted = true ∧ e.id = d.id ∧ e.digest = d.digest := by
  simp only [isKept, beq_iff_eq] at h
  have hm := mem_of_lookup h
  simp only [keep, List.mem_map, List.mem_filter, Prod.mk.injEq] at hm
  obtain ⟨e, ⟨he, hacc⟩, hid, hdg⟩ := hm
  exact ⟨e, he, hacc, hid, hdg⟩

/-- A KB that kept nothing keeps nothing: the strict start. -/
theorem empty_keeping_keeps_none (d : Decision) : isKept (keptOf []) d = false := by
  rfl

/-- Under the defaults, a decision that is not kept is accepted only by the
operator: an acceptance that is neither kept nor witnessed accepts
nothing. -/
theorem unkept_unwitnessed_accepts_nothing (k : Kept) (d : Decision)
    (hk : isKept k d = false) (h : accepts defaultTakes k d = true) :
    d.witness = .answer ∨ d.witness = .typed := by
  simp only [accepts, hk, Bool.or_false, Bool.and_eq_true] at h
  exact (default_acceptance_needs_operator d.witness).mp h.2

/-- Nothing that reads otherwise is accepted by a keeping or by an author. -/
theorem accepts_only_accepted (pol : Class → Takes) (k : Kept) (d : Decision)
    (h : accepts pol k d = true) : d.accepted = true := by
  simp only [accepts, Bool.and_eq_true] at h
  exact h.1

/-! ## Instances: ground cases, so that a changed definition fails here too -/

def strict : Class → Takes := defaultTakes
/-- A project under hooks that opted in: the unwitnessed set aside. -/
def optedIn : Class → Takes
  | .setsAside => ⟨false, true, true⟩
  | c => defaultTakes c
/-- A project where only a person settles a claim. -/
def settledByOperator : Class → Takes
  | .settles => ⟨false, true, false⟩
  | c => defaultTakes c
/-- A project that wrote every key open to everyone. -/
def openEverything : Class → Takes := fun _ => ⟨true, true, true⟩
/-- A gate that asks for a person. -/
def person : Class → Takes
  | .meets => ⟨false, true, false⟩
  | c => defaultTakes c

example : author .none ≠ .operator := by decide
example : author .marker ≠ .operator := by decide
example : author .harness = .model := by decide
example : author .answer = .operator := by decide
example : author .typed = .operator := by decide
example : classOf .coverNotApplicable = some .setsAside := by decide
example : classOf .void = some .setsAside := by decide
example : classOf .coverSupported = some .meets := by decide
example : classOf .reopen = some .reopens := by decide
example : classOf .revise = none := by decide
example : classOf .decideOther = none := by decide
example : classOf .accept = some .decides := by decide
example : classOf .allowPush = some .decides := by decide
example : classOf .settle = some .settles := by decide
example : classOf .allowSecretShape = some .setsAside := by decide
example : classOf .publish = some .setsAside := by decide
example : classOf .propose = none := by decide
example : classOf .dropOwn = none := by decide
example : classOf .close = none := by decide
example : counts strict .allowPush .harness = false := by decide
example : counts strict .allowPush .none = false := by decide
example : counts strict .allowPush .typed = true := by decide
example : counts strict .allowSecretShape .marker = false := by decide
example : counts strict .publish .none = false := by decide
example : counts strict .publish .answer = true := by decide
example : counts strict .settle .harness = true := by decide
example : counts strict .settle .none = false := by decide
example : counts openEverything .settle .none = false := by decide
example : counts openEverything .settle .harness = true := by decide
example : counts openEverything .allowPush .none = false := by decide
example : counts openEverything .allowPush .harness = false := by decide
example : counts openEverything .allowPush .typed = true := by decide
example : counts openEverything .publish .none = false := by decide
example : counts openEverything .allowSecretShape .marker = false := by decide
example : counts openEverything .repin .none = false := by decide
example : counts openEverything .accept .none = true := by decide
example : counts openEverything .waive .none = true := by decide
example : counts settledByOperator .settle .harness = false := by decide
example : counts settledByOperator .settle .none = false := by decide
example : counts settledByOperator .settle .answer = true := by decide
example : counts strict .close .none = true := by decide
example : counts strict .propose .harness = true := by decide
example : counts strict .accept .none = false := by decide
example : counts strict .accept .harness = false := by decide
example : counts strict .accept .marker = false := by decide
example : counts strict .accept .answer = true := by decide
example : counts strict .accept .typed = true := by decide
example : counts optedIn .accept .none = false := by decide
example : counts strict .waive .harness = false := by decide
example : counts strict .waive .marker = false := by decide
example : counts strict .waive .none = false := by decide
example : counts strict .waive .answer = true := by decide
example : counts strict .waive .typed = true := by decide
example : counts strict .coverNotApplicable .harness = false := by decide
example : counts strict .skip .none = false := by decide
example : counts strict .void .marker = false := by decide
example : counts optedIn .waive .none = true := by decide
example : counts optedIn .waive .marker = false := by decide
example : counts strict .attest .harness = true := by decide
example : counts strict .attest .none = true := by decide
example : counts person .attest .harness = false := by decide
example : counts person .attest .none = false := by decide
example : counts person .attest .answer = true := by decide
example : counts strict .reopen .harness = true := by decide
example : counts strict .coverUnsupported .harness = true := by decide
example : kept (fun n : Nat => decide (n ≠ 2)) [1, 2, 3] = [1, 3] := by decide
example : skipRecorded strict [.harness, .marker, .none] = false := by decide
example : skipRecorded strict [.harness, .answer] = true := by decide
example : skipRecorded strict [] = false := by decide
example : skipRecorded optedIn [.none] = true := by decide
-- The pass the filter may add is the one the taken statements alone give:
-- an untaken attestation no longer shadows a taken waiver.
example : standingOf true .Open ⟨true, true, true⟩ = .Attested := by rfl
example : standingOf true .Open ⟨false, false, true⟩ = .Waived := by rfl
-- An untaken attestation leaves an attested gate open, not stale.
example : standingOf true .Open ⟨false, false, false⟩ = .Checked .Open := by rfl
-- The keeping: what stood, by ID and bytes; the first alone.
example : keep [⟨1, 10, true, .none⟩, ⟨2, 20, false, .none⟩, ⟨3, 30, true, .harness⟩] = [(1, 10), (3, 30)] := by
  decide
example : isKept [(1, 10)] ⟨1, 10, true, .none⟩ = true := by decide
example : isKept [(1, 10)] ⟨1, 11, true, .none⟩ = false := by decide
example : isKept [(1, 10)] ⟨2, 10, true, .none⟩ = false := by decide
example : keptOf [[(1, 10)], [(2, 20)]] = [(1, 10)] := by decide
example : accepts strict (keptOf [[(1, 10)], [(2, 20)]]) ⟨2, 20, true, .none⟩ = false := by decide
example : accepts strict [(1, 10)] ⟨1, 10, true, .none⟩ = true := by decide
example : accepts strict [(1, 10)] ⟨1, 11, true, .none⟩ = false := by decide
example : accepts strict [(1, 10)] ⟨2, 20, true, .harness⟩ = false := by decide
example : accepts strict [(1, 10)] ⟨2, 20, true, .answer⟩ = true := by decide
example : accepts strict [] ⟨1, 10, true, .none⟩ = false := by decide
example : accepts strict [(1, 10)] ⟨1, 10, false, .answer⟩ = false := by decide

end Writfold.Draft.Who
