import Calculus.Listing
import Calculus.AuditEnd
/-!
# A file a shell call wrote where a write rule applies (#748)

RFC 2026-12-19-shell-written-files. A shell call's writes cannot be judged
before the call; the tree is compared before and after, and a file that
changed, that a write rule's `paths` take and that no judged write covers
is reported, and judged after the call by the rule that names it, with the
effect of an audit rule. This is law U over a listing (`owedOf`): the files
a rule takes are the listing, the files a judged write covers are the
cover. And it is law R's search: "the call left no such file" is said only
from two states that were both taken (`search`, the law of
`absence_needs_whole`).

The files are numbered `0 … n-1` by the caller. `taken i` says some write
rule's `paths` take file `i`, `judged i` that a judged write of that path
lies between the two states. A number past a list is `false`.
-/
namespace Calculus.After

/-- The files a write rule takes. -/
def takenFiles (taken : List Bool) : List Nat :=
  (List.range taken.length).filter fun i => taken.getD i false

/-- The files a judged write covers, among those numbered by `taken`. -/
def judgedFiles (taken judged : List Bool) : List Nat :=
  (List.range taken.length).filter fun i => judged.getD i false

/-- The report: the files taken and not judged, in order. -/
def reported (taken judged : List Bool) : List Nat :=
  (List.range taken.length).filter fun i => taken.getD i false && !(judged.getD i false)

/-- A file is in the report exactly when a write rule takes it and no
judged write covers it. -/
theorem mem_reported (taken judged : List Bool) (i : Nat) :
    i ∈ reported taken judged ↔
      i < taken.length ∧ taken.getD i false = true ∧ judged.getD i false = false := by
  simp only [reported, List.mem_filter, List.mem_range, Bool.and_eq_true, Bool.not_eq_true']

/-- A changed file that a write rule takes and nobody judged is in the
report (the member `unnamed_is_owed` leaves over). -/
theorem unjudged_write_is_reported (taken judged : List Bool) (i : Nat)
    (hi : i < taken.length) (ht : taken.getD i false = true) (hj : judged.getD i false = false) :
    i ∈ reported taken judged ∧
      Member.remainder ∈ owedOf (takenFiles taken) (judgedFiles taken judged) := by
  refine ⟨(mem_reported taken judged i).mpr ⟨hi, ht, hj⟩, ?_⟩
  apply unnamed_is_owed (m := i)
  · exact List.mem_filter.mpr ⟨List.mem_range.mpr hi, ht⟩
  · intro hm
    have := (List.mem_filter.mp hm).2
    rw [hj] at this
    exact Bool.noConfusion this

/-- A file no write rule's `paths` take is never in the report, whatever
was judged. -/
theorem outside_paths_never_reported (taken judged : List Bool) (i : Nat)
    (h : taken.getD i false = false) : i ∉ reported taken judged := by
  intro hm
  have := ((mem_reported taken judged i).mp hm).2.1
  rw [h] at this
  exact Bool.noConfusion this

/-- A judged write of the path takes it out of the report. -/
theorem judged_write_not_reported (taken judged : List Bool) (i : Nat)
    (h : judged.getD i false = true) : i ∉ reported taken judged := by
  intro hm
  have := ((mem_reported taken judged i).mp hm).2.2
  rw [h] at this
  exact Bool.noConfusion this

/-- A judged write of another path covers nothing: whether file `i` is in
the report depends on file `i`'s own judgement, and on no other's. -/
theorem other_path_covers_nothing (taken judged judged' : List Bool) (i : Nat)
    (h : judged'.getD i false = judged.getD i false) :
    i ∈ reported taken judged' ↔ i ∈ reported taken judged := by
  rw [mem_reported, mem_reported, h]

/-- The report is empty exactly when every file a rule takes was judged,
and exactly when the account of the taken files is whole. -/
theorem report_whole_iff (taken judged : List Bool) :
    (reported taken judged = [] ↔
      ∀ i, i < taken.length → taken.getD i false = true → judged.getD i false = true) ∧
    (reported taken judged = [] ↔
      whole (owedOf (takenFiles taken) (judgedFiles taken judged)) = true) := by
  have hmem : ∀ i, i ∈ reported taken judged ↔
      i < taken.length ∧ taken.getD i false = true ∧ judged.getD i false = false :=
    mem_reported taken judged
  have hall : reported taken judged = [] ↔
      ∀ i, i < taken.length → taken.getD i false = true → judged.getD i false = true := by
    rw [List.eq_nil_iff_forall_not_mem]
    constructor
    · intro h i hi ht
      cases hj : judged.getD i false
      · exact absurd ((hmem i).mpr ⟨hi, ht, hj⟩) (h i)
      · rfl
    · intro h i hi
      obtain ⟨hl, ht, hj⟩ := (hmem i).mp hi
      have := h i hl ht
      rw [hj] at this
      exact Bool.noConfusion this
  refine ⟨hall, hall.trans ?_⟩
  rw [owed_whole_iff]
  constructor
  · intro h m hm
    have hm' := List.mem_filter.mp hm
    have hl := List.mem_range.mp hm'.1
    exact List.mem_filter.mpr ⟨List.mem_range.mpr hl, h m hl hm'.2⟩
  · intro h i hi ht
    exact (List.mem_filter.mp (h i (List.mem_filter.mpr ⟨List.mem_range.mpr hi, ht⟩))).2

/-- The call's answer: one unjudged file is a witness in any universe;
"none" needs both states. -/
def found (before after : Bool) (owed : Nat) : Tri :=
  search (before && after) (decide (owed ≠ 0))

/-- A call is said to have written nothing a rule names only from two states
that were both taken (`absence_needs_whole`). -/
theorem clean_needs_both_states (before after : Bool) (owed : Nat)
    (h : found before after owed = .no) : before = true ∧ after = true := by
  have := absence_needs_whole (before && after) (decide (owed ≠ 0)) h
  simpa using this

/-- An unjudged file makes the answer yes, whatever states were taken. -/
theorem owed_is_found (before after : Bool) (owed : Nat) (h : owed ≠ 0) :
    found before after owed = .yes := by
  simp [found, search, h]

/-- Whatever the rule would have decided, the call's decision is unchanged:
the report has the effect of an audit rule (`effect_audit_passes`). -/
theorem after_never_refuses (d : Decision) : AuditEnd.effect .audit d = .pass := by
  rfl

end Calculus.After
