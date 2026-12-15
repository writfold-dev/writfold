import Calculus.Evidence

/-! A gate can stand on another receipt. The filing named in a citation
still has to meet its own time requirement (#432, #433). -/
namespace Calculus

/-- The outer option says whether the catalog was read. The inner one
says whether a resolved lifetime has a finite limit, in seconds. -/
def receiptTime (required : Bool) (life : Option (Option Int)) (recorded now : Option Int) : Tri :=
  if !required then .yes else
  match life, recorded, now with
  | some none, some _, some _ => .yes
  | some (some ttl), some seen, some t => if t - seen > ttl then .no else .yes
  | _, _, _ => .unknown

/-- No age declaration adds no requirement, even without a catalog. -/
theorem no_age_identity (l : Option (Option Int)) (r n : Option Int) :
    receiptTime false l r n = .yes := by simp [receiptTime]

/-- A missing input to a required time pin leaves it unreadable, not live. -/
theorem time_missing_never_holds (l : Option (Option Int)) (r n : Option Int)
    (h : l = none ∨ r = none ∨ n = none) : receiptTime true l r n = .unknown := by
  rcases h with h | h | h <;> simp [h, receiptTime] <;> split <;> simp_all

/-- A finite lifetime holds through equality, not one tick beyond it. -/
theorem time_pin_exact (ttl seen now : Int) :
    receiptTime true (some (some ttl)) (some seen) (some now) = .yes ↔ now ≤ seen + ttl := by
  simp [receiptTime]; omega

/-- The time pin belongs beside every premise, not in an optional list
that a caller can forget to populate. -/
def receiptCounts (about sameSet : Bool) (pins : List Tri) (own : Tri) : Bool :=
  about && sameSet && (Tri.all (own :: pins)).admits

/-- A receipt counts exactly when it is current, including its own clock. -/
theorem receipt_counts_iff (about sameSet : Bool) (pins : List Tri) (own : Tri) :
    receiptCounts about sameSet pins own = true ↔
      about = true ∧ sameSet = true ∧ (∀ p ∈ pins, p = .yes) ∧ own = .yes := by
  simp [receiptCounts, Tri.admits_iff, Tri.all_eq_yes, and_assoc, and_comm]

/-- A path names a filing. Aggregate standing is a further condition,
never the source of this filing's time. -/
def citedPass (about passed gateMet : Bool) (own : Tri) : Standing :=
  stand .checked (about && gateMet && own.admits) (if passed then .yes else .no)

/-- A current pass can ground a path without being the latest pass. -/
theorem ground_receipt_exact (about passed gateMet : Bool) (own : Tri) :
    citedPass about passed gateMet own = .satisfied ↔
      about = true ∧ passed = true ∧ gateMet = true ∧ own = .yes := by
  cases about <;> cases passed <;> cases gateMet <;> cases own <;> decide

/-- Whatever the other filings establish, they cannot renew an aged citation. -/
theorem another_pass_cannot_renew (about passed gateMet : Bool) :
    citedPass about passed gateMet .no = .unmet := by
  simp [citedPass, Tri.admits, stand]

end Calculus
