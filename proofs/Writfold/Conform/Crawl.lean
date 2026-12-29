import Calculus.Crawl
import Extracted.WritfoldCore.Crawl
import Writfold.Verdict
import Writfold.Store

/-!
# What a crawler does with one seed (#408)

`crawl::{unexpired, action, seen, publish, stored, worse, exit}` implement
`Calculus.Crawl` for every input, and a kept item's snapshot, when recorded,
reads fresh at its pin under the real `store::snapshot` and `store::pinned`.
The crawler's clock, store reads, hashing and writes are the application's
(tested).
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conform

def crawlLifeOf : verdict.Lifetime I64 → Calculus.Crawl.Life
  | .Immutable => .immutable
  | .Never => .never
  | .Token ttl => .token ttl.val
  | .Default ttl => .default ttl.val

def crawlActionOf : crawl.Action → Calculus.Crawl.Action
  | .Reuse => .reuse
  | .Fetch => .fetch
  | .Miss => .miss

def crawlHeldOf : crawl.Held → Calculus.Crawl.Held
  | .Absent => .absent
  | .Same => .same
  | .Other => .other

def crawlPublishOf : crawl.Publish → Calculus.Crawl.Publish
  | .Write => .write
  | .Keep => .keep
  | .Conflict => .conflict

def crawlOutcomeOf : crawl.Outcome → Calculus.Crawl.Outcome
  | .Kept => .kept
  | .Reused => .reused
  | .Confirmed => .confirmed
  | .Withheld => .withheld
  | .Unavailable => .unavailable
  | .Denied => .denied
  | .Gone => .gone
  | .NotExamined => .notExamined
  | .Error => .error

def crawlRobotsOf : crawl.Robots → Calculus.Crawl.Robots
  | .Allows => .allows
  | .Forbids => .forbids
  | .Missing => .missing
  | .Failed => .failed

def crawlExitOf : crawl.Exit → Calculus.Crawl.Exit
  | .Whole => .whole
  | .Incomplete => .incomplete
  | .Error => .error

theorem crawl_robots_implements (r : crawl.Robots) :
    crawl.robots r ⦃ o =>
      o.map crawlOutcomeOf = Calculus.Crawl.robots (crawlRobotsOf r) ⦄ := by
  unfold crawl.robots
  cases r <;> simp [WP.spec_ok, Calculus.Crawl.robots, crawlRobotsOf, crawlOutcomeOf]

theorem crawl_follow_implements (listed : Bool) (hops max : U32) :
    crawl.follow listed hops max ⦃ b =>
      b = Calculus.Crawl.follow listed hops.val max.val ⦄ := by
  unfold crawl.follow
  cases listed <;> simp [WP.spec_ok, Calculus.Crawl.follow]

theorem crawl_within_implements (len cap : U64) :
    crawl.within len cap ⦃ b => b = Calculus.Crawl.within len.val cap.val ⦄ := by
  unfold crawl.within
  simp [WP.spec_ok, Calculus.Crawl.within]

theorem crawl_unexpired_implements (seen now : I64) (life : verdict.Lifetime I64) :
    crawl.unexpired seen life now ⦃ b =>
      b = Calculus.Crawl.unexpired seen.val (crawlLifeOf life) now.val ⦄ := by
  unfold crawl.unexpired
  cases life
  · simp [crawlLifeOf, Calculus.Crawl.unexpired]
  · rename_i ttl
    step with Core.Verdict.expired_spec as ⟨ b, hb ⟩
    cases b <;> simp_all [crawlLifeOf, Calculus.Crawl.unexpired, Calculus.Crawl.expired]
  · rename_i ttl
    step with Core.Verdict.expired_spec as ⟨ b, hb ⟩
    cases b <;> simp_all [crawlLifeOf, Calculus.Crawl.unexpired, Calculus.Crawl.expired]
  · simp [crawlLifeOf, Calculus.Crawl.unexpired]

theorem crawl_action_implements (offline : Bool) (stored : Option I64)
    (life : verdict.Lifetime I64) (now : I64) :
    crawl.action offline stored life now ⦃ a =>
      crawlActionOf a = Calculus.Crawl.action offline (stored.map (·.val))
        (crawlLifeOf life) now.val ⦄ := by
  unfold crawl.action Calculus.Crawl.action
  rcases stored with _ | s
  · cases offline <;> simp [WP.spec_ok, crawlActionOf]
  · step with crawl_unexpired_implements as ⟨ b, hb ⟩
    cases b <;> cases offline <;> simp_all [WP.spec_ok, crawlActionOf]

theorem crawl_seen_implements (act : crawl.Action) (stored : Option I64) (now : I64) :
    crawl.seen act stored now ⦃ r =>
      r.map (·.val) = Calculus.Crawl.seen (crawlActionOf act) (stored.map (·.val)) now.val ⦄ := by
  unfold crawl.seen
  cases act <;> simp [WP.spec_ok, Calculus.Crawl.seen, crawlActionOf]

theorem crawl_publish_implements (held : crawl.Held) :
    crawl.publish held ⦃ p =>
      crawlPublishOf p = Calculus.Crawl.publish (crawlHeldOf held) ⦄ := by
  unfold crawl.publish
  cases held <;> simp [WP.spec_ok, Calculus.Crawl.publish, crawlHeldOf, crawlPublishOf]

theorem crawl_stored_implements (recordSame : Bool) (held : crawl.Held) :
    crawl.stored recordSame held ⦃ o =>
      crawlOutcomeOf o = Calculus.Crawl.stored recordSame (crawlHeldOf held) ⦄ := by
  unfold crawl.stored
  cases recordSame
  · simp [WP.spec_ok, Calculus.Crawl.stored, crawlOutcomeOf]
  · rw [if_pos rfl]
    step with crawl_publish_implements as ⟨ p, hp ⟩
    cases held <;> cases p <;>
      simp_all [WP.spec_ok, Calculus.Crawl.stored, Calculus.Crawl.publish, crawlHeldOf,
        crawlPublishOf, crawlOutcomeOf]

theorem crawl_worse_implements (acc : crawl.Exit) (o : crawl.Outcome) :
    crawl.worse acc o ⦃ r =>
      crawlExitOf r = Calculus.Crawl.worse (crawlExitOf acc) (crawlOutcomeOf o) ⦄ := by
  unfold crawl.worse
  cases acc <;> cases o <;>
    simp [WP.spec_ok, Calculus.Crawl.worse, crawlExitOf, crawlOutcomeOf]

theorem crawl_exit_loop_spec (l : Slice crawl.Outcome) (acc : crawl.Exit) (i : Usize)
    (hi : i.val ≤ l.val.length) :
    crawl.exit_loop l acc i ⦃ r =>
      crawlExitOf r = ((l.val.drop i.val).map crawlOutcomeOf).foldl
        Calculus.Crawl.worse (crawlExitOf acc) ⦄ := by
  unfold crawl.exit_loop
  apply loop.spec_decr_nat (fun (x : crawl.Exit × Usize) => l.val.length - x.2.val)
    (fun (x : crawl.Exit × Usize) => x.2.val ≤ l.val.length ∧
      ((l.val.drop x.2.val).map crawlOutcomeOf).foldl Calculus.Crawl.worse (crawlExitOf x.1) =
        ((l.val.drop i.val).map crawlOutcomeOf).foldl Calculus.Crawl.worse (crawlExitOf acc))
  · rintro ⟨acc, i⟩ ⟨hi, hinv⟩
    dsimp only at hi hinv
    unfold crawl.exit_loop.body
    dsimp only
    split
    · rename_i hlt
      have hil : i.val < l.val.length := by scalar_tac
      step as ⟨ o, ho ⟩
      step with crawl_worse_implements as ⟨ acc1, hacc ⟩
      step as ⟨ i2, hi2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      have hd : l.val.drop i.val = l.val[i.val] :: l.val.drop (i.val + 1) :=
        List.drop_eq_getElem_cons hil
      rw [hd] at hinv
      simp only [List.map_cons, List.foldl_cons] at hinv
      have hi2' : i2.val = i.val + 1 := by scalar_tac
      rw [hi2', ← hinv, hacc, ho]
    · rename_i hge
      simp only [WP.spec_ok]
      have : i.val = l.val.length := by scalar_tac
      simp [this] at hinv ⊢
      exact hinv
  · exact ⟨hi, rfl⟩

theorem crawl_exit_implements (l : Slice crawl.Outcome) :
    crawl.exit l ⦃ r =>
      crawlExitOf r = Calculus.Crawl.exit (l.val.map crawlOutcomeOf) ⦄ := by
  unfold crawl.exit
  apply WP.spec_mono (crawl_exit_loop_spec l crawl.Exit.Whole 0#usize (by simp))
  intro r hr
  simpa [Calculus.Crawl.exit, crawlExitOf] using hr

/-- A kept item whose snapshot is recorded: its citation reads fresh at the
pin under the real rules, and the bytes at the pin are the fetched ones. -/
theorem crawl_cite_resolves_to_fetched (recordSame : Bool) (held : crawl.Held)
    (f : store.SnapshotFacts) (c : store.Commit) (a : store.AtPin)
    (hk : crawl.stored recordSame held = ok crawl.Outcome.Kept)
    (hs : store.snapshot f c a = ok store.Snapshot.Record) :
    store.pinned c a = ok .Fresh ∧ a = .Cited ∧ recordSame = true ∧ held ≠ .Other := by
  have h1 := Writfold.Core.Store.snapshot_record_iff f c a
  have h1' := Writfold.Core.Store.snapshot_record_is_fresh f c a
  have h2 := crawl_stored_implements recordSame held
  rw [hs] at h1 h1'
  rw [hk] at h2
  simp only [WP.spec_ok] at h1 h1' h2
  have h3 := (Calculus.Crawl.kept_names_fetched recordSame (crawlHeldOf held)).mp
    (by simpa [crawlOutcomeOf] using h2.symm)
  refine ⟨h1' trivial, (h1.mp trivial).2.2, h3.1, ?_⟩
  intro hh; apply h3.2; subst hh; rfl

/-! ## The crawl border (#1619) -/

def crawlItemOf (i : crawl.Item) : Calculus.Crawl.Item :=
  ⟨i.key.val, crawlOutcomeOf i.outcome, i.named, i.bytes, i.dated, i.fresh, i.bare⟩

def crawlStopOf : crawl.Stop → Calculus.Crawl.Stop
  | .Done => .done
  | .Budget => .budget
  | .Cut => .cut

def crawlVerdictOf : crawl.Verdict → Calculus.Crawl.Verdict
  | .Whole => .whole
  | .Incomplete => .incomplete
  | .Gone => .gone
  | .Violated => .violated
  | .Error => .error

def crawlGateOf : crawl.Gate → Calculus.Crawl.Gate
  | .Pass => .pass
  | .Unknown => .unknown
  | .Fail => .fail

def crawlContactOf : crawl.Contact → Calculus.Crawl.Contact
  | .None => .none
  | .NotModified s => .notModified s
  | .Body s => .body s

def crawlReportOf (owed : Slice U64) (items : Slice crawl.Item) (f : crawl.ReportFacts) :
    Calculus.Crawl.Report :=
  ⟨owed.val.map (·.val), f.may, items.val.map crawlItemOf, f.left.val,
    crawlStopOf f.stop, f.blocking.val, crawlVerdictOf f.claimed, f.titled⟩

theorem crawl_examined_implements (o : crawl.Outcome) :
    crawl.examined o ⦃ b => b = Calculus.Crawl.examined (crawlOutcomeOf o) ⦄ := by
  unfold crawl.examined
  cases o <;> simp [WP.spec_ok, Calculus.Crawl.examined, crawlOutcomeOf]

theorem crawl_copies_implements (o : crawl.Outcome) :
    crawl.copies o ⦃ b => b = Calculus.Crawl.copies (crawlOutcomeOf o) ⦄ := by
  unfold crawl.copies
  cases o <;> simp [WP.spec_ok, Calculus.Crawl.copies, crawlOutcomeOf]

theorem crawl_sound_implements (i : crawl.Item) :
    crawl.sound i ⦃ b => b = Calculus.Crawl.sound (crawlItemOf i) ⦄ := by
  unfold crawl.sound
  rcases i with ⟨k, o, nm, by_, dt, fr, br⟩
  cases br
  · simp [WP.spec_ok, Calculus.Crawl.sound, crawlItemOf]
  · simp only [↓reduceIte]
    step with crawl_copies_implements as ⟨c, hc⟩
    unfold Calculus.Crawl.sound
    simp only [crawlItemOf]
    rw [← hc]
    cases c <;> cases nm <;> cases by_ <;> cases dt <;> simp [WP.spec_ok]

theorem crawl_counts_implements (may : Bool) (i : crawl.Item) :
    crawl.counts may i ⦃ b => b = Calculus.Crawl.counts may (crawlItemOf i) ⦄ := by
  unfold crawl.counts crawl.examined crawl.copies
  rcases i with ⟨k, o, nm, by_, dt, fr, br⟩
  cases o <;> cases fr <;> cases may <;>
    simp [WP.spec_ok, Calculus.Crawl.counts, Calculus.Crawl.examined,
      Calculus.Crawl.copies, crawlOutcomeOf, crawlItemOf]

private theorem dups_drop_cons (ks : List Nat) (i : Nat) (hi : i < ks.length) :
    Calculus.Crawl.dups (ks.drop i) =
      ((ks.drop (i + 1)).contains ks[i] || Calculus.Crawl.dups (ks.drop (i + 1))) := by
  rw [List.drop_eq_getElem_cons hi]
  rfl

theorem crawl_has_key_from_loop_spec (items : Slice crawl.Item) (key : U64) (start j : Usize)
    (hs : start.val ≤ j.val) (hj : j.val ≤ items.val.length)
    (hpre : ∀ k (hk1 : start.val ≤ k) (hk2 : k < j.val) (hk3 : k < items.val.length),
      items.val[k].key.val ≠ key.val) :
    crawl.has_key_from_loop items key j ⦃ b =>
      b = ((items.val.drop start.val).map (fun x => x.key.val)).contains key.val ⦄ := by
  unfold crawl.has_key_from_loop
  apply loop.spec_decr_nat (fun j : Usize => items.val.length - j.val)
    (fun j : Usize => start.val ≤ j.val ∧ j.val ≤ items.val.length ∧
      ∀ k (hk1 : start.val ≤ k) (hk2 : k < j.val) (hk3 : k < items.val.length),
        items.val[k].key.val ≠ key.val)
  · intro j' ⟨hs', hj', hpk⟩
    unfold crawl.has_key_from_loop.body
    dsimp only
    split
    · rename_i hlt
      have hjl : j'.val < items.val.length := by scalar_tac
      step as ⟨it, hit⟩
      split
      · rename_i heq
        simp only [WP.spec_ok]
        have hmem : it ∈ items.val.drop start.val := by
          have : j'.val - start.val < (items.val.drop start.val).length := by simp; omega
          have hget : (items.val.drop start.val)[j'.val - start.val] = it := by
            simp [List.getElem_drop, Nat.add_sub_cancel' hs', hit]
          rw [← hget]
          exact List.getElem_mem this
        have hmem2 : key.val ∈ (items.val.drop start.val).map (fun x => x.key.val) :=
          List.mem_map.mpr ⟨it, hmem, by scalar_tac⟩
        exact (List.contains_iff_mem.mpr hmem2).symm
      · rename_i hne
        step as ⟨j2, hj2⟩
        refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
        intro k hk1 hk2 hk3
        by_cases hkj : k < j'.val
        · exact hpk k hk1 hkj hk3
        · have : k = j'.val := by scalar_tac
          subst this; rw [← hit]; intro hv; apply hne; scalar_tac
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : j'.val = items.val.length := by scalar_tac
      have hnot : key.val ∉ (items.val.drop start.val).map (fun x => x.key.val) := by
        intro hm
        obtain ⟨it, hit, hkv⟩ := List.mem_map.mp hm
        obtain ⟨idx, hidx, rfl⟩ := List.getElem_of_mem hit
        have hbound : start.val + idx < items.val.length := by
          simp at hidx; omega
        have hget : (items.val.drop start.val)[idx] = items.val[start.val + idx] :=
          List.getElem_drop
        rw [hget] at hkv
        exact hpk (start.val + idx) (by omega) (by omega) hbound hkv
      cases hc : ((items.val.drop start.val).map (fun x => x.key.val)).contains key.val
      · rfl
      · exact absurd (List.contains_iff_mem.mp hc) hnot
  · exact ⟨hs, hj, hpre⟩

theorem crawl_has_key_from_spec (items : Slice crawl.Item) (start : Usize) (key : U64)
    (hs : start.val ≤ items.val.length) :
    crawl.has_key_from items start key ⦃ b =>
      b = ((items.val.drop start.val).map (fun x => x.key.val)).contains key.val ⦄ :=
  crawl_has_key_from_loop_spec items key start start (Nat.le_refl _) hs
    (by intro k hk1 hk2; omega)

theorem crawl_has_key_spec (items : Slice crawl.Item) (key : U64) :
    crawl.has_key items key ⦃ b =>
      b = (items.val.map crawlItemOf).any (fun i => decide (i.key = key.val)) ⦄ := by
  unfold crawl.has_key
  apply WP.spec_mono (crawl_has_key_from_spec items 0#usize key (by simp))
  intro b hb
  have h0 : (0#usize).val = 0 := rfl
  rw [hb, h0, List.drop_zero]
  rw [Bool.eq_iff_iff, List.contains_iff_mem, List.any_eq_true]
  constructor
  · intro h
    obtain ⟨it, hit, hkv⟩ := List.mem_map.mp h
    exact ⟨crawlItemOf it, List.mem_map.mpr ⟨it, hit, rfl⟩, by simp [crawlItemOf, hkv]⟩
  · rintro ⟨ci, hci, hkv⟩
    obtain ⟨it, hit, rfl⟩ := List.mem_map.mp hci
    exact List.mem_map.mpr ⟨it, hit, by simp only [crawlItemOf] at hkv; exact of_decide_eq_true hkv⟩

theorem crawl_has_dup_key_loop_spec (items : Slice crawl.Item) (i : Usize)
    (hi : i.val ≤ items.val.length)
    (hpre : Calculus.Crawl.dups ((items.val.map crawlItemOf).map (·.key)) =
      Calculus.Crawl.dups (((items.val.map crawlItemOf).map (·.key)).drop i.val)) :
    crawl.has_dup_key_loop items i ⦃ b =>
      b = Calculus.Crawl.dups ((items.val.map crawlItemOf).map (·.key)) ⦄ := by
  unfold crawl.has_dup_key_loop
  apply loop.spec_decr_nat (fun i : Usize => items.val.length - i.val)
    (fun i : Usize => i.val ≤ items.val.length ∧
      Calculus.Crawl.dups ((items.val.map crawlItemOf).map (·.key)) =
        Calculus.Crawl.dups (((items.val.map crawlItemOf).map (·.key)).drop i.val))
  · intro k ⟨hk, hpk⟩
    unfold crawl.has_dup_key_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < items.val.length := by scalar_tac
      step as ⟨k', hk'⟩
      have hk1 : k'.val = k.val + 1 := by scalar_tac
      step as ⟨it, hit⟩
      step with crawl_has_key_from_spec items k' it.key (by omega) as ⟨b, hb⟩
      have hmap : (items.val.map crawlItemOf).map (·.key) = items.val.map (fun x => x.key.val) := by
        simp [List.map_map, Function.comp, crawlItemOf]
      have hstep := dups_drop_cons (items.val.map (fun x => x.key.val)) k.val (by simp [hkl])
      simp only [List.getElem_map] at hstep
      rw [← hit] at hstep
      have hdrop : (items.val.drop k'.val).map (fun x => x.key.val) =
          (items.val.map (fun x => x.key.val)).drop (k.val + 1) := by
        rw [hk1, List.map_drop]
      rw [hdrop] at hb
      cases b with
      | true =>
        simp only [↓reduceIte, WP.spec_ok]
        rw [hpk, hmap, hstep, ← hb]
        simp
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
        refine ⟨by omega, ?_, by omega⟩
        rw [hpk, hmap, hstep, ← hb, Bool.false_or, hk1]
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = items.val.length := by scalar_tac
      rw [hpk]
      have : ((items.val.map crawlItemOf).map (·.key)).drop k.val = [] := by simp [hlen]
      rw [this]; rfl
  · exact ⟨hi, hpre⟩

theorem crawl_has_dup_key_spec (items : Slice crawl.Item) :
    crawl.has_dup_key items ⦃ b =>
      b = Calculus.Crawl.dups ((items.val.map crawlItemOf).map (·.key)) ⦄ :=
  crawl_has_dup_key_loop_spec items 0#usize (by simp) (by simp)

theorem crawl_broken_loop_spec (items : Slice crawl.Item) (i : Usize)
    (hi : i.val ≤ items.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < items.val.length),
      Calculus.Crawl.sound (crawlItemOf items.val[j]) = true ∧
        crawlOutcomeOf items.val[j].outcome ≠ .error) :
    crawl.broken_loop items i ⦃ b =>
      b = (items.val.map crawlItemOf).any
        (fun x => !Calculus.Crawl.sound x || decide (x.outcome = .error)) ⦄ := by
  unfold crawl.broken_loop
  apply loop.spec_decr_nat (fun i : Usize => items.val.length - i.val)
    (fun i : Usize => i.val ≤ items.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < items.val.length),
        Calculus.Crawl.sound (crawlItemOf items.val[j]) = true ∧
          crawlOutcomeOf items.val[j].outcome ≠ .error)
  · intro k ⟨hk, hpk⟩
    unfold crawl.broken_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < items.val.length := by scalar_tac
      step as ⟨it, hit⟩
      step with crawl_sound_implements as ⟨bs, hbs⟩
      cases bs with
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
        have hmem : crawlItemOf it ∈ items.val.map crawlItemOf :=
          List.mem_map.mpr ⟨it, by rw [hit]; exact List.getElem_mem hkl, rfl⟩
        exact (List.any_eq_true.mpr ⟨crawlItemOf it, hmem, by simp [← hbs]⟩).symm
      | true =>
        simp only [↓reduceIte]
        cases ho : it.outcome
        all_goals simp only [bind_ok]
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [Bool.false_eq_true, ↓reduceIte]
          step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro j hj hj'; by_cases hjk : j < k.val
          · exact hpk j hjk hj'
          · have : j = k.val := by scalar_tac
            subst this; rw [← hit]; exact ⟨hbs.symm, by simp [ho, crawlOutcomeOf]⟩
        · simp only [↓reduceIte, WP.spec_ok]
          have hmem : crawlItemOf it ∈ items.val.map crawlItemOf :=
            List.mem_map.mpr ⟨it, by rw [hit]; exact List.getElem_mem hkl, rfl⟩
          exact (List.any_eq_true.mpr ⟨crawlItemOf it, hmem, by
            simp [crawlItemOf, ho, crawlOutcomeOf]⟩).symm
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = items.val.length := by scalar_tac
      cases ha : (items.val.map crawlItemOf).any
          (fun x => !Calculus.Crawl.sound x || decide (x.outcome = .error))
      · rfl
      · rw [List.any_eq_true] at ha
        obtain ⟨x, hx, hbad⟩ := ha
        obtain ⟨it, hit, rfl⟩ := List.mem_map.mp hx
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hit
        obtain ⟨hs, hne⟩ := hpk j (by omega) hj
        rw [hs] at hbad
        simp [crawlItemOf, hne] at hbad
  · exact ⟨hi, hpre⟩

theorem crawl_broken_implements (owed : Slice U64) (items : Slice crawl.Item)
    (facts : crawl.ReportFacts) :
    crawl.broken items ⦃ b =>
      b = Calculus.Crawl.broken (crawlReportOf owed items facts) ⦄ := by
  unfold crawl.broken
  step with crawl_has_dup_key_spec as ⟨d, hd⟩
  cases d with
  | true =>
    unfold Calculus.Crawl.broken
    simp only [crawlReportOf]
    rw [← hd]
    simp [WP.spec_ok]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    apply WP.spec_mono (crawl_broken_loop_spec items 0#usize (by simp)
      (by intro j hj; simp at hj))
    intro b hb
    unfold Calculus.Crawl.broken
    simp only [crawlReportOf]
    rw [← hd, ← hb]
    rfl

theorem crawl_any_gone_loop_spec (items : Slice crawl.Item) (i : Usize)
    (hi : i.val ≤ items.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < items.val.length),
      crawlOutcomeOf items.val[j].outcome ≠ .gone) :
    crawl.any_gone_loop items i ⦃ b =>
      b = (items.val.map crawlItemOf).any (fun x => decide (x.outcome = .gone)) ⦄ := by
  unfold crawl.any_gone_loop
  apply loop.spec_decr_nat (fun i : Usize => items.val.length - i.val)
    (fun i : Usize => i.val ≤ items.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < items.val.length),
        crawlOutcomeOf items.val[j].outcome ≠ .gone)
  · intro k ⟨hk, hpk⟩
    unfold crawl.any_gone_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < items.val.length := by scalar_tac
      step as ⟨it, hit⟩
      cases ho : it.outcome
      all_goals simp only [bind_ok]
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
      · simp only [↓reduceIte, WP.spec_ok]
        have hmem : crawlItemOf it ∈ items.val.map crawlItemOf :=
          List.mem_map.mpr ⟨it, by rw [hit]; exact List.getElem_mem hkl, rfl⟩
        exact (List.any_eq_true.mpr ⟨crawlItemOf it, hmem, by
          simp [crawlItemOf, ho, crawlOutcomeOf]⟩).symm
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
      · simp only [Bool.false_eq_true, ↓reduceIte]
        step as ⟨k', hk'⟩; refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'; by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hit]; simp [ho, crawlOutcomeOf]
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = items.val.length := by scalar_tac
      cases ha : (items.val.map crawlItemOf).any (fun x => decide (x.outcome = .gone))
      · rfl
      · rw [List.any_eq_true] at ha
        obtain ⟨x, hx, hg⟩ := ha
        obtain ⟨it, hit, rfl⟩ := List.mem_map.mp hx
        obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hit
        exact absurd (of_decide_eq_true hg) (hpk j (by omega) hj)
  · exact ⟨hi, hpre⟩

theorem crawl_any_gone_implements (owed : Slice U64) (items : Slice crawl.Item)
    (facts : crawl.ReportFacts) :
    crawl.any_gone items ⦃ b =>
      b = Calculus.Crawl.anyGone (crawlReportOf owed items facts) ⦄ :=
  crawl_any_gone_loop_spec items 0#usize (by simp) (by intro j hj; simp at hj)

theorem crawl_all_owed_present_loop_spec (owed : Slice U64) (items : Slice crawl.Item)
    (i : Usize) (hi : i.val ≤ owed.val.length)
    (hpre : ∀ j (hj : j < i.val) (hj' : j < owed.val.length),
      (items.val.map crawlItemOf).any (fun x => decide (x.key = owed.val[j].val)) = true) :
    crawl.all_owed_present_loop owed items i ⦃ b =>
      b = (owed.val.map (·.val)).all
        (fun k => (items.val.map crawlItemOf).any (fun x => decide (x.key = k))) ⦄ := by
  unfold crawl.all_owed_present_loop
  apply loop.spec_decr_nat (fun i : Usize => owed.val.length - i.val)
    (fun i : Usize => i.val ≤ owed.val.length ∧
      ∀ j (hj : j < i.val) (hj' : j < owed.val.length),
        (items.val.map crawlItemOf).any (fun x => decide (x.key = owed.val[j].val)) = true)
  · intro k ⟨hk, hpk⟩
    unfold crawl.all_owed_present_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < owed.val.length := by scalar_tac
      step as ⟨key, hkey⟩
      step with crawl_has_key_spec items key as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro j hj hj'
        by_cases hjk : j < k.val
        · exact hpk j hjk hj'
        · have : j = k.val := by scalar_tac
          subst this; rw [← hkey]; exact hb.symm
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
        cases ha : (owed.val.map (·.val)).all
            (fun kk => (items.val.map crawlItemOf).any (fun x => decide (x.key = kk)))
        · rfl
        · rw [List.all_eq_true] at ha
          have h1 := ha key.val (List.mem_map.mpr ⟨key, by rw [hkey]; exact List.getElem_mem hkl, rfl⟩)
          rw [← hb] at h1; cases h1
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = owed.val.length := by scalar_tac
      symm
      rw [List.all_eq_true]
      intro kk hkk
      obtain ⟨key, hkey, rfl⟩ := List.mem_map.mp hkk
      obtain ⟨j, hj, rfl⟩ := List.getElem_of_mem hkey
      exact hpk j (by omega) hj
  · exact ⟨hi, hpre⟩

theorem crawl_all_owed_present_spec (owed : Slice U64) (items : Slice crawl.Item) :
    crawl.all_owed_present owed items ⦃ b =>
      b = (owed.val.map (·.val)).all
        (fun k => (items.val.map crawlItemOf).any (fun x => decide (x.key = k))) ⦄ :=
  crawl_all_owed_present_loop_spec owed items 0#usize (by simp) (by intro j hj; simp at hj)

theorem crawl_all_count_loop_spec (may : Bool) (items : Slice crawl.Item)
    (j : Usize) (hj : j.val ≤ items.val.length)
    (hpre : ∀ k (hk : k < j.val) (hk' : k < items.val.length),
      Calculus.Crawl.counts may (crawlItemOf items.val[k]) = true) :
    crawl.all_count_loop may items j ⦃ b =>
      b = (items.val.map crawlItemOf).all (Calculus.Crawl.counts may) ⦄ := by
  unfold crawl.all_count_loop
  apply loop.spec_decr_nat (fun j : Usize => items.val.length - j.val)
    (fun j : Usize => j.val ≤ items.val.length ∧
      ∀ k (hk : k < j.val) (hk' : k < items.val.length),
        Calculus.Crawl.counts may (crawlItemOf items.val[k]) = true)
  · intro k ⟨hk, hpk⟩
    unfold crawl.all_count_loop.body
    dsimp only
    split
    · rename_i hlt
      have hkl : k.val < items.val.length := by scalar_tac
      step as ⟨it, hit⟩
      step with crawl_counts_implements may it as ⟨b, hb⟩
      cases b with
      | true =>
        simp only [↓reduceIte]
        step as ⟨k', hk'⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        intro m hm hm'
        by_cases hmk : m < k.val
        · exact hpk m hmk hm'
        · have : m = k.val := by scalar_tac
          subst this; rw [← hit]; exact hb.symm
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
        cases ha : (items.val.map crawlItemOf).all (Calculus.Crawl.counts may)
        · rfl
        · rw [List.all_eq_true] at ha
          have h1 := ha (crawlItemOf it) (List.mem_map.mpr ⟨it, by rw [hit]; exact List.getElem_mem hkl, rfl⟩)
          rw [← hb] at h1; cases h1
    · rename_i hge
      simp only [WP.spec_ok]
      have hlen : k.val = items.val.length := by scalar_tac
      symm
      rw [List.all_eq_true]
      intro x hx
      obtain ⟨it, hit, rfl⟩ := List.mem_map.mp hx
      obtain ⟨m, hm, rfl⟩ := List.getElem_of_mem hit
      exact hpk m (by omega) hm
  · exact ⟨hj, hpre⟩

theorem crawl_all_count_spec (may : Bool) (items : Slice crawl.Item) :
    crawl.all_count may items ⦃ b =>
      b = (items.val.map crawlItemOf).all (Calculus.Crawl.counts may) ⦄ :=
  crawl_all_count_loop_spec may items 0#usize (by simp) (by intro k hk; simp at hk)

theorem crawl_complete_implements (owed : Slice U64) (items : Slice crawl.Item)
    (facts : crawl.ReportFacts) :
    crawl.complete owed items facts ⦃ b =>
      b = Calculus.Crawl.complete (crawlReportOf owed items facts) ⦄ := by
  unfold crawl.complete
  rcases facts with ⟨may, left, stop, blocking, claimed, titled⟩
  cases stop with
  | Budget => simp [WP.spec_ok, Calculus.Crawl.complete, crawlReportOf, crawlStopOf]
  | Cut => simp [WP.spec_ok, Calculus.Crawl.complete, crawlReportOf, crawlStopOf]
  | Done =>
    simp only [bind_ok, ↓reduceIte]
    split
    · rename_i hne
      have hlv : left.val ≠ 0 := by scalar_tac
      simp [WP.spec_ok, Calculus.Crawl.complete, crawlReportOf, crawlStopOf, hlv]
    · rename_i heq
      have hlv : left.val = 0 := by scalar_tac
      step as ⟨emp, hemp⟩
      cases emp with
      | true =>
        have hnil : owed.val = [] := List.eq_nil_of_length_eq_zero (by scalar_tac)
        simp [WP.spec_ok, Calculus.Crawl.complete, crawlReportOf, crawlStopOf, hlv, hnil]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        have hne : owed.val ≠ [] := by
          intro h; have hlen : owed.val.length = 0 := by rw [h]; rfl
          scalar_tac
        have hne' : (owed.val.map (·.val)).isEmpty = false := by
          cases h : owed.val with
          | nil => exact absurd h hne
          | cons _ _ => rfl
        step with crawl_all_owed_present_spec owed items as ⟨bo, hbo⟩
        cases bo with
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok]
          unfold Calculus.Crawl.complete
          simp only [crawlReportOf, crawlStopOf, hlv, hne', decide_true, Bool.not_false,
            Bool.true_and, Bool.and_true]
          rw [← hbo]
          rfl
        | true =>
          simp only [↓reduceIte]
          apply WP.spec_mono (crawl_all_count_spec may items)
          intro bc hbc
          unfold Calculus.Crawl.complete
          simp only [crawlReportOf, crawlStopOf, hlv, hne', decide_true, Bool.not_false,
            Bool.true_and, Bool.and_true]
          rw [← hbo, ← hbc]
          rfl

theorem crawl_derive_implements (owed : Slice U64) (items : Slice crawl.Item)
    (facts : crawl.ReportFacts) :
    crawl.derive owed items facts ⦃ v =>
      crawlVerdictOf v = Calculus.Crawl.derive (crawlReportOf owed items facts) ⦄ := by
  unfold crawl.derive
  cases ht : facts.titled with
  | false =>
    simp [WP.spec_ok, crawlVerdictOf, Calculus.Crawl.derive, crawlReportOf, ht]
  | true =>
    simp only [↓reduceIte]
    step with crawl_broken_implements owed items facts as ⟨br, hbr⟩
    cases br with
    | true =>
      simp only [↓reduceIte, WP.spec_ok, crawlVerdictOf, Calculus.Crawl.derive]
      rw [← hbr]
      simp [crawlReportOf, ht]
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      split
      · rename_i hblk
        have hblkv : 0 < facts.blocking.val := by scalar_tac
        simp only [WP.spec_ok, crawlVerdictOf, Calculus.Crawl.derive]
        rw [← hbr]
        simp [crawlReportOf, ht, hblkv]
      · rename_i hnblk
        have hblkv : ¬ 0 < facts.blocking.val := by scalar_tac
        step with crawl_any_gone_implements owed items facts as ⟨ag, hag⟩
        cases ag with
        | true =>
          simp only [↓reduceIte, WP.spec_ok, crawlVerdictOf, Calculus.Crawl.derive]
          rw [← hbr, ← hag]
          simp [crawlReportOf, ht, hblkv]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          step with crawl_complete_implements owed items facts as ⟨cp, hcp⟩
          cases cp with
          | true =>
            simp only [↓reduceIte, WP.spec_ok, crawlVerdictOf, Calculus.Crawl.derive]
            rw [← hbr, ← hag, ← hcp]
            simp [crawlReportOf, ht, hblkv]
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte, WP.spec_ok, crawlVerdictOf, Calculus.Crawl.derive]
            rw [← hbr, ← hag, ← hcp]
            simp [crawlReportOf, ht, hblkv]

theorem crawl_gate_implements (owed : Slice U64) (items : Slice crawl.Item)
    (facts : crawl.ReportFacts) :
    crawl.gate owed items facts ⦃ g =>
      crawlGateOf g = Calculus.Crawl.gate (crawlReportOf owed items facts) ⦄ := by
  unfold crawl.gate
  step with crawl_derive_implements owed items facts as ⟨v, hv⟩
  cases v with
  | Whole =>
    have hdv : Calculus.Crawl.derive (crawlReportOf owed items facts) = .whole := hv.symm
    unfold Calculus.Crawl.gate
    rw [hdv]
    cases hc : facts.claimed <;>
      simp [WP.spec_ok, crawlGateOf, crawlReportOf, crawlVerdictOf, hc]
  | Incomplete =>
    have hdv : Calculus.Crawl.derive (crawlReportOf owed items facts) = .incomplete := hv.symm
    unfold Calculus.Crawl.gate; rw [hdv]; simp [WP.spec_ok, crawlGateOf]
  | Gone =>
    have hdv : Calculus.Crawl.derive (crawlReportOf owed items facts) = .gone := hv.symm
    unfold Calculus.Crawl.gate; rw [hdv]; simp [WP.spec_ok, crawlGateOf]
  | Violated =>
    have hdv : Calculus.Crawl.derive (crawlReportOf owed items facts) = .violated := hv.symm
    unfold Calculus.Crawl.gate; rw [hdv]; simp [WP.spec_ok, crawlGateOf]
  | Error =>
    have hdv : Calculus.Crawl.derive (crawlReportOf owed items facts) = .error := hv.symm
    unfold Calculus.Crawl.gate; rw [hdv]; simp [WP.spec_ok, crawlGateOf]

theorem crawl_confirms_implements (c : crawl.Contact) :
    crawl.confirms c ⦃ b => b = Calculus.Crawl.confirms (crawlContactOf c) ⦄ := by
  unfold crawl.confirms
  cases c <;> simp [WP.spec_ok, Calculus.Crawl.confirms, crawlContactOf]

theorem crawl_after_implements (c : crawl.Contact) :
    crawl.after c ⦃ o => crawlOutcomeOf o = Calculus.Crawl.after (crawlContactOf c) ⦄ := by
  unfold crawl.after
  cases c with
  | None => simp [WP.spec_ok, Calculus.Crawl.after, crawlContactOf, crawlOutcomeOf]
  | NotModified s => cases s <;> simp [WP.spec_ok, Calculus.Crawl.after, crawlContactOf, crawlOutcomeOf]
  | Body s => cases s <;> simp [WP.spec_ok, Calculus.Crawl.after, crawlContactOf, crawlOutcomeOf]

theorem crawl_seen_after_implements (stored : I64) (c : crawl.Contact) (now : I64) :
    crawl.seen_after stored c now ⦃ t =>
      t.val = Calculus.Crawl.seenAfter stored.val (crawlContactOf c) now.val ⦄ := by
  unfold crawl.seen_after
  step with crawl_confirms_implements as ⟨b, hb⟩
  cases b <;> simp [WP.spec_ok, Calculus.Crawl.seenAfter, ← hb]

theorem crawl_row_seen_implements (stored : I64) (c : crawl.Contact) (now : I64) :
    crawl.row_seen stored c now ⦃ r =>
      r.map (·.val) = Calculus.Crawl.rowSeen stored.val (crawlContactOf c) now.val ⦄ := by
  unfold crawl.row_seen
  cases c with
  | None => simp [WP.spec_ok, Calculus.Crawl.rowSeen, crawlContactOf]
  | NotModified s => cases s <;> simp [WP.spec_ok, Calculus.Crawl.rowSeen, crawlContactOf]
  | Body s => simp [WP.spec_ok, Calculus.Crawl.rowSeen, crawlContactOf]

/-- A copy's freshness flag in `crawl.Item` matches `crawl.unexpired` over the
copy's seen time, the KB's lifetime and the check's clock (#1619). -/
theorem crawl_copy_fresh_iff_unexpired (seen now : I64) (life : verdict.Lifetime I64)
    (i : crawl.Item) (hf : crawl.unexpired seen life now = ok i.fresh) :
    i.fresh = true ↔ Calculus.Crawl.unexpired seen.val (crawlLifeOf life) now.val = true := by
  have hu := crawl_unexpired_implements seen now life
  rw [hf] at hu
  simp only [WP.spec_ok] at hu
  rw [hu]

end Writfold.Core.Conform
