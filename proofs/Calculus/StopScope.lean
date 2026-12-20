import Calculus.Site
/-!
# A stop rule scoped by what was done (#764, docs/rfcs/2026-12-19-stop-scope.md)

A stop rule with scope keys is judged at a stop only when the stopping
actor, or an actor it started, made a call those keys take, since the
session began. The scope fact is an existential word over the ledger
lines (`search`): met by a line of that subtree that was taken, unmet only
over a ledger read whole in which no line leaves the answer open, otherwise
unknown. A rule is left out only on a told absence (`doubt_keeps_rule`), so
a doubt costs what an unscoped rule costs today. A rule left out spends
nothing of any `limit` and changes no other rule's decision.
-/
namespace Calculus.StopScope

open Calculus

/-- Whose a ledger line is: the stopping actor's or one it started, another
actor's, or an actor whose place the host did not tell. -/
inductive Whose where
  | within | outside | untold
  deriving DecidableEq

/-- The answer a line carries for the rule: the scope took the call, did
not, or the line does not answer. -/
inductive Scoped where
  | takes | apart | doubt
  deriving DecidableEq

/-- Whether a line leaves the answer open. -/
def isDoubt : Whose → Scoped → Bool
  | .within, .doubt => true
  | .within, _ => false
  | .outside, _ => false
  | .untold, .apart => false
  | .untold, _ => true

/-- Some line of the subtree took the call. -/
def found (ls : List (Whose × Scoped)) : Bool :=
  ls.any fun l => l.1 == .within && l.2 == .takes

/-- Some line leaves the answer open. -/
def anyDoubt (ls : List (Whose × Scoped)) : Bool :=
  ls.any fun l => isDoubt l.1 l.2

/-- The scope fact: `search` over the lines, whole only when the ledger was
read whole and no line is a doubt. -/
def scopeFact (whole : Bool) (ls : List (Whose × Scoped)) : Tri :=
  search (whole && !anyDoubt ls) (found ls)

/-- Whether the rule is judged at this stop. -/
def inScope (keyed : Bool) (fact : Tri) : Bool :=
  if keyed then Site.applies fact .no else Site.applies .yes .no

/-- A rule without scope keys is in scope for every input, so every
decision is today's. -/
theorem unscoped_stop_unchanged (fact : Tri) : inScope false fact = true := rfl

/-- A ledger that is not whole, or a line that is a doubt, never gives
`unmet`, so the rule is kept (`doubt_keeps_rule`). -/
theorem stop_scope_doubt_keeps_rule (whole : Bool) (ls : List (Whose × Scoped))
    (h : whole = false ∨ anyDoubt ls = true) :
    scopeFact whole ls ≠ .no ∧ inScope true (scopeFact whole ls) = true := by
  have hne : scopeFact whole ls ≠ .no := by
    unfold scopeFact
    rcases h with h | h <;> simp [h, search] <;> split <;> simp
  exact ⟨hne, doubt_keeps_rule _ _ hne (by decide)⟩

/-- One line of the subtree that took the call brings the rule in,
whatever else the ledger holds. -/
theorem stop_scope_witness_enough (whole : Bool) (ls : List (Whose × Scoped))
    (h : (Whose.within, Scoped.takes) ∈ ls) :
    scopeFact whole ls = .yes ∧ inScope true (scopeFact whole ls) = true := by
  have hf : found ls = true := by
    unfold found
    exact List.any_eq_true.mpr ⟨_, h, by simp⟩
  have : scopeFact whole ls = .yes := by simp [scopeFact, hf, search]
  rw [this]; exact ⟨rfl, by decide⟩

/-- The rule is left out only when the ledger was read whole and every line
of the subtree, or of an untold actor, answered `apart`. -/
theorem left_out_needs_whole (whole : Bool) (ls : List (Whose × Scoped))
    (h : inScope true (scopeFact whole ls) = false) :
    whole = true ∧ ∀ l ∈ ls, (l.1 = .within ∨ l.1 = .untold) → l.2 = .apart := by
  have hf : scopeFact whole ls = .no := by
    revert h; cases hs : scopeFact whole ls <;> simp [inScope, Site.applies]
  have hw : (whole && !anyDoubt ls) = true ∧ found ls = false := by
    unfold scopeFact at hf
    cases hc : (whole && !anyDoubt ls) <;> cases hd : found ls <;> simp_all [search]
  refine ⟨by simpa using (Bool.and_eq_true_iff.mp hw.1).1, fun l hl hw2 => ?_⟩
  have hnd : anyDoubt ls = false := by simpa using (Bool.and_eq_true_iff.mp hw.1).2
  have hnl : isDoubt l.1 l.2 = false := by
    cases hh : isDoubt l.1 l.2
    · rfl
    · have : anyDoubt ls = true := List.any_eq_true.mpr ⟨l, hl, hh⟩
      simp_all
  have hnf : ¬(l.1 = .within ∧ l.2 = .takes) := by
    intro hh
    have : found ls = true := List.any_eq_true.mpr ⟨l, hl, by simp [hh.1, hh.2]⟩
    simp_all
  rcases l with ⟨w, s⟩
  rcases hw2 with rfl | rfl <;> cases s <;> simp_all [isDoubt]

/-- The stop's join of one rule, scoped: the rule adds its decision only
when it is in scope. -/
def scopedJoin (keyed : Bool) (fact : Tri) (here others : Bool) : Bool :=
  if inScope keyed fact then (others || here) else others

/-- What a rule spends of the turn's blocks, scoped. -/
def scopedSpend (keyed : Bool) (fact : Tri) (here : Bool) (blocked : Nat) : Nat :=
  if inScope keyed fact then (if here then blocked + 1 else blocked) else blocked

/-- A scope key never turns a quiet stop into a block: the scoped join is
the decision without the keys, or the decision with the rule removed. -/
theorem scoped_stop_only_narrows (keyed : Bool) (fact : Tri) (here others : Bool) :
    (scopedJoin keyed fact here others = (others || here) ∨ scopedJoin keyed fact here others = others) ∧
    (scopedJoin keyed fact here others = true → (others || here) = true) ∧
    (inScope keyed fact = true → scopedJoin keyed fact here others = (others || here)) := by
  unfold scopedJoin
  split <;> simp_all

/-- Another actor's call neither brings the rule in nor leaves it out: lines
of `outside` actors do not change the fact. -/
theorem stop_scope_by_subtree (whole : Bool) (ls outs : List (Whose × Scoped))
    (h : ∀ l ∈ outs, l.1 = .outside) :
    scopeFact whole (ls ++ outs) = scopeFact whole ls := by
  have hf : found (ls ++ outs) = found ls := by
    unfold found
    rw [List.any_append]
    have : outs.any (fun l => l.1 == .within && l.2 == .takes) = false := by
      rw [List.any_eq_false]; intro l hl; simp [h l hl]
    simp [this]
  have hd : anyDoubt (ls ++ outs) = anyDoubt ls := by
    unfold anyDoubt
    rw [List.any_append]
    have : outs.any (fun l => isDoubt l.1 l.2) = false := by
      rw [List.any_eq_false]; intro l hl; simp [h l hl, isDoubt]
    simp [this]
  simp [scopeFact, hf, hd]

/-- A rule left out by its scope spends nothing of any `limit` and changes
no other rule's decision. -/
theorem left_out_changes_no_other_rule (keyed : Bool) (fact : Tri) (here others : Bool)
    (blocked : Nat) (h : inScope keyed fact = false) :
    scopedJoin keyed fact here others = others ∧ scopedSpend keyed fact here blocked = blocked := by
  simp [scopedJoin, scopedSpend, h]

end Calculus.StopScope
