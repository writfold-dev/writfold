import Extracted.WritfoldCore.Account
import Extracted.WritfoldCore.Account.Types
import Extracted.WritfoldCore.Guard.Types

/-!
# An accounted universe (#181, law U)

Theorems over the Aeneas translation of `writfold_core::account`.

- `remainder_spec`: `remainder` is the number of members left over.
- `whole_iff_no_remainder`: nothing is left over exactly when no member
  is `Remainder`.
- `judged_never_counts`, `declared_out_never_counts`: such a member never
  adds to the remainder; `append_remainder`: the remainder of two parts
  adds up.
- `member_spec` (#221, set aside): a read member is judged; an unread one
  is declared out only by a statement about its present bytes
  (`read_never_set_aside`, `set_aside_never_judged`,
  `set_aside_needs_present`, `no_statement_unchanged`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Account

/-- A member left over. -/
def leftB : account.Member → Bool
  | .Remainder => true
  | _ => false

/-- How many members are left over. -/
def leftCount (ms : List account.Member) : Nat := ms.countP leftB

theorem left_spec (m : account.Member) : account.left m ⦃ b => b = leftB m ⦄ := by
  unfold account.left; cases m <;> simp [leftB]

theorem countP_le (ms : List account.Member) : leftCount ms ≤ ms.length :=
  List.countP_le_length

theorem remainder_loop_spec (ms : Slice account.Member) (count index : Usize)
    (hi : index.val ≤ ms.val.length)
    (hc : count.val + leftCount (ms.val.drop index.val) = leftCount ms.val)
    (hb : count.val ≤ index.val) :
    account.remainder_loop ms count index ⦃ r => r.val = leftCount ms.val ⦄ := by
  unfold account.remainder_loop
  apply loop.spec_decr_nat (fun p : Usize × Usize => ms.val.length - p.2.val)
    (fun p : Usize × Usize => p.2.val ≤ ms.val.length ∧
      p.1.val + leftCount (ms.val.drop p.2.val) = leftCount ms.val ∧ p.1.val ≤ p.2.val)
  · rintro ⟨c, i⟩ ⟨hi, hc, hb⟩
    unfold account.remainder_loop.body
    dsimp only at hi hc hb ⊢
    split
    · rename_i hlt
      have hil : i.val < ms.val.length := by scalar_tac
      step as ⟨ m, hm ⟩
      step with left_spec as ⟨ b, hbm ⟩
      have hd : leftCount (ms.val.drop i.val) =
          (if leftB ms.val[i.val] then 1 else 0) + leftCount (ms.val.drop (i.val + 1)) := by
        rw [List.drop_eq_getElem_cons hil]
        unfold leftCount
        rw [List.countP_cons]
        cases leftB ms.val[i.val] <;> simp <;> omega
      split
      · rename_i hbt
        have hl : leftB ms.val[i.val] = true := by rw [← hm, ← hbm]; exact hbt
        step as ⟨ c', hc' ⟩
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
        rw [hd, hl] at hc
        simp at hc
        scalar_tac
      · rename_i hbt
        have hl : leftB ms.val[i.val] = false := by
          rw [← hm, ← hbm]; simpa using hbt
        step as ⟨ i', hi' ⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac, by scalar_tac⟩
        rw [hd, hl] at hc
        simp at hc
        scalar_tac
    · rename_i hge
      simp only [WP.spec_ok]
      rw [List.drop_of_length_le (by scalar_tac)] at hc
      simpa [leftCount] using hc
  · exact ⟨hi, hc, hb⟩

/-- `remainder` is the number of members left over. -/
theorem remainder_spec (ms : Slice account.Member) :
    account.remainder ms ⦃ r => r.val = leftCount ms.val ⦄ := by
  unfold account.remainder
  exact remainder_loop_spec ms 0#usize 0#usize (by simp) (by simp) (by simp)

/-- Nothing is left over exactly when no member is `Remainder`. -/
theorem whole_iff_no_remainder (ms : Slice account.Member) :
    account.whole ms ⦃ b => b = true ↔ account.Member.Remainder ∉ ms.val ⦄ := by
  unfold account.whole
  step with remainder_spec as ⟨ r, hr ⟩
  simp only [WP.spec_ok, decide_eq_true_eq]
  constructor
  · intro h hm
    have : r.val = 0 := by rw [h]; rfl
    rw [hr, leftCount, List.countP_eq_zero] at this
    exact absurd (this _ hm) (by simp [leftB])
  · intro h
    apply UScalar.eq_of_val_eq
    rw [hr]
    show List.countP leftB ms.val = 0
    rw [List.countP_eq_zero]
    intro m hm hl
    cases m <;> simp_all [leftB]

/-- A judged member never adds to the remainder. -/
theorem judged_never_counts (ms : List account.Member) :
    leftCount (.Judged :: ms) = leftCount ms := by simp [leftCount, leftB]

/-- A member declared out never adds to the remainder. -/
theorem declared_out_never_counts (ms : List account.Member) :
    leftCount (.DeclaredOut :: ms) = leftCount ms := by simp [leftCount, leftB]

/-- The remainder of two parts is the sum of theirs. -/
theorem append_remainder (xs ys : List account.Member) :
    leftCount (xs ++ ys) = leftCount xs + leftCount ys := by
  simp [leftCount, List.countP_append]

/-! ## The mirror: an existential word (#229) -/

/-- `search`: met with a witness; unmet only over a whole universe. -/
def searchF (whole found : Bool) : guard.Fact :=
  if found then .Met else if whole then .Unmet else .Unknown

theorem search_spec (w f : Bool) : account.search w f ⦃ r => r = searchF w f ⦄ := by
  unfold account.search
  cases w <;> cases f <;> simp [searchF]

/-! ## The dual: a universal word (#475) -/

/-- `every`: refuted by one counterexample; met only over a whole universe. -/
def everyF (whole counter : Bool) : guard.Fact :=
  if counter then .Unmet else if whole then .Met else .Unknown

/-- Met and unmet exchanged. -/
def dualF : guard.Fact → guard.Fact
  | .Met => .Unmet
  | .Unmet => .Met
  | .Unknown => .Unknown

theorem every_spec (w c : Bool) : account.every w c ⦃ r => r = everyF w c ⦄ := by
  unfold account.every
  cases w <;> cases c <;> simp [everyF]

/-- One counterexample refutes it, whatever was read. -/
theorem every_counter_unmet (w : Bool) : account.every w true ⦃ r => r = .Unmet ⦄ :=
  WP.spec_mono (every_spec w true) (fun r h => by simp [h, everyF])

/-- A partial universe never says every one holds. -/
theorem every_partial_not_met (c : Bool) : account.every false c ⦃ r => r ≠ .Met ⦄ :=
  WP.spec_mono (every_spec false c) (fun r h => by cases c <;> simp [h, everyF])

/-- It is `search` with met and unmet exchanged. -/
theorem every_dual_search (w c : Bool) : everyF w c = dualF (searchF w c) := by
  cases w <;> cases c <;> simp [everyF, searchF, dualF]

/-! ## Who may set a member aside (#221, RFC 2026-11-29-set-aside-on-the-record) -/

/-- `member`: judged when read; declared out by a statement about the
present bytes; otherwise left over. -/
def memberF (read stated aboutPresent : Bool) : account.Member :=
  if read then .Judged else if stated && aboutPresent then .DeclaredOut else .Remainder

theorem member_spec (r s p : Bool) :
    account.member r s p ⦃ m => m = memberF r s p ⦄ := by
  unfold account.member
  cases r <;> cases s <;> cases p <;> simp [memberF]

/-- A member that was read cannot be set aside. -/
theorem read_never_set_aside (s p : Bool) :
    account.member true s p ⦃ m => m = .Judged ⦄ :=
  WP.spec_mono (member_spec true s p) (fun m h => by simp [h, memberF])

/-- Setting a member aside never judges it. -/
theorem set_aside_never_judged (s p : Bool) :
    account.member false s p ⦃ m => m ≠ .Judged ⦄ :=
  WP.spec_mono (member_spec false s p) (fun m h => by
    subst h; cases s <;> cases p <;> simp [memberF])

/-- A statement about other bytes sets nothing aside. -/
theorem set_aside_needs_present (r s : Bool) :
    account.member r s false ⦃ m => m ≠ .DeclaredOut ⦄ :=
  WP.spec_mono (member_spec r s false) (fun m h => by
    subst h; cases r <;> cases s <;> simp [memberF])

/-- With no statement, a member counts as it did before: judged when read,
else left over. -/
theorem no_statement_unchanged (r p : Bool) :
    account.member r false p ⦃ m => m = if r then .Judged else .Remainder ⦄ :=
  WP.spec_mono (member_spec r false p) (fun m h => by
    subst h; cases r <;> cases p <;> simp [memberF])

end Writfold.Core.Account
