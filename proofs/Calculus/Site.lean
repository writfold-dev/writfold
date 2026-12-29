import Calculus.Word
import Calculus.Evidence
/-!
# Sites (law S, calculus.md 3.8 and 3.13)
-/
namespace Calculus

/-- What kind of call an event is, in Writfold's own form. -/
inductive Kind where
  | shell | fileWrite | fileRead | skill | spawn | tool | stop
  deriving DecidableEq, Repr

/-- An event as a site is handed it. The fields a harness cannot vouch for
are parameters: `Subject` (command words, a path, a name), `Session`,
`Actor`, and `Issuer` (the adapter that reported it). -/
structure Event (Subject Session Actor Issuer : Type) where
  kind : Kind
  subject : Subject
  session : Option Session
  actor : Option Actor
  issuer : Issuer

/-- A remembered event is a fact of the reported class, whatever it says. -/
def Event.cls {S T A I : Type} (_ : Event S T A I) : Class := .reported

/-- How far the site got with one event. -/
inductive Basis where
  | noRules
  | noMatch
  | judged (d : Decision)
  | undecided
  deriving DecidableEq, Repr

/-- What an undecided event gets. `open` is a declared exemption from
"unknown never admits"; nothing else is. -/
inductive Posture where
  | open | ask | deny
  deriving DecidableEq, Repr

def Posture.undecided : Posture → Decision
  | .open => .pass
  | .ask => .ask
  | .deny => .deny

def Site.decide (b : Basis) (p : Posture) : Decision :=
  match b with
  | .noRules | .noMatch => .pass
  | .judged d => d
  | .undecided => p.undecided

/-- The stricter of two postures. -/
def Posture.stricter : Posture → Posture → Posture
  | .deny, _ | _, .deny => .deny
  | .ask, _ | _, .ask => .ask
  | .open, .open => .open

/-- A posture never changes a judged decision. -/
theorem judged_unchanged (d : Decision) (p q : Posture) :
    Site.decide (.judged d) p = Site.decide (.judged d) q := rfl

/-- Under a closed posture an undecided event never passes. -/
theorem closed_pass_iff (b : Basis) (p : Posture) (h : p ≠ .open) :
    Site.decide b p = .pass ↔ b = .noRules ∨ b = .noMatch ∨ b = .judged .pass := by
  cases b <;> cases p <;> simp_all [Site.decide, Posture.undecided]

/-- A posture only narrows: what passes under any posture passes under `open`. -/
theorem posture_only_narrows (b : Basis) (p : Posture) (h : Site.decide b p = .pass) :
    Site.decide b .open = .pass := by
  revert h; cases b <;> cases p <;> simp [Site.decide, Posture.undecided]

/-- The posture is the decision's upper bound in `join`: a stricter posture
never loosens a decision. -/
theorem stricter_never_loosens (b : Basis) (p q : Posture) :
    Decision.join (Site.decide b p) (Site.decide b (p.stricter q)) = Site.decide b (p.stricter q) := by
  cases b with
  | judged d => exact Decision.join_idem d
  | _ => cases p <;> cases q <;> rfl

/-- Combining postures does not depend on order. -/
theorem stricter_comm (a b : Posture) : a.stricter b = b.stricter a := by cases a <;> cases b <;> rfl
/-- Postures combine freely. -/
theorem stricter_assoc (a b c : Posture) : (a.stricter b).stricter c = a.stricter (b.stricter c) := by
  cases a <;> cases b <;> cases c <;> rfl
/-- `open` adds nothing to another posture. -/
theorem stricter_open_left (a : Posture) : Posture.open.stricter a = a := by cases a <;> rfl

/-- Under `open`, the only pass without a decision is the undecided row:
the exemption is declared, never implied. -/
theorem open_is_declared (b : Basis) (h : Site.decide b .open = .pass)
    (hn : b ≠ .noRules) (hm : b ≠ .noMatch) (hj : b ≠ .judged .pass) : b = .undecided := by
  cases b with
  | noRules => exact absurd rfl hn
  | noMatch => exact absurd rfl hm
  | judged d => simp [Site.decide] at h; subst h; exact absurd rfl hj
  | undecided => rfl

/-- Whether a rule judges an event, from what its scope says of the event:
`included` is whether some entry takes it, `excluded` whether some `!`
entry does. A rule is left out only on a told answer; a doubt keeps the
rule. A rule with no scope key is `applies .yes .no`. -/
def Site.applies (included excluded : Tri) : Bool :=
  !(included == .no || excluded == .yes)

/-- A rule is left out only when its scope is told not to take the event,
or told to exclude it. -/
theorem skip_needs_told (i e : Tri) (h : Site.applies i e = false) :
    i = .no ∨ e = .yes := by
  revert h; cases i <;> cases e <;> simp [Site.applies]

/-- A scope that could not be told never leaves a rule out: law 3.5
(`Tri.unknown_never_admits`) said of a rule's scope. -/
theorem doubt_keeps_rule (i e : Tri) (hi : i ≠ .no) (he : e ≠ .yes) :
    Site.applies i e = true := by
  cases i <;> cases e <;> simp_all [Site.applies]

/-- An exclusion that holds leaves the rule out, whatever else is listed. -/
theorem excluded_never_applies (i : Tri) : Site.applies i .yes = false := by
  cases i <;> rfl

/-- Over told answers a rule judges an event exactly when some entry takes
it and no `!` entry does. -/
theorem applies_told (i e : Bool) :
    Site.applies (if i then .yes else .no) (if e then .yes else .no) = (i && !e) := by
  cases i <;> cases e <;> rfl

/-- A rule without a scope key judges every event. -/
theorem unscoped_applies : Site.applies .yes .no = true := rfl

/-- What a guard hook knows of the rules when its deadline arrives (#1284). -/
inductive Timely where
  | read (d : Decision)
  | notInTime (actions : Decision)
  | notMatched
  deriving DecidableEq, Repr

/-- The guard hook's decision at its deadline: read facts decide unchanged;
matched rules whose facts were not read in time take at least their joined
actions and the undecided posture; unmatched events take the undecided
posture (#1284). -/
def Site.timely (facts : Timely) (p : Posture) : Decision :=
  let late := Site.decide .undecided p
  match facts with
  | .read d => d
  | .notInTime a => Decision.join a late
  | .notMatched => late

/-- Facts read in time keep their decision under every posture. -/
theorem timely_read_decides (d : Decision) (p : Posture) :
    Site.timely (.read d) p = d := rfl

/-- Time alone never weakens a matched rule's action. -/
theorem timely_never_weakens_action (a : Decision) (p : Posture) :
    Decision.join a (Site.timely (.notInTime a) p) = Site.timely (.notInTime a) p := by
  cases a <;> cases p <;> rfl

/-- Under a closed posture an event that was not decided as pass never
passes at the deadline. -/
theorem timely_closed_never_passes (f : Timely) (p : Posture) (hp : p ≠ .open)
    (hf : f ≠ .read .pass) : Site.timely f p ≠ .pass := by
  cases f with
  | read d =>
    cases d
    · exact absurd rfl hf
    · simp [Site.timely]
    · simp [Site.timely]
  | notInTime a => cases a <;> cases p <;> simp_all [Site.timely, Site.decide, Posture.undecided, Decision.join]
  | notMatched => cases p <;> simp_all [Site.timely, Site.decide, Posture.undecided]

/-- A site passes under a closed posture: no rules, no match or a judged pass. -/
def Passing (b : Basis) : Prop := b = .noRules ∨ b = .noMatch ∨ b = .judged .pass

end Calculus
