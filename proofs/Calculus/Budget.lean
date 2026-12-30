/-!
# Budgets for children (#525, docs/rfcs/2026-12-18-subagents-and-tools.md)

A child gets a budget and can never spend more than its parent had left.
Model requests (fuel) are reserved out of the parent's account at the spawn
and returned once at the child's end; spawn depth is one less at every
spawn; live children are bounded. A spent budget refuses the next request,
so the turn machine is never given a `Request`. Limits are numbers in the
host's words: fuel is a 64-bit count, depth and live children are 8-bit.

The spawns of one response share what the parent has. The share is fixed
when the response arrives, so which of them is carried out first changes
nothing; the parent keeps one request to read the reports with; and a spawn
that would be given none is refused.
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
  | granted | noDepth | full | overflow | noRequests
  deriving DecidableEq

/-- What each spawn of one response may be granted, of the `fuel` the
parent held when the response arrived and the `together` spawns it asked
for. A spawn that named no number counts the parent as one more sharer. -/
def share (fuel together : Nat) (named : Bool) : Nat :=
  if named then (fuel - 1) / max together 1 else (fuel - 1) / (together + 1)

/-- Reserve a child's budget out of the parent's: at most what was asked, at
most the response's share, and never the parent's last request; a refusal
changes nothing. -/
def child (p : B) (asked cap maxLive : Nat) : B × B × Verdict :=
  if p.depth = 0 then (p, root 0 0, .noDepth)
  else if maxLive ≤ p.live then (p, root 0 0, .full)
  else if min asked (min cap (p.fuel - 1)) = 0 then (p, root 0 0, .noRequests)
  else if fuelLimit ≤ p.reserved + min asked (min cap (p.fuel - 1)) then (p, root 0 0, .overflow)
  else ({ p with fuel := p.fuel - min asked (min cap (p.fuel - 1)),
                 reserved := p.reserved + min asked (min cap (p.fuel - 1)),
                 live := p.live + 1 },
        ⟨min asked (min cap (p.fuel - 1)), min asked (min cap (p.fuel - 1)), 0,
          p.depth - 1, 0, true⟩, .granted)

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

/-- Grant `add` more model requests to a budget without disturbing any live
child reservations (`fuel_conserved`, #1839). -/
def grant (b : B) (add : Nat) : B × Bool :=
  if fuelLimit ≤ b.fuel + add ∨ fuelLimit ≤ b.granted + add then (b, false)
  else ({ b with fuel := b.fuel + add, granted := b.granted + add }, true)

/-- Hand a live child turn `k` from its current owner `f` up one level to
`f`'s own owner `t` (#1840): `k`'s reservation moves from `f` to `t` so when
`k` ends its unspent fuel returns to `t`. -/
def handOver (f t k : B) (maxLive : Nat) : B × B × Bool :=
  if k.open_ = false ∨ f.open_ = false ∨ f.live = 0 ∨ maxLive ≤ t.live
      ∨ f.reserved < k.granted ∨ f.granted < k.granted
      ∨ f.granted - k.granted < f.fuel then (f, t, false)
  else ({ f with granted := f.granted - k.granted, reserved := f.reserved - k.granted,
                 live := f.live - 1 },
        { t with live := t.live + 1 }, true)

/-- A grant adds `add` to fuel and granted without touching reservations or live count. -/
theorem grant_conserves (b : B) (add : Nat) (h : (grant b add).2 = true) :
    (grant b add).1.fuel = b.fuel + add ∧
    (grant b add).1.granted = b.granted + add ∧
    (grant b add).1.reserved = b.reserved ∧
    (grant b add).1.live = b.live := by
  unfold grant at h ⊢
  split at h
  · simp at h
  · rename_i hok
    simp [hok]

/-- Handing a live child turn up one level conserves every agent's fuel, moves
the child's reservation cleanly to the new owner, keeps `f.fuel ≤ f.granted`,
and preserves total live count across `f` and `t`. -/
theorem hand_over_conserves (f t k : B) (maxLive : Nat)
    (h : (handOver f t k maxLive).2.2 = true) :
    (handOver f t k maxLive).1.fuel = f.fuel ∧
    (handOver f t k maxLive).2.1.fuel = t.fuel ∧
    (handOver f t k maxLive).1.granted + k.granted = f.granted ∧
    (handOver f t k maxLive).1.reserved + k.granted = f.reserved ∧
    (handOver f t k maxLive).1.fuel ≤ (handOver f t k maxLive).1.granted ∧
    (handOver f t k maxLive).1.live + (handOver f t k maxLive).2.1.live = f.live + t.live := by
  unfold handOver at h ⊢
  split at h
  · simp at h
  · rename_i hok
    simp only [hok, ↓reduceIte]
    simp only [not_or, Nat.not_lt, Nat.not_le] at hok
    obtain ⟨_, _, hl, _, hr, hg, hf⟩ := hok
    refine ⟨trivial, trivial, by omega, by omega, by omega, by omega⟩

/-- Fuel conservation across a hand-over followed by both turns ending:
returning `f` and `k` to `t` gives back exactly `f.fuel + k.fuel` and
releases `f.granted` (including `k.granted`) from `t.reserved`. -/
theorem hand_over_refund_conserved (f t k : B) (maxLive : Nat)
    (h : (handOver f t k maxLive).2.2 = true)
    (htr : f.granted ≤ t.reserved)
    (htl : 1 ≤ t.live)
    (hkf : k.fuel ≤ k.granted)
    (hcap : t.fuel + f.fuel + k.fuel < fuelLimit) :
    let f' := (handOver f t k maxLive).1
    let t' := (handOver f t k maxLive).2.1
    let r1 := refund t' f'
    let r2 := refund r1.1 k
    r1.2.2 = true ∧ r2.2.2 = true ∧
    r2.1.fuel = t.fuel + f.fuel + k.fuel ∧
    r2.1.reserved + f.granted = t.reserved ∧
    r2.1.live + 1 = t.live := by
  unfold handOver at h
  split at h
  · simp at h
  · rename_i hok
    simp only [not_or, Nat.not_lt, Nat.not_le] at hok
    obtain ⟨hko, hfo, hfl, htlmax, hfr, hfg, hff⟩ := hok
    have hktrue : k.open_ = true := by cases hkv : k.open_ <;> simp_all
    have hftrue : f.open_ = true := by cases hfv : f.open_ <;> simp_all
    dsimp only
    have hcond : ¬(k.open_ = false ∨ f.open_ = false ∨ f.live = 0 ∨ maxLive ≤ t.live ∨
        f.reserved < k.granted ∨ f.granted < k.granted ∨ f.granted - k.granted < f.fuel) := by
      simp only [hktrue, hftrue, Bool.true_eq_false, false_or]
      omega
    have hf' : (handOver f t k maxLive).1 =
        { f with granted := f.granted - k.granted, reserved := f.reserved - k.granted,
                 live := f.live - 1 } := by
      simp [handOver, hcond]
    have ht' : (handOver f t k maxLive).2.1 = { t with live := t.live + 1 } := by
      simp [handOver, hcond]
    rw [hf', ht']
    have hr1c : ¬(f.open_ = false ∨ t.live + 1 = 0 ∨ t.reserved < f.granted - k.granted ∨
        f.granted - k.granted < f.fuel ∨ fuelLimit ≤ t.fuel + f.fuel) := by
      simp only [hftrue, Bool.true_eq_false, false_or]
      omega
    have hr2c : ¬(k.open_ = false ∨ t.live + 1 - 1 = 0 ∨
        t.reserved - (f.granted - k.granted) < k.granted ∨ k.granted < k.fuel ∨
        fuelLimit ≤ t.fuel + f.fuel + k.fuel) := by
      simp only [hktrue, Bool.true_eq_false, false_or]
      omega
    simp only [refund, hr1c, hr2c, ↓reduceIte]
    refine ⟨trivial, trivial, trivial, by omega, by omega⟩

/-- A child's fuel is at most what was asked and at most what its parent had
left, and its depth is one less than its parent's. -/
theorem budget_narrow (p : B) (asked cap maxLive : Nat)
    (h : (child p asked cap maxLive).2.2 = .granted) :
    (child p asked cap maxLive).2.1.fuel ≤ asked ∧ (child p asked cap maxLive).2.1.fuel ≤ cap ∧
    (child p asked cap maxLive).2.1.fuel ≤ p.fuel ∧
    (child p asked cap maxLive).2.1.depth + 1 = p.depth := by
  unfold child at h ⊢
  repeat' split at h
  all_goals first | (simp at h; done) | skip
  repeat' split
  all_goals simp_all
  all_goals omega

/-- A spawn never gives the parent's account more than it held: its fuel
plus what it reserves for live children is unchanged by a grant (and
unchanged by a refusal). -/
theorem reserve_conserved (p : B) (asked cap maxLive : Nat) :
    (child p asked cap maxLive).1.fuel + (child p asked cap maxLive).1.reserved =
      p.fuel + p.reserved := by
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
theorem depth_bounded (p : B) (asked cap maxLive : Nat) (h : p.depth = 0) :
    (child p asked cap maxLive).2.2 = .noDepth ∧ (child p asked cap maxLive).1 = p := by
  simp [child, h]

/-- A spawn with the live-children limit reached is refused and changes
nothing. -/
theorem fanout_bounded (p : B) (asked cap maxLive : Nat) (h : maxLive ≤ p.live)
    (hd : p.depth ≠ 0) :
    (child p asked cap maxLive).2.2 = .full ∧ (child p asked cap maxLive).1 = p := by
  simp [child, hd, h]

/-- A granted child holds no more than it was granted. -/
theorem child_within_grant (p : B) (asked cap maxLive : Nat) :
    (child p asked cap maxLive).2.1.fuel ≤ (child p asked cap maxLive).2.1.granted := by
  unfold child
  repeat' split
  all_goals simp_all [root]

/-- A granted child can make at least one request: none is started that
would be refused its first. -/
theorem granted_can_work (p : B) (asked cap maxLive : Nat)
    (h : (child p asked cap maxLive).2.2 = .granted) :
    1 ≤ (child p asked cap maxLive).2.1.fuel := by
  unfold child at h ⊢
  repeat' split at h
  all_goals first | (simp at h; done) | skip
  repeat' split
  all_goals simp_all
  all_goals omega

/-- A spawn always leaves its parent at least one request. -/
theorem parent_keeps_one (p : B) (asked cap maxLive : Nat)
    (h : (child p asked cap maxLive).2.2 = .granted) :
    1 ≤ (child p asked cap maxLive).1.fuel := by
  unfold child at h ⊢
  repeat' split at h
  all_goals first | (simp at h; done) | skip
  repeat' split
  all_goals simp_all
  all_goals omega

/-! ## The spawns of one response -/

/-- What one spawn of a response gets: what it asks, `(asked, named)`, at
most its share. -/
def amount (fuel together : Nat) (a : Nat × Bool) : Nat := min a.1 (share fuel together a.2)

/-- The spawns of one response, carried out one after another: the parent,
and what each child holds (none for a refused one). -/
def spawnAll (p : B) (fuel together maxLive : Nat) : List (Nat × Bool) → B × List Nat
  | [] => (p, [])
  | a :: rest =>
    let one := child p a.1 (share fuel together a.2) maxLive
    let after := spawnAll one.1 fuel together maxLive rest
    (after.1, one.2.1.fuel :: after.2)

/-- A list of numbers, none above `c`, adds up to at most `c` for each. -/
theorem sum_le_of_each (l : List Nat) (c : Nat) (h : ∀ x ∈ l, x ≤ c) : l.sum ≤ l.length * c := by
  induction l with
  | nil => simp
  | cons x rest ih =>
    have hx := h x (by simp)
    have hr := ih (fun y hy => h y (by simp [hy]))
    simp only [List.sum_cons, List.length_cons, Nat.succ_mul]
    omega

/-- All the spawns of a response together never take the parent's last
request: what they are given adds up to less than it held. -/
theorem shares_fit (fuel : Nat) (asks : List (Nat × Bool)) :
    (asks.map (fun a => min a.1 (share fuel asks.length a.2))).sum ≤ fuel - 1 := by
  have each : ∀ x ∈ asks.map (fun a => min a.1 (share fuel asks.length a.2)),
      x ≤ (fuel - 1) / max asks.length 1 := by
    intro x hx
    obtain ⟨a, -, rfl⟩ := List.mem_map.mp hx
    refine Nat.le_trans (Nat.min_le_right _ _) ?_
    unfold share
    split
    · exact Nat.le_refl _
    · exact Nat.div_le_div_left (by omega) (by omega)
  refine Nat.le_trans (sum_le_of_each _ _ each) ?_
  rw [List.length_map]
  refine Nat.le_trans (Nat.mul_le_mul_right _ (Nat.le_max_left _ 1)) ?_
  exact Nat.mul_div_le _ _

/-- When no spawn of a response names a number, the parent keeps at least as
much as any child it made in it. -/
theorem parent_keeps_a_share (fuel : Nat) (asks : List (Nat × Bool)) (hf : 0 < fuel)
    (unnamed : ∀ a ∈ asks, a.2 = false) :
    ∀ g ∈ asks.map (fun a => min a.1 (share fuel asks.length a.2)),
      g ≤ fuel - (asks.map (fun a => min a.1 (share fuel asks.length a.2))).sum := by
  have each : ∀ x ∈ asks.map (fun a => min a.1 (share fuel asks.length a.2)),
      x ≤ (fuel - 1) / (asks.length + 1) := by
    intro x hx
    obtain ⟨a, ha, rfl⟩ := List.mem_map.mp hx
    refine Nat.le_trans (Nat.min_le_right _ _) ?_
    simp [share, unnamed a ha]
  intro g hg
  have hg' := each g hg
  have hs := sum_le_of_each _ _ each
  rw [List.length_map] at hs
  have hq : (asks.length + 1) * ((fuel - 1) / (asks.length + 1)) ≤ fuel - 1 := Nat.mul_div_le _ _
  rw [Nat.succ_mul] at hq
  omega

/-- With room for them, every spawn of a response gets its own amount,
whatever came before it. -/
theorem spawn_all_amounts (fuel together maxLive : Nat) (asks : List (Nat × Bool)) (p : B)
    (hd : p.depth ≠ 0) (hl : p.live + asks.length ≤ maxLive)
    (hf : (asks.map (amount fuel together)).sum < p.fuel)
    (ho : p.reserved + (asks.map (amount fuel together)).sum < fuelLimit) :
    (spawnAll p fuel together maxLive asks).2 = asks.map (amount fuel together) := by
  induction asks generalizing p with
  | nil => rfl
  | cons a rest ih =>
    simp only [List.map_cons, List.sum_cons, List.length_cons] at hf ho hl ⊢
    have hm : min a.1 (min (share fuel together a.2) (p.fuel - 1)) = amount fuel together a := by
      unfold amount at hf ⊢
      omega
    have live : ¬maxLive ≤ p.live := by omega
    by_cases h0 : amount fuel together a = 0
    · have one : child p a.1 (share fuel together a.2) maxLive = (p, root 0 0, .noRequests) := by
        simp [child, hd, live, hm, h0]
      simp only [spawnAll, one]
      rw [ih p hd (by omega) (by omega) (by omega), h0]
      rfl
    · have fits : ¬fuelLimit ≤ p.reserved + amount fuel together a := by omega
      have one : child p a.1 (share fuel together a.2) maxLive =
          ({ p with fuel := p.fuel - amount fuel together a,
                    reserved := p.reserved + amount fuel together a, live := p.live + 1 },
            ⟨amount fuel together a, amount fuel together a, 0, p.depth - 1, 0, true⟩,
            .granted) := by
        simp [child, hd, live, hm, h0, fits]
      simp only [spawnAll, one]
      rw [ih]
      · exact hd
      · show p.live + 1 + rest.length ≤ maxLive
        omega
      · show (rest.map (amount fuel together)).sum < p.fuel - amount fuel together a
        omega
      · show p.reserved + amount fuel together a + (rest.map (amount fuel together)).sum
          < fuelLimit
        omega

/-- The order of a response's spawns does not matter: in either order each
gets the same, so what is granted is only reordered. -/
theorem order_does_not_matter (p : B) (maxLive : Nat) (asks other : List (Nat × Bool))
    (same : asks.Perm other) (hd : p.depth ≠ 0) (hl : p.live + asks.length ≤ maxLive)
    (hf : 0 < p.fuel) (ho : p.reserved + p.fuel ≤ fuelLimit) :
    (spawnAll p p.fuel asks.length maxLive asks).2.Perm
      (spawnAll p p.fuel asks.length maxLive other).2 := by
  have fit : (asks.map (amount p.fuel asks.length)).sum ≤ p.fuel - 1 := shares_fit p.fuel asks
  have perm := same.map (amount p.fuel asks.length)
  have total : (other.map (amount p.fuel asks.length)).sum =
      (asks.map (amount p.fuel asks.length)).sum := by
    exact (List.Perm.sum_nat perm).symm
  rw [spawn_all_amounts p.fuel asks.length maxLive asks p hd hl (by omega) (by omega),
    spawn_all_amounts p.fuel asks.length maxLive other p hd (by rw [← same.length_eq]; exact hl)
      (by omega) (by omega)]
  exact perm

end Calculus.Budget
