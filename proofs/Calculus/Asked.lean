import Calculus.Word
/-!
# The operator queue (#546)

`docs/rfcs/2026-12-18-operator-decisions.md`, "The box". The engine holds
one queue of requests to the operator. The first request is the one shown.
A request is raised at the back; an answer takes a request only if it names
the first; an agent's end withdraws that agent's requests and no others.
Identities are host-assigned and never reused.
-/
namespace Calculus.Asked

/-- A request: its host-assigned identity and the agent that raised it. -/
structure Req where
  id : Nat
  agent : Nat

/-- Whether an answer naming `id` takes the request in front. -/
def takes (front : Option Nat) (id : Nat) : Bool :=
  match front with
  | some first => first == id
  | none => false

/-- Where a request raised onto a queue of `len` requests goes. -/
def raiseAt (len : Nat) : Nat := len

/-- Whether a request of agent `owner` stays when `agent` ends. -/
def keeps (owner agent : Nat) : Bool := owner != agent

/-- Raise: the request goes in at `raiseAt`. -/
def raise (q : List Req) (r : Req) : List Req :=
  q.take (raiseAt q.length) ++ [r] ++ q.drop (raiseAt q.length)

/-- Answer: the request in front is taken if the answer names it. -/
def answer (q : List Req) (id : Nat) : List Req × Option Req :=
  match q with
  | [] => ([], none)
  | r :: rest => if takes (some r.id) id then (rest, some r) else (r :: rest, none)

/-- Withdraw: an agent's requests go; the others keep their order. -/
def withdraw (q : List Req) (agent : Nat) : List Req :=
  q.filter (fun r => keeps r.agent agent)

/-- An answer takes a request only if it names the first in the queue;
otherwise the queue is unchanged. -/
theorem answer_needs_front (q : List Req) (id : Nat) :
    (∀ r, (answer q id).2 = some r → q.head? = some r ∧ takes (some r.id) id = true) ∧
    ((answer q id).2 = none → (answer q id).1 = q) := by
  cases q with
  | nil => simp [answer]
  | cons r rest =>
    unfold answer
    by_cases h : takes (some r.id) id = true
    · simp only [h, ite_true]
      refine ⟨?_, by simp⟩
      intro s hs
      have hsr : r = s := by simpa using hs
      subst hsr
      exact ⟨by simp, h⟩
    · simp only [h]
      exact ⟨by simp, fun _ => rfl⟩

/-- A request is raised at the back, so raising onto a non-empty queue
leaves its first request first. -/
theorem front_is_stable (q : List Req) (r : Req) (h : q ≠ []) :
    raiseAt q.length = q.length ∧ (raise q r).head? = q.head? := by
  refine ⟨rfl, ?_⟩
  cases q with
  | nil => exact absurd rfl h
  | cons a rest => simp [raise, raiseAt]

/-- What the queue went through. -/
inductive Op where
  | raise (r : Req)
  | answer (id : Nat)
  | withdraw (agent : Nat)

/-- A run: the queue, every request raised (in order), every request taken
(in order). -/
structure Run where
  queue : List Req
  raised : List Req
  taken : List Req

def Run.step (s : Run) : Op → Run
  | .raise r => { s with queue := raise s.queue r, raised := s.raised ++ [r] }
  | .answer id =>
    match (answer s.queue id).2 with
    | some r => { s with queue := (answer s.queue id).1, taken := s.taken ++ [r] }
    | none => s
  | .withdraw a => { s with queue := withdraw s.queue a }

def Run.exec (s : Run) (ops : List Op) : Run := ops.foldl Run.step s

def Run.init : Run := { queue := [], raised := [], taken := [] }

/-- Taken, then still queued, is always a thinning of what was raised, in
order. -/
def Run.Inv (s : Run) : Prop := List.Sublist (s.taken ++ s.queue) s.raised

/-- Each operation keeps the invariant. -/
theorem Run.inv_step (s : Run) (o : Op) (h : s.Inv) : (s.step o).Inv := by
  unfold Run.Inv at *
  cases o with
  | raise r =>
    simp only [Run.step, raise, raiseAt, List.take_length, List.drop_length, List.append_nil]
    rw [← List.append_assoc]
    exact h.append (List.Sublist.refl _)
  | answer id =>
    simp only [Run.step]
    cases q : s.queue with
    | nil => simpa [answer, q] using h
    | cons r rest =>
      by_cases ht : takes (some r.id) id = true
      · simp only [answer, ht, ite_true]
        rw [q] at h
        simpa [List.append_assoc] using h
      · simp only [answer, ht]
        simpa [q] using h
  | withdraw a =>
    simp only [Run.step, withdraw]
    exact (List.filter_sublist).append_left _ |>.trans h

/-- A whole list of operations keeps the invariant. -/
theorem Run.inv_exec (ops : List Op) : ∀ s : Run, s.Inv → (s.exec ops).Inv := by
  induction ops with
  | nil => intro s h; exact h
  | cons o rest ih => intro s h; exact ih _ (Run.inv_step s o h)

/-- The empty run holds the invariant. -/
theorem Run.inv_init : Run.init.Inv := by simp [Run.Inv, Run.init]

/-- In every trace, the requests taken by an answer are in the order they
were raised. -/
theorem answered_in_queue_order (ops : List Op) :
    List.Sublist ((Run.init.exec ops).taken) ((Run.init.exec ops).raised) := by
  have h := Run.inv_exec ops _ Run.inv_init
  exact (List.sublist_append_left _ _).trans h

/-- Where identities are never reused, a request is taken at most once. -/
theorem one_answer (ops : List Op)
    (hnew : ((Run.init.exec ops).raised.map Req.id).Nodup) :
    ((Run.init.exec ops).taken.map Req.id).Nodup := by
  have h := Run.inv_exec ops _ Run.inv_init
  have hn : ((Run.init.exec ops).taken ++ (Run.init.exec ops).queue).map Req.id |>.Nodup :=
    hnew.sublist (h.map _)
  rw [List.map_append] at hn
  exact (List.nodup_append.1 hn).1

/-- Withdrawing removes exactly one agent's requests and keeps the order of
the rest. -/
theorem withdraw_only_theirs (q : List Req) (a : Nat) :
    (∀ r ∈ withdraw q a, keeps r.agent a = true ∧ r.agent ≠ a) ∧
    (∀ r ∈ q, r.agent ≠ a → r ∈ withdraw q a) ∧
    List.Sublist (withdraw q a) q := by
  refine ⟨?_, ?_, List.filter_sublist⟩
  · intro r hr
    simp only [withdraw, List.mem_filter] at hr
    exact ⟨hr.2, by simpa [keeps] using hr.2⟩
  · intro r hr hne
    simp only [withdraw, List.mem_filter]
    exact ⟨hr, by simpa [keeps] using hne⟩

/-! ## The `ask` tool (#549) -/

/-- Whether an `ask` call is well formed: two to four options, distinct
non-empty labels of at most 60 cells, option lines of at most 160 and a
question of 1 to 300. A malformed call is refused whole. -/
def shape (options : Nat) (distinct : Bool) (labelMin labelMax saysMax question : Nat) : Bool :=
  decide (2 ≤ options) && decide (options ≤ 4) && distinct && decide (labelMin ≠ 0) &&
    decide (labelMax ≤ 60) && decide (saysMax ≤ 160) && decide (question ≠ 0) &&
    decide (question ≤ 300)

/-- Whether option `pick` (from 1) may follow `previous` (0 for the first). -/
def pickOk (options previous pick : Nat) : Bool := decide (previous < pick) && decide (pick ≤ options)

/-- Whether `picks` chosen options are a whole choice. -/
def countOk (many : Bool) (picks : Nat) : Bool :=
  if many then decide (1 ≤ picks) else decide (picks = 1)

/-- Whether a typed answer of `len` bytes may be recorded. -/
def typedOk (offered : Bool) (len : Nat) : Bool := offered && decide (1 ≤ len)

/-- A well formed call is exactly one with two to four options, distinct
non-empty labels, and every length within its bound. -/
theorem shape_bounds (options : Nat) (distinct : Bool) (lmin lmax smax q : Nat) :
    shape options distinct lmin lmax smax q = true ↔
      (2 ≤ options ∧ options ≤ 4 ∧ distinct = true ∧ lmin ≠ 0 ∧ lmax ≤ 60 ∧ smax ≤ 160 ∧
        q ≠ 0 ∧ q ≤ 300) := by
  simp only [shape, Bool.and_eq_true, decide_eq_true_eq]
  constructor
  · rintro ⟨⟨⟨⟨⟨⟨⟨a, b⟩, c⟩, d⟩, e⟩, f⟩, g⟩, h⟩
    exact ⟨a, b, c, d, e, f, g, h⟩
  · rintro ⟨a, b, c, d, e, f, g, h⟩
    exact ⟨⟨⟨⟨⟨⟨⟨a, b⟩, c⟩, d⟩, e⟩, f⟩, g⟩, h⟩

/-- A pick follows the one before it, within the options offered. -/
theorem pick_in_range (options previous pick : Nat) :
    pickOk options previous pick = true ↔ previous < pick ∧ pick ≤ options := by
  simp [pickOk]

/-- A single choice names exactly one option and several name at least one. -/
theorem count_whole (many : Bool) (picks : Nat) :
    countOk many picks = true ↔ (many = false → picks = 1) ∧ (many = true → 1 ≤ picks) := by
  cases many <;> simp [countOk]

/-- A typed answer is recorded only where typing was offered, and never empty. -/
theorem typed_only_offered (offered : Bool) (len : Nat) :
    typedOk offered len = true ↔ offered = true ∧ 1 ≤ len := by
  simp [typedOk]

/-- A choice: the options picked (counted from 1), or a typed answer. -/
inductive Pick where
  | chose (picks : List Nat)
  | typed (len : Nat)

/-- Whether every pick follows the one before it, each in range. -/
def chain (options previous : Nat) : List Nat → Bool
  | [] => true
  | p :: rest => pickOk options previous p && chain options p rest

/-- Whether a choice may be recorded for a question. -/
def accepts (options : Nat) (many typed : Bool) : Pick → Bool
  | .chose picks => countOk many picks.length && chain options 0 picks
  | .typed len => typedOk typed len

/-- Every pick of an accepted choice was offered, in strictly increasing
order, a single choice names exactly one and several at least one; a typed
answer is accepted only where typing was offered. -/
theorem answer_within_options (options : Nat) (many typed : Bool) (picks : List Nat)
    (len : Nat) :
    (accepts options many typed (.chose picks) = true →
      picks ≠ [] ∧ (many = false → picks.length = 1) ∧
      (∀ p ∈ picks, 1 ≤ p ∧ p ≤ options) ∧ picks.Pairwise (· < ·)) ∧
    (accepts options many typed (.typed len) = true → typed = true ∧ 1 ≤ len) := by
  have chain_ok : ∀ (ps : List Nat) (prev : Nat), chain options prev ps = true →
      (∀ p ∈ ps, prev < p ∧ p ≤ options) ∧ (prev :: ps).Pairwise (· < ·) := by
    intro ps
    induction ps with
    | nil => intro prev _; simp
    | cons p rest ih =>
      intro prev h
      simp only [chain, pickOk, Bool.and_eq_true, decide_eq_true_eq] at h
      obtain ⟨⟨h1, h2⟩, h3⟩ := h
      obtain ⟨hall, hpw⟩ := ih p h3
      refine ⟨?_, ?_⟩
      · intro q hq
        rcases List.mem_cons.1 hq with rfl | hq
        · exact ⟨h1, h2⟩
        · obtain ⟨a, b⟩ := hall q hq
          exact ⟨Nat.lt_trans h1 a, b⟩
      · refine List.pairwise_cons.2 ⟨?_, hpw⟩
        intro q hq
        rcases List.mem_cons.1 hq with rfl | hq
        · exact h1
        · exact Nat.lt_trans h1 (hall q hq).1
  refine ⟨?_, ?_⟩
  · intro h
    simp only [accepts, Bool.and_eq_true] at h
    obtain ⟨hc, hch⟩ := h
    obtain ⟨hall, hpw⟩ := chain_ok picks 0 hch
    refine ⟨?_, ?_, ?_, List.pairwise_cons.1 hpw |>.2⟩
    · intro e
      subst e
      cases many <;> simp [countOk] at hc
    · intro hm
      subst hm
      simpa [countOk] using hc
    · intro p hp
      obtain ⟨a, b⟩ := hall p hp
      exact ⟨a, b⟩
  · intro h
    simp only [accepts, typedOk, Bool.and_eq_true, decide_eq_true_eq] at h
    exact h

end Calculus.Asked
