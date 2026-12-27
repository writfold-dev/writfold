/-!
# The harness calculus
(docs/rfcs/2026-12-26-harness-calculus.md)

This file checks alone, with Lean's core and nothing else:
`lean Term.lean`. Nothing here is linked to shipped Rust yet; the RFC says
which kernel each part becomes.

What it is. An agent does its work by asking for operations. A *term* is
a finite tree of such requests, each continued by a function of what it
is shown of the answer. One *driver* runs a term: it asks one judge about
each request, performs what passes, answers a refusal otherwise, and
writes what happened. The laws below are proved once for every term over
every signature of operations that meets the stated conditions.

Sections:
1. Terms and the driver: progress, soundness of the trace, composition
   (no laundering), the plan shown beforehand (a bound, or the exact
   list), fuel, replay and resume.
2. A world of cells: the frame, what a verdict reads, and when calls may
   run together.
3. `change`: compare-and-swap over any store, complete for what a permit
   holds; what a store without an atomic commit owes (a prefix); a move
   is two cells and loses its bytes in no prefix; a change that carries a
   rule (append, the next ordinal, a splice), of which a change with
   values is the constant case.
4. What a process breaks, as a premise.
5. Knowledge: when a tool is *not* definable, with a ground case.
6. A tool: a function `next` of what it was shown, the machine that
   drives it, and the bound it stays within. There is no other notion of
   a tool.
7. Why "the journal of some term" says too little, and what a valid
   journal does carry.
8. Views: what a digest from a command renews.
9. A store of cells with `look` and `change`: the conditions of section 2
   can be met; a tool that reads and writes finitely many cells is
   defined by looks and one change; a run depends on the cells it touched
   and no others, so no term decides a question about all cells of a
   store that has more than a run touches.

10. Beside others: a run with steps of its surroundings (a rely), which
   may be cut off; every law again with the rely it needs; the machine
   beside others; a pool of agents, of which each sees the others as its
   surroundings.

What the Lean does not say, and the RFC does:
- The judge and the performer act in one rule here, in one world. The
  machine that runs has a state between a pass and a start; that the
  verdict fed to it is the judge's for the state it starts in is the
  stamp (JudgeStamp.tla), a hypothesis of the link theorem and not a
  consequence of `sound`.
- In sections 1 to 9 nobody else writes between two lines of a run.
  Section 10 says what holds when somebody does. A change of several
  files written one after the other beside another writer is in
  ChangeCrash.tla.
- The judge has two words here. Its third, ask, is the driver putting an
  `ask` in front of the operation and judging again; the laws of a yes
  are in Authority.lean and JudgeStamp.tla.
- A line has run or was refused. The third fate, not known (the host
  stopped after a start), is not here.

Open: grades as an ordered monoid in general (sets and fuel are proved,
each by itself); the verbs on what was started (wait, stop, tell) and
what interleaves there; journals of independent calls in any order
(`commute_all` is about worlds, `swap_ran` about two calls; the statement
for n is in the RFC); the diamond beside others; that complete coverage
is not definable beside another writer (the run is in section 10, the
lemma is not).

`some_term_iff_valid` and `commute_all` are the referee's, from the review
of the first draft.
-/
namespace Calculus.Term

/-! ## 1. Terms and the driver -/

/-- A signature: the operations a term may ask for, and what answers one. -/
structure Sig where
  Op : Type
  /-- What the world answers: all of it, the part nobody is shown too. -/
  Ans : Type
  /-- What a client is shown of an answer. -/
  Obs : Type

/-- A term: it is done, or it asks for one operation and goes on with the
answer. A term is finite; the model's loop is a sequence of terms. -/
inductive Term (σ : Sig) where
  | ret (r : σ.Obs)
  | call (o : σ.Op) (k : σ.Obs → Term σ)

variable {σ : Sig} {W : Type}

/-- One term, then another that reads its result. -/
def Term.bind : Term σ → (σ.Obs → Term σ) → Term σ
  | .ret a, f => f a
  | .call o k, f => .call o (fun a => (k a).bind f)

/-- What a harness supplies for a signature. `may` is the one judge, and
it reads the world: answers given, rules, what was seen are state. `can`
is what the world may answer (a process, a page, a person answer as they
please); `apply` is the world after that answer. The answer fixes the
effect, and `shows` is the part of it the client learns: of a process
that is its output and what the host observed, not all it did. `no`
answers a refusal, and `note` is what a refusal leaves in the judge's own
books (a count of repeats). -/
structure Model (σ : Sig) (W : Type) where
  may : W → σ.Op → Bool
  can : σ.Op → W → σ.Ans → Prop
  apply : σ.Op → σ.Ans → W → W
  shows : σ.Op → σ.Ans → σ.Obs
  no : σ.Op → σ.Obs
  note : σ.Op → W → W

/-- One line of the journal: the operation, what was shown of its answer,
whether it ran, and the world it was judged and run in. The line holds
what was shown and not the answer: a journal cannot rebuild the world. -/
structure Did (σ : Sig) (W : Type) where
  op : σ.Op
  shown : σ.Obs
  ran : Bool
  before : W

/-- What a journal keeps of a line for a replay: what was shown, and
whether the operation ran. -/
def Did.said (d : Did σ W) : σ.Obs × Bool := (d.shown, d.ran)

/-- The driver. `g` is the scope the term runs in: a child's narrower
authority, the bound a person approved for a script. An operation runs
only when the scope and the judge both pass it, in the world it runs in;
a refused one is not performed, is answered `no`, and leaves only the
judge's note. -/
inductive Runs (m : Model σ W) (g : σ.Op → Bool) :
    Term σ → W → List (Did σ W) → σ.Obs → W → Prop
  | ret (a : σ.Obs) (w : W) : Runs m g (.ret a) w [] a w
  | ran {o k w a ds r w'} : g o = true → m.may w o = true → m.can o w a →
      Runs m g (k (m.shows o a)) (m.apply o a w) ds r w' →
      Runs m g (.call o k) w (⟨o, m.shows o a, true, w⟩ :: ds) r w'
  | refused {o k w ds r w'} : (g o && m.may w o) = false →
      Runs m g (k (m.no o)) (m.note o w) ds r w' →
      Runs m g (.call o k) w (⟨o, m.no o, false, w⟩ :: ds) r w'

/-- **Progress.** Where the world always answers, every term runs to its end
from every world: no call is left unanswered, and a refusal is an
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
      have ⟨ds, r, w', hr⟩ := ih (m.shows o a) (m.apply o a w)
      have hh := Bool.and_eq_true_iff.mp h
      exact ⟨_, r, w', .ran hh.1 hh.2 ha hr⟩
    · have ⟨ds, r, w', hr⟩ := ih (m.no o) (m.note o w)
      exact ⟨_, r, w', .refused (Bool.eq_false_iff.mpr h) hr⟩

/-- **Soundness of the trace.** Whatever the term, every operation that
ran was passed by the scope and by the judge in the world it ran in, and
what was shown is of an answer the world gave. No typing of the term is
assumed: the driver is a monitor. -/
theorem sound {m : Model σ W} {g t w ds r w'} (h : Runs m g t w ds r w') :
    ∀ d ∈ ds, d.ran = true →
      g d.op = true ∧ m.may d.before d.op = true ∧
        ∃ a, m.can d.op d.before a ∧ d.shown = m.shows d.op a := by
  induction h with
  | ret => intro d hd; cases hd
  | ran hg hm hc _ ih =>
    intro d hd hr
    cases hd with
    | head => exact ⟨hg, hm, _, hc, rfl⟩
    | tail _ hd => exact ih d hd hr
  | refused _ _ ih =>
    intro d hd hr
    cases hd with
    | head => cases hr
    | tail _ hd => exact ih d hd hr

/-- A refused operation is answered `no`, and was in fact not passed. -/
theorem refused_says_no {m : Model σ W} {g t w ds r w'} (h : Runs m g t w ds r w') :
    ∀ d ∈ ds, d.ran = false →
      d.shown = m.no d.op ∧ (g d.op && m.may d.before d.op) = false := by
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
theorem runs_bind {m : Model σ W} {g : σ.Op → Bool} (f : σ.Obs → Term σ) :
    ∀ (t : Term σ) (w : W) (ds : List (Did σ W)) (r : σ.Obs) (w' : W),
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
theorem bind_runs {m : Model σ W} {g : σ.Op → Bool} {f : σ.Obs → Term σ}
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

/-- Weakening a bound preserves every term within it. -/
theorem within_mono {p q : σ.Op → Prop} (hpq : ∀ o, p o → q o) :
    ∀ t : Term σ, Within p t → Within q t := by
  intro t
  induction t with
  | ret a => intro _; trivial
  | call o k ih => intro h; exact ⟨hpq o h.1, fun a => ih a (h.2 a)⟩

/-- The judgement is kept by composition. -/
theorem within_bind {p : σ.Op → Prop} {f : σ.Obs → Term σ} (hf : ∀ a, Within p (f a)) :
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
  | ret (a : σ.Obs) : Plan (.ret a) []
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

/-- Read a journal against a term: the term that is left. It asks neither
the judge nor the world, and it performs nothing: the journal says what
was shown and whether it ran. -/
def resume : Term σ → List (σ.Obs × Bool) → Term σ
  | t, [] => t
  | .ret a, _ :: _ => .ret a
  | .call _ k, j :: js => resume (k j.1) js

/-- An empty history leaves the entire term to run. -/
theorem resume_nil (t : Term σ) : resume t [] = t := by
  cases t <;> rfl

/-- **Resume.** After any prefix of a run's journal, what is left is a
term whose run is the rest of the journal and nothing more: no operation
of the prefix is asked for a second time, and none is skipped. The world
it goes on in is the world as it then is: a journal does not hold it. -/
theorem resume_runs {m : Model σ W} {g : σ.Op → Bool} :
    ∀ (ds₁ : List (Did σ W)) {t w ds₂ r w'}, Runs m g t w (ds₁ ++ ds₂) r w' →
      ∃ w₁, Runs m g (resume t (ds₁.map Did.said)) w₁ ds₂ r w' := by
  intro ds₁
  induction ds₁ with
  | nil => intro t w ds₂ r w' h; exact ⟨w, by simpa [resume_nil] using h⟩
  | cons d ds₁ ih =>
    intro t w ds₂ r w' h
    cases h with
    | ran _ _ _ hrest => simpa [resume, Did.said] using ih hrest
    | refused _ hrest => simpa [resume, Did.said] using ih hrest

/-- A run whose journal is empty asked for nothing. -/
theorem runs_nil {m : Model σ W} {g t w r w'} (h : Runs m g t w [] r w') :
    t = .ret r ∧ w' = w := by
  cases h; exact ⟨rfl, rfl⟩

/-- **Determined by what was shown.** Two runs of one term that were shown
alike end with the same result. The world is not determined by it: what
an answer did beyond what it showed is not in the journal. -/
theorem shown_determines {m : Model σ W} {g : σ.Op → Bool} {t w v ds ds' r r' w₁ w₂}
    (h : Runs m g t w ds r w₁) (h' : Runs m g t v ds' r' w₂)
    (same : ds.map Did.said = ds'.map Did.said) : r = r' := by
  have ⟨_, e⟩ := resume_runs (m := m) (g := g) ds (t := t) (w := w) (ds₂ := []) (r := r)
    (w' := w₁) (by simpa using h)
  have ⟨_, e'⟩ := resume_runs (m := m) (g := g) ds' (t := t) (w := v) (ds₂ := []) (r := r')
    (w' := w₂) (by simpa using h')
  rw [← same] at e'
  have ht := (runs_nil e).1
  have ht' := (runs_nil e').1
  rw [ht] at ht'
  cases ht'
  rfl

/-! ## 2. A world of cells -/

/-- A signature over a world of cells, with what each operation may read
and may write, and the two conditions its performer owes. `frame`: it
changes no cell it did not declare. `locally`: what it writes depends
only on what it declared. For a process the declared cells are its box,
and `frame` is the sandbox: a premise, tested and not proved. What the
judge reads is cells too: `asks` are the cells a verdict on the operation
depends on (statements, a ledger, an allowance), and `marks` the cells a
refusal of it may write. -/
structure Cells (σ : Sig) (κ ν : Type) extends Model σ (κ → ν) where
  reads : σ.Op → κ → Prop
  writes : σ.Op → κ → Prop
  asks : σ.Op → κ → Prop
  marks : σ.Op → κ → Prop
  frame : ∀ o a w c, ¬ writes o c → apply o a w c = w c
  locally : ∀ o a w v, (∀ c, reads o c ∨ writes o c → w c = v c) →
    ∀ c, writes o c → apply o a w c = apply o a v c
  can_locally : ∀ o a w v, (∀ c, reads o c ∨ writes o c → w c = v c) →
    (can o w a ↔ can o v a)
  may_locally : ∀ o w v, (∀ c, asks o c → w c = v c) → may w o = may v o
  note_frame : ∀ o w c, ¬ marks o c → note o w c = w c
  note_locally : ∀ o w v, (∀ c, marks o c → w c = v c) →
    ∀ c, marks o c → note o w c = note o v c

variable {κ ν : Type}

/-- **The frame.** A cell that no operation of the run declared as written,
and no refusal as marked, is as it was. -/
theorem frame_runs (M : Cells σ κ ν) {g t w ds r w'}
    (h : Runs M.toModel g t w ds r w') :
    ∀ c, (∀ d ∈ ds, d.ran = true → ¬ M.writes d.op c) →
      (∀ d ∈ ds, d.ran = false → ¬ M.marks d.op c) → w' c = w c := by
  induction h with
  | ret => intro c _ _; rfl
  | @ran o k w a ds r w' _ _ _ _ ih =>
    intro c hc hn
    have h₁ := ih c (fun d hd => hc d (List.mem_cons_of_mem _ hd))
      (fun d hd => hn d (List.mem_cons_of_mem _ hd))
    have h₂ := M.frame o a w c (hc ⟨o, M.shows o a, true, w⟩ (List.mem_cons_self ..) rfl)
    exact h₁.trans h₂
  | @refused o k w ds r w' _ _ ih =>
    intro c hc hn
    have h₁ := ih c (fun d hd => hc d (List.mem_cons_of_mem _ hd))
      (fun d hd => hn d (List.mem_cons_of_mem _ hd))
    have h₂ := M.note_frame o w c (hn ⟨o, M.no o, false, w⟩ (List.mem_cons_self ..) rfl)
    exact h₁.trans h₂

/-- **Nothing beyond the permit.** If the judge passes an operation only
when every cell it may write is held, a run changes no cell that is not
held, whatever the term; the judge's own books apart. -/
theorem nothing_beyond (M : Cells σ κ ν) (held : κ → Prop)
    (judged : ∀ w o, M.may w o = true → ∀ c, M.writes o c → held c)
    {g t w ds r w'} (h : Runs M.toModel g t w ds r w') :
    ∀ c, ¬ held c → (∀ o, ¬ M.marks o c) → w' c = w c := by
  intro c hc hm
  apply frame_runs M h c
  · intro d hd hran hw
    exact hc (judged _ _ (sound h d hd hran).2.1 c hw)
  · intro d _ _
    exact hm d.op

/-- A cell an operation declares in any way. -/
def Touches (M : Cells σ κ ν) (o : σ.Op) (c : κ) : Prop :=
  M.reads o c ∨ M.writes o c ∨ M.asks o c ∨ M.marks o c

/-- **A run depends on the cells it touched, and on no others.** From a
world that agrees with this one on every cell that a line of the run
declared, the same term is shown the same, line by line, and ends with
the same result. So what a term says about a cell it did not look at is
not knowledge of that cell. -/
theorem footprint (M : Cells σ κ ν) {g t w ds r w'} (h : Runs M.toModel g t w ds r w') :
    ∀ v : κ → ν, (∀ d ∈ ds, ∀ c, Touches M d.op c → v c = w c) →
      ∃ ds' v', Runs M.toModel g t v ds' r v' ∧ ds'.map Did.said = ds.map Did.said := by
  induction h with
  | ret a w => intro v _; exact ⟨[], v, .ret a v, rfl⟩
  | @ran o k w a ds r w' hg hm hc _ ih =>
    intro v agree
    have here : ∀ c, Touches M o c → v c = w c :=
      fun c hc => agree ⟨o, M.shows o a, true, w⟩ (List.mem_cons_self ..) c hc
    have rw_ : ∀ c, M.reads o c ∨ M.writes o c → v c = w c :=
      fun c hc => here c (hc.elim Or.inl (fun x => Or.inr (Or.inl x)))
    have hm' : M.may v o = true :=
      (M.may_locally o v w (fun c hc => here c (Or.inr (Or.inr (Or.inl hc))))).trans hm
    have hc' : M.can o v a := (M.can_locally o a v w rw_).mpr hc
    have next : ∀ d ∈ ds, ∀ c, Touches M d.op c → M.apply o a v c = M.apply o a w c := by
      intro d hd c hcd
      cases Classical.em (M.writes o c) with
      | inl hw => exact M.locally o a v w rw_ c hw
      | inr hw =>
        rw [M.frame o a v c hw, M.frame o a w c hw]
        exact agree d (List.mem_cons_of_mem _ hd) c hcd
    have ⟨ds', v', hr, e⟩ := ih (M.apply o a v) next
    exact ⟨⟨o, M.shows o a, true, v⟩ :: ds', v', .ran hg hm' hc' hr,
      congrArg (List.cons (M.shows o a, true)) e⟩
  | @refused o k w ds r w' hno _ ih =>
    intro v agree
    have here : ∀ c, Touches M o c → v c = w c :=
      fun c hc => agree ⟨o, M.no o, false, w⟩ (List.mem_cons_self ..) c hc
    have hm' : M.may v o = M.may w o :=
      M.may_locally o v w (fun c hc => here c (Or.inr (Or.inr (Or.inl hc))))
    have next : ∀ d ∈ ds, ∀ c, Touches M d.op c → M.note o v c = M.note o w c := by
      intro d hd c hcd
      cases Classical.em (M.marks o c) with
      | inl hk =>
        exact M.note_locally o v w (fun c hc => here c (Or.inr (Or.inr (Or.inr hc)))) c hk
      | inr hk =>
        rw [M.note_frame o v c hk, M.note_frame o w c hk]
        exact agree d (List.mem_cons_of_mem _ hd) c hcd
    have ⟨ds', v', hr, e⟩ := ih (M.note o v) next
    exact ⟨⟨o, M.no o, false, v⟩ :: ds', v', .refused (by rw [hm']; exact hno) hr,
      congrArg (List.cons (M.no o, false)) e⟩

/-- Two operations are apart: neither writes what the other reads or
writes, nor what the verdict on the other reads. It is decided from what
they declare, before either answers. -/
def Apart (M : Cells σ κ ν) (o₁ o₂ : σ.Op) : Prop :=
  (∀ c, M.writes o₁ c → ¬ M.reads o₂ c ∧ ¬ M.writes o₂ c ∧ ¬ M.asks o₂ c) ∧
  (∀ c, M.writes o₂ c → ¬ M.reads o₁ c ∧ ¬ M.writes o₁ c ∧ ¬ M.asks o₁ c)

/-- Separation checks interference in both directions. -/
theorem apart_symm (M : Cells σ κ ν) {a b : σ.Op} (h : Apart M a b) : Apart M b a := ⟨h.2, h.1⟩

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
  | inr hw₂ => exact this.2.1 hw₂

/-- **Independent calls commute.** The world after both is the same in
either order. -/
theorem commute (M : Cells σ κ ν) {o₁ o₂ : σ.Op} (h : Apart M o₁ o₂)
    (a₁ a₂ : σ.Ans) (w : κ → ν) :
    M.apply o₂ a₂ (M.apply o₁ a₁ w) = M.apply o₁ a₁ (M.apply o₂ a₂ w) := by
  have h' : Apart M o₂ o₁ := apart_symm M h
  funext c
  by_cases h₁ : M.writes o₁ c
  · have n₂ : ¬ M.writes o₂ c := (h.1 c h₁).2.1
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

/-- And the verdict on each is the same after the other as before it. -/
theorem may_commute (M : Cells σ κ ν) {o₁ o₂ : σ.Op} (h : Apart M o₁ o₂)
    (a₁ : σ.Ans) (w : κ → ν) : M.may (M.apply o₁ a₁ w) o₂ = M.may w o₂ :=
  M.may_locally o₂ _ w (fun c hc => M.frame o₁ a₁ w c (fun hw => (h.1 c hw).2.2 hc))

/-- What running two calls in either order needs: the two effects commute,
each may be answered after the other as before it, and neither moves the
verdict on the other from a pass to a no. `Apart` is one sufficient case,
decided from declared cells. A ledger is cells too, one for each thing a
line is about: two looks at two files write two of them and are apart; a
rule that reads a line, or the absence of one, makes that cell one the
verdict asks. A verdict may be moved from a no to a pass (a look gives
what a later call needed); that is why the two last conditions go one
way. -/
structure Indep (M : Cells σ κ ν) (o₁ o₂ : σ.Op) : Prop where
  world : ∀ a₁ a₂ w, M.apply o₂ a₂ (M.apply o₁ a₁ w) = M.apply o₁ a₁ (M.apply o₂ a₂ w)
  can₁ : ∀ a₁ a₂ w, M.can o₂ (M.apply o₁ a₁ w) a₂ ↔ M.can o₂ w a₂
  can₂ : ∀ a₁ a₂ w, M.can o₁ (M.apply o₂ a₂ w) a₁ ↔ M.can o₁ w a₁
  may₁ : ∀ a₁ w, M.may w o₂ = true → M.may (M.apply o₁ a₁ w) o₂ = true
  may₂ : ∀ a₂ w, M.may w o₁ = true → M.may (M.apply o₂ a₂ w) o₁ = true

/-- Separated operations preserve each other’s answers and verdicts and commute. -/
theorem apart_indep (M : Cells σ κ ν) {o₁ o₂ : σ.Op} (h : Apart M o₁ o₂) : Indep M o₁ o₂ :=
  have h' : Apart M o₂ o₁ := apart_symm M h
  ⟨fun a₁ a₂ w => commute M h a₁ a₂ w, fun a₁ a₂ w => can_commute M h a₁ a₂ w,
   fun a₁ a₂ w => can_commute M h' a₂ a₁ w, fun a₁ w hm => (may_commute M h a₁ w).trans hm,
   fun a₂ w hm => (may_commute M h' a₂ w).trans hm⟩

/-- **The diamond, for two calls that both run.** Two independent calls
are shown the same and leave the same world in either order. Nothing is
assumed of the judge beyond independence: a call that moves what the
verdict on the other reads is not independent of it, and they run in the
order written. -/
theorem swap_ran (M : Cells σ κ ν) {g : σ.Op → Bool} {o₁ o₂ : σ.Op}
    (h : Indep M o₁ o₂)
    {k : σ.Obs → σ.Obs → Term σ} {w a₁ a₂ ds r w'}
    (h₁ : g o₁ = true ∧ M.may w o₁ = true ∧ M.can o₁ w a₁)
    (h₂ : g o₂ = true ∧ M.may w o₂ = true ∧ M.can o₂ w a₂)
    (rest : Runs M.toModel g (k (M.shows o₁ a₁) (M.shows o₂ a₂))
      (M.apply o₂ a₂ (M.apply o₁ a₁ w)) ds r w') :
    Runs M.toModel g (.call o₁ fun x => .call o₂ fun y => k x y) w
        (⟨o₁, M.shows o₁ a₁, true, w⟩ :: ⟨o₂, M.shows o₂ a₂, true, M.apply o₁ a₁ w⟩ :: ds) r w' ∧
    Runs M.toModel g (.call o₂ fun y => .call o₁ fun x => k x y) w
        (⟨o₂, M.shows o₂ a₂, true, w⟩ :: ⟨o₁, M.shows o₁ a₁, true, M.apply o₂ a₂ w⟩ :: ds) r w' := by
  constructor
  · exact .ran h₁.1 h₁.2.1 h₁.2.2
      (.ran h₂.1 (h.may₁ a₁ w h₂.2.1) ((h.can₁ a₁ a₂ w).mpr h₂.2.2) rest)
  · exact .ran h₂.1 h₂.2.1 h₂.2.2
      (.ran h₁.1 (h.may₂ a₂ w h₁.2.1) ((h.can₂ a₁ a₂ w).mpr h₁.2.2)
        (by rw [← h.world a₁ a₂ w]; exact rest))

/-- Any number of answered operations, one after the other. -/
def applyAll (M : Cells σ κ ν) : List (σ.Op × σ.Ans) → (κ → ν) → (κ → ν)
  | [], w => w
  | x :: xs, w => applyAll M xs (M.apply x.1 x.2 w)

/-- **Any order, for the world.** Operations that are apart two by two
leave the same world in every order. This is about worlds: for journals
each answer must also be one the world may give after the others, and
each verdict must stand (`Indep`). And it is about orders: that two
performers may act at the same time needs each to touch only its declared
cells for its whole run, which for a process is its box held throughout,
children included. -/
theorem commute_all (M : Cells σ κ ν) {xs ys : List (σ.Op × σ.Ans)} (p : xs.Perm ys) :
    xs.Pairwise (fun x y => Apart M x.1 y.1) → ∀ w, applyAll M xs w = applyAll M ys w := by
  induction p with
  | nil => intro _ w; rfl
  | cons x _ ih =>
    intro h w
    simp only [applyAll]
    exact ih (List.pairwise_cons.mp h).2 _
  | swap x y l =>
    intro h w
    simp only [applyAll]
    have hyx : Apart M y.1 x.1 := (List.pairwise_cons.mp h).1 x (List.mem_cons_self ..)
    rw [commute M hyx y.2 x.2 w]
  | trans p₁ _ ih₁ ih₂ =>
    intro h w
    rw [ih₁ h w]
    exact ih₂ ((p₁.pairwise_iff (fun hab => apart_symm M hab)).mp h) w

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

/-- A list of writes leaves an unmentioned cell unchanged. -/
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

/-- A cell written exactly once holds its postimage after the list. -/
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

/-- The forms a tool reads into writes. A move names two cells: its source,
which must hold the bytes the host found there at the decision (they are
in the call, so the journal's line has them), and its target, which must
be absent. The target is written first: a store that owes a prefix then
never holds the bytes at neither name. -/
inductive Form (κ ν : Type) where
  | put (c : κ) (pre post : ν)
  | move (src dst : κ) (bytes : ν)

def Form.writes (absent : ν) : Form κ ν → List (Write κ ν)
  | .put c pre post => [⟨c, pre, post⟩]
  | .move src dst bytes => [⟨dst, absent, bytes⟩, ⟨src, bytes, absent⟩]

/-- The writes of several forms, in order. -/
def writesOf (absent : ν) : List (Form κ ν) → List (Write κ ν)
  | [] => []
  | f :: fs => f.writes absent ++ writesOf absent fs

/-- **A move is two cells.** A move that happened found the bytes at its
source and nothing at its target, and left nothing and the bytes; and the
two are not one cell. -/
theorem move_two_cells {held : κ → Prop} {w w' : κ → ν} {absent bytes : ν} {src dst : κ}
    (h : Changes held w ((Form.move src dst bytes).writes absent) w') :
    w src = bytes ∧ w dst = absent ∧ w' src = absent ∧ w' dst = bytes ∧ src ≠ dst := by
  have m₁ : (⟨src, bytes, absent⟩ : Write κ ν) ∈ (Form.move src dst bytes).writes absent :=
    List.mem_cons_of_mem _ (List.mem_cons_self ..)
  have m₂ : (⟨dst, absent, bytes⟩ : Write κ ν) ∈ (Form.move src dst bytes).writes absent :=
    List.mem_cons_self ..
  refine ⟨change_cas h _ m₁, change_cas h _ m₂, change_exact h _ m₁, change_exact h _ m₂, ?_⟩
  have hd := h.1.2
  simp only [Form.writes, List.map, Distinct] at hd
  intro e
  exact hd.1 (by simp [e])

/-- **A move loses its bytes in no prefix.** However far an admitted move
got when it was cut off, the bytes are at its source or at its target.
With the source removed first they would be at neither. -/
theorem move_keeps_bytes {held : κ → Prop} {w : κ → ν} {absent bytes : ν} {src dst : κ}
    (h : Admits held w ((Form.move src dst bytes).writes absent)) (n : Nat) :
    (((Form.move src dst bytes).writes absent).take n).foldl put w src = bytes ∨
    (((Form.move src dst bytes).writes absent).take n).foldl put w dst = bytes := by
  have hs : w src = bytes :=
    (h.1 ⟨src, bytes, absent⟩ (List.mem_cons_of_mem _ (List.mem_cons_self ..))).2
  have hd := h.2
  simp only [Form.writes, List.map, Distinct] at hd
  have hne : dst ≠ src := fun e => hd.1 (by simp [e])
  match n with
  | 0 => exact Or.inl hs
  | 1 => exact Or.inr (by simp [Form.writes, put])
  | n + 2 => exact Or.inr (by simp [Form.writes, put, hne])

/-! ### A change that carries a rule

Some writes cannot name their value in the call: the next line of a
ledger, the next ordinal, a splice of bytes that are read at the write.
Such a write names what must hold of the value found, and a function of
it. The laws are those of a change, and a change with values is the case
of an equality and a constant function. -/

/-- One write by a rule: the cell, what must hold of the value found, and
the value it gets as a function of the value found. -/
structure Rewrite (κ ν : Type) where
  cell : κ
  want : ν → Prop
  rule : ν → ν

def rput (w : κ → ν) (x : Rewrite κ ν) : κ → ν :=
  fun c => if c = x.cell then x.rule (w c) else w c

def RAdmits (held : κ → Prop) (w : κ → ν) (xs : List (Rewrite κ ν)) : Prop :=
  (∀ x ∈ xs, held x.cell ∧ x.want (w x.cell)) ∧ Distinct (xs.map (·.cell))

def Rewrites (held : κ → Prop) (w : κ → ν) (xs : List (Rewrite κ ν)) (w' : κ → ν) : Prop :=
  RAdmits held w xs ∧ w' = xs.foldl rput w

/-- A list of rules leaves an unmentioned cell unchanged. -/
theorem foldl_rput_other (c : κ) :
    ∀ (xs : List (Rewrite κ ν)) (w : κ → ν), (∀ x ∈ xs, x.cell ≠ c) → xs.foldl rput w c = w c := by
  intro xs
  induction xs with
  | nil => intro w _; rfl
  | cons y ys ih =>
    intro w h
    simp only [List.foldl]
    rw [ih _ (fun x hx => h x (List.mem_cons_of_mem _ hx))]
    have : c ≠ y.cell := fun e => h y (List.mem_cons_self ..) e.symm
    simp [rput, this]

/-- A single rule for a cell acts on its original value. -/
theorem foldl_rput_mem :
    ∀ (xs : List (Rewrite κ ν)) (w : κ → ν), Distinct (xs.map (·.cell)) →
      ∀ x ∈ xs, xs.foldl rput w x.cell = x.rule (w x.cell) := by
  intro xs
  induction xs with
  | nil => intro w _ x hx; cases hx
  | cons y ys ih =>
    intro w hd x hx
    simp only [List.map, Distinct] at hd
    simp only [List.foldl]
    cases hx with
    | head =>
      rw [foldl_rput_other]
      · simp [rput]
      · intro z hz e
        exact hd.1 (e ▸ List.mem_map_of_mem hz)
    | tail _ hx =>
      rw [ih _ hd.2 x hx]
      have : x.cell ≠ y.cell := fun e => hd.1 (e ▸ List.mem_map_of_mem hx)
      simp [rput, this]

/-- **Compare and swap, by a rule.** What was wanted held of every value
found. -/
theorem rewrite_cas {held : κ → Prop} {w w' : κ → ν} {xs} (h : Rewrites held w xs w') :
    ∀ x ∈ xs, x.want (w x.cell) := fun x hx => (h.1.1 x hx).2

/-- **Exact, by a rule.** Every named cell holds its rule of the value
found there, and of nothing else: not of a value in the call, not of
another cell. -/
theorem rewrite_exact {held : κ → Prop} {w w' : κ → ν} {xs} (h : Rewrites held w xs w') :
    ∀ x ∈ xs, w' x.cell = x.rule (w x.cell) := by
  intro x hx; rw [h.2]; exact foldl_rput_mem xs w h.1.2 x hx

/-- A rule change leaves other cells alone. -/
theorem rewrite_frame {held : κ → Prop} {w w' : κ → ν} {xs} (h : Rewrites held w xs w') :
    ∀ c, (∀ x ∈ xs, x.cell ≠ c) → w' c = w c := by
  intro c hc; rw [h.2]; exact foldl_rput_other c xs w hc

/-- Only held cells can change under a rule change. -/
theorem rewrite_sound {held : κ → Prop} {w w' : κ → ν} {xs} (h : Rewrites held w xs w') :
    ∀ c, ¬ held c → w' c = w c := by
  intro c hc
  apply rewrite_frame h
  intro x hx e
  exact hc (e ▸ (h.1.1 x hx).1)

/-- **A function of the world and the call.** The value is not in the
call, and the world after is still fixed by the world before and the
call. -/
theorem rewrite_determined {held : κ → Prop} {w w₁ w₂ : κ → ν} {xs}
    (h₁ : Rewrites held w xs w₁) (h₂ : Rewrites held w xs w₂) : w₁ = w₂ := by
  rw [h₁.2, h₂.2]

/-- A write with values, as a rule: the value found must be the preimage,
and the rule is constant. -/
def Write.rewrite (x : Write κ ν) : Rewrite κ ν := ⟨x.cell, (· = x.pre), fun _ => x.post⟩

/-- Turning values into constant rules gives the same final store. -/
theorem foldl_rewrite (xs : List (Write κ ν)) :
    ∀ w : κ → ν, (xs.map Write.rewrite).foldl rput w = xs.foldl put w := by
  induction xs with
  | nil => intro w; rfl
  | cons x xs ih => intro w; exact ih (put w x)

omit [DecidableEq κ] in
/-- Turning values into constant rules names exactly the same cells. -/
theorem cells_rewrite (xs : List (Write κ ν)) :
    (xs.map Write.rewrite).map (·.cell) = xs.map (·.cell) := by
  induction xs with
  | nil => rfl
  | cons x xs ih => exact congrArg (List.cons x.cell) ih

/-- **A change with values is the constant case.** So the laws of
`change` above are the laws of a change by rules, read at constant rules. -/
theorem changes_iff_rewrites {held : κ → Prop} {w w' : κ → ν} {xs : List (Write κ ν)} :
    Changes held w xs w' ↔ Rewrites held w (xs.map Write.rewrite) w' := by
  unfold Changes Rewrites Admits RAdmits
  rw [foldl_rewrite, cells_rewrite]
  constructor
  · intro ⟨⟨h, d⟩, e⟩
    refine ⟨⟨fun y hy => ?_, d⟩, e⟩
    have ⟨x, hx, ex⟩ := List.mem_map.mp hy
    subst ex
    exact h x hx
  · intro ⟨⟨h, d⟩, e⟩
    exact ⟨⟨fun x hx => h _ (List.mem_map_of_mem hx), d⟩, e⟩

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
/-- **What no term can tell.** Take any relation between worlds under
which the judge says the same, and under which whatever one world answers
the other can answer with something that is shown alike and keeps the
relation; what is not shown may differ. Then a term run in two related
worlds can be shown alike, line for line, and ends with the same result.
So a tool whose answer differs between two related worlds is definable by
no term over this signature, however long: the signature lacks an
observation. -/
theorem cannot_tell {m : Model σ W} {g : σ.Op → Bool} (R : W → W → Prop)
    (judge : ∀ w v o, R w v → m.may w o = m.may v o)
    (answer : ∀ w v o a, R w v → m.can o w a →
      ∃ a', m.can o v a' ∧ m.shows o a' = m.shows o a ∧ R (m.apply o a w) (m.apply o a' v))
    (noted : ∀ w v o, R w v → R (m.note o w) (m.note o v))
    {t w ds r w'} (h : Runs m g t w ds r w') :
    ∀ v, R w v → ∃ ds' v', Runs m g t v ds' r v' ∧
      ds'.map Did.said = ds.map Did.said ∧ R w' v' := by
  induction h with
  | ret a w => intro v hv; exact ⟨[], v, .ret a v, rfl, hv⟩
  | @ran o k w a ds r w' hg hm hc _ ih =>
    intro v hv
    have ⟨a', hc', hs', hR'⟩ := answer w v o a hv hc
    have ⟨ds', v', hr, hs, hR⟩ := ih _ hR'
    rw [← hs'] at hr
    refine ⟨_, v', .ran hg (by rw [← judge w v o hv]; exact hm) hc' hr, ?_, hR⟩
    simp [Did.said, hs, hs']
  | @refused o k w ds r w' hno _ ih =>
    intro v hv
    have ⟨ds', v', hr, hs, hR⟩ := ih _ (noted w v o hv)
    refine ⟨_, v', .refused (by rw [← judge w v o hv]; exact hno) hr, ?_, hR⟩
    simp [Did.said, hs]

/-- A ground case. One file: its bytes and how often it was written. A
look shows the bytes; a write puts bytes and counts one up. -/
def bytesOnly : Model ⟨Option Nat, Nat, Nat⟩ (Nat × Nat) where
  may := fun _ _ => true
  can := fun _ w a => a = w.1
  apply := fun o _ w => match o with
    | none => w
    | some b => (b, w.2 + 1)
  shows := fun _ a => a
  no := fun _ => 0
  note := fun _ w => w

/-- **A digest does not say who wrote.** Over looks that show bytes, no
term tells a file from one with the same bytes that was written in
between: whatever it does, it can be shown the same and ends the same. So
"nobody wrote this since I saw it" is definable by no term over such
looks. The preimage of a change must be a view: the bytes' digest and the
write generation. -/
theorem digest_cannot_tell_writer {g : Option Nat → Bool} {t : Term ⟨Option Nat, Nat, Nat⟩}
    {b n ds r w'} (h : Runs bytesOnly g t (b, n) ds r w') (n' : Nat) :
    ∃ ds' v', Runs bytesOnly g t (b, n') ds' r v' ∧ ds'.map Did.said = ds.map Did.said := by
  have ⟨ds', v', hr, hs, _⟩ := cannot_tell (m := bytesOnly) (g := g) (fun w v => w.1 = v.1)
    (fun _ _ _ _ => rfl)
    (fun w v o a hR hc => ⟨a, by
      show a = v.1
      rw [← hR]; exact hc, rfl, by
      cases o with
      | none => exact hR
      | some b => rfl⟩)
    (fun _ _ _ hR => hR) h (b, n') rfl
  exact ⟨ds', v', hr, hs⟩

/-! ## 6. A tool is a function of what it was shown

There is one notion of a tool: `next`. A tool, a `kb` verb and any later
convenience are such functions; a term over several tools is `bind` of
their unfoldings, and `runs_bind` and `within_bind` say the rest. -/

/-- What a tool says next: it is done, or it asks for one operation. -/
inductive Step (σ : Sig) where
  | done (r : σ.Obs)
  | ask (o : σ.Op)

def Step.term : Step σ → (σ.Obs → Term σ) → Term σ
  | .done r, _ => .ret r
  | .ask o, k => .call o k

/-- A tool is a pure function `next` of what it was shown so far. Its term
is the unfolding of that function, with fuel: the term exists here only,
and what is written in Rust is `next`, which stores no function. Out of
fuel it ends with `dflt`. -/
def unfold (next : List σ.Obs → Step σ) (dflt : σ.Obs) : Nat → List σ.Obs → Term σ
  | 0, _ => .ret dflt
  | n + 1, seen => (next seen).term (fun x => unfold next dflt n (seen ++ [x]))

/-- The machine that runs: it holds what the tool was shown so far, asks
`next`, judges, performs, and feeds what was shown. No term is in it. -/
inductive Drives (m : Model σ W) (g : σ.Op → Bool) (next : List σ.Obs → Step σ) (dflt : σ.Obs) :
    Nat → List σ.Obs → W → List (Did σ W) → σ.Obs → W → Prop
  | out (seen : List σ.Obs) (w : W) : Drives m g next dflt 0 seen w [] dflt w
  | done {n seen w r} : next seen = .done r → Drives m g next dflt (n + 1) seen w [] r w
  | ran {n seen w o a ds r w'} : next seen = .ask o →
      g o = true → m.may w o = true → m.can o w a →
      Drives m g next dflt n (seen ++ [m.shows o a]) (m.apply o a w) ds r w' →
      Drives m g next dflt (n + 1) seen w (⟨o, m.shows o a, true, w⟩ :: ds) r w'
  | refused {n seen w o ds r w'} : next seen = .ask o →
      (g o && m.may w o) = false →
      Drives m g next dflt n (seen ++ [m.no o]) (m.note o w) ds r w' →
      Drives m g next dflt (n + 1) seen w (⟨o, m.no o, false, w⟩ :: ds) r w'

/-- A completed machine trace is a run of the unfolded tool. -/
theorem drives_runs {m : Model σ W} {g : σ.Op → Bool} {next : List σ.Obs → Step σ} {dflt : σ.Obs}
    {n seen w ds r w'} (h : Drives m g next dflt n seen w ds r w') :
    Runs m g (unfold next dflt n seen) w ds r w' := by
  induction h with
  | out seen w => exact .ret _ _
  | done hn =>
    show Runs m g ((next _).term _) _ _ _ _
    rw [hn]; exact .ret _ _
  | ran hn hg hm hc _ ih =>
    show Runs m g ((next _).term _) _ _ _ _
    rw [hn]; exact .ran hg hm hc ih
  | refused hn hno _ ih =>
    show Runs m g ((next _).term _) _ _ _ _
    rw [hn]; exact .refused hno ih

/-- The machine realizes every run of the unfolded tool. -/
theorem runs_drives {m : Model σ W} {g : σ.Op → Bool} {next : List σ.Obs → Step σ} {dflt : σ.Obs} :
    ∀ (n : Nat) (seen : List σ.Obs) (w : W) (ds : List (Did σ W)) (r : σ.Obs) (w' : W),
      Runs m g (unfold next dflt n seen) w ds r w' → Drives m g next dflt n seen w ds r w' := by
  intro n
  induction n with
  | zero =>
    intro seen w ds r w' h
    have e : unfold next dflt 0 seen = .ret dflt := rfl
    rw [e] at h
    cases h
    exact .out seen w
  | succ n ih =>
    intro seen w ds r w' h
    have e : unfold next dflt (n + 1) seen
        = (next seen).term (fun x => unfold next dflt n (seen ++ [x])) := rfl
    rw [e] at h
    cases hn : next seen with
    | done r₀ =>
      rw [hn] at h
      simp only [Step.term] at h
      cases h
      exact .done hn
    | ask o =>
      rw [hn] at h
      simp only [Step.term] at h
      cases h with
      | ran hg hm hc hrest => exact .ran hn hg hm hc (ih _ _ _ _ _ hrest)
      | refused hno hrest => exact .refused hn hno (ih _ _ _ _ _ hrest)

/-- **The machine runs the term.** What the machine does with a tool's
`next` is exactly a run of the tool's term. So every law of section 1
about a term's shape (the bound, the exact list, fuel, resume) holds of
the machine, for the term that `next` unfolds to. -/
theorem drives_iff_runs {m : Model σ W} {g : σ.Op → Bool} {next : List σ.Obs → Step σ}
    {dflt : σ.Obs} {n seen w ds r w'} :
    Drives m g next dflt n seen w ds r w' ↔ Runs m g (unfold next dflt n seen) w ds r w' :=
  ⟨drives_runs, runs_drives n seen w ds r w'⟩

/-- **A tool of one operation cannot leave what it declares.** A tool that
asks for one operation and is done with what it is shown stays within any
bound that holds that operation: what it declares is the operation, and
nothing is left to check as it runs. -/
theorem one_op_bound {next : List σ.Obs → Step σ} {dflt : σ.Obs} {o : σ.Op}
    (first : next [] = .ask o) (then_done : ∀ x, ∃ r, next [x] = .done r)
    (p : σ.Op → Prop) (h : p o) : Within p (unfold next dflt 2 []) := by
  show Within p ((next []).term _)
  rw [first]
  refine ⟨h, fun x => ?_⟩
  show Within p ((next ([] ++ [x])).term _)
  have ⟨r, hr⟩ := then_done x
  rw [List.nil_append, hr]
  trivial

/-- **A tool stays within what its every request is within.** For a tool
of more than one operation this is the bound it declares; that each
request is within it is checked as it runs. -/
theorem tool_bound {next : List σ.Obs → Step σ} {dflt : σ.Obs} (p : σ.Op → Prop)
    (h : ∀ seen o, next seen = .ask o → p o) : ∀ n seen, Within p (unfold next dflt n seen) := by
  intro n
  induction n with
  | zero => intro seen; trivial
  | succ n ih =>
    intro seen
    have key : ∀ s : Step σ, (∀ o, s = .ask o → p o) →
        Within p (s.term (fun x => unfold next dflt n (seen ++ [x]))) := by
      intro s hs
      cases s with
      | done r => trivial
      | ask o => exact ⟨hs o rfl, fun x => ih _⟩
    exact key (next seen) (h seen)

/-! ## 7. What a journal alone says -/

/-- A journal each of whose lines is valid where it stands. No term. -/
inductive Valid (m : Model σ W) (g : σ.Op → Bool) : W → List (Did σ W) → W → Prop
  | nil (w : W) : Valid m g w [] w
  | ran {o a w ds w'} : g o = true → m.may w o = true → m.can o w a →
      Valid m g (m.apply o a w) ds w' → Valid m g w (⟨o, m.shows o a, true, w⟩ :: ds) w'
  | refused {o w ds w'} : (g o && m.may w o) = false →
      Valid m g (m.note o w) ds w' → Valid m g w (⟨o, m.no o, false, w⟩ :: ds) w'

/-- The term that asks for exactly the lines of a journal, whatever it is
shown. -/
def straight (r : σ.Obs) : List (Did σ W) → Term σ
  | [] => .ret r
  | d :: ds => .call d.op (fun _ => straight r ds)

/-- A valid journal can be realized by some term with a chosen return value. -/
theorem valid_is_some_run {m : Model σ W} {g : σ.Op → Bool} (r : σ.Obs) {w ds w'}
    (h : Valid m g w ds w') : Runs m g (straight r ds) w ds r w' := by
  induction h with
  | nil w => exact .ret r w
  | ran hg hm hc _ ih => exact .ran hg hm hc ih
  | refused hno _ ih => exact .refused hno ih

/-- Every run records a valid journal. -/
theorem run_is_valid {m : Model σ W} {g : σ.Op → Bool} {t w ds r w'}
    (h : Runs m g t w ds r w') : Valid m g w ds w' := by
  induction h with
  | ret a w => exact .nil w
  | ran hg hm hc _ ih => exact .ran hg hm hc ih
  | refused hno _ ih => exact .refused hno ih

/-- **"The journal of some term" says only that each line is valid.** So
a link theorem of that form carries no law about a term's shape to the
machine. `drives_iff_runs` names the term. -/
theorem some_term_iff_valid {m : Model σ W} {g : σ.Op → Bool} {w ds w'} (r : σ.Obs) :
    (∃ t, Runs m g t w ds r w') ↔ Valid m g w ds w' :=
  ⟨fun ⟨_, h⟩ => run_is_valid h, fun h => ⟨_, valid_is_some_run r h⟩⟩

/-! ## 8. Views -/

/-- What an agent holds of a file: nothing, a view that was lost (the file
changed and it was not shown how), a view at a write generation that
names no bytes (a digest it was shown), or the whole file at a
generation. -/
inductive Held where
  | none
  | lost
  | named (gen : Nat)
  | whole (gen : Nat)

/-- What a command's observed write gives: the host shows a digest. -/
def observed (gen : Nat) : Held := .named gen

/-- A splice that names the bytes it removes: admitted with no view, or
with a current one; never with a lost one. -/
def admitsNamed : Held → Nat → Bool
  | .none, _ => true
  | .lost, _ => false
  | .named g, now => g == now
  | .whole g, now => g == now

/-- A write of the whole file, or a delete: every byte goes and the call
names none, so the agent must hold the whole file as it is now. -/
def admitsWhole : Held → Nat → Bool
  | .whole g, now => g == now
  | _, _ => false

/-- A digest from a command renews the view for a named splice. -/
theorem observed_renews_named (gen : Nat) : admitsNamed (observed gen) gen = true := by
  simp [observed, admitsNamed]

/-- **And it grants no whole view.** The agent saw 64 characters, not what
the command wrote. -/
theorem observed_never_whole (gen now : Nat) : admitsWhole (observed gen) now = false := rfl

/-- Whole credit requires a whole view of the current generation. -/
theorem whole_needs_whole_view {h : Held} {now : Nat} (a : admitsWhole h now = true) :
    h = .whole now := by
  cases h with
  | whole g => simp [admitsWhole] at a; rw [a]
  | none => cases a
  | lost => cases a
  | named g => cases a

/-! ## 9. A store of cells -/

/-- Two operations over cells: look at one, or change several. A look
answers the value. A change answers whether it was admitted, and is
applied only then. -/
abbrev StoreSig (κ ν : Type) : Sig := ⟨κ ⊕ List (Write κ ν), ν ⊕ Bool, ν ⊕ Bool⟩

/-- A named cell gets its value from the writes, whatever stood there. -/
theorem foldl_put_named (c : κ) :
    ∀ (xs : List (Write κ ν)) (w v : κ → ν), (∃ x ∈ xs, x.cell = c) →
      xs.foldl put w c = xs.foldl put v c := by
  intro xs
  induction xs with
  | nil => intro w v ⟨x, hx, _⟩; cases hx
  | cons y ys ih =>
    intro w v h
    simp only [List.foldl]
    by_cases hys : ∃ x ∈ ys, x.cell = c
    · exact ih _ _ hys
    · have hn : ∀ x ∈ ys, x.cell ≠ c := fun x hx e => hys ⟨x, hx, e⟩
      rw [foldl_put_other c ys _ hn, foldl_put_other c ys _ hn]
      have ⟨x, hx, e⟩ := h
      cases hx with
      | head => simp [put, e]
      | tail _ hx => exact absurd e (hn x hx)

def storeApply : κ ⊕ List (Write κ ν) → ν ⊕ Bool → (κ → ν) → (κ → ν)
  | .inr xs, .inr true, w => xs.foldl put w
  | _, _, w => w

def storeTouches : κ ⊕ List (Write κ ν) → κ → Prop
  | .inl c', c => c = c'
  | .inr xs, c => ∃ x ∈ xs, x.cell = c

def storeWrites : κ ⊕ List (Write κ ν) → κ → Prop
  | .inl _, _ => False
  | .inr xs, c => ∃ x ∈ xs, x.cell = c

def storeCan (held : κ → Prop) : κ ⊕ List (Write κ ν) → (κ → ν) → ν ⊕ Bool → Prop
  | .inl c, w, a => a = .inl (w c)
  | .inr xs, w, a => ∃ b, a = .inr b ∧ (b = true ↔ Admits held w xs)

/-- **The conditions of section 2 can be met.** A store with `look` and
`change`, whose `apply` is the change of section 3. -/
def store (held : κ → Prop) : Cells (StoreSig κ ν) κ ν where
  may := fun _ _ => true
  can := storeCan held
  apply := storeApply
  shows := fun _ a => a
  no := fun _ => .inr false
  note := fun _ w => w
  reads := storeTouches
  writes := storeWrites
  asks := fun _ _ => False
  marks := fun _ _ => False
  frame := by
    intro o a w c h
    match o, a with
    | .inr xs, .inr true => exact foldl_put_other c xs w (fun x hx e => h ⟨x, hx, e⟩)
    | .inl _, _ => rfl
    | .inr _, .inl _ => rfl
    | .inr _, .inr false => rfl
  locally := by
    intro o a w v h c hc
    match o, a with
    | .inr xs, .inr true => exact foldl_put_named c xs w v hc
    | .inl _, _ => exact absurd hc (fun h => h)
    | .inr _, .inl _ => exact h c (Or.inr hc)
    | .inr _, .inr false => exact h c (Or.inr hc)
  can_locally := by
    intro o a w v h
    match o with
    | .inl c =>
      show a = .inl (w c) ↔ a = .inl (v c)
      rw [h c (Or.inl rfl)]
    | .inr xs =>
      have e : Admits held w xs ↔ Admits held v xs := by
        constructor
        · intro ad
          exact ⟨fun x hx => ⟨(ad.1 x hx).1, (h x.cell (Or.inl ⟨x, hx, rfl⟩)) ▸ (ad.1 x hx).2⟩, ad.2⟩
        · intro ad
          exact ⟨fun x hx => ⟨(ad.1 x hx).1, (h x.cell (Or.inl ⟨x, hx, rfl⟩)).symm ▸ (ad.1 x hx).2⟩, ad.2⟩
      show (∃ b, a = .inr b ∧ (b = true ↔ Admits held w xs)) ↔
        (∃ b, a = .inr b ∧ (b = true ↔ Admits held v xs))
      rw [e]
  may_locally := fun _ _ _ _ => rfl
  note_frame := fun _ _ _ _ => rfl
  note_locally := fun _ _ _ h c hc => h c hc

omit [DecidableEq κ] in
/-- The store can answer an admitted change with success. -/
theorem store_change_can {held : κ → Prop} {w : κ → ν} {xs : List (Write κ ν)}
    (ad : Admits held w xs) : storeCan held (Sum.inr xs) w (Sum.inr true) :=
  ⟨true, rfl, fun _ => ad, fun _ => rfl⟩

/-- Look at each cell of a list, then go on with the values. -/
def looks (dflt : ν) : List κ → (List ν → Term (StoreSig κ ν)) → Term (StoreSig κ ν)
  | [], k => k []
  | c :: cs, k => .call (.inl c) (fun a => looks dflt cs (fun vs =>
      k ((match a with | .inl v => v | .inr _ => dflt) :: vs)))

/-- A sequence of permitted looks passes the requested values to its continuation. -/
theorem looks_runs (held : κ → Prop) (dflt : ν) {g : κ ⊕ List (Write κ ν) → Bool}
    (hg : ∀ o, g o = true) :
    ∀ (cs : List κ) (k : List ν → Term (StoreSig κ ν)) (w : κ → ν) {ds r w'},
      Runs (store held).toModel g (k (cs.map w)) w ds r w' →
      ∃ ds₀, Runs (store held).toModel g (looks dflt cs k) w (ds₀ ++ ds) r w' := by
  intro cs
  induction cs with
  | nil => intro k w ds r w' h; exact ⟨[], h⟩
  | cons c cs ih =>
    intro k w ds r w' h
    have ⟨ds₀, h₀⟩ := ih (fun vs => k (w c :: vs)) w h
    exact ⟨_ :: ds₀, Runs.ran (m := (store held).toModel) (a := .inl (w c)) (hg _) rfl rfl h₀⟩

/-- **A tool over finitely many cells is defined.** Take any tool that
reads the cells `cs` and, from their values and nothing else, names writes
that the permit admits. The term "look at each, then one change" does what
the tool does: it ends admitted, in the world with exactly those writes.
When nobody writes between: beside another writer the change is refused
and the term is run again, so "defined" is up to a refusal by somebody
else's write. A write whose value must be taken under the store's own
lock (the next ordinal, the next line) is therefore not a value in the
call: such a change carries a rule from a closed list, and the performer
applies it under the lock. -/
theorem tool_defined (held : κ → Prop) (dflt : ν) (cs : List κ)
    (f : List ν → List (Write κ ν)) (w : κ → ν) (ad : Admits held w (f (cs.map w))) :
    ∃ ds, Runs (store held).toModel (fun _ => true)
      (looks dflt cs (fun vs => Term.call (σ := StoreSig κ ν) (Sum.inr (f vs)) Term.ret)) w ds
      (Sum.inr true) ((f (cs.map w)).foldl put w) := by
  have h : Runs (store held).toModel (fun _ => true)
      (Term.call (σ := StoreSig κ ν) (Sum.inr (f (cs.map w))) Term.ret) w
      [⟨Sum.inr (f (cs.map w)), Sum.inr true, true, w⟩] (Sum.inr true)
      ((f (cs.map w)).foldl put w) :=
    Runs.ran (m := (store held).toModel) (a := Sum.inr true) rfl rfl
      (store_change_can ad) (.ret _ _)
  have ⟨ds₀, h₀⟩ := looks_runs held dflt (fun _ => rfl) cs
    (fun vs => Term.call (σ := StoreSig κ ν) (Sum.inr (f vs)) Term.ret) w h
  exact ⟨_, h₀⟩

/-- The cells an operation of the store names. -/
def opCells : κ ⊕ List (Write κ ν) → List κ
  | .inl c => [c]
  | .inr xs => xs.map (·.cell)

/-- Store operations touch only the cells they name. -/
theorem store_touches {held : κ → Prop} {o : κ ⊕ List (Write κ ν)} {c : κ}
    (h : Touches (store held) o c) : c ∈ opCells o := by
  cases o with
  | inl c' =>
    have h' : c = c' ∨ False ∨ False ∨ False := h
    have e : c = c' := h'.elim id (fun h => h.elim False.elim (fun h => h.elim False.elim False.elim))
    subst e
    exact List.mem_cons_self ..
  | inr xs =>
    have h' : (∃ x ∈ xs, x.cell = c) ∨ (∃ x ∈ xs, x.cell = c) ∨ False ∨ False := h
    have ⟨x, hx, e⟩ : ∃ x ∈ xs, x.cell = c :=
      h'.elim id (fun h => h.elim id (fun h => h.elim False.elim False.elim))
    subst e
    show x.cell ∈ xs.map (·.cell)
    exact List.mem_map_of_mem hx

/-- **No term decides a question about every cell** of a store that has
more cells than a run touches. Whatever the term and however its result
is read, "some cell holds this value" is not what it says: the world
with the value in a cell the run did not touch is shown alike. So
"complete" is always of the cells a listing named, where a listing is a
cell that was looked at; and beside another writer a listing looked at
earlier is no longer what stands, which needs a step of somebody else and
is not in this file. -/
theorem complete_undefinable (held : κ → Prop) (g : κ ⊕ List (Write κ ν) → Bool)
    (inf : ∀ s : List κ, ∃ c, c ∉ s) {absent hit : ν} (hne : hit ≠ absent)
    (t : Term (StoreSig κ ν)) (dec : ν ⊕ Bool → Bool) :
    ¬ ∀ w ds r w', Runs (store held).toModel g t w ds r w' →
      (dec r = true ↔ ∃ c, w c = hit) := by
  intro H
  have live : ∀ (o : κ ⊕ List (Write κ ν)) (w : κ → ν), ∃ a, storeCan held o w a := by
    intro o w
    cases o with
    | inl c => exact ⟨.inl (w c), rfl⟩
    | inr xs =>
      cases Classical.em (Admits held w xs) with
      | inl ad => exact ⟨.inr true, store_change_can ad⟩
      | inr nad =>
        exact ⟨.inr false, false, rfl, fun e => Bool.noConfusion e, fun ad => absurd ad nad⟩
  have ⟨ds, r, w', hr⟩ := progress (store held).toModel g live t (fun _ => absent)
  have ⟨cs, hcs⟩ := inf (ds.flatMap (fun d => opCells d.op))
  have agree : ∀ d ∈ ds, ∀ c, Touches (store held) d.op c →
      (if c = cs then hit else absent) = absent := by
    intro d hd c hc
    have hne' : c ≠ cs := by
      intro e
      subst e
      exact hcs (List.mem_flatMap.mpr ⟨d, hd, store_touches hc⟩)
    simp [hne']
  have ⟨ds', v', hr', _⟩ := footprint (store held) hr (fun c => if c = cs then hit else absent) agree
  have no : ¬ dec r = true := fun e => by
    have ⟨c, hc⟩ := (H _ _ _ _ hr).mp e
    exact hne hc.symm
  exact no ((H _ _ _ _ hr').mpr ⟨cs, by simp⟩)

/-- The same store with changes that carry rules: one more instance of
the conditions of section 2. A rule reads the value it finds, so what a
change writes depends on the cells it names and on no others. -/
abbrev RStoreSig (κ ν : Type) : Sig := ⟨κ ⊕ List (Rewrite κ ν), ν ⊕ Bool, ν ⊕ Bool⟩

/-- Equal starting values at a cell yield equal final values there under the same rules. -/
theorem foldl_rput_congr (c : κ) :
    ∀ (xs : List (Rewrite κ ν)) (w v : κ → ν), w c = v c →
      xs.foldl rput w c = xs.foldl rput v c := by
  intro xs
  induction xs with
  | nil => intro w v h; exact h
  | cons y ys ih =>
    intro w v h
    simp only [List.foldl]
    apply ih
    simp [rput, h]

def rstoreApply : κ ⊕ List (Rewrite κ ν) → ν ⊕ Bool → (κ → ν) → (κ → ν)
  | .inr xs, .inr true, w => xs.foldl rput w
  | _, _, w => w

def rstoreTouches : κ ⊕ List (Rewrite κ ν) → κ → Prop
  | .inl c', c => c = c'
  | .inr xs, c => ∃ x ∈ xs, x.cell = c

def rstoreWrites : κ ⊕ List (Rewrite κ ν) → κ → Prop
  | .inl _, _ => False
  | .inr xs, c => ∃ x ∈ xs, x.cell = c

def rstoreCan (held : κ → Prop) : κ ⊕ List (Rewrite κ ν) → (κ → ν) → ν ⊕ Bool → Prop
  | .inl c, w, a => a = .inl (w c)
  | .inr xs, w, a => ∃ b, a = .inr b ∧ (b = true ↔ RAdmits held w xs)

def rstore (held : κ → Prop) : Cells (RStoreSig κ ν) κ ν where
  may := fun _ _ => true
  can := rstoreCan held
  apply := rstoreApply
  shows := fun _ a => a
  no := fun _ => .inr false
  note := fun _ w => w
  reads := rstoreTouches
  writes := rstoreWrites
  asks := fun _ _ => False
  marks := fun _ _ => False
  frame := by
    intro o a w c h
    match o, a with
    | .inr xs, .inr true => exact foldl_rput_other c xs w (fun x hx e => h ⟨x, hx, e⟩)
    | .inl _, _ => rfl
    | .inr _, .inl _ => rfl
    | .inr _, .inr false => rfl
  locally := by
    intro o a w v h c hc
    match o, a with
    | .inr xs, .inr true => exact foldl_rput_congr c xs w v (h c (Or.inr hc))
    | .inl _, _ => exact absurd hc (fun h => h)
    | .inr _, .inl _ => exact h c (Or.inr hc)
    | .inr _, .inr false => exact h c (Or.inr hc)
  can_locally := by
    intro o a w v h
    match o with
    | .inl c =>
      show a = .inl (w c) ↔ a = .inl (v c)
      rw [h c (Or.inl rfl)]
    | .inr xs =>
      have e : RAdmits held w xs ↔ RAdmits held v xs := by
        constructor
        · intro ad
          exact ⟨fun x hx => ⟨(ad.1 x hx).1, (h x.cell (Or.inl ⟨x, hx, rfl⟩)) ▸ (ad.1 x hx).2⟩, ad.2⟩
        · intro ad
          exact ⟨fun x hx => ⟨(ad.1 x hx).1, (h x.cell (Or.inl ⟨x, hx, rfl⟩)).symm ▸ (ad.1 x hx).2⟩, ad.2⟩
      show (∃ b, a = .inr b ∧ (b = true ↔ RAdmits held w xs)) ↔
        (∃ b, a = .inr b ∧ (b = true ↔ RAdmits held v xs))
      rw [e]
  may_locally := fun _ _ _ _ => rfl
  note_frame := fun _ _ _ _ => rfl
  note_locally := fun _ _ _ h c hc => h c hc

/-! ## 10. Beside others

Everything above is a run with nobody else: between two lines the world
is as the last line left it. That is false of a harness. A child works
while its parent runs, a person edits a file, another session writes the
memory. Here a run has steps of its surroundings: any step of a stated
relation `E` (the rely), before any line and after the last. And it may
be cut off, so it ends with the term that is left. `Runs` is the case of
no surroundings and a term that is done. Each law is stated again with
the rely it needs; most need none. What the judge and the performer do
is still one step: that the verdict is of the world at the start is the
stamp, as before. -/

/-- A run beside others, possibly cut off. -/
inductive StepsE (m : Model σ W) (g : σ.Op → Bool) (E : W → W → Prop) :
    Term σ → W → List (Did σ W) → Term σ → W → Prop
  | here (t : Term σ) (w : W) : StepsE m g E t w [] t w
  | env {t w v ds t' w'} : E w v → StepsE m g E t v ds t' w' → StepsE m g E t w ds t' w'
  | ran {o k w a ds t' w'} : g o = true → m.may w o = true → m.can o w a →
      StepsE m g E (k (m.shows o a)) (m.apply o a w) ds t' w' →
      StepsE m g E (.call o k) w (⟨o, m.shows o a, true, w⟩ :: ds) t' w'
  | refused {o k w ds t' w'} : (g o && m.may w o) = false →
      StepsE m g E (k (m.no o)) (m.note o w) ds t' w' →
      StepsE m g E (.call o k) w (⟨o, m.no o, false, w⟩ :: ds) t' w'

omit [DecidableEq κ] in
/-- A run with nobody else is a run beside any surroundings that did not
move. -/
theorem runs_steps {m : Model σ W} {g : σ.Op → Bool} (E : W → W → Prop) {t w ds r w'}
    (h : Runs m g t w ds r w') : StepsE m g E t w ds (.ret r) w' := by
  induction h with
  | ret a w => exact .here _ _
  | ran hg hm hc _ ih => exact .ran hg hm hc ih
  | refused hno _ ih => exact .refused hno ih

omit [DecidableEq κ] in
/-- **Today's runs are the case with no surroundings.** -/
theorem steps_runs {m : Model σ W} {g : σ.Op → Bool} {t w ds t' w'}
    (h : StepsE m g (fun _ _ => False) t w ds t' w') :
    ∀ r, t' = .ret r → Runs m g t w ds r w' := by
  induction h with
  | here t w => intro r e; subst e; exact .ret r w
  | env e _ _ => exact e.elim
  | ran hg hm hc _ ih => intro r e; exact .ran hg hm hc (ih r e)
  | refused hno _ ih => intro r e; exact .refused hno (ih r e)

omit [DecidableEq κ] in
/-- **Soundness, beside anybody.** Whatever the surroundings do, and
wherever the run was cut off, every line that ran was passed by the scope
and the judge in the world it ran in, and was shown of an answer that
world gave. No rely is needed. -/
theorem sound_beside {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop} {t w ds t' w'}
    (h : StepsE m g E t w ds t' w') :
    ∀ d ∈ ds, d.ran = true →
      g d.op = true ∧ m.may d.before d.op = true ∧
        ∃ a, m.can d.op d.before a ∧ d.shown = m.shows d.op a := by
  induction h with
  | here => intro d hd; cases hd
  | env _ _ ih => exact ih
  | ran hg hm hc _ ih =>
    intro d hd hr
    cases hd with
    | head => exact ⟨hg, hm, _, hc, rfl⟩
    | tail _ hd => exact ih d hd hr
  | refused _ _ ih =>
    intro d hd hr
    cases hd with
    | head => cases hr
    | tail _ hd => exact ih d hd hr

omit [DecidableEq κ] in
/-- **What the journal fixes when the world moved on.** The term that is
left is `resume` of what was shown: it does not depend on the world, on
the surroundings, or on where the host stopped. No rely is needed. -/
theorem left_is_resume {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop} {t w ds t' w'}
    (h : StepsE m g E t w ds t' w') : t' = resume t (ds.map Did.said) := by
  induction h with
  | here t w => exact (resume_nil t).symm
  | env _ _ ih => exact ih
  | ran _ _ _ _ ih => exact ih
  | refused _ _ ih => exact ih

omit [DecidableEq κ] in
/-- Two runs of one term that were shown alike have the same term left,
whatever their worlds and their surroundings were. The world is not
fixed by what was shown. -/
theorem shown_fixes_left {m : Model σ W} {g : σ.Op → Bool} {E E' : W → W → Prop}
    {t w v ds ds' t₁ t₂ w₁ w₂}
    (h₁ : StepsE m g E t w ds t₁ w₁) (h₂ : StepsE m g E' t v ds' t₂ w₂)
    (same : ds.map Did.said = ds'.map Did.said) : t₁ = t₂ := by
  rw [left_is_resume h₁, left_is_resume h₂, same]

omit [DecidableEq κ] in
/-- **The bound, beside anybody.** A term within a bound asks for nothing
outside it, and what is left is within it. No rely is needed. -/
theorem within_beside {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop} {p : σ.Op → Prop}
    {t w ds t' w'} (h : StepsE m g E t w ds t' w') :
    Within p t → (∀ d ∈ ds, p d.op) ∧ Within p t' := by
  induction h with
  | here => intro hw; exact ⟨(fun d hd => by cases hd), hw⟩
  | env _ _ ih => exact ih
  | ran _ _ _ _ ih =>
    intro hw
    have ⟨h₁, h₂⟩ := ih (hw.2 _)
    refine ⟨fun d hd => ?_, h₂⟩
    cases hd with
    | head => exact hw.1
    | tail _ hd => exact h₁ d hd
  | refused _ _ ih =>
    intro hw
    have ⟨h₁, h₂⟩ := ih (hw.2 _)
    refine ⟨fun d hd => ?_, h₂⟩
    cases hd with
    | head => exact hw.1
    | tail _ hd => exact h₁ d hd

omit [DecidableEq κ] in
/-- **Rely and guarantee.** Take any relation between worlds that holds
of a world and itself and composes. If every step of the surroundings is
in it (the rely), and every line that the scope and the judge pass, and
every refusal's note, is in it (the guarantee), then it holds from the
first world of a run to its last. Every end-to-end law below is this
with a relation named. -/
theorem steps_keep {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop} (Q : W → W → Prop)
    (refl : ∀ w, Q w w) (trans : ∀ u v w, Q u v → Q v w → Q u w)
    (rely : ∀ w v, E w v → Q w v)
    (ours : ∀ o a w, g o = true → m.may w o = true → m.can o w a → Q w (m.apply o a w))
    (notes : ∀ o w, Q w (m.note o w))
    {t w ds t' w'} (h : StepsE m g E t w ds t' w') : Q w w' := by
  induction h with
  | here t w => exact refl w
  | env e _ ih => exact trans _ _ _ (rely _ _ e) ih
  | ran hg hm hc _ ih => exact trans _ _ _ (ours _ _ _ hg hm hc) ih
  | refused _ _ ih => exact trans _ _ _ (notes _ _) ih

omit [DecidableEq κ] in
/-- **The frame, beside surroundings that keep the cell.** A cell that no
line wrote, no refusal marked, and the surroundings keep, is as it was.
Without the rely this is false: somebody else wrote it. -/
theorem frame_beside (M : Cells σ κ ν) {g : σ.Op → Bool} {E : (κ → ν) → (κ → ν) → Prop}
    {t w ds t' w'} (h : StepsE M.toModel g E t w ds t' w') (c : κ)
    (quiet : ∀ w v, E w v → v c = w c) :
    (∀ d ∈ ds, d.ran = true → ¬ M.writes d.op c) →
      (∀ d ∈ ds, d.ran = false → ¬ M.marks d.op c) → w' c = w c := by
  induction h with
  | here => intro _ _; rfl
  | env e _ ih => intro hc hn; exact (ih hc hn).trans (quiet _ _ e)
  | @ran o k w a ds t' w' _ _ _ _ ih =>
    intro hc hn
    have h₁ := ih (fun d hd => hc d (List.mem_cons_of_mem _ hd))
      (fun d hd => hn d (List.mem_cons_of_mem _ hd))
    have h₂ := M.frame o a w c (hc ⟨o, M.shows o a, true, w⟩ (List.mem_cons_self ..) rfl)
    exact h₁.trans h₂
  | @refused o k w ds t' w' _ _ ih =>
    intro hc hn
    have h₁ := ih (fun d hd => hc d (List.mem_cons_of_mem _ hd))
      (fun d hd => hn d (List.mem_cons_of_mem _ hd))
    have h₂ := M.note_frame o w c (hn ⟨o, M.no o, false, w⟩ (List.mem_cons_self ..) rfl)
    exact h₁.trans h₂

omit [DecidableEq κ] in
/-- **Nothing beyond the permit, beside others.** A cell that is not held
and that the surroundings keep is as it was, the judge's books apart. -/
theorem nothing_beyond_beside (M : Cells σ κ ν) (held : κ → Prop)
    (judged : ∀ w o, M.may w o = true → ∀ c, M.writes o c → held c)
    {g : σ.Op → Bool} {E : (κ → ν) → (κ → ν) → Prop} {t w ds t' w'}
    (h : StepsE M.toModel g E t w ds t' w') :
    ∀ c, ¬ held c → (∀ o, ¬ M.marks o c) → (∀ w v, E w v → v c = w c) → w' c = w c := by
  intro c hc hm rely
  apply frame_beside M h c rely
  · intro d hd hran hw
    exact hc (judged _ _ (sound_beside h d hd hran).2.1 c hw)
  · intro d _ _
    exact hm d.op

omit [DecidableEq κ] in
/-- **What no term can tell, beside others.** As `cannot_tell`, where the
surroundings can do in the related world what they did in this one. -/
theorem cannot_tell_beside {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop}
    (R : W → W → Prop)
    (judge : ∀ w v o, R w v → m.may w o = m.may v o)
    (answer : ∀ w v o a, R w v → m.can o w a →
      ∃ a', m.can o v a' ∧ m.shows o a' = m.shows o a ∧ R (m.apply o a w) (m.apply o a' v))
    (noted : ∀ w v o, R w v → R (m.note o w) (m.note o v))
    (matched : ∀ w v w₁, R w v → E w w₁ → ∃ v₁, E v v₁ ∧ R w₁ v₁)
    {t w ds t' w'} (h : StepsE m g E t w ds t' w') :
    ∀ v, R w v → ∃ ds' v', StepsE m g E t v ds' t' v' ∧
      ds'.map Did.said = ds.map Did.said ∧ R w' v' := by
  induction h with
  | here t w => intro v hv; exact ⟨[], v, .here t v, rfl, hv⟩
  | env e _ ih =>
    intro v hv
    have ⟨v₁, e', hR⟩ := matched _ _ _ hv e
    have ⟨ds', v', hr, hs, hR'⟩ := ih v₁ hR
    exact ⟨ds', v', .env e' hr, hs, hR'⟩
  | @ran o k w a ds t' w' hg hm hc _ ih =>
    intro v hv
    have ⟨a', hc', hs', hR'⟩ := answer w v o a hv hc
    have ⟨ds', v', hr, hs, hR⟩ := ih _ hR'
    rw [← hs'] at hr
    refine ⟨_, v', .ran hg (by rw [← judge w v o hv]; exact hm) hc' hr, ?_, hR⟩
    simp [Did.said, hs, hs']
  | @refused o k w ds t' w' hno _ ih =>
    intro v hv
    have ⟨ds', v', hr, hs, hR⟩ := ih _ (noted w v o hv)
    refine ⟨_, v', .refused (by rw [← judge w v o hv]; exact hno) hr, ?_, hR⟩
    simp [Did.said, hs]

/-- **A compared change, beside anybody.** In a store, a change that was
answered "admitted" found every preimage in the world where it ran:
whatever others wrote before it, it wrote over no value that was not
there. No rely is needed. What others wrote makes it refused, not
wrong. -/
theorem compared_beside {held : κ → Prop} {g : κ ⊕ List (Write κ ν) → Bool}
    {E : (κ → ν) → (κ → ν) → Prop} {t w ds t' w'}
    (h : StepsE (store held).toModel g E t w ds t' w') :
    ∀ d ∈ ds, d.ran = true → ∀ xs, d.op = .inr xs → d.shown = .inr true →
      Admits held d.before xs := by
  intro d hd hr xs ho hs
  have ⟨_, _, a, hc, hsh⟩ := sound_beside h d hd hr
  rw [ho] at hc
  have ea : a = Sum.inr true := hsh.symm.trans hs
  have ⟨b, ha, hb⟩ : ∃ b, a = .inr b ∧ (b = true ↔ Admits held d.before xs) := hc
  exact hb.mp (Sum.inr.inj (ea.symm.trans ha)).symm

/-- Any number of steps of the surroundings. -/
inductive Star (E : W → W → Prop) : W → W → Prop
  | refl (w : W) : Star E w w
  | step {w v u} : E w v → Star E v u → Star E w u

omit [DecidableEq κ] in
/-- A finite sequence of steps preserving the protected cells also preserves them. -/
theorem star_keeps {E : (κ → ν) → (κ → ν) → Prop} {P : κ → Prop}
    (rely : ∀ w v, E w v → ∀ c, P c → v c = w c) {w v : κ → ν} (h : Star E w v) :
    ∀ c, P c → v c = w c := by
  induction h with
  | refl => intro _ _; rfl
  | step e _ ih => intro c hc; exact (ih c hc).trans (rely _ _ e c hc)

omit [DecidableEq κ] in
/-- A whole run of a term that asks: the surroundings move, then the line
runs or is refused where they left the world, then the rest. -/
theorem steps_call {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop} {t w ds t' w'}
    (h : StepsE m g E t w ds t' w') :
    ∀ o k r, t = .call o k → t' = .ret r →
      ∃ v, Star E w v ∧
        ((∃ a ds₁, g o = true ∧ m.may v o = true ∧ m.can o v a ∧
            ds = ⟨o, m.shows o a, true, v⟩ :: ds₁ ∧
            StepsE m g E (k (m.shows o a)) (m.apply o a v) ds₁ (.ret r) w') ∨
         (∃ ds₁, (g o && m.may v o) = false ∧ ds = ⟨o, m.no o, false, v⟩ :: ds₁ ∧
            StepsE m g E (k (m.no o)) (m.note o v) ds₁ (.ret r) w')) := by
  induction h with
  | here t w => intro o k r e₁ e₂; subst e₁; cases e₂
  | env e _ ih =>
    intro o k r e₁ e₂
    have ⟨v, hs, hv⟩ := ih o k r e₁ e₂
    exact ⟨v, .step e hs, hv⟩
  | @ran o' k' w a ds t' w' hg hm hc hrest _ =>
    intro o k r e₁ e₂
    cases e₁
    subst e₂
    exact ⟨w, .refl w, Or.inl ⟨a, ds, hg, hm, hc, rfl, hrest⟩⟩
  | @refused o' k' w ds t' w' hno hrest _ =>
    intro o k r e₁ e₂
    cases e₁
    subst e₂
    exact ⟨w, .refl w, Or.inr ⟨ds, hno, rfl, hrest⟩⟩

omit [DecidableEq κ] in
/-- After a return only the surroundings can move. -/
theorem steps_ret {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop} {t w ds t' w'}
    (h : StepsE m g E t w ds t' w') : ∀ a, t = .ret a → t' = .ret a ∧ ds = [] := by
  induction h with
  | here t w => intro a e; exact ⟨e, rfl⟩
  | env _ _ ih => exact ih
  | ran _ _ _ _ _ => intro a e; cases e
  | refused _ _ _ => intro a e; cases e

/-- Looks beside surroundings that keep the cells `P`: each look is shown
what stood at the start. -/
theorem looks_beside (held : κ → Prop) (dflt : ν) {g : κ ⊕ List (Write κ ν) → Bool}
    (hg : ∀ o, g o = true) {E : (κ → ν) → (κ → ν) → Prop} (P : κ → Prop)
    (rely : ∀ w v, E w v → ∀ c, P c → v c = w c) :
    ∀ (cs : List κ), (∀ c ∈ cs, P c) → ∀ (k : List ν → Term (StoreSig κ ν)) (w : κ → ν)
      {ds r w'}, StepsE (store held).toModel g E (looks dflt cs k) w ds (.ret r) w' →
      ∃ v ds₂, (∀ c, P c → v c = w c) ∧
        StepsE (store held).toModel g E (k (cs.map w)) v ds₂ (.ret r) w' := by
  intro cs
  induction cs with
  | nil => intro _ k w ds r w' h; exact ⟨w, ds, fun _ _ => rfl, h⟩
  | cons c cs ih =>
    intro hP k w ds r w' h
    have ⟨v₁, hs, hv⟩ := steps_call h _ _ r rfl rfl
    have keep₁ := star_keeps rely hs
    cases hv with
    | inl hran =>
      have ⟨a, ds₁, _, _, hc, _, hrest⟩ := hran
      have ea : a = Sum.inl (v₁ c) := hc
      subst ea
      have ⟨v₂, ds₂, keep₂, h₂⟩ :=
        ih (fun c' hc' => hP c' (List.mem_cons_of_mem _ hc')) _ _ hrest
      have h₃ : StepsE (store held).toModel g E (k (v₁ c :: cs.map v₁)) v₂ ds₂ (.ret r) w' := h₂
      have e₁ : v₁ c = w c := keep₁ c (hP c (List.mem_cons_self ..))
      have e₂ : cs.map v₁ = cs.map w :=
        List.map_congr_left (fun c' hc' => keep₁ c' (hP c' (List.mem_cons_of_mem _ hc')))
      rw [e₁, e₂] at h₃
      exact ⟨v₂, ds₂, fun c' hc' => (keep₂ c' hc').trans (keep₁ c' hc'), h₃⟩
    | inr href =>
      have ⟨_, hno, _, _⟩ := href
      have hno' : (g (Sum.inl c) && true) = false := hno
      rw [hg] at hno'
      exact absurd hno' (by decide)

/-- **A tool over finitely many cells is defined beside others, where
they keep its cells.** Take the tool of `tool_defined`, and surroundings
that keep the cells it reads and the cells it writes. Then every run of
"look at each, then one change" ends admitted, whatever else the
surroundings did meanwhile. Without the rely it is false: the change is
refused, as `compared_beside` says it must be. -/
theorem tool_defined_beside (held : κ → Prop) (dflt : ν)
    {E : (κ → ν) → (κ → ν) → Prop} (P : κ → Prop)
    (still : ∀ w v, E w v → ∀ c, P c → v c = w c)
    (cs : List κ) (hcs : ∀ c ∈ cs, P c)
    (f : List ν → List (Write κ ν)) (w : κ → ν)
    (named : ∀ x ∈ f (cs.map w), P x.cell) (ad : Admits held w (f (cs.map w)))
    {ds r w'}
    (h : StepsE (store held).toModel (fun _ => true) E
      (looks dflt cs (fun vs => Term.call (σ := StoreSig κ ν) (Sum.inr (f vs)) Term.ret))
      w ds (.ret r) w') :
    r = Sum.inr true := by
  have ⟨v, ds₂, keep, h₂⟩ := looks_beside held dflt (fun _ => rfl) P still cs hcs _ w h
  have ⟨v₁, hs, hv⟩ := steps_call h₂ _ _ r rfl rfl
  have keep₁ : ∀ c, P c → v₁ c = w c :=
    fun c hc => (star_keeps still hs c hc).trans (keep c hc)
  have ad₁ : Admits held v₁ (f (cs.map w)) :=
    ⟨fun x hx => ⟨(ad.1 x hx).1, (keep₁ x.cell (named x hx)).trans (ad.1 x hx).2⟩, ad.2⟩
  cases hv with
  | inl hran =>
    have ⟨a, ds₁, _, _, hc, _, hrest⟩ := hran
    have ⟨b, ha, hb⟩ : ∃ b, a = .inr b ∧ (b = true ↔ Admits held v₁ (f (cs.map w))) := hc
    have eb : b = true := hb.mpr ad₁
    subst eb
    subst ha
    exact Term.ret.inj (steps_ret hrest _ rfl).1
  | inr href =>
    have ⟨_, hno, _, _⟩ := href
    have hno' : (true && true) = false := hno
    exact absurd hno' (by decide)

/-- The machine beside others: it holds what the tool was shown, and the
world may move between two of its steps. -/
inductive DrivesE (m : Model σ W) (g : σ.Op → Bool) (E : W → W → Prop)
    (next : List σ.Obs → Step σ) (dflt : σ.Obs) :
    Nat → List σ.Obs → W → List (Did σ W) → Nat → List σ.Obs → W → Prop
  | here (n : Nat) (seen : List σ.Obs) (w : W) : DrivesE m g E next dflt n seen w [] n seen w
  | env {n seen w v ds n' seen' w'} : E w v → DrivesE m g E next dflt n seen v ds n' seen' w' → DrivesE m g E next dflt n seen w ds n' seen' w'
  | ran {n seen w o a ds n' seen' w'} : next seen = .ask o → g o = true → m.may w o = true →
      m.can o w a →
      DrivesE m g E next dflt n (seen ++ [m.shows o a]) (m.apply o a w) ds n' seen' w' →
      DrivesE m g E next dflt (n + 1) seen w (⟨o, m.shows o a, true, w⟩ :: ds) n' seen' w'
  | refused {n seen w o ds n' seen' w'} : next seen = .ask o → (g o && m.may w o) = false →
      DrivesE m g E next dflt n (seen ++ [m.no o]) (m.note o w) ds n' seen' w' →
      DrivesE m g E next dflt (n + 1) seen w (⟨o, m.no o, false, w⟩ :: ds) n' seen' w'

omit [DecidableEq κ] in
/-- **The machine beside others runs the term beside others**, to where
it was cut off. So every law of this section holds of the machine. -/
theorem drives_steps {m : Model σ W} {g : σ.Op → Bool} {E : W → W → Prop}
    {next : List σ.Obs → Step σ} {dflt : σ.Obs} {n seen w ds n' seen' w'}
    (h : DrivesE m g E next dflt n seen w ds n' seen' w') :
    StepsE m g E (unfold next dflt n seen) w ds (unfold next dflt n' seen') w' := by
  induction h with
  | here n seen w => exact .here _ _
  | env e _ ih => exact .env e ih
  | ran hn hg hm hc _ ih =>
    show StepsE m g E ((next _).term _) _ _ _ _
    rw [hn]; exact .ran hg hm hc ih
  | refused hn hno _ ih =>
    show StepsE m g E ((next _).term _) _ _ _ _
    rw [hn]; exact .refused hno ih

/-! ### Several agents

A pool of agents, each with the term it has left and a scope of its own.
One step is the world moving by itself, an agent appearing, or one line
of one agent, judged and performed in the world as it then is. Seen from
one agent, the lines of the others are its surroundings: so every law
above holds of every agent in every interleaving, with the others as its
rely. -/

/-- One line by anybody under a scope: what was asked, what was shown,
whether it ran, and the world after. -/
inductive Line (m : Model σ W) (g : σ.Op → Bool) : W → σ.Op → σ.Obs → Bool → W → Prop
  | ran {o w a} : g o = true → m.may w o = true → m.can o w a →
      Line m g w o (m.shows o a) true (m.apply o a w)
  | refused {o w} : (g o && m.may w o) = false → Line m g w o (m.no o) false (m.note o w)

omit [DecidableEq κ] in
/-- **What a line guarantees to everybody else.** A line under a scope
changes only cells that some operation of that scope writes, or that a
refusal marks. -/
theorem line_guarantee (M : Cells σ κ ν) {g : σ.Op → Bool} {w v : κ → ν} {o x b}
    (h : Line M.toModel g w o x b v) (c : κ)
    (unwritten : ∀ o, g o = true → ¬ M.writes o c) (unmarked : ∀ o, ¬ M.marks o c) :
    v c = w c := by
  cases h with
  | ran hg _ _ => exact M.frame _ _ _ c (unwritten _ hg)
  | refused _ => exact M.note_frame _ _ c (unmarked _)

variable {ι : Type} [DecidableEq ι]

def setAt (ts : ι → Option (Term σ)) (i : ι) (t : Term σ) : ι → Option (Term σ) :=
  fun j => if j = i then some t else ts j

/-- The lines of one agent in a pool's journal. -/
def mine (i : ι) : List (ι × Did σ W) → List (Did σ W)
  | [] => []
  | (j, d) :: ls => if j = i then d :: mine i ls else mine i ls

/-- A pool: who has which term left, and the world. Each line is labelled
with its agent. -/
inductive Pool (m : Model σ W) (g : ι → σ.Op → Bool) (E : W → W → Prop) :
    (ι → Option (Term σ)) → W → List (ι × Did σ W) → (ι → Option (Term σ)) → W → Prop
  | here (ts : ι → Option (Term σ)) (w : W) : Pool m g E ts w [] ts w
  | world {ts w v ls ts' w'} : E w v → Pool m g E ts v ls ts' w' → Pool m g E ts w ls ts' w'
  | born {ts w ls ts' w'} (j : ι) (t : Term σ) : ts j = none →
      Pool m g E (setAt ts j t) w ls ts' w' → Pool m g E ts w ls ts' w'
  | ran {ts w ls ts' w'} (i : ι) {o k a} : ts i = some (.call o k) → g i o = true → m.may w o = true →
      m.can o w a →
      Pool m g E (setAt ts i (k (m.shows o a))) (m.apply o a w) ls ts' w' →
      Pool m g E ts w ((i, ⟨o, m.shows o a, true, w⟩) :: ls) ts' w'
  | refused {ts w ls ts' w'} (i : ι) {o k} : ts i = some (.call o k) →
      (g i o && m.may w o) = false →
      Pool m g E (setAt ts i (k (m.no o))) (m.note o w) ls ts' w' →
      Pool m g E ts w ((i, ⟨o, m.no o, false, w⟩) :: ls) ts' w'

/-- The surroundings of one agent in a pool: the world's own moves, and
the lines of everybody else. -/
def Others (m : Model σ W) (g : ι → σ.Op → Bool) (E : W → W → Prop) (i : ι) (w v : W) : Prop :=
  E w v ∨ ∃ j, j ≠ i ∧ ∃ o x b, Line m (g j) w o x b v

omit [DecidableEq κ] in
/-- **A pool, seen from one agent, is a run beside others.** Its journal
is the lines labelled with it; its surroundings are the world's moves and
the lines of the others. -/
theorem pool_projects {m : Model σ W} {g : ι → σ.Op → Bool} {E : W → W → Prop} (i : ι)
    {ts w ls ts' w'} (h : Pool m g E ts w ls ts' w') :
    ∀ t, ts i = some t →
      ∃ t', ts' i = some t' ∧ StepsE m (g i) (Others m g E i) t w (mine i ls) t' w' := by
  induction h with
  | here ts w => intro t e; exact ⟨t, e, .here t w⟩
  | world e _ ih =>
    intro t et
    have ⟨t', e', hs⟩ := ih t et
    exact ⟨t', e', .env (Or.inl e) hs⟩
  | @born ts w ls ts' w' j tj hj _ ih =>
    intro t et
    have hne : i ≠ j := by
      intro e
      rw [e, hj] at et
      cases et
    exact ih t (by simp [setAt, hne, et])
  | @ran ts w ls ts' w' j o k a hj hg hm hc _ ih =>
    intro t et
    by_cases e : j = i
    · have hj' : ts i = some (.call o k) := e ▸ hj
      have hg' : g i o = true := e ▸ hg
      have et' : t = .call o k := Option.some.inj (et.symm.trans hj')
      have ⟨t', e', hs⟩ := ih (k (m.shows o a)) (by simp [setAt, e])
      have em : mine i ((j, (⟨o, m.shows o a, true, w⟩ : Did σ W)) :: ls) =
          ⟨o, m.shows o a, true, w⟩ :: mine i ls := by simp [mine, e]
      refine ⟨t', e', ?_⟩
      rw [et', em]
      exact .ran hg' hm hc hs
    · have hne : i ≠ j := fun h => e h.symm
      have ⟨t', e', hs⟩ := ih t (by simp [setAt, hne, et])
      have ho : Others m g E i w (m.apply o a w) := Or.inr ⟨j, e, o, _, true, .ran hg hm hc⟩
      have em : mine i ((j, (⟨o, m.shows o a, true, w⟩ : Did σ W)) :: ls) = mine i ls := by
        simp [mine, e]
      refine ⟨t', e', ?_⟩
      rw [em]
      exact .env ho hs
  | @refused ts w ls ts' w' j o k hj hno _ ih =>
    intro t et
    by_cases e : j = i
    · have hj' : ts i = some (.call o k) := e ▸ hj
      have hno' : (g i o && m.may w o) = false := e ▸ hno
      have et' : t = .call o k := Option.some.inj (et.symm.trans hj')
      have ⟨t', e', hs⟩ := ih (k (m.no o)) (by simp [setAt, e])
      have em : mine i ((j, (⟨o, m.no o, false, w⟩ : Did σ W)) :: ls) =
          ⟨o, m.no o, false, w⟩ :: mine i ls := by simp [mine, e]
      refine ⟨t', e', ?_⟩
      rw [et', em]
      exact .refused hno' hs
    · have hne : i ≠ j := fun h => e h.symm
      have ⟨t', e', hs⟩ := ih t (by simp [setAt, hne, et])
      have ho : Others m g E i w (m.note o w) := Or.inr ⟨j, e, o, _, false, .refused hno⟩
      have em : mine i ((j, (⟨o, m.no o, false, w⟩ : Did σ W)) :: ls) = mine i ls := by
        simp [mine, e]
      refine ⟨t', e', ?_⟩
      rw [em]
      exact .env ho hs

omit [DecidableEq κ] [DecidableEq ι] in
/-- **Others whose scopes do not write a cell keep it.** With
`pool_projects` and `frame_beside`: a child whose scope writes nothing of
its parent's leaves the parent's cells as they were, in every
interleaving. -/
theorem others_keep (M : Cells σ κ ν) {g : ι → σ.Op → Bool} {E : (κ → ν) → (κ → ν) → Prop}
    (i : ι) (c : κ) (rely : ∀ w v, E w v → v c = w c)
    (apart : ∀ j, j ≠ i → ∀ o, g j o = true → ¬ M.writes o c) (unmarked : ∀ o, ¬ M.marks o c) :
    ∀ w v, Others M.toModel g E i w v → v c = w c := by
  intro w v h
  cases h with
  | inl e => exact rely w v e
  | inr h =>
    have ⟨j, hj, o, x, b, hl⟩ := h
    exact line_guarantee M hl c (apart j hj) unmarked

/-! ## Instances

Ground cases, so that a definition cannot change while every law still
checks. -/

/-- A world of numbers: the operation `true` is passed, `false` is not;
the world answers its own value and then counts one up. -/
def toy : Model ⟨Bool, Nat, Nat⟩ Nat :=
  ⟨fun _ o => o, fun _ w a => a = w, fun _ _ w => w + 1, fun _ a => a, fun _ => 0, fun _ w => w⟩

/-- A pass counts up and a refusal does not. -/
theorem case_pass_then_refuse : Runs toy (fun _ => true) (.call true fun a => .call false fun b => .ret (a + b)) 5
    [⟨true, 5, true, 5⟩, ⟨false, 0, false, 6⟩] 5 6 :=
  .ran rfl rfl rfl (.refused rfl (.ret _ _))

/-- A denied operation cannot appear as performed. -/
theorem case_no_unjudged : ¬ Runs toy (fun _ => true) (.call false fun a => .ret a) 5 [⟨false, 5, true, 5⟩] 5 6 := by
  intro h; cases h with
  | ran _ hm _ _ => cases hm

/-- Resume feeds the first observation to the continuation. -/
theorem case_resume_pass : resume (.call true fun a => .call false fun b => .ret (a + b) : Term ⟨Bool, Nat, Nat⟩)
    [(5, true)] = (.call false fun b => .ret (5 + b)) := rfl

/-- A refusal also advances the term. -/
theorem case_resume_refusal : resume (.call false fun a => .ret a : Term ⟨Bool, Nat, Nat⟩) [(0, false)] = .ret 0 := rfl

/-- A process that shows nothing of what it did: two runs shown alike end
in two worlds. What is shown does not fix the world. -/
def hidden : Model ⟨Unit, Nat, Unit⟩ Nat :=
  ⟨fun _ _ => true, fun _ _ _ => True, fun _ a _ => a, fun _ _ => (), fun _ => (), fun _ w => w⟩

/-- Equal observations need not mean equal effects. -/
theorem case_hidden_effect : Runs hidden (fun _ => true) (.call () fun _ => .ret ()) 0 [⟨(), (), true, 0⟩] () 1 ∧
    Runs hidden (fun _ => true) (.call () fun _ => .ret ()) 0 [⟨(), (), true, 0⟩] () 2 :=
  ⟨Runs.ran (m := hidden) (a := (1 : Nat)) rfl rfl trivial (.ret _ _),
   Runs.ran (m := hidden) (a := (2 : Nat)) rfl rfl trivial (.ret _ _)⟩

/-- A judge that passes nothing and counts its refusals. -/
def counting : Model ⟨Unit, Nat, Nat⟩ Nat :=
  ⟨fun _ _ => false, fun _ _ _ => True, fun _ _ w => w, fun _ a => a, fun _ => 0, fun _ w => w + 1⟩

/-- The refusal itself advances a counting judge. -/
theorem case_refusal_note : Runs counting (fun _ => true) (.call () fun a => .ret a) 0 [⟨(), 0, false, 0⟩] 0 1 :=
  .refused rfl (.ret _ _)

/-- A tool of one operation, as a function, and the machine driving it. -/
def once : List Nat → Step ⟨Bool, Nat, Nat⟩
  | [] => .ask true
  | x :: _ => .done x

/-- A one-operation tool returns the number shown. -/
theorem case_machine_pass : Drives toy (fun _ => true) once 0 2 [] 5 [⟨true, 5, true, 5⟩] 5 6 :=
  .ran rfl rfl rfl rfl (.done rfl)

/-- The tool cannot return a different number. -/
theorem case_machine_answer : ¬ Drives toy (fun _ => true) once 0 2 [] 5 [⟨true, 5, true, 5⟩] 7 6 := by
  intro h
  cases h with
  | ran hn _ _ hc hrest =>
    cases hn
    cases hc
    cases hrest with
    | done hd => cases hd

/-- A move over a file that is in the way is no change. -/
theorem case_target_occupied : ¬ ∃ w', Changes (fun _ => True) (fun _ : Bool => (3 : Nat))
    ((Form.move true false 3).writes 0) w' := by
  intro ⟨w', h⟩
  have := (move_two_cells h).2.1
  simp at this

/-- A move and a write of its source in one call name a cell twice. -/
theorem case_repeated_source : ¬ ∃ w', Changes (fun _ => True) (fun c : Bool => if c then (3 : Nat) else 0)
    (writesOf 0 [Form.move true false 3, Form.put true 3 4]) w' := by
  intro ⟨w', h⟩
  have := h.1.2
  simp [writesOf, Form.writes, Distinct] at this

/-- A move cut off after its first write: the bytes are at the target. -/
theorem case_destination_first : (((Form.move true false (3 : Nat)).writes 0).take 1).foldl put
    (fun c : Bool => if c then 3 else 0) false = 3 := rfl

/-- The next ordinal, by a rule: the value is not in the call. -/
theorem case_rule_increment : [(⟨true, fun _ => True, (· + 1)⟩ : Rewrite Bool Nat)].foldl rput (fun _ => 4) true = 5 := rfl

/-- A rule whose want does not hold of the value found is no change. -/
theorem case_rule_want : ¬ ∃ w', Rewrites (fun _ => True) (fun _ : Bool => (0 : Nat))
    [⟨true, (· = 1), (· + 1)⟩] w' := by
  intro ⟨w', h⟩
  have := (h.1.1 _ (List.mem_cons_self ..)).2
  simp at this

/-- A command observation grants only named credit. -/
theorem case_credit : admitsNamed (observed 4) 4 = true ∧ admitsWhole (observed 4) 4 = false ∧
    admitsNamed .lost 4 = false ∧ admitsWhole (.whole 4) 4 = true := by decide

/-- The file with the same bytes, written in between: a look is shown the
same. With the generation shown it would not be. -/
theorem case_same_bytes : Runs bytesOnly (fun _ => true) (.call none fun a => .ret a) (7, 0) [⟨none, 7, true, (7, 0)⟩] 7 (7, 0) ∧
    Runs bytesOnly (fun _ => true) (.call none fun a => .ret a) (7, 3) [⟨none, 7, true, (7, 3)⟩] 7 (7, 3) :=
  ⟨.ran rfl rfl rfl (.ret _ _), .ran rfl rfl rfl (.ret _ _)⟩

/-- A box of one cell: a process that leaves the other cell alone. -/
theorem case_process_box : Boxed (fun c : Bool => c = true) (fun (w w' : Bool → Nat) => w' false = w false) := by
  intro w w' h c hc
  cases c with
  | false => exact h
  | true => exact absurd rfl hc

/-- One permitted operation is within the bound. -/
theorem case_within_one : Within (fun o => o = true) (.call true fun a => .ret a : Term ⟨Bool, Nat, Nat⟩) :=
  ⟨rfl, fun _ => trivial⟩

/-- A later forbidden operation breaks the bound. -/
theorem case_outside_tail : ¬ Within (fun o => o = true)
    (.call true fun _ => .call false fun a => .ret a : Term ⟨Bool, Nat, Nat⟩) := by
  intro h; exact Bool.noConfusion (h.2 0).1

/-- Two unit operations fit in two units. -/
theorem case_cost_two : Costs (fun _ => 1) (.call true fun _ => .call false fun a => .ret a : Term ⟨Bool, Nat, Nat⟩) 2 :=
  ⟨by decide, fun _ => ⟨by decide, fun _ => trivial⟩⟩

/-- One unit does not cover the second call. -/
theorem case_cost_short : ¬ Costs (fun _ => 1)
    (.call true fun _ => .call false fun a => .ret a : Term ⟨Bool, Nat, Nat⟩) 1 := by
  intro h; exact absurd (h.2 0).1 (by decide)

/-- A held cell with the expected value can be written. -/
theorem case_single_write : Changes (fun _ => True) (fun _ : Bool => (0 : Nat)) [⟨true, 0, 7⟩]
    (fun c => if c = true then 7 else 0) := by
  refine ⟨⟨?_, ?_⟩, rfl⟩
  · intro x hx; simp at hx; subst hx; exact ⟨trivial, rfl⟩
  · simp [Distinct]

/-- A preimage that does not stand there. -/
theorem case_wrong_preimage : ¬ ∃ w', Changes (fun _ => True) (fun _ : Bool => (0 : Nat)) [⟨true, 1, 7⟩] w' := by
  intro ⟨w', h⟩
  have := change_cas h ⟨true, 1, 7⟩ (List.mem_cons_self ..)
  simp at this

/-- A cell that is not held. -/
theorem case_outside_grant : ¬ ∃ w', Changes (fun c : Bool => c = false) (fun _ => (0 : Nat)) [⟨true, 0, 7⟩] w' := by
  intro ⟨w', h⟩
  have := (h.1.1 ⟨true, 0, 7⟩ (List.mem_cons_self ..)).1
  simp at this

/-- A cell named twice. -/
theorem case_duplicate : ¬ ∃ w', Changes (fun _ => True) (fun _ : Bool => (0 : Nat))
    [⟨true, 0, 7⟩, ⟨true, 0, 8⟩] w' := by
  intro ⟨w', h⟩
  have := h.1.2
  simp [Distinct] at this

/-- A store with rules computes: the next ordinal. -/
theorem case_rule_store : (rstore (fun _ : Bool => True)).apply (.inr [⟨true, fun _ => True, (· + 1)⟩])
    (.inr true) (fun _ => (4 : Nat)) true = 5 := rfl

/-- Beside others: the world counts one up by itself, then the line runs
in the world as it then is. -/
theorem case_beside_step : StepsE toy (fun _ => true) (fun w v => v = w + 1) (.call true fun a => .ret a) 5
    [⟨true, 6, true, 6⟩] (.ret 6) 7 :=
  .env rfl (.ran rfl rfl rfl (.here _ _))

/-- Cut off: the term that is left is in the result. -/
theorem case_cut : StepsE toy (fun _ => true) (fun _ _ => False)
    (.call true fun a => .call true fun b => .ret (a + b)) 5
    [⟨true, 5, true, 5⟩] (.call true fun b => .ret (5 + b)) 6 :=
  .ran rfl rfl rfl (.here _ _)

/-- An external step before the request changes what the machine observes. -/
theorem case_machine_beside : DrivesE toy (fun _ => true) (fun w v => v = w + 1) once 0 2 [] 5
    [⟨true, 6, true, 6⟩] 1 [6] 7 :=
  .env rfl (.ran rfl rfl rfl rfl (.here _ _ _))

/-- A pool of two: the second agent's line is the first one's surroundings. -/
theorem case_pool_step : Pool toy (fun (_ : Bool) _ => true) (fun _ _ => False)
    (fun i => if i then some (.call true fun a => .ret a) else some (.ret 0)) 5
    [(true, ⟨true, 5, true, 5⟩)]
    (setAt (fun i => if i then some (.call true fun a => .ret a) else some (.ret 0)) true (.ret 5)) 6 :=
  .ran true rfl rfl rfl rfl (.here _ _)

end Calculus.Term
