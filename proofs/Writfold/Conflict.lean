import Extracted.WritfoldCore.Conflict
import Writfold.Account
/-!
# Disputes at live decisions (#139)

Facts about the snapshot are supplied by the reader. A report accounts for
all supplied relationships, even those whose notices were not delivered.
-/
open Aeneas Aeneas.Std Result
open writfold_core

namespace Writfold.Core.Conflict

def liveOf : decision.State → guard.Fact
  | .Accepted | .Landing | .Verified | .Applied => .Met
  | .Other => .Unknown
  | _ => .Unmet

theorem live_spec (s : decision.State) : conflict.live s ⦃ f => f = liveOf s ⦄ := by
  cases s <;> simp [conflict.live, liveOf]

theorem live_total (s : decision.State) : conflict.live s ⦃ _ => True ⦄ :=
  WP.spec_mono (live_spec s) (fun _ _ => trivial)

def scopeOf : Option Bool → Option Bool → Bool → guard.Fact
  | some true, some true, true => .Met
  | some _, some _, true => .Unmet
  | _, _, _ => .Unknown

theorem scope_spec (a b : Option Bool) (u : Bool) :
    conflict.scope a b u ⦃ f => f = scopeOf a b u ⦄ := by
  rcases a with _ | ⟨_|_⟩ <;> rcases b with _ | ⟨_|_⟩ <;> cases u <;>
    simp [conflict.scope, scopeOf]

theorem scope_total (a b : Option Bool) (u : Bool) : conflict.scope a b u ⦃ _ => True ⦄ :=
  WP.spec_mono (scope_spec a b u) (fun _ _ => trivial)

def finding : conflict.DisputeOrigin → Bool → guard.Fact → guard.Fact → guard.Fact → conflict.Finding
  | _, false, _, _, _ | .Unknown, _, _, _, _ => .Unknown
  | .Retired, _, _, _, _ => .Out
  | _, _, .Unknown, _, _ | _, _, _, .Unknown, _ | _, _, _, _, .Unknown => .Unknown
  | .Authored, _, .Met, .Met, .Met => .Declared
  | .Inferred, _, .Met, .Met, .Met => .Inferred
  | _, _, _, _, _ => .Out

theorem resolve_spec (o : conflict.DisputeOrigin) (s : Bool) (l r a : guard.Fact) :
    conflict.resolve o s l r a ⦃ f => f = finding o s l r a ⦄ := by
  cases s <;> cases o <;> cases l <;> cases r <;> cases a <;>
    simp only [conflict.resolve, Bool.false_eq_true, ↓reduceIte, WP.spec_ok] <;> rfl

theorem resolve_total (o : conflict.DisputeOrigin) (s : Bool) (l r a : guard.Fact) :
    conflict.resolve o s l r a ⦃ _ => True ⦄ :=
  WP.spec_mono (resolve_spec o s l r a) (fun _ _ => trivial)

theorem declared_iff (o : conflict.DisputeOrigin) (s : Bool) (l r a : guard.Fact) :
    conflict.resolve o s l r a ⦃ f => f = .Declared ↔
      o = .Authored ∧ s = true ∧ l = .Met ∧ r = .Met ∧ a = .Met ⦄ := by
  apply WP.spec_mono (resolve_spec o s l r a)
  intro f h; rw [h]
  cases o <;> cases s <;> cases l <;> cases r <;> cases a <;> simp [finding]

def declared (n : conflict.Notice) : Bool := match n.finding with
  | .Declared => true
  | _ => false

def unknown (n : conflict.Notice) : Bool := match n.finding with
  | .Unknown => true
  | _ => false

def omitted (n : conflict.Notice) : Bool := match n.finding with
  | .Out => false
  | _ => !n.shown

/-- The flags after exactly the given prefix. -/
def flags (xs : List conflict.Notice) (cut : Bool) : Bool × Bool × Bool :=
  (xs.any declared, cut || xs.any unknown, xs.any omitted)

def reportOf (xs : List conflict.Notice) (cut : Bool) : conflict.Report :=
  let gap := cut || xs.any unknown
  ⟨Account.searchF (!gap) (xs.any declared), gap || xs.any omitted⟩

theorem report_spec (ns : Slice conflict.Notice) (cut : Bool) :
    conflict.report ns cut ⦃ r => r = reportOf ns.val cut ⦄ := by
  have scan : conflict.report_loop ns false cut false 0#usize ⦃ p => p = flags ns.val cut ⦄ := by
    unfold conflict.report_loop
    apply loop.spec_decr_nat (fun p : Bool × Bool × Bool × Usize => ns.val.length - p.2.2.2.val)
      (fun p : Bool × Bool × Bool × Usize => p.2.2.2.val ≤ ns.val.length ∧
        (p.1, p.2.1, p.2.2.1) = flags (ns.val.take p.2.2.2.val) cut)
    · rintro ⟨w, g, h, i⟩ ⟨hi, hf⟩
      unfold conflict.report_loop.body
      dsimp only at hi hf ⊢
      split
      · have hl : i.val < ns.val.length := by scalar_tac
        step as ⟨n, hn⟩
        simp only [flags, Prod.mk.injEq] at hf
        rcases hf with ⟨rfl, rfl, rfl⟩
        rcases n with ⟨f, b⟩
        cases f <;> cases b <;> simp [bind_ok]
        all_goals
          step as ⟨j, hj⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hj, List.take_succ_eq_append_getElem hl, ← hn]
          simp [flags, List.any_append, declared, unknown, omitted]
      · have he : i.val = ns.val.length := by scalar_tac
        rw [he, List.take_length] at hf
        simpa only [WP.spec_ok] using hf
    · simp [flags]
  unfold conflict.report
  apply WP.spec_bind scan
  rintro ⟨w, g, h⟩ hf
  simp only [flags, Prod.mk.injEq] at hf
  rcases hf with ⟨rfl, rfl, rfl⟩
  step with Account.search_spec as ⟨f, h⟩
  unfold reportOf
  cases hg : cut || ns.val.any unknown <;> simp [hg] at h ⊢ <;> exact h

theorem report_total (ns : Slice conflict.Notice) (cut : Bool) :
    conflict.report ns cut ⦃ _ => True ⦄ :=
  WP.spec_mono (report_spec ns cut) (fun _ _ => trivial)

theorem witness_survives (ns : Slice conflict.Notice) (cut : Bool) (n : conflict.Notice)
    (hn : n ∈ ns.val) (hd : n.finding = .Declared) :
    conflict.report ns cut ⦃ r => r.found = .Met ⦄ := by
  apply WP.spec_mono (report_spec ns cut)
  have h : ns.val.any declared = true := List.any_eq_true.mpr ⟨n, hn, by simp [declared, hd]⟩
  intro r hr; simp [hr, reportOf, h, Account.searchF]

theorem absence_needs_scan (ns : Slice conflict.Notice) (cut : Bool) :
    conflict.report ns cut ⦃ r => r.found = .Unmet → cut = false ∧
      ∀ n ∈ ns.val, n.finding ≠ .Unknown ∧ n.finding ≠ .Declared ⦄ := by
  apply WP.spec_mono (report_spec ns cut)
  intro r hr; rw [hr]
  have no (w f : Bool) : Account.searchF w f = .Unmet → w = true ∧ f = false := by
    cases w <;> cases f <;> simp [Account.searchF]
  intro h
  have gaps := no _ _ h
  simp only [Bool.not_eq_true', Bool.or_eq_false_iff, List.any_eq_false] at gaps
  refine ⟨gaps.1.1, fun n hn => ?_⟩
  have hu := gaps.1.2 n hn
  have hd := gaps.2 n hn
  cases e : n.finding <;> simp_all [unknown, declared]

theorem hidden_partial (ns : Slice conflict.Notice) (cut : Bool) (n : conflict.Notice)
    (hn : n ∈ ns.val) (hw : n.finding ≠ .Out) (hs : n.shown = false) :
    conflict.report ns cut ⦃ r => r.partial = true ⦄ := by
  apply WP.spec_mono (report_spec ns cut)
  have h : ns.val.any omitted = true := by
    refine List.any_eq_true.mpr ⟨n, hn, ?_⟩
    cases e : n.finding <;> simp_all [omitted]
  intro r hr; simp [hr, reportOf, h]

end Writfold.Core.Conflict
