/-!
# What a `web` fetch may do (#677)

The harness's `web` tool fetches a page through the crawler's fetch path.
Which origins it may reach is decided here from two lists: the operator's
and the project's. A project can only narrow what the operator allows, and
with no operator list there is no web. A session approval covers exactly
the origin it was given for. A web result is an external source, never a
read of the work tree, so it never meets a `saw:` requirement.

Origins are named by numbers that the host interns (the same origin always
gets the same number and no other origin does); reading the files and
normalising a URL to its origin are the host's (tested).
-/
namespace Calculus.Web

/-- Whether an origin may be fetched. `inOperator` is whether the operator's
list holds it (false with no list); `inProject` is `none` when the project
names no list, otherwise whether its list holds the origin. -/
def allowed (inOperator : Bool) (inProject : Option Bool) : Bool :=
  match inProject with
  | some held => inOperator && held
  | none => inOperator

/-- Whether an approval held for origin `held` covers a call to `call`. -/
def covers (held call : Nat) : Bool := held == call

/-- Whether a web result witnesses a `saw:` requirement. -/
def saw (_ _ : Bool) : Bool := false

/-- An origin is allowed exactly when the operator lists it and the project,
if it lists any, lists it too. -/
theorem allowed_iff (o : Bool) (p : Option Bool) :
    allowed o p = true ↔ (o = true ∧ ∀ h, p = some h → h = true) := by
  cases o <;> cases p with
  | none => simp [allowed]
  | some h => cases h <;> simp [allowed]

/-- Whatever a project file says, an allowed origin is one the operator
listed: a project never widens. -/
theorem allowed_never_widens (o : Bool) (p : Option Bool) (h : allowed o p = true) :
    o = true := by
  cases o <;> cases p with
  | none => simp_all [allowed]
  | some q => cases q <;> simp_all [allowed]

/-- A project that does not list an origin removes it. -/
theorem project_only_narrows (o : Bool) : allowed o (some false) = false := by
  cases o <;> rfl

/-- With no operator list, no origin is allowed, whatever the project says. -/
theorem no_operator_no_web (p : Option Bool) : allowed false p = false := by
  cases p with
  | none => rfl
  | some h => cases h <;> rfl

/-- An approval covers a call exactly when it is for the same origin. -/
theorem covers_iff (held call : Nat) : covers held call = true ↔ held = call := by
  simp [covers]

/-- An approval for one origin covers no other. -/
theorem covers_other_origin (held call : Nat) (h : held ≠ call) : covers held call = false := by
  simpa [covers] using h

/-- A web result never witnesses a `saw:` requirement, however it was
recorded and whatever it covers. -/
theorem web_never_saw (recorded whole : Bool) : saw recorded whole = false := rfl

end Calculus.Web
