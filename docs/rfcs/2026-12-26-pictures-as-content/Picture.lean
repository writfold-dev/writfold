/-!
# Pictures as content: the draft laws
(docs/rfcs/2026-12-26-pictures-as-content.md)

A draft. It checks alone, with Lean's core and nothing else, so that the
statements can be seen to be true before any kernel is written. When the
kernels land, the first section goes into `proofs/Calculus/Cover.lean`
beside `saw` and `searchSaw`, and the rest becomes
`proofs/Calculus/Picture.lean` over `crates/writfold-core/src/native/picture.rs`.

`Cover`, `saw`, `Found` and `due` are restated here word for word from
`Calculus.Cover` and `Calculus.Compact`. Nothing about them changes.

Five decisions:

1. `witness`, `licenses`: what a result may witness. A look witnesses
   nothing and licenses no edit.
2. `carry`: whether a request holds a picture's bytes. Only for a model
   whose row says yes, and only while the picture is held.
3. `admit`: whether a file read becomes a stored picture. Only within every
   limit, and only for a model that takes one.
4. `after`, `again`: what a failed request does to the pictures it carried.
   One that no response has accepted leaves; a request is built again only
   after a refusal by status, and only if something left.
5. `shed`, `size`: what leaves for room, and what a picture weighs.
-/
namespace Calculus.Picture

/-! ## 1. What a result showed, and what it may witness -/

/-- As `Calculus.Cover.Cover`. -/
inductive Cover where
  | whole
  | part (left : Nat)
  | unknown
  deriving DecidableEq

/-- As `Calculus.Cover.saw`. -/
def saw (c : Cover) (recorded whole : Bool) : Bool :=
  recorded && match c with
    | .whole => true
    | .part _ => !whole
    | .unknown => false

/-- As `Calculus.Cover.Found`. -/
inductive Found where
  | sound
  | gaps
  deriving DecidableEq

/-- What a result of the read kind showed the model. The list is closed: a
new kind of content is a new constructor, and every function below then has
to say what it does with it. -/
inductive Shown where
  /-- The file's text, with the coverage the extent proved. -/
  | text (c : Cover)
  /-- Matches of a search. -/
  | search (f : Found)
  /-- A picture: the provider scales the bytes, so what the model was shown
  is not the file's bytes. -/
  | look
  deriving DecidableEq

/-- Whether a result witnesses a `saw:` requirement. Both hosts ask this
one function. -/
def witness (s : Shown) (recorded whole : Bool) : Bool :=
  match s with
  | .text c => saw c recorded whole
  | .search _ => false
  | .look => false

/-- Whether a result is something the model saw of the file as text, so
that an `edit` of the file may stand on it. -/
def licenses (s : Shown) : Bool :=
  match s with
  | .text .whole => true
  | .text (.part _) => true
  | .text .unknown => false
  | .search _ => false
  | .look => false

/-- A look never meets a `saw:` requirement, plain or whole, however it was
recorded. -/
theorem look_never_saw (recorded whole : Bool) : witness .look recorded whole = false := rfl

/-- A look licenses no edit. -/
theorem look_licenses_no_edit : licenses .look = false := rfl

/-- Nothing changes for text: its witness is `saw`. -/
theorem witness_text_is_saw (c : Cover) (recorded whole : Bool) :
    witness (.text c) recorded whole = saw c recorded whole := rfl

/-- Only recorded text of a known coverage is a witness. -/
theorem witness_needs_text (s : Shown) (recorded whole : Bool)
    (h : witness s recorded whole = true) :
    recorded = true ∧ ∃ c, s = .text c ∧ c ≠ .unknown := by
  cases s with
  | text c =>
    cases c <;> cases recorded <;> simp_all [witness, saw]
  | search f => simp [witness] at h
  | look => simp [witness] at h

/-- A requirement for the whole file is met by whole text and by nothing
else. -/
theorem whole_needs_whole_text (s : Shown) (recorded : Bool)
    (h : witness s recorded true = true) : s = .text .whole := by
  cases s with
  | text c => cases c <;> cases recorded <;> simp_all [witness, saw]
  | search f => simp [witness] at h
  | look => simp [witness] at h

/-- Only text of a known coverage licenses an edit. -/
theorem licence_needs_text (s : Shown) (h : licenses s = true) :
    ∃ c, s = .text c ∧ c ≠ .unknown := by
  cases s with
  | text c => cases c <;> simp_all [licenses]
  | search f => simp [licenses] at h
  | look => simp [licenses] at h

/-! ## 2. Whether a request holds a picture's bytes -/

/-- What a model's row says of images. `unstated`: the table has no row, or
the row does not say. -/
inductive Takes where
  | yes
  | no
  | unstated
  deriving DecidableEq

/-- Why words stand where a picture's bytes would. -/
inductive Why where
  /-- The model of this request takes none. -/
  | model
  /-- A request that carried it failed before any response accepted it. -/
  | refused
  /-- It left so that the request fits. -/
  | room
  /-- The store no longer has its bytes. -/
  | missing
  deriving DecidableEq

/-- Where a picture stands in a conversation. It only ever goes from `held`
to `left`. -/
inductive Standing where
  | held
  | left (w : Why)
  deriving DecidableEq

/-- What one request holds for one picture. -/
inductive Sent where
  | bytes
  | words (w : Why)
  deriving DecidableEq

/-- Every pair is written out: no case stands for "the rest". -/
def carry (t : Takes) (s : Standing) : Sent :=
  match t, s with
  | .yes, .held => .bytes
  | .yes, .left w => .words w
  | .no, .held => .words .model
  | .no, .left w => .words w
  | .unstated, .held => .words .model
  | .unstated, .left w => .words w

/-- Bytes are sent exactly when the row says yes and the picture is held. -/
theorem carry_bytes_iff (t : Takes) (s : Standing) :
    carry t s = .bytes ↔ t = .yes ∧ s = .held := by
  cases t <;> cases s <;> simp [carry]

/-- A model whose row does not say yes gets no byte. -/
theorem no_images_no_bytes (t : Takes) (s : Standing) (h : t ≠ .yes) : carry t s ≠ .bytes := by
  intro hb
  exact h ((carry_bytes_iff t s).mp hb).1

/-- Not stated is no. -/
theorem unstated_is_no (s : Standing) : carry .unstated s ≠ .bytes := by
  cases s <;> simp [carry]

/-- A picture that left is never sent again, to any model; the words say
why it left. -/
theorem left_stays_words (t : Takes) (w : Why) : carry t (.left w) = .words w := by
  cases t <;> rfl

/-! ## 3. Whether a file read becomes a stored picture -/

/-- A file's kind, from its first bytes and never from its name. -/
inductive Kind where
  | png
  | jpeg
  | other
  deriving DecidableEq

/-- The limits, in bytes and pixels. -/
structure Limits where
  /-- One picture's bytes. -/
  bytes : Nat
  /-- Its width and its height. -/
  side : Nat
  /-- Width times height. -/
  pixels : Nat
  /-- All the pictures one session stores. -/
  store : Nat

/-- Why a picture within reach of a model is not taken. -/
inductive Refused where
  | large
  /-- The header gave no width and height. -/
  | unread
  | wide
  /-- The session's store is full. -/
  | full
  deriving DecidableEq

inductive Admit where
  /-- The bytes are stored and the result names them. -/
  | store
  /-- The model gets the path and what the file is. Nothing is stored. -/
  | pathOnly
  /-- Refused, with the step that would make it fit. Nothing is stored. -/
  | refuse (r : Refused)
  deriving DecidableEq

/-- `dims`: what the header reader gave. `stored`: the bytes this session
has stored so far. -/
def admit (L : Limits) (t : Takes) (k : Kind) (bytes : Nat) (dims : Option (Nat × Nat))
    (stored : Nat) : Admit :=
  if t ≠ .yes then .pathOnly
  else if k = .other then .pathOnly
  else if L.bytes < bytes then .refuse .large
  else match dims with
    | none => .refuse .unread
    | some (w, h) =>
      if w = 0 ∨ h = 0 then .refuse .unread
      else if L.side < w ∨ L.side < h ∨ L.pixels < w * h then .refuse .wide
      else if L.store < stored + bytes then .refuse .full
      else .store

/-- What is stored is a PNG or a JPEG, for a model that takes one, within
every limit, and the store stays within its own. -/
theorem stored_within (L : Limits) (t : Takes) (k : Kind) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored : Nat) (h : admit L t k bytes dims stored = .store) :
    t = .yes ∧ k ≠ .other ∧ bytes ≤ L.bytes ∧ stored + bytes ≤ L.store ∧
      ∃ w h, dims = some (w, h) ∧ 0 < w ∧ 0 < h ∧ w ≤ L.side ∧ h ≤ L.side ∧ w * h ≤ L.pixels := by
  unfold admit at h
  split at h; · cases h
  rename_i ht
  split at h; · cases h
  rename_i hk
  split at h; · cases h
  rename_i hb
  split at h
  · cases h
  · rename_i w hh
    split at h; · cases h
    rename_i hz
    split at h; · cases h
    rename_i hw
    split at h; · cases h
    rename_i hs
    refine ⟨by simpa using ht, hk, by omega, by omega, w, hh, rfl, ?_, ?_, ?_, ?_, ?_⟩ <;> omega

/-- For a model whose row does not say yes, nothing is stored: the answer
is the path. -/
theorem unstated_stores_nothing (L : Limits) (t : Takes) (k : Kind) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored : Nat) (h : t ≠ .yes) :
    admit L t k bytes dims stored = .pathOnly := by
  simp [admit, h]

/-- A file that is neither a PNG nor a JPEG is never stored. -/
theorem other_kind_path_only (L : Limits) (t : Takes) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored : Nat) :
    admit L t .other bytes dims stored = .pathOnly := by
  unfold admit
  split <;> simp

/-- No width and height, no picture. -/
theorem unread_never_stored (L : Limits) (t : Takes) (k : Kind) (bytes stored : Nat) :
    admit L t k bytes none stored ≠ .store := by
  intro h
  have ⟨_, _, _, _, w, hh, hd, _⟩ := stored_within L t k bytes none stored h
  cases hd

/-! ## 4. What a failed request does to the pictures it carried -/

/-- How a request ended, when it did not end in a response. -/
inductive Fault where
  /-- The connection never opened: nothing was sent. -/
  | unsent
  /-- The provider answered, before any response, with a status that says
  the request itself is refused (400, 413, 415, 422). -/
  | refused
  /-- Anything else that is final. -/
  | other
  deriving DecidableEq

inductive Next where
  | stay
  | leave
  deriving DecidableEq

/-- `accepted`: some completed response answered a request that carried this
picture to this model. -/
def after (accepted : Bool) (f : Fault) : Next :=
  if accepted then .stay
  else match f with
    | .unsent => .stay
    | .refused => .leave
    | .other => .leave

/-- Whether the request is built again and sent once more. `left`: how many
pictures this failure made leave. -/
def again (f : Fault) (left : Nat) : Bool :=
  match f with
  | .unsent => false
  | .refused => decide (0 < left)
  | .other => false

/-- A picture a response accepted is not blamed for a later failure. -/
theorem accepted_stays (f : Fault) : after true f = .stay := rfl

/-- A request that was never sent blames nothing. -/
theorem unsent_stays (accepted : Bool) : after accepted .unsent = .stay := by
  cases accepted <;> rfl

/-- A picture that no response has accepted leaves after any failure of a
request that was sent. -/
theorem unaccepted_leaves (f : Fault) (h : f ≠ .unsent) : after false f = .leave := by
  cases f <;> simp_all [after]

/-- A picture leaves exactly then. -/
theorem leave_iff (accepted : Bool) (f : Fault) :
    after accepted f = .leave ↔ accepted = false ∧ f ≠ .unsent := by
  cases accepted <;> cases f <;> simp [after]

/-- A request is built again only after a refusal by status, and only when
a picture left: the second request is never the first one. -/
theorem again_needs_a_leave (f : Fault) (left : Nat) (h : again f left = true) :
    f = .refused ∧ 0 < left := by
  cases f <;> simp_all [again]

/-- The pictures that stay after a failure, by whether each was accepted. -/
def stays (f : Fault) (l : List Bool) : List Bool :=
  l.filter (fun accepted => after accepted f = .stay)

/-- How many leave. -/
def gone (f : Fault) (l : List Bool) : Nat := l.length - (stays f l).length

/-- After a failure of a request that was sent, every picture still held
was accepted. -/
theorem stays_are_accepted (f : Fault) (l : List Bool) (h : f ≠ .unsent) :
    ∀ a, a ∈ stays f l → a = true := by
  intro a ha
  have hs := (List.mem_filter.mp ha).2
  cases a
  · have := unaccepted_leaves f h
    simp_all
  · rfl

/-- So a second failure makes none leave. -/
theorem second_failure_leaves_none (f g : Fault) (l : List Bool) (h : f ≠ .unsent) :
    gone g (stays f l) = 0 := by
  have hall := stays_are_accepted f l h
  have hkeep : stays g (stays f l) = stays f l := by
    unfold stays at hall ⊢
    apply List.filter_eq_self.mpr
    intro a ha
    have := hall a ha
    subst this
    simp [after]
  simp [gone, hkeep]

/-- And the request is built again at most once: after the pictures of one
failure have left, the next failure builds nothing again. -/
theorem again_at_most_once (f g : Fault) (l : List Bool) (h : f ≠ .unsent) :
    again g (gone g (stays f l)) = false := by
  rw [second_failure_leaves_none f g l h]
  cases g <;> rfl

/-! ## 5. What leaves for room, and what a picture weighs -/

/-- The bytes of the held pictures, oldest first. -/
def total : List Nat → Nat
  | [] => 0
  | x :: xs => x + total xs

/-- How many of the oldest to drop so that what is left is at most `low`
bytes and `few` pictures. -/
def dropTo (low few : Nat) : List Nat → Nat
  | [] => 0
  | x :: xs =>
    if total (x :: xs) ≤ low ∧ (x :: xs).length ≤ few then 0
    else 1 + dropTo low few xs

/-- How many of the oldest held pictures leave before a request: none while
they fit `cap` bytes and `most` pictures; else down to `low` and `few`, so
that the next ones find room. -/
def shed (cap low most few : Nat) (l : List Nat) : Nat :=
  if total l ≤ cap ∧ l.length ≤ most then 0 else dropTo low few l

/-- The newest of a list. -/
def newest : List Nat → Option Nat
  | [] => none
  | [x] => some x
  | _ :: y :: ys => newest (y :: ys)

theorem dropTo_le (low few : Nat) (l : List Nat) : dropTo low few l ≤ l.length := by
  induction l with
  | nil => simp [dropTo]
  | cons x xs ih =>
    unfold dropTo
    split
    · omega
    · simp only [List.length_cons]; omega

theorem dropTo_fits (low few : Nat) (l : List Nat) :
    total (l.drop (dropTo low few l)) ≤ low ∧ (l.drop (dropTo low few l)).length ≤ few := by
  induction l with
  | nil => simp [dropTo, total]
  | cons x xs ih =>
    unfold dropTo
    split
    · rename_i h; simpa using h
    · rw [show 1 + dropTo low few xs = dropTo low few xs + 1 by omega, List.drop_succ_cons]
      exact ih

/-- While the pictures fit, none leaves: the start of the request is as it
was. -/
theorem shed_none_when_fits (cap low most few : Nat) (l : List Nat)
    (h : total l ≤ cap ∧ l.length ≤ most) : shed cap low most few l = 0 := by
  simp [shed, h]

/-- What leaves is some of the oldest, never more than there are. -/
theorem shed_bounded (cap low most few : Nat) (l : List Nat) :
    shed cap low most few l ≤ l.length := by
  unfold shed
  split
  · omega
  · exact dropTo_le low few l

/-- What is left fits the request. -/
theorem shed_fits (cap low most few : Nat) (l : List Nat) (hl : low ≤ cap) (hf : few ≤ most) :
    total (l.drop (shed cap low most few l)) ≤ cap ∧
      (l.drop (shed cap low most few l)).length ≤ most := by
  unfold shed
  split
  · rename_i h; simpa using h
  · have := dropTo_fits low few l
    omega

/-- When any leave, enough leave: what is left is at most `low` bytes and
`few` pictures, so pictures leave in batches and not one with every
request. -/
theorem shed_leaves_room (cap low most few : Nat) (l : List Nat)
    (h : shed cap low most few l ≠ 0) :
    total (l.drop (shed cap low most few l)) ≤ low ∧
      (l.drop (shed cap low most few l)).length ≤ few := by
  unfold shed at h ⊢
  split
  · rename_i hfit; simp [hfit] at h
  · exact dropTo_fits low few l

/-- No more leave than must: dropping fewer would not make room. -/
theorem dropTo_least (low few : Nat) (l : List Nat) :
    ∀ j, j < dropTo low few l →
      ¬ (total (l.drop j) ≤ low ∧ (l.drop j).length ≤ few) := by
  induction l with
  | nil => intro j hj; simp [dropTo] at hj
  | cons x xs ih =>
    intro j hj
    unfold dropTo at hj
    split at hj
    · omega
    · rename_i hno
      cases j with
      | zero => simpa using hno
      | succ j =>
        rw [List.drop_succ_cons]
        exact ih j (by omega)

/-- The newest picture never leaves for room, when one picture alone is
within the low mark. -/
theorem newest_survives (low few : Nat) (l : List Nat) (x : Nat)
    (hx : newest l = some x) (hlow : x ≤ low) (hfew : 1 ≤ few) :
    dropTo low few l < l.length := by
  induction l with
  | nil => simp [newest] at hx
  | cons a as ih =>
    cases as with
    | nil =>
      simp only [newest, Option.some.injEq] at hx
      subst hx
      unfold dropTo
      simp [total, hlow, hfew]
    | cons b bs =>
      have hnew : newest (b :: bs) = some x := by simpa [newest] using hx
      have := ih hnew
      unfold dropTo
      split
      · simp
      · simp only [List.length_cons] at this ⊢; omega

/-- One picture of a conversation: its stated weight in tokens, and whether
it is held. -/
structure Pic where
  tokens : Nat
  held : Bool

/-- The tokens of the held pictures. -/
def weight : List Pic → Nat
  | [] => 0
  | p :: ps => (if p.held then p.tokens else 0) + weight ps

/-- An item's size in the unit a cut counts in (characters, four to a
token): its text and its held pictures. -/
def size (text : Nat) (ps : List Pic) : Nat := text + 4 * weight ps

/-- An item without pictures weighs what it does today. -/
theorem size_text_only (text : Nat) : size text [] = text := by
  simp [size, weight]

/-- Every held picture is counted. -/
theorem size_counts_held (text : Nat) (ps : List Pic) (p : Pic) (hp : p ∈ ps)
    (hh : p.held = true) : text + 4 * p.tokens ≤ size text ps := by
  unfold size
  induction ps with
  | nil => cases hp
  | cons q qs ih =>
    cases hp with
    | head => simp [weight, hh]; omega
    | tail _ hq =>
      have := ih hq
      simp only [weight]
      omega

/-- A picture that left weighs nothing. -/
theorem left_weighs_nothing (text : Nat) (ps : List Pic) (h : ∀ p, p ∈ ps → p.held = false) :
    size text ps = text := by
  unfold size
  induction ps with
  | nil => simp [weight]
  | cons q qs ih =>
    have hq := h q (by simp)
    have := ih (fun p hp => h p (by simp [hp]))
    simp only [weight, hq]
    simp at this ⊢
    omega

/-- As `Calculus.Compact.due`. -/
def due (context limit : Nat) : Bool := 0 < limit && limit ≤ context

/-- The context a compaction is judged by is what the provider last
reported and the stated weight of the pictures released since. Adding them
never hides a compaction that is due. -/
theorem pending_never_hides_due (reported pending limit : Nat) (h : due reported limit = true) :
    due (reported + pending) limit = true := by
  simp [due] at h ⊢
  omega

/-- And pictures alone can make it due, before any report counts them. -/
theorem pending_counts (reported pending limit : Nat) (hl : 0 < limit)
    (h : limit ≤ reported + pending) : due (reported + pending) limit = true := by
  simp [due]
  omega

/-! ## Instances

Ground cases, each decided by evaluation. They show that no law above holds
only because its premise is never true, and they are what a mutant of a
definition breaks first: a mutant that fails only a proof script, and no
instance, has not been shown to change anything. -/

section Instances

/-- Limits small enough to read. -/
def small : Limits := { bytes := 100, side := 10, pixels := 50, store := 150 }

example : witness (.text .whole) true true = true := by decide
example : witness (.text (.part 3)) true false = true := by decide
example : witness .look true false = false := by decide
example : witness .look true true = false := by decide
example : licenses (.text (.part 3)) = true := by decide
example : licenses (.text .unknown) = false := by decide
example : licenses .look = false := by decide

example : carry .yes .held = .bytes := by decide
example : carry .unstated .held = .words .model := by decide
example : carry .no .held = .words .model := by decide
example : carry .yes (.left .refused) = .words .refused := by decide

example : admit small .yes .jpeg 10 (some (5, 5)) 0 = .store := by decide
example : admit small .unstated .png 10 (some (2, 2)) 0 = .pathOnly := by decide
example : admit small .yes .other 10 (some (2, 2)) 0 = .pathOnly := by decide
example : admit small .yes .png 101 (some (2, 2)) 0 = .refuse .large := by decide
example : admit small .yes .png 10 none 0 = .refuse .unread := by decide
example : admit small .yes .png 10 (some (0, 5)) 0 = .refuse .unread := by decide
example : admit small .yes .png 10 (some (10, 10)) 0 = .refuse .wide := by decide
example : admit small .yes .png 10 (some (11, 2)) 0 = .refuse .wide := by decide
example : admit small .yes .png 60 (some (2, 2)) 100 = .refuse .full := by decide

example : after false .refused = .leave := by decide
example : after false .other = .leave := by decide
example : after true .refused = .stay := by decide
example : after false .unsent = .stay := by decide
example : again .refused 1 = true := by decide
example : again .refused 0 = false := by decide
example : again .other 3 = false := by decide
example : gone .refused [false, true, false] = 2 := by decide
example : again .refused (gone .refused [false, true]) = true := by decide

example : shed 8 4 8 4 [3, 3] = 0 := by decide
example : shed 8 4 8 4 [3, 3, 3] = 2 := by decide
example : shed 100 50 2 1 [1, 1, 1] = 2 := by decide
example : dropTo 4 4 [9] = 1 := by decide

example : size 10 [⟨7, true⟩] = 38 := by decide
example : size 10 [⟨7, false⟩] = 10 := by decide
example : due (5 + 5) 8 = true := by decide
example : due 5 8 = false := by decide

end Instances

end Calculus.Picture
