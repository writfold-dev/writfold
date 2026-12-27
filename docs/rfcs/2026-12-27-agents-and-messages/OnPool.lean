import Term
import Lifetime

/-!
# Agents and messages: the laws over the pool

A draft beside `docs/rfcs/2026-12-27-agents-and-messages.md`. It builds on
the pool of the harness calculus (`Term.lean`, section 10: `Pool`, `Line`,
`StepsE`, `pool_projects`, `left_is_resume`) and on `Lifetime.lean`. It
defines no relation of steps of its own. No axioms, no `sorry`.

A pool is any number of agents, each with the term it has left and a scope
of its own, a world, and the world's own moves `E`. Everything here holds
for every interleaving of their lines and for a run that was cut off.

1. `pool_keep`: rely and guarantee for a whole pool.
2. `within_every_ancestor`: where each agent's scope is below its
   starter's, every line that ran was within the scope of every ancestor.
   A scope here is what an agent was granted when it started and does not
   change; a right that is lent (the plan, the one write of a shared tree)
   is narrowed further by the judge, who reads who holds it now.
3. `pool_frame`, `verdict_fixed`: a cell that no agent's scope writes and
   no refusal marks is as it was, so a verdict that asks only such cells
   is the same after any run. Few verdicts of a real harness ask only
   such cells; `tell_keeps_verdict` is the law for a message: one line
   that writes no cell a verdict asks leaves that verdict as it was.
4. `pool_local`: what an agent is left with is fixed by what it was shown
   on its own lines; the worlds, the surroundings, the other agents and
   their speed do not enter. `born_projects`: an agent born in the middle
   of a run has its projection from where it was born.
5. `handle_moves_forward`: a handle that is a cell of the world, moved only
   by the acts of `Lifetime.lean`, keeps the lifecycle through any pool
   run, and its result once it ended.

What is still owed: that an agent appears (`born`) only after a line of
its owner that was passed; fuel as a cell of the pool; the swap of two
independent lines lifted from one run to the pool.
-/

open Calculus.Term

namespace Agents.OnPool

variable {σ : Sig} {W : Type} {ι : Type} [DecidableEq ι]

/-! ## 1. Rely and guarantee for a pool -/

/-- Take a relation between worlds that holds of a world and itself and
composes. If the world's own moves are in it, and every line that some
agent's scope and the judge pass, and every refusal's note, then it holds
from the first world of a pool's run to its last. -/
theorem pool_keep {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop} (Q : W → W → Prop)
    (refl : ∀ w, Q w w) (trans : ∀ u v w, Q u v → Q v w → Q u w)
    (rely : ∀ w v, E w v → Q w v)
    (ours : ∀ i o a w, g i o = true → m.may w o = true → m.can o w a → Q w (m.apply o a w))
    (notes : ∀ o w, Q w (m.note o w))
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') : Q w w' := by
  induction h with
  | here ts w => exact refl w
  | world e _ ih => exact trans _ _ _ (rely _ _ e) ih
  | born _ _ _ _ ih => exact ih
  | ran i _ hg hm hc _ ih => exact trans _ _ _ (ours i _ _ _ hg hm hc) ih
  | refused _ _ _ _ ih => exact trans _ _ _ (notes _ _) ih

/-! ## 2. Rights only narrow down the tree -/

/-- Every line of a pool that ran was passed by its own agent's scope and
by the judge, in the world it ran in. -/
theorem pool_sound {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ∀ l ∈ ls, l.2.ran = true → g l.1 l.2.op = true ∧ m.may l.2.before l.2.op = true := by
  induction h with
  | here => intro l hl; cases hl
  | world _ _ ih => exact ih
  | born _ _ _ _ ih => exact ih
  | ran i _ hg hm _ _ ih =>
    intro l hl hr
    cases hl with
    | head => exact ⟨hg, hm⟩
    | tail _ hl => exact ih l hl hr
  | refused i _ _ _ ih =>
    intro l hl hr
    cases hl with
    | head => cases hr
    | tail _ hl => exact ih l hl hr

omit [DecidableEq ι] in
/-- `Above owner j a`: `a` is `j`, or its owner, or an owner of that. -/
inductive Above (owner : ι → Option ι) : ι → ι → Prop
  | self (i : ι) : Above owner i i
  | up {j p a : ι} : owner j = some p → Above owner p a → Above owner j a

omit [DecidableEq ι] in
/-- A scope below its owner's is below every ancestor's. -/
theorem narrow {owner : ι → Option ι} {g : ι → σ.Op → Bool}
    (below : ∀ j p, owner j = some p → ∀ o, g j o = true → g p o = true)
    {j a : ι} (up : Above owner j a) : ∀ o, g j o = true → g a o = true := by
  induction up with
  | self => intro o h; exact h
  | up e _ ih => intro o h; exact ih o (below _ _ e o h)

/-- **Rights only narrow.** Any number of agents, any depth, any
interleaving. If each agent's scope is below its owner's, every line that
ran was within the scope of every ancestor of the agent that asked for
it, and was passed by the judge in the world it ran in. -/
theorem within_every_ancestor {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    {owner : ι → Option ι}
    (below : ∀ j p, owner j = some p → ∀ o, g j o = true → g p o = true)
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ∀ l ∈ ls, l.2.ran = true → ∀ a, Above owner l.1 a →
      g a l.2.op = true ∧ m.may l.2.before l.2.op = true := by
  intro l hl hr a up
  have ⟨hg, hm⟩ := pool_sound h l hl hr
  exact ⟨narrow below up _ hg, hm⟩

/-! ## 3. No line changes what the judge reads, unless a scope says so -/

variable {κ ν : Type}

/-- **The frame of a pool.** A cell that the world's own moves keep, that
no operation of any agent's scope writes and that no refusal marks, is as
it was after any run of the pool. -/
theorem pool_frame (M : Cells σ κ ν) {g : ι → σ.Op → Bool} {E : (κ → ν) → (κ → ν) → Prop}
    (c : κ) (rely : ∀ w v, E w v → v c = w c)
    (unwritten : ∀ i o, g i o = true → ¬ M.writes o c) (unmarked : ∀ o, ¬ M.marks o c)
    {ts w ls ts' w'} (h : Pool M.toModel g E ts w ls ts' w') : w' c = w c :=
  pool_keep (m := M.toModel) (fun w v => v c = w c) (fun _ => rfl)
    (fun _ _ _ h₁ h₂ => h₂.trans h₁) rely
    (fun i o a w hg _ _ => M.frame o a w c (unwritten i o hg))
    (fun o w => M.note_frame o w c (unmarked o)) h

/-- **No message raises a right.** A verdict that asks only cells which no
agent's scope writes is the same after any run of the pool: whatever the
agents told each other, whatever any of them was told from outside. What
changes a verdict is an operation that writes a cell the judge asks, and
it runs only for an agent whose scope holds it. -/
theorem verdict_fixed (M : Cells σ κ ν) {g : ι → σ.Op → Bool} {E : (κ → ν) → (κ → ν) → Prop}
    (o : σ.Op) (rely : ∀ c, M.asks o c → ∀ w v, E w v → v c = w c)
    (unwritten : ∀ c, M.asks o c → ∀ i o', g i o' = true → ¬ M.writes o' c)
    (unmarked : ∀ c, M.asks o c → ∀ o', ¬ M.marks o' c)
    {ts w ls ts' w'} (h : Pool M.toModel g E ts w ls ts' w') : M.may w' o = M.may w o :=
  M.may_locally o w' w
    (fun c hc => pool_frame M c (rely c hc) (unwritten c hc) (unmarked c hc) h)

/-- **A message that was sent changes no verdict.** One line, of any
agent: if the operation writes no cell that the verdict on `o` asks, the
verdict on `o` is the same after it. For `tell` this is the whole
statement that a message raises no right, and its weight is on one
declaration: that `tell` writes the tail of a queue and nothing the judge
asks. -/
theorem tell_keeps_verdict (M : Cells σ κ ν) (t o : σ.Op)
    (apart : ∀ c, M.asks o c → ¬ M.writes t c) (a : σ.Ans) (w : κ → ν) :
    M.may (M.apply t a w) o = M.may w o :=
  M.may_locally o _ w (fun c hc => M.frame t a w c (apart c hc))

/-! ## 4. An agent's history depends on the others only through what it was shown -/

/-- **Locality.** Two pools: other worlds, other models, other scopes,
other agents beside it, other surroundings, another interleaving. An agent
that starts with the same term in both and was shown the same on its own
lines is left with the same term in both. How fast its siblings were does
not enter, except through what it was shown. -/
theorem pool_local {W₁ W₂ : Type} {m₁ : Model σ W₁} {m₂ : Model σ W₂}
    {g₁ g₂ : ι → σ.Op → Bool} {E₁ : W₁ → W₁ → Prop} {E₂ : W₂ → W₂ → Prop} (i : ι) (t : Term σ)
    {ts₁ ts₂ w₁ w₂ ls₁ ls₂ ts₁' ts₂' w₁' w₂'}
    (h₁ : Pool m₁ g₁ E₁ ts₁ w₁ ls₁ ts₁' w₁') (h₂ : Pool m₂ g₂ E₂ ts₂ w₂ ls₂ ts₂' w₂')
    (e₁ : ts₁ i = some t) (e₂ : ts₂ i = some t)
    (same : (mine i ls₁).map Did.said = (mine i ls₂).map Did.said) :
    ts₁' i = ts₂' i := by
  have ⟨t₁, a₁, s₁⟩ := pool_projects i h₁ t e₁
  have ⟨t₂, a₂, s₂⟩ := pool_projects i h₂ t e₂
  rw [a₁, a₂, left_is_resume s₁, left_is_resume s₂, same]

/-- **An agent born in the middle of a run.** `pool_projects` speaks of an
agent that has a term when the run starts. An agent that has none then and
has one at the end was born in between; the lines labelled with it are a
run beside others of the term it was born with, from the world it was
born in. So every law of a run beside others holds of a child from its
first line on. -/
theorem born_projects {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop} (j : ι)
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ts j = none → ∀ t', ts' j = some t' →
      ∃ t w₀, StepsE m (g j) (Others m g E j) t w₀ (mine j ls) t' w' := by
  induction h with
  | here ts w => intro e t' e'; rw [e] at e'; cases e'
  | world _ _ ih => exact ih
  | @born ts w ls ts' w' k t hk rest ih =>
    intro e t' e'
    by_cases c : j = k
    · have ⟨t'', a, s⟩ := pool_projects j rest t (by simp [setAt, c])
      rw [a] at e'
      cases e'
      exact ⟨t, w, s⟩
    · exact ih (by simp [setAt, c, e]) t' e'
  | @ran ts w ls ts' w' i o k a hi _ _ _ _ ih =>
    intro e t' e'
    have c : i ≠ j := by intro c; rw [c, e] at hi; cases hi
    have c' : j ≠ i := fun x => c x.symm
    have em : mine j ((i, (⟨o, m.shows o a, true, w⟩ : Did σ W)) :: ls) = mine j ls := by
      simp [mine, c]
    rw [em]
    exact ih (by simp [setAt, c', e]) t' e'
  | @refused ts w ls ts' w' i o k hi _ _ ih =>
    intro e t' e'
    have c : i ≠ j := by intro c; rw [c, e] at hi; cases hi
    have c' : j ≠ i := fun x => c x.symm
    have em : mine j ((i, (⟨o, m.no o, false, w⟩ : Did σ W)) :: ls) = mine j ls := by
      simp [mine, c]
    rw [em]
    exact ih (by simp [setAt, c', e]) t' e'

/-! ## 5. A handle is a cell that only moves forward -/

/-- One handle reaches another by acts of the lifecycle. -/
def Reach (a b : Agents.Handle) : Prop := ∃ acts, Agents.run a acts = b

theorem reach_refl (a : Agents.Handle) : Reach a a := ⟨[], rfl⟩

theorem reach_trans (a b c : Agents.Handle) : Reach a b → Reach b c → Reach a c := by
  intro ⟨xs, hx⟩ ⟨ys, hy⟩
  exact ⟨xs ++ ys, by simp [Agents.run, List.foldl_append] at *; rw [hx, hy]⟩

/-- **The lifecycle, in every interleaving.** Let a handle be a cell of
the world (`cell`), and let the world's moves, every passed line of every
agent and every refusal's note move it only by acts of the lifecycle. Then
through any run of the pool: it stays well formed, so it is started, ended
and told at most once each; and once it has ended its result is the one it
ended with. -/
theorem handle_moves_forward {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop}
    (cell : W → Agents.Handle)
    (rely : ∀ w v, E w v → Reach (cell w) (cell v))
    (ours : ∀ i o a w, g i o = true → m.may w o = true → m.can o w a →
      Reach (cell w) (cell (m.apply o a w)))
    (notes : ∀ o w, Reach (cell w) (cell (m.note o w)))
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    (Agents.Ok (cell w) → Agents.Ok (cell w')) ∧
    (Agents.Over (cell w) → (cell w').result = (cell w).result) := by
  have ⟨acts, e⟩ := pool_keep (fun w v => Reach (cell w) (cell v)) (fun w => reach_refl _)
    (fun _ _ _ => reach_trans _ _ _) rely ours notes h
  constructor
  · intro ok; rw [← e]; exact Agents.run_ok _ acts ok
  · intro over; rw [← e]; exact Agents.result_fixed _ acts over

end Agents.OnPool
