/-!
# Extra asset keys (#419, laws R, U and V)

A successful merge is not a verdict on the pending bytes. The caller
supplies every occurrence, a common name space for the three lists and
an error count only for a completely checked chain.
-/
namespace Calculus

/-- A refusal, with a zero-based position for a key fault. -/
inductive FieldProblem where
  | unresolved | unchecked | invalid
  | reserved (i : Nat) | duplicate (i : Nat) | undeclared (i : Nat)
  deriving DecidableEq

variable {α : Type} [BEq α] [LawfulBEq α]
variable (listed : Bool) (hits : Nat) (rooted : Bool) (errors : Option Nat)
variable (keys reserved declared : List α)

/-- A repeated key is already a fault at its first occurrence. -/
def keyProblem (arg : α × Nat) : Option FieldProblem :=
  if arg.1 ∈ reserved then some (.reserved arg.2)
  else if 1 < keys.count arg.1 then some (.duplicate arg.2)
  else if arg.1 ∈ declared then none else some (.undeclared arg.2)

/-- Resolve the kind, require completed diagnostics, then take the first
fault in argument order. Silence grants no extra keys. -/
def assetFields : Option FieldProblem :=
  if keys = [] then none
  else if ¬(listed ∧ hits = 1 ∧ rooted) then some .unresolved
  else if errors = none then some .unchecked
  else if errors ≠ some 0 then some .invalid
  else keys.zipIdx.findSome? (keyProblem keys reserved declared)

/-- Without extra keys the guard adds no precondition. -/
theorem asset_fields_empty : assetFields listed hits rooted errors [] reserved declared = none := by
  simp [assetFields]

/-- A nonempty merge needs a full listing, one match and a chain to a root. -/
theorem asset_fields_resolved (hne : keys ≠ [])
    (h : assetFields listed hits rooted errors keys reserved declared = none) :
    listed ∧ hits = 1 ∧ rooted := by
  unfold assetFields at h
  split at h; contradiction
  split at h; contradiction
  exact Classical.byContradiction (by assumption)

/-- A nonempty merge needs a completed check with zero errors. -/
theorem asset_fields_checked (hne : keys ≠ [])
    (h : assetFields listed hits rooted errors keys reserved declared = none) :
    errors = some 0 := by
  unfold assetFields at h
  split at h; contradiction
  split at h; contradiction
  split at h; contradiction
  split at h; contradiction
  exact Classical.byContradiction (by assumption)

private theorem clear (h : assetFields listed hits rooted errors keys reserved declared = none)
    (k : α) (hk : k ∈ keys) : ∃ i, keyProblem keys reserved declared (k, i) = none := by
  obtain ⟨i, hi, rfl⟩ := List.mem_iff_getElem.mp hk
  unfold assetFields at h
  split at h
  · rename_i he; simp [he] at hi
  split at h; contradiction
  split at h; contradiction
  split at h; contradiction
  exact ⟨i, List.findSome?_eq_none_iff.mp h _ (List.mem_zipIdx_iff_getElem?.mpr (by simp [hi]))⟩

/-- The supplied names are pairwise distinct and none is protected. -/
theorem asset_fields_once (h : assetFields listed hits rooted errors keys reserved declared = none) :
    keys.Nodup ∧ ∀ k ∈ keys, k ∉ reserved := by
  have step (k : α) (hk : k ∈ keys) : k ∉ reserved ∧ keys.count k ≤ 1 := by
    obtain ⟨i, hi⟩ := clear _ _ _ _ _ _ _ h k hk
    unfold keyProblem at hi
    split at hi; contradiction
    split at hi; contradiction
    exact ⟨by assumption, Nat.not_lt.mp (by assumption)⟩
  refine ⟨List.nodup_iff_count.mpr ?_, fun k hk => (step k hk).1⟩
  intro k
  by_cases hk : k ∈ keys
  · exact (step k hk).2
  · simp [List.count_eq_zero.mpr hk]

/-- Each key needs a declaration, not necessarily a unique one. Repeated
inherited constraints on a single input do not by themselves prevent a merge. -/
theorem asset_fields_declared :
    (assetFields listed hits rooted errors keys reserved declared = none → ∀ k ∈ keys, k ∈ declared) ∧
    (∀ k ∈ declared, k ∉ reserved →
      assetFields true 1 true (some 0) [k] reserved declared = none) := by
  constructor
  · intro h k hk
    obtain ⟨i, hi⟩ := clear _ _ _ _ _ _ _ h k hk
    unfold keyProblem at hi
    split at hi; contradiction
    split at hi; contradiction
    split at hi; assumption
    contradiction
  · intro k hd hr
    simp [assetFields, keyProblem, hd, hr]

/-- With the kind and diagnostics settled, any order of legal keys succeeds.
Among key faults the first bad argument decides, with protection before
duplication and duplication before a missing declaration. -/
theorem asset_fields_exact (other : List α) (hp : keys.Perm other) (fault : FieldProblem) :
    (assetFields true 1 true (some 0) other reserved declared = none ↔
      keys.Nodup ∧ ∀ k ∈ keys, k ∉ reserved ∧ k ∈ declared) ∧
    (assetFields true 1 true (some 0) keys reserved declared = some fault ↔
      ∃ pre a post, keys.zipIdx = pre ++ a :: post ∧
        (if a.1 ∈ reserved then some (.reserved a.2) else if keys.count a.1 > 1 then
          some (.duplicate a.2) else if a.1 ∉ declared then some (.undeclared a.2) else none) = some fault ∧
        ∀ x ∈ pre, keyProblem keys reserved declared x = none) := by
  refine ⟨⟨?_, ?_⟩, ?_⟩
  · intro h
    obtain ⟨hn, hr⟩ := asset_fields_once _ _ _ _ _ _ _ h
    have hd := (asset_fields_declared _ _ _ _ _ _ _).1 h
    exact ⟨hp.nodup_iff.mpr hn, fun k hk =>
      ⟨hr k (hp.mem_iff.mp hk), hd k (hp.mem_iff.mp hk)⟩⟩
  · rintro ⟨hn, hall⟩
    unfold assetFields
    split; rfl
    simp only [and_self, not_true_eq_false, reduceCtorEq, ↓reduceIte]
    apply List.findSome?_eq_none_iff.mpr
    rintro ⟨k, i⟩ hi
    have hm : k ∈ other := List.mem_of_getElem? (List.mem_zipIdx_iff_getElem?.mp hi)
    obtain ⟨hr, hd⟩ := hall _ (hp.mem_iff.mpr hm)
    have hc := List.nodup_iff_count.mp (hp.nodup_iff.mp hn) k
    simp [keyProblem, hr, hd, Nat.not_lt.mpr hc]
  · by_cases he : keys = []
    · simp [assetFields, he]
    · simp [assetFields, he, List.findSome?_eq_some_iff, keyProblem, ite_not]

end Calculus
