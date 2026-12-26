/-!
# The harness calculus: the draft
(docs/rfcs/2026-12-26-harness-calculus.md)

A draft. It checks alone, with Lean's core and nothing else:
`lean Term.lean`. Nothing here is linked to shipped Rust yet; the RFC says
which kernel each part becomes.

What it is. An agent does its work by asking for operations. A *term* is
a finite tree of such requests, each continued by a function of its
answer. One *driver* runs a term: it asks one judge about each request,
performs what passes, answers a refusal otherwise, and writes what
happened. Everything a harness offers (a tool, a batch of calls, a child,
a script) is a term, and the laws below are proved once for every term
over every signature of operations that meets two stated conditions.

Sections:
1. Terms and the driver: progress, soundness of the trace, composition
   (no laundering), the plan shown beforehand (a bound, or the exact
   list), fuel, replay and resume.
2. A world of cells: the frame, and when two calls may run together.
3. `change`: compare-and-swap over any store, complete for what a permit
   holds; what a store without an atomic commit owes (a prefix).
4. What a process breaks, as a premise.
5. Knowledge: when a tool is *not* definable.
6. Surface: a tool is a definition, and adds no law.

Open, and listed in the RFC: batches of more than two calls (the diamond
is proved for two), the ordered monoid of grades in general (sets and
fuel are proved, each by itself), handles (wait, stop, tell) and what
interleaves there (TLA+), the refinement from the driver's step machine
to `Runs`.
-/
namespace Calculus.Term

/-! ## 1. Terms and the driver -/

/-- A signature: the operations a term may ask for, and what answers one. -/
structure Sig where
  Op : Type
  Ans : Type

/-- A term: it is done, or it asks for one operation and goes on with the
answer. A term is finite; the model's loop is a sequence of terms. -/
inductive Term (σ : Sig) where
  | ret (a : σ.Ans)
  | call (o : σ.Op) (k : σ.Ans → Term σ)

variable {σ : Sig} {W : Type}

/-- One term, then another that reads its result. -/
def Term.bind : Term σ → (σ.Ans → Term σ) → Term σ
  | .ret a, f => f a
  | .call o k, f => .call o (fun a => (k a).bind f)

/-- What a harness supplies for a signature. `may` is the one judge, and
it reads the world: answers given, rules, what was seen are state. `can`
is what the world may answer (a process, a page, a person answer as they
please); `apply` is the world after that answer; `no` answers a refusal. -/
structure Model (σ : Sig) (W : Type) where
  may : W → σ.Op → Bool
  can : σ.Op → W → σ.Ans → Prop
  apply : σ.Op → σ.Ans → W → W
  no : σ.Op → σ.Ans

/-- One line of the journal: the operation, its answer, whether it ran,
and the world it was judged and run in. -/
structure Did (σ : Sig) (W : Type) where
  op : σ.Op
  ans : σ.Ans
  ran : Bool
  before : W

/-- What a journal keeps of a line for a replay: the answer, and whether
the operation ran. -/
def Did.said (d : Did σ W) : σ.Ans × Bool := (d.ans, d.ran)

/-- The driver. `g` is the scope the term runs in: a child's narrower
authority, the bound a person approved for a script. An operation runs
only when the scope and the judge both pass it, in the world it runs in;
a refused one changes nothing and is answered `no`. -/
inductive Runs (m : Model σ W) (g : σ.Op → Bool) :
    Term σ → W → List (Did σ W) → σ.Ans → W → Prop
  | ret (a : σ.Ans) (w : W) : Runs m g (.ret a) w [] a w
  | ran {o k w a ds r w'} : g o = true → m.may w o = true → m.can o w a →
      Runs m g (k a) (m.apply o a w) ds r w' →
      Runs m g (.call o k) w (⟨o, a, true, w⟩ :: ds) r w'
  | refused {o k w ds r w'} : (g o && m.may w o) = false →
      Runs m g (k (m.no o)) w ds r w' →
      Runs m g (.call o k) w (⟨o, m.no o, false, w⟩ :: ds) r w'

/-- **Progress.** Where the world always answers, every term runs to its
end from every world: no call is left unanswered, and a refusal is an
answer. -/
theorem progress (m : Model σ W) (g : σ.Op → Bool)
    (live : ∀ o w, ∃ a, m.can o w a) :
    ∀ (t : Term σ) (w : W), ∃ ds r w', Runs m g t w ds r w' := by
  intro t
  induction t with
  | ret a => intro w; exact ⟨[], a, w, .ret a w⟩
  | call o k ih =>
    intro w
    by_cases h : (g o && m.may w o) = true
    · have ⟨a, ha⟩ := live o w
      have ⟨ds, r, w', hr⟩ := ih a (m.apply o a w)
      have hh := Bool.and_eq_true_iff.mp h
      exact ⟨_, r, w', .ran hh.1 hh.2 ha hr⟩
    · have ⟨ds, r, w', hr⟩ := ih (m.no o) w
      exact ⟨_, r, w', .refused (Bool.eq_false_iff.mpr h) hr⟩

/-- **Soundness of the trace.** Whatever the term, every operation that
ran was passed by the scope and by the judge in the world it ran in, and
its answer is one the world gave. No typing of the term is assumed: the
driver is a monitor. -/
theorem sound {m : Model σ W} {g t w ds r w'} (h : Runs m g t w ds r w') :
    ∀ d ∈ ds, d.ran = true →
      g d.op = true ∧ m.may d.before d.op = true ∧ m.can d.op d.before d.ans := by
  induction h with
  | ret => intro d hd; cases hd
  | ran hg hm hc _ ih =>
    intro d hd hr
    cases hd with
    | head => exact ⟨hg, hm, hc⟩
    | tail _ hd => exact ih d hd hr
  | refused _ _ ih =>
    intro d hd hr
    cases hd with
    | head => cases hr
    | tail _ hd => exact ih d hd hr

/-- A refused operation is answered `no`, and was in fact not passed. -/
theorem refused_says_no {m : Model σ W} {g t w ds r w'} (h : Runs m g t w ds r w') :
    ∀ d ∈ ds, d.ran = false →
      d.ans = m.no d.op ∧ (g d.op && m.may d.before d.op) = false := by
  induction h with
  | ret => intro d hd; cases hd
  | ran _ _ _ _ ih =>
    intro d hd hr
    cases hd with
    | head => cases hr
    | tail _ hd => exact ih d hd hr
  | refused hno _ ih =>
    intro d hd hr
    cases hd with
    | head => exact ⟨rfl, hno⟩
    | tail _ hd => exact ih d hd hr

/-- **A scope only narrows.** A term run under a scope within another does
only what both pass: a child, or a script held to its bound. -/
theorem scope_narrows {m : Model σ W} {g h : σ.Op → Bool} {t w ds r w'}
    (hr : Runs m (fun o => g o && h o) t w ds r w') :
    ∀ d ∈ ds, d.ran = true → g d.op = true ∧ h d.op = true := by
  intro d hd hran
  exact Bool.and_eq_true_iff.mp (sound hr d hd hran).1

/-- **No laundering, first half.** A composition's run is a run of its
first part followed by a run of the second on the first's result, each
judged alone, in the same scope, by the same judge. -/
theorem runs_bind {m : Model σ W} {g : σ.Op → Bool} (f : σ.Ans → Term σ) :
    ∀ (t : Term σ) (w : W) (ds : List (Did σ W)) (r : σ.Ans) (w' : W),
      Runs m g (t.bind f) w ds r w' →
      ∃ ds₁ a w₁ ds₂, Runs m g t w ds₁ a w₁ ∧ Runs m g (f a) w₁ ds₂ r w' ∧
        ds = ds₁ ++ ds₂ := by
  intro t
  induction t with
  | ret a =>
    intro w ds r w' h
    exact ⟨[], a, w, ds, .ret a w, h, rfl⟩
  | call o k ih =>
    intro w ds r w' h
    simp only [Term.bind] at h
    cases h with
    | ran hg hm hc hrest =>
      have ⟨ds₁, a', w₁, ds₂, h₁, h₂, he⟩ := ih _ _ _ _ _ hrest
      exact ⟨_, a', w₁, ds₂, .ran hg hm hc h₁, h₂, by rw [he]; rfl⟩
    | refused hno hrest =>
      have ⟨ds₁, a', w₁, ds₂, h₁, h₂, he⟩ := ih _ _ _ _ _ hrest
      exact ⟨_, a', w₁, ds₂, .refused hno h₁, h₂, by rw [he]; rfl⟩

/-- **No laundering, second half.** Two runs compose to a run of the
composition, with the two journals one after the other and nothing else. -/
theorem bind_runs {m : Model σ W} {g : σ.Op → Bool} {f : σ.Ans → Term σ}
    {t w ds₁ a w₁} (h₁ : Runs m g t w ds₁ a w₁) :
    ∀ {ds₂ r w'}, Runs m g (f a) w₁ ds₂ r w' → Runs m g (t.bind f) w (ds₁ ++ ds₂) r w' := by
  induction h₁ with
  | ret => intro ds₂ r w' h₂; simpa [Term.bind] using h₂
  | ran hg hm hc _ ih =>
    intro ds₂ r w' h₂
    simp only [Term.bind]
    exact .ran hg hm hc (ih h₂)
  | refused hno _ ih =>
    intro ds₂ r w' h₂
    simp only [Term.bind]
    exact .refused hno (ih h₂)

/-! ### The plan shown beforehand -/

/-- The judgement `t` stays within `p`: a bound on every operation the
term can ask for, whatever is answered. For a term whose later calls
depend on earlier answers this is all that can be known before it runs. -/
def Within (p : σ.Op → Prop) : Term σ → Prop
  | .ret _ => True
  | .call o k => p o ∧ ∀ a, Within p (k a)

theorem within_mono {p q : σ.Op → Prop} (hpq : ∀ o, p o → q o) :
    ∀ t : Term σ, Within p t → Within q t := by
  intro t
  induction t with
  | ret a => intro _; trivial
  | call o k ih => intro h; exact ⟨hpq o h.1, fun a => ih a (h.2 a)⟩

/-- The judgement is kept by composition. -/
theorem within_bind {p : σ.Op → Prop} {f : σ.Ans → Term σ} (hf : ∀ a, Within p (f a)) :
    ∀ t : Term σ, Within p t → Within p (t.bind f) := by
  intro t
  induction t with
  | ret a => intro _; simpa [Term.bind] using hf a
  | call o k ih =>
    intro h
    simp only [Term.bind]
    exact ⟨h.1, fun a => ih a (h.2 a)⟩

/-- **Nothing is asked for that was not bounded.** Run or refused, every
line of the journal is an operation of the bound. -/
theorem within_sound {m : Model σ W} {g} {p : σ.Op → Prop} {t w ds r w'}
    (h : Runs m g t w ds r w') : Within p t → ∀ d ∈ ds, p d.op := by
  induction h with
  | ret => intro _ d hd; cases hd
  | ran _ _ _ _ ih =>
    intro hw d hd
    cases hd with
    | head => exact hw.1
    | tail _ hd => exact ih (hw.2 _) d hd
  | refused _ _ ih =>
    intro hw d hd
    cases hd with
    | head => exact hw.1
    | tail _ hd => exact ih (hw.2 _) d hd

/-- **An approved bound is not asked about again.** While the scope and
the judge pass everything in the bound, no operation of the term is
refused. -/
theorem within_never_refused {m : Model σ W} {g} {p : σ.Op → Prop} {t w ds r w'}
    (h : Runs m g t w ds r w')
    (held : ∀ w o, p o → g o = true ∧ m.may w o = true) :
    Within p t → ∀ d ∈ ds, d.ran = true := by
  induction h with
  | ret => intro _ d hd; cases hd
  | ran _ _ _ _ ih =>
    intro hw d hd
    cases hd with
    | head => rfl
    | tail _ hd => exact ih (hw.2 _) d hd
  | @refused o k w ds r w' hno _ ih =>
    intro hw d hd
    have hp := held w o hw.1
    rw [hp.1, hp.2] at hno
    cases hno

/-- The exact plan: the operations a term asks for, in order, when they do
not depend on any answer (several calls in one response; a script with no
branch on a result). -/
inductive Plan : Term σ → List σ.Op → Prop
  | ret (a : σ.Ans) : Plan (.ret a) []
  | call {o k os} : (∀ a, Plan (k a) os) → Plan (.call o k) (o :: os)

/-- **The exact list is exact.** -/
theorem plan_exact {m : Model σ W} {g t w ds r w'} (h : Runs m g t w ds r w') :
    ∀ {os}, Plan t os → ds.map (·.op) = os := by
  induction h with
  | ret => intro os hp; cases hp; rfl
  | ran _ _ _ _ ih =>
    intro os hp
    cases hp with
    | call hk => simp [ih (hk _)]
  | refused _ _ ih =>
    intro os hp
    cases hp with
    | call hk => simp [ih (hk _)]

/-- An exact plan is also a bound. -/
theorem plan_within : ∀ {t : Term σ} {os}, Plan t os → Within (· ∈ os) t := by
  intro t
  induction t with
  | ret a => intro _ _; trivial
  | call o k ih =>
    intro os hp
    cases hp with
    | call hk =>
      exact ⟨List.mem_cons_self .., fun a =>
        within_mono (fun _ ho => List.mem_cons_of_mem _ ho) _ (ih a (hk a))⟩

/-! ### Fuel -/

/-- `t` costs at most `n`: the same judgement over numbers that add. Model
requests, a child's share, money are instances of `cost`. -/
def Costs (cost : σ.Op → Nat) : Term σ → Nat → Prop
  | .ret _, _ => True
  | .call o k, n => cost o ≤ n ∧ ∀ a, Costs cost (k a) (n - cost o)

def spent (cost : σ.Op → Nat) : List (Did σ W) → Nat
  | [] => 0
  | d :: ds => cost d.op + spent cost ds

/-- **Fuel.** A run never asks for more than the term was judged to cost. -/
theorem costs_sound {m : Model σ W} {g} {cost : σ.Op → Nat} {t w ds r w'}
    (h : Runs m g t w ds r w') : ∀ {n}, Costs cost t n → spent cost ds ≤ n := by
  induction h with
  | ret => intro n _; exact Nat.zero_le _
  | ran _ _ _ _ ih =>
    intro n hc
    have := ih (hc.2 _)
    have := hc.1
    simp only [spent]
    omega
  | refused _ _ ih =>
    intro n hc
    have := ih (hc.2 _)
    have := hc.1
    simp only [spent]
    omega

/-! ### Replay and resume -/

/-- Read a journal against a term: the term that is left, and the world.
It asks neither the judge nor the world: the journal says what was
answered and whether it ran. -/
def resume (m : Model σ W) : Term σ → W → List (σ.Ans × Bool) → Term σ × W
  | t, w, [] => (t, w)
  | .ret a, w, _ :: _ => (.ret a, w)
  | .call o k, w, j :: js => resume m (k j.1) (if j.2 then m.apply o j.1 w else w) js

theorem resume_nil (m : Model σ W) (t : Term σ) (w : W) : resume m t w [] = (t, w) := by
  cases t <;> rfl

/-- **Resume.** After any prefix of a run's journal, what is left is a
term whose run is the rest of the journal and nothing more: no operation
of the prefix is asked for a second time, and none is skipped. -/
theorem resume_runs {m : Model σ W} {g : σ.Op → Bool} :
    ∀ (ds₁ : List (Did σ W)) {t w ds₂ r w'}, Runs m g t w (ds₁ ++ ds₂) r w' →
      Runs m g (resume m t w (ds₁.map Did.said)).1 (resume m t w (ds₁.map Did.said)).2
        ds₂ r w' := by
  intro ds₁
  induction ds₁ with
  | nil => intro t w ds₂ r w' h; simpa [resume_nil] using h
  | cons d ds₁ ih =>
    intro t w ds₂ r w' h
    cases h with
    | ran _ _ _ hrest => simpa [resume, Did.said] using ih hrest
    | refused _ hrest => simpa [resume, Did.said] using ih hrest

/-- A run whose journal is empty asked for nothing. -/
theorem runs_nil {m : Model σ W} {g t w r w'} (h : Runs m g t w [] r w') :
    t = .ret r ∧ w' = w := by
  cases h; exact ⟨rfl, rfl⟩

/-- **Determined by the answers.** Two runs of one term from one world
that were answered alike end with the same result in the same world. What
is not determined is only what the world answers. -/
theorem answers_determine {m : Model σ W} {g : σ.Op → Bool} {t w ds ds' r r' w₁ w₂}
    (h : Runs m g t w ds r w₁) (h' : Runs m g t w ds' r' w₂)
    (same : ds.map Did.said = ds'.map Did.said) : r = r' ∧ w₁ = w₂ := by
  have e := resume_runs (g := g) ds (ds₂ := []) (by simpa using h)
  have e' := resume_runs (g := g) ds' (ds₂ := []) (by simpa using h')
  rw [← same] at e'
  have ⟨ht, hw⟩ := runs_nil e
  have ⟨ht', hw'⟩ := runs_nil e'
  rw [ht] at ht'
  cases ht'
  exact ⟨rfl, hw.trans hw'.symm⟩

/-! ## 2. A world of cells -/

/-- A signature over a world of cells, with what each operation may read
and may write, and the two conditions its performer owes. `frame`: it
changes no cell it did not declare. `locally`: what it writes depends
only on what it declared. For a process the declared cells are its box,
and `frame` is the sandbox: a premise, tested and not proved. -/
structure Cells (σ : Sig) (κ ν : Type) extends Model σ (κ → ν) where
  reads : σ.Op → κ → Prop
  writes : σ.Op → κ → Prop
  frame : ∀ o a w c, ¬ writes o c → apply o a w c = w c
  locally : ∀ o a w v, (∀ c, reads o c ∨ writes o c → w c = v c) →
    ∀ c, writes o c → apply o a w c = apply o a v c
  can_locally : ∀ o a w v, (∀ c, reads o c ∨ writes o c → w c = v c) →
    (can o w a ↔ can o v a)

variable {κ ν : Type}

/-- **The frame.** A cell that no operation of the run declared as written
is as it was. -/
theorem frame_runs (M : Cells σ κ ν) {g t w ds r w'}
    (h : Runs M.toModel g t w ds r w') :
    ∀ c, (∀ d ∈ ds, d.ran = true → ¬ M.writes d.op c) → w' c = w c := by
  induction h with
  | ret => intro c _; rfl
  | @ran o k w a ds r w' _ _ _ _ ih =>
    intro c hc
    have h₁ := ih c (fun d hd => hc d (List.mem_cons_of_mem _ hd))
    have h₂ := M.frame o a w c (hc ⟨o, a, true, w⟩ (List.mem_cons_self ..) rfl)
    exact h₁.trans h₂
  | refused _ _ ih =>
    intro c hc
    exact ih c (fun d hd => hc d (List.mem_cons_of_mem _ hd))

/-- **Nothing beyond the permit.** If the judge passes an operation only
when every cell it may write is held, a run changes no cell that is not
held, whatever the term. -/
theorem nothing_beyond (M : Cells σ κ ν) (held : κ → Prop)
    (judged : ∀ w o, M.may w o = true → ∀ c, M.writes o c → held c)
    {g t w ds r w'} (h : Runs M.toModel g t w ds r w') :
    ∀ c, ¬ held c → w' c = w c := by
  intro c hc
  apply frame_runs M h c
  intro d hd hran hw
  exact hc (judged _ _ (sound h d hd hran).2.1 c hw)

/-- Two operations may run together: neither writes what the other reads
or writes. It is decided from what they declare, before either answers. -/
def Apart (M : Cells σ κ ν) (o₁ o₂ : σ.Op) : Prop :=
  (∀ c, M.writes o₁ c → ¬ M.reads o₂ c ∧ ¬ M.writes o₂ c) ∧
  (∀ c, M.writes o₂ c → ¬ M.reads o₁ c ∧ ¬ M.writes o₁ c)

/-- An operation's answer and what it writes are the same before and after
an operation apart from it. -/
theorem apart_unseen (M : Cells σ κ ν) {o₁ o₂ : σ.Op} (h : Apart M o₁ o₂)
    (a₁ : σ.Ans) (w : κ → ν) :
    ∀ c, M.reads o₂ c ∨ M.writes o₂ c → M.apply o₁ a₁ w c = w c := by
  intro c hc
  apply M.frame
  intro hw
  have := h.1 c hw
  cases hc with
  | inl hr => exact this.1 hr
  | inr hw₂ => exact this.2 hw₂

/-- **Independent calls commute.** The world after both is the same in
either order: a batch of such calls may be run at the same time. -/
theorem commute (M : Cells σ κ ν) {o₁ o₂ : σ.Op} (h : Apart M o₁ o₂)
    (a₁ a₂ : σ.Ans) (w : κ → ν) :
    M.apply o₂ a₂ (M.apply o₁ a₁ w) = M.apply o₁ a₁ (M.apply o₂ a₂ w) := by
  have h' : Apart M o₂ o₁ := ⟨h.2, h.1⟩
  funext c
  by_cases h₁ : M.writes o₁ c
  · have n₂ : ¬ M.writes o₂ c := (h.1 c h₁).2
    rw [M.frame o₂ a₂ _ c n₂]
    exact (M.locally o₁ a₁ _ w (apart_unseen M h' a₂ w) c h₁).symm
  · rw [M.frame o₁ a₁ _ c h₁]
    by_cases h₂ : M.writes o₂ c
    · exact M.locally o₂ a₂ _ w (apart_unseen M h a₁ w) c h₂
    · rw [M.frame o₂ a₂ _ c h₂, M.frame o₂ a₂ _ c h₂, M.frame o₁ a₁ _ c h₁]

/-- And each may be answered after the other exactly as before it. -/
theorem can_commute (M : Cells σ κ ν) {o₁ o₂ : σ.Op} (h : Apart M o₁ o₂)
    (a₁ a₂ : σ.Ans) (w : κ → ν) :
    M.can o₂ (M.apply o₁ a₁ w) a₂ ↔ M.can o₂ w a₂ :=
  M.can_locally o₂ a₂ _ w (apart_unseen M h a₁ w)

/-- **The diamond, for two calls that both run.** If no operation changes
what the judge says of the other, two independent calls give the same
result and the same world in either order. -/
theorem swap_ran (M : Cells σ κ ν) {g : σ.Op → Bool} {o₁ o₂ : σ.Op}
    (h : Apart M o₁ o₂)
    (steady : ∀ o a w o', M.may (M.apply o a w) o' = M.may w o')
    {k : σ.Ans → σ.Ans → Term σ} {w a₁ a₂ ds r w'}
    (h₁ : g o₁ = true ∧ M.may w o₁ = true ∧ M.can o₁ w a₁)
    (h₂ : g o₂ = true ∧ M.may w o₂ = true ∧ M.can o₂ w a₂)
    (rest : Runs M.toModel g (k a₁ a₂) (M.apply o₂ a₂ (M.apply o₁ a₁ w)) ds r w') :
    Runs M.toModel g (.call o₁ fun x => .call o₂ fun y => k x y) w
        (⟨o₁, a₁, true, w⟩ :: ⟨o₂, a₂, true, M.apply o₁ a₁ w⟩ :: ds) r w' ∧
    Runs M.toModel g (.call o₂ fun y => .call o₁ fun x => k x y) w
        (⟨o₂, a₂, true, w⟩ :: ⟨o₁, a₁, true, M.apply o₂ a₂ w⟩ :: ds) r w' := by
  have h' : Apart M o₂ o₁ := ⟨h.2, h.1⟩
  constructor
  · exact .ran h₁.1 h₁.2.1 h₁.2.2
      (.ran h₂.1 (by rw [steady]; exact h₂.2.1) ((can_commute M h a₁ a₂ w).mpr h₂.2.2) rest)
  · exact .ran h₂.1 h₂.2.1 h₂.2.2
      (.ran h₁.1 (by rw [steady]; exact h₁.2.1) ((can_commute M h' a₂ a₁ w).mpr h₁.2.2)
        (by rw [← commute M h a₁ a₂ w]; exact rest))

/-! ## 3. `change`: compare-and-swap over any store -/

/-- One write: the cell, the value it must hold now, the value it gets.
An absent file is a value like any other. -/
structure Write (κ ν : Type) where
  cell : κ
  pre : ν
  post : ν

variable [DecidableEq κ]

def put (w : κ → ν) (x : Write κ ν) : κ → ν :=
  fun c => if c = x.cell then x.post else w c

/-- No cell is named twice. -/
def Distinct : List κ → Prop
  | [] => True
  | c :: cs => c ∉ cs ∧ Distinct cs

/-- The decision, made once and before any write: every cell is held,
every preimage is what stands there now, no cell is named twice. -/
def Admits (held : κ → Prop) (w : κ → ν) (xs : List (Write κ ν)) : Prop :=
  (∀ x ∈ xs, held x.cell ∧ w x.cell = x.pre) ∧ Distinct (xs.map (·.cell))

/-- A change: admitted, and then the world is the old one with every write. -/
def Changes (held : κ → Prop) (w : κ → ν) (xs : List (Write κ ν)) (w' : κ → ν) : Prop :=
  Admits held w xs ∧ w' = xs.foldl put w

theorem foldl_put_other (c : κ) :
    ∀ (xs : List (Write κ ν)) (w : κ → ν), (∀ x ∈ xs, x.cell ≠ c) → xs.foldl put w c = w c := by
  intro xs
  induction xs with
  | nil => intro w _; rfl
  | cons y ys ih =>
    intro w h
    simp only [List.foldl]
    rw [ih _ (fun x hx => h x (List.mem_cons_of_mem _ hx))]
    have : c ≠ y.cell := fun e => h y (List.mem_cons_self ..) e.symm
    simp [put, this]

theorem foldl_put_mem :
    ∀ (xs : List (Write κ ν)) (w : κ → ν), Distinct (xs.map (·.cell)) →
      ∀ x ∈ xs, xs.foldl put w x.cell = x.post := by
  intro xs
  induction xs with
  | nil => intro w _ x hx; cases hx
  | cons y ys ih =>
    intro w hd x hx
    simp only [List.map, Distinct] at hd
    simp only [List.foldl]
    cases hx with
    | head =>
      rw [foldl_put_other]
      · simp [put]
      · intro z hz e
        exact hd.1 (e ▸ List.mem_map_of_mem hz)
    | tail _ hx => exact ih _ hd.2 x hx

/-- **Compare and swap.** A change that happened found every preimage. -/
theorem change_cas {held : κ → Prop} {w w' : κ → ν} {xs} (h : Changes held w xs w') :
    ∀ x ∈ xs, w x.cell = x.pre := fun x hx => (h.1.1 x hx).2

/-- **Exact.** Every named cell holds its new value. -/
theorem change_exact {held : κ → Prop} {w w' : κ → ν} {xs} (h : Changes held w xs w') :
    ∀ x ∈ xs, w' x.cell = x.post := by
  intro x hx; rw [h.2]; exact foldl_put_mem xs w h.1.2 x hx

/-- **Frame.** No other cell moves. -/
theorem change_frame {held : κ → Prop} {w w' : κ → ν} {xs} (h : Changes held w xs w') :
    ∀ c, (∀ x ∈ xs, x.cell ≠ c) → w' c = w c := by
  intro c hc; rw [h.2]; exact foldl_put_other c xs w hc

/-- **Sound.** No cell that is not held moves. -/
theorem change_sound {held : κ → Prop} {w w' : κ → ν} {xs} (h : Changes held w xs w') :
    ∀ c, ¬ held c → w' c = w c := by
  intro c hc
  apply change_frame h
  intro x hx e
  exact hc (e ▸ (h.1.1 x hx).1)

/-- **A function of the call.** The world after a change is fixed by the
world before and the call: it is known before it is made. -/
theorem change_determined {held : κ → Prop} {w w₁ w₂ : κ → ν} {xs}
    (h₁ : Changes held w xs w₁) (h₂ : Changes held w xs w₂) : w₁ = w₂ := by
  rw [h₁.2, h₂.2]

/-- **Complete for the permit.** Every world that differs from this one
in finitely many held cells is reached by one change. With the laws above:
what `change` reaches is exactly what the permit holds. -/
theorem change_complete (held : κ → Prop) (w w' : κ → ν) (cs : List κ)
    (apart : Distinct cs) (hheld : ∀ c ∈ cs, held c) (only : ∀ c, c ∉ cs → w' c = w c) :
    ∃ xs, Changes held w xs w' := by
  refine ⟨cs.map (fun c => ⟨c, w c, w' c⟩), ⟨?_, ?_⟩, ?_⟩
  · intro x hx
    have ⟨c, hc, e⟩ := List.mem_map.mp hx
    subst e
    exact ⟨hheld c hc, rfl⟩
  · simpa [List.map_map, Function.comp_def] using apart
  · funext c
    by_cases hc : c ∈ cs
    · have hm : (⟨c, w c, w' c⟩ : Write κ ν) ∈ cs.map (fun c => ⟨c, w c, w' c⟩) :=
        List.mem_map_of_mem hc
      have hd : Distinct ((cs.map (fun c => (⟨c, w c, w' c⟩ : Write κ ν))).map (·.cell)) := by
        simpa [List.map_map, Function.comp_def] using apart
      exact (foldl_put_mem _ w hd _ hm).symm
    · rw [foldl_put_other c]
      · exact only c hc
      · intro x hx e
        have ⟨c', hc', e'⟩ := List.mem_map.mp hx
        subst e'
        exact hc (e ▸ hc')

omit [DecidableEq κ] in
/-- **A store without an atomic commit owes a prefix.** Every prefix of an
admitted change is an admitted change. So where the writes are made one
after the other and the work is cut off, the world is one that the permit
holds and that a smaller call would have made; each cell is its old or its
new value and no third. A store with an atomic commit owes the whole. -/
theorem prefix_admitted {held : κ → Prop} {w : κ → ν} {xs : List (Write κ ν)}
    (h : Admits held w xs) (n : Nat) : Admits held w (xs.take n) := by
  refine ⟨fun x hx => h.1 x (List.mem_of_mem_take hx), ?_⟩
  have hd := h.2
  clear h
  induction xs generalizing n with
  | nil => simpa using hd
  | cons y ys ih =>
    cases n with
    | zero => simp [Distinct]
    | succ n =>
      simp only [List.take, List.map, Distinct] at hd ⊢
      refine ⟨fun hm => hd.1 ?_, ih n hd.2⟩
      have ⟨z, hz, e⟩ := List.mem_map.mp hm
      exact e ▸ List.mem_map_of_mem (List.mem_of_mem_take hz)

/-! ## 4. What a process breaks -/

/-- A process is any relation between worlds. The sandbox is this premise:
it changes no cell outside its box. -/
def Boxed (box : κ → Prop) (run : (κ → ν) → (κ → ν) → Prop) : Prop :=
  ∀ w w', run w w' → ∀ c, ¬ box c → w' c = w c

omit [DecidableEq κ] in
/-- **Under the premise a process is sound.** -/
theorem exec_sound {box held : κ → Prop} {run : (κ → ν) → (κ → ν) → Prop}
    (hb : Boxed box run) (within : ∀ c, box c → held c) {w w'} (h : run w w') :
    ∀ c, ¬ held c → w' c = w c := fun c hc => hb w w' h c (fun hbox => hc (within c hbox))

/-- **A process adds no reach.** Whatever a boxed process did, one change
would have done it: it brings computing, and no authority. -/
theorem exec_is_some_change {box held : κ → Prop} {run : (κ → ν) → (κ → ν) → Prop}
    (hb : Boxed box run) (cs : List κ) (apart : Distinct cs)
    (boxed : ∀ c, box c → c ∈ cs) (within : ∀ c ∈ cs, held c) {w w'} (h : run w w') :
    ∃ xs, Changes held w xs w' :=
  change_complete held w w' cs apart within
    (fun c hc => hb w w' h c (fun hbox => hc (boxed c hbox)))

/-- A process is opaque when one start can end in two worlds. -/
def Opaque (run : (κ → ν) → (κ → ν) → Prop) : Prop :=
  ∃ w w₁ w₂, run w w₁ ∧ run w w₂ ∧ w₁ ≠ w₂

/-- **What it breaks.** No call decided beforehand is an opaque process:
which change it will be is not known until it has ended. So a process has
no preimage to compare, and its word about a file is no witness. -/
theorem opaque_is_no_change {held : κ → Prop} {run : (κ → ν) → (κ → ν) → Prop}
    (h : Opaque run) : ¬ ∃ xs, ∀ w w', run w w' → Changes held w xs w' := by
  intro ⟨xs, hx⟩
  have ⟨w, w₁, w₂, r₁, r₂, ne⟩ := h
  exact ne (change_determined (hx w w₁ r₁) (hx w w₂ r₂))

/-! ## 5. Knowledge: when a tool is not definable -/

omit [DecidableEq κ] in
/-- **What no term can tell.** Take any relation between worlds that every
operation keeps, under which the judge says the same and the world may
answer the same. Then a term run in two related worlds can be answered
alike, line for line, and ends with the same result. So a tool whose
answer differs between two related worlds is definable by no term over
this signature, however long: the signature lacks an observation. -/
theorem cannot_tell {m : Model σ W} {g : σ.Op → Bool} (R : W → W → Prop)
    (judge : ∀ w v o, R w v → m.may w o = m.may v o)
    (answer : ∀ w v o a, R w v → m.can o w a → m.can o v a)
    (keep : ∀ w v o a, R w v → R (m.apply o a w) (m.apply o a v))
    {t w ds r w'} (h : Runs m g t w ds r w') :
    ∀ v, R w v → ∃ ds' v', Runs m g t v ds' r v' ∧
      ds'.map Did.said = ds.map Did.said ∧ R w' v' := by
  induction h with
  | ret a w => intro v hv; exact ⟨[], v, .ret a v, rfl, hv⟩
  | @ran o k w a ds r w' hg hm hc _ ih =>
    intro v hv
    have ⟨ds', v', hr, hs, hR⟩ := ih _ (keep w v o a hv)
    refine ⟨_, v', .ran hg (by rw [← judge w v o hv]; exact hm) (answer w v o a hv hc) hr, ?_, hR⟩
    simp [Did.said, hs]
  | @refused o k w ds r w' hno _ ih =>
    intro v hv
    have ⟨ds', v', hr, hs, hR⟩ := ih v hv
    refine ⟨_, v', .refused (by rw [← judge w v o hv]; exact hno) hr, ?_, hR⟩
    simp [Did.said, hs]

/-! ## 6. Surface: a tool is a definition -/

/-- A surface: other names, each defined by a term of the core, each
declaring what it may ask for. A tool, a `kb` verb, a rule's shorthand and
any later convenience are surfaces. -/
structure Surface (σ : Sig) where
  Name : Type
  means : Name → Term σ
  declares : Name → σ.Op → Prop

/-- A term over the surface is a term of the core. The surface has no
driver and no meaning of its own. -/
def expand (S : Surface σ) : Term ⟨S.Name, σ.Ans⟩ → Term σ
  | .ret a => .ret a
  | .call s k => (S.means s).bind (fun a => expand S (k a))

/-- **Elaboration keeps the judgement.** If each tool's definition stays
within what the tool declares, a term over tools that stays within a set
of tools expands to a term within what those tools declare. So the plan a
person is shown in the words of tools is a true bound on the operations. -/
theorem expand_within (S : Surface σ) (honest : ∀ s, Within (S.declares s) (S.means s))
    (q : S.Name → Prop) :
    ∀ t : Term ⟨S.Name, σ.Ans⟩, Within (σ := ⟨S.Name, σ.Ans⟩) q t →
      Within (fun o => ∃ s, q s ∧ S.declares s o) (expand S t) := by
  intro t
  induction t with
  | ret a => intro _; trivial
  | call s k ih =>
    intro h
    simp only [expand]
    apply within_bind
    · intro a; exact ih a (h.2 a)
    · exact within_mono (fun o ho => ⟨s, h.1, ho⟩) _ (honest s)

/-- **A surface adds no law.** Whatever tools are defined, every operation
that runs for them was passed by the scope and the judge in the world it
ran in. It is `sound` and nothing else: a new tool needs a definition, and
no theorem. -/
theorem surface_sound (S : Surface σ) {m : Model σ W} {g}
    {t : Term ⟨S.Name, σ.Ans⟩} {w ds r w'} (h : Runs m g (expand S t) w ds r w') :
    ∀ d ∈ ds, d.ran = true → g d.op = true ∧ m.may d.before d.op = true :=
  fun d hd hr => ⟨(sound h d hd hr).1, (sound h d hd hr).2.1⟩

/-! ## Instances

Ground cases, so that a definition cannot change while every law still
checks. -/

/-- A world of numbers: the operation `true` is passed, `false` is not;
the world answers its own value and then counts one up. -/
def toy : Model ⟨Bool, Nat⟩ Nat :=
  ⟨fun _ o => o, fun _ w a => a = w, fun _ _ w => w + 1, fun _ => 0⟩

example : Runs toy (fun _ => true) (.call true fun a => .call false fun b => .ret (a + b)) 5
    [⟨true, 5, true, 5⟩, ⟨false, 0, false, 6⟩] 5 6 :=
  .ran rfl rfl rfl (.refused rfl (.ret _ _))

example : ¬ Runs toy (fun _ => true) (.call false fun a => .ret a) 5 [⟨false, 5, true, 5⟩] 5 6 := by
  intro h; cases h with
  | ran _ hm _ _ => cases hm

example : resume toy (.call true fun a => .call false fun b => .ret (a + b)) 5 [(5, true)]
    = (.call false fun b => .ret (5 + b), 6) := rfl

example : resume toy (.call false fun a => .ret a) 5 [(0, false)] = (.ret 0, 5) := rfl

/-- A box of one cell: a process that leaves the other cell alone. -/
example : Boxed (fun c : Bool => c = true) (fun (w w' : Bool → Nat) => w' false = w false) := by
  intro w w' h c hc
  cases c with
  | false => exact h
  | true => exact absurd rfl hc

example : Within (fun o => o = true) (.call true fun a => .ret a : Term ⟨Bool, Nat⟩) :=
  ⟨rfl, fun _ => trivial⟩

example : ¬ Within (fun o => o = true)
    (.call true fun _ => .call false fun a => .ret a : Term ⟨Bool, Nat⟩) := by
  intro h; exact Bool.noConfusion (h.2 0).1

example : Costs (fun _ => 1) (.call true fun _ => .call false fun a => .ret a : Term ⟨Bool, Nat⟩) 2 :=
  ⟨by decide, fun _ => ⟨by decide, fun _ => trivial⟩⟩

example : ¬ Costs (fun _ => 1)
    (.call true fun _ => .call false fun a => .ret a : Term ⟨Bool, Nat⟩) 1 := by
  intro h; exact absurd (h.2 0).1 (by decide)

example : Changes (fun _ => True) (fun _ : Bool => (0 : Nat)) [⟨true, 0, 7⟩]
    (fun c => if c = true then 7 else 0) := by
  refine ⟨⟨?_, ?_⟩, rfl⟩
  · intro x hx; simp at hx; subst hx; exact ⟨trivial, rfl⟩
  · simp [Distinct]

/-- A preimage that does not stand there. -/
example : ¬ ∃ w', Changes (fun _ => True) (fun _ : Bool => (0 : Nat)) [⟨true, 1, 7⟩] w' := by
  intro ⟨w', h⟩
  have := change_cas h ⟨true, 1, 7⟩ (List.mem_cons_self ..)
  simp at this

/-- A cell that is not held. -/
example : ¬ ∃ w', Changes (fun c : Bool => c = false) (fun _ => (0 : Nat)) [⟨true, 0, 7⟩] w' := by
  intro ⟨w', h⟩
  have := (h.1.1 ⟨true, 0, 7⟩ (List.mem_cons_self ..)).1
  simp at this

/-- A cell named twice. -/
example : ¬ ∃ w', Changes (fun _ => True) (fun _ : Bool => (0 : Nat))
    [⟨true, 0, 7⟩, ⟨true, 0, 8⟩] w' := by
  intro ⟨w', h⟩
  have := h.1.2
  simp [Distinct] at this

end Calculus.Term
