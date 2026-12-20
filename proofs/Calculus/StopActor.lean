import Calculus.Site
/-!
# Whose stop a stop rule judges, and whose blocks it spends (#709)

A stop rule without `agents` judges the main agent's stop only; with
`agents` it judges the stops of the actors named, by the scope decision a
call's rule uses (`Site.applies`): a rule is left out of an actor's stop
only on a told answer, so an actor whose type the host did not tell keeps
a rule that names types. The blocks a rule has spent are counted per
actor, so a child's turn is continued at most `limit` times and one actor's
blocks spend nothing of another's. Reading and writing the counts, and
the host's report of an actor, are the caller's.
-/
namespace Calculus.StopActor

/-- Whether a stop rule judges an actor's stop: with `agents` as a call's
scope says, without them the main agent's only. -/
def stopApplies (hasAgents main : Bool) (included excluded : Tri) : Bool :=
  if hasAgents then Site.applies included excluded else main

/-- For the main agent and a rule without `agents`, every decision is
today's: the rule judges the stop, as an unscoped rule does. -/
theorem stop_main_unchanged (included excluded : Tri) :
    stopApplies false true included excluded = Site.applies .yes .no := rfl

/-- Without `agents` a stop rule judges the main agent's stop and nobody
else's, whatever the scope facts say. -/
theorem stop_without_agents_main_only (main : Bool) (included excluded : Tri) :
    stopApplies false main included excluded = main := rfl

/-- A rule with `agents` is left out of an actor's stop only when the host
told an actor that is not named (or told it is excluded). -/
theorem stop_scope_told (main : Bool) (included excluded : Tri)
    (h : stopApplies true main included excluded = false) :
    included = .no ∨ excluded = .yes :=
  skip_needs_told included excluded h

/-- An actor whose type the host did not tell keeps a rule that names
types (`doubt_keeps_rule`). -/
theorem child_stop_doubt_keeps_rule (main : Bool) :
    stopApplies true main .unknown .unknown = true :=
  doubt_keeps_rule .unknown .unknown (by decide) (by decide)

/-- What one actor has been blocked so far for a rule. -/
structure Count where
  actor : Nat
  blocked : Nat

/-- What an actor has spent: its first entry, or nothing. -/
def countOf : List Count → Nat → Nat
  | [], _ => 0
  | c :: cs, a => if c.actor = a then c.blocked else countOf cs a

/-- The counts with an actor's set and every other actor's as it was. -/
def withCount (cs : List Count) (a n : Nat) : List Count :=
  cs.filter (fun c => c.actor ≠ a) ++ [⟨a, n⟩]

/-- Setting an actor's count sets it. -/
theorem count_set (cs : List Count) (a n : Nat) : countOf (withCount cs a n) a = n := by
  have : ∀ l : List Count, (∀ c ∈ l, c.actor ≠ a) → countOf (l ++ [⟨a, n⟩]) a = n := by
    intro l
    induction l with
    | nil => intro _; simp [countOf]
    | cons c t ih =>
      intro h
      simp only [List.cons_append, countOf]
      rw [if_neg (h c (by simp))]
      exact ih (fun x hx => h x (by simp [hx]))
  exact this _ (by intro c hc; simpa using (List.mem_filter.mp hc).2)

/-- One actor's blocks spend nothing of another's count, nor of the main
agent's. -/
theorem blocks_are_apart (cs : List Count) (a b n : Nat) (h : b ≠ a) :
    countOf (withCount cs a n) b = countOf cs b := by
  unfold withCount
  induction cs with
  | nil => simp [countOf, Ne.symm h]
  | cons c t ih =>
    by_cases hc : c.actor = a
    · have hb : c.actor ≠ b := fun e => h (e.symm.trans hc)
      rw [List.filter_cons_of_neg (by simp [hc]), ih]
      simp [countOf, hb]
    · rw [List.filter_cons_of_pos (by simpa using hc), List.cons_append]
      by_cases hb : c.actor = b
      · simp [countOf, hb]
      · simp only [countOf, hb, if_false]; exact ih

/-- A stop rule's mode. -/
inductive Mode where
  | enforce | audit

/-- What a rule spends of an actor's count: one block when it enforces
and blocked, nothing when it is being tried. -/
def spent : Mode → Bool → Nat → Nat
  | .enforce, here, n => if here then n + 1 else n
  | .audit, _, n => n

/-- The counts after one rule judged an actor's stop. -/
def spendFor (cs : List Count) (a : Nat) (m : Mode) (here : Bool) : List Count :=
  withCount cs a (spent m here (countOf cs a))

/-- The audit join per actor: an audit rule spends none of any actor's
blocks, so it cannot use up another rule's `limit` for that actor or any
other. -/
theorem audit_spends_no_actor_block (cs : List Count) (a b : Nat) (here : Bool) :
    countOf (spendFor cs a .audit here) b = countOf cs b := by
  by_cases h : b = a
  · subst h; simp [spendFor, spent, count_set]
  · simp [spendFor, spent, blocks_are_apart _ _ _ _ h]

/-- An enforcing rule that blocked spends one block of the actor's own
count and of no other's. -/
theorem enforce_spends_own_block (cs : List Count) (a b : Nat) :
    countOf (spendFor cs a .enforce true) a = countOf cs a + 1 ∧
    (b ≠ a → countOf (spendFor cs a .enforce true) b = countOf cs b) :=
  ⟨by simp [spendFor, spent, count_set],
   fun h => by simp [spendFor, spent, blocks_are_apart _ _ _ _ h]⟩

/-- Whether a blocking stop rule blocks again: only while unmet and below
its `limit`. -/
def blockAgain (unmet : Bool) (blocked limit : Nat) : Bool :=
  unmet && decide (blocked < limit)

/-- One stop of the actor's turn: it is continued, and the block spent,
only while the rule blocks again. -/
def continueOnce (unmet : Bool) (limit : Nat) (cs : List Count) (a : Nat) : List Count :=
  if blockAgain unmet (countOf cs a) limit then spendFor cs a .enforce true else cs

/-- `n` stops of one actor's turn. -/
def rounds (unmet : Bool) (limit a : Nat) : Nat → List Count → List Count
  | 0, cs => cs
  | n + 1, cs => rounds unmet limit a n (continueOnce unmet limit cs a)

/-- A child's turn is continued at most `limit` times: its count, from
nothing or from any count within the limit, never passes the limit. -/
theorem child_block_bounded (unmet : Bool) (limit a : Nat) :
    ∀ (n : Nat) (cs : List Count), countOf cs a ≤ limit →
      countOf (rounds unmet limit a n cs) a ≤ limit := by
  intro n
  induction n with
  | zero => intro cs h; exact h
  | succ n ih =>
    intro cs h
    apply ih
    unfold continueOnce
    split
    · rename_i hb
      simp only [blockAgain, Bool.and_eq_true, decide_eq_true_eq] at hb
      rw [(enforce_spends_own_block cs a a).1]; omega
    · exact h

/-- Every stop of one actor's turn leaves every other actor's count, the
main agent's included, as it was. -/
theorem rounds_are_apart (unmet : Bool) (limit a b : Nat) (h : b ≠ a) :
    ∀ (n : Nat) (cs : List Count),
      countOf (rounds unmet limit a n cs) b = countOf cs b := by
  intro n
  induction n with
  | zero => intro cs; rfl
  | succ n ih =>
    intro cs
    rw [rounds, ih]
    unfold continueOnce
    split
    · exact (enforce_spends_own_block cs a b).2 h
    · rfl

end Calculus.StopActor
