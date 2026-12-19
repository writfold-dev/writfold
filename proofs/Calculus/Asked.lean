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

end Calculus.Asked
