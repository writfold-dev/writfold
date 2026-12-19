/-!
# Budgets for children (#525, docs/rfcs/2026-12-18-subagents-and-tools.md)

A child gets a budget and can never spend more than its parent had left.
Model requests (fuel) are reserved out of the parent's account at the spawn
and returned once at the child's end; spawn depth is one less at every
spawn; live children are bounded. A spent budget refuses the next request,
so the turn machine is never given a `Request`. Limits are numbers in the
host's words: fuel is a 64-bit count, depth and live children are 8-bit.
-/
namespace Calculus.Budget

/-- The size of the fuel account: reserving past it is refused. -/
def fuelLimit : Nat := 2 ^ 64

/-- One agent's budget. -/
structure B where
  fuel : Nat
  granted : Nat
  reserved : Nat
  depth : Nat
  live : Nat
  open_ : Bool
  deriving DecidableEq

/-- The budget of a root agent. -/
def root (fuel depth : Nat) : B := ⟨fuel, fuel, 0, depth, 0, false⟩

/-- A spawn's answer. -/
inductive Verdict where
  | granted | noDepth | full | overflow
  deriving DecidableEq

/-- Reserve a child's budget out of the parent's: at most what was asked and
at most what the parent has left; a refusal changes nothing. -/
def child (p : B) (asked maxLive : Nat) : B × B × Verdict :=
  if p.depth = 0 then (p, root 0 0, .noDepth)
  else if maxLive ≤ p.live then (p, root 0 0, .full)
  else if fuelLimit ≤ p.reserved + min asked p.fuel then (p, root 0 0, .overflow)
  else ({ p with fuel := p.fuel - min asked p.fuel, reserved := p.reserved + min asked p.fuel,
                 live := p.live + 1 },
        ⟨min asked p.fuel, min asked p.fuel, 0, p.depth - 1, 0, true⟩, .granted)

/-- One model request: refused with no fuel left. -/
def spend (b : B) : B × Bool :=
  if b.fuel = 0 then (b, false) else ({ b with fuel := b.fuel - 1 }, true)

/-- A child ends: its unspent fuel returns to its parent and its
reservation is released, once. -/
def refund (p k : B) : B × B × Bool :=
  if k.open_ = false ∨ p.live = 0 ∨ p.reserved < k.granted ∨ k.granted < k.fuel
      ∨ fuelLimit ≤ p.fuel + k.fuel then (p, k, false)
  else ({ p with fuel := p.fuel + k.fuel, reserved := p.reserved - k.granted, live := p.live - 1 },
        { k with fuel := 0, open_ := false }, true)

/-- A child's fuel is at most what was asked and at most what its parent had
left, and its depth is one less than its parent's. -/
theorem budget_narrow (p : B) (asked maxLive : Nat) (h : (child p asked maxLive).2.2 = .granted) :
    (child p asked maxLive).2.1.fuel ≤ asked ∧ (child p asked maxLive).2.1.fuel ≤ p.fuel ∧
    (child p asked maxLive).2.1.depth + 1 = p.depth := by
  unfold child at h ⊢
  repeat' split at h
  all_goals first | (simp at h; done) | skip
  repeat' split
  all_goals simp_all
  all_goals omega

/-- A spawn never gives the parent's account more than it held: its fuel
plus what it reserves for live children is unchanged by a grant (and
unchanged by a refusal). -/
theorem reserve_conserved (p : B) (asked maxLive : Nat) :
    (child p asked maxLive).1.fuel + (child p asked maxLive).1.reserved = p.fuel + p.reserved := by
  unfold child
  repeat' split
  all_goals simp_all
  all_goals omega

/-- A child's unspent fuel returns exactly once: a refund that happens closes
the child's reservation and empties it, gives the parent exactly the
unspent fuel, never more than it held before the spawn, and a second refund
of the closed child is refused. -/
theorem refund_once (p k : B) (h : (refund p k).2.2 = true) :
    k.open_ = true ∧ (refund p k).2.1.open_ = false ∧ (refund p k).2.1.fuel = 0 ∧
    (refund p k).1.fuel = p.fuel + k.fuel ∧
    (refund p k).1.fuel + (refund p k).1.reserved ≤ p.fuel + p.reserved ∧
    ∀ q, (refund q (refund p k).2.1).2.2 = false := by
  by_cases hc : (k.open_ = false ∨ p.live = 0 ∨ p.reserved < k.granted ∨ k.granted < k.fuel ∨
      fuelLimit ≤ p.fuel + k.fuel)
  · simp [refund, hc] at h
  · have h1 : k.open_ = true := by
      cases hk : k.open_ <;> simp_all
    simp only [not_or] at hc
    obtain ⟨-, h2, h3, h4, h5⟩ := hc
    refine ⟨h1, ?_⟩
    simp [refund, h1, h2, h3, h4, h5]
    omega

/-- With no fuel left `spend` refuses and changes nothing: the turn machine
is never given a `Request`; otherwise it takes exactly one. -/
theorem spent_never_requests (b : B) :
    (b.fuel = 0 → (spend b).2 = false ∧ (spend b).1 = b) ∧
    ((spend b).2 = true → 0 < b.fuel ∧ (spend b).1.fuel + 1 = b.fuel) := by
  unfold spend
  split <;> simp_all <;> omega

/-- A spawn at depth zero is refused and changes nothing. -/
theorem depth_bounded (p : B) (asked maxLive : Nat) (h : p.depth = 0) :
    (child p asked maxLive).2.2 = .noDepth ∧ (child p asked maxLive).1 = p := by
  simp [child, h]

/-- A spawn with the live-children limit reached is refused and changes
nothing. -/
theorem fanout_bounded (p : B) (asked maxLive : Nat) (h : maxLive ≤ p.live) (hd : p.depth ≠ 0) :
    (child p asked maxLive).2.2 = .full ∧ (child p asked maxLive).1 = p := by
  simp [child, hd, h]

/-- A granted child holds no more than it was granted. -/
theorem child_within_grant (p : B) (asked maxLive : Nat) :
    (child p asked maxLive).2.1.fuel ≤ (child p asked maxLive).2.1.granted := by
  unfold child
  repeat' split
  all_goals simp_all [root]

end Calculus.Budget
