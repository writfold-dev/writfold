/-!
# Harness background self-update (#1381, docs/rfcs/2026-12-31-harness-self-update.md)

Pure laws over `crates/writfold-core/src/native/update.rs`, linked in
`proofs/Writfold/Conform/Update.lean`.

Four decisions:

1. `newer`: strict release order over `(major, minor, patch)`, with stable
   strictly greater than `-dev.*` on the same triple, and `(dev, devPatch)`
   ordered lexicographically between two dev releases.
2. `eligible`: channel gating — development releases go only to development
   builds, never to stable builds, never to the same version, and never
   downgrade.
3. `decideAction`: whether to skip, notify only, or apply a discovered
   candidate given `[update] mode`, eligibility, install-folder writability,
   and whether an external package manager owns the binaries.
4. `checkDue`: whether a background check is due given `[update] mode`,
   current timestamp, prior check timestamp, and cooldown.
-/
namespace Calculus.Update

/-- A parsed Writfold release version (`major.minor.patch` or `-dev.N[.P]`). -/
structure Version where
  major : Nat
  minor : Nat
  patch : Nat
  isDev : Bool
  dev : Nat
  devPatch : Nat
  deriving DecidableEq

/-- The operator's `[update] mode` setting. -/
inductive Mode where
  | off
  | notify
  | auto
  deriving DecidableEq

/-- What the harness does for a discovered release candidate. -/
inductive Action where
  | skip
  | notify
  | apply
  deriving DecidableEq

/-- Whether `cand` is strictly newer than `cur` in release order. -/
def newer (cur cand : Version) : Bool :=
  if cand.major ≠ cur.major then decide (cand.major > cur.major)
  else if cand.minor ≠ cur.minor then decide (cand.minor > cur.minor)
  else if cand.patch ≠ cur.patch then decide (cand.patch > cur.patch)
  else if cur.isDev && !cand.isDev then true
  else if !cur.isDev && cand.isDev then false
  else if !cur.isDev && !cand.isDev then false
  else if cand.dev ≠ cur.dev then decide (cand.dev > cur.dev)
  else decide (cand.devPatch > cur.devPatch)

/-- Whether `cand` is an eligible upgrade from `cur`. -/
def eligible (cur cand : Version) : Bool :=
  if cand.isDev && !cur.isDev then false
  else newer cur cand

/-- Decide whether to skip, notify only, or apply `cand`. -/
def decideAction (mode : Mode) (cur cand : Version) (writable externalManager : Bool) : Action :=
  match mode with
  | .off => .skip
  | .notify => if eligible cur cand then .notify else .skip
  | .auto =>
    if !eligible cur cand then .skip
    else if writable && !externalManager then .apply
    else .notify

/-- Whether a background update check is due at `now`. -/
def checkDue (mode : Mode) (now last : Nat) (hasLast : Bool) (cooldown : Nat) : Bool :=
  match mode with
  | .off => false
  | .notify | .auto =>
    if !hasLast then true
    else if now < last then false
    else decide (now - last ≥ cooldown)

/-- No version is newer than itself. -/
theorem newer_irrefl (v : Version) : newer v v = false := by
  unfold newer
  cases v with
  | mk maj min pat d dv dp =>
    cases d <;> simp

/-- Release ordering is asymmetric: if `b` is newer than `a`, `a` is never newer than `b`. -/
theorem newer_asymm (a b : Version) (h : newer a b = true) : newer b a = false := by
  cases a with
  | mk amaj amin apat ad adv adp =>
    cases b with
    | mk bmaj bmin bpat bd bdv bdp =>
      unfold newer at h ⊢
      by_cases h1 : bmaj = amaj
      · subst h1
        by_cases h2 : bmin = amin
        · subst h2
          by_cases h3 : bpat = apat
          · subst h3
            cases ad <;> cases bd <;> simp at h ⊢
            by_cases h4 : bdv = adv
            · subst h4
              simp at h ⊢
              omega
            · have h4' : adv ≠ bdv := Ne.symm h4
              simp [h4, h4'] at h ⊢
              omega
          · have h3' : apat ≠ bpat := Ne.symm h3
            simp [h3, h3'] at h ⊢
            omega
        · have h2' : amin ≠ bmin := Ne.symm h2
          simp [h2, h2'] at h ⊢
          omega
      · have h1' : amaj ≠ bmaj := Ne.symm h1
        simp [h1, h1'] at h ⊢
        omega

/-- On the same `(major, minor, patch)`, stable is strictly newer than dev and dev is never newer than stable. -/
theorem stable_beats_dev_same_triple (maj min pat d dp d' dp' : Nat) :
    newer ⟨maj, min, pat, true, d, dp⟩ ⟨maj, min, pat, false, d', dp'⟩ = true ∧
    newer ⟨maj, min, pat, false, d', dp'⟩ ⟨maj, min, pat, true, d, dp⟩ = false := by
  simp [newer]

/-- A candidate is eligible iff channel gating permits it and it is strictly newer. -/
theorem eligible_iff (cur cand : Version) :
    eligible cur cand = true ↔
      (cand.isDev = false ∨ cur.isDev = true) ∧ newer cur cand = true := by
  unfold eligible
  cases hc : cur.isDev <;> cases hd : cand.isDev <;> simp

/-- A stable build never accepts a development release. -/
theorem stable_never_takes_dev (cur cand : Version)
    (hc : cur.isDev = false) (hd : cand.isDev = true) :
    eligible cur cand = false := by
  simp [eligible, hc, hd]

/-- The same version is never an eligible upgrade. -/
theorem eligible_never_same (v : Version) : eligible v v = false := by
  unfold eligible
  cases hv : v.isDev <;> simp [newer_irrefl]

/-- Eligibility never downgrades: if `b` is eligible from `a`, `a` is never eligible from `b`. -/
theorem eligible_never_downgrades (a b : Version) (h : eligible a b = true) :
    eligible b a = false := by
  rw [eligible_iff] at h
  have hna := newer_asymm a b h.2
  unfold eligible
  cases ha : a.isDev <;> cases hb : b.isDev <;> simp [hna]

/-- `Mode.off` always skips. -/
theorem off_always_skips (cur cand : Version) (w ext : Bool) :
    decideAction .off cur cand w ext = .skip := rfl

/-- An ineligible candidate always skips. -/
theorem ineligible_always_skips (mode : Mode) (cur cand : Version) (w ext : Bool)
    (h : eligible cur cand = false) :
    decideAction mode cur cand w ext = .skip := by
  cases mode <;> simp [decideAction, h]

/-- `Mode.notify` never applies updates on disk. -/
theorem notify_never_applies (cur cand : Version) (w ext : Bool) :
    decideAction .notify cur cand w ext ≠ .apply := by
  unfold decideAction
  cases eligible cur cand <;> simp

/-- An unwritable install folder never applies updates on disk. -/
theorem unwritable_never_applies (mode : Mode) (cur cand : Version) (ext : Bool) :
    decideAction mode cur cand false ext ≠ .apply := by
  cases mode <;> unfold decideAction <;> cases eligible cur cand <;> simp

/-- An externally managed install never applies updates on disk. -/
theorem managed_never_applies (mode : Mode) (cur cand : Version) (w : Bool) :
    decideAction mode cur cand w true ≠ .apply := by
  cases mode <;> unfold decideAction <;> cases eligible cur cand <;> cases w <;> simp

/-- `Action.apply` is chosen iff mode is `auto`, candidate is eligible, folder is writable, and no external manager owns it. -/
theorem apply_iff (mode : Mode) (cur cand : Version) (w ext : Bool) :
    decideAction mode cur cand w ext = .apply ↔
      mode = .auto ∧ eligible cur cand = true ∧ w = true ∧ ext = false := by
  cases mode <;> unfold decideAction <;> cases he : eligible cur cand <;> cases w <;> cases ext <;> simp

/-- `Action.skip` is chosen iff mode is `off` or candidate is ineligible. -/
theorem decideAction_skip_iff (mode : Mode) (cur cand : Version) (w ext : Bool) :
    decideAction mode cur cand w ext = .skip ↔
      mode = .off ∨ eligible cur cand = false := by
  cases mode <;> unfold decideAction <;> cases he : eligible cur cand <;> cases w <;> cases ext <;> simp

/-- `Mode.off` is never due to check. -/
theorem off_never_due (now last : Nat) (hasLast : Bool) (cd : Nat) :
    checkDue .off now last hasLast cd = false := rfl

/-- Without a prior check, any non-off mode is due. -/
theorem first_check_due (mode : Mode) (now last cd : Nat) (h : mode ≠ .off) :
    checkDue mode now last false cd = true := by
  cases mode <;> simp [checkDue] at h ⊢

/-- Within the cooldown window, no check is due. -/
theorem cooldown_holds (mode : Mode) (now last cd : Nat) (h : now < last + cd) :
    checkDue mode now last true cd = false := by
  cases mode
  · rfl
  · unfold checkDue
    simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte]
    split
    · rfl
    · simp only [decide_eq_false_iff_not]; omega
  · unfold checkDue
    simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte]
    split
    · rfl
    · simp only [decide_eq_false_iff_not]; omega

/-- Exact characterization of when a background update check is due. -/
theorem checkDue_iff (mode : Mode) (now last : Nat) (hasLast : Bool) (cd : Nat) :
    checkDue mode now last hasLast cd = true ↔
      mode ≠ .off ∧ (hasLast = false ∨ (last ≤ now ∧ cd ≤ now - last)) := by
  cases mode
  · simp [checkDue]
  · cases hasLast
    · simp [checkDue]
    · unfold checkDue
      simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte, ne_eq, reduceCtorEq,
        not_false_eq_true, true_and, false_or]
      split <;> rename_i hlt
      · simp only [Bool.false_eq_true, false_iff, not_and]; omega
      · simp only [decide_eq_true_eq]; omega
  · cases hasLast
    · simp [checkDue]
    · unfold checkDue
      simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte, ne_eq, reduceCtorEq,
        not_false_eq_true, true_and, false_or]
      split <;> rename_i hlt
      · simp only [Bool.false_eq_true, false_iff, not_and]; omega
      · simp only [decide_eq_true_eq]; omega

/-! ## Ground instances -/

example : eligible ⟨0, 7, 0, false, 0, 0⟩ ⟨0, 7, 1, false, 0, 0⟩ = true := by decide
example : eligible ⟨0, 7, 0, false, 0, 0⟩ ⟨0, 8, 0, true, 1, 0⟩ = false := by decide
example : eligible ⟨0, 7, 0, true, 11, 0⟩ ⟨0, 7, 0, true, 12, 0⟩ = true := by decide
example : eligible ⟨0, 7, 0, true, 12, 0⟩ ⟨0, 7, 0, false, 0, 0⟩ = true := by decide
example : eligible ⟨0, 7, 0, true, 12, 0⟩ ⟨0, 7, 0, true, 11, 0⟩ = false := by decide
example : decideAction .auto ⟨0, 7, 0, true, 11, 0⟩ ⟨0, 7, 0, true, 12, 0⟩ true false = .apply := by decide
example : decideAction .auto ⟨0, 7, 0, true, 11, 0⟩ ⟨0, 7, 0, true, 12, 0⟩ false false = .notify := by decide
example : decideAction .auto ⟨0, 7, 0, true, 11, 0⟩ ⟨0, 7, 0, true, 12, 0⟩ true true = .notify := by decide
example : decideAction .notify ⟨0, 7, 0, true, 11, 0⟩ ⟨0, 7, 0, true, 12, 0⟩ true false = .notify := by decide
example : decideAction .off ⟨0, 7, 0, true, 11, 0⟩ ⟨0, 7, 0, true, 12, 0⟩ true false = .skip := by decide
example : checkDue .off 100000 0 false 86400 = false := by decide
example : checkDue .auto 86400 0 true 86400 = true := by decide
example : checkDue .auto 86399 0 true 86400 = false := by decide

end Calculus.Update
