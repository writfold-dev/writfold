import Term

/-!
# A script looks and proposes: `compose` as a derived form

A draft beside `docs/rfcs/2026-12-27-a-script-looks-and-proposes.md`. It
builds on the harness calculus (`Term.lean`: `Term`, `Runs`, `sound`,
`Cells`) and defines no relation of steps of its own: `compose` is a
function from a term to a term, and the one driver runs it. No `sorry`.

A script is any term. `record` elaborates it: a look is asked for as the
script asks for it; anything else is not asked for, is answered `later`,
and is kept in order. `compose` ends with the script's result and what
was kept: the proposal. Taking a proposal is another call and is not in
this file.

`Kept` says what a script asks for by itself, along the path that the
answers to its looks choose: its effects in order, and its result.

1. `record_runs`: a run of an elaborated script is looks, then the rest
   on exactly what the script keeps along the answers it was shown; a
   relation that every look keeps holds up to the hand-over.
2. `compose_runs`: every line of a run of `compose` is a look; its result
   is the script's result and the script's effects, all of them, in
   order; a relation every look keeps holds from the first world to the
   last.
3. `compose_changes_nothing`: a cell that no look writes or marks is,
   after any run of `compose`, as it was.
4. `compose_adds_no_authority`: `sound`, said of a script.
5. `toy_proposal`: a ground case.
-/

namespace Calculus.Compose
open Calculus.Term

variable {σ : Sig} {W : Type}

/-- What a script asks for by itself: given the answers to its looks, the
effects it asks for, in order, and its result. An effect is answered
`later`: its answer is not known to the script. -/
inductive Kept (look : σ.Op → Bool) (later : σ.Op → σ.Obs) :
    Term σ → List σ.Obs → List σ.Op → σ.Obs → Prop
  | ret (a : σ.Obs) : Kept look later (.ret a) [] [] a
  | look {o k v vs es a} : look o = true → Kept look later (k v) vs es a →
      Kept look later (.call o k) (v :: vs) es a
  | effect {o k vs es a} : look o = false → Kept look later (k (later o)) vs es a →
      Kept look later (.call o k) vs (o :: es) a

/-- Elaborate a script. A look is asked for. Any other operation is not
asked for: the script is answered `later o` and the operation is kept. -/
def record (look : σ.Op → Bool) (later : σ.Op → σ.Obs) :
    Term σ → List σ.Op → (List σ.Op → σ.Obs → Term σ) → Term σ
  | .ret a, acc, rest => rest acc.reverse a
  | .call o k, acc, rest =>
    match look o with
    | true => .call o (fun a => record look later (k a) acc rest)
    | false => record look later (k (later o)) (o :: acc) rest

/-- `compose`: the script's looks, and then its result with what it kept. -/
def compose (look : σ.Op → Bool) (later : σ.Op → σ.Obs) (pack : σ.Obs → List σ.Op → σ.Obs)
    (t : Term σ) : Term σ :=
  record look later t [] (fun plan a => .ret (pack a plan))

/-- **Looks first, and nothing lost.** A run of an elaborated script is a
run of looks and then a run of the rest, on what the script keeps along
the answers those looks were shown. `Q` is any relation between worlds
that every look keeps, run or refused. -/
theorem record_runs {m : Model σ W} {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} (Q : W → W → Prop) (refl : ∀ w, Q w w)
    (trans : ∀ a b c, Q a b → Q b c → Q a c)
    (ran : ∀ o a w, look o = true → Q w (m.apply o a w))
    (noted : ∀ o w, look o = true → Q w (m.note o w))
    {rest : List σ.Op → σ.Obs → Term σ} :
    ∀ (t : Term σ) (acc : List σ.Op) {w ds r w'},
      Runs m g (record look later t acc rest) w ds r w' →
      ∃ ds₁ es a w₁ ds₂, ds = ds₁ ++ ds₂ ∧ (∀ d ∈ ds₁, look d.op = true) ∧
        Kept look later t (ds₁.map (·.shown)) es a ∧ Q w w₁ ∧
        Runs m g (rest (acc.reverse ++ es) a) w₁ ds₂ r w' := by
  intro t
  induction t with
  | ret a =>
    intro acc w ds r w' h
    exact ⟨[], [], a, w, ds, rfl, (fun d hd => by cases hd), .ret a, refl w,
      by simpa [record] using h⟩
  | call o k ih =>
    intro acc w ds r w' h
    cases hl : look o with
    | true =>
      simp only [record, hl] at h
      cases h with
      | ran _ _ _ hrest =>
        have ⟨ds₁, es, a', w₁, ds₂, he, hlk, hk, hq, hr⟩ := ih _ acc hrest
        refine ⟨_ :: ds₁, es, a', w₁, ds₂, by rw [he]; rfl, ?_, .look hl hk,
          trans _ _ _ (ran o _ w hl) hq, hr⟩
        intro d hd
        cases hd with
        | head => exact hl
        | tail _ hd => exact hlk d hd
      | refused _ hrest =>
        have ⟨ds₁, es, a', w₁, ds₂, he, hlk, hk, hq, hr⟩ := ih _ acc hrest
        refine ⟨_ :: ds₁, es, a', w₁, ds₂, by rw [he]; rfl, ?_, .look hl hk,
          trans _ _ _ (noted o w hl) hq, hr⟩
        intro d hd
        cases hd with
        | head => exact hl
        | tail _ hd => exact hlk d hd
    | false =>
      simp only [record, hl] at h
      have ⟨ds₁, es, a', w₁, ds₂, he, hlk, hk, hq, hr⟩ := ih _ (o :: acc) h
      exact ⟨ds₁, o :: es, a', w₁, ds₂, he, hlk, .effect hl hk, hq,
        by simpa using hr⟩

/-- **A script only looks.** Every line of a run of `compose` is a look.
Its result is the script's own result with the script's own effects, all
of them, in order, along the answers it was shown. A relation that every
look keeps holds from the first world to the last. -/
theorem compose_runs {m : Model σ W} {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} {pack : σ.Obs → List σ.Op → σ.Obs}
    (Q : W → W → Prop) (refl : ∀ w, Q w w) (trans : ∀ a b c, Q a b → Q b c → Q a c)
    (ran : ∀ o a w, look o = true → Q w (m.apply o a w))
    (noted : ∀ o w, look o = true → Q w (m.note o w))
    {t w ds r w'} (h : Runs m g (compose look later pack t) w ds r w') :
    (∀ d ∈ ds, look d.op = true) ∧ Q w w' ∧
      ∃ es a, r = pack a es ∧ Kept look later t (ds.map (·.shown)) es a := by
  have ⟨ds₁, es, a, w₁, ds₂, he, hlk, hk, hq, hr⟩ :=
    record_runs (m := m) Q refl trans ran noted t [] h
  simp only [List.reverse_nil, List.nil_append] at hr
  cases hr
  simp only [List.append_nil] at he
  subst he
  exact ⟨hlk, hq, es, a, rfl, hk⟩

variable {κ ν : Type}

/-- **A script changes nothing.** A cell that no look writes and no
refused look marks is, after any run of `compose`, as it was: whether the
script ended, failed or was cut off, there is nothing to take back. -/
theorem compose_changes_nothing (M : Cells σ κ ν) {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} {pack : σ.Obs → List σ.Op → σ.Obs} (c : κ)
    (quiet : ∀ o, look o = true → ¬ M.writes o c ∧ ¬ M.marks o c)
    {t w ds r w'} (h : Runs M.toModel g (compose look later pack t) w ds r w') :
    w' c = w c :=
  (compose_runs (m := M.toModel) (fun w v => v c = w c) (fun _ => rfl)
    (fun _ _ _ h₁ h₂ => h₂.trans h₁)
    (fun o a w hl => M.frame o a w c (quiet o hl).1)
    (fun o w hl => M.note_frame o w c (quiet o hl).2) h).2.1

/-- **No authority of its own.** Every line of a script that ran was
passed by the scope and by the judge in the world it ran in: `sound`,
because a script is a term. -/
theorem compose_adds_no_authority {m : Model σ W} {g : σ.Op → Bool} {look : σ.Op → Bool}
    {later : σ.Op → σ.Obs} {pack : σ.Obs → List σ.Op → σ.Obs}
    {t w ds r w'} (h : Runs m g (compose look later pack t) w ds r w') :
    ∀ d ∈ ds, d.ran = true → g d.op = true ∧ m.may d.before d.op = true :=
  fun d hd hran => ⟨(sound h d hd hran).1, (sound h d hd hran).2.1⟩

/-- A ground case. Operations below 10 are looks. A script that asks for
1, 20, 2, 30 whatever it is shown looks at 1 and 2 and keeps 20 and 30. -/
abbrev toy : Sig := ⟨Nat, Nat, Nat⟩

def straight (r : Nat) : List Nat → Term toy
  | [] => .ret r
  | o :: os => .call o (fun _ => straight r os)

theorem toy_proposal :
    record (σ := toy) (fun o => Nat.blt o 10) (fun _ => (0 : Nat)) (straight 7 [1, 20, 2, 30]) []
      (fun plan a => straight a plan) = straight 7 [1, 2, 20, 30] := rfl

end Calculus.Compose
