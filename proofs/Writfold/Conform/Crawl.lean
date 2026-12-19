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

end Writfold.Core.Conform
