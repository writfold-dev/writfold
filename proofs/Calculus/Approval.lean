import Calculus.Word
/-!
# What proceeds, what asks, and what an operator's answer can do (#544)

`docs/rfcs/2026-12-18-operator-decisions.md`. A call's effects each have a
standing (held, to be asked about, off); the mode can only add questions;
an effect outside the sandbox is never held. A call passes only when its
site passed and every effect it needs is held. The operator's answer can
pass an `ask` and nothing else: a rule's deny stays a deny. A session
approval covers a later call only when the command is one plain argv, the
approval's words are a non-empty prefix of it and its reach is the same.
An owed step the operator allowed once stays owed until its rule passes by
itself (`docs/rfcs/2026-12-18-harness-final-design.md`).
-/
namespace Calculus.Approval

inductive Standing where
  | held | ask | off
  deriving DecidableEq

inductive Mode where
  | auto | confirm
  deriving DecidableEq

/-- Reading; changing the work tree inside the sandbox; one local commit
made by the host; anything further that stays contained; anything outside. -/
inductive Class where
  | observe | change | commit | reach | outside
  deriving DecidableEq

inductive Answer where
  | once | session | refuse
  deriving DecidableEq

inductive Reach where
  | network | outside
  deriving DecidableEq

/-- How strict a standing is: held is the loosest, off the strictest. -/
def Standing.rank : Standing → Nat
  | .held => 0
  | .ask => 1
  | .off => 2

/-- The standing when a project file and the operator each say one: the
stricter of the two. -/
def effective (project operator : Standing) : Standing :=
  if project.rank ≤ operator.rank then operator else project

/-- Whether a project file may declare this standing. -/
def projectOk (declared : Standing) : Bool := decide (declared ≠ .held)

/-- What a standing decides. -/
def Standing.decision : Standing → Decision
  | .held => .pass
  | .ask => .ask
  | .off => .deny

/-- The effective standing: a mode may add a question, never remove one. -/
def standing (m : Mode) (c : Class) (declared : Standing) : Standing :=
  match c, m, declared with
  | .outside, _, .held => .ask
  | .change, .confirm, .held => .ask
  | .commit, .confirm, .held => .ask
  | _, _, s => s

/-- With no operator present a question is a deny. -/
def hold (d : Decision) (present : Bool) : Decision :=
  if d = .ask ∧ present = false then .deny else d

/-- The site's decision joined with every effect's standing; with no
operator present a question is a deny. -/
def need (site : Decision) (stands : List Standing) (present : Bool) : Decision :=
  hold (stands.foldl (fun acc s => Decision.join acc s.decision) site) present

/-- What an answer does to a decision. -/
def settle (d : Decision) (a : Option Answer) : Decision :=
  match d, a with
  | .deny, _ => .deny
  | .pass, _ => .pass
  | .ask, some .once => .pass
  | .ask, some .session => .pass
  | .ask, some .refuse => .deny
  | .ask, none => .ask

/-- `a` is the first words of `b`, word for word. -/
def isPrefix : List Nat → List Nat → Bool
  | [], _ => true
  | _ :: _, [] => false
  | x :: xs, y :: ys => x == y && isPrefix xs ys

/-- Whether a session approval (given for a reach and some words) covers a
call of a reach whose command is `argv`, or is not one plain argv. -/
def covers (granted : Reach) (words : List Nat) (call : Reach) (argv : Option (List Nat)) : Bool :=
  match argv with
  | none => false
  | some a => !words.isEmpty && decide (granted = call) && isPrefix words a

/-- An owed step of a turn. -/
inductive Owed where
  | clear | owing | passed
  deriving DecidableEq

/-- An approval turns `owing` into `passed`, never into `clear`. -/
def approve (s : Owed) (a : Option Answer) : Owed :=
  match s, a with
  | .owing, some .once => .passed
  | .owing, some .session => .passed
  | _, _ => s

/-- The step after its rule was judged again with no approval. -/
def renew (s : Owed) (met : Bool) : Owed :=
  match s with
  | .clear => .clear
  | .owing => if met then .clear else .owing
  | .passed => if met then .clear else .passed

/-- Only a cleared step lets the turn settle. -/
def settled : Owed → Bool
  | .clear => true
  | _ => false

/-- Whether the rule's requirement is met after an answer: an answer records
no witness. -/
def metAfter (met : Bool) (_ : Option Answer) : Bool := met

/-! ## Standing and need -/

/-- In auto mode an effect inside the sandbox keeps its declared standing. -/
theorem auto_is_standing (c : Class) (s : Standing) (h : c ≠ .outside) :
    standing .auto c s = s := by
  cases c <;> cases s <;> simp_all [standing]

/-- A mode can only add questions. -/
theorem mode_never_loosens (m : Mode) (c : Class) (s : Standing) :
    Decision.join s.decision (standing m c s).decision = (standing m c s).decision := by
  cases m <;> cases c <;> cases s <;> rfl

/-- Confirm mode asks about a commit that is held. -/
theorem confirm_asks_commit : standing .confirm .commit .held = .ask := rfl

/-- `outside` is never held. -/
theorem outside_always_asks (m : Mode) (s : Standing) :
    (standing m .outside s).decision ≠ .pass := by
  cases m <;> cases s <;> simp [standing, Standing.decision]

/-- Whatever the project file says, the effective standing is at least as
strict as the operator's and as the project's own, and is one of them. -/
theorem project_never_widens (project operator : Standing) :
    operator.rank ≤ (effective project operator).rank ∧
    project.rank ≤ (effective project operator).rank ∧
    (effective project operator = operator ∨ effective project operator = project) := by
  cases project <;> cases operator <;> simp [effective, Standing.rank]

/-- A project file cannot declare `held`: it can only ask or turn an effect off. -/
theorem project_cannot_hold (declared : Standing) :
    projectOk declared = true ↔ declared ≠ .held := by
  simp [projectOk]

/-- A deny stays a deny through every standing's decision. -/
theorem foldl_deny (stands : List Standing) :
    stands.foldl (fun acc s => Decision.join acc s.decision) .deny = .deny := by
  induction stands with
  | nil => rfl
  | cons x xs ih =>
    have : Decision.join .deny x.decision = .deny := by cases x.decision <;> rfl
    simp [List.foldl_cons, this, ih]

/-- No standing and no mode changes a rule's deny. -/
theorem rule_deny_stays (stands : List Standing) (present : Bool) :
    need .deny stands present = .deny := by
  simp [need, hold, foldl_deny]

/-- The fold passes exactly when it started on a pass and every standing is held. -/
theorem foldl_pass_iff (stands : List Standing) (site : Decision) :
    stands.foldl (fun acc s => Decision.join acc s.decision) site = .pass ↔
      site = .pass ∧ ∀ s ∈ stands, s = .held := by
  induction stands generalizing site with
  | nil => simp
  | cons x xs ih =>
    rw [List.foldl_cons, ih, Decision.join_eq_pass]
    have hx : x.decision = .pass ↔ x = .held := by cases x <;> simp [Standing.decision]
    simp [hx, and_assoc]

/-- A call passes exactly when its site passed and every effect it needs is
held. -/
theorem need_pass_iff (site : Decision) (stands : List Standing) (present : Bool) :
    need site stands present = .pass ↔ site = .pass ∧ ∀ s ∈ stands, s = .held := by
  rw [← foldl_pass_iff]
  unfold need hold
  generalize stands.foldl (fun acc s => Decision.join acc s.decision) site = d
  by_cases h : d = .ask ∧ present = false
  · obtain ⟨h1, h2⟩ := h
    simp [h1, h2]
  · simp [h]

/-- With no operator, a question is a deny. -/
theorem no_operator_never_asks (site : Decision) (stands : List Standing) :
    need site stands false ≠ .ask := by
  unfold need hold
  generalize stands.foldl (fun acc s => Decision.join acc s.decision) site = d
  by_cases h : d = .ask
  · simp [h]
  · simp [h]

/-! ## An operator's answer -/

/-- An answer never changes a rule's deny. -/
theorem approval_never_lifts_deny (a : Option Answer) : settle .deny a = .deny := by
  cases a <;> rfl

/-- An `ask` passes exactly on `once` or `session`: no answer, a refusal or
a dismissal never passes. -/
theorem pass_needs_answer (a : Option Answer) :
    settle .ask a = .pass ↔ a = some .once ∨ a = some .session := by
  rcases a with _ | x
  · simp [settle]
  · cases x <;> simp [settle]

/-- An answer passes only an `ask`: a pass or a deny is the same after it. -/
theorem settle_only_asks (d : Decision) (a : Option Answer) (h : d ≠ .ask) : settle d a = d := by
  cases d <;> simp_all [settle]

/-! ## What a session approval covers -/

/-- A command that is not one plain argv is covered by no approval. -/
theorem compound_never_covered (g c : Reach) (words : List Nat) :
    covers g words c none = false := rfl

/-- With no session approval's words, nothing is covered. -/
theorem empty_covers_nothing (g c : Reach) (a : Option (List Nat)) :
    covers g [] c a = false := by
  cases a <;> simp [covers]

/-- `isPrefix` says the first list is the front of the second. -/
theorem isPrefix_iff (a b : List Nat) : isPrefix a b = true ↔ ∃ rest, b = a ++ rest := by
  induction a generalizing b with
  | nil => simp [isPrefix]
  | cons x xs ih =>
    cases b with
    | nil => simp [isPrefix]
    | cons y ys =>
      simp only [isPrefix, Bool.and_eq_true, beq_iff_eq, ih, List.cons_append, List.cons.injEq]
      constructor
      · rintro ⟨rfl, r, rfl⟩; exact ⟨r, rfl, rfl⟩
      · rintro ⟨r, rfl, rfl⟩; exact ⟨rfl, r, rfl⟩

/-- An approval covers an argv only if its words are a non-empty prefix of it,
word for word. -/
theorem cover_is_prefix (g c : Reach) (words argv : List Nat)
    (h : covers g words c (some argv) = true) :
    words ≠ [] ∧ ∃ rest, argv = words ++ rest := by
  simp only [covers, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
    decide_eq_true_eq] at h
  exact ⟨h.1.1, (isPrefix_iff _ _).1 h.2⟩

/-- An approval covers only a call of the reach it was given for: network
does not cover outside. -/
theorem cover_same_reach (g c : Reach) (words : List Nat) (argv : Option (List Nat))
    (h : covers g words c argv = true) : g = c := by
  cases argv with
  | none => simp [covers] at h
  | some a =>
    simp only [covers, Bool.and_eq_true, decide_eq_true_eq] at h
    exact h.1.2

/-- The first `n` words of a command are a prefix of it. -/
theorem isPrefix_take (l : List Nat) (n : Nat) : isPrefix (l.take n) l = true := by
  induction l generalizing n with
  | nil => simp [isPrefix]
  | cons x xs ih =>
    cases n with
    | zero => simp [isPrefix]
    | succ n => simp [isPrefix, ih]

/-- The approval recorded from an answer on a call, its first `n ≥ 1` words,
covers that call. -/
theorem cover_includes_its_call (g : Reach) (argv : List Nat) (n : Nat) (h : 0 < n)
    (hn : argv ≠ []) : covers g (argv.take n) g (some argv) = true := by
  cases argv with
  | nil => exact absurd rfl hn
  | cons x xs =>
    cases n with
    | zero => omega
    | succ n => simp [covers, isPrefix, isPrefix_take]

/-! ## An owed step the operator allowed once -/

/-- An answer records no witness: the requirement is met after it exactly
when it was before. -/
theorem approval_meets_nothing (met : Bool) (a : Option Answer) : metAfter met a = met := rfl

/-- An approval never clears an owed step. -/
theorem approve_never_clears (s : Owed) (a : Option Answer) : settled (approve s a) = settled s := by
  cases s <;> rcases a with _ | x <;> (try cases x) <;> rfl

/-- A passed step is settled only if its rule has since been met: a step
the operator allowed once and the rule did not meet is still owed. -/
theorem passed_owed_not_settled (met : Bool) :
    settled (renew .passed met) = true → met = true := by
  cases met <;> simp [renew, settled]

/-- A passed step is dropped only by being met. -/
theorem passed_dropped_only_met (met : Bool) : renew .passed met = .clear ↔ met = true := by
  cases met <;> simp [renew]

/-- Allowing an owed step once leaves it owed and, judged again with no
approval, owed until met. -/
theorem allowed_once_stays_owed (met : Bool) :
    settled (renew (approve .owing (some .once)) met) = true → met = true := by
  cases met <;> simp [approve, renew, settled]

end Calculus.Approval
