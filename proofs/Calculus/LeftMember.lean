import Calculus.Call
import Calculus.Site
/-!
# A member nobody read, under a closed posture (#707)

A command that runs its arguments as another command (`bash -c "$X"`,
`eval`, `ssh host cmd`) leaves a member nobody read. For a guard rule that
member was a stated miss under every posture. Here it is a doubt where
rules name commands: the call is undecided, and the posture says what that
gets. A refusal already reached is kept; a call with nothing left is
judged as it was. Reading a member's words through the program that runs
them only adds members, which can only narrow.
-/
namespace Calculus

/-- The site's basis once a member was left (`left`) and some rule in view
names commands (`names`). -/
def Site.withLeft : Basis → Bool → Bool → Basis
  | .judged .deny, _, _ => .judged .deny
  | .judged .ask, _, _ => .judged .ask
  | b, left, names => if left && names then .undecided else b

/-- Under a posture other than open, a call with a left member where rules
name commands does not pass. -/
theorem left_never_passes_closed (b : Basis) (p : Posture) (hp : p ≠ .open) (left names : Bool)
    (hl : left = true) (hn : names = true) :
    Site.decide (Site.withLeft b left names) p ≠ .pass := by
  subst hl hn
  cases b with
  | judged d => cases d <;> cases p <;> simp_all [Site.withLeft, Site.decide, Posture.undecided]
  | _ => cases p <;> simp_all [Site.withLeft, Site.decide, Posture.undecided]

/-- Under open the decision is today's. -/
theorem left_open_unchanged (b : Basis) (left names : Bool) :
    Site.decide (Site.withLeft b left names) .open = Site.decide b .open := by
  cases b with
  | judged d => cases d <;> cases left <;> cases names <;> simp [Site.withLeft, Site.decide, Posture.undecided]
  | _ => cases left <;> cases names <;> simp [Site.withLeft, Site.decide, Posture.undecided]

/-- A rule's refusal is the decision, whatever was left. -/
theorem refusal_survives_left (d : Decision) (hd : d ≠ .pass) (left names : Bool) :
    Site.withLeft (.judged d) left names = .judged d := by
  cases d <;> simp_all [Site.withLeft]

/-- With nothing left the basis is the one judged. -/
theorem no_left_unchanged (b : Basis) (names : Bool) : Site.withLeft b false names = b := by
  cases b with
  | judged d => cases d <;> simp [Site.withLeft]
  | _ => simp [Site.withLeft]

/-- The join of two lists is the join of their joins. -/
theorem foldr_join_append (xs ys : List Decision) :
    (xs ++ ys).foldr Decision.join .pass = Decision.join (xs.foldr Decision.join .pass) (ys.foldr Decision.join .pass) := by
  induction xs with
  | nil => simp [Decision.pass_join]
  | cons x xs ih => simp only [List.cons_append, List.foldr_cons, ih, Decision.join_assoc]

/-- Adding members to a call never turns a non-pass into a pass, over the
join a call's members already use (`Call.decide` is this join): reading a
member's words through the program that runs them, or any member added to
the call, can only narrow what passes. -/
theorem read_through_only_narrows (xs ys : List Decision)
    (h : xs.foldr Decision.join .pass ≠ .pass) :
    (xs ++ ys).foldr Decision.join .pass ≠ .pass ∧ (ys ++ xs).foldr Decision.join .pass ≠ .pass := by
  simp only [foldr_join_append]
  constructor <;> intro hp <;> apply h <;> have := Decision.join_eq_pass.mp hp
  · exact this.1
  · exact this.2

end Calculus
