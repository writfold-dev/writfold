import Term

/-!
# A script looks and proposes: `compose` as a derived form

A draft beside `docs/rfcs/2026-12-27-a-script-looks-and-proposes.md`. It
builds on the harness calculus (`Term.lean`: `Term`, `Runs`, `Plan`,
`plan_exact`, `sound`, `Cells`) and defines no relation of steps of its
own: `compose` is a function from a term to a term, and the one driver
runs it. No axioms, no `sorry`.

A script is any term. `record` elaborates it: a look is asked for as the
script asks for it; anything else is not asked for, is answered `later`,
and is kept in order. What is kept is the plan. `compose` then asks one
question about the whole plan, and asks for its operations only after a
yes.

1. `record_runs`: a run of an elaborated script is looks, then the rest;
   a relation that every look keeps holds up to the hand-over.
2. `compose_runs`: looks; then nothing, if nothing was kept; else one
   question about the plan and, after a yes that ran, exactly the plan,
   in order; after anything else, nothing.
3. `looks_change_nothing`: a cell that no look writes or marks is, at the
   hand-over, as it was. A script that is cut off before its question
   left such a cell alone, so running it again repeats no effect.
4. `compose_adds_no_authority`: `sound`, said of a script.
5. `toy_plan`: the plan is the effects asked for, all of them, in order.
-/

namespace Calculus.Compose
open Calculus.Term

variable {σ : Sig} {W : Type}

/-- The term that asks for a list of operations, whatever it is shown. -/
def asks (r : σ.Obs) : List σ.Op → Term σ
  | [] => .ret r
  | o :: os => .call o (fun _ => asks r os)

theorem asks_plan (r : σ.Obs) : ∀ os : List σ.Op, Plan (asks r os) os
  | [] => .ret r
  | _ :: os => .call (fun _ => asks_plan r os)

/-- Elaborate a script. A look is asked for. Any other operation is not
asked for: the script is answered `later o` and the operation is kept. -/
def record (look : σ.Op → Bool) (later : σ.Op → σ.Obs) :
    Term σ → List σ.Op → (List σ.Op → σ.Obs → Term σ) → Term σ
  | .ret a, acc, rest => rest acc.reverse a
  | .call o k, acc, rest =>
    match look o with
    | true => .call o (fun a => record look later (k a) acc rest)
    | false => record look later (k (later o)) (o :: acc) rest

/-- `compose`: the script's looks, one question about the plan it left,
and the plan after a yes. -/
def compose (look : σ.Op → Bool) (later : σ.Op → σ.Obs) (ask : List σ.Op → σ.Op)
    (yes : σ.Obs → Bool) (t : Term σ) : Term σ :=
  record look later t [] (fun plan r =>
    match plan with
    | [] => .ret r
    | _ :: _ => .call (ask plan) (fun v =>
        match yes v with
        | true => asks r plan
        | false => .ret r))

/-- **Looks first.** A run of an elaborated script is a run of looks and
then a run of the rest on the plan that was kept. `Q` is any relation
between worlds that every look keeps, run or refused. -/
theorem record_runs {m : Model σ W} {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} (Q : W → W → Prop) (refl : ∀ w, Q w w)
    (trans : ∀ a b c, Q a b → Q b c → Q a c)
    (ran : ∀ o a w, look o = true → Q w (m.apply o a w))
    (noted : ∀ o w, look o = true → Q w (m.note o w))
    {rest : List σ.Op → σ.Obs → Term σ} :
    ∀ (t : Term σ) (acc : List σ.Op) {w ds r w'},
      Runs m g (record look later t acc rest) w ds r w' →
      ∃ ds₁ plan a w₁ ds₂, ds = ds₁ ++ ds₂ ∧ (∀ d ∈ ds₁, look d.op = true) ∧ Q w w₁ ∧
        Runs m g (rest plan a) w₁ ds₂ r w' := by
  intro t
  induction t with
  | ret a =>
    intro acc w ds r w' h
    exact ⟨[], acc.reverse, a, w, ds, rfl, (fun d hd => by cases hd), refl w, h⟩
  | call o k ih =>
    intro acc w ds r w' h
    cases hl : look o with
    | true =>
      simp only [record, hl] at h
      cases h with
      | ran _ _ _ hrest =>
        have ⟨ds₁, plan, a', w₁, ds₂, he, hlk, hq, hr⟩ := ih _ acc hrest
        refine ⟨_ :: ds₁, plan, a', w₁, ds₂, by rw [he]; rfl, ?_, trans _ _ _ (ran o _ w hl) hq, hr⟩
        intro d hd
        cases hd with
        | head => exact hl
        | tail _ hd => exact hlk d hd
      | refused _ hrest =>
        have ⟨ds₁, plan, a', w₁, ds₂, he, hlk, hq, hr⟩ := ih _ acc hrest
        refine ⟨_ :: ds₁, plan, a', w₁, ds₂, by rw [he]; rfl, ?_, trans _ _ _ (noted o w hl) hq, hr⟩
        intro d hd
        cases hd with
        | head => exact hl
        | tail _ hd => exact hlk d hd
    | false =>
      simp only [record, hl] at h
      exact ih _ (o :: acc) h

/-- **Nothing before the question, and the plan or nothing after it.** A
run of `compose` is looks; then, if the script kept nothing, the end;
else one question about the plan. After a yes, which only a question that
ran can show, the journal's rest is exactly the plan, in order. After
anything else there is no rest. `no_is_no`: a refused question is no yes. -/
theorem compose_runs {m : Model σ W} {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} {ask : List σ.Op → σ.Op} {yes : σ.Obs → Bool}
    (no_is_no : ∀ o, yes (m.no o) = false)
    {t w ds r w'} (h : Runs m g (compose look later ask yes t) w ds r w') :
    ∃ ds₁ plan ds₂, (∀ d ∈ ds₁, look d.op = true) ∧
      ((plan = [] ∧ ds = ds₁) ∨
        ∃ q, ds = ds₁ ++ q :: ds₂ ∧ q.op = ask plan ∧
          ((q.ran = true ∧ yes q.shown = true ∧ ds₂.map (·.op) = plan) ∨
            (yes q.shown = false ∧ ds₂ = []))) := by
  have ⟨ds₁, plan, a, w₁, ds₂, he, hlk, _, hr⟩ :=
    record_runs (m := m) (fun _ _ => True) (fun _ => trivial) (fun _ _ _ _ _ => trivial)
      (fun _ _ _ _ => trivial) (fun _ _ _ => trivial) t [] h
  cases plan with
  | nil =>
    cases hr
    exact ⟨ds₁, [], [], hlk, .inl ⟨rfl, by simpa using he⟩⟩
  | cons p ps =>
    simp only at hr
    cases hr with
    | @ran _ _ _ b ds₃ _ _ _ _ _ hrest =>
      cases hy : yes (m.shows (ask (p :: ps)) b) with
      | true =>
        simp only [hy] at hrest
        exact ⟨ds₁, p :: ps, ds₃, hlk, .inr ⟨_, he, rfl,
          .inl ⟨rfl, hy, plan_exact hrest (asks_plan _ _)⟩⟩⟩
      | false =>
        simp only [hy] at hrest
        cases hrest
        exact ⟨ds₁, p :: ps, [], hlk, .inr ⟨_, he, rfl, .inr ⟨hy, rfl⟩⟩⟩
    | refused _ hrest =>
      have hy := no_is_no (ask (p :: ps))
      simp only [hy] at hrest
      cases hrest
      exact ⟨ds₁, p :: ps, [], hlk, .inr ⟨_, he, rfl, .inr ⟨hy, rfl⟩⟩⟩

variable {κ ν : Type}

/-- **Looks change nothing.** A cell that no look writes and no refused
look marks is, when the script hands over, as it was when it began. So a
script that is cut off before its question has left such a cell alone. -/
theorem looks_change_nothing (M : Cells σ κ ν) {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} {rest : List σ.Op → σ.Obs → Term σ} (c : κ)
    (quiet : ∀ o, look o = true → ¬ M.writes o c ∧ ¬ M.marks o c)
    {t acc w ds r w'} (h : Runs M.toModel g (record look later t acc rest) w ds r w') :
    ∃ ds₁ plan a w₁ ds₂, ds = ds₁ ++ ds₂ ∧ (∀ d ∈ ds₁, look d.op = true) ∧ w₁ c = w c ∧
      Runs M.toModel g (rest plan a) w₁ ds₂ r w' :=
  record_runs (m := M.toModel) (fun w v => v c = w c) (fun _ => rfl)
    (fun _ _ _ h₁ h₂ => h₂.trans h₁)
    (fun o a w hl => M.frame o a w c (quiet o hl).1)
    (fun o w hl => M.note_frame o w c (quiet o hl).2) t acc h

/-- **No authority of its own.** Every line of a script that ran was
passed by the scope and by the judge in the world it ran in: `sound`,
because a script is a term. -/
theorem compose_adds_no_authority {m : Model σ W} {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} {ask : List σ.Op → σ.Op} {yes : σ.Obs → Bool}
    {t w ds r w'} (h : Runs m g (compose look later ask yes t) w ds r w') :
    ∀ d ∈ ds, d.ran = true → g d.op = true ∧ m.may d.before d.op = true :=
  fun d hd hran => ⟨(sound h d hd hran).1, (sound h d hd hran).2.1⟩

/-- **Nothing is lost and nothing is moved.** Operations below 10 are
looks. A script that asks for 1, 20, 2, 30 looks at 1 and 2 and keeps 20
and 30, in that order. -/
abbrev toy : Sig := ⟨Nat, Nat, Nat⟩

theorem toy_plan :
    record (σ := toy) (fun o => Nat.blt o 10) (fun _ => (0 : Nat))
      (asks (σ := toy) (0 : Nat) [(1 : Nat), 20, 2, 30]) [] (fun plan _ => asks (σ := toy) (0 : Nat) plan)
      = asks (σ := toy) (0 : Nat) [(1 : Nat), 2, 20, 30] := rfl

end Calculus.Compose
