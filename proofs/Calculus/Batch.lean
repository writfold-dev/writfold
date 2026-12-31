import Calculus.Turn
import Calculus.Term
/-!
# Several calls in one model step (#523, docs/rfcs/2026-12-18-subagents-and-tools.md)

A model step may ask for several calls. Each is judged, dispatched,
recorded and answered by the machine one call already obeys
(`Calculus.Turn.step` on the call's own phase, so every law of one call
holds at every position), and the next model request is output only when
every call of the step is answered and released. Answers are released in
the order the model wrote the calls, whatever order the calls finished in,
so the parent never sees which finished first. A step with more calls than
the limit is refused whole, and an interrupt closes every open call.
Call identities and wait tokens are parameters: the host assigns them.
-/
namespace Calculus.Batch

set_option linter.unusedSectionVars false

variable {α κ : Type} [DecidableEq α] [DecidableEq κ]

/-- The most calls one model step may hold, whatever the limit says. -/
def maxCalls : Nat := 32

/-- One position of a batch: not asked for yet, a call in one of its
phases, or an answered call whose result waits for its turn. -/
inductive Slot (α κ : Type) where
  | vacant
  | live (p : Turn.Phase α κ)
  | answered (c : α)
  deriving DecidableEq

/-- A batch: its calls' number, how many were released and each position. -/
structure State (α κ : Type) where
  size : Nat
  released : Nat
  slots : Nat → Slot α κ

/-- What happened to a batch. -/
inductive Input (α κ : Type) where
  | begin (n : Nat)
  | call (pos : Nat) (i : Turn.Input α κ)
  | next
  | interrupt

/-- What the engine must do next. -/
inductive Output (α κ : Type) where
  | reject
  | opened
  | oversized
  | call (o : Turn.Output α κ)
  | answered (c : α)
  | release (c : α)
  | wait
  | request
  | ended (e : Turn.Ended)

/-- No step in progress. -/
def empty : State α κ := ⟨0, 0, fun _ => .vacant⟩

/-- The batch with one position set. -/
def State.put (s : State α κ) (pos : Nat) (v : Slot α κ) : State α κ :=
  { s with slots := fun j => if j = pos then v else s.slots j }

/-- The model step asks for `n` calls: accepted when it is not empty, within
the limit and the capacity, and no step is in progress; otherwise refused
whole, never truncated. -/
def begin (s : State α κ) (n limit : Nat) : State α κ × Output α κ :=
  if s.size ≠ 0 ∨ n = 0 then (s, .reject)
  else if limit < n ∨ maxCalls < n then (s, .oversized)
  else (⟨n, 0, fun _ => .vacant⟩, .opened)

/-- Where one call's own answer lands: the position keeps the phase the
call's machine moved to, an answered call waits for its turn, and an end
closes the whole step. -/
def land (s : State α κ) (pos : Nat) (n : Turn.State α κ) :
    Turn.Output α κ → State α κ × Output α κ
  | .reject => (s, .reject)
  | .ended e => (empty, .ended e)
  | .refuse c => (s.put pos (.answered c), .answered c)
  | .release c => (s.put pos (.answered c), .answered c)
  | .judge c k => (s.put pos (.live n.phase), .call (.judge c k))
  | .askOperator c k => (s.put pos (.live n.phase), .call (.askOperator c k))
  | .dispatch c => (s.put pos (.live n.phase), .call (.dispatch c))
  | .record c k => (s.put pos (.live n.phase), .call (.record c k))
  | .judgePrompt _ => (s, .reject)
  | .request => (s, .reject)
  | .judgeStop _ => (s, .reject)
  | .resume => (s, .reject)

/-- One call's own machine moves, in the phase `p` the position holds. -/
def delegate (s : State α κ) (pos : Nat) (p : Turn.Phase α κ) (i : Turn.Input α κ) :
    State α κ × Output α κ :=
  land s pos (Turn.step ⟨p, 0⟩ i 0).1 (Turn.step ⟨p, 0⟩ i 0).2

/-- Something happened to the call at `pos`: only a call asked for may be
judged, and an answered call takes nothing more. -/
def call (s : State α κ) (pos : Nat) (i : Turn.Input α κ) : State α κ × Output α κ :=
  if s.size = 0 ∨ maxCalls < s.size ∨ s.size ≤ pos then (s, .reject)
  else match s.slots pos with
    | .answered _ => (s, .reject)
    | .vacant => match i with
      | .wants _ _ => delegate s pos .model i
      | _ => (s, .reject)
    | .live p => delegate s pos p i

/-- The next position in call order: released when answered, waited for
otherwise; past the last one the model is asked again. -/
def next (s : State α κ) : State α κ × Output α κ :=
  if s.size = 0 ∨ maxCalls < s.size ∨ s.size < s.released then (s, .reject)
  else if s.released = s.size then (empty, .request)
  else match s.slots s.released with
    | .answered c => ({ s with released := s.released + 1 }, .release c)
    | _ => (s, .wait)

/-- The operator's interrupt closes every open call of a step in progress. -/
def interrupt (s : State α κ) : State α κ × Output α κ :=
  if s.size = 0 then (s, .reject) else (empty, .ended .interrupted)

/-- The transition. `limit` bounds how many calls one step may ask for. -/
def step (s : State α κ) (i : Input α κ) (limit : Nat) : State α κ × Output α κ :=
  match i with
  | .begin n => begin s n limit
  | .call pos j => call s pos j
  | .next => next s
  | .interrupt => interrupt s

/-! ## Laws of one step -/

/-- A call's own answer that lands as a rejection leaves the batch unchanged. -/
theorem land_reject (s : State α κ) (pos : Nat) (n : Turn.State α κ) (o : Turn.Output α κ)
    (h : (land s pos n o).2 = .reject) : (land s pos n o).1 = s := by
  cases o <;> simp [land] at h ⊢

/-- A delegated call that is rejected leaves the batch unchanged. -/
theorem delegate_reject (s : State α κ) (pos : Nat) (p : Turn.Phase α κ) (i : Turn.Input α κ)
    (h : (delegate s pos p i).2 = .reject) : (delegate s pos p i).1 = s :=
  land_reject _ _ _ _ h

/-- An input that does not fit leaves the batch unchanged. -/
theorem reject_identity (s : State α κ) (i : Input α κ) (limit : Nat)
    (h : (step s i limit).2 = .reject) : (step s i limit).1 = s := by
  cases i <;> simp only [step, begin, call, next, interrupt] at h ⊢ <;>
    (repeat' split at h) <;> (repeat' split) <;> simp_all <;>
    first | exact delegate_reject _ _ _ _ h | skip

/-! ## Laws of one call at a position

Each position's call obeys `Calculus.Turn` itself: a position is either
rejected or moved by `Turn.step` on its own phase (a position not asked for
yet acts as the turn waiting on its model, and only for a `wants`). -/

/-- A call event is rejected untouched, or moves the position by its own machine. -/
theorem call_cases (s : State α κ) (pos : Nat) (i : Turn.Input α κ) :
    call s pos i = (s, .reject) ∨
    ∃ p, pos < s.size ∧
      (s.slots pos = .live p ∨ (s.slots pos = .vacant ∧ p = .model ∧ ∃ c k, i = .wants c k)) ∧
      call s pos i = delegate s pos p i := by
  unfold call
  split
  · exact .inl rfl
  · rename_i hg
    have hpos : pos < s.size := by omega
    rcases hs : s.slots pos with _ | p | c
    · cases i <;> simp
      exact Or.inr hpos
    · exact .inr ⟨p, hpos, .inl rfl, rfl⟩
    · simp

/-- A call's own answer reaches the engine only as the answer its machine gave. -/
theorem land_call {s : State α κ} {pos : Nat} {n : Turn.State α κ} {o o' : Turn.Output α κ}
    (h : (land s pos n o).2 = .call o') : o = o' := by
  cases o <;> simp [land] at h <;> simp_all

/-- A call runs only after the pre-tool site passed that very call, or the
operator approved it while it was asked about, under the token of its own
wait. -/
theorem dispatch_needs_pass (s : State α κ) (pos : Nat) (i : Turn.Input α κ) (limit : Nat)
    (c : α) (h : (step s (.call pos i) limit).2 = .call (.dispatch c)) :
    ∃ k, (s.slots pos = .live (.judging c k) ∧ i = .judged k .pass) ∨
         (s.slots pos = .live (.asking c k) ∧ i = .answered k true) := by
  rcases call_cases s pos i with hc | ⟨p, -, hp, hc⟩
  · simp [step, hc] at h
  · simp only [step, hc, delegate] at h
    obtain ⟨k, hk, -⟩ := Turn.dispatch_needs_pass ⟨p, 0⟩ i 0 c (land_call h)
    rcases hp with hp | ⟨-, hm, -⟩
    · rcases hk with ⟨h1, h2⟩ | ⟨h1, h2⟩
      · simp only at h1
        subst h1
        exact ⟨k, .inl ⟨hp, h2⟩⟩
      · simp only at h1
        subst h1
        exact ⟨k, .inr ⟨hp, h2⟩⟩
    · subst hm
      rcases hk with ⟨h1, -⟩ | ⟨h1, -⟩ <;> cases h1

/-- A call's machine refuses only a call being judged or asked about: by a
deny or its deadline, or by the operator's refusal or the deadline. -/
theorem refuse_cause (t : Turn.State α κ) (i : Turn.Input α κ) (limit : Nat) (c : α)
    (h : (Turn.step t i limit).2 = .refuse c) :
    ∃ k, (t.phase = .judging c k ∧ (i = .judged k .deny ∨ i = .expired k)) ∨
         (t.phase = .asking c k ∧ (i = .answered k false ∨ i = .expired k)) := by
  rcases t with ⟨p, b⟩
  cases p <;> cases i <;> (try (rename_i d; cases d)) <;>
    simp_all [Turn.step, Turn.judged, Turn.prompted, Turn.stop] <;> (repeat' split at h) <;> simp_all

/-- A call is answered only by its recorded result or by the refusal of a
call being judged (a deny or its deadline): the result of a call never
reaches the model before it was recorded. -/
theorem answered_cause (s : State α κ) (pos : Nat) (i : Turn.Input α κ) (limit : Nat) (c : α)
    (h : (step s (.call pos i) limit).2 = .answered c) :
    (∃ k, s.slots pos = .live (.settling c k) ∧ i = .recorded c) ∨
    (∃ k, s.slots pos = .live (.judging c k) ∧ (i = .judged k .deny ∨ i = .expired k)) ∨
    (∃ k, s.slots pos = .live (.asking c k) ∧ (i = .answered k false ∨ i = .expired k)) := by
  rcases call_cases s pos i with hc | ⟨p, -, hp, hc⟩
  · simp [step, hc] at h
  · simp only [step, hc, delegate] at h
    have hq : (Turn.step ⟨p, 0⟩ i 0).2 = .release c ∨ (Turn.step ⟨p, 0⟩ i 0).2 = .refuse c := by
      generalize (Turn.step ⟨p, 0⟩ i 0).2 = o at h
      cases o <;> simp [land] at h <;> simp_all
    rcases hp with hp | ⟨-, hm, c', k', hi⟩
    · rcases hq with hq | hq
      · obtain ⟨⟨k, hk⟩, hi⟩ := Turn.release_needs_record_step ⟨p, 0⟩ i 0 c hq
        simp only at hk
        subst hk
        exact .inl ⟨k, hp, hi⟩
      · obtain ⟨k, hk | hk⟩ := refuse_cause ⟨p, 0⟩ i 0 c hq
        · obtain ⟨h1, h2⟩ := hk
          simp only at h1
          subst h1
          exact .inr (.inl ⟨k, hp, h2⟩)
        · obtain ⟨h1, h2⟩ := hk
          simp only at h1
          subst h1
          exact .inr (.inr ⟨k, hp, h2⟩)
    · subst hm hi
      rcases hq with hq | hq <;> simp [Turn.step] at hq

/-- Which token a position waits on. -/
def awaited : Slot α κ → Option κ
  | .live p => Turn.awaited p
  | _ => none

/-- An answer or a deadline whose token is not the one the call waits on
changes nothing, at any position. -/
theorem verdict_needs_token (s : State α κ) (pos : Nat) (i : Turn.Input α κ) (limit : Nat)
    (a : κ) (ha : Turn.answers i = some a) (hw : awaited (s.slots pos) ≠ some a) :
    step s (.call pos i) limit = (s, .reject) := by
  rcases call_cases s pos i with hc | ⟨p, -, hp, hc⟩
  · simp [step, hc]
  · simp only [step, hc, delegate]
    have hw' : Turn.awaited p ≠ some a := by
      rcases hp with hp | ⟨-, hm, -⟩
      · simpa [awaited, hp] using hw
      · subst hm; simp [Turn.awaited]
    rw [Turn.verdict_needs_token ⟨p, 0⟩ i 0 a ha hw']
    rfl

/-- An undecided answer (a deadline, an `Ask`) never dispatches a call,
never hands a result over and never settles the turn. -/
theorem undecided_never_passes (s : State α κ) (pos : Nat) (i : Turn.Input α κ) (limit : Nat)
    (c : α) (hu : Turn.Undecided i) :
    (step s (.call pos i) limit).2 ≠ .call (.dispatch c) ∧
    (step s (.call pos i) limit).2 ≠ .release c ∧ (step s (.call pos i) limit).2 ≠ .request ∧
    (step s (.call pos i) limit).2 ≠ .ended .settled := by
  rcases call_cases s pos i with hc | ⟨p, -, hp, hc⟩
  · simp [step, hc]
  · simp only [step, hc, delegate]
    obtain ⟨h1, h2, h3, h4⟩ := Turn.undecided_never_passes ⟨p, 0⟩ i 0 c hu
    generalize (Turn.step ⟨p, 0⟩ i 0).2 = o at h1 h3 h4
    cases o <;> simp [land] <;> simp_all

/-- From a call being judged every input is rejected, asks the operator
about it, dispatches it, answers it with a refusal, or ends the step by an
interrupt: the model is never asked again with the call unanswered, and the
wait's deadline refuses it. -/
theorem every_call_answered (s : State α κ) (pos : Nat) (c : α) (k : κ) (i : Turn.Input α κ)
    (limit : Nat) (hg : ¬(s.size = 0 ∨ maxCalls < s.size ∨ s.size ≤ pos))
    (hs : s.slots pos = .live (.judging c k)) :
    (step s (.call pos i) limit = (s, .reject) ∨
     step s (.call pos i) limit = (s.put pos (.live (.asking c k)), .call (.askOperator c k)) ∨
     step s (.call pos i) limit = (s.put pos (.live (.running c)), .call (.dispatch c)) ∨
     step s (.call pos i) limit = (s.put pos (.answered c), .answered c) ∨
     step s (.call pos i) limit = (empty, .ended .interrupted)) ∧
    step s (.call pos (.expired k)) limit = (s.put pos (.answered c), .answered c) := by
  have hc (j : Turn.Input α κ) : step s (.call pos j) limit = delegate s pos (.judging c k) j := by
    simp [step, call, hg, hs]
  rw [hc, hc]
  refine ⟨?_, by simp [delegate, Turn.step, land]⟩
  have := (Turn.every_call_answered 0 c k i 0).1
  rcases this with ⟨h1, h2⟩ | ⟨h1, h2⟩ | ⟨h1, h2⟩ | ⟨h1, h2⟩ | ⟨h1, h2⟩
  · refine .inl ?_
    simp [delegate, land, h1]
  · refine .inr (.inl ?_)
    simp [delegate, land, h1, h2]
  · refine .inr (.inr (.inl ?_))
    simp [delegate, land, h1, h2]
  · refine .inr (.inr (.inr (.inl ?_)))
    simp [delegate, land, h1]
  · refine .inr (.inr (.inr (.inr ?_)))
    simp [delegate, land, h1]

/-! ## Laws of the step -/

/-- A step with more calls than the limit (or the capacity) is refused
whole, never truncated: the batch is unchanged and no call is opened. -/
theorem batch_refused_whole (s : State α κ) (n limit : Nat) (h : limit < n ∨ maxCalls < n) :
    (step s (.begin n) limit).1 = s ∧ (step s (.begin n) limit).2 ≠ .opened := by
  simp only [step, begin]
  split <;> simp_all

/-- What an accepted step is: not empty, within the limit and the capacity,
and no step was in progress. -/
theorem opened_bounded (s : State α κ) (n limit : Nat)
    (h : (step s (.begin n) limit).2 = .opened) :
    s.size = 0 ∧ 0 < n ∧ n ≤ limit ∧ n ≤ maxCalls ∧ (step s (.begin n) limit).1.size = n := by
  simp only [step, begin] at h ⊢
  by_cases h1 : s.size ≠ 0 ∨ n = 0
  · simp [h1] at h
  · by_cases h2 : limit < n ∨ maxCalls < n
    · simp [h1, h2] at h
    · simp only [h1, h2, ite_false]
      exact ⟨by omega, by omega, by omega, by omega, trivial⟩

/-- The operator's interrupt closes every open call of a step in progress:
nothing is left being judged, running or settling. -/
theorem interrupt_ends (s : State α κ) (limit : Nat) (h : s.size ≠ 0) :
    step s .interrupt limit = (empty, .ended .interrupted) ∧
    ∀ j p, (empty : State α κ).slots j ≠ .live p := by
  simp [step, interrupt, h, empty]

/-! ## Laws of every reachable batch -/

/-- What every reachable batch keeps: within the capacity and the limit,
released at most all, nothing at a position past the size, and every
released position answered. -/
structure Inv (limit : Nat) (s : State α κ) : Prop where
  cap : s.size ≤ maxCalls
  lim : s.size ≤ limit
  rel : s.released ≤ s.size
  vac : ∀ j, s.size ≤ j → s.slots j = .vacant
  ans : ∀ j, j < s.released → ∃ c, s.slots j = .answered c

/-- `Reach limit s`: some inputs from the empty batch reach `s`. -/
inductive Reach (limit : Nat) : State α κ → Prop where
  | start : Reach limit empty
  | next {s : State α κ} (i : Input α κ) : Reach limit s → Reach limit (step s i limit).1

/-- The empty batch keeps the invariant. -/
theorem inv_empty (limit : Nat) : Inv limit (empty : State α κ) :=
  ⟨by simp [empty], by simp [empty], by simp [empty], by simp [empty],
   by simp [empty]⟩

/-- Asking for a step's calls keeps the invariant. -/
theorem inv_begin {limit : Nat} {s : State α κ} (h : Inv limit s) (n : Nat) :
    Inv limit (begin s n limit).1 := by
  simp only [begin]
  split
  · exact h
  · split
    · exact h
    · rename_i h1 h2
      exact ⟨by simp_all [maxCalls], by simp_all, by simp, by simp, by simp⟩

/-- Moving a position that is not answered keeps the invariant. -/
theorem inv_put {limit : Nat} {s : State α κ} (h : Inv limit s) {pos : Nat} (hp : pos < s.size)
    (hn : ∀ c, s.slots pos ≠ .answered c) (v : Slot α κ) : Inv limit (s.put pos v) := by
  refine ⟨h.cap, h.lim, h.rel, ?_, ?_⟩
  · intro j hj
    have : j ≠ pos := by simp only [State.put] at hj; omega
    simp only [State.put, this, ite_false]
    exact h.vac j hj
  · intro j hj
    by_cases hjp : j = pos
    · subst hjp
      obtain ⟨c, hc⟩ := h.ans j hj
      exact absurd hc (hn c)
    · simp only [State.put, hjp, ite_false]
      exact h.ans j hj

/-- Landing a call's answer at a position that is not answered keeps the invariant. -/
theorem inv_land {limit : Nat} {s : State α κ} (h : Inv limit s) {pos : Nat}
    (hp : pos < s.size) (hn : ∀ c, s.slots pos ≠ .answered c) (n : Turn.State α κ)
    (o : Turn.Output α κ) : Inv limit (land s pos n o).1 := by
  cases o <;> simp only [land] <;>
    first | exact h | exact inv_empty _ | exact inv_put h hp hn _

/-- One step keeps a batch's invariant. -/
theorem inv_step {limit : Nat} {s : State α κ} (h : Inv limit s) (i : Input α κ) :
    Inv limit (step s i limit).1 := by
  cases i with
  | begin n => exact inv_begin h n
  | call pos j =>
    show Inv limit (call s pos j).1
    rcases call_cases s pos j with hc | ⟨p, hpos, hp, hc⟩
    · rw [hc]; exact h
    · rw [hc]
      refine inv_land h hpos (fun c hc' => ?_) _ _
      rcases hp with hp | ⟨hp, -⟩ <;> simp [hp] at hc'
  | next =>
    show Inv limit (next s).1
    unfold next
    split
    · exact h
    · rename_i hg
      split
      · exact inv_empty _
      · rename_i hr
        split
        · rename_i c hc
          refine ⟨h.cap, h.lim, by simp only; omega, h.vac, fun j hj => ?_⟩
          by_cases hjr : j = s.released
          · subst hjr; exact ⟨c, hc⟩
          · exact h.ans j (by simp only at hj; omega)
        · exact h
  | interrupt =>
    show Inv limit (interrupt s).1
    unfold interrupt
    split
    · exact h
    · exact inv_empty _

/-- Every reachable batch keeps its invariant: the capacity, the limit, the
released prefix of answered calls and nothing past the size. -/
theorem reach_inv {limit : Nat} {s : State α κ} (r : Reach limit s) : Inv limit s := by
  induction r with
  | start => exact inv_empty limit
  | next i _ ih => exact inv_step ih i

/-- A step is output only when every call of the step is answered and
released: no call is being judged, running or settling, and the model was
never asked again with a call open. -/
theorem request_needs_all_answered {limit : Nat} {s : State α κ} (r : Reach limit s)
    (i : Input α κ) (h : (step s i limit).2 = .request) :
    0 < s.size ∧ (∀ j, j < s.size → ∃ c, s.slots j = .answered c) ∧ ∀ j p, s.slots j ≠ .live p := by
  have hi := reach_inv r
  cases i with
  | begin n => simp only [step, begin] at h; split at h <;> (try split at h) <;> simp at h
  | call pos j =>
    rcases call_cases s pos j with hc | ⟨p, -, -, hc⟩
    · simp [step, hc] at h
    · simp only [step, hc, delegate] at h
      generalize (Turn.step ⟨p, 0⟩ j 0).2 = o at h
      cases o <;> simp [land] at h
  | interrupt => simp only [step, interrupt] at h; split at h <;> simp at h
  | next =>
    simp only [step, next] at h
    split at h
    · simp at h
    · rename_i hg
      split at h
      · rename_i hr
        refine ⟨by omega, fun j hj => hi.ans j (by omega), fun j p => ?_⟩
        by_cases hj : j < s.size
        · obtain ⟨c, hc⟩ := hi.ans j (by omega)
          simp [hc]
        · simp [hi.vac j (by omega)]
      · split at h <;> simp at h

/-- A batch never holds more calls than the limit or the capacity, and no
input changes that: a step that asks for more was refused whole
(`batch_refused_whole`), never truncated. -/
theorem batch_bounded {limit : Nat} {s : State α κ} (r : Reach limit s) (i : Input α κ) :
    s.size ≤ limit ∧ s.size ≤ maxCalls ∧
    (step s i limit).1.size ≤ limit ∧ (step s i limit).1.size ≤ maxCalls :=
  ⟨(reach_inv r).lim, (reach_inv r).cap, (inv_step (reach_inv r) i).lim,
   (inv_step (reach_inv r) i).cap⟩

/-! ## Release in call order -/

/-- A result is released only at the next position in call order: that
position is answered, every earlier one was released, and nothing else
moves. -/
theorem release_is_next (s : State α κ) (i : Input α κ) (limit : Nat) (c : α)
    (h : (step s i limit).2 = .release c) :
    i = .next ∧ s.released < s.size ∧ s.slots s.released = .answered c ∧
    (step s i limit).1 = { s with released := s.released + 1 } := by
  cases i with
  | begin n => simp only [step, begin] at h; split at h <;> (try split at h) <;> simp at h
  | call pos j =>
    rcases call_cases s pos j with hc | ⟨p, -, -, hc⟩
    · simp [step, hc] at h
    · simp only [step, hc, delegate] at h
      generalize (Turn.step ⟨p, 0⟩ j 0).2 = o at h
      cases o <;> simp [land] at h
  | interrupt => simp only [step, interrupt] at h; split at h <;> simp at h
  | next =>
    simp only [step, next] at h ⊢
    split at h
    · simp at h
    · rename_i hg
      split at h
      · simp at h
      · rename_i hr
        split at h
        · rename_i c' hc'
          simp only [Output.release.injEq] at h
          subst h
          simp [hc']
          refine ⟨by omega, ?_⟩
          simp [hg, hr]
        · simp at h

/-- A batch that waits for the next call in order, or asks the model again. -/
def Quiet (limit : Nat) (s : State α κ) : Prop :=
  (step s .next limit).2 = .wait ∨ (step s .next limit).2 = .request

/-- Two reachable batches asking for the same calls, with every call at the
same place, and both fully released, have released the same calls: the
release does not depend on the order in which the calls finished. -/
theorem release_in_call_order {limit : Nat} {s₁ s₂ : State α κ} (r₁ : Reach limit s₁)
    (r₂ : Reach limit s₂) (hs : s₁.size = s₂.size) (hp : ∀ j, s₁.slots j = s₂.slots j)
    (q₁ : (step s₁ .next limit).2 = .wait ∨ (step s₁ .next limit).2 = .request)
    (q₂ : (step s₂ .next limit).2 = .wait ∨ (step s₂ .next limit).2 = .request) :
    s₁.released = s₂.released := by
  have i₁ := reach_inv r₁
  have i₂ := reach_inv r₂
  have key : ∀ {a b : State α κ}, Inv limit a → Inv limit b → a.size = b.size →
      (∀ j, a.slots j = b.slots j) → Quiet limit a → b.released ≤ a.released := by
    intro a b ia ib hsz hpp qa
    refine Nat.le_of_not_lt fun hlt => ?_
    obtain ⟨c, hc⟩ := ib.ans a.released hlt
    have hac : a.slots a.released = .answered c := by rw [hpp]; exact hc
    have hne : a.released ≠ a.size := by have := ib.rel; omega
    unfold Quiet step next at qa
    have hg : ¬(a.size = 0 ∨ maxCalls < a.size ∨ a.size < a.released) := by
      have := ib.rel; have := ia.cap; omega
    simp only [hg, hne, hac, ite_false] at qa
    simp at qa
  have := key i₁ i₂ hs hp q₁
  have := key i₂ i₁ hs.symm (fun j => (hp j).symm) q₂
  omega

/-! ## Independence of calls in one batch, including verdict reads (#1748) -/

/-- Whether two calls in one batch are independent and may run together:
neither writes the whole box, neither writes a cell the other reads or
writes, and neither writes a cell the verdict on the other read. -/
def apart (aWritesBox bWritesBox writeWrite writeRead readWrite
    aWritesBVerdict bWritesAVerdict : Bool) : Bool :=
  !aWritesBox && !bWritesBox && !writeWrite && !writeRead && !readWrite &&
    !aWritesBVerdict && !bWritesAVerdict

/-- Independence is symmetric: swapping call A and call B preserves `apart`. -/
theorem apart_sym (aBox bBox ww wr rw av bv : Bool) :
    apart aBox bBox ww wr rw av bv = apart bBox aBox ww rw wr bv av := by
  simp only [apart]
  ac_rfl

/-- A command that may write its whole box runs alone in its tree: it is
never apart from any sibling call. -/
theorem write_command_runs_alone (aBox bBox ww wr rw av bv : Bool) :
    apart true bBox ww wr rw av bv = false ∧ apart aBox true ww wr rw av bv = false := by
  simp [apart]

/-- If either call writes a cell the other call's verdict read, they are
not apart and may not run in parallel. -/
theorem verdict_read_blocks_parallel (aBox bBox ww wr rw av bv : Bool) :
    apart aBox bBox ww wr rw true bv = false ∧ apart aBox bBox ww wr rw av true = false := by
  simp [apart]

/-- Soundness against `Calculus.Term.Cells`: when `apart` returns `true`
under sound overlap flags, the two operations satisfy `Calculus.Term.Apart`
and `Calculus.Term.Indep`, so their effects commute and neither alters the
other's verdict. -/
theorem apart_commutes {σ : Calculus.Term.Sig} {κ₀ ν₀ : Type}
    (M : Calculus.Term.Cells σ κ₀ ν₀) (o₁ o₂ : σ.Op)
    (aBox bBox ww wr rw av bv : Bool)
    (hww : ww = false → ∀ c, M.writes o₁ c → ¬ M.writes o₂ c)
    (hwr : wr = false → ∀ c, M.writes o₁ c → ¬ M.reads o₂ c)
    (hrw : rw = false → ∀ c, M.writes o₂ c → ¬ M.reads o₁ c)
    (hav : av = false → ∀ c, M.writes o₁ c → ¬ M.asks o₂ c)
    (hbv : bv = false → ∀ c, M.writes o₂ c → ¬ M.asks o₁ c)
    (h : apart aBox bBox ww wr rw av bv = true) :
    Calculus.Term.Apart M o₁ o₂ ∧
      (∀ a₁ a₂ w, M.apply o₂ a₂ (M.apply o₁ a₁ w) = M.apply o₁ a₁ (M.apply o₂ a₂ w)) ∧
      (∀ a₁ w, M.may (M.apply o₁ a₁ w) o₂ = M.may w o₂) ∧
      (∀ a₂ w, M.may (M.apply o₂ a₂ w) o₁ = M.may w o₁) := by
  simp only [apart, Bool.and_eq_true, Bool.not_eq_true'] at h
  obtain ⟨⟨⟨⟨⟨⟨_, _⟩, hww0⟩, hwr0⟩, hrw0⟩, hav0⟩, hbv0⟩ := h
  have hapart : Calculus.Term.Apart M o₁ o₂ := by
    refine ⟨fun c hc => ⟨hwr hwr0 c hc, hww hww0 c hc, hav hav0 c hc⟩,
      fun c hc => ⟨hrw hrw0 c hc, fun h1 => hww hww0 c h1 hc, hbv hbv0 c hc⟩⟩
  refine ⟨hapart,
    fun a₁ a₂ w => Calculus.Term.commute M hapart a₁ a₂ w,
    fun a₁ w => Calculus.Term.may_commute M hapart a₁ w,
    fun a₂ w => Calculus.Term.may_commute M (Calculus.Term.apart_symm M hapart) a₂ w⟩

end Calculus.Batch
