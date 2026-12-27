/-!
# Agents and messages: the laws that need no interleaving

A draft beside `docs/rfcs/2026-12-27-agents-and-messages.md`. Lean 4 core
only, no axioms, no `sorry`. `sh check.sh lean` checks it and its planted
mistakes (`mutants.py`).

What is here holds for any run of any length, and where agents are counted,
for any number of them:

1. `Handle`: what was started (a turn of a child, a task, a question) is
   started, ended and told at most once each, told only after it ended,
   its result never changes once it has one, and the result carries the
   last word that was applied before the end, however it ended. The kind is a field that no
   law reads, so the law is one law for every kind (#1745).
2. `Purse`: model requests summed over every agent of a tree, plus what was
   spent, are what the person granted, whatever is started, spent, given
   back and granted anew.
3. `Box`: an agent's queue, with the two steps the program has (a request
   takes what waits; the delivery site's verdict delivers or returns each).
   Every message that was accepted is delivered once or returned once;
   what is delivered is in the order accepted; the queue is bounded.
4. `Client`: with a `wait` that names one handle, "whichever ends first" is
   defined by no client; with a `wait` on a set it is.
5. `someone_free`: where an agent waits only for what it owns, some live
   agent waits for no live agent, for any number of agents.

What is NOT here, and why: that rights only narrow down the tree, that no
line of any agent changes what the judge reads, and that an agent's
history does not depend on its siblings' speed are statements about steps
of several agents between each other's lines. They are proved in
`OnPool.lean` beside this file, over the pool of the harness calculus
(`docs/rfcs/2026-12-26-harness-calculus/Term.lean`, section 10), and not
over a second relation invented here.
-/

namespace Agents

/-! ## 1. One lifecycle for what was started -/

/-- What was started. No law below reads it. -/
inductive Kind where
  | turn | task | question
  deriving DecidableEq, Repr

inductive Stage where
  | none | live | ended | told
  deriving DecidableEq, Repr

/-- How a thing ended. The kernel decides these four and no more. Why a
thing ended by itself without being settled (not settled, out of requests,
refused by the provider, or with a question to its owner) is the turn's own
kernel's to say and is carried beside. -/
inductive How where
  | settled   -- the stop site passed its end
  | unsettled -- it ended otherwise by itself
  | stopped   -- by its owner, or by its owner's end
  | lost      -- the host stopped while it was live
  deriving DecidableEq, Repr

/-- A result: how it ended, and its last word if it had said one. -/
structure Result where
  how : How
  said : Option Nat
  deriving DecidableEq, Repr

/-- What can be asked of a handle. An act that does not fit its stage is
refused and changes nothing. -/
inductive Act where
  | start
  | say (n : Nat)      -- its last word is applied
  | pass               -- the stop site passes its end
  | cease              -- it ends otherwise by itself
  | stop               -- by its owner, or by its owner's end
  | hostStopped        -- found live after a stop of the host
  | release            -- a request of the owner that carries the result leaves
  deriving DecidableEq, Repr

/-- One started thing: for a child, one turn of it. -/
structure Handle where
  kind : Kind
  stage : Stage
  said : Option Nat
  result : Option Result
  started : Nat
  ended : Nat
  told : Nat
  deriving DecidableEq, Repr

def fresh (k : Kind) : Handle := ⟨k, .none, none, none, 0, 0, 0⟩

def step (h : Handle) : Act → Handle
  | .start =>
    match h.stage with
    | .none => { h with stage := .live, started := h.started + 1 }
    | _ => h
  | .say n =>
    match h.stage with
    | .live => { h with said := some n }
    | _ => h
  | .pass =>
    match h.stage, h.said with
    | .live, some n =>
      { h with stage := .ended, result := some ⟨.settled, some n⟩, ended := h.ended + 1 }
    | _, _ => h
  | .cease =>
    match h.stage with
    | .live => { h with stage := .ended, result := some ⟨.unsettled, h.said⟩, ended := h.ended + 1 }
    | _ => h
  | .stop =>
    match h.stage with
    | .live => { h with stage := .ended, result := some ⟨.stopped, h.said⟩, ended := h.ended + 1 }
    | _ => h
  | .hostStopped =>
    match h.stage with
    | .live => { h with stage := .ended, result := some ⟨.lost, h.said⟩, ended := h.ended + 1 }
    | _ => h
  | .release =>
    match h.stage with
    | .ended => { h with stage := .told, told := h.told + 1 }
    | _ => h

def run (h : Handle) (acts : List Act) : Handle := acts.foldl step h

/-- A result that fits the handle: it carries what the handle had said, and
it is settled only if something was said. -/
def Fits (h : Handle) : Prop :=
  match h.result with
  | none => False
  | some r => r.said = h.said ∧ (r.how = .settled → h.said ≠ none)

/-- The counts that go with each stage. -/
def Ok (h : Handle) : Prop :=
  match h.stage with
  | .none => h.started = 0 ∧ h.ended = 0 ∧ h.told = 0 ∧ h.result = none ∧ h.said = none
  | .live => h.started = 1 ∧ h.ended = 0 ∧ h.told = 0 ∧ h.result = none
  | .ended => h.started = 1 ∧ h.ended = 1 ∧ h.told = 0 ∧ Fits h
  | .told => h.started = 1 ∧ h.ended = 1 ∧ h.told = 1 ∧ Fits h

theorem fresh_ok (k : Kind) : Ok (fresh k) := by
  simp [Ok, fresh]

theorem step_ok (h : Handle) (a : Act) (ok : Ok h) : Ok (step h a) := by
  obtain ⟨k, s, sd, r, n1, n2, n3⟩ := h
  cases a <;> cases s <;> cases sd <;> cases r <;> simp_all [Ok, Fits, step]

theorem run_ok (h : Handle) (acts : List Act) (ok : Ok h) : Ok (run h acts) := by
  induction acts generalizing h with
  | nil => exact ok
  | cons a rest ih => exact ih (step h a) (step_ok h a ok)

/-- **Once each.** Whatever is asked of a handle, in any order and any
number of times, it is started, ended and told at most once, and told only
if it ended. For every kind. -/
theorem once_each (k : Kind) (acts : List Act) :
    (run (fresh k) acts).started ≤ 1 ∧
    (run (fresh k) acts).ended ≤ (run (fresh k) acts).started ∧
    (run (fresh k) acts).told ≤ (run (fresh k) acts).ended := by
  have ok := run_ok (fresh k) acts (fresh_ok k)
  generalize run (fresh k) acts = h at ok
  obtain ⟨k', s, sd, r, n1, n2, n3⟩ := h
  cases s <;> simp_all [Ok]

/-- A thing that was told has a result. -/
theorem told_has_result (k : Kind) (acts : List Act) :
    (run (fresh k) acts).told = 1 → (run (fresh k) acts).result ≠ none := by
  have ok := run_ok (fresh k) acts (fresh_ok k)
  generalize run (fresh k) acts = h at ok
  obtain ⟨k', s, sd, r, n1, n2, n3⟩ := h
  cases s <;> cases r <;> simp_all [Ok, Fits]

/-- **What was said is kept.** Whatever is asked of a handle, a result it
has carries the last word that was applied before it ended, and is
settled only if a word was said: a stop of a turn that had said `w` tells
`w`. -/
theorem words_kept (k : Kind) (acts : List Act) (r : Result) :
    (run (fresh k) acts).result = some r →
      r.said = (run (fresh k) acts).said ∧
      (r.how = .settled → (run (fresh k) acts).said ≠ none) := by
  have ok := run_ok (fresh k) acts (fresh_ok k)
  generalize run (fresh k) acts = h at ok
  obtain ⟨k', s, sd, r', n1, n2, n3⟩ := h
  intro e
  cases s <;> simp_all [Ok, Fits]

def Over (h : Handle) : Prop := h.stage = .ended ∨ h.stage = .told

theorem step_keeps (h : Handle) (a : Act) (over : Over h) :
    Over (step h a) ∧ (step h a).result = h.result ∧ (step h a).said = h.said := by
  obtain ⟨k, s, sd, r, n1, n2, n3⟩ := h
  cases a <;> cases s <;> cases sd <;> simp_all [Over, step]

/-- **The result is fixed.** Once a thing has ended, nothing that is asked
of it afterwards changes what it ended with: a stop after its end was
passed does not turn a settled report into "stopped", and a word that
comes after the end is not added. -/
theorem result_fixed (h : Handle) (acts : List Act) (over : Over h) :
    (run h acts).result = h.result := by
  induction acts generalizing h with
  | nil => rfl
  | cons a rest ih =>
    have keeps := step_keeps h a over
    show (run (step h a) rest).result = h.result
    rw [ih (step h a) keeps.1, keeps.2.1]

/-- The ground case behind #1821: a child says its last word, the stop
site passes it, then its owner's turn is stopped. The owner is told the
settled report. -/
theorem report_survives_stop :
    (run (fresh .turn) [.start, .say 7, .pass, .stop, .release]).result
      = some ⟨.settled, some 7⟩ := by
  decide

/-- Its neighbour: the last word was said and the stop site had not passed
it when the stop came. The owner is told that it was stopped, and what it
had said. -/
theorem words_survive_stop :
    (run (fresh .turn) [.start, .say 7, .stop, .release]).result = some ⟨.stopped, some 7⟩ := by
  decide

/-- The kind changes nothing: two handles that differ only in kind go
through the same stages. -/
theorem kind_blind (k k' : Kind) (acts : List Act) :
    (run (fresh k) acts).stage = (run (fresh k') acts).stage ∧
    (run (fresh k) acts).result = (run (fresh k') acts).result := by
  suffices h : ∀ (a b : Handle), a.stage = b.stage → a.result = b.result → a.said = b.said →
      (run a acts).stage = (run b acts).stage ∧ (run a acts).result = (run b acts).result from
    h _ _ rfl rfl rfl
  induction acts with
  | nil => intro a b hs hr _; exact ⟨hs, hr⟩
  | cons act rest ih =>
    intro a b hs hr hd
    obtain ⟨_, s, sd, _, _, _, _⟩ := a
    obtain ⟨_, s', sd', _, _, _, _⟩ := b
    simp only at hs hr hd
    subst hs; subst hr; subst hd
    apply ih <;> cases act <;> cases s <;> cases sd <;> simp [step]

/-! ## 2. Fuel over a tree of any size -/

def sumTo : Nat → (Nat → Nat) → Nat
  | 0, _ => 0
  | n + 1, f => sumTo n f + f n

def set (f : Nat → Nat) (i v : Nat) : Nat → Nat := fun j => if j = i then v else f j

theorem sumTo_set_ge (n : Nat) (f : Nat → Nat) (i v : Nat) (h : n ≤ i) :
    sumTo n (set f i v) = sumTo n f := by
  induction n with
  | zero => rfl
  | succ m ih =>
    have hm : m ≠ i := by omega
    simp [sumTo, set, hm, ih (by omega)]

theorem sumTo_set (n : Nat) (f : Nat → Nat) (i v : Nat) (h : i < n) :
    sumTo n (set f i v) + f i = sumTo n f + v := by
  induction n with
  | zero => omega
  | succ m ih =>
    by_cases hm : m = i
    · subst hm
      have same := sumTo_set_ge m f m v (Nat.le_refl m)
      simp [sumTo, set, same]
      omega
    · have below := ih (by omega)
      simp [sumTo, set, hm]
      omega

/-- Every agent's requests left, what the tree has spent, and what the
person has granted it in all. Agents are numbered as they start; `next` is
how many there are. -/
structure Purse where
  next : Nat
  fuel : Nat → Nat
  spent : Nat
  granted : Nat

def total (p : Purse) : Nat := sumTo p.next p.fuel + p.spent

inductive Move : Purse → Purse → Prop where
  /-- A turn of a child is started, or continued, with `g` of the requests
  of the agent that starts it. -/
  | start (p : Purse) (parent g : Nat) (hp : parent < p.next) (hg : g ≤ p.fuel parent) :
      Move p ⟨p.next + 1, set (set p.fuel parent (p.fuel parent - g)) p.next g, p.spent, p.granted⟩
  /-- One model request. -/
  | spend (p : Purse) (a : Nat) (ha : a < p.next) (hf : 0 < p.fuel a) :
      Move p ⟨p.next, set p.fuel a (p.fuel a - 1), p.spent + 1, p.granted⟩
  /-- A turn that ended gives back what it did not use, to whoever owns it
  then: its starter, or after a hand-over its new owner. -/
  | back (p : Purse) (child parent : Nat) (hc : child < p.next) (hp : parent < p.next)
      (ne : child ≠ parent) :
      Move p ⟨p.next, set (set p.fuel child 0) parent (p.fuel parent + p.fuel child), p.spent,
        p.granted⟩
  /-- The person's word grants the root `n` more. What its children hold
  stays theirs. -/
  | grant (p : Purse) (n : Nat) (h : 0 < p.next) :
      Move p ⟨p.next, set p.fuel 0 (p.fuel 0 + n), p.spent, p.granted + n⟩

theorem move_total (p q : Purse) (m : Move p q) : total q + p.granted = total p + q.granted := by
  cases m with
  | start parent g hp hg =>
    have h1 := sumTo_set p.next p.fuel parent (p.fuel parent - g) hp
    have h2 := sumTo_set_ge p.next (set p.fuel parent (p.fuel parent - g)) p.next g (Nat.le_refl _)
    simp only [total, sumTo, h2]
    simp [set]
    omega
  | spend a ha hf =>
    have h1 := sumTo_set p.next p.fuel a (p.fuel a - 1) ha
    simp only [total]
    omega
  | back child parent hc hp ne =>
    have h1 := sumTo_set p.next p.fuel child 0 hc
    have h2 := sumTo_set p.next (set p.fuel child 0) parent (p.fuel parent + p.fuel child) hp
    have h3 : set p.fuel child 0 parent = p.fuel parent := by
      simp [set]; intro h; exact absurd h.symm ne
    simp only [total]
    omega
  | grant n h =>
    have h1 := sumTo_set p.next p.fuel 0 (p.fuel 0 + n) h
    simp only [total]
    omega

inductive Moves : Purse → Purse → Prop where
  | none (p : Purse) : Moves p p
  | more (p q r : Purse) : Moves p q → Move q r → Moves p r

/-- **Fuel is conserved** over a tree with any number of agents, at any
depth, through any number of starts, requests, returns and grants: what
the agents hold and what was spent is what the person granted. No start
makes a request, none is lost when a turn ends or changes its owner, and
a new grant takes nothing from a child that still works. -/
theorem fuel_conserved (p q : Purse) (ms : Moves p q) (even : total p = p.granted) :
    total q = q.granted := by
  induction ms with
  | none => exact even
  | more q r _ m ih =>
    have h := move_total q r m
    omega

/-- So a tree never makes more requests than the person granted. -/
theorem never_more (root : Nat) (q : Purse) (ms : Moves ⟨1, set (fun _ => 0) 0 root, 0, root⟩ q) :
    q.spent ≤ q.granted := by
  have h := fuel_conserved _ q ms (by simp [total, sumTo, set])
  simp [total] at h
  omega

/-! ## 3. A queue: once, in order, bounded

The program has two steps where a first draft had one: a request *takes*
what waits and holds it for the delivery site, and the site's verdict on
each held message then *delivers* it or returns it. A stop may fall
between the two. -/

structure Box (M : Type) where
  accepted : List M
  waiting : List M
  held : List M
  delivered : List M
  returned : List M
  isOpen : Bool

def Box.empty (M : Type) : Box M := ⟨[], [], [], [], [], true⟩

inductive Post (M : Type) where
  | send (m : M)              -- somebody tells this agent something
  | take                      -- the agent's next request takes what waits
  | judge (pass : M → Bool)   -- the delivery site's verdict on each held message
  | drop                      -- a stop drops the held request; the agent lives on
  | close                     -- the agent has ended for good

def post {M : Type} (bound : Nat) (b : Box M) : Post M → Box M
  | .send m =>
    if b.isOpen = true ∧ b.waiting.length < bound then
      { b with accepted := b.accepted ++ [m], waiting := b.waiting ++ [m] }
    else b                                   -- refused: the sender is told
  | .take => if b.held = [] then { b with held := b.waiting, waiting := [] } else b
  | .judge pass =>
    { b with delivered := b.delivered ++ b.held.filter pass,
             returned := b.returned ++ b.held.filter (fun m => !pass m), held := [] }
  | .drop => { b with returned := b.returned ++ b.held, held := [] }
  | .close =>
    if b.isOpen = true then
      { b with returned := b.returned ++ (b.held ++ b.waiting), held := [], waiting := [],
               isOpen := false }
    else b

def posts {M : Type} (bound : Nat) (b : Box M) (ps : List (Post M)) : Box M :=
  ps.foldl (post bound) b

/-- `pre` is what was accepted and has met its fate. It is exactly what was
delivered and what was returned, each once; what was delivered is in the
order accepted; what was accepted after it is held or waits. -/
def Sound {M : Type} (bound : Nat) (b : Box M) : Prop :=
  ∃ pre, b.accepted = pre ++ (b.held ++ b.waiting) ∧ b.delivered.Sublist pre ∧
    pre.Perm (b.delivered ++ b.returned) ∧
    (b.isOpen = false → b.held = [] ∧ b.waiting = []) ∧ b.waiting.length ≤ bound

theorem perm_mid {M : Type} (d r f g : List M) :
    ((d ++ r) ++ (f ++ g)).Perm ((d ++ f) ++ (r ++ g)) := by
  rw [List.append_assoc, List.append_assoc]
  apply List.Perm.append_left
  rw [← List.append_assoc, ← List.append_assoc]
  exact List.Perm.append_right _ List.perm_append_comm

theorem post_sound {M : Type} (bound : Nat) (b : Box M) (p : Post M) (s : Sound bound b) :
    Sound bound (post bound b p) := by
  obtain ⟨acc, w, h, d, r, o⟩ := b
  obtain ⟨pre, h1, h2, h3, h4, h5⟩ := s
  simp only at h1 h2 h3 h4 h5
  cases p with
  | send m =>
    by_cases c : o = true ∧ w.length < bound
    · refine ⟨pre, ?_, ?_, ?_, ?_, ?_⟩ <;> simp [post, c]
      · simp [h1]
      · exact h2
      · exact h3
      · omega
    · simp only [post, c, ite_false]
      exact ⟨pre, h1, h2, h3, h4, h5⟩
  | take =>
    by_cases c : h = []
    · subst c
      refine ⟨pre, ?_, ?_, ?_, ?_, ?_⟩ <;> simp [post]
      · simpa using h1
      · exact h2
      · exact h3
      · intro e; exact (h4 e).2
    · simp only [post, c, ite_false]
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
      refine ⟨pre ++ (h ++ w), ?_, ?_, ?_, ?_, ?_⟩ <;> simp [post]
      · exact h1
      · exact h2.trans (List.sublist_append_left pre (h ++ w))
      · have := h3.append (List.Perm.refl (h ++ w))
        simpa [List.append_assoc] using this
    | false =>
      simp only [post]
      exact ⟨pre, h1, h2, h3, h4, h5⟩

/-- **Nothing is lost or doubled, and what is delivered is in order.** After
any sequence of sends, requests, verdicts, stops and an end. -/
theorem box_sound {M : Type} (bound : Nat) (ps : List (Post M)) :
    Sound bound (posts bound (Box.empty M) ps) := by
  suffices h : ∀ b : Box M, Sound bound b → Sound bound (posts bound b ps) from
    h _ ⟨[], by simp [Box.empty]⟩
  induction ps with
  | nil => intro b s; exact s
  | cons p rest ih => intro b s; exact ih _ (post_sound bound b p s)

/-- What was delivered is in the order accepted: between any two senders'
messages to one agent, the order is the order they were accepted in. -/
theorem delivered_in_order {M : Type} (bound : Nat) (ps : List (Post M)) :
    (posts bound (Box.empty M) ps).delivered.Sublist (posts bound (Box.empty M) ps).accepted := by
  have ⟨pre, h1, h2, _⟩ := box_sound bound ps
  rw [h1]
  exact h2.trans (List.sublist_append_left pre _)

/-- After the agent ended, every message that was accepted was delivered
once or returned once, and none waits or is held. -/
theorem ended_accounts_for_all {M : Type} (bound : Nat) (ps : List (Post M)) :
    (posts bound (Box.empty M) ps).isOpen = false →
    (posts bound (Box.empty M) ps).accepted.Perm
      ((posts bound (Box.empty M) ps).delivered ++ (posts bound (Box.empty M) ps).returned) := by
  intro e
  have ⟨pre, h1, _, h3, h4, _⟩ := box_sound bound ps
  have ⟨a, b⟩ := h4 e
  rw [h1, a, b]
  simpa using h3

/-- The ground case: a full queue refuses, a verdict returns one of two
held messages, an end returns what waits, a send after the end is refused. -/
theorem box_ground :
    let b := posts 2 (Box.empty Nat)
      [.send 1, .send 2, .send 3, .take, .send 4, .judge (fun m => m != 2), .close, .send 5]
    b.accepted = [1, 2, 4] ∧ b.delivered = [1] ∧ b.returned = [2, 4] ∧ b.waiting = [] ∧
      b.held = [] := by
  decide

/-! ## 4. Why `wait` names a set -/

/-- A client that learns which of two children ended first. `waitOne h k`
goes on with `k` once child `h` has ended; `waitAny k` goes on with
whichever ended. -/
inductive Client where
  | answer (child : Bool)
  | waitOne (h : Bool) (k : Client)
  | waitAny (k : Bool → Client)

/-- A world in which child `e` ends and the other never does. `none`: the
client waits for ever. -/
def answers (e : Bool) : Client → Option Bool
  | .answer c => some c
  | .waitOne h k => if h = e then answers e k else none
  | .waitAny k => answers e (k e)

def OnlyOne : Client → Prop
  | .answer _ => True
  | .waitOne _ k => OnlyOne k
  | .waitAny _ => False

/-- **`wait` on one handle cannot say who ended first.** No client built
from `waitOne` names the child that ended in both worlds: it must choose
whom to wait for before it knows, and in one world that child never ends. -/
theorem wait_one_cannot_first (c : Client) (one : OnlyOne c) :
    ¬ (answers true c = some true ∧ answers false c = some false) := by
  induction c with
  | answer child => cases child <;> simp [answers]
  | waitOne h k ih =>
    cases h
    · simp [answers]
    · simp [answers]
  | waitAny k _ => exact absurd one (by simp [OnlyOne])

/-- With `wait` on a set, one line does it. -/
theorem wait_any_first (e : Bool) : answers e (.waitAny .answer) = some e := rfl

/-! ## 5. Waiting never forms a ring -/

/-- Among a list that is not empty, one is deepest. -/
theorem deepest {ι : Type} (depth : ι → Nat) (live : List ι) (some : live ≠ []) :
    ∃ i, i ∈ live ∧ ∀ j, j ∈ live → depth j ≤ depth i := by
  induction live with
  | nil => exact absurd rfl some
  | cons a rest ih =>
    cases rest with
    | nil => exact ⟨a, List.mem_cons_self .., fun j hj => by simp at hj; subst hj; exact Nat.le_refl _⟩
    | cons b more =>
      have ⟨i, hi, top⟩ := ih (by simp)
      by_cases h : depth i ≤ depth a
      · refine ⟨a, List.mem_cons_self .., fun j hj => ?_⟩
        cases hj with
        | head => exact Nat.le_refl _
        | tail _ hj => exact Nat.le_trans (top j hj) h
      · refine ⟨i, List.mem_cons_of_mem _ hi, fun j hj => ?_⟩
        cases hj with
        | head => omega
        | tail _ hj => exact top j hj

/-- **Somebody is free.** Any number of agents, any depth of the tree. If
an agent waits only for what it owns (`down`: whom it waits for is deeper
than it), then among the agents that live, one waits for none that lives:
its own next step does not depend on another agent. So no set of agents
waits in a ring, whatever the interleaving. -/
theorem someone_free {ι : Type} (depth : ι → Nat) (waits : ι → ι → Prop)
    (down : ∀ i j, waits i j → depth i < depth j)
    (live : List ι) (some : live ≠ []) :
    ∃ i, i ∈ live ∧ ∀ j, j ∈ live → ¬ waits i j := by
  have ⟨i, hi, top⟩ := deepest depth live some
  refine ⟨i, hi, fun j hj hw => ?_⟩
  have h₁ := down i j hw
  have h₂ := top j hj
  omega

/-- The tree gives `down`: an owner is less deep than its member (by one
at a start, by more after a hand-over to an owner further up), and a wait
names a member. -/
theorem owner_waits_down {ι : Type} (owner : ι → Option ι) (depth : ι → Nat)
    (waits : ι → ι → Prop)
    (tree : ∀ j p, owner j = some p → depth p < depth j)
    (owned : ∀ i j, waits i j → owner j = some i) :
    ∀ i j, waits i j → depth i < depth j := by
  intro i j hw
  exact tree j i (owned i j hw)

/-- What the law forbids, as a ground case: a child that waits for its
parent while its parent waits for it. Nobody is free. -/
theorem ring_is_stuck :
    let waits : Bool → Bool → Prop := fun i j => i ≠ j
    ¬ ∃ i, i ∈ [true, false] ∧ ∀ j, j ∈ [true, false] → ¬ waits i j := by
  intro waits h
  have ⟨i, _, free⟩ := h
  cases i
  · exact free true (by simp) (by simp [waits])
  · exact free false (by simp) (by simp [waits])

end Agents
