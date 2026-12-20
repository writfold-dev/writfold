import Calculus.Account
import Calculus.Site
/-!
# A rule's scope, told or doubted: the words of a command (law S with law U)

RFC 2026-12-04-rule-scope-words-and-patterns (#397). A `commands` rule may
list words the matched command must hold (`command_has`) or must not hold
(`command_lacks`). What such a list says of a command is an existential
word over the command's words (`search`): a listed word that is there is a
witness, and "it holds none of these" needs every word read. A word that
holds an expansion was not read. The rule then judges the command through
`Site.applies`, so a word that did not read keeps the rule.

No new law: instances of `search` (law U) and `Site.applies` (law S). In
its own file, not `Site.lean`, so that the import cones of the mutants over
that file do not move (#362).
-/
namespace Calculus

/-- Every word of a command was read: none is `none`. -/
def allRead {W : Type} (words : List (Option W)) : Bool := words.all Option.isSome

/-- Some read word is named by a listed word. `names l w` says the listed
word `l` names the word `w` (the kernel's: `w` is `l`, or `l=value`). -/
def listedIn {L W : Type} (names : L → W → Bool) (listed : List L)
    (words : List (Option W)) : Bool :=
  words.any fun w => w.any fun x => listed.any fun l => names l x

/-- What a list of words says of a command's words, a word the reader could
not read being `none`. Some listed word is among them: `yes`. None is, and
every word read: `no`. None is, and some word did not read: `unknown`. -/
def hasWord {L W : Type} (names : L → W → Bool) (listed : List L)
    (words : List (Option W)) : Tri :=
  search (allRead words) (listedIn names listed words)

/-- A listed word that is present is a witness, whatever else did not read. -/
theorem has_word_yes_iff {L W : Type} (names : L → W → Bool) (l : List L)
    (ws : List (Option W)) :
    hasWord names l ws = .yes ↔ ∃ x, some x ∈ ws ∧ ∃ y ∈ l, names y x = true := by
  unfold hasWord
  rw [search_yes_iff]
  simp only [listedIn, List.any_eq_true]
  constructor
  · rintro ⟨w, hw, h⟩
    cases w with
    | none => simp at h
    | some x =>
      simp only [Option.any_some, List.any_eq_true] at h
      exact ⟨x, hw, h⟩
  · rintro ⟨x, hx, h⟩
    exact ⟨some x, hx, by simpa using h⟩

/-- Over equality, the RFC's statement: some listed word is a word of the
command. -/
theorem has_word_eq_yes_iff {W : Type} [DecidableEq W] (l : List W) (ws : List (Option W)) :
    hasWord (fun a b => decide (a = b)) l ws = .yes ↔ ∃ w ∈ l, some w ∈ ws := by
  rw [has_word_yes_iff]
  constructor
  · rintro ⟨x, hx, y, hy, h⟩
    simp only [decide_eq_true_eq] at h
    subst h
    exact ⟨y, hy, hx⟩
  · rintro ⟨w, hw, hx⟩
    exact ⟨w, hx, w, hw, by simp⟩

/-- Law U at a command's words: "it holds none of these" needs every word
read. An instance of `absence_needs_whole`. -/
theorem unread_word_never_no {L W : Type} (names : L → W → Bool) (l : List L)
    (ws : List (Option W)) (h : none ∈ ws) : hasWord names l ws ≠ .no := by
  intro hno
  have hall := absence_needs_whole _ _ hno
  have := List.all_eq_true.mp hall none h
  simp at this

/-- Told absent exactly when every word read and none is listed. -/
theorem has_word_no_iff {L W : Type} (names : L → W → Bool) (l : List L)
    (ws : List (Option W)) :
    hasWord names l ws = .no ↔ allRead ws = true ∧ listedIn names l ws = false := by
  unfold hasWord search
  cases allRead ws <;> cases listedIn names l ws <;> simp

/-- What a list of words says of a command's words when a listed word may
also be written with a value (`--draft=false` for `--draft`): `names` is
the relation of exact names, `doubts` the relation "the listed word
followed by `=` and a value". A word that is a listed word is a witness;
short of that a valued word is a doubt, never a miss; short of that
`hasWord`. -/
def valuedWord {L W : Type} (names doubts : L → W → Bool) (listed : List L)
    (words : List (Option W)) : Tri :=
  if listedIn names listed words then .yes
  else if listedIn doubts listed words then .unknown
  else hasWord names listed words

/-- A listed word written with a value is a doubt: with no exact witness
and a valued one, the answer is unknown, whatever else was read. -/
theorem valued_word_is_doubt {L W : Type} (names doubts : L → W → Bool) (listed : List L)
    (words : List (Option W)) (hn : listedIn names listed words = false)
    (hv : listedIn doubts listed words = true) :
    valuedWord names doubts listed words = .unknown := by
  simp [valuedWord, hn, hv]

/-- A listed word that is exactly there is met, as before, valued words or
not. -/
theorem exact_word_unchanged {L W : Type} (names doubts : L → W → Bool) (listed : List L)
    (words : List (Option W)) (h : listedIn names listed words = true) :
    valuedWord names doubts listed words = .yes := by
  simp [valuedWord, h]

/-- With no valued word the answer is the answer for exact words. -/
theorem no_valued_word_unchanged {L W : Type} (names doubts : L → W → Bool) (listed : List L)
    (words : List (Option W)) (h : listedIn doubts listed words = false) :
    valuedWord names doubts listed words = hasWord names listed words := by
  unfold valuedWord
  by_cases hn : listedIn names listed words = true
  · have : hasWord names listed words = .yes := by
      unfold hasWord; simp [search, hn]
    simp [hn, this]
  · simp only [Bool.not_eq_true] at hn
    simp [hn, h]

/-- What `command_has` says: an absent key (no word listed) takes every
command. -/
def wordsIncluded {L W : Type} (names doubts : L → W → Bool) (has : List L)
    (ws : List (Option W)) : Tri :=
  if has.isEmpty then .yes else valuedWord names doubts has ws

/-- What `command_lacks` says: an absent key excludes nothing. -/
def wordsExcluded {L W : Type} (names doubts : L → W → Bool) (lacks : List L)
    (ws : List (Option W)) : Tri :=
  if lacks.isEmpty then .no else valuedWord names doubts lacks ws

/-- A rule with word keys judges a command through `Site.applies`:
`command_has` is what must be included, `command_lacks` what excludes. An
absent `command_has` is `.yes`; an absent `command_lacks` is `.no`. -/
def Site.appliesWords (has lacks : Tri) : Bool := Site.applies has lacks

/-- A command whose words could not all be read keeps the rule, unless a
listed `command_lacks` word is plainly there. From `doubt_keeps_rule`. -/
theorem word_doubt_keeps_rule (has lacks : Tri) (hh : has ≠ .no) (hl : lacks ≠ .yes) :
    Site.appliesWords has lacks = true := by
  unfold Site.appliesWords
  exact doubt_keeps_rule has lacks hh hl

/-- A rule without word keys judges what it judged. From `unscoped_applies`. -/
theorem no_word_keys_unchanged : Site.appliesWords .yes .no = true := by
  unfold Site.appliesWords
  exact unscoped_applies

/-- A valued word keeps the rule under both keys: `command_has` and
`command_lacks` each judge it unknown, which leaves a rule in. From
`word_doubt_keeps_rule`. -/
theorem valued_word_keeps_rule {L W : Type} (names doubts : L → W → Bool) (listed : List L)
    (words : List (Option W)) (hn : listedIn names listed words = false)
    (hv : listedIn doubts listed words = true) (other : Tri) (ho : other ≠ .no) (ho' : other ≠ .yes) :
    Site.appliesWords (valuedWord names doubts listed words) other = true ∧
      Site.appliesWords other (valuedWord names doubts listed words) = true := by
  rw [valued_word_is_doubt names doubts listed words hn hv]
  exact ⟨word_doubt_keeps_rule _ _ (by simp) ho', word_doubt_keeps_rule _ _ ho (by simp)⟩

/-- Without word keys, whatever the command's words. -/
theorem absent_keys_take_every_command {L W : Type} (names doubts : L → W → Bool)
    (ws : List (Option W)) :
    wordsIncluded names doubts [] ws = .yes ∧ wordsExcluded names doubts [] ws = .no := by
  simp [wordsIncluded, wordsExcluded]

/-- A word that did not read never makes `command_has` say the command lacks
its words. -/
theorem unread_never_excludes_has {L W : Type} (names doubts : L → W → Bool) (has : List L)
    (ws : List (Option W)) (h : none ∈ ws) : wordsIncluded names doubts has ws ≠ .no := by
  unfold wordsIncluded
  split
  · simp
  · unfold valuedWord
    split
    · simp
    · split
      · simp
      · exact unread_word_never_no names has ws h

/-- A rule is left out on its word keys only on a told answer: `command_has`
told absent, or a `command_lacks` word plainly there. From
`skip_needs_told`. -/
theorem words_skip_needs_told (has lacks : Tri) (h : Site.appliesWords has lacks = false) :
    has = .no ∨ lacks = .yes := by
  unfold Site.appliesWords at h
  exact skip_needs_told has lacks h

end Calculus
