import Calculus.Word
/-!
# Where mail goes and the two-step mail queue (#528, #1844)

An address is the path the host assigned to an agent. A message is queued
exactly when one live agent holds the address it names; two live holders
make it ambiguous, only a finished holder bounces it to its sender, and
nobody refuses it.

The queue has two steps (from `docs/rfcs/2026-12-27-agents-and-messages/Lifetime.lean`):
a request *takes* what waits and holds it for the delivery site, and the
site's verdict on each held message then *delivers* it or returns it. A
stop or end may fall between the two. Every accepted message is delivered
once or returned once; what is delivered is in the order accepted; the
queue is bounded; closing the box returns both held and waiting messages
and keeps none.
-/
namespace Calculus.Mail

/-- The answer to one message. -/
inductive Route where
  | queue | unknown | ambiguous | ended
  deriving DecidableEq

/-- Where a message goes, given how many live and how many ended agents hold
the address it names. -/
def route (live ended : Nat) : Route :=
  if live = 1 then .queue
  else if 1 < live then .ambiguous
  else if 0 < ended then .ended
  else .unknown

/-- Mail is queued exactly when one live agent holds the address. -/
theorem route_exact (live ended : Nat) : route live ended = .queue ↔ live = 1 := by
  unfold route
  by_cases h1 : live = 1
  · simp [h1]
  · by_cases h2 : 1 < live
    · simp [h1, h2]
    · by_cases h3 : 0 < ended <;> simp [h1, h2, h3]

/-- An address two or more live agents hold is refused, whoever else held it. -/
theorem ambiguous_refused (live ended : Nat) (h : 1 < live) : route live ended = .ambiguous := by
  unfold route
  have : live ≠ 1 := by omega
  simp [this, h]

/-- An address only finished agents held is refused to the sender. -/
theorem ended_bounces (ended : Nat) (h : 0 < ended) : route 0 ended = .ended := by
  simp [route, h]

/-- An address nobody held is refused. -/
theorem unknown_refused : route 0 0 = .unknown := by
  simp [route]

/-! ## The two-step mail box (#1844) -/

/-- Whether an open box under `bound` accepts one more waiting message. -/
def acceptSend (isOpen : Bool) (waitingLen bound : Nat) : Bool :=
  isOpen && decide (waitingLen < bound)

/-- A message is accepted exactly when the box is open and under `bound`. -/
theorem accept_send_iff (isOpen : Bool) (waitingLen bound : Nat) :
    acceptSend isOpen waitingLen bound = true ↔ isOpen = true ∧ waitingLen < bound := by
  simp [acceptSend]

/-- Queue quota check (#1839): of `bound` (64) places, `reserve` (16) are
reserved for the recipient's owner and the operator (`privileged`), and of the
remaining `bound - reserve` (48) places at most `perSender` (16) belong to any
single other sender. Host notices are handle stages and take 0 slots. -/
def acceptQuota (isOpen privileged : Bool)
    (waitingLen otherLen senderLen bound reserve perSender : Nat) : Bool :=
  if acceptSend isOpen waitingLen bound = false then false
  else if privileged = true then true
  else decide (otherLen < bound - reserve) && decide (senderLen < perSender)

/-- Any quota-accepted message is in an open box under `bound`. -/
theorem accept_quota_bounded (isOpen privileged : Bool)
    (waitingLen otherLen senderLen bound reserve perSender : Nat)
    (h : acceptQuota isOpen privileged waitingLen otherLen senderLen bound reserve perSender = true) :
    isOpen = true ∧ waitingLen < bound := by
  unfold acceptQuota at h
  cases hs : acceptSend isOpen waitingLen bound with
  | false => simp [hs] at h
  | true => exact (accept_send_iff isOpen waitingLen bound).mp hs

/-- The owner and the person always retain their reserved `reserve` places
even when non-privileged senders have filled all `bound - reserve` other places. -/
theorem owner_reserve_kept (waitingLen otherLen ownerLen senderLen bound reserve perSender : Nat)
    (hres : reserve ≤ bound)
    (hsum : waitingLen = otherLen + ownerLen)
    (hother : otherLen ≤ bound - reserve)
    (hown : ownerLen < reserve) :
    acceptQuota true true waitingLen otherLen senderLen bound reserve perSender = true := by
  have hlt : waitingLen < bound := by omega
  have hs : acceptSend true waitingLen bound = true :=
    (accept_send_iff true waitingLen bound).mpr ⟨rfl, hlt⟩
  simp [acceptQuota, hs]

/-- A non-privileged sender can neither enter the owner's reserved places nor
exceed its own per-sender share. -/
theorem other_sender_capped (isOpen : Bool)
    (waitingLen otherLen senderLen bound reserve perSender : Nat)
    (h : acceptQuota isOpen false waitingLen otherLen senderLen bound reserve perSender = true) :
    otherLen < bound - reserve ∧ senderLen < perSender := by
  unfold acceptQuota at h
  cases hs : acceptSend isOpen waitingLen bound with
  | false => simp [hs] at h
  | true =>
    simp only [hs, Bool.true_eq_false, ite_false, Bool.false_eq_true, Bool.and_eq_true,
      decide_eq_true_eq] at h
    exact h

/-- Whether a request may take waiting messages into held slots: only when
no previous batch is still held for `mail-deliver`. -/
def canTake (heldLen : Nat) : Bool :=
  decide (heldLen = 0)

/-- A request may take waiting messages exactly when nothing is already held. -/
theorem can_take_iff (heldLen : Nat) : canTake heldLen = true ↔ heldLen = 0 := by
  simp [canTake]

/-- Partition `held` messages by their `mail-deliver` verdicts (`pass`),
returning `(delivered, returned)` in acceptance order. Missing verdicts
default to `false` (returned). -/
def partitionHeld : List Nat → List Bool → List Nat × List Nat
  | [], _ => ([], [])
  | m :: ms, [] =>
    let p := partitionHeld ms []
    (p.1, m :: p.2)
  | m :: ms, ok :: oks =>
    let p := partitionHeld ms oks
    if ok then (m :: p.1, p.2) else (p.1, m :: p.2)

/-- Delivered messages are a sublist of held messages (in acceptance order). -/
theorem partition_held_sublist (held : List Nat) (pass : List Bool) :
    (partitionHeld held pass).1.Sublist held := by
  induction held generalizing pass with
  | nil => simp [partitionHeld]
  | cons m ms ih =>
    cases pass with
    | nil =>
      simp only [partitionHeld]
      exact List.Sublist.cons m (ih [])
    | cons ok oks =>
      cases ok <;> simp only [partitionHeld]
      · exact List.Sublist.cons m (ih oks)
      · exact List.Sublist.cons_cons m (ih oks)

/-- Every held message is accounted for exactly once: delivered or returned. -/
theorem partition_held_perm (held : List Nat) (pass : List Bool) :
    held.Perm ((partitionHeld held pass).1 ++ (partitionHeld held pass).2) := by
  induction held generalizing pass with
  | nil => simp [partitionHeld]
  | cons m ms ih =>
    cases pass with
    | nil =>
      simp only [partitionHeld]
      exact (List.Perm.cons m (ih [])).trans List.perm_middle.symm
    | cons ok oks =>
      cases ok <;> simp only [partitionHeld]
      · exact (List.Perm.cons m (ih oks)).trans List.perm_middle.symm
      · exact List.Perm.cons m (ih oks)

/-- Closing an agent's box returns every held message followed by every
waiting message, in order, keeping none. -/
def closeBox {M : Type} (held waiting : List M) : List M :=
  held ++ waiting

/-- Closing a box returns both held and waiting messages in order, keeping none. -/
theorem close_box_returns_all {M : Type} (held waiting : List M) :
    (closeBox held waiting).length = held.length + waiting.length ∧
    closeBox held waiting = held ++ waiting := by
  simp [closeBox]

/-- An agent's mail queue with held slots awaiting `mail-deliver`. -/
structure Box (M : Type) where
  accepted : List M
  waiting : List M
  held : List M
  delivered : List M
  returned : List M
  isOpen : Bool

def Box.empty (M : Type) : Box M := ⟨[], [], [], [], [], true⟩

inductive Post (M : Type) where
  | send (m : M)
  | take
  | judge (pass : M → Bool)
  | drop
  | close

def post {M : Type} (bound : Nat) (b : Box M) : Post M → Box M
  | .send m =>
    if acceptSend b.isOpen b.waiting.length bound = true then
      { b with accepted := b.accepted ++ [m], waiting := b.waiting ++ [m] }
    else b
  | .take =>
    if canTake b.held.length = true then
      { b with held := b.waiting, waiting := [] }
    else b
  | .judge pass =>
    { b with
      delivered := b.delivered ++ b.held.filter pass,
      returned := b.returned ++ b.held.filter (fun m => !pass m),
      held := [] }
  | .drop =>
    { b with returned := b.returned ++ b.held, held := [] }
  | .close =>
    if b.isOpen = true then
      { b with
        returned := b.returned ++ closeBox b.held b.waiting,
        held := [],
        waiting := [],
        isOpen := false }
    else b

def posts {M : Type} (bound : Nat) (b : Box M) (ps : List (Post M)) : Box M :=
  ps.foldl (post bound) b

/-- `pre` is what was accepted and has met its fate: delivered or returned,
each once, delivered in acceptance order, with everything after it held or
waiting. -/
def Sound {M : Type} (bound : Nat) (b : Box M) : Prop :=
  ∃ pre, b.accepted = pre ++ (b.held ++ b.waiting) ∧ b.delivered.Sublist pre ∧
    pre.Perm (b.delivered ++ b.returned) ∧
    (b.isOpen = false → b.held = [] ∧ b.waiting = []) ∧ b.waiting.length ≤ bound

private theorem perm_mid {M : Type} (d r f g : List M) :
    ((d ++ r) ++ (f ++ g)).Perm ((d ++ f) ++ (r ++ g)) := by
  rw [List.append_assoc, List.append_assoc]
  apply List.Perm.append_left
  rw [← List.append_assoc, ← List.append_assoc]
  exact List.Perm.append_right _ List.perm_append_comm

/-- Every queue step preserves `Sound`: accepted messages split cleanly into
delivered/returned (in acceptance order) plus held and waiting under `bound`. -/
theorem post_sound {M : Type} (bound : Nat) (b : Box M) (p : Post M) (s : Sound bound b) :
    Sound bound (post bound b p) := by
  obtain ⟨acc, w, h, d, r, o⟩ := b
  obtain ⟨pre, h1, h2, h3, h4, h5⟩ := s
  simp only at h1 h2 h3 h4 h5
  cases p with
  | send m =>
    by_cases c : acceptSend o w.length bound = true
    · have c' : o = true ∧ w.length < bound := (accept_send_iff o w.length bound).mp c
      simp only [post, c, ite_true]
      refine ⟨pre, ?_, h2, h3, ?_, ?_⟩
      · simp [h1]
      · intro e; rw [c'.1] at e; cases e
      · simp; omega
    · simp only [post, c]
      exact ⟨pre, h1, h2, h3, h4, h5⟩
  | take =>
    by_cases c : canTake h.length = true
    · have hnil : h = [] := List.eq_nil_of_length_eq_zero ((can_take_iff h.length).mp c)
      simp only [post, c, ite_true]
      subst hnil
      refine ⟨pre, ?_, h2, h3, ?_, ?_⟩
      · simpa using h1
      · intro e; exact ⟨(h4 e).2, rfl⟩
      · simp
    · simp only [post, c]
      exact ⟨pre, h1, h2, h3, h4, h5⟩
  | judge pass =>
    refine ⟨pre ++ h, ?_, ?_, ?_, ?_, ?_⟩ <;> simp only [post]
    · simp [h1]
    · exact List.Sublist.append h2 List.filter_sublist
    · exact ((h3.append (List.filter_append_perm pass h).symm).trans (perm_mid ..))
    · intro e; simpa using (h4 e).2
    · exact h5
  | drop =>
    refine ⟨pre ++ h, ?_, ?_, ?_, ?_, ?_⟩ <;> simp only [post]
    · simp [h1]
    · exact h2.trans (List.sublist_append_left pre h)
    · have := h3.append (List.Perm.refl h)
      simpa [List.append_assoc] using this
    · intro e; simpa using (h4 e).2
    · exact h5
  | close =>
    cases o with
    | true =>
      refine ⟨pre ++ (h ++ w), ?_, ?_, ?_, ?_, ?_⟩ <;> simp [post, closeBox]
      · exact h1
      · exact h2.trans (List.sublist_append_left pre (h ++ w))
      · have := h3.append (List.Perm.refl (h ++ w))
        simpa [List.append_assoc] using this
    | false =>
      simp only [post]
      exact ⟨pre, h1, h2, h3, h4, h5⟩

/-- **Nothing is lost or doubled, and what is delivered is in order.** After
any sequence of sends, takes, verdicts, stops and a close. -/
theorem box_sound {M : Type} (bound : Nat) (ps : List (Post M)) :
    Sound bound (posts bound (Box.empty M) ps) := by
  suffices h : ∀ b : Box M, Sound bound b → Sound bound (posts bound b ps) from
    h _ ⟨[], by simp [Box.empty]⟩
  induction ps with
  | nil => intro b s; exact s
  | cons p rest ih => intro b s; exact ih _ (post_sound bound b p s)

/-- What was delivered is in the order accepted. -/
theorem delivered_in_order {M : Type} (bound : Nat) (ps : List (Post M)) :
    (posts bound (Box.empty M) ps).delivered.Sublist (posts bound (Box.empty M) ps).accepted := by
  have ⟨pre, h1, h2, _⟩ := box_sound bound ps
  rw [h1]
  exact h2.trans (List.sublist_append_left pre _)

/-- After the agent ended, every message that was accepted was delivered
once or returned once, and none waits or is held. -/
theorem closed_empties {M : Type} (bound : Nat) (ps : List (Post M)) :
    (posts bound (Box.empty M) ps).isOpen = false →
    (posts bound (Box.empty M) ps).accepted.Perm
      ((posts bound (Box.empty M) ps).delivered ++ (posts bound (Box.empty M) ps).returned) ∧
    (posts bound (Box.empty M) ps).held = [] ∧
    (posts bound (Box.empty M) ps).waiting = [] := by
  intro e
  have ⟨pre, h1, _, h3, h4, _⟩ := box_sound bound ps
  have ⟨a, b⟩ := h4 e
  refine ⟨?_, a, b⟩
  rw [h1, a, b]
  simpa using h3

/-- Ground witness for the two-step mail queue. -/
theorem box_ground :
    let b := posts 2 (Box.empty Nat)
      [.send 1, .send 2, .send 3, .take, .send 4, .judge (fun m => m != 2), .close, .send 5]
    b.accepted = [1, 2, 4] ∧ b.delivered = [1] ∧ b.returned = [2, 4] ∧ b.waiting = [] ∧
      b.held = [] := by
  decide

end Calculus.Mail
