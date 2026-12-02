import Calculus.Gated
import Writfold.Conform.Words
import Writfold.Guard
import Writfold.Passage
import Writfold.Walk
import Writfold.Packet
import Writfold.Runs
import Writfold.Inventory
import Writfold.Account
import Writfold.Bind
import Calculus.Site

/-!
# Links: shipped kernels shown to implement the calculus (#206)

Each `_implements` theorem is a Hoare triple over a translated function
whose postcondition names a calculus operation, derived from the kernel's
existing spec theorem; no existing proof is touched. A law of the calculus
then holds of the kernel through the link (`guard_unknown_never_passes`).
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

/-! ## Admission: `guard::decide` is `Calculus.admit`; `combine` is `join` -/

theorem all_metF (fs : List guard.Fact) :
    (Calculus.Tri.all (fs.map factTri)).admits = fs.all Core.Guard.metF := by
  rw [Bool.eq_iff_iff, Calculus.Tri.admits_iff, Calculus.Tri.all_eq_yes, List.all_eq_true]
  constructor
  · intro h f hf
    have := h (factTri f) (List.mem_map_of_mem hf)
    cases f <;> simp_all [factTri, Core.Guard.metF]
  · intro h t ht
    obtain ⟨f, hf, rfl⟩ := List.mem_map.mp ht
    have := h f hf
    cases f <;> simp_all [factTri, Core.Guard.metF]

/-- A matched rule admits as `Calculus.admit`; an unmatched rule passes. -/
theorem decide_implements (m : Bool) (a : guard.Action) (fs : Slice guard.Fact) :
    guard.decide m a fs ⦃ d =>
      decisionOf d = if m then Calculus.admit (actionOf a) (fs.val.map factTri) else .pass ⦄ := by
  apply WP.spec_mono (Core.Guard.decide_spec m a fs)
  intro d hd
  rw [hd]
  cases m
  · simp [decisionOf]
  · simp only [Bool.not_true, Bool.false_or, ite_true, Calculus.admit, all_metF]
    cases fs.val.all Core.Guard.metF <;> cases a <;>
      simp [decisionOf, actionOf, Core.Guard.actionOf, Calculus.Action.decision]

/-- Law 3.5 at the guard, transferred from `Calculus.unknown_never_passes`. -/
theorem guard_unknown_never_passes (a : guard.Action) (fs : Slice guard.Fact)
    (h : guard.Fact.Unknown ∈ fs.val) :
    guard.decide true a fs ⦃ d => decisionOf d ≠ .pass ⦄ := by
  apply WP.spec_mono (decide_implements true a fs)
  intro d hd; rw [hd]
  exact Calculus.unknown_never_passes _ (List.mem_map.mpr ⟨_, h, rfl⟩)

theorem combine_implements (a b : guard.Decision) :
    guard.combine a b ⦃ d =>
      decisionOf d = Calculus.Decision.join (decisionOf a) (decisionOf b) ⦄ := by
  apply WP.spec_mono (Core.Guard.combine_spec a b)
  intro d hd; rw [hd]
  cases a <;> cases b <;> rfl

/-! ## Law U: the "complete" kernels are `Calculus.whole` -/

theorem walk_complete_implements (frontier skipped : Usize) :
    walk.complete frontier skipped ⦃ b =>
      b = Calculus.whole (Calculus.Member.counts 0 0 (frontier.val + skipped.val)) ⦄ := by
  apply WP.spec_mono (Core.Walk.complete_iff frontier skipped)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.whole_counts]
  omega

theorem walk_complete_within_implements (frontier skipped : Usize) (truncated : Bool) :
    walk.complete_within frontier skipped truncated ⦃ b =>
      b = Calculus.whole (Calculus.Member.counts 0 0
        (frontier.val + skipped.val + if truncated then 1 else 0)) ⦄ := by
  apply WP.spec_mono (Core.Walk.complete_within_iff frontier skipped truncated)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.whole_counts]
  cases truncated <;> simp <;> omega

theorem packet_complete_implements (kept required unreadable unread : Usize) :
    packet.complete kept required unreadable unread ⦃ b =>
      b = Calculus.whole (Calculus.Member.counts kept.val 0
        ((required.val - kept.val) + unreadable.val + unread.val)) ⦄ := by
  apply WP.spec_mono (Core.Packet.complete_iff kept required unreadable unread)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.whole_counts]
  omega

theorem leftCount_remainder (ms : List account.Member) :
    Core.Account.leftCount ms = Calculus.remainder (ms.map memberOf) := by
  induction ms with
  | nil => rfl
  | cons m ms ih =>
    cases m <;> simp_all [Core.Account.leftCount, Core.Account.leftB, Calculus.remainder,
      memberOf, List.countP_cons]

/-! ## Existential words and a rule's scope (#229) -/

/-- `account::search` is `Calculus.search`. -/
theorem search_implements (w f : Bool) :
    account.search w f ⦃ r => factTri r = Calculus.search w f ⦄ := by
  apply WP.spec_mono (Core.Account.search_spec w f)
  intro r hr; subst hr
  cases w <;> cases f <;> rfl

/-- `saw_fact` is `Calculus.search` over a ledger that reads, and a doubt
otherwise. -/
theorem saw_fact_implements (l : guard.require.Ledger) (c : Bool) :
    guard.require.saw_fact l c ⦃ r => factTri r =
      match l with
      | .Whole => Calculus.search true c
      | .Partial => Calculus.search false c
      | _ => .unknown ⦄ := by
  apply WP.spec_mono (Core.Guard.saw_fact_spec l c)
  intro r hr; subst hr
  cases l <;> cases c <;> rfl

/-- `guard::applies` is `Calculus.Site.applies`. -/
theorem applies_implements (i e : guard.Fact) :
    guard.applies i e ⦃ b => b = Calculus.Site.applies (factTri i) (factTri e) ⦄ := by
  apply WP.spec_mono (Core.Guard.applies_spec i e)
  intro b hb; subst hb
  cases i <;> cases e <;> rfl

/-- Born linked (#181): `account::remainder` is `Calculus.remainder`. -/
theorem remainder_implements (ms : Slice account.Member) :
    account.remainder ms ⦃ r => r.val = Calculus.remainder (ms.val.map memberOf) ⦄ := by
  apply WP.spec_mono (Core.Account.remainder_spec ms)
  intro r hr; rw [hr, leftCount_remainder]

/-- `account::member` is `Calculus.account` (#221). -/
theorem member_implements (r s p : Bool) :
    account.member r s p ⦃ m => memberOf m = Calculus.account r s p ⦄ := by
  apply WP.spec_mono (Core.Account.member_spec r s p)
  intro m hm; subst hm
  cases r <;> cases s <;> cases p <;> rfl

/-- `account::whole` is `Calculus.whole`. -/
theorem whole_implements (ms : Slice account.Member) :
    account.whole ms ⦃ b => b = Calculus.whole (ms.val.map memberOf) ⦄ := by
  unfold account.whole
  step with remainder_implements as ⟨ r, hr ⟩
  simp only [WP.spec_ok, Calculus.whole]
  rw [← hr]
  cases h : (r == 0#usize) <;> simp_all <;> scalar_tac

/-- Law U at `gates.met` (#237): when the invalid count is the remainder
of an account, `gates.met` is met only over a whole account. -/
theorem gates_fact_whole (o u i : Usize) (ms : Slice account.Member)
    (hi : i.val = Core.Account.leftCount ms.val) :
    guard.gates_fact o u i ⦃ f => f = .Met → Calculus.whole (ms.val.map memberOf) = true ⦄ := by
  apply WP.spec_mono (Core.Guard.gates_fact_met_iff o u i)
  intro f hf hm
  have h0 := (hf.mp hm).2.2
  simp [Calculus.whole, ← leftCount_remainder, ← hi, h0]

theorem runs_complete_implements (u n : Usize) :
    runs.complete u n ⦃ b =>
      b = Calculus.whole (Calculus.Member.counts 0 0 (u.val + n.val)) ⦄ := by
  apply WP.spec_mono (Core.Runs.complete_spec u n)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.whole_counts]
  omega

theorem inventory_complete_implements (roots : Slice inventory.Root) :
    inventory.complete roots ⦃ b => b = Calculus.whole (roots.val.map rootMember) ⦄ := by
  apply WP.spec_mono (Core.Inventory.complete_spec roots)
  intro b hb
  rw [Bool.eq_iff_iff, hb, Calculus.whole_iff_no_remainder]
  constructor
  · intro h hm
    obtain ⟨r, hr, he⟩ := List.mem_map.mp hm
    cases r with
    | Unreadable => exact h _ hr rfl
    | Absent => simp [rootMember] at he
    | Listed => simp [rootMember] at he
  · intro h r hr hu
    subst hu
    exact h (List.mem_map.mpr ⟨_, hr, rfl⟩)

/-! ## Law P (#231): `bind` -/

/-- `bind::need` is `Calculus.Binding.need`. -/
theorem need_implements (d o n : Bool) :
    bind.need d o n ⦃ x => needBinding x = Calculus.Binding.need d o n ⦄ := by
  apply WP.spec_mono (Core.Bind.need_spec d o n)
  intro x hx; subst hx
  cases d <;> cases o <;> cases n <;> rfl

/-- `bind::relate` is `Calculus.Tie.of`. -/
theorem relate_implements (n : Bool) (f : bind.For) :
    bind.relate n f ⦃ b => boundTie b = Calculus.Tie.of n (forAim f) ⦄ := by
  apply WP.spec_mono (Core.Bind.relate_spec n f)
  intro b hb; subst hb
  cases f <;> cases n <;> rfl

/-- `bind::takes` is the issuer clause of `Calculus.answers`: under the
widest binding, a grounded reference answers exactly when its issuer is
taken. -/
theorem takes_implements (a : bind.Takes) (i : bind.Issuer) :
    bind.takes a i ⦃ b => b = Calculus.answers ⟨takesFn a, .any⟩ ⟨true, issuerOf i, .nobody, false⟩ ⦄ := by
  apply WP.spec_mono (Core.Bind.takes_spec a i)
  intro b hb; subst hb
  cases i <;> simp [Calculus.answers, Calculus.Tie.of, Calculus.Tie.bound, takesFn, issuerOf,
    Core.Bind.takesB]

/-- `bind::answers` is the binding clause of `Calculus.answers`: a grounded
reference of an issuer taken answers exactly when its tie is bound as the
need asks. -/
theorem answers_implements (need : bind.Need) (b : bind.Bound) :
    bind.answers need b ⦃ x =>
      x = Calculus.answers ⟨Calculus.Want.top.takes, needBinding need⟩
        (tieCited true .check (boundTie b)) ⦄ := by
  apply WP.spec_mono (Core.Bind.answers_spec need b)
  intro x hx; subst hx
  cases need <;> cases b <;> rfl

/-- The tie a cited reference is read back with is its tie. -/
theorem tie_of_tieCited (g : Bool) (i : Calculus.Issuer) (t : Calculus.Tie) :
    Calculus.Tie.of (tieCited g i t).named (tieCited g i t).aim = t := by
  cases t <;> rfl

theorem hitUnder_answers (need : bind.Need) (a : bind.Takes) (r : bind.Ref) :
    Core.Bind.hitUnderB need a r =
      Calculus.answers ⟨takesFn a, needBinding need⟩ (citedOf r) := by
  have ht : Calculus.Tie.of (citedOf r).named (citedOf r).aim = boundTie r.bound :=
    tie_of_tieCited _ _ _
  have hg : (citedOf r).grounds = r.grounded := by
    unfold citedOf; cases boundTie r.bound <;> rfl
  have hi : (citedOf r).issuer = issuerOf r.issuer := by
    unfold citedOf; cases boundTie r.bound <;> rfl
  simp only [Calculus.answers, ht, hg, hi, Core.Bind.hitUnderB]
  congr 1
  · cases r.issuer <;> rfl
  · cases need <;> cases r.bound <;> rfl

/-- `bind::answered_under` is `Calculus.answered`. -/
theorem answered_under_implements (need : bind.Need) (a : bind.Takes) (refs : Slice bind.Ref) :
    bind.answered_under need a refs ⦃ x =>
      x = Calculus.answered ⟨takesFn a, needBinding need⟩ (refs.val.map citedOf) ⦄ := by
  apply WP.spec_mono (Core.Bind.answered_under_spec need a refs)
  intro x hx; subst hx
  simp only [Core.Bind.answeredUnderB, Calculus.answered, List.any_map]
  congr 1
  funext r
  exact hitUnder_answers need a r

/-- `bind::answered` is `Calculus.answered` at `Want.top`'s issuers. -/
theorem answered_implements (need : bind.Need) (refs : Slice bind.Ref) :
    bind.answered need refs ⦃ x =>
      x = Calculus.answered ⟨Calculus.Want.top.takes, needBinding need⟩ (refs.val.map citedOf) ⦄ := by
  apply WP.spec_mono (Core.Bind.answered_spec need refs)
  intro x hx; subst hx
  have h := Core.Bind.takes_all_unchanged need refs.val
  rw [← h]
  simp only [Core.Bind.answeredUnderB, Calculus.answered, List.any_map]
  congr 1
  funext r
  rw [hitUnder_answers]
  have hall : takesFn Core.Bind.allTakes = Calculus.Want.top.takes := by
    funext i; cases i <;> rfl
  simp only [Function.comp, hall]

/-- Law P at the kernel, transferred: a reference made for another item
answers no item that asks for its own evidence or names it. -/
theorem bind_other_never_answers (need : bind.Need) (a : bind.Takes) (r : bind.Ref)
    (hn : need ≠ .Any) (hr : r.bound = .Other) :
    Core.Bind.hitUnderB need a r = false := by
  rw [hitUnder_answers]
  apply Calculus.other_never_answers_bound
  · cases need <;> simp_all [needBinding]
  · simp [citedOf, hr, boundTie, tieCited]

/-! ## Law L: `passage::pass` is `Calculus.pass` (#241) -/

/-- The kernel's passage, as the calculus's. -/
def passageOf : passage.Passage → Calculus.Passage
  | .Clean => .clean
  | .OnRecord => .onRecord
  | .Refused => .refused

theorem passageOf_onto (p : Calculus.Passage) : ∃ x, passageOf x = p := by
  cases p
  · exact ⟨.Clean, rfl⟩
  · exact ⟨.OnRecord, rfl⟩
  · exact ⟨.Refused, rfl⟩

/-- Every fact met, said of the facts or of their words. -/
theorem all_metF_admits (fs : List guard.Fact) :
    (Calculus.Tri.all (fs.map factTri)).admits = fs.all Core.Guard.metF := by
  rw [Bool.eq_iff_iff, Calculus.Tri.admits_iff, Calculus.Tri.all_eq_yes, List.all_eq_true]
  simp only [List.mem_map, forall_exists_index, and_imp, forall_apply_eq_imp_iff₂]
  constructor
  · intro h f hf; have := h f hf; cases f <;> simp_all [factTri, Core.Guard.metF]
  · intro h f hf; have := h f hf; cases f <;> simp_all [factTri, Core.Guard.metF]

/-- Born linked: `passage::pass` is `Calculus.pass`, the policy's
requirements being the facts' words when one is asked. -/
theorem pass_implements (a : Bool) (fs : Slice guard.Fact) (p r : Bool) :
    passage.pass a fs p r ⦃ x =>
      passageOf x = Calculus.pass (if a then some (fs.val.map factTri) else none) p r ⦄ := by
  apply WP.spec_mono (Core.Passage.pass_spec a fs p r)
  intro x hx; subst hx
  cases p
  · cases a
    · simp [Core.Passage.passOf, Calculus.pass, passageOf]
    · have h := all_metF_admits fs.val
      simp only [Core.Passage.passOf, Calculus.pass, Bool.false_eq_true, ↓reduceIte,
        Bool.not_true, Bool.false_or, h]
      cases fs.val.all Core.Guard.metF <;> rfl
  · cases r <;> simp [Core.Passage.passOf, Calculus.pass, passageOf]

/-- Born linked: `passage::pass_named` is `Calculus.pass` over `Calculus.owed`
of the number of requirements the edge names and the facts' words, so a
list of facts that lost some is never clean (#294). -/
theorem pass_named_implements (names : Usize) (fs : Slice guard.Fact) (p r : Bool) :
    passage.pass_named names fs p r ⦃ x =>
      passageOf x = Calculus.pass (Calculus.owed names.val (fs.val.map factTri)) p r ⦄ := by
  apply WP.spec_mono (Core.Passage.pass_named_spec names fs p r)
  intro x hx; subst hx
  by_cases h0 : names.val = 0
  · cases p <;> cases r <;> simp [Core.Passage.passNamedOf, Core.Passage.passOf, Calculus.owed,
      Calculus.pass, passageOf, h0]
  · by_cases hl : fs.val.length = names.val
    · have h := all_metF_admits fs.val
      have hb : (names.val != 0) = true := by simpa using h0
      cases p
      · simp only [Core.Passage.passNamedOf, Core.Passage.passOf, Calculus.owed, Calculus.pass,
          h0, hl, hb, decide_true, Bool.true_and, List.length_map,
          Bool.false_eq_true, ↓reduceIte, Bool.not_true, Bool.false_or, h]
        cases fs.val.all Core.Guard.metF <;> rfl
      · cases r <;> simp [Core.Passage.passNamedOf, Core.Passage.passOf, Calculus.owed,
          Calculus.pass, passageOf, h0, hl]
    · have hb : (names.val != 0) = true := by simpa using h0
      cases p <;> cases r <;> simp [Core.Passage.passNamedOf, Core.Passage.passOf, Calculus.owed,
        Calculus.pass, passageOf, h0, hl, hb, Calculus.Tri.all, Calculus.Tri.admits, Calculus.Tri.and]

/-! ## Law U: `kb.published` (#242) -/

/-- A clone's KB records as a universe: each unpublished file and each
commit ahead is judged `no`; a branch that tracks nothing holds at least
its own tip, judged `no`; an upstream that cannot be read is left over. -/
def publishedMembers (u : guard.require.Upstream) (a f : Nat) :
    List (Calculus.Member × Calculus.Tri) :=
  List.replicate f (.judged, .no) ++
    match u with
    | .Tracked => List.replicate a (.judged, .no)
    | .Absent => [(.judged, .no)]
    | .Unreadable => [(.remainder, .unknown)]

theorem published_implements (u : guard.require.Upstream) (a f : U64) :
    guard.require.published_fact u a f ⦃ x =>
      factTri x = Calculus.universal true (publishedMembers u a.val f.val) ⦄ := by
  apply WP.spec_mono (Core.Guard.published_spec u a f)
  intro x hx; subst hx
  by_cases hf : 0 < f.val
  · rw [Calculus.universal_no_of_witness]
    · simp [Core.Guard.publishedOf, hf, factTri]
    · simp [publishedMembers, Calculus.judgedOf, List.mem_filterMap]
      omega
  · have hf0 : f.val = 0 := by omega
    cases u
    · by_cases ha : 0 < a.val
      · rw [Calculus.universal_no_of_witness]
        · simp [Core.Guard.publishedOf, hf, ha, factTri]
        · simp [publishedMembers, Calculus.judgedOf, List.mem_filterMap]
          omega
      · have ha0 : a.val = 0 := by omega
        simp [Core.Guard.publishedOf, hf, ha, factTri, publishedMembers, hf0, ha0,
          Calculus.universal, Calculus.judgedOf, Calculus.whole, Calculus.remainder,
          Calculus.Tri.all]
    · simp [Core.Guard.publishedOf, hf, factTri, publishedMembers, hf0,
        Calculus.universal, Calculus.judgedOf]
    · simp [Core.Guard.publishedOf, hf, factTri, publishedMembers, hf0,
        Calculus.universal, Calculus.judgedOf, Calculus.whole, Calculus.remainder]

end Writfold.Core.Conform
