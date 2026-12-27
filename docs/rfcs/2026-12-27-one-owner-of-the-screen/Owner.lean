/-!
# One owner of the screen: the draft laws

Draft for the RFC beside this file. Core Lean only. It checks alone and
is called by nothing.

Two decisions, each a total function of what it is given:

1. `step`: where an event goes, with the prompt, the list and the box in
   one state. A box has the keyboard only from a frame that says so, and
   a key is judged against that frame: time gives nothing by itself.
2. `due`: the one time from which a frame may say something new with no
   event at all. The loop sleeps until then, or with no timer.

Left out of 1: the shorter wait of a box the operator asked for, a screen
that covers the box (it starts again with a new frame), text that a paste
or the session puts in the prompt, and a key that was dropped. They are
in `keyboard.rs` and its tests and move with it.
-/

namespace Calculus.Screen

/-! ## 1. Who gets a key -/

/-- How long after its first frame, and after the last key, the screen
may say that a box that came by itself has the keyboard. -/
def QUIET : Nat := 1000

/-- The box in front, from its first frame. -/
structure Box where
  id : Nat
  /-- When its first frame was written. -/
  shown : Nat
  /-- `ctrl+g` asked the keyboard for it. -/
  held : Bool
  /-- Only `ctrl+g` gives it the keyboard. -/
  waits : Bool
  /-- When the frame that says it has the keyboard was written; none while
  the screen says that keys go to the prompt. -/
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
  deriving DecidableEq, Repr

inductive Key where
  | char (c : Nat)
  | erase
  | down
  | esc
  /-- `ctrl+g` -/
  | toggle
  deriving DecidableEq, Repr

inductive Event where
  /-- A key, the earliest it can have been pressed, and when it was read. -/
  | key (k : Key) (pressed read : Nat)
  /-- A pointer press on a row that opens a list. -/
  | press (read : Nat)
  /-- The first frame with this box is on the terminal. -/
  | shows (id : Nat) (now : Nat)
  /-- A frame made from this state is on the terminal. -/
  | frame (now : Nat)
  /-- The box is answered or gone. -/
  | gone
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
  decide (b.shown + QUIET ≤ t) && past s.typed t

/-- A frame made at `t` may say that the box has the keyboard. -/
def ripe (s : Ui) (b : Box) (t : Nat) : Bool :=
  !s.list && (b.held || (!b.waits && s.draft.isEmpty && quiet s b t))

/-- The key was pressed after a frame said that the box has the keyboard.
A key that may be older than that frame counts as older. -/
def has (b : Box) (pressed : Nat) : Bool :=
  match b.gave with
  | none => false
  | some g => decide (g ≤ pressed)

def count (s : Ui) (t : Nat) : Ui :=
  { s with typed := some (match s.typed with | none => t | some a => max a t) }

/-- The box after the prompt changed: a draft that holds something makes
it wait for `ctrl+g`, and a list that opened, or a draft beside a box that
came by itself, takes the keyboard from it in the same step. -/
def keeps (s : Ui) (b : Box) : Bool :=
  (b.held && !s.list) || (!(b.waits || !s.draft.isEmpty) && !s.list)

def settled (s : Ui) (b : Box) : Box :=
  { b with
    waits := b.waits || !s.draft.isEmpty
    held := b.held && !s.list
    gave := if keeps s b then b.gave else none }

def settle (s : Ui) : Ui := { s with box := s.box.map (settled s) }

def edit : Key → Ui → Ui
  | .char c, s => { s with draft := s.draft ++ [c] }
  | .erase, s => { s with draft := s.draft.dropLast }
  | .down, s => { s with list := true }
  | .esc, s => { s with list := false }
  | .toggle, s => s

def fresh (s : Ui) (id now : Nat) : Ui :=
  { s with box := some ⟨id, now, false, !s.draft.isEmpty, none⟩ }

/-- Where an event goes, and the state after it. -/
def step (s : Ui) : Event → Ui × Out
  | .key k pressed read =>
    match s.box with
    | none => (settle (edit k (count s read)), .prompt)
    | some b =>
      if k = .toggle then
        if pressed < b.shown then (count s read, .nothing)
        else if b.held || b.gave.isSome then
          (count { s with box := some { b with held := false, waits := true, gave := none } } read,
            .given)
        else
          (count { s with list := false, box := some { b with held := true, waits := true } } read,
            .taken)
      else if has b pressed then (s, .box b.id k)
      else (settle (edit k (count s read)), .prompt)
  | .press read => (settle { count s read with list := true }, .prompt)
  | .shows id now =>
    match s.box with
    | none => (fresh s id now, .nothing)
    | some b => if b.id = id then (s, .nothing) else (fresh s id now, .nothing)
  | .frame now =>
    match s.box with
    | none => (s, .nothing)
    | some b =>
      if b.gave.isNone && ripe s b now then
        ({ s with box := some { b with gave := some now } }, .nothing)
      else (s, .nothing)
  | .gone => ({ s with box := none }, .nothing)

/-- The events of a session, in the order of the one queue. -/
def run (s : Ui) : List Event → Ui × List Out
  | [] => (s, [])
  | e :: es => ((run (step s e).1 es).1, (step s e).2 :: (run (step s e).1 es).2)

/-- The frame that gave the box the keyboard, if one did. -/
def gaveOf (s : Ui) : Option Nat := s.box.bind (·.gave)

/-- A box is answered only by a key pressed after a frame that says it
has the keyboard was written. The key is the one pressed, and the prompt
is as it was. -/
theorem box_seen_first {s s' : Ui} {k k' : Key} {pressed read id : Nat}
    (h : step s (.key k pressed read) = (s', .box id k')) :
    ∃ b g, s.box = some b ∧ b.id = id ∧ b.gave = some g ∧ g ≤ pressed ∧ s' = s ∧ k' = k := by
  unfold step at h
  cases hb : s.box with
  | none => simp [hb] at h
  | some b =>
    simp only [hb] at h
    by_cases ht : k = .toggle
    · simp only [ht, ite_true] at h
      by_cases h1 : pressed < b.shown
      · simp [h1] at h
      · by_cases h2 : (b.held || b.gave.isSome) = true <;> simp [h1, h2] at h
    · simp only [ht, ite_false] at h
      by_cases hh : has b pressed = true
      · simp only [hh, ite_true, Prod.mk.injEq, Out.box.injEq] at h
        unfold has at hh
        cases hg : b.gave with
        | none => simp [hg] at hh
        | some g =>
          simp only [hg, decide_eq_true_eq] at hh
          exact ⟨b, g, rfl, h.2.1, hg, hh, h.1.symm, h.2.2.symm⟩
      · simp [hh] at h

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

/-- Only a frame gives: after any other event the box has the keyboard
from the frame it had it from, or not at all. Time gives nothing. -/
theorem only_a_frame_gives (s : Ui) (e : Event) (he : ∀ now, e ≠ .frame now) :
    gaveOf (step s e).1 = none ∨ gaveOf (step s e).1 = gaveOf s := by
  cases e with
  | frame now => exact absurd rfl (he now)
  | gone => left; simp [step, gaveOf]
  | shows id now =>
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
  | key k pressed read =>
    cases hb : s.box with
    | none => simpa [step, hb] using prompt_gave k s read
    | some b =>
      by_cases ht : k = .toggle
      · by_cases h1 : pressed < b.shown
        · right; simp [step, hb, ht, h1, count, gaveOf]
        · by_cases h2 : (b.held || b.gave.isSome) = true
          · left; simp [step, hb, ht, h1, h2, count, gaveOf]
          · right; simp [step, hb, ht, h1, h2, count, gaveOf]
      · by_cases hh : has b pressed = true
        · right; simp [step, hb, ht, hh]
        · simpa [step, hb, ht, hh] using prompt_gave k s read

/-- A frame gives only what it says: the box had no list over it, and
`ctrl+g` asked for it or its quiet time had passed over an empty prompt. -/
theorem frame_when_ripe {s : Ui} {b : Box} {now g : Nat} (hb : s.box = some b)
    (hn : b.gave = none) (h : gaveOf (step s (.frame now)).1 = some g) :
    g = now ∧ ripe s b now = true := by
  unfold step at h
  simp only [hb, hn, Option.isNone_none, Bool.true_and] at h
  by_cases hr : ripe s b now = true
  · simp only [hr, ite_true, gaveOf, Option.bind_some, Option.some.injEq] at h
    exact ⟨h.symm, hr⟩
  · simp [hr, gaveOf, hb, hn] at h

/-- By itself only after its quiet time. -/
theorem ripe_is_quiet {s : Ui} {b : Box} {t : Nat} (h : ripe s b t = true) :
    b.held = true ∨ b.shown + QUIET ≤ t := by
  simp only [ripe, quiet, Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq] at h
  rcases h.2 with h | h
  · exact Or.inl h
  · exact Or.inr h.2.1

/-- What every reachable state keeps: a box that has the keyboard has no
list over it, and either `ctrl+g` gave it or the prompt is empty and was
since its first frame. -/
def Sound (s : Ui) : Prop :=
  ∀ b g, s.box = some b → b.gave = some g →
    s.list = false ∧ (b.held = true ∨ (b.waits = false ∧ s.draft = []))

theorem sound_settle (s : Ui) : Sound (settle s) := by
  intro b g hb hg
  have hl : (settle s).list = s.list := rfl
  have hd : (settle s).draft = s.draft := rfl
  rw [hl, hd]
  simp only [settle, Option.map_eq_some_iff] at hb
  obtain ⟨b0, _, hb0⟩ := hb
  subst hb0
  by_cases hk : keeps s b0 = true
  · have hc := hk
    simp only [keeps, Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_true',
      Bool.or_eq_false_iff] at hc
    rcases hc with h | h
    · exact ⟨h.2, Or.inl (by simp [settled, h.1, h.2])⟩
    · have hde : s.draft = [] := by simpa using h.1.2
      exact ⟨h.2, Or.inr ⟨by simp [settled, h.1.1, hde], hde⟩⟩
  · simp [settled, hk] at hg

/-- Every step keeps it. -/
theorem sound_step {s : Ui} (hs : Sound s) (e : Event) : Sound (step s e).1 := by
  cases e with
  | gone => intro b g hb; simp [step] at hb
  | press read => exact sound_settle _
  | shows id now =>
    unfold step
    cases hb : s.box with
    | none => intro b g hb' hg; simp [fresh] at hb'; subst hb'; simp at hg
    | some b0 =>
      by_cases hi : b0.id = id
      · simpa [hi] using hs
      · simp only [hi, ite_false]
        intro b g hb' hg; simp [fresh] at hb'; subst hb'; simp at hg
  | frame now =>
    unfold step
    cases hb : s.box with
    | none => simpa using hs
    | some b0 =>
      by_cases hr : (b0.gave.isNone && ripe s b0 now) = true
      · simp only [hr, ite_true]
        intro b g hb' _
        simp only [Option.some.injEq] at hb'
        subst hb'
        simp only [Bool.and_eq_true, ripe, Bool.not_eq_true', Bool.or_eq_true,
          List.isEmpty_iff] at hr
        refine ⟨hr.2.1, ?_⟩
        rcases hr.2.2 with h | h
        · exact Or.inl h
        · exact Or.inr ⟨h.1.1, h.1.2⟩
      · simpa [hr] using hs
  | key k pressed read =>
    unfold step
    cases hb : s.box with
    | none => exact sound_settle _
    | some b0 =>
      simp only []
      by_cases ht : k = .toggle
      · simp only [ht, ite_true]
        by_cases h1 : pressed < b0.shown
        · simp only [h1, ite_true]
          intro b g hb' hg
          exact hs b g (by simpa [count] using hb') hg
        · by_cases h2 : (b0.held || b0.gave.isSome) = true
          · simp only [h1, h2, ite_true, ite_false]
            intro b g hb' hg
            simp only [count, Option.some.injEq] at hb'
            subst hb'
            simp at hg
          · simp only [h1, h2, ite_false, Bool.false_eq_true]
            intro b g hb' _
            simp only [count, Option.some.injEq] at hb'
            subst hb'
            exact ⟨rfl, Or.inl rfl⟩
      · simp only [ht, ite_false]
        by_cases hh : has b0 pressed = true
        · simpa [hh] using hs
        · simp only [hh]
          exact sound_settle _

theorem sound_run {s : Ui} (hs : Sound s) (es : List Event) : Sound (run s es).1 := by
  induction es generalizing s with
  | nil => simpa [run] using hs
  | cons e es ih => simpa [run] using ih (sound_step hs e)

/-- A box never takes a key over a list, nor over a draft unless `ctrl+g`
gave it the keyboard. -/
theorem box_leaves_a_draft {s s' : Ui} (hs : Sound s) {k k' : Key} {pressed read id : Nat}
    (h : step s (.key k pressed read) = (s', .box id k')) :
    s.list = false ∧ ∃ b, s.box = some b ∧ (b.held = true ∨ s.draft = []) := by
  obtain ⟨b, g, hb, _, hg, _⟩ := box_seen_first h
  obtain ⟨hl, hd⟩ := hs b g hb hg
  exact ⟨hl, b, hb, hd.imp (fun h => h) (·.2)⟩

/-- A list that opens takes the keyboard from the box in the step that
opens it. -/
theorem list_takes_the_keyboard (s : Ui) (read : Nat) :
    (step s (.press read)).1.list = true ∧ gaveOf (step s (.press read)).1 = none := by
  refine ⟨by simp [step, settle, count], ?_⟩
  simp only [step, settle, count, gaveOf]
  cases s.box <;> simp [settled, keeps]

/-- The box waits for `ctrl+g` and does not have the keyboard. -/
def Locked (s : Ui) : Prop :=
  ∃ b, s.box = some b ∧ b.waits = true ∧ b.held = false ∧ b.gave = none

/-- An event that is neither `ctrl+g` nor the coming or going of a box. -/
def plain : Event → Bool
  | .key k _ _ => k != .toggle
  | .press _ => true
  | .frame _ => true
  | _ => false

/-- Once the box waits for `ctrl+g`, no pause in typing and no frame
gives it the keyboard: every other key and press goes to the prompt, and
the box still waits. -/
theorem waits_sticks {s : Ui} (hl : Locked s) {e : Event} (hp : plain e = true) :
    Locked (step s e).1 ∧ ∀ id k, (step s e).2 ≠ .box id k := by
  obtain ⟨b, hb, hw, hh, hg⟩ := hl
  cases e with
  | key k pressed read =>
    have ht : k ≠ .toggle := by simpa [plain] using hp
    have hn : has b pressed = false := by simp [has, hg]
    unfold step
    simp only [hb, ht, ite_false, hn]
    refine ⟨⟨settled (edit k (count s read)) b, ?_, ?_, ?_, ?_⟩, by simp⟩
    · cases k <;> simp [settle, edit, count, hb]
    · simp [settled, hw]
    · simp [settled, hh]
    · simp [settled, hg]
  | press read =>
    refine ⟨⟨settled { count s read with list := true } b, ?_, ?_, ?_, ?_⟩, by simp [step]⟩
    · simp [step, settle, count, hb]
    · simp [settled, hw]
    · simp [settled, hh]
    · simp [settled, hg]
  | frame now =>
    have hr : ripe s b now = false := by simp [ripe, hw, hh]
    exact ⟨⟨b, by simp [step, hb, hr], hw, hh, hg⟩, by simp [step, hb, hr]⟩
  | shows id now => simp [plain] at hp
  | gone => simp [plain] at hp

/-- A letter that went to the prompt beside a box that `ctrl+g` did not
ask for leaves the box waiting for `ctrl+g`. -/
theorem typed_text_locks {s : Ui} {c pressed read : Nat} {b : Box} (hb : s.box = some b)
    (hh : b.held = false) (h : (step s (.key (.char c) pressed read)).2 = .prompt) :
    Locked (step s (.key (.char c) pressed read)).1 := by
  unfold step at h ⊢
  simp only [hb] at h ⊢
  have ht : Key.char c ≠ .toggle := by simp
  simp only [ht, ite_false] at h ⊢
  by_cases hp : has b pressed = true
  · simp [hp] at h
  · simp only [hp]
    refine ⟨settled (edit (.char c) (count s read)) b, ?_, ?_, ?_, ?_⟩
    · simp [settle, edit, count, hb]
    · simp [settled, edit, count]
    · simp [settled, hh]
    · simp [settled, keeps, hh, edit, count]

/-- A box shown over a draft waits for `ctrl+g` from its first frame. -/
theorem shown_over_a_draft_waits {s : Ui} {id now : Nat} (hb : s.box = none) (hd : s.draft ≠ []) :
    Locked (step s (.shows id now)).1 := by
  refine ⟨{ id := id, shown := now, held := false, waits := true, gave := none }, ?_, rfl, rfl, rfl⟩
  simp [step, hb, fresh, hd]

/-- `ctrl+g` pressed after the box's first frame asks the keyboard for it;
the next frame gives it, and every key pressed after that frame is the
box's. -/
theorem ctrl_g_gives {s : Ui} {b : Box} {pressed read now later read' : Nat} {k : Key}
    (hb : s.box = some b) (hh : b.held = false) (hg : b.gave = none) (hp : b.shown ≤ pressed)
    (hl : now ≤ later) (hk : k ≠ .toggle) :
    (step s (.key .toggle pressed read)).2 = .taken ∧
    (step (step (step s (.key .toggle pressed read)).1 (.frame now)).1 (.key k later read')).2
      = .box b.id k := by
  have h1 : ¬ pressed < b.shown := by omega
  refine ⟨by simp [step, hb, h1, hh, hg], ?_⟩
  simp [step, hb, h1, hh, hg, count, ripe, has, hk, hl]

/-- A `ctrl+g` that may be older than the box's first frame gives nothing. -/
theorem old_ctrl_g_gives_nothing {s : Ui} {b : Box} {pressed read : Nat} (hb : s.box = some b)
    (hp : pressed < b.shown) :
    (step s (.key .toggle pressed read)).2 = .nothing ∧
    (step s (.key .toggle pressed read)).1.box = some b := by
  simp [step, hb, hp, count]

/-- The same events give the same session: a recording of the queue is a
test. Running one list after another is running them joined. -/
theorem run_append (s : Ui) (es fs : List Event) :
    run s (es ++ fs) = ((run (run s es).1 fs).1, (run s es).2 ++ (run (run s es).1 fs).2) := by
  induction es generalizing s with
  | nil => simp [run]
  | cons e es ih => simp [run, ih]

/-! ## 2. When a state changes by time alone -/

/-- The time from which a frame may say that the box has the keyboard if
nothing comes; none when no time changes what a frame says. -/
def due (s : Ui) : Option Nat :=
  match s.box with
  | none => none
  | some b =>
    if b.gave.isSome || b.held || b.waits || !s.draft.isEmpty || s.list then none
    else some (match s.typed with
      | none => b.shown + QUIET
      | some a => max (b.shown + QUIET) (a + QUIET))

/-- Before the time that is due no frame gives the box the keyboard. -/
theorem still_before_due {s : Ui} {b : Box} {d t : Nat} (hb : s.box = some b)
    (hd : due s = some d) (ht : t < d) : ripe s b t = false := by
  unfold due at hd
  simp only [hb] at hd
  by_cases hc : (b.gave.isSome || b.held || b.waits || !s.draft.isEmpty || s.list) = true
  · simp [hc] at hd
  · simp only [hc, ite_false, Option.some.injEq, Bool.false_eq_true] at hd
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at hc
    have hheld : b.held = false := hc.1.1.1.2
    cases hty : s.typed with
    | none =>
      simp only [hty] at hd
      simp only [ripe, quiet, past, hty, hheld, Bool.false_or, Bool.and_true,
        Bool.and_eq_false_iff, decide_eq_false_iff_not]
      exact Or.inr (Or.inr (by omega))
    | some a =>
      simp only [hty] at hd
      simp only [ripe, quiet, past, hty, hheld, Bool.false_or,
        Bool.and_eq_false_iff, decide_eq_false_iff_not]
      by_cases h1 : b.shown + QUIET ≤ t
      · exact Or.inr (Or.inr (Or.inr (by omega)))
      · exact Or.inr (Or.inr (Or.inl h1))

/-- From the time that is due one does. -/
theorem ripe_at_due {s : Ui} {b : Box} {d t : Nat} (hb : s.box = some b)
    (hd : due s = some d) (ht : d ≤ t) : ripe s b t = true := by
  unfold due at hd
  simp only [hb] at hd
  by_cases hc : (b.gave.isSome || b.held || b.waits || !s.draft.isEmpty || s.list) = true
  · simp [hc] at hd
  · simp only [hc, ite_false, Option.some.injEq, Bool.false_eq_true] at hd
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at hc
    obtain ⟨⟨⟨_, hw⟩, hdr⟩, hl⟩ := hc
    have hdr' : s.draft.isEmpty = true := by simpa using hdr
    cases hty : s.typed with
    | none =>
      simp only [hty] at hd
      simp only [ripe, quiet, past, hty, hw, hdr', hl, Bool.not_false, Bool.true_and,
        Bool.and_true, Bool.or_eq_true, decide_eq_true_eq]
      exact Or.inr (by omega)
    | some a =>
      simp only [hty] at hd
      simp only [ripe, quiet, past, hty, hw, hdr', hl, Bool.not_false, Bool.true_and,
        Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]
      exact Or.inr ⟨by omega, by omega⟩

/-- With nothing due, no time changes what a frame may say: the loop may
sleep with no timer. -/
theorem nothing_due_nothing_changes {s : Ui} {b : Box} (hb : s.box = some b)
    (hg : b.gave = none) (hd : due s = none) (t t' : Nat) : ripe s b t = ripe s b t' := by
  unfold due at hd
  simp only [hb, hg, Option.isSome_none, Bool.false_or] at hd
  by_cases hc : (b.held || b.waits || !s.draft.isEmpty || s.list) = true
  · simp only [Bool.or_eq_true, Bool.not_eq_true'] at hc
    rcases hc with ((hc | hc) | hc) | hc
    · simp [ripe, hc]
    · simp [ripe, hc]
    · simp [ripe, hc]
    · simp [ripe, hc]
  · simp [hc] at hd

/-- A box that waits for `ctrl+g` has no timer. -/
theorem locked_has_no_timer {s : Ui} (hl : Locked s) : due s = none := by
  obtain ⟨b, hb, hw, _⟩ := hl
  simp [due, hb, hw]

/-- Without a box nothing is due. -/
theorem rest_has_no_timer {s : Ui} (hb : s.box = none) : due s = none := by
  simp [due, hb]

/-! ## Instances -/

def idle : Ui := { draft := [], list := false, box := none, typed := none }

/-- A box that came by itself is answered by a key pressed after the frame
that says so, and that frame is not made before its quiet second. -/
example : (run idle [.shows 1 0, .frame 1000, .key (.char 121) 1000 1001]).2
    = [.nothing, .nothing, .box 1 (.char 121)] := by decide
example : (run idle [.shows 1 0, .frame 500, .key (.char 121) 600 600]).2
    = [.nothing, .nothing, .prompt] := by decide
/-- Time alone gives nothing: with no frame that says so the key is the prompt's. -/
example : (run idle [.shows 1 0, .key (.char 121) 2000 2000]).2 = [.nothing, .prompt] := by decide
/-- A key that may be older than the frame is the prompt's. -/
example : (run idle [.shows 1 0, .frame 1500, .key (.char 121) 1400 1600]).2
    = [.nothing, .nothing, .prompt] := by decide

/-- A list keeps the key from the box, opened before the box or over it. -/
example : (run idle [.key .down 0 0, .shows 1 10, .frame 2000, .key (.char 121) 4000 4000]).2
    = [.prompt, .nothing, .nothing, .prompt] := by decide
example : (run idle [.shows 1 0, .frame 1500, .press 2000, .key (.char 121) 4000 4000]).2
    = [.nothing, .nothing, .prompt, .prompt] := by decide

/-- `ctrl+g` gives and takes back; one older than the box gives nothing. -/
example : (run idle [.key (.char 97) 0 0, .shows 1 10, .frame 4000, .key (.char 121) 5000 5000,
    .key .toggle 6000 6000, .frame 6001, .key (.char 121) 6002 6002, .key .toggle 6003 6003]).2
    = [.prompt, .nothing, .nothing, .prompt, .taken, .nothing, .box 1 (.char 121), .given] := by
  decide
example : (run idle [.shows 1 1000, .key .toggle 900 1100]).2 = [.nothing, .nothing] := by decide
/-- `ctrl+g` over an open list closes the list: the two never both have the keys. -/
example : (run idle [.key .down 0 0, .shows 1 10, .key .toggle 100 100, .frame 200,
    .key (.char 121) 300 300]).2 = [.prompt, .nothing, .taken, .nothing, .box 1 (.char 121)] := by
  decide

/-- A draft that was typed and erased again still keeps the box from the keys. -/
example : (run idle [.shows 1 0, .key (.char 97) 500 500, .key .erase 600 600, .frame 5000,
    .key (.char 121) 6000 6000]).2 = [.nothing, .prompt, .prompt, .nothing, .prompt] := by decide
example : (run idle [.key (.char 97) 0 0, .shows 1 10, .key .erase 20 20, .frame 5000,
    .key (.char 121) 6000 6000]).2 = [.prompt, .nothing, .prompt, .nothing, .prompt] := by decide

example : due (step idle (.shows 1 0)).1 = some 1000 := by decide
example : due (run idle [.key .esc 100 100, .shows 1 0]).1 = some 1100 := by decide
example : due (run idle [.key .esc 100 100, .shows 1 500]).1 = some 1500 := by decide
example : due (run idle [.shows 1 0, .key (.char 97) 500 500, .key .erase 600 600]).1 = none := by
  decide

end Calculus.Screen
