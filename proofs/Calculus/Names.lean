import Calculus.Word
/-!
# Agent address slugs, unique suffix assignment, and the tree relation (#1838, #1844)

Makes the uniqueness premise of `spec/HarnessMailRoute.tla` a theorem: a
valid slug is 1..=32 bytes `[a-z][a-z0-9-]*` (a lowercase letter first,
containing neither `'/'` nor `'#'`), `nextSuffix` picks the smallest suffix
`>= 1` absent from ALL already-assigned holders under that parent (live AND
ended), and `canWrite` / `readAccess` state the tree relation for mail and
reading.
-/
namespace Calculus.Names

/-- Maximum byte length of a slug name. -/
def maxSlug : Nat := 32

/-- One already-assigned agent under the same parent and base slug: its suffix
and whether it is still live. -/
structure Holder where
  suffix : Nat
  live : Bool
  deriving DecidableEq, Repr

/-- What a reader may read of a target agent (#1838). -/
inductive ReadAccess where
  | transcript
  | resultOnly
  | denied
  deriving DecidableEq, Repr

/-- Whether a byte is an ASCII lowercase letter (`[a-z]`). -/
def isSlugStart (b : Nat) : Bool :=
  decide (97 ≤ b) && decide (b ≤ 122)

/-- Whether a byte is allowed after the first byte of a slug (`[a-z0-9-]`). -/
def isSlugRest (b : Nat) : Bool :=
  isSlugStart b || (decide (48 ≤ b) && decide (b ≤ 57)) || decide (b = 45)

/-- Whether `bytes` is a valid lowercase ASCII slug (`[a-z][a-z0-9-]*`,
length `1..=32`). -/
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

/-- A valid slug starts with a lowercase ASCII letter and has length at most 32. -/
theorem is_slug_letter_first (first : Nat) (rest : List Nat)
    (h : isSlug (first :: rest) = true) :
    97 ≤ first ∧ first ≤ 122 ∧ (first :: rest).length ≤ 32 := by
  simp only [isSlug, isSlugStart, maxSlug, Bool.and_eq_true, decide_eq_true_eq] at h
  exact ⟨h.1.2.1, h.1.2.2, by simpa using h.1.1⟩

/-- Whether `cand` appears among `holders` (both live and ended agents). -/
def hasSuffix (holders : List Holder) (cand : Nat) : Bool :=
  holders.any (fun h => decide (h.suffix = cand))

/-- `hasSuffix` reports exact membership across live and ended holders. -/
theorem has_suffix_iff (holders : List Holder) (cand : Nat) :
    hasSuffix holders cand = true ↔ ∃ h ∈ holders, h.suffix = cand := by
  simp only [hasSuffix, List.any_eq_true, decide_eq_true_eq]

/-- Search upward from `cand` for at most `fuel` steps for a suffix not in `holders`. -/
def nextSuffixFrom (holders : List Holder) (cand : Nat) : Nat → Nat
  | 0 => cand
  | fuel + 1 =>
    if hasSuffix holders cand then nextSuffixFrom holders (cand + 1) fuel else cand

/-- Smallest suffix `>= 1` not present in `holders` (live or ended). -/
def nextSuffix (holders : List Holder) : Nat :=
  nextSuffixFrom holders 1 holders.length

private theorem nextSuffixFrom_ge (holders : List Holder) (cand fuel : Nat) :
    cand ≤ nextSuffixFrom holders cand fuel := by
  induction fuel generalizing cand with
  | zero => exact Nat.le_refl _
  | succ f ih =>
    simp only [nextSuffixFrom]
    split
    · exact Nat.le_trans (Nat.le_succ cand) (ih (cand + 1))
    · exact Nat.le_refl _

/-- `nextSuffix` is always at least `1`. -/
theorem next_suffix_pos (holders : List Holder) : 1 ≤ nextSuffix holders := by
  unfold nextSuffix
  exact nextSuffixFrom_ge _ 1 _

private theorem filter_strict_drop (holders : List Holder) (cand : Nat)
    (hmem : ∃ h ∈ holders, h.suffix = cand) :
    (holders.filter (fun h => decide (cand + 1 ≤ h.suffix))).length <
    (holders.filter (fun h => decide (cand ≤ h.suffix))).length := by
  induction holders with
  | nil => rcases hmem with ⟨_, hnil, _⟩; cases hnil
  | cons a rest ih =>
    rcases hmem with ⟨h, hmem, hEq⟩
    cases hmem with
    | head =>
      subst hEq
      have h1 : decide (a.suffix + 1 ≤ a.suffix) = false := by simp
      have hle : (rest.filter (fun x => decide (a.suffix + 1 ≤ x.suffix))).length ≤
                 (rest.filter (fun x => decide (a.suffix ≤ x.suffix))).length := by
        clear ih
        induction rest with
        | nil => simp
        | cons b bs ihb =>
          by_cases hb1 : a.suffix + 1 ≤ b.suffix
          · have hb2 : a.suffix ≤ b.suffix := by omega
            simp [hb1, hb2]; omega
          · by_cases hb2 : a.suffix ≤ b.suffix
            · simp [hb1, hb2]; omega
            · simp [hb1, hb2]; omega
      simp [h1]
      omega
    | tail _ ht =>
      have hlt := ih ⟨h, ht, hEq⟩
      by_cases ha1 : cand + 1 ≤ a.suffix
      · have ha2 : cand ≤ a.suffix := by omega
        simp [ha1, ha2]; omega
      · by_cases ha2 : cand ≤ a.suffix
        · simp [ha1, ha2]; omega
        · simp [ha1, ha2]; omega

private theorem nextSuffixFrom_fresh (holders : List Holder) (cand fuel : Nat)
    (hfuel : (holders.filter (fun h => decide (cand ≤ h.suffix))).length ≤ fuel) :
    ∀ h ∈ holders, h.suffix ≠ nextSuffixFrom holders cand fuel := by
  induction fuel generalizing cand with
  | zero =>
    simp only [nextSuffixFrom]
    intro h hmem hEq
    have hnil : holders.filter (fun x => decide (cand ≤ x.suffix)) = [] :=
      List.eq_nil_of_length_eq_zero (Nat.le_zero.mp hfuel)
    have : h ∈ holders.filter (fun x => decide (cand ≤ x.suffix)) := by
      simp [hmem, hEq]
    rw [hnil] at this
    cases this
  | succ f ih =>
    simp only [nextSuffixFrom]
    split
    · rename_i h
      have hmem := (has_suffix_iff holders cand).mp h
      have hdrop := filter_strict_drop holders cand hmem
      exact ih (cand + 1) (by omega)
    · rename_i h
      intro x hx hEq
      exact h ((has_suffix_iff holders cand).mpr ⟨x, hx, hEq⟩)

/-- `nextSuffix` is never held by any already-assigned agent (live or ended). -/
theorem next_suffix_fresh (holders : List Holder) :
    ∀ h ∈ holders, h.suffix ≠ nextSuffix holders := by
  apply nextSuffixFrom_fresh
  exact List.length_filter_le _ _

/-- Adding `nextSuffix` to a duplicate-free session list preserves uniqueness
across live and ended agents. -/
theorem assign_preserves_nodup (holders : List Holder)
    (h : (holders.map Holder.suffix).Nodup) :
    (nextSuffix holders :: holders.map Holder.suffix).Nodup := by
  apply List.nodup_cons.mpr
  refine ⟨?_, h⟩
  intro hmem
  rcases List.mem_map.mp hmem with ⟨x, hx, hEq⟩
  exact next_suffix_fresh holders x hx hEq

/-- Whether `sender` may write mail to `target` (#1838): the person may write
to any agent; an agent may write to its owner, to what it owns, or to its
siblings, and to no one else. -/
def canWrite (isOp : Bool) (sender : Nat) (senderParent : Option Nat)
    (target : Nat) (targetParent : Option Nat) : Bool :=
  if isOp then true
  else if sender = target then false
  else
    let toOwner := match senderParent with | some p => decide (p = target) | none => false
    let toOwned := match targetParent with | some p => decide (p = sender) | none => false
    let toSibling := match senderParent, targetParent with
      | some sp, some tp => decide (sp = tp)
      | _, _ => false
    toOwner || toOwned || toSibling

/-- The person may write to any agent. -/
theorem operator_can_write (sender : Nat) (sp : Option Nat) (target : Nat) (tp : Option Nat) :
    canWrite true sender sp target tp = true := rfl

/-- An agent may write exactly to its owner, what it owns, or its siblings. -/
theorem can_write_iff (sender : Nat) (sp : Option Nat) (target : Nat) (tp : Option Nat) :
    canWrite false sender sp target tp = true ↔
      sender ≠ target ∧
        (sp = some target ∨ tp = some sender ∨ ∃ p, sp = some p ∧ tp = some p) := by
  unfold canWrite
  by_cases heq : sender = target
  · simp [heq]
  · simp only [Bool.false_eq_true, ↓reduceIte, heq, ne_eq, not_false_eq_true, true_and]
    cases sp <;> cases tp <;> simp <;> omega

/-- What `reader` may read of `target` (#1838): the person reads any
transcript; an agent reads the transcript of what it owns and the result of
its siblings; anything outside the relation is denied. -/
def readAccess (isOp : Bool) (reader : Nat) (readerParent : Option Nat)
    (target : Nat) (targetParent : Option Nat) : ReadAccess :=
  if isOp then .transcript
  else if reader = target then .denied
  else
    let owns := match targetParent with | some p => decide (p = reader) | none => false
    if owns then .transcript
    else
      let sibling := match readerParent, targetParent with
        | some rp, some tp => decide (rp = tp)
        | _, _ => false
      if sibling then .resultOnly else .denied

/-- The person may read any agent's full transcript. -/
theorem operator_reads_transcript (reader : Nat) (rp : Option Nat) (target : Nat) (tp : Option Nat) :
    readAccess true reader rp target tp = .transcript := rfl

/-- An agent reads the full transcript of what it owns, and nothing else. -/
theorem read_transcript_iff (reader : Nat) (rp : Option Nat) (target : Nat) (tp : Option Nat) :
    readAccess false reader rp target tp = .transcript ↔
      reader ≠ target ∧ tp = some reader := by
  unfold readAccess
  by_cases heq : reader = target
  · simp [heq]
  · simp only [Bool.false_eq_true, ↓reduceIte, heq, ne_eq, not_false_eq_true, true_and]
    cases rp with
    | none =>
      cases tp with
      | none => simp
      | some t => by_cases ht : t = reader <;> simp [ht]
    | some r =>
      cases tp with
      | none => simp
      | some t => by_cases ht : t = reader <;> by_cases hrt : r = t <;> simp [ht, hrt]

/-- An agent reads the result only of its siblings (same parent, distinct, not owned). -/
theorem read_result_only_iff (reader : Nat) (rp : Option Nat) (target : Nat) (tp : Option Nat) :
    readAccess false reader rp target tp = .resultOnly ↔
      reader ≠ target ∧ tp ≠ some reader ∧ ∃ p, rp = some p ∧ tp = some p := by
  unfold readAccess
  by_cases heq : reader = target
  · simp [heq]
  · simp only [Bool.false_eq_true, ↓reduceIte, heq, ne_eq, not_false_eq_true, true_and]
    cases rp with
    | none =>
      cases tp with
      | none => simp
      | some t => by_cases ht : t = reader <;> simp [ht]
    | some r =>
      cases tp with
      | none => simp
      | some t =>
        by_cases ht : t = reader <;> by_cases hrt : r = t <;> simp [ht, hrt] <;> omega

/-- Reading one's own owner (parent) is denied whenever there is no parent cycle. -/
theorem read_owner_denied (reader target : Nat) (tp : Option Nat)
    (h1 : tp ≠ some reader) (h2 : tp ≠ some target) :
    readAccess false reader (some target) target tp = .denied := by
  unfold readAccess
  by_cases heq : reader = target
  · simp [heq]
  · simp only [Bool.false_eq_true, ↓reduceIte, heq]
    cases tp with
    | none => simp
    | some p =>
      have hp1 : p ≠ reader := fun e => h1 (by simp [e])
      have hp2 : target ≠ p := fun e => h2 (by simp [e])
      simp [hp1, hp2]

end Calculus.Names
