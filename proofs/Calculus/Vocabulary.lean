import Calculus.Account
/-!
# Law V: vocabulary (docs/rfcs/2026-11-30-user-vocabulary.md, #275)

A record has places where a word is written: an asset's kind, a
relationship's type, the kind at each of its ends, a state word, a key a
kind requires. A vocabulary says something of a place or says nothing.
Law V puts law U's parts together once, for every place: a word in a
declared place fits or is a misfit; in an undeclared place it is free;
when it cannot be told it is untyped.
-/
namespace Calculus

/-- What a vocabulary says of a word, or of a record. -/
inductive Fit where
  /-- No declaration speaks of it. -/
  | free
  | fits
  /-- A declaration speaks of it and does not list it. -/
  | misfit
  /-- It could not be told. -/
  | untyped
  deriving DecidableEq, Repr

namespace Fit

/-- A fit as a member of law U's universe, with its answer. -/
def account : Fit → Member × Tri
  | .free => (.declaredOut, .yes)
  | .fits => (.judged, .yes)
  | .misfit => (.judged, .no)
  | .untyped => (.remainder, .unknown)

/-- A fit as a word. -/
def tri : Fit → Tri
  | .free => .yes
  | .fits => .yes
  | .misfit => .no
  | .untyped => .unknown

/-- A record's fit from its places: one misfit decides; else one untyped
place; else it fits if any place was judged; else it is free. -/
def all (ps : List Fit) : Fit :=
  if .misfit ∈ ps then .misfit
  else if .untyped ∈ ps then .untyped
  else if .fits ∈ ps then .fits
  else .free

/-- A write of a record is admitted when nothing declared refuses it. -/
def admits : Fit → Bool
  | .free => true
  | .fits => true
  | _ => false

end Fit

/-- Law V: one word in one place. `declared`: does any declaration speak
of this place. `listed`: is the word among those it lists. Each is a word
of law U's `search`, so "nothing declares it" and "it is not listed" each
need every declaration read. -/
def placed (declared listed : Tri) : Fit :=
  match declared, listed with
  | .no, _ => .free
  | .unknown, _ => .untyped
  | .yes, .yes => .fits
  | .yes, .no => .misfit
  | .yes, .unknown => .untyped

/-- "The KB conforms": said of every asset and relationship, and never of
a KB in which nothing was judged. -/
def conforms (rs : List Fit) : Tri := universal false (rs.map Fit.account)

/-- Where nothing is declared, a word is free whatever it is. -/
theorem silence_is_free (l : Tri) : placed .no l = .free := rfl

/-- A place reads free only when every declaration was read and none
speaks of it. -/
theorem free_needs_whole (w f : Bool) (l : Tri) (h : placed (search w f) l = .free) :
    w = true ∧ f = false := by
  revert h; cases w <;> cases f <;> cases l <;> simp [search, placed]

/-- A word that could not be read, or a list that could not be read
whole, is never a misfit. -/
theorem untyped_never_misfit (d l : Tri) (h : d = .unknown ∨ l = .unknown) :
    placed d l ≠ .misfit := by
  rcases h with rfl | rfl
  · cases l <;> simp [placed]
  · cases d <;> simp [placed]

/-- A misfit names a declaration: its place is declared and its word was
read and is not listed. -/
theorem misfit_needs_declared (d l : Tri) (h : placed d l = .misfit) :
    d = .yes ∧ l = .no := by
  revert h; cases d <;> cases l <;> simp [placed]

/-- A judged member's answer is among the judged answers. -/
theorem mem_judgedOf {ms : List (Member × Tri)} {t : Tri} (h : (Member.judged, t) ∈ ms) :
    t ∈ judgedOf ms := by
  unfold judgedOf
  exact List.mem_filterMap.mpr ⟨_, h, by simp⟩

/-- A judged answer of a record's places comes from a judged place. -/
theorem judgedOf_fits {ps : List Fit} {t : Tri} (h : t ∈ judgedOf (ps.map Fit.account)) :
    ∃ p ∈ ps, p.account = (.judged, t) := by
  unfold judgedOf at h
  obtain ⟨m, hm, he⟩ := List.mem_filterMap.mp h
  obtain ⟨p, hp, rfl⟩ := List.mem_map.mp hm
  refine ⟨p, hp, ?_⟩
  cases p <;> simp_all [Fit.account]

/-- A place left over is an untyped one. -/
theorem remainder_fits {ps : List Fit} (h : Member.remainder ∈ (ps.map Fit.account).map (·.1)) :
    Fit.untyped ∈ ps := by
  simp only [List.map_map, List.mem_map, Function.comp] at h
  obtain ⟨p, hp, he⟩ := h
  cases p <;> simp_all [Fit.account]

/-- An untyped place is left over. -/
theorem untyped_remainder {ps : List Fit} (h : Fit.untyped ∈ ps) :
    Member.remainder ∈ (ps.map Fit.account).map (·.1) := by
  simp only [List.map_map, List.mem_map, Function.comp]
  exact ⟨_, h, rfl⟩

/-- A record's fit is law U said of its places. -/
theorem Fit.all_is_universal (ps : List Fit) :
    (Fit.all ps).tri = universal true (ps.map Fit.account) := by
  by_cases hm : Fit.misfit ∈ ps
  · rw [universal_no_of_witness _ _ (mem_judgedOf (List.mem_map.mpr ⟨_, hm, rfl⟩))]
    simp [Fit.all, hm, Fit.tri]
  · have hno : Tri.no ∉ judgedOf (ps.map Fit.account) := by
      intro h
      obtain ⟨p, hp, he⟩ := judgedOf_fits h
      cases p <;> simp_all [Fit.account]
    by_cases hu : Fit.untyped ∈ ps
    · have hw : whole ((ps.map Fit.account).map (·.1)) = false := by
        cases hwh : whole ((ps.map Fit.account).map (·.1))
        · rfl
        · exact absurd (untyped_remainder hu) ((whole_iff_no_remainder _).mp hwh)
      simp only [Fit.all, hm, hu, ↓reduceIte, Fit.tri]
      unfold universal
      rw [if_neg hno, hw]
      rfl
    · have hy : universal true (ps.map Fit.account) = .yes := by
        refine (universal_yes_iff _ _).mpr ⟨?_, ?_, Or.inl rfl⟩
        · exact (whole_iff_no_remainder _).mpr fun h => hu (remainder_fits h)
        · intro t ht
          obtain ⟨p, hp, he⟩ := judgedOf_fits ht
          cases p <;> simp_all [Fit.account]
      rw [hy]
      by_cases hf : Fit.fits ∈ ps <;> simp [Fit.all, hm, hu, hf, Fit.tri]

/-- One misfit place and the record does not fit, whatever else is free or
unread. -/
theorem Fit.misfit_is_witness (ps : List Fit) (h : Fit.misfit ∈ ps) : Fit.all ps = .misfit := by
  simp [Fit.all, h]

/-- A record is free exactly when every place of it is. -/
theorem Fit.free_iff_silent (ps : List Fit) : Fit.all ps = .free ↔ ∀ p ∈ ps, p = .free := by
  constructor
  · intro h p hp
    unfold Fit.all at h
    by_cases hm : Fit.misfit ∈ ps <;> by_cases hu : Fit.untyped ∈ ps <;>
      by_cases hf : Fit.fits ∈ ps <;> simp [hm, hu, hf] at h <;> cases p <;> simp_all
  · intro h
    have hm : Fit.misfit ∉ ps := fun hm => by cases h _ hm
    have hu : Fit.untyped ∉ ps := fun hu => by cases h _ hu
    have hf : Fit.fits ∉ ps := fun hf => by cases h _ hf
    simp [Fit.all, hm, hu, hf]

/-- A record is admitted exactly when none of its places is a misfit or
untyped. -/
theorem Fit.all_admits_iff (ps : List Fit) :
    (Fit.all ps).admits = true ↔ Fit.misfit ∉ ps ∧ Fit.untyped ∉ ps := by
  by_cases hm : Fit.misfit ∈ ps
  · simp [Fit.all, hm, Fit.admits]
  · by_cases hu : Fit.untyped ∈ ps
    · simp [Fit.all, hm, hu, Fit.admits]
    · by_cases hf : Fit.fits ∈ ps <;> simp [Fit.all, hm, hu, hf, Fit.admits]

/-- A record fits exactly when none of its places is a misfit or untyped
and one place was judged and fits. -/
theorem Fit.fits_iff (ps : List Fit) :
    Fit.all ps = .fits ↔ .misfit ∉ ps ∧ .untyped ∉ ps ∧ .fits ∈ ps := by
  by_cases hm : Fit.misfit ∈ ps <;> by_cases hu : Fit.untyped ∈ ps <;>
    by_cases hf : Fit.fits ∈ ps <;> simp [Fit.all, hm, hu, hf]

/-- A declaration takes admissions away; it never makes one. -/
theorem declaring_only_withholds (l : Tri) (ps : List Fit)
    (h : (Fit.all (placed .yes l :: ps)).admits = true) :
    (Fit.all (placed .no l :: ps)).admits = true := by
  rw [Fit.all_admits_iff] at h ⊢
  simp only [List.mem_cons, not_or] at h ⊢
  exact ⟨⟨by simp [placed], h.1.2⟩, ⟨by simp [placed], h.2.2⟩⟩

/-- With nothing declared, every write is admitted. -/
theorem silent_admits_all (ps : List Fit) (h : ∀ p ∈ ps, p = .free) :
    (Fit.all ps).admits = true := by
  rw [(Fit.free_iff_silent ps).mpr h]; rfl

/-- With nothing declared, nothing is said to conform. -/
theorem silent_never_conforms (rs : List Fit) (h : ∀ r ∈ rs, r = .free) :
    conforms rs ≠ .yes := by
  apply empty_never_yes
  apply List.eq_nil_iff_forall_not_mem.mpr
  intro t ht
  obtain ⟨p, hp, he⟩ := judgedOf_fits ht
  rw [h p hp] at he
  simp [Fit.account] at he

/-- The KB conforms only when no record is untyped. -/
theorem conforms_needs_whole (rs : List Fit) (h : Fit.untyped ∈ rs) : conforms rs ≠ .yes :=
  remainder_never_whole _ _ (untyped_remainder h)

/-- One misfit record and the KB does not conform, whatever was left
unread. -/
theorem misfit_never_conforms (rs : List Fit) (h : Fit.misfit ∈ rs) : conforms rs = .no :=
  universal_no_of_witness _ _ (mem_judgedOf (List.mem_map.mpr ⟨_, h, rfl⟩))

/-- "Conforms" read as a table: a misfit record decides; else an untyped
one; else it holds when some record fits, and is unknown when nothing was
judged. -/
theorem conforms_table (rs : List Fit) :
    conforms rs = if Fit.misfit ∈ rs then .no else if Fit.untyped ∈ rs then .unknown
      else if Fit.fits ∈ rs then .yes else .unknown := by
  by_cases hm : Fit.misfit ∈ rs
  · simp [hm, misfit_never_conforms rs hm]
  · have hno : Tri.no ∉ judgedOf (rs.map Fit.account) := by
      intro h
      obtain ⟨p, hp, he⟩ := judgedOf_fits h
      cases p <;> simp_all [Fit.account]
    by_cases hu : Fit.untyped ∈ rs
    · have hw : whole ((rs.map Fit.account).map (·.1)) = false := by
        cases hwh : whole ((rs.map Fit.account).map (·.1))
        · rfl
        · exact absurd (untyped_remainder hu) ((whole_iff_no_remainder _).mp hwh)
      simp only [hm, hu, ↓reduceIte]
      unfold conforms universal
      rw [if_neg hno, hw]
      rfl
    · have hw : whole ((rs.map Fit.account).map (·.1)) = true :=
        (whole_iff_no_remainder _).mpr fun h => hu (remainder_fits h)
      have hall : ∀ t ∈ judgedOf (rs.map Fit.account), t = .yes := by
        intro t ht
        obtain ⟨p, hp, he⟩ := judgedOf_fits ht
        cases p <;> simp_all [Fit.account]
      by_cases hf : Fit.fits ∈ rs
      · simp only [hm, hu, hf, ↓reduceIte]
        refine (universal_yes_iff _ _).mpr ⟨hw, hall, Or.inr ?_⟩
        intro he
        have : Tri.yes ∈ judgedOf (rs.map Fit.account) := mem_judgedOf (List.mem_map.mpr ⟨_, hf, rfl⟩)
        rw [he] at this; cases this
      · have hj : judgedOf (rs.map Fit.account) = [] := by
          apply List.eq_nil_iff_forall_not_mem.mpr
          intro t ht
          obtain ⟨p, hp, he⟩ := judgedOf_fits ht
          cases p <;> simp_all [Fit.account]
        simp only [hm, hu, hf, ↓reduceIte]
        unfold conforms universal
        rw [if_neg hno, hw, hj]
        rfl

end Calculus
