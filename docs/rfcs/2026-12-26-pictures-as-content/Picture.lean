/-!
# Pictures as content: the draft laws
(docs/rfcs/2026-12-26-pictures-as-content.md)

A draft. It checks alone, with Lean's core and nothing else, so that the
statements can be seen to be true before any kernel is written. When the
kernels land this becomes `proofs/Calculus/Picture.lean` over
`crates/writfold-core/src/native/picture.rs`.

What a picture may witness is not here: a look's coverage is `unknown`, and
`Calculus.Cover.unknown_never_saw` already says the rest.

Five decisions:

1. `carry`: whether a request holds a picture's bytes. Only a turn's
   request, for a model whose row says yes, while the picture is held.
2. `admit`: whether a file read becomes a stored picture. Only within every
   limit, for a model that takes one, while the next request has room for
   it, and not for bytes that failed before as often as the bar.
3. `after`, `again`: what a failed request does to the pictures it carried.
   One that no response has accepted leaves when the provider judged the
   request or may have; a request is built again only after a refusal by
   status, and only if something left.
4. `resumed`: what a resume does with a picture that a request carried and
   whose end the journal does not tell.
5. `shed`, `size`: what leaves for room, and what a picture weighs.
-/
namespace Calculus.Picture

/-! ## 1. Whether a request holds a picture's bytes -/

/-- What a model's row says of images. `unstated`: the table has no row, or
the row does not say. -/
inductive Takes where
  | yes
  | no
  | unstated
  deriving DecidableEq

/-- What a request is for. -/
inductive For where
  /-- A turn of the conversation. -/
  | turn
  /-- The summary a cut asks for. -/
  | summary
  deriving DecidableEq

/-- Why words stand where a picture's bytes would. -/
inductive Why where
  /-- The model of this request takes none. -/
  | model
  /-- The request writes a summary: it carries words only. -/
  | summary
  /-- The provider refused, by status, a request that carried it. -/
  | refused
  /-- A request that carried it failed after it was sent, in another way. -/
  | failed
  /-- The session stopped while a request carried it: its end is not known. -/
  | unknown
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

/-- Every case is written out: none stands for "the rest". -/
def carry (f : For) (t : Takes) (s : Standing) : Sent :=
  match f, t, s with
  | .turn, .yes, .held => .bytes
  | .turn, .yes, .left w => .words w
  | .turn, .no, .held => .words .model
  | .turn, .no, .left w => .words w
  | .turn, .unstated, .held => .words .model
  | .turn, .unstated, .left w => .words w
  | .summary, .yes, .held => .words .summary
  | .summary, .yes, .left w => .words w
  | .summary, .no, .held => .words .summary
  | .summary, .no, .left w => .words w
  | .summary, .unstated, .held => .words .summary
  | .summary, .unstated, .left w => .words w

/-- Bytes are sent exactly in a turn's request, when the row says yes and
the picture is held. -/
theorem carry_bytes_iff (f : For) (t : Takes) (s : Standing) :
    carry f t s = .bytes ↔ f = .turn ∧ t = .yes ∧ s = .held := by
  cases f <;> cases t <;> cases s <;> simp [carry]

/-- A model whose row does not say yes gets no byte. -/
theorem no_images_no_bytes (f : For) (t : Takes) (s : Standing) (h : t ≠ .yes) :
    carry f t s ≠ .bytes := by
  intro hb
  exact h ((carry_bytes_iff f t s).mp hb).2.1

/-- Not stated is no. -/
theorem unstated_is_no (f : For) (s : Standing) : carry f .unstated s ≠ .bytes := by
  cases f <;> cases s <;> simp [carry]

/-- The request that writes a summary carries no picture. -/
theorem summary_never_bytes (t : Takes) (s : Standing) : carry .summary t s ≠ .bytes := by
  cases t <;> cases s <;> simp [carry]

/-- A picture that left is never sent again, to any model, in any request;
the words say why it left. -/
theorem left_stays_words (f : For) (t : Takes) (w : Why) :
    carry f t (.left w) = .words w := by
  cases f <;> cases t <;> rfl

/-! ## 2. Whether a file read becomes a stored picture -/

/-- A file's kind, from its first bytes and never from its name. A further
kind (JPEG, with the paste) is a further constructor, and `admit` then has
to say what it does with it. -/
inductive Kind where
  | png
  | other
  deriving DecidableEq

/-- The limits. Bytes are a file's own bytes, not their base64. -/
structure Limits where
  /-- One picture's bytes. -/
  bytes : Nat
  /-- Its width and its height. -/
  side : Nat
  /-- Width times height. -/
  pixels : Nat
  /-- All the pictures one session stores. -/
  store : Nat
  /-- The pictures one request may bring that no request has carried yet. -/
  fresh : Nat
  /-- How often the same bytes may fail, for one model, in a request the
  provider judged or may have, before they are not taken again. -/
  bar : Nat

/-- Why a picture within reach of a model is not taken. -/
inductive Refused where
  /-- These bytes failed for this model as often as the bar. -/
  | barred
  | large
  /-- The header gave no width and height. -/
  | unread
  | wide
  /-- The next request already brings as many new pictures as it may. -/
  | crowded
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
has stored and reserved. `fresh`: the pictures of this agent that no
request has carried yet. `failures`: how often durable lines say these
bytes left, for this model, after a request the provider judged or may
have (refused, failed, of unknown end), counted by request. -/
def admit (L : Limits) (t : Takes) (k : Kind) (bytes : Nat) (dims : Option (Nat × Nat))
    (stored fresh failures : Nat) : Admit :=
  if t ≠ .yes then .pathOnly
  else if k = .other then .pathOnly
  else if L.bar ≤ failures then .refuse .barred
  else if L.bytes < bytes then .refuse .large
  else match dims with
    | none => .refuse .unread
    | some (w, h) =>
      if w = 0 ∨ h = 0 then .refuse .unread
      else if L.side < w ∨ L.side < h ∨ L.pixels < w * h then .refuse .wide
      else if L.fresh ≤ fresh then .refuse .crowded
      else if L.store < stored + bytes then .refuse .full
      else .store

/-- What is stored is a PNG, for a model that takes one, within every
limit; the request it goes with has room for it; the store stays within
its own; and these bytes have not failed as often as the bar. -/
theorem stored_within (L : Limits) (t : Takes) (k : Kind) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored fresh failures : Nat)
    (h : admit L t k bytes dims stored fresh failures = .store) :
    t = .yes ∧ k = .png ∧ bytes ≤ L.bytes ∧ stored + bytes ≤ L.store ∧ fresh < L.fresh ∧
      failures < L.bar ∧
      ∃ w h, dims = some (w, h) ∧ 0 < w ∧ 0 < h ∧ w ≤ L.side ∧ h ≤ L.side ∧ w * h ≤ L.pixels := by
  unfold admit at h
  split at h; · cases h
  rename_i ht
  split at h; · cases h
  rename_i hk
  split at h; · cases h
  rename_i hr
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
    rename_i hf
    split at h; · cases h
    rename_i hs
    refine ⟨by simpa using ht, by cases k <;> simp_all, by omega, by omega, by omega, by omega,
      w, hh, rfl, ?_, ?_, ?_, ?_, ?_⟩ <;> omega

/-- For a model whose row does not say yes, nothing is stored: the answer
is the path. -/
theorem unstated_stores_nothing (L : Limits) (t : Takes) (k : Kind) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored fresh failures : Nat) (h : t ≠ .yes) :
    admit L t k bytes dims stored fresh failures = .pathOnly := by
  simp [admit, h]

/-- A file of no known kind is never stored. -/
theorem other_kind_path_only (L : Limits) (t : Takes) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored fresh failures : Nat) :
    admit L t .other bytes dims stored fresh failures = .pathOnly := by
  unfold admit
  split <;> simp

/-- No width and height, no picture. -/
theorem unread_never_stored (L : Limits) (t : Takes) (k : Kind)
    (bytes stored fresh failures : Nat) :
    admit L t k bytes none stored fresh failures ≠ .store := by
  intro h
  have ⟨_, _, _, _, _, _, w, hh, hd, _⟩ := stored_within L t k bytes none stored fresh failures h
  cases hd

/-- Bytes that failed as often as the bar are not taken again: reading the
same file again does not send it again. -/
theorem barred_never_stored (L : Limits) (t : Takes) (k : Kind) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored fresh failures : Nat) (h : L.bar ≤ failures) :
    admit L t k bytes dims stored fresh failures ≠ .store := by
  unfold admit
  split; · simp
  split; · simp
  -- `split` settles the next test with `h`.
  simp

/-- A request never brings more new pictures than it may: the door is at
the read, so nothing has to leave before the model has had it. -/
theorem crowded_never_stored (L : Limits) (t : Takes) (k : Kind) (bytes : Nat)
    (dims : Option (Nat × Nat)) (stored fresh failures : Nat) (h : L.fresh ≤ fresh) :
    admit L t k bytes dims stored fresh failures ≠ .store := by
  unfold admit
  repeat' split
  all_goals first | simp | omega

/-! ## 3. What a failed request does to the pictures it carried -/

/-- How a request ended, when it did not end in a response. One request
may have been sent up to three times by the retry rule; this is its end. -/
inductive Fault where
  /-- The connection never opened: nothing was sent. -/
  | unsent
  /-- A status that does not judge the request: the key (401), the right to
  the model (403), the rate or the quota (429). -/
  | unjudged
  /-- The person stopped the turn. -/
  | stopped
  /-- A status that refuses the request itself (400, 413, 415, 422). -/
  | refused
  /-- Anything else that is final: the provider may have judged it. -/
  | other
  deriving DecidableEq

inductive Next where
  | stay
  | leave
  deriving DecidableEq

/-- `accepted`: some completed response answered a request that carried
these bytes to this model. -/
def after (accepted : Bool) (f : Fault) : Next :=
  if accepted then .stay
  else match f with
    | .unsent => .stay
    | .unjudged => .stay
    | .stopped => .stay
    | .refused => .leave
    | .other => .leave

/-- Whether the provider judged the request, or may have. -/
def judged (f : Fault) : Bool :=
  match f with
  | .unsent => false
  | .unjudged => false
  | .stopped => false
  | .refused => true
  | .other => true

/-- Whether the request is built again and sent once more. `left`: how many
pictures this failure made leave. -/
def again (f : Fault) (left : Nat) : Bool :=
  match f with
  | .unsent => false
  | .unjudged => false
  | .stopped => false
  | .refused => decide (0 < left)
  | .other => false

/-- A picture a response accepted is not blamed for a later failure. -/
theorem accepted_stays (f : Fault) : after true f = .stay := rfl

/-- A request that was not judged blames nothing: not a connection that
never opened, not a wrong key, not a spent quota, not the person's stop. So
a change of model, after which no picture is accepted yet, does not lose
them all to a key that is wrong. -/
theorem unjudged_stays (accepted : Bool) (f : Fault) (h : judged f = false) :
    after accepted f = .stay := by
  cases accepted <;> cases f <;> simp_all [after, judged]

/-- A picture that no response has accepted leaves after a failure the
provider judged or may have. -/
theorem unaccepted_leaves (f : Fault) (h : judged f = true) : after false f = .leave := by
  cases f <;> simp_all [after, judged]

/-- A picture leaves exactly then. -/
theorem leave_iff (accepted : Bool) (f : Fault) :
    after accepted f = .leave ↔ accepted = false ∧ judged f = true := by
  cases accepted <;> cases f <;> simp [after, judged]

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

/-- After a failure the provider judged, every picture still held was
accepted. -/
theorem stays_are_accepted (f : Fault) (l : List Bool) (h : judged f = true) :
    ∀ a, a ∈ stays f l → a = true := by
  intro a ha
  have hs := (List.mem_filter.mp ha).2
  cases a
  · have := unaccepted_leaves f h
    simp_all
  · rfl

/-- So a second failure makes none leave. -/
theorem second_failure_leaves_none (f g : Fault) (l : List Bool) (h : judged f = true) :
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
theorem again_at_most_once (f g : Fault) (l : List Bool) (h : judged f = true) :
    again g (gone g (stays f l)) = false := by
  rw [second_failure_leaves_none f g l h]
  cases g <;> rfl

/-! ## 4. What a resume does with a picture a request carried -/

/-- Before every request that carries a picture no response has accepted, a
synced line says so (`sent`). How the request ended is journaled after it
(`closed`): a response, a failure, a stop. A resume that finds the first
line and not the second does not know whether the provider judged the
picture, and does not send it again. -/
def resumed (accepted sent closed : Bool) : Next :=
  if accepted then .stay
  else if sent && !closed then .leave
  else .stay

/-- A picture in a request whose end the journal does not tell leaves. -/
theorem uncertain_leaves : resumed false true false = .leave := rfl

/-- It leaves at a resume exactly then: an accepted one, one no request
carried and one whose request ended on the record all stay as they were. -/
theorem resumed_leave_iff (accepted sent closed : Bool) :
    resumed accepted sent closed = .leave ↔
      accepted = false ∧ sent = true ∧ closed = false := by
  cases accepted <;> cases sent <;> cases closed <;> simp [resumed]

/-! ## 5. What leaves for room, and what a picture weighs -/

/-- How many of the oldest pictures a request would carry leave before it:
none while they are at most `most`; else all but the newest `few`, so that
the next ones find room. Only a count: one picture's limit in bytes is small
enough that the count bounds the request (`request_bytes_bounded`). -/
def shed (most few carried : Nat) : Nat :=
  if carried ≤ most then 0 else carried - few

/-- While the pictures fit, none leaves: the start of the request is as it
was. -/
theorem shed_none_when_fits (most few carried : Nat) (h : carried ≤ most) :
    shed most few carried = 0 := by
  simp [shed, h]

/-- What leaves is some of the oldest, never more than there are. -/
theorem shed_bounded (most few carried : Nat) : shed most few carried ≤ carried := by
  unfold shed
  split <;> omega

/-- What is left fits the request. -/
theorem shed_fits (most few carried : Nat) (hf : few ≤ most) :
    carried - shed most few carried ≤ most := by
  unfold shed
  split <;> omega

/-- When any leave, exactly the newest `few` are left: pictures leave in
batches and not one with every request. -/
theorem shed_leaves_few (most few carried : Nat) (hf : few ≤ most)
    (h : shed most few carried ≠ 0) : carried - shed most few carried = few := by
  unfold shed at h ⊢
  split
  · rename_i hfit; simp [hfit] at h
  · omega

/-- The pictures no request has carried yet are the newest, and `admit` let
in at most `few` of them: none of them leaves for room. What leaves, the
model has had. -/
theorem fresh_survive (most few carried fresh : Nat) (hf : few ≤ most)
    (hfresh : fresh ≤ few) (hc : fresh ≤ carried) :
    fresh ≤ carried - shed most few carried := by
  unfold shed
  split <;> omega

/-- The bytes of some pictures. -/
def total : List Nat → Nat
  | [] => 0
  | x :: xs => x + total xs

/-- A request's pictures are bounded by their count alone: each is within
one picture's limit. -/
theorem request_bytes_bounded (l : List Nat) (b : Nat) (h : ∀ x, x ∈ l → x ≤ b) :
    total l ≤ l.length * b := by
  induction l with
  | nil => simp [total]
  | cons x xs ih =>
    have hx := h x (by simp)
    have := ih (fun y hy => h y (by simp [hy]))
    simp only [total, List.length_cons, Nat.add_mul]
    omega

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

/-! ## Instances

Ground cases, each decided by evaluation. They show that no law above holds
only because its premise is never true, and they are what a mutant of a
definition breaks first: a mutant that fails only a proof script, and no
instance, has not been shown to change anything. -/

section Instances

/-- Limits small enough to read. -/
def small : Limits :=
  { bytes := 100, side := 10, pixels := 50, store := 150, fresh := 2, bar := 2 }

example : carry .turn .yes .held = .bytes := by decide
example : carry .turn .unstated .held = .words .model := by decide
example : carry .turn .no .held = .words .model := by decide
example : carry .turn .yes (.left .refused) = .words .refused := by decide
example : carry .turn .yes (.left .unknown) = .words .unknown := by decide
example : carry .summary .yes .held = .words .summary := by decide

example : admit small .yes .png 10 (some (5, 5)) 0 0 0 = .store := by decide
example : admit small .yes .png 10 (some (5, 5)) 0 1 1 = .store := by decide
example : admit small .unstated .png 10 (some (2, 2)) 0 0 0 = .pathOnly := by decide
example : admit small .yes .other 10 (some (2, 2)) 0 0 0 = .pathOnly := by decide
example : admit small .yes .png 10 (some (2, 2)) 0 0 2 = .refuse .barred := by decide
example : admit small .yes .png 101 (some (2, 2)) 0 0 0 = .refuse .large := by decide
example : admit small .yes .png 10 none 0 0 0 = .refuse .unread := by decide
example : admit small .yes .png 10 (some (0, 5)) 0 0 0 = .refuse .unread := by decide
example : admit small .yes .png 10 (some (10, 10)) 0 0 0 = .refuse .wide := by decide
example : admit small .yes .png 10 (some (11, 2)) 0 0 0 = .refuse .wide := by decide
example : admit small .yes .png 10 (some (2, 2)) 0 2 0 = .refuse .crowded := by decide
example : admit small .yes .png 60 (some (2, 2)) 100 0 0 = .refuse .full := by decide

example : after false .refused = .leave := by decide
example : after false .other = .leave := by decide
example : after true .refused = .stay := by decide
example : after false .unsent = .stay := by decide
example : after false .unjudged = .stay := by decide
example : after false .stopped = .stay := by decide
example : again .refused 1 = true := by decide
example : again .refused 0 = false := by decide
example : again .other 3 = false := by decide
example : again .unjudged 3 = false := by decide
example : gone .refused [false, true, false] = 2 := by decide
example : gone .unjudged [false, true, false] = 0 := by decide
example : again .refused (gone .refused [false, true]) = true := by decide

example : resumed false true false = .leave := by decide
example : resumed false true true = .stay := by decide
example : resumed false false false = .stay := by decide
example : resumed true true false = .stay := by decide

example : shed 8 4 8 = 0 := by decide
example : shed 8 4 9 = 5 := by decide
example : shed 8 4 12 = 8 := by decide
example : total [3, 4] = 7 := by decide

example : size 10 [⟨7, true⟩] = 38 := by decide
example : size 10 [⟨7, false⟩] = 10 := by decide

end Instances

end Calculus.Picture
