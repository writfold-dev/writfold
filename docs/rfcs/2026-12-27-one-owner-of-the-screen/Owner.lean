/-!
# One owner of the screen: the draft laws

Draft for the RFC beside this file. Core Lean only. It checks alone and
is called by nothing.

Two decisions, each a total function of what it is given:

1. `step`: where an event goes, with the prompt, the list and the box in
   one state. A box has the keyboard only from a frame that drew it so
   and is on the terminal, and a key is judged against that frame: time
   gives nothing by itself. Making a frame and hearing that it is on the
   terminal are two events, because other events come between them. For
   a second after a box that the terminal showed with the keyboard went,
   an Enter is dropped, and an Enter that is held down stays dropped.
2. `due`: the one time from which a frame may draw something new with no
   event at all. The loop sleeps until then, or with no timer.

A key's `came` is the last time the reader looked and nothing lay ready:
the key came after that (`HarnessStamp.tla`).

Left out of 1: the shorter wait of a box the operator asked for, text
that a paste or the session puts in the prompt, and a screen over the
session that closes for a box. They are in `keyboard.rs` and its tests
and move with it.
-/

namespace Calculus.Screen

/-! ## 1. Who gets a key -/

/-- How long after its first frame, and after the last key, a frame may
draw a box that came by itself as having the keyboard; and how long an
Enter is dropped after a box went. -/
def QUIET : Nat := 1000

/-- How long an Enter stays dropped after an Enter that was dropped, and
after a `ctrl+g` that did nothing. -/
def HOLD : Nat := 300

/-- The box in front. -/
structure Box where
  id : Nat
  /-- The first frame that was made with it. -/
  drew : Option Nat
  /-- When a frame with it was first on the terminal. -/
  shown : Option Nat
  /-- `ctrl+g` asked the keyboard for it. -/
  held : Bool
  /-- Only `ctrl+g` gives it the keyboard. -/
  waits : Bool
  /-- The first of the frames made since, that all drew it as having the
  keyboard; none when the last frame made drew it as waiting. -/
  said : Option Nat
  /-- When a frame that drew it as having the keyboard was on the
  terminal; none while the terminal says that keys go to the prompt. -/
  gave : Option Nat
  deriving DecidableEq, Repr

/-- All that a key is judged by, in one place. -/
structure Ui where
  draft : List Nat
  /-- A list is open over the prompt. -/
  list : Bool
  box : Option Box
  /-- When the last key that did not go to a box was read. -/
  typed : Option Nat
  /-- Until when an Enter is dropped: a second after a box went that the
  terminal showed with the keyboard. -/
  guard : Option Nat
  deriving DecidableEq, Repr

inductive Key where
  | char (c : Nat)
  | erase
  | enter
  | down
  | esc
  /-- `ctrl+g` -/
  | toggle
  deriving DecidableEq, Repr

inductive Event where
  /-- A key, the earliest it can have come, and when it was read. -/
  | key (k : Key) (came read : Nat)
  /-- A pointer press on a row that opens a list. -/
  | press (read : Nat)
  /-- A box comes in front. -/
  | asks (id now : Nat)
  /-- The owner made frame `n` from this state. -/
  | made (n now : Nat)
  /-- The writer's word: frame `n` is on the terminal. -/
  | wrote (n now : Nat)
  /-- The terminal is ours again: it was lent, or the program was stopped
  and goes on. What it shows is not known to be a frame of ours, nor what
  was typed meanwhile. -/
  | back (now : Nat)
  /-- The program stood still, with the terminal its own. -/
  | stood (now : Nat)
  /-- The box is answered or gone. -/
  | gone (now : Nat)
  deriving DecidableEq, Repr

inductive Out where
  /-- The prompt, or the list over it. -/
  | prompt
  /-- The box takes the key as its answer. -/
  | box (id : Nat) (k : Key)
  | taken
  | given
  | nothing
  deriving DecidableEq, Repr

def past (last : Option Nat) (t : Nat) : Bool :=
  match last with
  | none => true
  | some a => decide (a + QUIET ≤ t)

/-- The box has had its quiet time at `t`. -/
def quiet (s : Ui) (b : Box) (t : Nat) : Bool :=
  match b.shown with
  | none => false
  | some sh => decide (sh + QUIET ≤ t) && past s.typed t

/-- A frame made at `t` may draw the box as having the keyboard. -/
def ripe (s : Ui) (b : Box) (t : Nat) : Bool :=
  !s.list && (b.held || (!b.waits && s.draft.isEmpty && quiet s b t))

/-- The key came after a frame that drew the box as having the keyboard
was on the terminal. A key that may be older counts as older. -/
def has (b : Box) (came : Nat) : Bool :=
  match b.gave with
  | none => false
  | some g => decide (g ≤ came)

/-- The key came after the box's first frame was on the terminal. -/
def seen (b : Box) (came : Nat) : Bool :=
  match b.shown with
  | none => false
  | some sh => decide (sh ≤ came)

/-- An Enter that may be older than the end of the guard reaches nothing.
Every other key goes on. -/
def drops (s : Ui) (k : Key) (came : Nat) : Bool :=
  decide (k = .enter) && (match s.guard with
    | none => false
    | some g => decide (came < g))

/-- The guard, no earlier than `t`. -/
def raise (g : Option Nat) (t : Nat) : Option Nat :=
  some (match g with
    | none => t
    | some a => if a < t then t else a)

/-- The state after an Enter that was dropped: the guard holds for a
while from its reading, so an Enter that is held down stays dropped. -/
def bounced (s : Ui) (read : Nat) : Ui := { s with guard := raise s.guard (read + HOLD) }

/-- The state after a `ctrl+g` that did nothing: the Enter that follows
it is nobody's. -/
def early (s : Ui) (read : Nat) : Ui := { s with guard := raise s.guard (read + HOLD) }

/-- The terminal shows the box with the keyboard, or a frame that draws
it so is on its way. -/
def lit (b : Box) : Bool := b.gave.isSome || b.said.isSome

/-- The guard after the box in front went. -/
def went (s : Ui) (now : Nat) : Option Nat :=
  match s.box with
  | none => s.guard
  | some b => if lit b then some (now + QUIET) else s.guard

def count (s : Ui) (t : Nat) : Ui :=
  { s with typed := some (match s.typed with | none => t | some a => max a t) }

/-- The box keeps the keyboard through a key that went to the prompt only
if `ctrl+g` gave it, and never under a list. -/
def keeps (s : Ui) (b : Box) : Bool := b.held && !s.list

/-- The box after the prompt changed: a draft that holds something makes
it wait for `ctrl+g`; a list that opened takes the keyboard from it, and
so does any key that went to the prompt beside a box that came by itself. -/
def settled (s : Ui) (b : Box) : Box :=
  { b with
    waits := b.waits || !s.draft.isEmpty
    held := b.held && !s.list
    said := if keeps s b then b.said else none
    gave := if keeps s b then b.gave else none }

def settle (s : Ui) : Ui := { s with box := s.box.map (settled s) }

def edit : Key → Ui → Ui
  | .char c, s => { s with draft := s.draft ++ [c] }
  | .erase, s => { s with draft := s.draft.dropLast }
  | .enter, s => { s with draft := [] }
  | .down, s => { s with list := true }
  | .esc, s => { s with list := false }
  | .toggle, s => s

def fresh (s : Ui) (id : Nat) : Ui :=
  { s with box := some ⟨id, none, none, false, !s.draft.isEmpty, none, none⟩ }

/-- The box after frame `n` was made from this state. A frame that draws
it as waiting takes the keyboard from it. -/
def drawn (s : Ui) (b : Box) (n now : Nat) : Box :=
  { b with
    drew := match b.drew with
      | none => some n
      | some m => some m
    said := if ripe s b now then
        (match b.said with
          | none => some n
          | some m => some m)
      else none
    gave := if ripe s b now then b.gave else none }

/-- The box after the word that frame `n` is on the terminal. -/
def heard (b : Box) (n now : Nat) : Box :=
  { b with
    shown := match b.shown with
      | some sh => some sh
      | none => (match b.drew with
        | none => none
        | some m => if n < m then none else some now)
    gave := match b.gave with
      | some g => some g
      | none => (match b.said with
        | none => none
        | some m => if m ≤ n then some now else none) }

/-- The box starts again: nothing on the terminal is known to show it. -/
def again (b : Box) : Box := { b with drew := none, shown := none, said := none, gave := none }

/-- The box after the program stood still: one that `ctrl+g` gave the
keyboard keeps it; one that came by itself earns it again. -/
def returned (b : Box) : Box := if b.held then b else again b

/-- Where a key goes that is not dropped. -/
def route (s : Ui) (k : Key) (came read : Nat) : Ui × Out :=
  match s.box with
  | none => (settle (edit k (count s read)), .prompt)
  | some b =>
    if k = .toggle then
      if !seen b came then (early s read, .nothing)
      else if b.held || b.gave.isSome then
        (count { s with box := some { b with held := false, waits := true, said := none, gave := none } } read,
          .given)
      else
        (count { s with list := false, box := some { b with held := true, waits := true } } read,
          .taken)
    else if has b came then (s, .box b.id k)
    else (settle (edit k (count s read)), .prompt)

/-- Where an event goes, and the state after it. -/
def step (s : Ui) : Event → Ui × Out
  | .key k came read => if drops s k came then (bounced s read, .nothing) else route s k came read
  | .press read => (settle { count s read with list := true }, .prompt)
  | .asks id now =>
    match s.box with
    | none => (fresh s id, .nothing)
    | some b =>
      if b.id = id then (s, .nothing) else (fresh { s with guard := went s now } id, .nothing)
  | .made n now => ({ s with box := s.box.map fun b => drawn s b n now }, .nothing)
  | .wrote n now => ({ s with box := s.box.map fun b => heard b n now }, .nothing)
  | .back now => ({ s with box := s.box.map again, guard := raise s.guard now }, .nothing)
  | .stood _ => ({ s with box := s.box.map returned }, .nothing)
  | .gone now => ({ s with box := none, guard := went s now }, .nothing)

/-- The events of a session, in the order of the one queue. -/
def run (s : Ui) : List Event → Ui × List Out
  | [] => (s, [])
  | e :: es => ((run (step s e).1 es).1, (step s e).2 :: (run (step s e).1 es).2)

/-- The frame that gave the box the keyboard, if one did. -/
def gaveOf (s : Ui) : Option Nat := s.box.bind (·.gave)

/-- The frames that drew the box as having the keyboard, if the last did. -/
def saidOf (s : Ui) : Option Nat := s.box.bind (·.said)

/-! ### The cases of a key, one equation each -/

theorem step_key_drop {s : Ui} {k : Key} {came read : Nat} (hd : drops s k came = true) :
    step s (.key k came read) = (bounced s read, .nothing) := by simp [step, hd]

theorem step_key_route {s : Ui} {k : Key} {came read : Nat} (hd : drops s k came = false) :
    step s (.key k came read) = route s k came read := by simp [step, hd]

theorem route_none {s : Ui} (hb : s.box = none) (k : Key) (came read : Nat) :
    route s k came read = (settle (edit k (count s read)), .prompt) := by simp [route, hb]

theorem route_early {s : Ui} {b : Box} {came : Nat} (hb : s.box = some b)
    (h1 : seen b came = false) (read : Nat) :
    route s .toggle came read = (early s read, .nothing) := by simp [route, hb, h1]

theorem route_back {s : Ui} {b : Box} {came : Nat} (hb : s.box = some b)
    (h1 : seen b came = true) (h2 : (b.held || b.gave.isSome) = true) (read : Nat) :
    route s .toggle came read =
      (count { s with box := some { b with held := false, waits := true, said := none, gave := none } } read,
        .given) := by
  simp [route, hb, h1, h2]

theorem route_take {s : Ui} {b : Box} {came : Nat} (hb : s.box = some b)
    (h1 : seen b came = true) (h2 : (b.held || b.gave.isSome) = false) (read : Nat) :
    route s .toggle came read =
      (count { s with list := false, box := some { b with held := true, waits := true } } read,
        .taken) := by
  simp [route, hb, h1, h2]

theorem route_box {s : Ui} {b : Box} {k : Key} {came : Nat} (hb : s.box = some b)
    (ht : k ≠ .toggle) (hh : has b came = true) (read : Nat) :
    route s k came read = (s, .box b.id k) := by simp [route, hb, ht, hh]

theorem route_prompt {s : Ui} {b : Box} {k : Key} {came : Nat} (hb : s.box = some b)
    (ht : k ≠ .toggle) (hh : has b came = false) (read : Nat) :
    route s k came read = (settle (edit k (count s read)), .prompt) := by
  simp [route, hb, ht, hh]

theorem raise_le (g : Option Nat) (t : Nat) : ∃ r, raise g t = some r ∧ t ≤ r := by
  cases g with
  | none => exact ⟨t, rfl, Nat.le_refl t⟩
  | some a =>
    by_cases h : a < t
    · exact ⟨t, by simp [raise, h], Nat.le_refl t⟩
    · exact ⟨a, by simp [raise, h], by omega⟩

theorem drops_enter {s : Ui} {r came : Nat} (hg : s.guard = some r) (hc : came < r) :
    drops s .enter came = true := by simp [drops, hg, hc]

theorem toggle_is_not_dropped (s : Ui) (came : Nat) : drops s .toggle came = false := by
  simp [drops]

/-! ### The laws -/

/-- A box is answered only by a key that came after a frame that drew it
as having the keyboard was on the terminal. The key is the one pressed,
and the prompt is as it was. -/
theorem box_seen_first {s s' : Ui} {k k' : Key} {came read id : Nat}
    (h : step s (.key k came read) = (s', .box id k')) :
    ∃ b g, s.box = some b ∧ b.id = id ∧ b.gave = some g ∧ g ≤ came ∧ s' = s ∧ k' = k := by
  cases hd : drops s k came with
  | true => rw [step_key_drop hd] at h; simp at h
  | false =>
    rw [step_key_route hd] at h
    cases hb : s.box with
    | none => rw [route_none hb] at h; simp at h
    | some b =>
      by_cases ht : k = .toggle
      · subst ht
        cases h1 : seen b came with
        | false => rw [route_early hb h1] at h; simp at h
        | true =>
          cases h2 : (b.held || b.gave.isSome) with
          | true => rw [route_back hb h1 h2] at h; simp at h
          | false => rw [route_take hb h1 h2] at h; simp at h
      · cases hh : has b came with
        | false => rw [route_prompt hb ht hh] at h; simp at h
        | true =>
          rw [route_box hb ht hh] at h
          simp only [Prod.mk.injEq, Out.box.injEq] at h
          unfold has at hh
          cases hg : b.gave with
          | none => simp [hg] at hh
          | some g =>
            simp only [hg, decide_eq_true_eq] at hh
            exact ⟨b, g, rfl, h.2.1, hg, hh, h.1.symm, h.2.2.symm⟩

/-- A key that may be older than the frame never answers, whatever else
holds: this is what a key read after a long wait is. -/
theorem older_never_answers {s : Ui} {b : Box} {g : Nat} {k : Key} {came read : Nat}
    (hb : s.box = some b) (hg : b.gave = some g) (ho : came < g) (id : Nat) (k' : Key) :
    (step s (.key k came read)).2 ≠ .box id k' := by
  intro h
  have h' : step s (.key k came read) = ((step s (.key k came read)).1, .box id k') := by
    rw [← h]
  obtain ⟨b', g', hb', _, hg', hle, _⟩ := box_seen_first h'
  rw [hb] at hb'
  cases hb'
  rw [hg] at hg'
  cases hg'
  omega

/-- For a second after a box went that the terminal showed with the
keyboard, or that a frame on its way drew so, an Enter that may be older
than that is dropped: a doubled Enter does not send the draft. -/
theorem enter_after_a_box_is_dropped {s : Ui} {b : Box} {now came : Nat} (hb : s.box = some b)
    (hs : b.gave.isSome = true ∨ b.said.isSome = true) (hc : came < now + QUIET) (read : Nat) :
    (step (step s (.gone now)).1 (.key .enter came read)).2 = .nothing := by
  rcases hs with hs | hs <;> simp [step, hb, went, lit, hs, drops, hc]

/-- An Enter that is held down stays dropped: each one that is dropped
holds the guard for a while from its reading. -/
theorem held_enter_stays_dropped {s : Ui} {came read came' : Nat}
    (hd : drops s .enter came = true) (hc : came' < read + HOLD) (read' : Nat) :
    (step (step s (.key .enter came read)).1 (.key .enter came' read')).2 = .nothing := by
  obtain ⟨r, hr, hle⟩ := raise_le s.guard (read + HOLD)
  have h2 : drops (bounced s read) .enter came' = true := drops_enter hr (by omega)
  simp [step_key_drop (read := read) hd, step_key_drop (read := read') h2]

/-- Only an Enter: every other key goes on, a letter to the prompt. -/
theorem only_enter_is_guarded (s : Ui) {k : Key} (hk : k ≠ .enter) (came : Nat) :
    drops s k came = false := by
  simp [drops, hk]

theorem edit_box (k : Key) (s : Ui) (read : Nat) : (edit k (count s read)).box = s.box := by
  cases k <;> rfl

theorem settle_gave (s : Ui) : gaveOf (settle s) = none ∨ gaveOf (settle s) = gaveOf s := by
  unfold settle gaveOf
  cases hb : s.box with
  | none => simp
  | some b =>
    by_cases hk : keeps s b = true
    · right; simp [settled, hk]
    · left; simp [settled, hk]

theorem prompt_gave (k : Key) (s : Ui) (read : Nat) :
    gaveOf (settle (edit k (count s read))) = none ∨
      gaveOf (settle (edit k (count s read))) = gaveOf s := by
  have h := settle_gave (edit k (count s read))
  have hb : gaveOf (edit k (count s read)) = gaveOf s := by simp [gaveOf, edit_box]
  rw [hb] at h
  exact h

theorem route_gave (s : Ui) (k : Key) (came read : Nat) :
    gaveOf (route s k came read).1 = none ∨ gaveOf (route s k came read).1 = gaveOf s := by
  cases hb : s.box with
  | none => rw [route_none hb]; exact prompt_gave k s read
  | some b =>
    by_cases ht : k = .toggle
    · subst ht
      cases h1 : seen b came with
      | false => rw [route_early hb h1]; right; simp [gaveOf, early]
      | true =>
        cases h2 : (b.held || b.gave.isSome) with
        | true => rw [route_back hb h1 h2]; left; simp [gaveOf, count]
        | false => rw [route_take hb h1 h2]; right; simp [gaveOf, count, hb]
    · cases hh : has b came with
      | true => rw [route_box hb ht hh]; right; rfl
      | false => rw [route_prompt hb ht hh]; exact prompt_gave k s read

/-- Only the word that a frame is on the terminal gives: after any other
event the box has the keyboard from the frame it had it from, or not at
all. Time gives nothing, a key gives nothing, and making a frame gives
nothing. -/
theorem only_a_word_gives (s : Ui) (e : Event) (he : ∀ n now, e ≠ .wrote n now) :
    gaveOf (step s e).1 = none ∨ gaveOf (step s e).1 = gaveOf s := by
  cases e with
  | wrote n now => exact absurd rfl (he n now)
  | gone now => left; simp [step, gaveOf]
  | back now => left; cases hb : s.box <;> simp [step, gaveOf, hb, again]
  | stood now =>
    cases hb : s.box with
    | none => left; simp [step, gaveOf, hb]
    | some b =>
      cases hh : b.held with
      | true => right; simp [step, gaveOf, hb, returned, hh]
      | false => left; simp [step, gaveOf, hb, returned, again, hh]
  | made n now =>
    cases hb : s.box with
    | none => left; simp [step, gaveOf, hb]
    | some b =>
      by_cases hr : ripe s b now = true
      · right; simp [step, gaveOf, hb, drawn, hr]
      · left; simp [step, gaveOf, hb, drawn, hr]
  | asks id now =>
    cases hb : s.box with
    | none => left; simp [step, hb, fresh, gaveOf]
    | some b =>
      by_cases hi : b.id = id
      · right; simp [step, hb, hi]
      · left; simp [step, hb, hi, fresh, gaveOf]
  | press read =>
    have h := settle_gave { count s read with list := true }
    have hb : gaveOf { count s read with list := true } = gaveOf s := by simp [gaveOf, count]
    rw [hb] at h
    simpa [step] using h
  | key k came read =>
    cases hd : drops s k came with
    | true => right; simp [step_key_drop (read := read) hd, gaveOf, bounced]
    | false => rw [step_key_route hd]; exact route_gave s k came read

/-- The word gives only what its frame drew: the frame is one of those
that drew the box as having the keyboard, with none since that did not. -/
theorem word_gives_what_was_drawn {s : Ui} {b : Box} {n now g : Nat} (hb : s.box = some b)
    (hn : b.gave = none) (h : gaveOf (step s (.wrote n now)).1 = some g) :
    g = now ∧ ∃ m, b.said = some m ∧ m ≤ n := by
  simp only [step, gaveOf, hb, Option.map_some, Option.bind_some, heard, hn] at h
  cases hs : b.said with
  | none => simp [hs] at h
  | some m =>
    simp only [hs] at h
    by_cases hm : m ≤ n
    · simp only [hm, ite_true, Option.some.injEq] at h
      exact ⟨h.symm, m, rfl, hm⟩
    · simp [hm] at h

/-- The word of a frame that did not draw the box as having the keyboard
gives nothing, however ripe the box is when the word comes. -/
theorem stale_word_gives_nothing {s : Ui} {b : Box} (hb : s.box = some b) (hg : b.gave = none)
    (hsd : b.said = none) (n now : Nat) : gaveOf (step s (.wrote n now)).1 = none := by
  simp [step, gaveOf, hb, heard, hg, hsd]

/-- A frame draws the box as having the keyboard only when it may: no
list is open, and `ctrl+g` asked for it or its quiet time has passed over
an empty prompt. -/
theorem said_when_ripe {s : Ui} {b : Box} {n now m : Nat} (hb : s.box = some b)
    (h : saidOf (step s (.made n now)).1 = some m) : ripe s b now = true := by
  simp only [step, saidOf, hb, Option.map_some, Option.bind_some, drawn] at h
  by_cases hr : ripe s b now = true
  · exact hr
  · simp [hr] at h

/-- By itself only after its quiet time: a second on the terminal, and a
second after the last key that went to the prompt. -/
theorem ripe_is_quiet {s : Ui} {b : Box} {t : Nat} (h : ripe s b t = true) :
    b.held = true ∨ ∃ sh, b.shown = some sh ∧ sh + QUIET ≤ t ∧ past s.typed t = true := by
  simp only [ripe, Bool.and_eq_true, Bool.or_eq_true] at h
  rcases h.2 with h | h
  · exact Or.inl h
  · right
    have hq := h.2
    unfold quiet at hq
    cases hs : b.shown with
    | none => simp [hs] at hq
    | some sh =>
      simp only [hs, Bool.and_eq_true, decide_eq_true_eq] at hq
      exact ⟨sh, rfl, hq.1, hq.2⟩

/-- What every reachable state keeps: a box that has the keyboard, or
that the last frame drew so, has no list over it, and either `ctrl+g`
gave it or the prompt is empty and was since the box came. -/
def Sound (s : Ui) : Prop :=
  ∀ b, s.box = some b → (b.gave.isSome = true ∨ b.said.isSome = true) →
    s.list = false ∧ (b.held = true ∨ (b.waits = false ∧ s.draft = []))

theorem sound_settle (s : Ui) : Sound (settle s) := by
  intro b hb hg
  have hl : (settle s).list = s.list := rfl
  have hd : (settle s).draft = s.draft := rfl
  rw [hl, hd]
  simp only [settle, Option.map_eq_some_iff] at hb
  obtain ⟨b0, _, hb0⟩ := hb
  subst hb0
  by_cases hk : keeps s b0 = true
  · have hc := hk
    simp only [keeps, Bool.and_eq_true, Bool.not_eq_true'] at hc
    exact ⟨hc.2, Or.inl (by simp [settled, hc.1, hc.2])⟩
  · simp [settled, hk] at hg

theorem sound_route {s : Ui} (hs : Sound s) (k : Key) (came read : Nat) :
    Sound (route s k came read).1 := by
  cases hb : s.box with
  | none => rw [route_none hb]; exact sound_settle _
  | some b0 =>
    by_cases ht : k = .toggle
    · subst ht
      cases h1 : seen b0 came with
      | false => rw [route_early hb h1]; exact fun b hb2 hg => hs b hb2 hg
      | true =>
        cases h2 : (b0.held || b0.gave.isSome) with
        | true =>
          rw [route_back hb h1 h2]
          intro b hb' hg
          simp only [count, Option.some.injEq] at hb'
          subst hb'
          simp at hg
        | false =>
          rw [route_take hb h1 h2]
          intro b hb' _
          simp only [count, Option.some.injEq] at hb'
          subst hb'
          exact ⟨rfl, Or.inl rfl⟩
    · cases hh : has b0 came with
      | true => rw [route_box hb ht hh]; exact hs
      | false => rw [route_prompt hb ht hh]; exact sound_settle _

/-- Every step keeps it. -/
theorem sound_step {s : Ui} (hs : Sound s) (e : Event) : Sound (step s e).1 := by
  cases e with
  | gone now => intro b hb; simp [step] at hb
  | press read => exact sound_settle _
  | back now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, _, hbe⟩ := hb
    subst hbe
    simp [again] at hg
  | stood now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, hb0, hbe⟩ := hb
    subst hbe
    have hl : (step s (.stood now)).1.list = s.list := rfl
    have hd : (step s (.stood now)).1.draft = s.draft := rfl
    rw [hl, hd]
    cases hh : b0.held with
    | true => simpa [returned, hh] using hs b0 hb0 (by simpa [returned, hh] using hg)
    | false => simp [returned, again, hh] at hg
  | asks id now =>
    cases hb : s.box with
    | none =>
      intro b hb' hg
      simp [step, hb, fresh] at hb'
      subst hb'
      simp at hg
    | some b0 =>
      by_cases hi : b0.id = id
      · have he : step s (.asks id now) = (s, .nothing) := by simp [step, hb, hi]
        rw [he]; exact hs
      · intro b hb' hg
        simp [step, hb, hi, fresh] at hb'
        subst hb'
        simp at hg
  | made n now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, hb0, hbe⟩ := hb
    subst hbe
    have hl : (step s (.made n now)).1.list = s.list := rfl
    have hd : (step s (.made n now)).1.draft = s.draft := rfl
    rw [hl, hd]
    by_cases hr : ripe s b0 now = true
    · have hr' := hr
      simp only [ripe, Bool.and_eq_true, Bool.not_eq_true', Bool.or_eq_true,
        List.isEmpty_iff] at hr'
      refine ⟨hr'.1, ?_⟩
      rcases hr'.2 with h | h
      · exact Or.inl (by simpa [drawn] using h)
      · exact Or.inr ⟨by simpa [drawn] using h.1.1, h.1.2⟩
    · simp [drawn, hr] at hg
  | wrote n now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, hb0, hbe⟩ := hb
    subst hbe
    have hl : (step s (.wrote n now)).1.list = s.list := rfl
    have hd : (step s (.wrote n now)).1.draft = s.draft := rfl
    rw [hl, hd]
    have hg' : b0.gave.isSome = true ∨ b0.said.isSome = true := by
      cases hgv : b0.gave with
      | some g => simp
      | none =>
        cases hsd : b0.said with
        | some m => simp
        | none => simp [heard, hgv, hsd] at hg
    simpa [heard] using hs b0 hb0 hg'
  | key k came read =>
    cases hd : drops s k came with
    | true => rw [step_key_drop hd]; exact fun b hb2 hg => hs b hb2 hg
    | false => rw [step_key_route hd]; exact sound_route hs k came read

theorem sound_run {s : Ui} (hs : Sound s) (es : List Event) : Sound (run s es).1 := by
  induction es generalizing s with
  | nil => simpa [run] using hs
  | cons e es ih => simpa [run] using ih (sound_step hs e)

/-- A box never takes a key over a list, nor over a draft unless `ctrl+g`
gave it the keyboard. -/
theorem box_leaves_a_draft {s s' : Ui} (hs : Sound s) {k k' : Key} {came read id : Nat}
    (h : step s (.key k came read) = (s', .box id k')) :
    s.list = false ∧ ∃ b, s.box = some b ∧ (b.held = true ∨ s.draft = []) := by
  obtain ⟨b, g, hb, _, hg, _⟩ := box_seen_first h
  obtain ⟨hl, hd⟩ := hs b hb (Or.inl (by simp [hg]))
  exact ⟨hl, b, hb, hd.imp (fun h => h) (·.2)⟩

/-- What every reachable state keeps as well: a box that the terminal
shows with the keyboard is drawn so by the last frame that was made. -/
def Drawn (s : Ui) : Prop :=
  ∀ b, s.box = some b → b.gave.isSome = true → b.said.isSome = true

theorem drawn_settle {s : Ui} (h : Drawn s) : Drawn (settle s) := by
  intro b hb hg
  simp only [settle, Option.map_eq_some_iff] at hb
  obtain ⟨b0, hb0, hbe⟩ := hb
  subst hbe
  by_cases hk : keeps s b0 = true
  · have h0 := h b0 hb0 (by simpa [settled, hk] using hg)
    simpa [settled, hk] using h0
  · simp [settled, hk] at hg

theorem drawn_route {s : Ui} (h : Drawn s) (k : Key) (came read : Nat) :
    Drawn (route s k came read).1 := by
  cases hb : s.box with
  | none =>
    rw [route_none hb]
    exact drawn_settle (fun b hb' => h b (by rw [edit_box] at hb'; exact hb'))
  | some b0 =>
    by_cases ht : k = .toggle
    · subst ht
      cases h1 : seen b0 came with
      | false => rw [route_early hb h1]; exact fun b hb2 hg => h b hb2 hg
      | true =>
        cases h2 : (b0.held || b0.gave.isSome) with
        | true =>
          rw [route_back hb h1 h2]
          intro b hb' hg
          simp only [count, Option.some.injEq] at hb'
          subst hb'
          simp at hg
        | false =>
          rw [route_take hb h1 h2]
          intro b hb' hg
          simp only [count, Option.some.injEq] at hb'
          subst hb'
          simp only [Bool.or_eq_false_iff] at h2
          simp [h2.2] at hg
    · cases hh : has b0 came with
      | true => rw [route_box hb ht hh]; exact h
      | false =>
        rw [route_prompt hb ht hh]
        exact drawn_settle (fun b hb' => h b (by rw [edit_box] at hb'; exact hb'))

/-- Every step keeps it: a frame that draws the box as waiting takes the
keyboard, and nothing else takes what a frame says without taking the
keyboard too. -/
theorem drawn_step {s : Ui} (h : Drawn s) (e : Event) : Drawn (step s e).1 := by
  cases e with
  | gone now => intro b hb; simp [step] at hb
  | press read => exact drawn_settle (fun b hb => h b hb)
  | back now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, _, hbe⟩ := hb
    subst hbe
    simp [again] at hg
  | stood now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, hb0, hbe⟩ := hb
    subst hbe
    cases hh : b0.held with
    | true => simpa [returned, hh] using h b0 hb0 (by simpa [returned, hh] using hg)
    | false => simp [returned, again, hh] at hg
  | asks id now =>
    cases hb : s.box with
    | none =>
      intro b hb' hg
      simp [step, hb, fresh] at hb'
      subst hb'
      simp at hg
    | some b0 =>
      by_cases hi : b0.id = id
      · have he : step s (.asks id now) = (s, .nothing) := by simp [step, hb, hi]
        rw [he]; exact h
      · intro b hb' hg
        simp [step, hb, hi, fresh] at hb'
        subst hb'
        simp at hg
  | made n now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, _, hbe⟩ := hb
    subst hbe
    by_cases hr : ripe s b0 now = true
    · cases hsd : b0.said <;> simp [drawn, hr, hsd]
    · simp [drawn, hr] at hg
  | wrote n now =>
    intro b hb hg
    simp only [step, Option.map_eq_some_iff] at hb
    obtain ⟨b0, hb0, hbe⟩ := hb
    subst hbe
    cases hgv : b0.gave with
    | some g => simpa [heard] using h b0 hb0 (by simp [hgv])
    | none =>
      cases hsd : b0.said with
      | some m => simp [heard, hsd]
      | none => simp [heard, hgv, hsd] at hg
  | key k came read =>
    cases hd : drops s k came with
    | true => rw [step_key_drop hd]; exact fun b hb2 hg => h b hb2 hg
    | false => rw [step_key_route hd]; exact drawn_route h k came read

theorem drawn_run {s : Ui} (h : Drawn s) (es : List Event) : Drawn (run s es).1 := by
  induction es generalizing s with
  | nil => simpa [run] using h
  | cons e es ih => simpa [run] using ih (drawn_step h e)

/-- A question that answers a key is drawn as having the keyboard by the
last frame that was made, and so by the frame on the terminal and every
frame since. -/
theorem answer_is_drawn {s s' : Ui} (hd : Drawn s) {k k' : Key} {came read id : Nat}
    (h : step s (.key k came read) = (s', .box id k')) :
    ∃ b m, s.box = some b ∧ b.id = id ∧ b.said = some m := by
  obtain ⟨b, g, hb, hi, hg, _⟩ := box_seen_first h
  have hs := hd b hb (by simp [hg])
  cases hsd : b.said with
  | none => simp [hsd] at hs
  | some m => exact ⟨b, m, hb, hi, hsd⟩

/-- A list that a press opens takes the keyboard from the box in the step
that opens it. -/
theorem list_takes_the_keyboard (s : Ui) (read : Nat) :
    (step s (.press read)).1.list = true ∧ gaveOf (step s (.press read)).1 = none ∧
      saidOf (step s (.press read)).1 = none := by
  refine ⟨by simp [step, settle, count], ?_, ?_⟩
  · simp only [step, settle, count, gaveOf]
    cases s.box <;> simp [settled, keeps]
  · simp only [step, settle, count, saidOf]
    cases s.box <;> simp [settled, keeps]

/-- And so does a list that a key opens. -/
theorem down_takes_the_keyboard {s : Ui} {came read : Nat}
    (h : (step s (.key .down came read)).2 = .prompt) :
    (step s (.key .down came read)).1.list = true ∧
      gaveOf (step s (.key .down came read)).1 = none ∧
      saidOf (step s (.key .down came read)).1 = none := by
  have ht : Key.down ≠ .toggle := by simp
  have hd : drops s .down came = false := only_enter_is_guarded s (by simp) came
  rw [step_key_route hd] at h ⊢
  cases hb : s.box with
  | none =>
    rw [route_none hb]
    refine ⟨by simp [settle, edit, count], ?_, ?_⟩
    · simp [gaveOf, settle, edit, count, hb]
    · simp [saidOf, settle, edit, count, hb]
  | some b =>
    cases hp : has b came with
    | true => rw [route_box hb ht hp] at h; simp at h
    | false =>
      rw [route_prompt hb ht hp]
      refine ⟨by simp [settle, edit, count], ?_, ?_⟩
      · simp [gaveOf, settle, edit, count, hb, settled, keeps]
      · simp [saidOf, settle, edit, count, hb, settled, keeps]

/-- A key that goes to the prompt beside a box that `ctrl+g` did not ask
for takes the keyboard back: the quiet time starts again. -/
theorem prompt_takes_back {s : Ui} {b : Box} {k : Key} {came read : Nat} (hb : s.box = some b)
    (hh : b.held = false) (hk : k ≠ .toggle)
    (h : (step s (.key k came read)).2 = .prompt) :
    gaveOf (step s (.key k came read)).1 = none ∧
      saidOf (step s (.key k came read)).1 = none := by
  cases hd : drops s k came with
  | true => rw [step_key_drop hd] at h; simp at h
  | false =>
    rw [step_key_route hd] at h ⊢
    cases hp : has b came with
    | true => rw [route_box hb hk hp] at h; simp at h
    | false =>
      rw [route_prompt hb hk hp]
      have hbx : (edit k (count s read)).box = some b := by rw [edit_box, hb]
      constructor
      · simp [gaveOf, settle, hbx, settled, keeps, hh]
      · simp [saidOf, settle, hbx, settled, keeps, hh]

/-- The box waits for `ctrl+g` and does not have the keyboard. -/
def Locked (s : Ui) : Prop :=
  ∃ b, s.box = some b ∧ b.waits = true ∧ b.held = false ∧ b.gave = none ∧ b.said = none

/-- An event that is neither `ctrl+g` nor the coming or going of a box. -/
def plain : Event → Bool
  | .key k _ _ => k != .toggle
  | .press _ => true
  | .made _ _ => true
  | .wrote _ _ => true
  | _ => false

/-- Once the box waits for `ctrl+g`, no pause in typing and no frame
gives it the keyboard: every other key and press goes to the prompt or
is dropped, and the box still waits. -/
theorem waits_sticks {s : Ui} (hl : Locked s) {e : Event} (hp : plain e = true) :
    Locked (step s e).1 ∧ ∀ id k, (step s e).2 ≠ .box id k := by
  obtain ⟨b, hb, hw, hh, hg, hsd⟩ := hl
  cases e with
  | key k came read =>
    have ht : k ≠ .toggle := by simpa [plain] using hp
    have hn : has b came = false := by simp [has, hg]
    cases hd : drops s k came with
    | true => rw [step_key_drop hd]; exact ⟨⟨b, hb, hw, hh, hg, hsd⟩, by simp⟩
    | false =>
      rw [step_key_route hd, route_prompt hb ht hn]
      have hbx : (edit k (count s read)).box = some b := by rw [edit_box, hb]
      refine ⟨⟨settled (edit k (count s read)) b, ?_, ?_, ?_, ?_, ?_⟩, by simp⟩
      · simp [settle, hbx]
      · simp [settled, hw]
      · simp [settled, hh]
      · simp [settled, hg]
      · simp [settled, hsd]
  | press read =>
    refine ⟨⟨settled { count s read with list := true } b, ?_, ?_, ?_, ?_, ?_⟩, by simp [step]⟩
    · simp [step, settle, count, hb]
    · simp [settled, hw]
    · simp [settled, hh]
    · simp [settled, hg]
    · simp [settled, hsd]
  | made n now =>
    have hr : ripe s b now = false := by simp [ripe, hw, hh]
    refine ⟨⟨drawn s b n now, by simp [step, hb], ?_, ?_, ?_, ?_⟩, by simp [step]⟩
    · simp [drawn, hw]
    · simp [drawn, hh]
    · simp [drawn, hg]
    · simp [drawn, hr]
  | wrote n now =>
    refine ⟨⟨heard b n now, by simp [step, hb], ?_, ?_, ?_, ?_⟩, by simp [step]⟩
    · simp [heard, hw]
    · simp [heard, hh]
    · simp [heard, hg, hsd]
    · simp [heard, hsd]
  | asks id now => simp [plain] at hp
  | back now => simp [plain] at hp
  | stood now => simp [plain] at hp
  | gone now => simp [plain] at hp

/-- A letter that went to the prompt beside a box that `ctrl+g` did not
ask for leaves the box waiting for `ctrl+g`. -/
theorem typed_text_locks {s : Ui} {c came read : Nat} {b : Box} (hb : s.box = some b)
    (hh : b.held = false) (h : (step s (.key (.char c) came read)).2 = .prompt) :
    Locked (step s (.key (.char c) came read)).1 := by
  have ht : Key.char c ≠ .toggle := by simp
  have hd : drops s (.char c) came = false := only_enter_is_guarded s (by simp) came
  rw [step_key_route hd] at h ⊢
  cases hp : has b came with
  | true => rw [route_box hb ht hp] at h; simp at h
  | false =>
    rw [route_prompt hb ht hp]
    refine ⟨settled (edit (.char c) (count s read)) b, ?_, ?_, ?_, ?_, ?_⟩
    · simp [settle, edit, count, hb]
    · simp [settled, edit, count]
    · simp [settled, hh]
    · simp [settled, keeps, hh]
    · simp [settled, keeps, hh]

/-- A box that comes over a draft waits for `ctrl+g` from the start. -/
theorem asked_over_a_draft_waits {s : Ui} {id now : Nat} (hb : s.box = none) (hd : s.draft ≠ []) :
    Locked (step s (.asks id now)).1 := by
  refine ⟨⟨id, none, none, false, true, none, none⟩, ?_, rfl, rfl, rfl, rfl⟩
  simp [step, hb, fresh, hd]

/-- The next box starts again: it has nothing of the one before it. -/
theorem next_box_starts_again {s : Ui} {b : Box} {id now : Nat} (hb : s.box = some b)
    (hi : b.id ≠ id) :
    (step s (.asks id now)).1.box = some ⟨id, none, none, false, !s.draft.isEmpty, none, none⟩ := by
  simp [step, hb, hi, fresh]

/-- `ctrl+g` that came after the box's first frame asks the keyboard for
it; a frame made after it draws that, and every key that comes after that
frame is on the terminal is the box's. -/
theorem ctrl_g_gives {s : Ui} {b : Box} {sh came read n n' made wrote later read' : Nat}
    {k : Key} (hgd : s.guard = none) (hb : s.box = some b) (hh : b.held = false)
    (hg : b.gave = none) (hsd : b.said = none) (hs : b.shown = some sh) (hp : sh ≤ came)
    (hn : n ≤ n') (hl : wrote ≤ later) (hk : k ≠ .toggle) :
    (step s (.key .toggle came read)).2 = .taken ∧
    (step (step (step (step s (.key .toggle came read)).1 (.made n made)).1
      (.wrote n' wrote)).1 (.key k later read')).2 = .box b.id k := by
  have h1 : seen b came = true := by simp [seen, hs, hp]
  have h2 : (b.held || b.gave.isSome) = false := by simp [hh, hg]
  rw [step_key_route (toggle_is_not_dropped s came), route_take hb h1 h2]
  refine ⟨rfl, ?_⟩
  simp [step, route, drops, hgd, count, ripe, drawn, heard, has, hg, hsd, hk, hl, hn]

/-- A second `ctrl+g` gives the keyboard back, and the box waits. -/
theorem ctrl_g_gives_back {s : Ui} {b : Box} {came read : Nat} (hb : s.box = some b)
    (hp : seen b came = true) (hh : (b.held || b.gave.isSome) = true) :
    (step s (.key .toggle came read)).2 = .given ∧ Locked (step s (.key .toggle came read)).1 := by
  rw [step_key_route (toggle_is_not_dropped s came), route_back hb hp hh]
  exact ⟨rfl, { b with held := false, waits := true, said := none, gave := none },
    by simp [count], rfl, rfl, rfl, rfl⟩

/-- `ctrl+g` takes the keyboard or gives it back only if it came after the
box's first frame was on the terminal. -/
theorem ctrl_g_was_seen {s : Ui} {came read : Nat}
    (h : (step s (.key .toggle came read)).2 = .taken ∨
      (step s (.key .toggle came read)).2 = .given) :
    ∃ b sh, s.box = some b ∧ b.shown = some sh ∧ sh ≤ came := by
  rw [step_key_route (toggle_is_not_dropped s came)] at h
  cases hb : s.box with
  | none => rw [route_none hb] at h; simp at h
  | some b =>
    cases h1 : seen b came with
    | false => rw [route_early hb h1] at h; simp at h
    | true =>
      unfold seen at h1
      cases hs : b.shown with
      | none => simp [hs] at h1
      | some sh =>
        simp only [hs, decide_eq_true_eq] at h1
        exact ⟨b, sh, rfl, hs, h1⟩

/-- A `ctrl+g` that may be older than the box's first frame on the
terminal gives nothing and counts as no key: the state is as it was but
for the guard. -/
theorem old_ctrl_g_gives_nothing {s : Ui} {b : Box} {came read : Nat} (hb : s.box = some b)
    (hp : seen b came = false) : step s (.key .toggle came read) = (early s read, .nothing) := by
  simp [step, drops, route, hb, hp]

/-- And the Enter that follows it is nobody's. -/
theorem enter_after_an_old_ctrl_g_is_dropped {s : Ui} {b : Box} {came read came' : Nat}
    (hb : s.box = some b) (hp : seen b came = false) (hc : came' < read + HOLD) (read' : Nat) :
    (step (step s (.key .toggle came read)).1 (.key .enter came' read')).2 = .nothing := by
  obtain ⟨r, hr, hle⟩ := raise_le s.guard (read + HOLD)
  have h2 : drops (early s read) .enter came' = true := drops_enter hr (by omega)
  simp [old_ctrl_g_gives_nothing hb hp, step_key_drop (read := read') h2]

/-- When the terminal is ours again after it was lent, or after a stop
and a continue, every box starts again from a new first frame. One that
`ctrl+g` gave the keyboard keeps that word, and no more. -/
theorem back_starts_again {s : Ui} {b : Box} (hb : s.box = some b) (now : Nat) :
    (step s (.back now)).1.box = some { b with drew := none, shown := none, said := none, gave := none } := by
  simp [step, hb, again]

/-- So no key answers a box before a new frame of it is on the terminal:
a key that lay unread from before the return does not. -/
theorem unread_key_answers_nothing_after_the_return (s : Ui) (now : Nat) (k : Key)
    (came read id : Nat) (k' : Key) :
    (step (step s (.back now)).1 (.key k came read)).2 ≠ .box id k' := by
  intro h
  have h' : step (step s (.back now)).1 (.key k came read) =
      ((step (step s (.back now)).1 (.key k came read)).1, .box id k') := by rw [← h]
  obtain ⟨b, g, hb, _, hg, _⟩ := box_seen_first h'
  simp only [step, Option.map_eq_some_iff] at hb
  obtain ⟨b0, _, hbe⟩ := hb
  subst hbe
  simp [again] at hg

/-- And an Enter that may be older than the return is dropped. -/
theorem enter_older_than_the_return_is_dropped (s : Ui) {now came : Nat} (hc : came < now)
    (read : Nat) : (step (step s (.back now)).1 (.key .enter came read)).2 = .nothing := by
  obtain ⟨r, hr, hle⟩ := raise_le s.guard now
  have h2 : drops (step s (.back now)).1 .enter came = true := drops_enter hr (by omega)
  simp [step_key_drop (read := read) h2]

/-- After the program stood still a box that came by itself earns the
keyboard again, by a new first frame and its second. -/
theorem stood_starts_again {s : Ui} {b : Box} (hb : s.box = some b) (hh : b.held = false)
    (now : Nat) :
    (step s (.stood now)).1.box = some { b with drew := none, shown := none, said := none, gave := none } := by
  simp [step, hb, returned, again, hh]

/-- One that `ctrl+g` gave the keyboard keeps it. -/
theorem stood_keeps_what_ctrl_g_gave {s : Ui} {b : Box} (hb : s.box = some b) (hh : b.held = true)
    (now : Nat) : (step s (.stood now)).1.box = some b := by
  simp [step, hb, returned, hh]

/-- A session is its events in order: running one list after another is
running them joined. With `step` a function, a recording of the queue
gives the same session again. -/
theorem run_append (s : Ui) (es fs : List Event) :
    run s (es ++ fs) = ((run (run s es).1 fs).1, (run s es).2 ++ (run (run s es).1 fs).2) := by
  induction es generalizing s with
  | nil => simp [run]
  | cons e es ih => simp [run, ih]

/-! ## 2. When a state changes by time alone -/

/-- The time from which a frame may draw the box as having the keyboard
if nothing comes; none when no time changes what a frame draws. -/
def due (s : Ui) : Option Nat :=
  match s.box with
  | none => none
  | some b =>
    if b.gave.isSome || b.said.isSome || b.held || b.waits || !s.draft.isEmpty || s.list then none
    else match b.shown with
      | none => none
      | some sh => some (match s.typed with
        | none => sh + QUIET
        | some a => max (sh + QUIET) (a + QUIET))

/-- Before the time that is due no frame draws the box as having the
keyboard. -/
theorem still_before_due {s : Ui} {b : Box} {d t : Nat} (hb : s.box = some b)
    (hd : due s = some d) (ht : t < d) : ripe s b t = false := by
  cases hr : ripe s b t with
  | false => rfl
  | true =>
    exfalso
    unfold due at hd
    simp only [hb] at hd
    by_cases hc : (b.gave.isSome || b.said.isSome || b.held || b.waits || !s.draft.isEmpty
        || s.list) = true
    · simp [hc] at hd
    · simp only [hc, Bool.false_eq_true, ite_false] at hd
      simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at hc
      have hheld : b.held = false := hc.1.1.1.2
      rcases ripe_is_quiet hr with h | ⟨sh, hsh, hle, hp⟩
      · rw [hheld] at h; cases h
      · simp only [hsh, Option.some.injEq] at hd
        cases hty : s.typed with
        | none => simp only [hty] at hd; omega
        | some a =>
          simp only [hty] at hd
          simp only [hty, past, decide_eq_true_eq] at hp
          omega

/-- From the time that is due one may. -/
theorem ripe_at_due {s : Ui} {b : Box} {d t : Nat} (hb : s.box = some b)
    (hd : due s = some d) (ht : d ≤ t) : ripe s b t = true := by
  unfold due at hd
  simp only [hb] at hd
  by_cases hc : (b.gave.isSome || b.said.isSome || b.held || b.waits || !s.draft.isEmpty
      || s.list) = true
  · simp [hc] at hd
  · simp only [hc, Bool.false_eq_true, ite_false] at hd
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at hc
    obtain ⟨⟨⟨_, hw⟩, hdr⟩, hl⟩ := hc
    have hdr' : s.draft.isEmpty = true := by simpa using hdr
    cases hsh : b.shown with
    | none => simp [hsh] at hd
    | some sh =>
      simp only [hsh, Option.some.injEq] at hd
      have hq : quiet s b t = true := by
        cases hty : s.typed with
        | none =>
          simp only [hty] at hd
          have h1 : decide (sh + QUIET ≤ t) = true := decide_eq_true (by omega)
          simp [quiet, hsh, past, hty, h1]
        | some a =>
          simp only [hty] at hd
          have h1 : decide (sh + QUIET ≤ t) = true := decide_eq_true (by omega)
          have h2 : decide (a + QUIET ≤ t) = true := decide_eq_true (by omega)
          simp [quiet, hsh, past, hty, h1, h2]
      simp [ripe, hl, hw, hdr', hq]

/-- With nothing due, no time changes what a frame may draw: the loop may
sleep with no timer. -/
theorem nothing_due_nothing_changes {s : Ui} {b : Box} (hb : s.box = some b)
    (hg : b.gave = none) (hsd : b.said = none) (hd : due s = none) (t t' : Nat) :
    ripe s b t = ripe s b t' := by
  unfold due at hd
  simp only [hb, hg, hsd, Option.isSome_none, Bool.false_or] at hd
  by_cases hc : (b.held || b.waits || !s.draft.isEmpty || s.list) = true
  · simp only [Bool.or_eq_true, Bool.not_eq_true'] at hc
    rcases hc with ((hc | hc) | hc) | hc
    · simp [ripe, hc]
    · simp [ripe, hc]
    · simp [ripe, hc]
    · simp [ripe, hc]
  · simp only [hc, Bool.false_eq_true, ite_false] at hd
    cases hsh : b.shown with
    | none => simp [ripe, quiet, hsh]
    | some sh => simp [hsh] at hd

/-- A box alone over an empty prompt has a timer once its first frame is
on the terminal. -/
theorem alone_has_a_timer {s : Ui} {b : Box} {sh : Nat} (hb : s.box = some b)
    (hs : b.shown = some sh) (hg : b.gave = none) (hsd : b.said = none) (hh : b.held = false)
    (hw : b.waits = false) (hd : s.draft = []) (hl : s.list = false) :
    ∃ d, due s = some d ∧ sh + QUIET ≤ d := by
  cases hty : s.typed with
  | none => exact ⟨sh + QUIET, by simp [due, hb, hs, hg, hsd, hh, hw, hd, hl, hty], Nat.le_refl _⟩
  | some a =>
    exact ⟨max (sh + QUIET) (a + QUIET), by simp [due, hb, hs, hg, hsd, hh, hw, hd, hl, hty],
      Nat.le_max_left _ _⟩

/-- A box that waits for `ctrl+g` has no timer. -/
theorem locked_has_no_timer {s : Ui} (hl : Locked s) : due s = none := by
  obtain ⟨b, hb, hw, _⟩ := hl
  simp [due, hb, hw]

/-- Without a box nothing is due. -/
theorem rest_has_no_timer {s : Ui} (hb : s.box = none) : due s = none := by
  simp [due, hb]

/-! ## Instances -/

def idle : Ui := { draft := [], list := false, box := none, typed := none, guard := none }

/-- A box that came, with its first frame on the terminal at 0. -/
def asked : List Event := [.asks 1 0, .made 1 0, .wrote 1 0]

/-- A box that came by itself is answered by a key that came after the
frame that says so is on the terminal, and that frame is not made before
its quiet second. -/
example : (run idle (asked ++ [.made 2 1000, .wrote 2 1000, .key (.char 121) 1000 1001])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .box 1 (.char 121)] := by decide
example : (run idle (asked ++ [.made 2 500, .wrote 2 500, .key (.char 121) 600 600])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
/-- Time alone gives nothing: with no frame that says so the key is the prompt's. -/
example : (run idle (asked ++ [.key (.char 121) 2000 2000])).2
    = [.nothing, .nothing, .nothing, .prompt] := by decide
/-- A key that may be older than the frame is the prompt's. -/
example : (run idle (asked ++ [.made 2 1500, .wrote 2 1500, .key (.char 121) 1400 1600])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
/-- The word of a frame gives what the frame drew, not what holds when the
word comes: a frame made at 900 drew the box as waiting. -/
example : (run idle (asked ++ [.made 2 900, .wrote 2 1005, .key (.char 121) 1010 1010])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
example : (run idle (asked ++ [.made 2 900, .made 3 1000, .wrote 2 1005,
    .key (.char 121) 1010 1010])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
/-- A frame the writer skipped: the word of a later one gives. -/
example : (run idle (asked ++ [.made 2 1000, .made 3 1001, .wrote 3 1002,
    .key (.char 121) 1003 1003])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .nothing, .box 1 (.char 121)] := by
  decide
/-- A key that went to the prompt takes the keyboard back, and the quiet
second starts again from it. -/
example : (run idle (asked ++ [.made 2 1000, .key .esc 1001 1002, .wrote 2 1005,
    .key (.char 121) 1010 1010])).2
    = [.nothing, .nothing, .nothing, .nothing, .prompt, .nothing, .prompt] := by decide
example : (run idle (asked ++ [.key .esc 500 500, .made 2 1000, .wrote 2 1000,
    .key (.char 121) 1100 1100])).2
    = [.nothing, .nothing, .nothing, .prompt, .nothing, .nothing, .prompt] := by decide
example : (run idle (asked ++ [.key .esc 500 500, .made 2 1500, .wrote 2 1500,
    .key (.char 121) 1600 1600])).2
    = [.nothing, .nothing, .nothing, .prompt, .nothing, .nothing, .box 1 (.char 121)] := by decide
/-- A key that may be older than the frame goes to the prompt and takes
the keyboard back with it: the next key is the prompt's too. -/
example : (run idle (asked ++ [.made 2 1000, .wrote 2 1000, .key .esc 900 1010,
    .key (.char 121) 1050 1050])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .prompt, .prompt] := by decide
/-- A frame that draws the box as waiting takes the keyboard from it. -/
example : (run idle [.asks 1 0, .made 1 100, .wrote 1 100, .made 2 1100, .wrote 2 1100,
    .made 3 900, .wrote 3 1300, .key (.char 1) 1310 1311]).2
    = List.replicate 7 Out.nothing ++ [.prompt] := by decide

/-- A list keeps the key from the box, opened before the box or over it. -/
example : (run idle [.key .down 0 0, .asks 1 5, .made 1 10, .wrote 1 10, .made 2 2000,
    .wrote 2 2000, .key (.char 121) 4000 4000]).2
    = [.prompt, .nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
example : (run idle (asked ++ [.made 2 1500, .wrote 2 1500, .press 2000,
    .key (.char 121) 4000 4000])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .prompt, .prompt] := by decide
/-- A press that opens a list takes the keyboard also from a box that
`ctrl+g` gave it to. -/
example : (run idle (asked ++ [.key .toggle 100 100, .made 2 200, .wrote 2 200, .press 300,
    .key (.char 121) 400 400])).2
    = [.nothing, .nothing, .nothing, .taken, .nothing, .nothing, .prompt, .prompt] := by decide

/-- `ctrl+g` gives from the next frame and takes back; the word of a frame
made before it gives nothing; one older than the box does nothing. -/
example : (run idle [.key (.char 97) 0 0, .asks 1 5, .made 1 10, .wrote 1 10, .made 2 4000,
    .wrote 2 4000, .key (.char 121) 5000 5000, .key .toggle 6000 6000, .made 3 6001,
    .wrote 3 6001, .key (.char 121) 6002 6002, .key .toggle 6003 6003]).2
    = [.prompt, .nothing, .nothing, .nothing, .nothing, .nothing, .prompt, .taken, .nothing,
      .nothing, .box 1 (.char 121), .given] := by decide
example : (run idle (asked ++ [.made 2 400, .key .toggle 500 500, .wrote 2 502,
    .key (.char 121) 503 503])).2
    = [.nothing, .nothing, .nothing, .nothing, .taken, .nothing, .prompt] := by decide
example : (run idle [.asks 1 0, .made 1 1000, .wrote 1 1000, .key .toggle 900 1100]).2
    = [.nothing, .nothing, .nothing, .nothing] := by decide
/-- An old `ctrl+g` counts as no key: the box keeps the keyboard that the
frames give it. -/
example : (run idle [.asks 1 0, .made 1 100, .wrote 1 100, .made 2 1100, .wrote 2 1100,
    .key .toggle 50 1200, .made 3 1300, .wrote 3 1300, .key (.char 1) 1310 1311]).2
    = List.replicate 8 Out.nothing ++ [.box 1 (.char 1)] := by decide
/-- `ctrl+g` over an open list closes the list: the two never both have the keys. -/
example : (run idle [.key .down 0 0, .asks 1 5, .made 1 10, .wrote 1 10, .key .toggle 100 100,
    .made 2 200, .wrote 2 200, .key (.char 121) 300 300]).2
    = [.prompt, .nothing, .nothing, .nothing, .taken, .nothing, .nothing, .box 1 (.char 121)] := by
  decide

/-- A draft that was typed and erased again still keeps the box from the keys. -/
example : (run idle (asked ++ [.key (.char 97) 500 500, .key .erase 600 600, .made 2 5000,
    .wrote 2 5000, .key (.char 121) 6000 6000])).2
    = [.nothing, .nothing, .nothing, .prompt, .prompt, .nothing, .nothing, .prompt] := by decide
example : (run idle [.key (.char 97) 0 0, .asks 1 5, .made 1 10, .wrote 1 10, .key .erase 20 20,
    .made 2 5000, .wrote 2 5000, .key (.char 121) 6000 6000]).2
    = [.prompt, .nothing, .nothing, .nothing, .prompt, .nothing, .nothing, .prompt] := by decide

/-- After a standstill a box that came by itself starts again; one that
`ctrl+g` gave the keyboard keeps it. -/
example : (run idle (asked ++ [.made 2 1000, .wrote 2 1000, .stood 1500,
    .key (.char 121) 2000 2000])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
example : (run idle (asked ++ [.key .toggle 100 100, .made 2 200, .wrote 2 200, .stood 1500,
    .key (.char 121) 2000 2000])).2
    = [.nothing, .nothing, .nothing, .taken, .nothing, .nothing, .nothing, .box 1 (.char 121)] := by
  decide
/-- After the terminal was lent, or a stop and a continue, also a box
that `ctrl+g` gave the keyboard takes keys only from a new frame of its
own: a key that lay unread does not answer it, an Enter that may be older
than the return is dropped, and a key after the new frame answers. -/
example : (run idle (asked ++ [.made 2 1000, .wrote 2 1000, .back 1500,
    .key (.char 121) 2000 2000])).2
    = [.nothing, .nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
example : (run idle (asked ++ [.key .toggle 100 100, .made 2 200, .wrote 2 200, .back 5000,
    .key (.char 121) 300 5001])).2
    = [.nothing, .nothing, .nothing, .taken, .nothing, .nothing, .nothing, .prompt] := by decide
example : (run idle (asked ++ [.key .toggle 100 100, .made 2 200, .wrote 2 200, .back 5000,
    .key .enter 300 5001, .made 3 5002, .wrote 3 5003, .key (.char 121) 5010 5011])).2
    = List.replicate 3 Out.nothing ++ [.taken] ++ List.replicate 6 Out.nothing
      ++ [.box 1 (.char 121)] := by decide

/-- A box over a draft that `ctrl+g` gave the keyboard is answered by an
Enter and goes: a second Enter within the second is dropped, a letter
goes to the prompt, each dropped Enter holds the guard a while longer,
and an Enter after that sends. -/
example : (run idle [.key (.char 97) 0 0, .asks 1 5, .made 1 10, .wrote 1 10, .key .toggle 100 100,
    .made 2 200, .wrote 2 200, .key .enter 300 300, .gone 310, .key .enter 320 320,
    .key (.char 98) 330 330, .key .enter 1309 1310, .key .enter 1609 1610,
    .key .enter 1910 1911]).2
    = [.prompt, .nothing, .nothing, .nothing, .taken, .nothing, .nothing, .box 1 .enter, .nothing,
      .nothing, .prompt, .nothing, .nothing, .prompt] := by decide
/-- An Enter that is held down stays dropped past the second. -/
example : (run idle [.key (.char 97) 0 0, .asks 1 5, .made 1 10, .wrote 1 10, .key .toggle 100 100,
    .made 2 200, .wrote 2 200, .key .enter 300 300, .gone 310, .key .enter 330 331,
    .key .enter 360 361, .key .enter 1290 1291, .key .enter 1320 1321]).2
    = [.prompt, .nothing, .nothing, .nothing, .taken, .nothing, .nothing, .box 1 .enter]
      ++ List.replicate 5 Out.nothing := by decide
/-- The Enter after a `ctrl+g` that did nothing is nobody's. -/
example : (run idle [.key (.char 97) 0 0, .asks 1 5, .made 1 1000, .wrote 1 1000,
    .key .toggle 900 1100, .key .enter 1200 1201, .key .enter 1600 1601]).2
    = [.prompt, .nothing, .nothing, .nothing, .nothing, .nothing, .prompt] := by decide
/-- A box goes while the frame that draws it with the keyboard is on its
way: the Enter that comes after that frame is dropped as well. -/
example : (run idle (asked ++ [.made 2 1000, .gone 1001, .wrote 2 1002,
    .key .enter 1010 1010])).2 = List.replicate 7 Out.nothing := by decide
/-- The next box gets nothing of the one before it, nor does the prompt
get its Enter. -/
example : (run idle (asked ++ [.made 2 1000, .wrote 2 1000, .asks 2 1050, .key .enter 1100 1100,
    .made 3 1100, .wrote 3 1100, .key (.char 121) 1200 1200])).2
    = List.replicate 9 Out.nothing ++ [.prompt] := by decide
/-- A box that did not have the keyboard goes: an Enter is the prompt's. -/
example : (run idle (asked ++ [.gone 50, .key .enter 100 100])).2
    = [.nothing, .nothing, .nothing, .nothing, .prompt] := by decide

example : due (run idle asked).1 = some 1000 := by decide
example : due (run idle [.key .esc 100 100, .asks 1 0, .made 1 0, .wrote 1 0]).1 = some 1100 := by
  decide
example : due (run idle [.key .esc 100 100, .asks 1 0, .made 1 500, .wrote 1 500]).1 = some 1500 := by
  decide
example : due (run idle (asked ++ [.key (.char 97) 500 500, .key .erase 600 600])).1 = none := by
  decide
example : due (run idle [.asks 1 0, .made 1 0]).1 = none := by decide

end Calculus.Screen
