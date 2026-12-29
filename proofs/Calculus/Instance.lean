import Calculus.Ontology
import Calculus.Namespaces
/-!
# What a record means against a vocabulary (#301, RFC 2026-12-02)

Law V judges one word in one place. This file says which places a record
has and what the record then is: the places of an asset (its kind, each key
its kind and the kinds above it require, each typed field it has, its state
word, each counted relation) and of a relationship (its type, both ends, its
state), as `vocab/places.rs`, `places_kind.rs`, `places_rel.rs` and
`counted.rs` find them, each handed to law V's `placed`. A record's fit is
`Fit.all` of its places.

Three words are said here once and read by every reader (#340, #343):
`live`, whether a link counts, and `KB.endOf`, which asset a link's `from`
names (law R), each read by the count (`endsOf`) and by `out:` and `in:`
(`Calculus/Where.lean`); and `present`, whether a key is there, read by a
`required` place and by `has:`.

Finding a record's words (SQL, raw JSON) stays tested IO: here a record is
the words found, as data.
-/
namespace Calculus.Instance

open Calculus.Ontology

/-- How a record holds a value for a key, as its raw JSON has it: for
presence, text that is only white space is `blank`, and a list says whether
any item is text. -/
inductive Held where
  | absent
  | null
  | blank
  | text
  | number
  | bool
  | list (text : Bool)
  | object
  deriving DecidableEq, Repr

/-- Whether a value is there, said once (#340): text that is not blank, any
number, or a list with a text item; a boolean only for a key a field
declares (`typed`: `false` is then a value); never `null`, an object, an
empty list or a list of other things. -/
def Held.present : Held → Bool → Bool
  | .text, _ => true
  | .number, _ => true
  | .list t, _ => t
  | .bool, typed => typed
  | .absent, _ => false
  | .null, _ => false
  | .blank, _ => false
  | .object, _ => false

/-- An empty list, an object and `null` are never present, typed or not. -/
theorem present_never_empty (typed : Bool) :
    Held.present (.list false) typed = false ∧ Held.present .object typed = false ∧
      Held.present .null typed = false ∧ Held.present .blank typed = false := by
  simp [Held.present]

/-- A boolean is present exactly when a field declares its key. -/
theorem present_bool_iff_typed (typed : Bool) : Held.present .bool typed = typed := rfl

/-- Presence of a value when the kind chain may not have read whole (#1660):
while it did not, an untyped boolean may be typed by an unread ancestor and
is unknown instead of no. -/
def Held.presence (h : Held) (typed whole : Bool) : Tri :=
  let read := h.present typed
  if typed || whole || read = h.present true then search true read else .unknown

/-- With a whole kind chain, `Held.presence` agrees with `Held.present`. -/
theorem presence_whole (h : Held) (typed : Bool) :
    h.presence typed true = search true (h.present typed) := by
  simp [Held.presence]

/-- An untyped boolean with an incomplete kind chain is unknown. -/
theorem presence_untyped_bool_cut : Held.presence .bool false false = .unknown := rfl

/-- The counted place of one relation on an asset (#1660): when `takes` is yes,
`placed .yes count`; when `takes` is unknown, `.untyped`; when no, `.free`. -/
def countFit (takes count : Tri) : Fit :=
  match takes with
  | .yes => placed .yes count
  | .unknown => .untyped
  | .no => .free

/-- Unknown `takes` always gives an untyped counted place (#1660). -/
theorem countFit_unknown_is_untyped (c : Tri) : countFit .unknown c = .untyped := rfl

/-- `takes = .no` always gives a free counted place (#1660). -/
theorem countFit_no_is_free (c : Tri) : countFit .no c = .free := rfl

/-- `countFit` is monotone under hiding (#1660): equal or untyped. -/
theorem countFit_hiding {t'' t' c'' c' : Tri}
    (ht : t'' = t' ∨ t'' = .unknown) (hc : c'' = c' ∨ c'' = .unknown) :
    countFit t'' c'' = countFit t' c' ∨ countFit t'' c'' = .untyped := by
  rcases ht with rfl | rfl <;> rcases hc with rfl | rfl
  · exact Or.inl rfl
  · cases t'' <;> simp [countFit, placed]
  · exact Or.inr rfl
  · exact Or.inr rfl

/-- A value as read from the record's raw JSON: its key, the shape it has,
how it is held, and its text when it is text. -/
structure Reading where
  key : String
  seen : Seen
  held : Held
  text : String := ""
  deriving DecidableEq, Repr

/-- An asset as the index holds it. `values`: the raw JSON read; `none`
when it did not parse. -/
structure Asset where
  id : String
  kind : Option Name := none
  state : Option String := none
  values : Option (List Reading) := some []
  deriving DecidableEq, Repr

/-- A relationship record: its type, the two ends as written, its state,
and the target the index resolved it to (`none`: it did not resolve). The
`from` end is resolved where it is read, by `KB.endOf`. -/
structure Link where
  rel : Name
  src : String
  dst : String
  state : Option String := none
  target : Option String := none
  deriving DecidableEq, Repr

/-- The records of a KB. `whole`: the family's coverage has no remainder
member (`Calculus.whole`, law U, #357): every asset and relationship file
parsed, no ID was claimed by two files, and no `kind`, `type`, `from` or
`to` was present and not text. A member that is none of these is in no
list here and keeps the universe partial; it is never dropped
(`interpret_invalid_is_remainder`). `builtin`: the relation types that are always listed. `names`: the other
names an asset answers to, as `(name, ID)` (its `aliases` and `locator`). -/
structure KB where
  assets : List Asset
  links : List Link
  whole : Bool := true
  builtin : List String := []
  names : List (String × String) := []
  deriving DecidableEq, Repr

/-! ## A link's end (law R, #343) -/

/-- The first step of resolving a written end: the assets with that ID,
each offering the ID itself. -/
def KB.byId (kb : KB) (text : String) : List (Candidate String) :=
  (kb.assets.filter (fun a => a.id = text)).map (fun a => ⟨0, some a.id⟩)

/-- The second step: the assets the text is another name of. -/
def KB.byName (kb : KB) (text : String) : List (Candidate String) :=
  (kb.names.filter (fun n => n.1 = text)).map (fun n => ⟨0, some n.2⟩)

/-- Which asset a link's written end names (law R, #343), said once for the
count and for `out:` and `in:`: an ID names its asset and decides alone;
else another name that names one asset; another name of two is ambiguous,
never a choice; text nothing answers to names no asset. -/
def KB.endOf (kb : KB) (text : String) : Resolution String :=
  «scoped» (kb.byId text) (kb.byName text)

/-- Whether a link written from `src` is from the asset `id`: yes when
`src` resolves to it; unknown when `src` is ambiguous and `id` is one of
the assets it may name; no otherwise. Text no asset answers to is the node
it says (as a `code:` end is), so it is from `id` only when it is `id`. -/
def KB.fromIs (kb : KB) (src id : String) : Tri :=
  match kb.endOf src with
  | .one x => if x = id then .yes else .no
  | .ambiguous =>
    if (kb.byId src ++ kb.byName src).any (fun c => c.referent = some id) then .unknown else .no
  | .none => if src = id then .yes else .no

/-- Candidates that all offer one referent at one level resolve to it. -/
theorem resolve_agree (cs : List (Candidate String)) (r : String) (hne : cs ≠ [])
    (h : ∀ c ∈ cs, c.level = 0 ∧ c.referent = some r) : resolve cs = .one r := by
  have htop : cs.filter (Candidate.top cs) = cs := by
    apply List.filter_eq_self.mpr
    intro c hc
    simp only [Candidate.top, List.all_eq_true, decide_eq_true_eq]
    intro c' hc'; rw [(h c' hc').1, (h c hc).1]; exact Nat.le_refl _
  unfold resolve
  rw [htop]
  match cs, hne with
  | c :: rest, _ =>
    simp only [(h c List.mem_cons_self).2]
    have hall : rest.all (fun c' => c'.referent == some r) = true := by
      simp only [List.all_eq_true, beq_iff_eq]
      intro c' hc'; exact (h c' (List.mem_cons_of_mem _ hc')).2
    simp [hall]

/-- Candidates at one level, two of which offer different referents, are
ambiguous. -/
theorem resolve_differ (cs : List (Candidate String)) (h0 : ∀ c ∈ cs, c.level = 0)
    (x y : Candidate String) (hx : x ∈ cs) (hy : y ∈ cs) (hxy : x.referent ≠ y.referent) :
    resolve cs = .ambiguous := by
  have htop : ∀ c ∈ cs, Candidate.top cs c = true := by
    intro c hc
    simp only [Candidate.top, List.all_eq_true, decide_eq_true_eq]
    intro c' hc'; rw [h0 c' hc', h0 c hc]; exact Nat.le_refl _
  cases hr : resolve cs with
  | ambiguous => rfl
  | one r =>
    have h1 := resolve_one_agree hr hx (htop x hx)
    have h2 := resolve_one_agree hr hy (htop y hy)
    exact absurd (h1.trans h2.symm) hxy
  | none =>
    have hm : x ∈ cs.filter (Candidate.top cs) := List.mem_filter.mpr ⟨hx, htop x hx⟩
    unfold resolve at hr
    split at hr
    · rename_i hf; rw [hf] at hm; cases hm
    · split at hr
      · cases hr
      · split at hr <;> cases hr

/-- An asset's own ID names it, whatever another name says: the ID decides
alone. -/
theorem endOf_id (kb : KB) (a : Asset) (ha : a ∈ kb.assets) : kb.endOf a.id = .one a.id := by
  have hid : resolve (kb.byId a.id) = .one a.id := by
    apply resolve_agree
    · intro he
      have : a ∈ kb.assets.filter (fun b => b.id = a.id) := List.mem_filter.mpr ⟨ha, by simp⟩
      simp only [KB.byId, List.map_eq_nil_iff] at he
      rw [he] at this; cases this
    · intro c hc
      simp only [KB.byId, List.mem_map, List.mem_filter, decide_eq_true_eq] at hc
      obtain ⟨b, ⟨_, hb⟩, rfl⟩ := hc
      simp [hb]
  unfold KB.endOf
  rw [scoped_own_first _ _ (by rw [hid]; simp), hid]

/-- With no asset of that ID, another name resolves through `byName` alone. -/
theorem endOf_no_id (kb : KB) (text : String) (hid : ∀ a ∈ kb.assets, a.id ≠ text) :
    kb.endOf text = resolve (kb.byName text) := by
  have hnil : kb.byId text = [] := by
    simp only [KB.byId, List.map_eq_nil_iff, List.filter_eq_nil_iff, decide_eq_true_eq]
    exact hid
  unfold KB.endOf «scoped» scopedRes
  rw [hnil, resolve_nil]

/-- With no asset of that ID, another name that names one asset resolves to
it. -/
theorem endOf_name (kb : KB) (text x : String) (hid : ∀ a ∈ kb.assets, a.id ≠ text)
    (hn : (text, x) ∈ kb.names) (hone : ∀ n ∈ kb.names, n.1 = text → n.2 = x) :
    kb.endOf text = .one x := by
  rw [endOf_no_id kb text hid]
  apply resolve_agree
  · intro he
    have : (text, x) ∈ kb.names.filter (fun n => n.1 = text) := List.mem_filter.mpr ⟨hn, by simp⟩
    simp only [KB.byName, List.map_eq_nil_iff] at he
    rw [he] at this; cases this
  · intro c hc
    simp only [KB.byName, List.mem_map, List.mem_filter, decide_eq_true_eq] at hc
    obtain ⟨n, ⟨hm, ht⟩, rfl⟩ := hc
    simp [hone n hm ht]

/-- Another name of two assets, with no asset of that ID, is ambiguous:
never one of them. -/
theorem endOf_two_names (kb : KB) (text x y : String) (hid : ∀ a ∈ kb.assets, a.id ≠ text)
    (hx : (text, x) ∈ kb.names) (hy : (text, y) ∈ kb.names) (hxy : x ≠ y) :
    kb.endOf text = .ambiguous := by
  rw [endOf_no_id kb text hid]
  refine resolve_differ _ ?_ ⟨0, some x⟩ ⟨0, some y⟩ ?_ ?_ ?_
  · intro c hc
    simp only [KB.byName, List.mem_map] at hc
    obtain ⟨_, _, rfl⟩ := hc
    rfl
  · simp only [KB.byName, List.mem_map, List.mem_filter, decide_eq_true_eq]
    exact ⟨_, ⟨hx, rfl⟩, rfl⟩
  · simp only [KB.byName, List.mem_map, List.mem_filter, decide_eq_true_eq]
    exact ⟨_, ⟨hy, rfl⟩, rfl⟩
  · simpa using hxy

/-- An ambiguous `from` that may name an asset is neither a match nor a
miss for it: it is unknown. -/
theorem fromIs_ambiguous (kb : KB) (src id : String) (h : kb.endOf src = .ambiguous)
    (hm : (src, id) ∈ kb.names) : kb.fromIs src id = .unknown := by
  have hc : (kb.byId src ++ kb.byName src).any (fun c => c.referent = some id) = true := by
    simp only [List.any_eq_true, List.mem_append, decide_eq_true_eq]
    refine ⟨⟨0, some id⟩, Or.inr ?_, rfl⟩
    simp only [KB.byName, List.mem_map, List.mem_filter, decide_eq_true_eq]
    exact ⟨_, ⟨hm, rfl⟩, rfl⟩
  simp [KB.fromIs, h, hc]

/-- The statuses no lifecycle needs to name: a link in one is over. The
one list: `vocab/live.rs` in `writfold-kb` is tested against this line. -/
def closedWords : List String := ["closed", "retired"]

/-- Whether a link counts, said once (#340): a built-in closed word ends it
whatever its lifecycle says; otherwise the lifecycle of its relation must
be told (`told`), and a final state of it (`finals`) ends the link. -/
def live (finals : List String) (told : Bool) (state : String) : Tri :=
  if state ∈ closedWords then .no
  else if told then (if state ∈ finals then .no else .yes)
  else .unknown

/-- A link whose status is a closed word never counts, told or not. -/
theorem live_closed_never_counts (finals : List String) (told : Bool) (s : String)
    (h : s ∈ closedWords) : live finals told s = .no := by
  simp [live, h]

/-- With the lifecycle unread, a link that is not closed is not told. -/
theorem live_unknown_when_lifecycle_unread (finals : List String) (s : String)
    (h : s ∉ closedWords) : live finals false s = .unknown := by
  simp [live, h]

/-- A final state of the relation's lifecycle never counts. -/
theorem live_final_never_counts (finals : List String) (told : Bool) (s : String)
    (h : s ∈ finals) : live finals told s ≠ .yes := by
  unfold live
  by_cases hc : s ∈ closedWords <;> cases told <;> simp [hc, h]

/-- With its lifecycle told, whether a link counts is always told. -/
theorem live_told_known (finals : List String) (s : String) : live finals true s ≠ .unknown := by
  unfold live
  by_cases hc : s ∈ closedWords <;> by_cases hf : s ∈ finals <;> simp [hc, hf]

/-- A link counts exactly when its status is no closed word, its lifecycle
was told, and the status is no final state of it. -/
theorem live_yes_iff (finals : List String) (told : Bool) (s : String) :
    live finals told s = .yes ↔ s ∉ closedWords ∧ told = true ∧ s ∉ finals := by
  unfold live
  by_cases hc : s ∈ closedWords <;> by_cases hf : s ∈ finals <;> cases told <;> simp [hc, hf]

/-- The kind of the asset with this ID, or none when it cannot be told:
no asset has the ID, or it has no kind. -/
def KB.endKind (kb : KB) (id : String) : Option Name :=
  (kb.assets.find? (fun a => a.id = id)).bind (·.kind)

/-- The kind of the asset a written end names, read through the one
resolution (`KB.endOf`, law R, #379): an ID, else another name of exactly
one asset. An ambiguous end, or text no asset answers to, has no kind that
can be told. -/
def KB.endKindOf (kb : KB) (text : String) : Option Name :=
  match kb.endOf text with
  | .one x => kb.endKind x
  | _ => none

/-- What a written end names, as far as the files that read can tell (#1789).
`claimed id`: some unread file may claim `id` before the asset that offers
it does. -/
def KB.endTold (kb : KB) (claimed : String → Bool) (text : String) : Resolution String :=
  if claimed text then .ambiguous
  else if kb.assets.any (fun a => a.id = text) then .one text
  else if kb.whole then kb.endOf text
  else .ambiguous

/-- Whether a link written from `src` is from `id`: `KB.fromIs` over
`endTold`, where an end that cannot be told may be any asset (#1789). -/
def KB.fromTold (kb : KB) (claimed : String → Bool) (src id : String) : Tri :=
  match kb.endTold claimed src with
  | .one x => if x = id then .yes else .no
  | .ambiguous => .unknown
  | .none => if src = id then .yes else .no

/-- The kind of the asset a written end names, when that can be told:
`KB.endKindOf` over the same resolution (#1789). -/
def KB.endKindTold (kb : KB) (claimed : String → Bool) (text : String) : Option Name :=
  match kb.endTold claimed text with
  | .one x => kb.endKind x
  | _ => none

/-- `h` is `kb` with some record files unread (#1789). An asset `h` shows
and `kb` has not has an ID that is claimed in `h`: what computes `claimed`
has to make this true. -/
structure HidesRecords (h kb : KB) (hc c : String → Bool) : Prop where
  assets : ∀ a ∈ h.assets, a ∈ kb.assets ∨ hc a.id = true
  claims : ∀ id, c id = true → hc id = true
  whole : h.whole = true → kb.whole = true ∧ h.assets = kb.assets ∧ h.names = kb.names

/-- **An unread record file never changes what an end names**: the same, or
it cannot be told. `fromTold` and `endKindTold` read nothing else of the
resolution (#1789). -/
def RecordsNeverFlip : Prop :=
  ∀ (h kb : KB) (hc c : String → Bool), HidesRecords h kb hc c → ∀ text,
    h.endTold hc text = kb.endTold c text ∨ h.endTold hc text = .ambiguous

/-- A text that an unread file may claim before its owner cannot be told (#1789). -/
theorem endTold_claimed_ambiguous (kb : KB) (claimed : String → Bool) (text : String)
    (h : claimed text = true) : kb.endTold claimed text = .ambiguous := by
  simp [KB.endTold, h]

/-- An asset's unclaimed ID names it even when other record files are unread (#1789). -/
theorem endTold_id_decides (kb : KB) (claimed : String → Bool) (a : Asset)
    (ha : a ∈ kb.assets) (hc : claimed a.id = false) :
    kb.endTold claimed a.id = .one a.id := by
  have hany : kb.assets.any (fun b => b.id = a.id) = true := by
    simp only [List.any_eq_true, decide_eq_true_eq]
    exact ⟨a, ha, rfl⟩
  simp [KB.endTold, hc, hany]

/-- A non-ID name cannot be told while record files that could claim names
are unread (#1789). -/
theorem endTold_partial_ambiguous (kb : KB) (claimed : String → Bool) (text : String)
    (hw : kb.whole = false) (hno : ∀ a ∈ kb.assets, a.id ≠ text) :
    kb.endTold claimed text = .ambiguous := by
  have hany : kb.assets.any (fun a => a.id = text) = false := by
    simp only [List.any_eq_false, decide_eq_true_eq]
    exact hno
  unfold KB.endTold
  by_cases hc : claimed text = true <;> simp [hc, hany, hw]

/-- When all record files that could claim names read and `text` is unclaimed,
`KB.endTold` agrees with `KB.endOf` (#1789). -/
theorem endTold_whole_eq_endOf (kb : KB) (claimed : String → Bool) (text : String)
    (hc : claimed text = false) (hw : kb.whole = true) :
    kb.endTold claimed text = kb.endOf text := by
  unfold KB.endTold
  simp only [hc, Bool.false_eq_true, ↓reduceIte, hw]
  by_cases ha : kb.assets.any (fun a => a.id = text) = true
  · obtain ⟨a, ham, haid⟩ := by simpa using ha
    rw [if_pos ha, ← haid, endOf_id kb a ham]
  · simp [ha]

/-- **An unread record file never flips what a written end names** (#1789):
the same resolution, or `.ambiguous` (cannot be told). -/
theorem records_never_flip (h kb : KB) (hc c : String → Bool) (hhr : HidesRecords h kb hc c)
    (text : String) :
    h.endTold hc text = kb.endTold c text ∨ h.endTold hc text = .ambiguous := by
  unfold KB.endTold
  by_cases hct : hc text = true
  · exact Or.inr (by simp [hct])
  · have hct' : hc text = false := by simpa using hct
    have hct_kb : c text = false := by
      cases hk : c text
      · rfl
      · exact absurd (hhr.claims text hk) hct
    by_cases ha : h.assets.any (fun a => a.id = text) = true
    · obtain ⟨a, ham, haid⟩ := by simpa using ha
      have hakb : a ∈ kb.assets := by
        rcases hhr.assets a ham with hm | hca
        · exact hm
        · rw [haid] at hca; exact absurd hca hct
      have hkb_any : kb.assets.any (fun a => a.id = text) = true := by
        simp only [List.any_eq_true, decide_eq_true_eq]
        exact ⟨a, hakb, haid⟩
      exact Or.inl (by simp [hct', hct_kb, ha, hkb_any])
    · have ha' : h.assets.any (fun a => a.id = text) = false := by simpa using ha
      cases hw : h.whole with
      | false => exact Or.inr (by simp [hct', ha', hw])
      | true =>
        obtain ⟨hkw, has, hns⟩ := hhr.whole hw
        have hkb_any : kb.assets.any (fun a => a.id = text) = false := by rw [← has]; exact ha'
        have hend : h.endOf text = kb.endOf text := by
          simp [KB.endOf, KB.byId, KB.byName, has, hns]
        exact Or.inl (by simp [hct', hct_kb, ha', hkb_any, hw, hkw, hend])

/-- An unread record file never flips `KB.fromTold`: the same answer, or
unknown (#1789). -/
theorem fromTold_never_flips (h kb : KB) (hc c : String → Bool)
    (hhr : HidesRecords h kb hc c) (src id : String) :
    h.fromTold hc src id = kb.fromTold c src id ∨ h.fromTold hc src id = .unknown := by
  rcases records_never_flip h kb hc c hhr src with heq | hamb
  · exact Or.inl (by simp [KB.fromTold, heq])
  · exact Or.inr (by simp [KB.fromTold, hamb])

/-- An unread record file never flips `KB.endKindTold` when IDs are unique in
the full KB: the same kind, or `none` (#1789). -/
theorem endKindTold_never_flips (h kb : KB) (hc c : String → Bool)
    (hhr : HidesRecords h kb hc c)
    (huniq : ∀ a ∈ kb.assets, ∀ b ∈ kb.assets, a.id = b.id → a = b) (text : String) :
    h.endKindTold hc text = kb.endKindTold c text ∨ h.endKindTold hc text = none := by
  rcases records_never_flip h kb hc c hhr text with heq | hamb
  · unfold KB.endKindTold
    rw [heq]
    cases he : kb.endTold c text with
    | none | ambiguous => exact Or.inl rfl
    | one x =>
      cases hkh : h.endKind x with
      | none => exact Or.inr (by simp [hkh])
      | some k =>
        have hfind : ∃ a, h.assets.find? (fun a => a.id = x) = some a ∧ a.kind = some k := by
          unfold KB.endKind at hkh
          cases hf : h.assets.find? (fun a => a.id = x) with
          | none => simp [hf] at hkh
          | some a => rw [hf] at hkh; exact ⟨a, rfl, hkh⟩
        obtain ⟨a, haf, hak⟩ := hfind
        have ham : a ∈ h.assets := List.mem_of_find?_eq_some haf
        have haid : a.id = x := by simpa using List.find?_some haf
        have hakb : a ∈ kb.assets := by
          rcases hhr.assets a ham with hm | hca
          · exact hm
          · rw [haid] at hca
            by_cases hw : h.whole = true
            · obtain ⟨_, has, _⟩ := hhr.whole hw
              rw [← has]; exact ham
            · have he' : h.endTold hc text = .one x := heq.trans he
              unfold KB.endTold at he'
              by_cases hct : hc text = true
              · simp [hct] at he'
              · by_cases hany : h.assets.any (fun a => a.id = text) = true
                · simp [hct, hany] at he'
                  rw [he'] at hct
                  exact absurd hca hct
                · simp [hct, hany, hw] at he'
        have hfind_kb : kb.assets.find? (fun b => b.id = x) = some a := by
          cases hfk : kb.assets.find? (fun b => b.id = x) with
          | none =>
            have hne := List.find?_eq_none.mp hfk a hakb
            simp [haid] at hne
          | some b =>
            have hbm := List.mem_of_find?_eq_some hfk
            have hbid : b.id = x := by simpa using List.find?_some hfk
            rw [huniq b hbm a hakb (hbid.trans haid.symm)]
        exact Or.inl (by simp [KB.endKind, haf, hfind_kb, hak])
  · exact Or.inr (by simp [KB.endKindTold, hamb])

/-- A link's end place reads the asset the count reads (law R, #379): when
a link's `from` is an asset for `KB.fromIs` (by its ID or by another name
of it alone), the kind its place is judged by is that asset's. -/
theorem end_kind_is_count_end (kb : KB) (a : Asset) (ha : a ∈ kb.assets) (src : String)
    (h : kb.fromIs src a.id = .yes) : kb.endKindOf src = kb.endKind a.id := by
  unfold KB.fromIs at h
  unfold KB.endKindOf
  cases he : kb.endOf src with
  | one x =>
    rw [he] at h
    by_cases hx : x = a.id
    · rw [hx]
    · simp [hx] at h
  | ambiguous =>
    rw [he] at h
    dsimp only at h
    first | (split at h <;> cases h) | cases h
  | none =>
    rw [he] at h
    dsimp only at h
    by_cases hs : src = a.id
    · rw [hs, endOf_id kb a ha] at he; cases he
    · simp [hs] at h

/-- The list a state word is judged against. `unread`: the lifecycle is
named and did not read. `builtin`: none is named, the built-in list judges
and is not a place of law V. -/
inductive Table where
  | builtin
  | declared (l : LifeDecl)
  | unread
  deriving DecidableEq, Repr

/-- The table a named lifecycle gives. -/
def Table.of (v : Vocabulary) (named : Option Name) : Table :=
  match named with
  | none => .builtin
  | some n => match v.lifeDecl n with
    | some l => .declared l
    | none => .unread

/-- The state word's place, when a declared lifecycle (or one that did not
read) is its judge. -/
def statePlace (state : Option String) (t : Table) : List Fit :=
  match state with
  | none => []
  | some st => match t with
    | .builtin => []
    | .unread => [placed .yes .unknown]
    | .declared l => [placed .yes (search true (decide (st ∈ l.states)))]

/-! ## An asset -/

/-- The kinds above a kind, and it, nearest first, as declarations. -/
def _root_.Calculus.Ontology.Vocabulary.chainDecls (v : Vocabulary) (k : Name) : List KindDecl :=
  (v.chain k).filterMap v.kindDecl

/-- The keys any kind in the chain types: for these a boolean is a
value. -/
def _root_.Calculus.Ontology.Vocabulary.typedKeys (v : Vocabulary) (k : Name) : List String :=
  (v.chainDecls k).flatMap (fun d => d.fields.map (·.key))

/-- The value read for a key. -/
def Asset.reading (a : Asset) (key : String) : Option Reading :=
  match a.values with
  | none => none
  | some vs => vs.find? (fun r => r.key = key)

/-- How the record holds a key: absent when there is no value for it, or
the raw JSON did not parse. -/
def Asset.held (a : Asset) (key : String) : Held :=
  match a.reading key with
  | some r => r.held
  | none => .absent

/-- Whether a key is there: `Held.present`, typed when a field of the
chain declares the key. -/
def Asset.present (a : Asset) (typedKeys : List String) (key : String) : Bool :=
  (a.held key).present (decide (key ∈ typedKeys))

/-- Whether a key is there when the kind chain may not have read whole (#1660). -/
def Asset.presence (a : Asset) (typedKeys : List String) (whole : Bool) (key : String) : Tri :=
  (a.held key).presence (decide (key ∈ typedKeys)) whole

/-- The kind place: is the kind declared. -/
def kindPlace (v : Vocabulary) (a : Asset) : Fit :=
  placed (search v.kindsWhole (!v.kinds.isEmpty))
    (match a.kind with
     | none => .unknown
     | some w => search v.kindsWhole (decide (w ∈ v.kindNames)))

/-- A place for each key a kind in the chain requires. -/
def requiredPlaces (v : Vocabulary) (a : Asset) (w : Name) (ds : List KindDecl) : List Fit :=
  let whole := (climb v.up v.kinds.length w).2
  let typed := ds.flatMap (fun e => e.fields.map (·.key))
  ds.flatMap (fun d => d.required.map (fun key =>
    placed .yes (a.presence typed whole key)))

/-- What a declared field says of the value the record has: nothing when
there is none; unread when the raw JSON did not parse. -/
def fieldFit (a : Asset) (f : FieldDecl) : Option Fit :=
  match a.values with
  | none => some (placed .yes (typed f.shape .unread false))
  | some vs => match vs.find? (fun r => r.key = f.key) with
    | none => none
    | some r => some (placed .yes (typed f.shape r.seen (decide (r.text ∈ f.words))))

/-- A place for each typed field of the chain the record has a value for. -/
def fieldPlaces (a : Asset) (ds : List KindDecl) : List Fit :=
  ds.flatMap (fun d => d.fields.filterMap (fieldFit a))

/-- A chain that does not read to a root leaves the record untyped. -/
def chainPlace (v : Vocabulary) (w : Name) : List Fit :=
  if (climb v.up v.kinds.length w).2 then [] else [placed .yes .unknown]

/-- The places a declared kind adds: its keys and its ancestors', its
fields, and the chain itself. -/
def kindPlaces (v : Vocabulary) (a : Asset) (w : Name) : List Fit :=
  match v.kindDecl w with
  | none => []
  | some _ =>
    let ds := v.chainDecls w
    requiredPlaces v a w ds ++ fieldPlaces a ds ++ chainPlace v w

/-- The lifecycle an asset takes: the nearest kind in its chain that names
one; when none does and the chain did not read to a root, `.unread` (#1660). -/
def assetTable (v : Vocabulary) (a : Asset) : Table :=
  match a.kind with
  | none => .builtin
  | some w => match v.kindDecl w with
    | some _ =>
      match (v.chainDecls w).findSome? (·.lifecycle) with
      | some l => Table.of v (some l)
      | none => if (climb v.up v.kinds.length w).2 then .builtin else .unread
    | none => if v.kindsWhole then .builtin else .unread

/-- Whether an end's kind, or a kind above it, is one the relation lists:
a search up the chain. A kind nothing declares lists by its own name, and
"no" then needs every kind file read (law U, #384): a file that did not
read may declare it below a listed kind. -/
def listedEnd (v : Vocabulary) (ws : List Name) (k : Name) : Tri :=
  if k ∈ v.kindNames then isA v.up v.kinds.length (fun x => decide (x ∈ ws)) k
  else search v.kindsWhole (decide (k ∈ ws))

/-- Whether a relation's `from` takes an asset of this kind (#1660): no `from`
takes any, a listed kind takes it and its subkinds via `listedEnd`. -/
def _root_.Calculus.Ontology.Vocabulary.takes (v : Vocabulary) (r : RelationDecl)
    (kind : Option Name) : Tri :=
  match r.src, kind with
  | none, _ => .yes
  | some ws, some k => listedEnd v ws k
  | some _, none => .no

/-- The final states of a link's lifecycle, and whether they could be
told: a lifecycle named and not read is not. -/
def Table.finals : Table → List String × Bool
  | .declared l => (l.final, true)
  | .unread => ([], false)
  | .builtin => ([], true)

/-- Whether a link counts under its relation's table. -/
def Link.live (t : Table) (l : Link) : Tri :=
  Instance.live t.finals.1 t.finals.2 (l.state.getD "")

/-- The ends of a subject over one relation, and whether they are the
whole of it: the targets of its live links, those whose `from` resolves to
it (`KB.fromIs`); whole when every relationship file read, every link's
liveness was told, every live link resolved, and no link that may be from
it (an ambiguous `from`) is live or untold. -/
def endsOf (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl) : List String × Bool :=
  let t := Table.of v r.lifecycle
  let ls := kb.links.filter (fun l => kb.fromIs l.src a.id = .yes ∧ l.rel = r.name)
  let maybe := kb.links.filter (fun l => kb.fromIs l.src a.id = .unknown ∧ l.rel = r.name)
  let yes := ls.filter (fun l => l.live t = .yes)
  (yes.filterMap (·.target),
    kb.whole && ls.all (fun l => l.live t ≠ .unknown) && yes.all (fun l => l.target.isSome) &&
      maybe.all (fun l => l.live t = .no))

/-- A live link written from another name of the subject is counted: its
target is among the subject's ends (#343). -/
theorem ends_alias_counted (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl) (l : Link)
    (hl : l ∈ kb.links) (hid : ∀ b ∈ kb.assets, b.id ≠ l.src)
    (hn : (l.src, a.id) ∈ kb.names) (hone : ∀ n ∈ kb.names, n.1 = l.src → n.2 = a.id)
    (hrel : l.rel = r.name) (hy : l.live (Table.of v r.lifecycle) = .yes) (x : String)
    (ht : l.target = some x) : x ∈ (endsOf v kb a r).1 := by
  have hf : kb.fromIs l.src a.id = .yes := by
    simp [KB.fromIs, endOf_name kb l.src a.id hid hn hone]
  simp only [endsOf, List.mem_filterMap, List.mem_filter, decide_eq_true_eq]
  exact ⟨l, ⟨⟨hl, hf, hrel⟩, hy⟩, ht⟩

/-- A live or untold link whose `from` is a name of two assets, one of them
the subject, leaves the subject's ends untold (law R, law U). -/
theorem ends_ambiguous_not_whole (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl)
    (l : Link) (hl : l ∈ kb.links) (ha : kb.endOf l.src = .ambiguous)
    (hn : (l.src, a.id) ∈ kb.names) (hrel : l.rel = r.name)
    (hlive : l.live (Table.of v r.lifecycle) ≠ .no) : (endsOf v kb a r).2 = false := by
  have hm : (kb.links.filter (fun l => kb.fromIs l.src a.id = .unknown ∧ l.rel = r.name)).all
      (fun l => l.live (Table.of v r.lifecycle) = .no) = false := by
    rw [List.all_eq_false]
    refine ⟨l, List.mem_filter.mpr ⟨hl, ?_⟩, by simpa using hlive⟩
    simp [fromIs_ambiguous kb _ _ ha hn, hrel]
  simp only [endsOf]
  rw [hm]
  simp

/-- A place for each counted relation whose `from` takes or may take the
asset, plus one unknown place while the relations directory did not read whole
(#1660). -/
def countPlaces (v : Vocabulary) (kb : KB) (a : Asset) : List Fit :=
  (if v.relationsWhole then [] else [placed .yes .unknown]) ++
  v.relations.filterMap (fun r => match r.each with
    | none => none
    | some ask =>
      match v.takes r a.kind with
      | .yes => some (countFit .yes (counted ask (endsOf v kb a r).2 (endsOf v kb a r).1))
      | .unknown => some (countFit .unknown .unknown)
      | .no => none)

/-- Every place of an asset. -/
def assetPlaces (v : Vocabulary) (kb : KB) (a : Asset) : List Fit :=
  [kindPlace v a] ++ (match a.kind with | none => [] | some w => kindPlaces v a w) ++
    statePlace a.state (assetTable v a) ++ countPlaces v kb a

/-- The fit of an asset: `Fit.all` of its places. -/
def fit (v : Vocabulary) (kb : KB) (a : Asset) : Fit := Fit.all (assetPlaces v kb a)

/-! ## A relationship -/

/-- The type place: a built-in type is always listed. -/
def typePlace (v : Vocabulary) (kb : KB) (l : Link) : Fit :=
  placed (search v.relationsWhole (!v.relations.isEmpty))
    (if l.rel ∈ kb.builtin then .yes else search v.relationsWhole (decide (l.rel ∈ v.relationNames)))

/-- A kind no file declares is refused by an end's list only when the
kinds directory read whole (law U, #384, #1660). -/
theorem listed_end_no_needs_whole (v : Vocabulary) (ws : List Name) (k : Name)
    (hk : k ∉ v.kindNames) (h : listedEnd v ws k = .no) : v.kindsWhole = true := by
  unfold listedEnd at h
  rw [if_neg hk] at h
  exact absence_needs_whole _ _ h

/-- One end of a relationship: the relation's list for it, and the kind
of the asset the end names, through `KB.endOf` (#379). -/
def endPlace (v : Vocabulary) (kb : KB) (rel : Option RelationDecl)
    (words : RelationDecl → Option (List Name)) (id : String) : Fit :=
  placed
    (match rel with
     | some r => search true (words r).isSome
     | none => search v.relationsWhole false)
    (match kb.endKindOf id, rel.bind words with
     | some k, some ws => listedEnd v ws k
     | _, _ => .unknown)

/-- The lifecycle a link takes: its relation's. -/
def linkTable (v : Vocabulary) (rel : Option RelationDecl) : Table :=
  match rel with
  | some r => Table.of v r.lifecycle
  | none => if v.relationsWhole then .builtin else .unread

/-- Every place of a relationship: its type, both ends and its state. -/
def linkPlaces (v : Vocabulary) (kb : KB) (l : Link) : List Fit :=
  let rel := v.relationDecl l.rel
  [typePlace v kb l, endPlace v kb rel (·.src) l.src, endPlace v kb rel (·.dst) l.dst] ++
    statePlace l.state (linkTable v rel)

/-- The fit of a relationship. -/
def linkFit (v : Vocabulary) (kb : KB) (l : Link) : Fit := Fit.all (linkPlaces v kb l)

/-! ## The whole meaning -/

/-- An asset is closed when everything the vocabulary cannot be blamed for
was read: it has a kind word, its raw JSON parsed with no value unread,
every relationship file read, every link from it resolved, and no link's
`from` an ambiguous name that may be it. -/
structure Asset.Closed (kb : KB) (a : Asset) : Prop where
  kind : a.kind ≠ none
  values : ∃ vs, a.values = some vs ∧ ∀ r ∈ vs, r.seen ≠ .unread
  links : kb.whole = true
  resolved : ∀ l ∈ kb.links, kb.fromIs l.src a.id = .yes → l.target ≠ none
  decided : ∀ l ∈ kb.links, kb.fromIs l.src a.id ≠ .unknown

/-- A relationship is closed when both its ends name assets with a kind:
a link to something that is no asset is untyped today (`end_kind`). -/
structure Link.Closed (kb : KB) (l : Link) : Prop where
  src : kb.endKindOf l.src ≠ none
  dst : kb.endKindOf l.dst ≠ none

/-- Under a well-formed vocabulary read whole, a closed record is decided:
no place of an asset or of a relationship is untyped, so its fit is never
untyped. The closure is needed: a link to something that is no asset is
untyped today, whatever the vocabulary says. -/
theorem wf_decides (v : Vocabulary) (kb : KB) (hwf : WF v) (hv : v.whole = true) :
    (∀ a, a.Closed kb → fit v kb a ≠ .untyped) ∧
      (∀ l, l.Closed kb → linkFit v kb l ≠ .untyped) := by
  have hwk : v.kindsWhole = true := by
    simp only [Vocabulary.whole, Bool.and_eq_true] at hv; exact hv.1.1
  have hwr : v.relationsWhole = true := by
    simp only [Vocabulary.whole, Bool.and_eq_true] at hv; exact hv.1.2
  have all_untyped : ∀ ps : List Fit, Fit.all ps = .untyped → Fit.untyped ∈ ps := by
    intro ps h
    refine Classical.byContradiction fun hu => ?_
    unfold Fit.all at h
    by_cases hm : Fit.misfit ∈ ps <;> by_cases hf : Fit.fits ∈ ps <;> simp [hm, hu, hf] at h
  have placed_ne : ∀ d l : Tri, d ≠ .unknown → (d = .yes → l ≠ .unknown) →
      placed d l ≠ .untyped := by
    clear hwf hv all_untyped
    intro d l hd hl
    cases d <;> cases l <;> simp_all [placed]
  have placed_search : ∀ b : Bool, placed .yes (search true b) ≠ .untyped := by
    intro b
    cases b <;> simp [placed, search]
  have typed_known : ∀ (s : Shape) (x : Seen) (a : Bool), x ≠ .unread → typed s x a ≠ .unknown := by
    clear hwf hv all_untyped placed_ne placed_search
    intro s x a h
    cases s <;> cases x <;> simp_all [typed] <;> split <;> simp
  have search_known : ∀ b : Bool, search true b ≠ .unknown := by
    intro b
    cases b <;> simp [search]
  have kindDecl_some : ∀ {w : Name} {d : KindDecl}, v.kindDecl w = some d →
      d ∈ v.kinds ∧ d.name = w := by
    intro w d h
    refine ⟨List.mem_of_find?_eq_some h, ?_⟩
    have := List.find?_some h
    simpa using this
  have lifeDecl_exists : ∀ {l : Name}, l ∈ v.lifeNames → ∃ L, v.lifeDecl l = some L := by
    intro l h
    obtain ⟨L, hL, hn⟩ := List.mem_map.mp h
    cases hf : v.lifeDecl l with
    | none =>
      have := List.find?_eq_none.mp hf L hL
      simp [hn] at this
    | some L' => exact ⟨L', rfl⟩
  have table_not_unread : ∀ {named : Option Name}, (∀ l, named = some l → l ∈ v.lifeNames) →
      Table.of v named ≠ .unread := by
    intro named h
    cases named with
    | none => simp [Table.of]
    | some n =>
      obtain ⟨L, hL⟩ := lifeDecl_exists (h n rfl)
      simp [Table.of, hL]
  have findSome_mem : ∀ (l : List KindDecl) (b : Name), l.findSome? (·.lifecycle) = some b →
      ∃ x ∈ l, x.lifecycle = some b := by
    intro l
    induction l with
    | nil => intro b h; simp at h
    | cons x r ih =>
      intro b h
      simp only [List.findSome?_cons] at h
      cases hx : x.lifecycle with
      | some c => rw [hx] at h; cases h; exact ⟨x, List.mem_cons_self, hx⟩
      | none =>
        rw [hx] at h
        obtain ⟨y, hy, hf⟩ := ih b h
        exact ⟨y, List.mem_cons_of_mem _ hy, hf⟩
  have counted_known : ∀ (ask : Ask) (es : List String), counted ask true es ≠ .unknown := by
    clear hwf hv all_untyped placed_ne placed_search typed_known search_known kindDecl_some
      lifeDecl_exists table_not_unread findSome_mem
    intro ask es
    cases ask <;> cases hd : differ es <;> cases he : es.isEmpty <;>
      simp [counted, atLeastOne, atMostOne, search, Tri.and, hd, he]
  have statePlace_ne : ∀ (st : Option String) (t : Table), t ≠ .unread →
      ∀ p ∈ statePlace st t, p ≠ .untyped := by
    intro st t h p hp
    cases st with
    | none => simp [statePlace] at hp
    | some s =>
      cases t with
      | builtin => simp [statePlace] at hp
      | unread => exact absurd rfl h
      | declared l =>
        simp only [statePlace, List.mem_singleton] at hp
        rw [hp]
        exact placed_search _
  have chain_decl : ∀ {w : Name} {x : KindDecl}, x ∈ v.chainDecls w → x ∈ v.kinds := by
    intro w x h
    obtain ⟨n, _, hn⟩ := List.mem_filterMap.mp h
    exact (kindDecl_some hn).1
  have kindPlaces_ne : ∀ (a : Asset) (w : Name) (vs : List Reading), a.values = some vs →
      (∀ r ∈ vs, r.seen ≠ .unread) → ∀ p ∈ kindPlaces v a w, p ≠ .untyped := by
    intro a w vs hvs hr p hp
    unfold kindPlaces at hp
    cases hk : v.kindDecl w with
    | none => simp [hk] at hp
    | some d =>
      rw [hk] at hp
      simp only [List.mem_append] at hp
      rcases hp with (hp | hp) | hp
      · obtain ⟨e, _, hp⟩ := List.mem_flatMap.mp hp
        obtain ⟨key, _, rfl⟩ := List.mem_map.mp hp
        obtain ⟨hdm, hdn⟩ := kindDecl_some hk
        have hcw := hwf.chains_whole d hdm
        rw [hdn] at hcw
        simp only [Asset.presence, hcw, presence_whole]
        exact placed_search _
      · obtain ⟨e, _, hp⟩ := List.mem_flatMap.mp hp
        obtain ⟨f, _, hf⟩ := List.mem_filterMap.mp hp
        unfold fieldFit at hf
        rw [hvs] at hf
        dsimp only at hf
        cases hfind : vs.find? (fun r => r.key = f.key) with
        | none => rw [hfind] at hf; simp at hf
        | some r =>
          rw [hfind] at hf
          simp only [Option.some.injEq] at hf
          rw [← hf]
          apply placed_ne _ _ (by simp)
          intro _
          exact typed_known _ _ _ (hr r (List.mem_of_find?_eq_some hfind))
      · obtain ⟨hdm, hdn⟩ := kindDecl_some hk
        have := hwf.chains_whole d hdm
        rw [hdn] at this
        simp [chainPlace, this] at hp
  have listedEnd_ne : ∀ (ws : List Name) (k : Name), listedEnd v ws k ≠ .unknown := by
    intro ws k
    unfold listedEnd
    by_cases hk : k ∈ v.kindNames
    · rw [if_pos hk]
      obtain ⟨d, hd, hn⟩ := List.mem_map.mp hk
      have := hwf.chains_whole d hd
      rw [hn] at this
      unfold isA
      rw [this]
      exact search_known _
    · rw [if_neg hk, hwk]
      exact search_known _
  have countPlaces_ne : ∀ (a : Asset), a.Closed kb → ∀ p ∈ countPlaces v kb a, p ≠ .untyped := by
    intro a hc p hp
    unfold countPlaces at hp
    rw [hwr] at hp
    simp only [if_true, List.nil_append] at hp
    obtain ⟨r, hr, hp⟩ := List.mem_filterMap.mp hp
    cases hE : r.each with
    | none => rw [hE] at hp; simp at hp
    | some ask =>
      rw [hE] at hp
      dsimp only at hp
      cases ht : v.takes r a.kind with
      | no => rw [ht] at hp; simp at hp
      | unknown =>
        exfalso
        unfold Vocabulary.takes at ht
        cases hs : r.src <;> cases ha : a.kind <;> simp [hs, ha] at ht
        exact listedEnd_ne _ _ ht
      | yes =>
        rw [ht] at hp
        simp only [Option.some.injEq] at hp
        rw [← hp]
        have hu : Table.of v r.lifecycle ≠ .unread :=
          table_not_unread (fun l hl => hwf.lives_declared.2 r hr l hl)
        have hw : (endsOf v kb a r).2 = true := by
          have ht : (Table.of v r.lifecycle).finals.2 = true := by
            cases hT : Table.of v r.lifecycle
            · rfl
            · rfl
            · exact absurd hT hu
          have hlive : ∀ l : Link, l.live (Table.of v r.lifecycle) ≠ .unknown := by
            intro l
            unfold Link.live
            rw [ht]
            exact live_told_known _ _
          simp only [endsOf, hc.links, Bool.true_and, Bool.and_eq_true, List.all_eq_true,
            List.mem_filter, decide_eq_true_eq]
          refine ⟨⟨fun l _ => by simpa using hlive l, ?_⟩, ?_⟩
          · rintro l ⟨⟨hl, hs, _⟩, _⟩
            exact Option.isSome_iff_ne_none.mpr (hc.resolved l hl hs)
          · rintro l ⟨hl, hs, _⟩
            exact absurd hs (hc.decided l hl)
        rw [hw]
        unfold countFit
        apply placed_ne _ _ (by simp)
        intro _
        exact counted_known _ _
  have assetTable_ne : ∀ a : Asset, assetTable v a ≠ .unread := by
    intro a
    unfold assetTable
    cases a.kind with
    | none => simp
    | some w =>
      dsimp only
      cases hk : v.kindDecl w with
      | none => simp [hwk]
      | some d =>
        dsimp only
        cases hfs : (v.chainDecls w).findSome? (·.lifecycle) with
        | some l =>
          apply table_not_unread
          intro l' hl'
          cases hl'
          obtain ⟨x, hx, hxl⟩ := findSome_mem _ _ hfs
          exact hwf.lives_declared.1 x (chain_decl hx) l hxl
        | none =>
          obtain ⟨hdm, hdn⟩ := kindDecl_some hk
          have hcw := hwf.chains_whole d hdm
          rw [hdn] at hcw
          simp [hcw]
  have kindPlace_ne : ∀ (a : Asset) (w : Name), a.kind = some w → kindPlace v a ≠ .untyped := by
    intro a w hw
    unfold kindPlace
    rw [hwk, hw]
    exact placed_ne _ _ (search_known _) (fun _ => search_known _)
  have endPlace_ne : ∀ (rel : Option RelationDecl) (words : RelationDecl → Option (List Name))
      (id : String), kb.endKindOf id ≠ none → endPlace v kb rel words id ≠ .untyped := by
    intro rel words id hk
    unfold endPlace
    cases rel with
    | none => rw [hwr]; exact placed_ne _ _ (search_known _) (fun h => absurd h (by simp [search]))
    | some r =>
      refine placed_ne _ _ (search_known _) ?_
      intro hy
      cases hw : words r with
      | none => simp [hw, search] at hy
      | some ws =>
        cases he : kb.endKindOf id with
        | none => exact absurd he hk
        | some k =>
          simp only [Option.bind_some, hw, he]
          exact listedEnd_ne ws k
  have linkTable_ne : ∀ rel : Option RelationDecl, (∀ r, rel = some r → r ∈ v.relations) →
      linkTable v rel ≠ .unread := by
    intro rel hr
    unfold linkTable
    cases rel with
    | none => simp [hwr]
    | some r =>
      dsimp only
      exact table_not_unread (fun l hl => hwf.lives_declared.2 r (hr r rfl) l hl)
  refine ⟨?_, ?_⟩
  · intro a hc h
    have hu := all_untyped _ h
    obtain ⟨w, hw⟩ : ∃ w, a.kind = some w := by
      cases hk : a.kind with
      | none => exact absurd hk hc.kind
      | some w => exact ⟨w, rfl⟩
    obtain ⟨vs, hvs, hr⟩ := hc.values
    unfold assetPlaces at hu
    simp only [List.mem_append, List.mem_singleton, hw] at hu
    rcases hu with ((hu | hu) | hu) | hu
    · exact kindPlace_ne a w hw hu.symm
    · exact kindPlaces_ne a w vs hvs hr _ hu rfl
    · exact statePlace_ne _ _ (assetTable_ne a) _ hu rfl
    · exact countPlaces_ne a hc _ hu rfl
  · intro l hc h
    have hu := all_untyped _ h
    unfold linkPlaces at hu
    simp only [List.mem_append, List.mem_cons, List.not_mem_nil, or_false] at hu
    rcases hu with ((hu | hu | hu) | hu)
    · unfold typePlace at hu
      rw [hwr] at hu
      exact placed_ne _ _ (search_known _) (fun _ => by
        split <;> simp [search_known]) hu.symm
    · exact endPlace_ne _ _ _ hc.src hu.symm
    · exact endPlace_ne _ _ _ hc.dst hu.symm
    · refine statePlace_ne _ _ (linkTable_ne _ ?_) _ hu rfl
      intro r hr
      exact List.mem_of_find?_eq_some hr

/-! ## Subkinds and ancestors -/

/-- A listed kind accepts its subkinds: under a well-formed vocabulary the
search up the chain says yes exactly when a declared parent step reaches a
listed kind. -/
theorem subkind_accepted (v : Vocabulary) (hwf : WF v) (k : KindDecl) (hk : k ∈ v.kinds)
    (ks : List Name) :
    isA v.up v.kinds.length (fun x => decide (x ∈ ks)) k.name = .yes ↔
      ∃ a ∈ ks, Reaches v.up k.name a := by
  constructor
  · intro h
    obtain ⟨a, hr, hl⟩ := isA_witness _ _ _ _ h
    exact ⟨a, by simpa using hl, hr⟩
  · rintro ⟨a, ha, hr⟩
    exact isA_complete _ _ _ _ a (hwf.chains_whole k hk) hr (by simpa using ha)

/-- A key an ancestor of the record's kind requires is among the record's
places, so by `Fit.misfit_is_witness` a child cannot drop it: with the key
not present (and whole chain, or non-boolean) the record is a misfit. -/
theorem ancestor_speaks (v : Vocabulary) (kb : KB) (a : Asset) (w : Name) (hw : a.kind = some w)
    (d : KindDecl) (hd : v.kindDecl w = some d) (anc : KindDecl) (hanc : anc ∈ v.chainDecls w)
    (key : String) (hkey : key ∈ anc.required) :
    placed .yes (a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key) ∈
        assetPlaces v kb a ∧
      (a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key = .no →
        fit v kb a = .misfit) := by
  have hmem : placed .yes (a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key) ∈
      assetPlaces v kb a := by
    unfold assetPlaces
    simp only [List.mem_append, hw]
    refine Or.inl (Or.inl (Or.inr ?_))
    unfold kindPlaces
    rw [hd]
    simp only [List.mem_append]
    refine Or.inl (Or.inl ?_)
    unfold requiredPlaces
    refine List.mem_flatMap.mpr ⟨anc, hanc, List.mem_map.mpr ⟨key, hkey, ?_⟩⟩
    rfl
  refine ⟨hmem, fun habs => ?_⟩
  apply Fit.misfit_is_witness
  have : placed .yes (a.presence (v.typedKeys w) (climb v.up v.kinds.length w).2 key) = .misfit := by
    rw [habs]; simp [placed]
  rw [← this]
  exact hmem

/-! ## A worked record -/

/-- A service with its own required key and not its ancestor's. -/
def lonelyService : Asset :=
  { id := "svc/a", kind := some "service",
    values := some [{ key := "criticality", seen := .text, held := .text, text := "high" }] }

/-- Its KB: the service depends on itself, so its count holds. -/
def lonelyKB : KB :=
  { assets := [lonelyService],
    links := [{ rel := "depends-on", src := "svc/a", dst := "svc/a", target := some "svc/a" }] }

/-- It is a misfit: the `locator` its parent kind requires is absent. -/
theorem lonely_misfit : fit harbor lonelyKB lonelyService = .misfit := by
  decide

end Calculus.Instance
