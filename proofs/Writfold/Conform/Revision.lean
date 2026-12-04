import Writfold.Revision
import Writfold.Conform.Words
import Calculus.Referent
import Calculus.Account
import Calculus.Life
import Writfold.Conform.WordsReferent
import Writfold.Referent

/-!
# Record revisions and replacement linked (#256)

`revision::cited` is `Calculus.settle` (law A): at the cited state the
comparison of the cited revision with the present one is resolved only
when the present revision could be read. `revision::current` is the
present's side of `Calculus.Reading.refresh` (law T): it decides whether a
reading is current from the verdict alone, so the record's state is kept
(`Reading.refresh_keeps`). `revision::old` is `Calculus.resolve` over the
places that hold the cited revision (law R): the present file above a
commit of this clone, and nothing else; the successor's text is never a
candidate, so it is never chosen, and with no candidate the judgement is
unknown. `revision::successor` is `Calculus.universal` over the chain's
links (law U): a current successor is told only over a whole chain.
`revision::hop` is `Calculus.account` of one link.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-! ## Law A: a pinned record citation -/

/-- Whether the comparison is resolved: at the cited state, only when the
present revision could be read. -/
def revisionResolved : Option (Option Bool) → pin.Pin → Bool
  | some (some true), .Aged => false
  | some (some true), .Unreadable => false
  | _, _ => true

/-- What the comparison says: at the cited state, fresh when the
revision is the cited one and changed otherwise; elsewhere, the state's
verdict. -/
def revisionSaid : Option (Option Bool) → pin.Pin → verdict.Verdict
  | some (some true), .Held => .Fresh
  | some (some true), _ => .Changed
  | s, _ => Core.Verdict.observedOf (.State s)

theorem revision_cited_implements (s : Option (Option Bool)) (p : pin.Pin) :
    revision.cited s p ⦃ v =>
      v = Calculus.settle verdictWords (revisionResolved s p) true (revisionSaid s p) ⦄ := by
  apply WP.spec_mono (Core.Revision.cited_spec s p)
  intro v hv; subst hv
  rcases s with _ | _ | b
  · cases p <;> simp [Core.Revision.citedOf, revisionResolved, revisionSaid, Calculus.settle,
      verdictWords, Core.Verdict.observedOf]
  · cases p <;> simp [Core.Revision.citedOf, revisionResolved, revisionSaid, Calculus.settle,
      verdictWords, Core.Verdict.observedOf]
  · cases b <;> cases p <;> simp [Core.Revision.citedOf, revisionResolved, revisionSaid,
      Calculus.settle, verdictWords, Core.Verdict.observedOf, Core.Referent.claimsB]

/-- Law A at a pinned citation, transferred: a revision that cannot be read
supports no verdict. -/
theorem cited_unread_unknown :
    revision.cited (some (some true)) .Unreadable ⦃ v => v = verdictWords.unknown ⦄ := by
  apply WP.spec_mono (revision_cited_implements _ _)
  intro v hv; rw [hv]
  exact Calculus.unresolved_never_judged verdictWords true _

/-! ## Law T: state and currency stay apart -/

/-- `revision::current` judges a reading against the present from the
citation's verdict alone: refreshing any reading with it sets `current` to
the verdict's `Tri` and keeps everything else. -/
theorem current_implements (S : Type) (r : Calculus.Reading S) (v : verdict.Verdict) :
    revision.current v ⦃ f =>
      Calculus.Reading.refresh r (factTri f) = { r with current := verdictTri v } ⦄ := by
  apply WP.spec_mono (Core.Revision.current_spec v)
  intro f hf; subst hf
  cases v <;> rfl

/-- Law T, transferred: a reading's state and manner are what the records
say, whatever the citation's verdict. -/
theorem current_keeps_state (S : Type) (r : Calculus.Reading S) (v : verdict.Verdict) :
    revision.current v ⦃ f => (Calculus.Reading.refresh r (factTri f)).state = r.state ∧
      (Calculus.Reading.refresh r (factTri f)).manner = r.manner ⦄ := by
  apply WP.spec_mono (Core.Revision.current_spec v)
  intro f _
  exact ⟨(Calculus.Reading.refresh_keeps r _).1, (Calculus.Reading.refresh_keeps r _).2.1⟩

/-! ## Law R: the place a cited revision is read from -/

/-- The texts a candidate can offer. `successor` is listed so that the
theorems can say it is never chosen. -/
inductive CitedText where
  | present | earlier | successor
  deriving DecidableEq, Repr

/-- The present file offers the cited revision, at the stronger level,
when the pin holds. -/
def presentText : pin.Pin → List (Calculus.Candidate CitedText)
  | .Held => [⟨1, some .present⟩]
  | _ => []

/-- The candidates: the present file, then a commit of this clone that
holds the revision. -/
def texts (p : pin.Pin) (c : Bool) : List (Calculus.Candidate CitedText) :=
  presentText p ++ (if c then [⟨0, some .earlier⟩] else [])

def routeOf : Calculus.Resolution CitedText → revision.Old
  | .one .present => .Here
  | .one .earlier => .Earlier
  | _ => .Unresolved

theorem old_implements (p : pin.Pin) (c : Bool) :
    revision.old p c ⦃ o => o = routeOf (Calculus.resolve (texts p c)) ⦄ := by
  apply WP.spec_mono (Core.Revision.old_spec p c)
  intro o ho; subst ho
  cases p <;> cases c <;> rfl

/-- Law R: the successor is never the cited revision's text, since no
candidate offers it (`Calculus.resolve_one_mem`). -/
theorem old_never_successor (p : pin.Pin) (c : Bool) :
    Calculus.resolve (texts p c) ≠ .one .successor := by
  intro h
  obtain ⟨cand, hm, _, hr⟩ := Calculus.resolve_one_mem h
  have hoff : ∀ d ∈ texts p c, d.referent ≠ some .successor := by
    cases p <;> cases c <;> simp [texts, presentText]
  exact hoff cand hm hr

/-- Law R: a revision that is not the present one and that no commit of
this clone holds is unresolved, so any judgement about its text is
unknown (`Calculus.unresolved_unknown`). -/
theorem old_unresolved_unknown (p : pin.Pin) (h : p ≠ .Held) (judgeAt : CitedText → Calculus.Tri) :
    Calculus.about (Calculus.resolve (texts p false)) judgeAt = .unknown := by
  apply Calculus.unresolved_unknown
  cases p <;> simp_all [texts, presentText, Calculus.resolve, Calculus.Resolution.resolved]

/-! ## Law U: a replacement chain -/

/-- Whether a link resolved to one record. -/
def hopRead : revision.Hop → Bool
  | .One => true
  | _ => false

/-- `revision::hop` is `Calculus.account` of one link: read and judged when
it resolved to one record; nothing sets a link aside. -/
theorem hop_implements (h : revision.Hop) :
    revision.hop h ⦃ m => memberOf m = Calculus.account (hopRead h) false false ⦄ := by
  apply WP.spec_mono (Core.Revision.hop_spec h)
  intro m hm; subst hm
  cases h <;> rfl

/-- The chain's answer as a universal word: a successor told (or none
needed) is `yes`, one that cannot be told is `unknown`. -/
def successorTri : revision.Successor → Calculus.Tri
  | .Itself => .yes
  | .Told => .yes
  | .Unknown => .unknown

/-- The chain's links, each judged true when it resolved. -/
def chainAccount (ms : List account.Member) : List (Calculus.Member × Calculus.Tri) :=
  ms.map fun m => (memberOf m, .yes)

private theorem chain_judged (ms : List account.Member) (t : Calculus.Tri)
    (ht : t ∈ Calculus.judgedOf (chainAccount ms)) : t = .yes := by
  unfold Calculus.judgedOf chainAccount at ht
  rw [List.mem_filterMap] at ht
  obtain ⟨⟨m, t'⟩, hm, he⟩ := ht
  obtain ⟨a, _, hpair⟩ := List.mem_map.mp hm
  simp only [Prod.mk.injEq] at hpair
  obtain ⟨_, rfl⟩ := hpair
  by_cases hj : m = .judged
  · simp [hj] at he; exact he.symm
  · simp [hj] at he

private theorem chain_firsts (ms : List account.Member) :
    (chainAccount ms).map (·.1) = ms.map memberOf := by
  simp [chainAccount, Function.comp_def]

theorem successor_implements (ms : Slice account.Member) :
    revision.successor ms ⦃ s =>
      successorTri s = Calculus.universal true (chainAccount ms.val) ⦄ := by
  apply WP.spec_mono (Core.Revision.successor_spec ms)
  intro s hs; subst hs
  have hno : Calculus.Tri.no ∉ Calculus.judgedOf (chainAccount ms.val) := by
    intro h; cases chain_judged _ _ h
  have hrem : (Calculus.Member.remainder ∈ ms.val.map memberOf) ↔
      account.Member.Remainder ∈ ms.val := by
    constructor
    · intro h
      obtain ⟨a, ha, he⟩ := List.mem_map.mp h
      cases a <;> simp_all [memberOf]
    · intro h; exact List.mem_map.mpr ⟨_, h, rfl⟩
  unfold Core.Revision.successorOf
  by_cases h0 : ms.val = []
  · simp [h0, successorTri, chainAccount, Calculus.universal, Calculus.judgedOf,
      Calculus.whole, Calculus.remainder, Calculus.Tri.all]
  · by_cases h1 : account.Member.Remainder ∈ ms.val
    · have hw : Calculus.whole ((chainAccount ms.val).map (·.1)) = false := by
        rw [chain_firsts]
        cases hb : Calculus.whole (ms.val.map memberOf)
        · rfl
        · exact absurd (hrem.mpr h1) ((Calculus.whole_iff_no_remainder _).mp hb)
      simp [h0, h1, successorTri, Calculus.universal, hno, hw]
    · have hw : Calculus.whole ((chainAccount ms.val).map (·.1)) = true := by
        rw [chain_firsts, Calculus.whole_iff_no_remainder]
        exact fun h => h1 (hrem.mp h)
      have hall : Calculus.Tri.all (Calculus.judgedOf (chainAccount ms.val)) = .yes :=
        (Calculus.Tri.all_eq_yes _).mpr (chain_judged _)
      simp [h0, h1, successorTri, Calculus.universal, hno, hw, hall]

/-- Law U, transferred: a chain with a link left over never tells a
current successor (`Calculus.remainder_never_whole`). -/
theorem successor_gap_never_told (ms : Slice account.Member)
    (h : account.Member.Remainder ∈ ms.val) :
    revision.successor ms ⦃ s => successorTri s ≠ .yes ⦄ := by
  apply WP.spec_mono (successor_implements ms)
  intro s hs
  rw [hs]
  apply Calculus.remainder_never_whole
  rw [chain_firsts]
  exact List.mem_map.mpr ⟨_, h, rfl⟩

/-- Superseded stays final (law T, `Life.decision`): no written change
leaves `superseded`, so a replaced record's chain starts with a link and
never reads as the record itself. -/
theorem superseded_never_itself (ms : Slice account.Member) (h : ms.val ≠ [])
    (t : Calculus.DecisionState) (a : Calculus.Passage) :
    Calculus.Life.decision.change .superseded t a = .refused ∧
      revision.successor ms ⦃ s => s ≠ .Itself ⦄ :=
  ⟨Calculus.Life.final_stays _ rfl t a, Core.Revision.replaced_never_itself ms h⟩

end Writfold.Core.Conform
