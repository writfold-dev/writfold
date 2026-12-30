import Extracted.WritfoldCore.Instance
import Extracted.WritfoldCore.Instance.Types
import Writfold.Vocab
import Writfold.Account
import Writfold.Get

/-!
# One subject's facts over one relation, as kernels (#357)

Theorems over the translation of `writfold_core::instance`, each stated as a
plain Lean function of the inputs (the `…F` definitions below), so the links
to the calculus (`Writfold/Conform/Interpret.lean`) reason over lists:

- `from_is_spec`: whether a link's end is the subject: met for the position
  itself, unknown for an ambiguity that may be it (or reaches outside
  `maybe`), unmet otherwise; `from_is_ambiguous_never_met`: an ambiguity is
  never a match.
- `ends_of_spec`: the ends are the fold of `endsStep` over the links, the
  shipped loop read as one step per link.
- `out_atom_spec`, `count_place_spec`: `out:R` and the counted place are the
  tables of `search` and `counted` over the one value.
- `interpret_spec`: `interpret` computes the ends once and derives both;
  `interpret_absence_needs_whole`: "no" for `out:R`, and a misfit for a
  missing end, each need the ends whole.
- `*_total`: every function returns for every input.
-/

open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Instance

/-- Whether position `p` of `maybe` may be the subject: it is the subject,
or it lies outside `maybe`. -/
def hitsAt (maybe : List Usize) (s : Usize) (p : Nat) : Bool :=
  match maybe[p]? with
  | none => true
  | some x => decide (x = s)

/-- `among`: one of the `len` positions from `start` may be the subject. -/
def amongB (maybe : List Usize) (start len : Nat) (s : Usize) : Bool :=
  (List.range len).any (fun k => hitsAt maybe s (start + k))

/-- An ambiguous end's word: unknown when it may be the subject, else unmet. -/
def amongF (maybe : List Usize) (start len : Nat) (s : Usize) : guard.Fact :=
  if amongB maybe start len s then .Unknown else .Unmet

theorem among_loop_spec (maybe : Slice Usize) (s p left : Usize) (start len : Nat)
    (hp : p.val = start + (len - left.val)) (hl : left.val ≤ len)
    (hpre : ∀ k, k < len - left.val → hitsAt maybe.val s (start + k) = false) :
    instance.among_loop maybe s p left ⦃ r => r = amongB maybe.val start len s ⦄ := by
  unfold instance.among_loop
  apply loop.spec_decr_nat (fun q : Usize × Usize => q.2.val)
    (fun q : Usize × Usize => q.1.val = start + (len - q.2.val) ∧ q.2.val ≤ len ∧
      ∀ k, k < len - q.2.val → hitsAt maybe.val s (start + k) = false)
  · rintro ⟨p, left⟩ ⟨hp, hl, hpre⟩
    unfold instance.among_loop.body
    dsimp only at hp hl hpre ⊢
    split
    · rename_i hpos
      have hpos' : 0 < left.val := by scalar_tac
      have hwit : ∀ (h : hitsAt maybe.val s p.val = true), amongB maybe.val start len s = true := by
        intro h
        unfold amongB
        rw [List.any_eq_true]
        refine ⟨len - left.val, List.mem_range.mpr (by omega), ?_⟩
        rw [← hp]; exact h
      simp only [slice_get_ok, bind_ok]
      cases hm : maybe.val[p.val]? with
      | none =>
        simp only [WP.spec_ok]
        exact (hwit (by simp [hitsAt, hm])).symm
      | some x =>
        dsimp only
        split
        · rename_i hx
          simp only [WP.spec_ok]
          exact (hwit (by simp [hitsAt, hm, hx])).symm
        · rename_i hx
          have hlt : p.val < maybe.val.length := by
            rcases (List.getElem?_eq_some_iff.mp hm) with ⟨h, _⟩; exact h
          step as ⟨ p1, hp1 ⟩
          step as ⟨ l1, hl1 ⟩
          refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
          intro k hk
          by_cases hkl : k < len - left.val
          · exact hpre k hkl
          · have hk' : k = len - left.val := by scalar_tac
            have : start + k = p.val := by omega
            rw [this]
            simp [hitsAt, hm, hx]
    · rename_i hz
      simp only [WP.spec_ok]
      have h0 : left.val = 0 := by scalar_tac
      unfold amongB
      have : (List.range len).any (fun k => hitsAt maybe.val s (start + k)) = false := by
        rw [List.any_eq_false]
        intro k hk
        have := hpre k (by have := List.mem_range.mp hk; omega)
        simp [this]
      rw [this]
  · exact ⟨hp, hl, hpre⟩

/-- `among` never fails. -/
theorem among_total (maybe : Slice Usize) (start len s : Usize) :
    instance.among maybe start len s ⦃ _ => True ⦄ :=
  WP.spec_mono (among_loop_spec maybe s start len start.val len.val (by simp) (by simp)
    (fun k hk => by simp at hk)) (fun _ _ => trivial)

/-- `from_is` as a table. -/
def fromIsF (maybe : List Usize) (s : Usize) : instance.Endpoint → guard.Fact
  | .One i => if i = s then .Met else .Unmet
  | .Ambiguous start len => amongF maybe start.val len.val s
  | .Missing => .Unmet

theorem from_is_spec (e : instance.Endpoint) (maybe : Slice Usize) (s : Usize) :
    instance.from_is e maybe s ⦃ r => r = fromIsF maybe.val s e ⦄ := by
  unfold instance.from_is
  cases e with
  | One i =>
    simp only [fromIsF]
    split <;> simp_all
  | Ambiguous start len =>
    simp only [fromIsF, instance.among, amongF]
    apply WP.spec_bind (among_loop_spec maybe s start len start.val len.val (by simp) (by simp)
      (fun k hk => by simp at hk))
    intro b hb
    rw [hb]
    split <;> simp_all
  | Missing => simp [fromIsF]

/-- `from_is` never fails. -/
theorem from_is_total (e : instance.Endpoint) (maybe : Slice Usize) (s : Usize) :
    instance.from_is e maybe s ⦃ _ => True ⦄ :=
  WP.spec_mono (from_is_spec e maybe s) (fun _ _ => trivial)

/-- An ambiguous end is never a match: it may be the subject, never is. -/
theorem from_is_ambiguous_never_met (start len : Usize) (maybe : Slice Usize) (s : Usize) :
    instance.from_is (.Ambiguous start len) maybe s ⦃ r => r ≠ .Met ⦄ := by
  apply WP.spec_mono (from_is_spec _ maybe s)
  intro r hr; subst hr
  simp only [fromIsF, amongF]
  split <;> simp

/-- One link of `ends_of`'s loop, as the loop reads it: a link of the
relation from the subject and live adds its resolved target, or leaves the
ends not whole when the target did not resolve; one whose liveness is not
told, or that may be from the subject and is not over, leaves them not
whole. -/
def endsStep (maybe : List Usize) (s rel : Usize) (lc : Bool) (acc : List Usize × Bool)
    (l : instance.Link) : List Usize × Bool :=
  if l.rel = rel then
    match fromIsF maybe s l.from, Core.Vocab.liveOf l.closed lc l.last with
    | .Met, .Met => match l.to with
      | .One t => (acc.1 ++ [t], acc.2)
      | .Ambiguous _ _ => (acc.1, false)
      | .Missing => (acc.1, false)
    | .Met, .Unknown => (acc.1, false)
    | .Met, .Unmet => acc
    | .Unknown, .Unmet => acc
    | .Unknown, .Met => (acc.1, false)
    | .Unknown, .Unknown => (acc.1, false)
    | .Unmet, _ => acc
  else acc

/-- `ends_of` as a fold over the links. -/
def endsF (links : List instance.Link) (maybe : List Usize) (s rel : Usize) (t : instance.Told) :
    List Usize × Bool :=
  links.foldl (endsStep maybe s rel t.lifecycle) ([], t.whole)

theorem endsStep_length (maybe : List Usize) (s rel : Usize) (lc : Bool) (acc : List Usize × Bool)
    (l : instance.Link) : (endsStep maybe s rel lc acc l).1.length ≤ acc.1.length + 1 := by
  unfold endsStep
  split
  · split <;> (try split) <;> simp
  · simp

theorem ends_of_loop_spec (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (lc : Bool) (ends : alloc.vec.Vec Usize) (whole : Bool) (i : Usize) (init : List Usize × Bool)
    (hi : i.val ≤ links.val.length) (hlen : ends.val.length ≤ i.val + init.1.length)
    (hinit : init.1.length = 0)
    (hacc : (ends.val, whole) = (links.val.take i.val).foldl (endsStep maybe.val s rel lc) init) :
    instance.ends_of_loop links maybe s rel lc ends whole i ⦃ r =>
      (r.1.val, r.2) = links.val.foldl (endsStep maybe.val s rel lc) init ⦄ := by
  unfold instance.ends_of_loop
  apply loop.spec_decr_nat
    (fun q : alloc.vec.Vec Usize × Bool × Usize => links.val.length - q.2.2.val)
    (fun q : alloc.vec.Vec Usize × Bool × Usize => q.2.2.val ≤ links.val.length ∧
      q.1.val.length ≤ q.2.2.val ∧
      (q.1.val, q.2.1) = (links.val.take q.2.2.val).foldl (endsStep maybe.val s rel lc) init)
  · rintro ⟨ends, whole, i⟩ ⟨hi, hlen, hacc⟩
    unfold instance.ends_of_loop.body
    dsimp only at hi hlen hacc ⊢
    split
    · rename_i hlt
      have hil : i.val < links.val.length := by scalar_tac
      have htake : links.val.take (i.val + 1) = links.val.take i.val ++ [links.val[i.val]] := by
        rw [List.take_succ, List.getElem?_eq_getElem hil]; rfl
      step as ⟨ link, hlink ⟩
      have hpush : ends.val.length < Usize.max := by scalar_tac
      have hnext : ∀ (e : alloc.vec.Vec Usize) (w : Bool) (i2 : Usize), i2.val = i.val + 1 →
          (e.val, w) = endsStep maybe.val s rel lc (ends.val, whole) link →
          i2.val ≤ links.val.length ∧ e.val.length ≤ i2.val ∧
            (e.val, w) = (links.val.take i2.val).foldl (endsStep maybe.val s rel lc) init ∧
          links.val.length - i2.val < links.val.length - i.val := by
        intro e w i2 hi2 he
        have hl := endsStep_length maybe.val s rel lc (ends.val, whole) link
        rw [← he] at hl
        refine ⟨by omega, by simp at hl; omega, ?_, by omega⟩
        rw [hi2, htake, List.foldl_append, ← hacc, ← hlink]
        simpa using he
      split
      · rename_i hrel
        step with Core.Vocab.live_spec as ⟨ alive, halive ⟩
        step with from_is_spec as ⟨ f, hf ⟩
        have hst : ∀ x, endsStep maybe.val s rel lc (ends.val, whole) link = x →
            endsStep maybe.val s rel lc (ends.val, whole) link = x := fun _ h => h
        cases f <;> cases alive
        · cases hto : link.to with
          | One t =>
            dsimp only
            step with alloc.vec.Vec.push_spec as ⟨ e2, he2 ⟩
            step as ⟨ i2, hi2 ⟩
            refine hnext _ _ _ (by scalar_tac) ?_
            unfold endsStep; rw [if_pos hrel, ← hf, ← halive]; simp [hto, he2]
          | Ambiguous _ _ =>
            dsimp only
            step as ⟨ i2, hi2 ⟩
            refine hnext _ _ _ (by scalar_tac) ?_
            unfold endsStep; rw [if_pos hrel, ← hf, ← halive]; simp [hto]
          | Missing =>
            dsimp only
            step as ⟨ i2, hi2 ⟩
            refine hnext _ _ _ (by scalar_tac) ?_
            unfold endsStep; rw [if_pos hrel, ← hf, ← halive]; simp [hto]
        all_goals
          dsimp only
          step as ⟨ i2, hi2 ⟩
          refine hnext _ _ _ (by scalar_tac) ?_
          unfold endsStep; rw [if_pos hrel, ← hf, ← halive]
      · rename_i hrel
        step as ⟨ i2, hi2 ⟩
        exact hnext _ _ _ (by scalar_tac) (by unfold endsStep; rw [if_neg hrel])
    · rename_i hge
      simp only [WP.spec_ok]
      rw [List.take_of_length_le (by scalar_tac)] at hacc
      exact hacc
  · exact ⟨hi, by simpa [hinit] using hlen, hacc⟩

theorem ends_of_spec (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (t : instance.Told) :
    instance.ends_of links maybe s rel t ⦃ r =>
      (r.ends.val, r.whole) = endsF links.val maybe.val s rel t ⦄ := by
  unfold instance.ends_of
  apply WP.spec_bind (ends_of_loop_spec links maybe s rel t.lifecycle (alloc.vec.Vec.new Usize)
    t.whole 0#usize ([], t.whole) (by simp) (by simp) rfl (by simp))
  rintro ⟨e, w⟩ h
  simpa [endsF] using h

/-- `ends_of` never fails. -/
theorem ends_of_total (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (t : instance.Told) : instance.ends_of links maybe s rel t ⦃ _ => True ⦄ :=
  WP.spec_mono (ends_of_spec links maybe s rel t) (fun _ _ => trivial)

theorem out_atom_spec (e : instance.Ends) :
    instance.out_atom e ⦃ r => r = Core.Account.searchF e.whole (!e.ends.val.isEmpty) ⦄ := by
  unfold instance.out_atom
  step with alloc.vec.Vec.is_empty.spec as ⟨ b, hb ⟩
  apply WP.spec_mono (Core.Account.search_spec _ _)
  intro r hr; rw [hr]
  cases h : e.ends.val with
  | nil => simp_all [alloc.vec.Vec.length]
  | cons x xs => simp_all [alloc.vec.Vec.length]

theorem count_place_spec (ask : vocab.Ask) (e : instance.Ends) :
    instance.count_place ask e ⦃ r => ∀ d : Bool,
      (d = true ↔ ∃ x ∈ e.ends.val, ∃ y ∈ e.ends.val, x ≠ y) →
        r = Core.Vocab.placedOf .Met (Core.Vocab.countedOf ask e.whole (!e.ends.val.isEmpty) d) ⦄ := by
  unfold instance.count_place
  step with Core.Vocab.counted_spec as ⟨ f, hf ⟩
  apply WP.spec_mono (Core.Vocab.placed_spec _ _)
  intro r hr d hd
  have hv : (alloc.vec.Vec.deref e.ends).val = e.ends.val := by simp [alloc.vec.Vec.deref]
  rw [hr, hf d (by rw [hv]; exact hd), hv]

/-- `interpret` computes the ends once; `out:R` and the counted place are
both read from them. -/
theorem interpret_spec (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (ask : Option vocab.Ask) (t : instance.Told) :
    instance.interpret links maybe s rel ask t ⦃ r =>
      (r.ends.ends.val, r.ends.whole) = endsF links.val maybe.val s rel t ∧
      r.out = Core.Account.searchF r.ends.whole (!r.ends.ends.val.isEmpty) ∧
      (ask = none → r.count = .Free) ∧
      ∀ k, ask = some k → ∀ d : Bool,
        (d = true ↔ ∃ x ∈ r.ends.ends.val, ∃ y ∈ r.ends.ends.val, x ≠ y) →
          r.count = Core.Vocab.placedOf .Met
            (Core.Vocab.countedOf k r.ends.whole (!r.ends.ends.val.isEmpty) d) ⦄ := by
  unfold instance.interpret
  step with ends_of_spec as ⟨ e, he ⟩
  step with out_atom_spec as ⟨ o, ho ⟩
  cases ask with
  | none =>
    simp only [WP.spec_ok]
    refine ⟨he, ho, ?_⟩
    simp
  | some k =>
    dsimp only
    step with count_place_spec as ⟨ c, hc ⟩
    refine ⟨he, ho, by simp, ?_⟩
    intro k' hk d hd
    cases hk
    exact hc d hd

/-- `interpret` never fails. -/
theorem interpret_total (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (ask : Option vocab.Ask) (t : instance.Told) :
    instance.interpret links maybe s rel ask t ⦃ _ => True ⦄ :=
  WP.spec_mono (interpret_spec links maybe s rel ask t) (fun _ _ => trivial)

/-- Law U on the one value: `out:R` says "no", or the count calls a missing
end a misfit, only when the ends are whole. -/
theorem interpret_absence_needs_whole (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (ask : Option vocab.Ask) (t : instance.Told) :
    instance.interpret links maybe s rel ask t ⦃ r =>
      (r.out = .Unmet ∨ (r.count = .Misfit ∧ r.ends.ends.val = [])) → r.ends.whole = true ⦄ := by
  apply WP.spec_mono (interpret_spec links maybe s rel ask t)
  rintro r ⟨_, ho, hnone, hsome⟩ h
  rcases h with h | ⟨hm, he⟩
  · rw [ho] at h
    cases hw : r.ends.whole
    · rw [hw] at h
      cases hn : r.ends.ends.val.isEmpty <;> rw [hn] at h <;> simp [Core.Account.searchF] at h
    · rfl
  · cases ask with
    | none => rw [hnone rfl] at hm; cases hm
    | some k =>
      have hc := hsome k rfl false (by simp [he])
      rw [hm, he] at hc
      cases hw : r.ends.whole
      · rw [hw] at hc
        cases k <;> simp [Core.Vocab.placedOf, Core.Vocab.countedOf, Core.Account.searchF,
          Core.Vocab.notF, Core.Vocab.bothF] at hc
      · rfl

/-- One incoming link's step in `ends_to` (`#1756`, exact dual of `endsStep`). -/
def endsStepTo (maybe : List Usize) (s rel : Usize) (lc : Bool)
    (acc : List Usize × Bool) (link : instance.Link) : List Usize × Bool :=
  if link.rel = rel then
    let alive := Core.Vocab.liveOf link.closed lc link.last
    match fromIsF maybe s link.to with
    | .Met =>
      match alive with
      | .Met =>
        match link.from with
        | .One f => (acc.1 ++ [f], acc.2)
        | .Ambiguous _ _ | .Missing => (acc.1, false)
      | .Unmet => acc
      | .Unknown => (acc.1, false)
    | .Unmet => acc
    | .Unknown =>
      match alive with
      | .Unmet => acc
      | .Met | .Unknown => (acc.1, false)
  else acc

def endsFTo (links : List instance.Link) (maybe : List Usize) (s rel : Usize)
    (t : instance.Told) : List Usize × Bool :=
  links.foldl (endsStepTo maybe s rel t.lifecycle) ([], t.whole)

private theorem endsStepTo_length (maybe : List Usize) (s rel : Usize) (lc : Bool)
    (acc : List Usize × Bool) (link : instance.Link) :
    (endsStepTo maybe s rel lc acc link).1.length ≤ acc.1.length + 1 := by
  unfold endsStepTo
  split
  · cases fromIsF maybe s link.to <;> cases Core.Vocab.liveOf link.closed lc link.last <;> try simp
    cases link.from <;> simp
  · simp

theorem ends_to_loop_spec (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (lc : Bool) (ends : alloc.vec.Vec Usize) (whole : Bool) (i : Usize)
    (init : List Usize × Bool)
    (hi : i.val ≤ links.val.length) (hlen : ends.val.length ≤ i.val + init.1.length)
    (hinit : init.1.length = 0)
    (hacc : (ends.val, whole) = (links.val.take i.val).foldl (endsStepTo maybe.val s rel lc) init) :
    instance.ends_to_loop links maybe s rel lc ends whole i ⦃ r =>
      (r.1.val, r.2) = links.val.foldl (endsStepTo maybe.val s rel lc) init ⦄ := by
  unfold instance.ends_to_loop
  apply loop.spec_decr_nat
    (fun q : alloc.vec.Vec Usize × Bool × Usize => links.val.length - q.2.2.val)
    (fun q : alloc.vec.Vec Usize × Bool × Usize => q.2.2.val ≤ links.val.length ∧
      q.1.val.length ≤ q.2.2.val ∧
      (q.1.val, q.2.1) = (links.val.take q.2.2.val).foldl (endsStepTo maybe.val s rel lc) init)
  · rintro ⟨ends, whole, i⟩ ⟨hi, hlen, hacc⟩
    unfold instance.ends_to_loop.body
    dsimp only at hi hlen hacc ⊢
    split
    · rename_i hlt
      have hil : i.val < links.val.length := by scalar_tac
      have htake : links.val.take (i.val + 1) = links.val.take i.val ++ [links.val[i.val]] := by
        rw [List.take_succ, List.getElem?_eq_getElem hil]; rfl
      step as ⟨ link, hlink ⟩
      have hpush : ends.val.length < Usize.max := by scalar_tac
      have hnext : ∀ (e : alloc.vec.Vec Usize) (w : Bool) (i2 : Usize), i2.val = i.val + 1 →
          (e.val, w) = endsStepTo maybe.val s rel lc (ends.val, whole) link →
          i2.val ≤ links.val.length ∧ e.val.length ≤ i2.val ∧
            (e.val, w) = (links.val.take i2.val).foldl (endsStepTo maybe.val s rel lc) init ∧
          links.val.length - i2.val < links.val.length - i.val := by
        intro e w i2 hi2 he
        have hl := endsStepTo_length maybe.val s rel lc (ends.val, whole) link
        rw [← he] at hl
        refine ⟨by omega, by simp at hl; omega, ?_, by omega⟩
        rw [hi2, htake, List.foldl_append, ← hacc, ← hlink]
        simpa using he
      split
      · rename_i hrel
        step with Core.Vocab.live_spec as ⟨ alive, halive ⟩
        step with from_is_spec as ⟨ f, hf ⟩
        cases f <;> cases alive
        · cases hfr : link.from with
          | One t =>
            dsimp only
            step with alloc.vec.Vec.push_spec as ⟨ e2, he2 ⟩
            step as ⟨ i2, hi2 ⟩
            refine hnext _ _ _ (by scalar_tac) ?_
            unfold endsStepTo; rw [if_pos hrel, ← hf, ← halive]; simp [hfr, he2]
          | Ambiguous _ _ =>
            dsimp only
            step as ⟨ i2, hi2 ⟩
            refine hnext _ _ _ (by scalar_tac) ?_
            unfold endsStepTo; rw [if_pos hrel, ← hf, ← halive]; simp [hfr]
          | Missing =>
            dsimp only
            step as ⟨ i2, hi2 ⟩
            refine hnext _ _ _ (by scalar_tac) ?_
            unfold endsStepTo; rw [if_pos hrel, ← hf, ← halive]; simp [hfr]
        all_goals
          dsimp only
          step as ⟨ i2, hi2 ⟩
          refine hnext _ _ _ (by scalar_tac) ?_
          unfold endsStepTo; rw [if_pos hrel, ← hf, ← halive]
      · rename_i hrel
        step as ⟨ i2, hi2 ⟩
        exact hnext _ _ _ (by scalar_tac) (by unfold endsStepTo; rw [if_neg hrel])
    · rename_i hge
      simp only [WP.spec_ok]
      rw [List.take_of_length_le (by scalar_tac)] at hacc
      exact hacc
  · exact ⟨hi, by simpa [hinit] using hlen, hacc⟩

/-- `instance.ends_to` computes `endsFTo` (`each_to_is_counted`, #1756). -/
theorem ends_to_spec (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (t : instance.Told) :
    instance.ends_to links maybe s rel t ⦃ r =>
      (r.ends.val, r.whole) = endsFTo links.val maybe.val s rel t ⦄ := by
  unfold instance.ends_to
  apply WP.spec_bind (ends_to_loop_spec links maybe s rel t.lifecycle (alloc.vec.Vec.new Usize)
    t.whole 0#usize ([], t.whole) (by simp) (by simp) rfl (by simp))
  rintro ⟨e, w⟩ h
  simpa [endsFTo] using h

/-- `instance.interpret_to` computes incoming ends once; `in:R` and the `each_to`
counted place are both read from them (`each_to_is_counted`, #1756). -/
theorem interpret_to_spec (links : Slice instance.Link) (maybe : Slice Usize) (s rel : Usize)
    (ask : Option vocab.Ask) (t : instance.Told) :
    instance.interpret_to links maybe s rel ask t ⦃ r =>
      (r.ends.ends.val, r.ends.whole) = endsFTo links.val maybe.val s rel t ∧
      r.out = Core.Account.searchF r.ends.whole (!r.ends.ends.val.isEmpty) ∧
      (ask = none → r.count = .Free) ∧
      ∀ k, ask = some k → ∀ d : Bool,
        (d = true ↔ ∃ x ∈ r.ends.ends.val, ∃ y ∈ r.ends.ends.val, x ≠ y) →
          r.count = Core.Vocab.placedOf .Met
            (Core.Vocab.countedOf k r.ends.whole (!r.ends.ends.val.isEmpty) d) ⦄ := by
  unfold instance.interpret_to
  step with ends_to_spec as ⟨ e, he ⟩
  step with out_atom_spec as ⟨ o, ho ⟩
  cases ask with
  | none =>
    simp only [WP.spec_ok]
    refine ⟨he, ho, ?_⟩
    simp
  | some k =>
    dsimp only
    step with count_place_spec as ⟨ c, hc ⟩
    refine ⟨he, ho, by simp, ?_⟩
    intro k' hk d hd
    cases hk
    exact hc d hd

/-- Law U on `interpret_to`: `in:R` says "no", or `each_to` calls a missing
end a misfit, only when the incoming ends are whole. -/
theorem interpret_to_absence_needs_whole (links : Slice instance.Link) (maybe : Slice Usize)
    (s rel : Usize) (ask : Option vocab.Ask) (t : instance.Told) :
    instance.interpret_to links maybe s rel ask t ⦃ r =>
      (r.out = .Unmet ∨ (r.count = .Misfit ∧ r.ends.ends.val = [])) → r.ends.whole = true ⦄ := by
  apply WP.spec_mono (interpret_to_spec links maybe s rel ask t)
  rintro r ⟨_, ho, hnone, hsome⟩ h
  rcases h with h | ⟨hm, he⟩
  · rw [ho] at h
    cases hw : r.ends.whole
    · rw [hw] at h
      cases hn : r.ends.ends.val.isEmpty <;> rw [hn] at h <;> simp [Core.Account.searchF] at h
    · rfl
  · cases ask with
    | none => rw [hnone rfl] at hm; cases hm
    | some k =>
      have hc := hsome k rfl false (by simp [he])
      rw [hm, he] at hc
      cases hw : r.ends.whole
      · rw [hw] at hc
        cases k <;> simp [Core.Vocab.placedOf, Core.Vocab.countedOf, Core.Account.searchF,
          Core.Vocab.notF, Core.Vocab.bothF] at hc
      · rfl

end Writfold.Core.Instance
