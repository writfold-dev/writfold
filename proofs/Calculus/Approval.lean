import Calculus.Word
import Calculus.Run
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

A session approval can also be scoped by what a call reaches
(`docs/rfcs/2026-12-22-approvals-by-reach.md`): folders shown read-only,
under an approved one by whole path components and holding no sign-in, and
hosts by equality. Such a cover clears its own rung only.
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
call of a reach whose command is `argv`, or is not one plain argv. `lasting`
says each leaves its command running: such a yes covers its own words and no
longer command. -/
def covers (granted : Reach) (grantedLasting : Bool) (words : List Nat) (call : Reach)
    (lasting : Bool) (argv : Option (List Nat)) : Bool :=
  match argv with
  | none => false
  | some a =>
    !words.isEmpty && decide (granted = call) && decide (grantedLasting = lasting)
      && (!lasting || decide (words.length = a.length)) && isPrefix words a

/-- A folder a call asks to be shown: its path as components, whether it is
asked for writing, and whether it may hold a sign-in. -/
structure Folder where
  path : List Nat
  write : Bool
  secret : Bool
  deriving DecidableEq

/-- Whether a session approval may be given for this folder. -/
def grantable (f : Folder) : Bool := !f.write && !f.secret

/-- Whether a path is a granted folder or lies under one. -/
def within (granted : List (List Nat)) (path : List Nat) : Bool :=
  granted.any fun g => !g.isEmpty && isPrefix g path

/-- Whether the approved folders cover every folder asked for: `granted` by
a yes to a foreground call, `stays` by a yes to one left running. -/
def coversFolders (granted stays : List (List Nat)) (asked : List Folder) (lasting : Bool) : Bool :=
  !asked.isEmpty && asked.all fun f => grantable f &&
    (if lasting then within stays f.path else within granted f.path || within stays f.path)

/-- Whether the approved hosts cover every host asked for, `granted` and
`stays` as for folders. -/
def coversHosts (granted stays asked : List Nat) (lasting : Bool) : Bool :=
  !asked.isEmpty && asked.all fun h =>
    if lasting then decide (h ∈ stays) else decide (h ∈ granted) || decide (h ∈ stays)

/-- Whether a prefix the operator declared passes this command. -/
def declared (words : List Nat) (argv : Option (List Nat)) : Bool :=
  match argv with
  | none => false
  | some a => !words.isEmpty && isPrefix words a

/-- The rungs the session's approvals of folders and hosts clear. -/
def sessionRungs (folders hosts : Bool) : Run.Approved := ⟨false, hosts, folders, false⟩

/-- What of its parent's cleared rungs a child gets. -/
def childRungs (child : Grants.Grants) (parent : Run.Approved) : Run.Approved :=
  ⟨parent.write && child .write, parent.network && child .network,
   parent.folders && child .read, false⟩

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
theorem compound_never_covered (g c : Reach) (gl l : Bool) (words : List Nat) :
    covers g gl words c l none = false := rfl

/-- With no session approval's words, nothing is covered. -/
theorem empty_covers_nothing (g c : Reach) (gl l : Bool) (a : Option (List Nat)) :
    covers g gl [] c l a = false := by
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
theorem cover_is_prefix (g c : Reach) (gl l : Bool) (words argv : List Nat)
    (h : covers g gl words c l (some argv) = true) :
    words ≠ [] ∧ ∃ rest, argv = words ++ rest := by
  refine ⟨fun e => ?_, (isPrefix_iff _ _).1 ?_⟩
  · simp [covers, e] at h
  · simp [covers] at h
    simp [h]

/-- An approval covers only a call of the reach it was given for: network
does not cover outside. -/
theorem cover_same_reach (g c : Reach) (gl l : Bool) (words : List Nat) (argv : Option (List Nat))
    (h : covers g gl words c l argv = true) : g = c := by
  cases argv with
  | none => simp [covers] at h
  | some a =>
    simp [covers] at h
    simp [h]

/-- A command's approval never passes between a call that leaves it running
and one that does not, either way. -/
theorem lasting_needs_its_own_yes (g c : Reach) (gl l : Bool) (words : List Nat)
    (argv : Option (List Nat)) (h : covers g gl words c l argv = true) : gl = l := by
  cases argv with
  | none => simp [covers] at h
  | some a =>
    simp [covers] at h
    simp [h]

/-- The first `n` words of a command are a prefix of it. -/
theorem isPrefix_take (l : List Nat) (n : Nat) : isPrefix (l.take n) l = true := by
  induction l generalizing n with
  | nil => simp [isPrefix]
  | cons x xs ih =>
    cases n with
    | zero => simp [isPrefix]
    | succ n => simp [isPrefix, ih]

/-- The approval recorded from an answer on a call, its first `n ≥ 1` words,
covers that call: for a command left running, all of them. -/
theorem cover_includes_its_call (g : Reach) (l : Bool) (argv : List Nat) (n : Nat) (h : 0 < n)
    (hn : argv ≠ []) (hw : l = true → argv.length ≤ n) :
    covers g l (argv.take n) g l (some argv) = true := by
  cases argv with
  | nil => exact absurd rfl hn
  | cons x xs =>
    cases n with
    | zero => omega
    | succ n =>
      cases l with
      | false => simp [covers, isPrefix, isPrefix_take]
      | true =>
        have hx : xs.length ≤ n := by simpa using hw rfl
        simp [covers, isPrefix, isPrefix_take, hx, Nat.min_eq_right hx]

/-- A prefix as long as the whole is the whole. -/
theorem isPrefix_same_length (a b : List Nat) (h : isPrefix a b = true)
    (n : a.length = b.length) : a = b := by
  induction a generalizing b with
  | nil =>
    cases b with
    | nil => rfl
    | cons y ys => simp at n
  | cons x xs ih =>
    cases b with
    | nil => simp [isPrefix] at h
    | cons y ys =>
      simp [isPrefix] at h
      simp at n
      rw [h.1, ih ys h.2 n]

/-- A yes to a command left running is met only by the same words. -/
theorem lasting_cover_same_words (g c : Reach) (gl : Bool) (words a : List Nat)
    (h : covers g gl words c true (some a) = true) : words = a := by
  simp only [covers, Bool.and_eq_true, decide_eq_true_eq, Bool.not_true, Bool.false_or] at h
  exact isPrefix_same_length words a h.2 h.1.2

/-! ## What a session approval reaches -/

/-- Covered folders each lie under an approved one, by whole components. -/
theorem folders_cover_subset (granted stays : List (List Nat)) (asked : List Folder) (lasting : Bool)
    (h : coversFolders granted stays asked lasting = true) :
    ∀ f ∈ asked, ∃ g ∈ granted ++ stays, g ≠ [] ∧ ∃ rest, f.path = g ++ rest := by
  intro f hf
  simp only [coversFolders, Bool.and_eq_true, List.all_eq_true] at h
  obtain ⟨_, hw⟩ := h.2 f hf
  have under : ∀ l : List (List Nat), within l f.path = true →
      ∃ g ∈ l, g ≠ [] ∧ ∃ rest, f.path = g ++ rest := by
    intro l hl
    obtain ⟨g, hg, hp⟩ := List.any_eq_true.mp hl
    simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff] at hp
    exact ⟨g, hg, hp.1, (isPrefix_iff _ _).1 hp.2⟩
  have either : within granted f.path = true ∨ within stays f.path = true := by
    cases lasting
    · simpa using hw
    · exact Or.inr (by simpa using hw)
  rcases either with hl | hl
  · obtain ⟨g, hg, rest⟩ := under granted hl
    exact ⟨g, List.mem_append_left _ hg, rest⟩
  · obtain ⟨g, hg, rest⟩ := under stays hl
    exact ⟨g, List.mem_append_right _ hg, rest⟩

/-- A call that asks to write any folder is never covered. -/
theorem folders_cover_read_only (granted stays : List (List Nat)) (asked : List Folder) (lasting : Bool)
    (f : Folder) (hf : f ∈ asked) (hw : f.write = true) :
    coversFolders granted stays asked lasting = false := by
  cases h : coversFolders granted stays asked lasting with
  | false => rfl
  | true =>
    simp only [coversFolders, Bool.and_eq_true, List.all_eq_true] at h
    have := (h.2 f hf).1
    simp [grantable, hw] at this

/-- A folder that holds a sign-in is never granted and never covered. -/
theorem secret_never_covered (granted stays : List (List Nat)) (asked : List Folder) (lasting : Bool)
    (f : Folder) (hf : f ∈ asked) (hs : f.secret = true) :
    grantable f = false ∧ coversFolders granted stays asked lasting = false := by
  refine ⟨by simp [grantable, hs], ?_⟩
  cases h : coversFolders granted stays asked lasting with
  | false => rfl
  | true =>
    simp only [coversFolders, Bool.and_eq_true, List.all_eq_true] at h
    have := (h.2 f hf).1
    simp [grantable, hs] at this

/-- A yes to a foreground call never covers a folder for one left running. -/
theorem folders_foreground_never_stays (granted stays : List (List Nat)) (asked : List Folder) :
    coversFolders granted stays asked true = coversFolders [] stays asked true := rfl

/-- A yes to a call left running covers its folders for a foreground one. -/
theorem folders_stays_covers_brief (granted stays : List (List Nat)) (asked : List Folder)
    (h : coversFolders granted stays asked true = true) :
    coversFolders granted stays asked false = true := by
  simp only [coversFolders, Bool.and_eq_true, List.all_eq_true] at h ⊢
  refine ⟨h.1, fun f hf => ?_⟩
  obtain ⟨hg, hw⟩ := h.2 f hf
  simp only [↓reduceIte] at hw
  exact ⟨hg, by simp [hw]⟩

/-- Every covered host is an approved host, by equality. -/
theorem hosts_cover_subset (granted stays asked : List Nat) (lasting : Bool)
    (h : coversHosts granted stays asked lasting = true) : ∀ x ∈ asked, x ∈ granted ∨ x ∈ stays := by
  intro x hx
  simp only [coversHosts, Bool.and_eq_true, List.all_eq_true] at h
  have hw := h.2 x hx
  cases lasting
  · simpa using hw
  · exact Or.inr (by simpa using hw)

/-- A yes to a foreground call never covers a host for one left running. -/
theorem hosts_foreground_never_stays (granted stays asked : List Nat) :
    coversHosts granted stays asked true = coversHosts [] stays asked true := rfl

/-- A declared prefix passes only one plain argv that begins with it. -/
theorem declared_prefix_plain_only (words : List Nat) (argv : Option (List Nat))
    (h : declared words argv = true) :
    ∃ a, argv = some a ∧ words ≠ [] ∧ ∃ rest, a = words ++ rest := by
  cases argv with
  | none => simp [declared] at h
  | some a =>
    simp only [declared, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff] at h
    exact ⟨a, rfl, h.1, (isPrefix_iff _ _).1 h.2⟩

/-- The session's approvals of folders and hosts never clear a write. -/
theorem session_clears_its_rungs (folders hosts : Bool) :
    (sessionRungs folders hosts).write = false ∧
    (sessionRungs folders hosts).network = hosts ∧
    (sessionRungs folders hosts).folders = folders := by
  exact ⟨rfl, rfl, rfl⟩

/-- No cover clears `outside`: a call that leaves the sandbox does not run
on the session's approvals. -/
theorem outside_never_covered (worker : Run.Worker) (held : Grants.Grants) (c : Tri)
    (w n f folders hosts : Bool) (w' n' f' k : Bool) :
    Run.admit worker held c w n f true (sessionRungs folders hosts) ≠ .run w' n' f' k := by
  unfold Run.admit sessionRungs
  repeat' split
  all_goals simp_all

/-- No cover lifts a deny: without a writer holding `shell` nothing runs,
and a rule's deny stays a deny. -/
theorem deny_never_lifted (held : Grants.Grants) (c : Tri) (w n f o folders hosts : Bool) :
    Run.admit .readOnly held c w n f o (sessionRungs folders hosts) = .refused .readOnly ∧
    settle .deny (if folders then some .session else none) = .deny := by
  -- From the definitions, not from the lemmas, so that a rule that lifted a
  -- deny fails this law too.
  refine ⟨by simp [Run.admit], by cases folders <;> simp [settle]⟩

/-- A child gets of its parent's cleared rungs only what its own grants
allow, and never more than its parent has. -/
theorem child_cover_narrows (child : Grants.Grants) (parent : Run.Approved) :
    ((childRungs child parent).write = true → parent.write = true ∧ child .write = true) ∧
    ((childRungs child parent).network = true → parent.network = true ∧ child .network = true) ∧
    ((childRungs child parent).folders = true → parent.folders = true ∧ child .read = true) ∧
    (childRungs child parent).outside = false := by
  simp [childRungs]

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
