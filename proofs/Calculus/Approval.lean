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

/-- From the mode that asks most to the one that asks nothing. -/
inductive Mode where
  | confirm | auto | flow | open
  deriving DecidableEq

/-- Reading; changing the work tree inside the sandbox; one local commit
made by the host; anything further that stays contained; anything outside;
a push to a default or protected branch, or a forced one. -/
inductive Class where
  | observe | change | commit | reach | outside | guarded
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

/-- A sandboxed mode's word where no file says one. -/
def unsaid (m : Mode) (c : Class) : Standing :=
  match c, m with
  | .observe, _ => .held
  | .change, .auto => .held
  | .change, .flow => .held
  | .commit, .flow => .held
  | _, _ => .ask

/-- The effective standing of what the files say, `none` where neither
says a word. -/
def standing (m : Mode) (c : Class) (declared : Option Standing) : Standing :=
  match m, declared with
  | _, some .off => .off
  | .open, _ => .held
  | _, some .ask => .ask
  | _, some .held =>
    match c, m with
    | .outside, _ => .ask
    | .guarded, _ => .ask
    | .change, .confirm => .ask
    | .commit, .confirm => .ask
    | _, _ => .held
  | _, none => unsaid m c

/-- What the files say of an effect: the stricter where both speak, the one
that speaks where only one does. -/
def worded (project operator : Option Standing) : Option Standing :=
  match project, operator with
  | none, w => w
  | some p, none => some p
  | some p, some o => some (effective p o)

/-- How loose a mode is. -/
def Mode.rank : Mode → Nat
  | .confirm => 0
  | .auto => 1
  | .flow => 2
  | .open => 3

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

/-- Whether the approved folders cover every folder asked for. -/
def coversFolders (granted : List (List Nat)) (asked : List Folder) : Bool :=
  !asked.isEmpty && asked.all fun f => grantable f && within granted f.path

/-- Whether the approved hosts cover every host asked for. -/
def coversHosts (granted asked : List Nat) : Bool :=
  !asked.isEmpty && asked.all fun h => decide (h ∈ granted)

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

/-- In auto mode an effect inside the sandbox keeps the standing a file
declares. -/
theorem auto_is_standing (c : Class) (s : Standing) (h : c ≠ .outside) (g : c ≠ .guarded) :
    standing .auto c (some s) = s := by
  cases c <;> cases s <;> simp_all [standing]

/-- What passes in one mode passes in every looser one: a looser mode's
standing is never the stricter. -/
theorem mode_monotone (tighter looser : Mode) (c : Class) (d : Option Standing)
    (h : tighter.rank ≤ looser.rank) :
    (standing looser c d).rank ≤ (standing tighter c d).rank := by
  rcases d with _ | s <;> (try cases s) <;> cases tighter <;> cases looser <;> cases c <;>
    revert h <;> decide

/-- Confirm mode asks about a commit, whatever a file that holds it says. -/
theorem confirm_asks_commit (d : Option Standing) : standing .confirm .commit d ≠ .held := by
  rcases d with _ | s <;> (try cases s) <;> decide

/-- What a file turns off is off in every mode. -/
theorem off_stays_off (m : Mode) (c : Class) : standing m c (some .off) = .off := by
  cases m <;> rfl

/-- What a file says is asked is asked in every mode but open. -/
theorem ask_stays_ask (m : Mode) (c : Class) (h : m ≠ .open) :
    standing m c (some .ask) = .ask := by
  cases m <;> simp_all [standing]

/-- Flow differs from auto only for a change and a commit. -/
theorem flow_holds_only_contained (c : Class) (d : Option Standing)
    (h : standing .flow c d ≠ standing .auto c d) : c = .change ∨ c = .commit := by
  rcases d with _ | s <;> (try cases s) <;> cases c <;> revert h <;> decide

/-- In no mode but open is anything further, the network among it, held
unless a file says so. -/
theorem network_needs_operator (m : Mode) (d : Option Standing)
    (h : standing m .reach d = .held) : m = .open ∨ d = some .held := by
  rcases d with _ | s <;> (try cases s) <;> cases m <;> revert h <;> decide

/-- `outside` is held in open and in no other mode. -/
theorem outside_always_asks (m : Mode) (d : Option Standing) (h : m ≠ .open) :
    (standing m .outside d).decision ≠ .pass := by
  rcases d with _ | s <;> (try cases s) <;> cases m <;> revert h <;> decide

/-- A push to a default or protected branch, and a forced one, is asked in
every mode but open. -/
theorem protected_push_always_asks (m : Mode) (d : Option Standing) (h : m ≠ .open) :
    (standing m .guarded d).decision ≠ .pass := by
  rcases d with _ | s <;> (try cases s) <;> cases m <;> revert h <;> decide

/-- Open asks nothing: only what a file turns off is not held. -/
theorem open_holds_all_but_off (c : Class) (d : Option Standing) (h : d ≠ some .off) :
    standing .open c d = .held := by
  rcases d with _ | s <;> (try cases s) <;> simp_all [standing]

/-- What a project's file says is heard, whatever the operator's says. -/
theorem project_word_is_heard (m : Mode) (c : Class) (p : Standing) (o : Option Standing)
    (h : p ≠ .held) : (standing m c (some p)).rank ≤ (standing m c (worded (some p) o)).rank := by
  cases p <;> rcases o with _ | o <;> (try cases o) <;> cases m <;> cases c <;> revert h <;> decide

/-- A project's word, which is never `held`, only narrows, whether or not
the operator's file says a word. -/
theorem project_word_only_narrows (m : Mode) (c : Class) (p o : Option Standing)
    (h : p ≠ some .held) :
    (standing m c o).rank ≤ (standing m c (worded p o)).rank := by
  rcases p with _ | p <;> (try cases p) <;> rcases o with _ | o <;> (try cases o) <;>
    cases m <;> cases c <;> revert h <;> decide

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

/-! ## What a session approval reaches -/

/-- Covered folders each lie under a granted one, by whole components. -/
theorem folders_cover_subset (granted : List (List Nat)) (asked : List Folder)
    (h : coversFolders granted asked = true) :
    ∀ f ∈ asked, ∃ g ∈ granted, g ≠ [] ∧ ∃ rest, f.path = g ++ rest := by
  intro f hf
  simp only [coversFolders, Bool.and_eq_true, List.all_eq_true] at h
  obtain ⟨_, hw⟩ := h.2 f hf
  obtain ⟨g, hg, hp⟩ := List.any_eq_true.mp hw
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff] at hp
  exact ⟨g, hg, hp.1, (isPrefix_iff _ _).1 hp.2⟩

/-- A call that asks to write any folder is never covered. -/
theorem folders_cover_read_only (granted : List (List Nat)) (asked : List Folder) (f : Folder)
    (hf : f ∈ asked) (hw : f.write = true) : coversFolders granted asked = false := by
  cases h : coversFolders granted asked with
  | false => rfl
  | true =>
    simp only [coversFolders, Bool.and_eq_true, List.all_eq_true] at h
    have := (h.2 f hf).1
    simp [grantable, hw] at this

/-- A folder that holds a sign-in is never granted and never covered. -/
theorem secret_never_covered (granted : List (List Nat)) (asked : List Folder) (f : Folder)
    (hf : f ∈ asked) (hs : f.secret = true) :
    grantable f = false ∧ coversFolders granted asked = false := by
  refine ⟨by simp [grantable, hs], ?_⟩
  cases h : coversFolders granted asked with
  | false => rfl
  | true =>
    simp only [coversFolders, Bool.and_eq_true, List.all_eq_true] at h
    have := (h.2 f hf).1
    simp [grantable, hs] at this

/-- Every covered host is a granted host, by equality. -/
theorem hosts_cover_subset (granted asked : List Nat) (h : coversHosts granted asked = true) :
    ∀ x ∈ asked, x ∈ granted := by
  intro x hx
  simp only [coversHosts, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at h
  exact h.2 x hx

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
