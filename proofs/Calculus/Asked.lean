import Calculus.Word
/-!
# The operator queue (#546)

`docs/rfcs/2026-12-18-operator-decisions.md`, "The box". The engine holds
one queue of requests to the operator. A request is raised at the back. An
answer takes the open request it names, wherever that stands, and only it:
the box shows one tab for each request, and they are answered in any order
(#966). An agent's end withdraws that agent's requests and no others.
Identities are host-assigned and never reused.
-/
namespace Calculus.Asked

/-- A request: its host-assigned identity and the agent that raised it. -/
structure Req where
  id : Nat
  agent : Nat

/-- Whether an answer naming `id` takes the queued request `entry`. `fits`
says whether the answer is one for the call that request was shown for: the
digest of a permission's call, or a choice its question offered. -/
def takes (entry id : Nat) (fits : Bool) : Bool := entry == id && fits

/-- Where a request raised onto a queue of `len` requests goes. -/
def raiseAt (len : Nat) : Nat := len

/-- Whether a request of agent `owner` stays when `agent` ends. -/
def keeps (owner agent : Nat) : Bool := owner != agent

/-- Raise: the request goes in at `raiseAt`. -/
def raise (q : List Req) (r : Req) : List Req :=
  q.take (raiseAt q.length) ++ [r] ++ q.drop (raiseAt q.length)

/-- Answer: the request the answer takes leaves the queue, wherever it is;
the others stay, in their order. -/
def answer (q : List Req) (id : Nat) (fits : Req → Bool) : List Req × Option Req :=
  match q with
  | [] => ([], none)
  | r :: rest =>
    if takes r.id id (fits r) then (rest, some r)
    else (r :: (answer rest id fits).1, (answer rest id fits).2)

/-- Withdraw: an agent's requests go; the others keep their order. -/
def withdraw (q : List Req) (agent : Nat) : List Req :=
  q.filter (fun r => keeps r.agent agent)

/-- What an answer does: nothing, or it cuts one request out of the queue,
the first it takes. -/
theorem answer_cases (q : List Req) (id : Nat) (fits : Req → Bool) :
    answer q id fits = (q, none) ∨
    ∃ before r after, q = before ++ r :: after ∧ answer q id fits = (before ++ after, some r) ∧
      takes r.id id (fits r) = true := by
  induction q with
  | nil => exact .inl rfl
  | cons r rest ih =>
    by_cases h : takes r.id id (fits r) = true
    · exact .inr ⟨[], r, rest, rfl, by simp [answer, h], h⟩
    · rcases ih with hn | ⟨b, s, a, hq, ha, hs⟩
      · exact .inl (by simp [answer, h, hn])
      · exact .inr ⟨r :: b, s, a, by simp [hq], by simp [answer, h, ha], hs⟩

/-- An answer takes a request only if it names it and is one for the call
it was shown for; what is left is the queue without it, in the same order.
Where the queue's identities differ, nothing left has that identity. -/
theorem answer_takes_only_the_named (q : List Req) (id : Nat) (fits : Req → Bool) (r : Req)
    (h : (answer q id fits).2 = some r) :
    takes r.id id (fits r) = true ∧ r.id = id ∧ fits r = true ∧
    (∃ before after, q = before ++ r :: after ∧ (answer q id fits).1 = before ++ after) ∧
    ((q.map Req.id).Nodup → ∀ s ∈ (answer q id fits).1, s.id ≠ id) := by
  rcases answer_cases q id fits with hn | ⟨b, s, a, hq, ha, hs⟩
  · rw [hn] at h; simp at h
  · have hsr : s = r := by rw [ha] at h; simpa using h
    subst hsr
    have took := hs
    simp only [takes, Bool.and_eq_true, beq_iff_eq] at hs
    refine ⟨took, hs.1, hs.2, ⟨b, a, hq, by rw [ha]⟩, ?_⟩
    intro hnd t ht he
    rw [ha] at ht
    rw [hq, List.map_append, List.map_cons] at hnd
    have hperm := (List.perm_middle (a := s.id) (l₁ := b.map Req.id) (l₂ := a.map Req.id))
    have hout := (List.nodup_cons.1 (hperm.nodup_iff.1 hnd)).1
    apply hout
    rw [← List.map_append, hs.1, ← he]
    exact List.mem_map_of_mem ht

/-- An answer that names no open request, or does not fit the one it names,
changes nothing. -/
theorem unnamed_answer_changes_nothing (q : List Req) (id : Nat) (fits : Req → Bool)
    (h : ∀ r ∈ q, r.id = id → fits r = false) :
    answer q id fits = (q, none) ∧ ∀ r ∈ q, takes r.id id (fits r) = false := by
  have none_taken : ∀ r ∈ q, takes r.id id (fits r) = false := by
    intro r hr
    by_cases he : r.id = id
    · simp [takes, h r hr he]
    · simp [takes, he]
  refine ⟨?_, none_taken⟩
  rcases answer_cases q id fits with hn | ⟨b, s, a, hq, _, hs⟩
  · exact hn
  · rw [none_taken s (by simp [hq])] at hs
    exact absurd hs (by simp)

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
  | answer (id : Nat) (fits : Req → Bool)
  | withdraw (agent : Nat)

/-- A run: the queue, every request raised (in order), every request taken
(in the order answered). -/
structure Run where
  queue : List Req
  raised : List Req
  taken : List Req

def Run.step (s : Run) : Op → Run
  | .raise r => { s with queue := raise s.queue r, raised := s.raised ++ [r] }
  | .answer id fits =>
    { s with queue := (answer s.queue id fits).1,
             taken := s.taken ++ (answer s.queue id fits).2.toList }
  | .withdraw a => { s with queue := withdraw s.queue a }

def Run.exec (s : Run) (ops : List Op) : Run := ops.foldl Run.step s

def Run.init : Run := { queue := [], raised := [], taken := [] }

/-- What was taken, what still waits and some rest (the withdrawn) are what
was raised, in some order; and what waits is in the order it was raised. -/
def Run.Inv (s : Run) : Prop :=
  (∃ gone, (s.taken ++ s.queue ++ gone).Perm s.raised) ∧ List.Sublist s.queue s.raised

/-- Each operation keeps the invariant. -/
theorem Run.inv_step (s : Run) (o : Op) (h : s.Inv) : (s.step o).Inv := by
  obtain ⟨⟨gone, hp⟩, hs⟩ := h
  cases o with
  | raise r =>
    have hq : raise s.queue r = s.queue ++ [r] := by
      simp [raise, raiseAt, List.take_length, List.drop_length]
    refine ⟨⟨gone, ?_⟩, ?_⟩
    · show (s.taken ++ raise s.queue r ++ gone).Perm (s.raised ++ [r])
      rw [hq]
      have swap : (s.taken ++ (s.queue ++ [r]) ++ gone).Perm
          (s.taken ++ s.queue ++ gone ++ [r]) := by
        simp only [List.append_assoc]
        exact ((List.perm_append_comm).append_left _).append_left _
      exact swap.trans (hp.append_right _)
    · show List.Sublist (raise s.queue r) (s.raised ++ [r])
      rw [hq]
      exact hs.append (List.Sublist.refl _)
  | answer id fits =>
    rcases answer_cases s.queue id fits with hn | ⟨b, r, a, hq, ha, _⟩
    · refine ⟨⟨gone, ?_⟩, ?_⟩
      · simpa [Run.step, hn] using hp
      · simpa [Run.step, hn] using hs
    · refine ⟨⟨gone, ?_⟩, ?_⟩
      · show (s.taken ++ (answer s.queue id fits).2.toList ++ (answer s.queue id fits).1
          ++ gone).Perm s.raised
        rw [ha]
        have moved : (s.taken ++ [r] ++ (b ++ a) ++ gone).Perm (s.taken ++ s.queue ++ gone) := by
          rw [hq]
          simp only [List.append_assoc, List.cons_append, List.nil_append]
          exact (List.perm_middle.symm).append_left _
        exact moved.trans hp
      · show List.Sublist (answer s.queue id fits).1 s.raised
        rw [ha]
        rw [hq] at hs
        exact ((List.Sublist.refl b).append (List.sublist_cons_self r a)).trans hs
  | withdraw a =>
    refine ⟨⟨s.queue.filter (fun r => !keeps r.agent a) ++ gone, ?_⟩, ?_⟩
    · show (s.taken ++ withdraw s.queue a
          ++ (s.queue.filter (fun r => !keeps r.agent a) ++ gone)).Perm s.raised
      have split : (s.taken ++ withdraw s.queue a
          ++ (s.queue.filter (fun r => !keeps r.agent a) ++ gone)).Perm
          (s.taken ++ s.queue ++ gone) := by
        have h := List.filter_append_perm (fun r => keeps r.agent a) s.queue
        have h' := (h.append_right gone).append_left s.taken
        simpa [withdraw, List.append_assoc] using h'
      exact split.trans hp
    · exact List.filter_sublist.trans hs

/-- A whole list of operations keeps the invariant. -/
theorem Run.inv_exec (ops : List Op) : ∀ s : Run, s.Inv → (s.exec ops).Inv := by
  induction ops with
  | nil => intro s h; exact h
  | cons o rest ih => intro s h; exact ih _ (Run.inv_step s o h)

/-- The empty run holds the invariant. -/
theorem Run.inv_init : Run.init.Inv :=
  ⟨⟨[], by simp [Run.init]⟩, by simp [Run.init]⟩

/-- In every trace, every request taken by an answer was raised. -/
theorem taken_were_raised (ops : List Op) :
    ∀ r ∈ (Run.init.exec ops).taken, r ∈ (Run.init.exec ops).raised := by
  obtain ⟨⟨gone, hp⟩, _⟩ := Run.inv_exec ops _ Run.inv_init
  intro r hr
  exact hp.mem_iff.1 (List.mem_append_left _ (List.mem_append_left _ hr))

/-- In every trace, what waits is in the order it was raised: an answer out
of order moves nothing else. -/
theorem waiting_in_raise_order (ops : List Op) :
    List.Sublist (Run.init.exec ops).queue (Run.init.exec ops).raised :=
  (Run.inv_exec ops _ Run.inv_init).2

/-- Where identities are never reused, a request is taken at most once, and
a taken one is not in the queue. -/
theorem one_answer (ops : List Op)
    (hnew : ((Run.init.exec ops).raised.map Req.id).Nodup) :
    (((Run.init.exec ops).taken ++ (Run.init.exec ops).queue).map Req.id).Nodup := by
  obtain ⟨⟨gone, hp⟩, _⟩ := Run.inv_exec ops _ Run.inv_init
  have hn := (hp.map Req.id).nodup_iff.2 hnew
  rw [List.map_append] at hn
  exact hn.sublist (List.sublist_append_left _ _)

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
