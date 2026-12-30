import Calculus.Word
/-!
# Agent address slugs and unique suffix assignment (#1844)

Makes the uniqueness premise of `spec/HarnessMailRoute.tla` a theorem: a
valid slug contains neither `'/'` nor `'#'`, and `nextSuffix` picks the
smallest suffix `>= 1` absent from the session's already-assigned suffixes
(live or ended), so adding it preserves uniqueness across the session.
-/
namespace Calculus.Names

/-- Maximum byte length of a slug name. -/
def maxSlug : Nat := 64

/-- Whether a byte is an ASCII lowercase letter or digit (`[a-z0-9]`). -/
def isSlugStart (b : Nat) : Bool :=
  (decide (97 ≤ b) && decide (b ≤ 122)) || (decide (48 ≤ b) && decide (b ≤ 57))

/-- Whether a byte is allowed after the first byte of a slug (`[a-z0-9-]`). -/
def isSlugRest (b : Nat) : Bool :=
  isSlugStart b || decide (b = 45)

/-- Whether `bytes` is a valid lowercase ASCII slug (`[a-z0-9][a-z0-9-]*`,
length `1..=64`). -/
def isSlug (bytes : List Nat) : Bool :=
  match bytes with
  | [] => false
  | first :: rest => decide (bytes.length ≤ maxSlug) && isSlugStart first && rest.all isSlugRest

/-- A valid slug contains neither `'/'` (47) nor `'#'` (35). -/
theorem is_slug_no_sep (bytes : List Nat) (h : isSlug bytes = true) :
    47 ∉ bytes ∧ 35 ∉ bytes := by
  cases bytes with
  | nil => simp [isSlug] at h
  | cons first rest =>
    simp only [isSlug, Bool.and_eq_true, List.all_eq_true] at h
    rcases h with ⟨⟨_, hf⟩, hr⟩
    have h47f : 47 ≠ first := by
      intro eq; subst eq; simp [isSlugStart] at hf
    have h35f : 35 ≠ first := by
      intro eq; subst eq; simp [isSlugStart] at hf
    constructor
    · intro hmem
      cases hmem with
      | head => exact h47f rfl
      | tail _ ht =>
        have := hr 47 ht
        simp [isSlugRest, isSlugStart] at this
    · intro hmem
      cases hmem with
      | head => exact h35f rfl
      | tail _ ht =>
        have := hr 35 ht
        simp [isSlugRest, isSlugStart] at this

/-- Whether `cand` appears in `taken`. -/
def hasSuffix (taken : List Nat) (cand : Nat) : Bool :=
  taken.any (fun x => decide (x = cand))

/-- `hasSuffix` reports exact membership. -/
theorem has_suffix_iff (taken : List Nat) (cand : Nat) :
    hasSuffix taken cand = true ↔ cand ∈ taken := by
  simp only [hasSuffix, List.any_eq_true, decide_eq_true_eq]
  constructor
  · rintro ⟨x, hx, rfl⟩; exact hx
  · intro h; exact ⟨cand, h, rfl⟩

/-- Search upward from `cand` for at most `fuel` steps for a suffix not in `taken`. -/
def nextSuffixFrom (taken : List Nat) (cand : Nat) : Nat → Nat
  | 0 => cand
  | fuel + 1 =>
    if hasSuffix taken cand then nextSuffixFrom taken (cand + 1) fuel else cand

/-- Smallest suffix `>= 1` not present in `taken`. -/
def nextSuffix (taken : List Nat) : Nat :=
  nextSuffixFrom taken 1 taken.length

private theorem nextSuffixFrom_ge (taken : List Nat) (cand fuel : Nat) :
    cand ≤ nextSuffixFrom taken cand fuel := by
  induction fuel generalizing cand with
  | zero => exact Nat.le_refl _
  | succ f ih =>
    simp only [nextSuffixFrom]
    split
    · exact Nat.le_trans (Nat.le_succ cand) (ih (cand + 1))
    · exact Nat.le_refl _

/-- `nextSuffix` is always at least `1`. -/
theorem next_suffix_pos (taken : List Nat) : 1 ≤ nextSuffix taken :=
  nextSuffixFrom_ge taken 1 taken.length

private theorem filter_strict_drop (taken : List Nat) (cand : Nat) (hmem : cand ∈ taken) :
    (taken.filter (fun x => decide (cand + 1 ≤ x))).length <
    (taken.filter (fun x => decide (cand ≤ x))).length := by
  induction taken with
  | nil => cases hmem
  | cons a rest ih =>
    cases hmem with
    | head =>
      have h1 : decide (cand + 1 ≤ cand) = false := by simp
      have h2 : decide (cand ≤ cand) = true := by simp
      have hle : (rest.filter (fun x => decide (cand + 1 ≤ x))).length ≤
                 (rest.filter (fun x => decide (cand ≤ x))).length := by
        clear ih
        induction rest with
        | nil => simp
        | cons b bs ihb =>
          by_cases hb1 : cand + 1 ≤ b
          · have hb2 : cand ≤ b := by omega
            simp [hb1, hb2]; omega
          · by_cases hb2 : cand ≤ b
            · simp [hb1, hb2]; omega
            · simp [hb1, hb2]; omega
      simp [h1]
      omega
    | tail _ ht =>
      have hlt := ih ht
      by_cases ha1 : cand + 1 ≤ a
      · have ha2 : cand ≤ a := by omega
        simp [ha1, ha2]; omega
      · by_cases ha2 : cand ≤ a
        · simp [ha1, ha2]; omega
        · simp [ha1, ha2]; omega

private theorem nextSuffixFrom_fresh (taken : List Nat) (cand fuel : Nat)
    (hfuel : (taken.filter (fun x => decide (cand ≤ x))).length ≤ fuel) :
    nextSuffixFrom taken cand fuel ∉ taken := by
  induction fuel generalizing cand with
  | zero =>
    simp only [nextSuffixFrom]
    intro hmem
    have hnil : taken.filter (fun x => decide (cand ≤ x)) = [] :=
      List.eq_nil_of_length_eq_zero (Nat.le_zero.mp hfuel)
    have : cand ∈ taken.filter (fun x => decide (cand ≤ x)) := by
      simp [hmem]
    rw [hnil] at this
    cases this
  | succ f ih =>
    simp only [nextSuffixFrom]
    split
    · rename_i h
      have hmem : cand ∈ taken := (has_suffix_iff taken cand).mp h
      have hdrop := filter_strict_drop taken cand hmem
      exact ih (cand + 1) (by omega)
    · rename_i h
      intro hmem
      exact h ((has_suffix_iff taken cand).mpr hmem)

/-- `nextSuffix` is never among the already-assigned suffixes. -/
theorem next_suffix_fresh (taken : List Nat) : nextSuffix taken ∉ taken := by
  apply nextSuffixFrom_fresh
  exact List.length_filter_le _ _

/-- Adding `nextSuffix` to a duplicate-free session list preserves uniqueness. -/
theorem assign_preserves_nodup (taken : List Nat) (h : taken.Nodup) :
    (nextSuffix taken :: taken).Nodup :=
  List.nodup_cons.mpr ⟨next_suffix_fresh taken, h⟩

end Calculus.Names
