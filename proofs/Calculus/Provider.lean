/-!
# Several providers (#1118,
docs/rfcs/2026-12-23-models-from-several-providers.md)

A credential is attached only to a request for one of its own hosts. A
request goes only to the session's provider or an allowed one. A model is
written `provider/id`, and the name shown is read back as what it was made
from. Providers, hosts and the bytes of a name are numbers.
-/
namespace Calculus.Provider

inductive Wear where
  | attach | bare
  deriving DecidableEq

inductive Goes where
  | send | ask | refuse
  deriving DecidableEq

/-- `own` is every host the credential may be sent to. -/
def attach (own : List Nat) (host : Nat) : Wear :=
  if host ∈ own then .attach else .bare

def goes (to session : Nat) (allowed : List Nat) (operator : Bool) : Goes :=
  if to = session ∨ to ∈ allowed then .send else if operator then .ask else .refuse

/-- The byte `/`. -/
def slash : Nat := 47

/-- The text before the first `/` is a provider only if it is one of `known`;
otherwise the whole text is an id of the session's provider. -/
def split (text : List Nat) (known : List (List Nat)) (session : Nat) : Nat × List Nat :=
  match text.dropWhile (· != slash) with
  | [] => (session, text)
  | _ :: after =>
    match known.findIdx? (· == text.takeWhile (· != slash)) with
    | some provider => (provider, after)
    | none => (session, text)

/-- A name in full. -/
def shown (name id : List Nat) : List Nat := name ++ slash :: id

/-- Whether the text before an id's first `/` names a provider. -/
def prefixed (id : List Nat) (known : List (List Nat)) : Bool :=
  slash ∈ id && (id.takeWhile (· != slash)) ∈ known

/-- A name in a narrow column; `own` is whether it is the session's provider. -/
def short (name id : List Nat) (known : List (List Nat)) (own : Bool) : List Nat :=
  if own && !prefixed id known then id else shown name id

/-- A credential is attached exactly when the host is one of its own. -/
theorem key_goes_home (own : List Nat) (host : Nat) :
    attach own host = .attach ↔ host ∈ own := by
  sorry

/-- A host of no provider's row gets no credential. -/
theorem unknown_host_bare (rows : List (List Nat)) (host : Nat)
    (none : ∀ row ∈ rows, host ∉ row) : ∀ own ∈ rows, attach own host = .bare := by
  sorry

/-- Another provider's host, one the credential's row does not hold, gets
none. -/
theorem others_host_bare (own other : List Nat) (host : Nat) (there : host ∈ other)
    (apart : ∀ h ∈ own, h ∉ other) : attach own host = .bare := by
  sorry

/-- A request is sent exactly to the session's provider or an allowed one,
with or without an operator. -/
theorem allowed_goes (to session : Nat) (allowed : List Nat) (operator : Bool) :
    goes to session allowed operator = .send ↔ to = session ∨ to ∈ allowed := by
  sorry

/-- Any other is asked about when there is an operator and refused when there
is none. -/
theorem outside_asks_or_refuses (to session : Nat) (allowed : List Nat) (operator : Bool)
    (other : to ≠ session) (outside : to ∉ allowed) :
    goes to session allowed operator = if operator then .ask else .refuse := by
  sorry

/-- A name shown in full is read back as its provider and its id, whatever
the id holds and whoever the session's provider is. -/
theorem named_round_trip (known : List (List Nat)) (provider session : Nat)
    (name id : List Nat) (once : known.Nodup) (plain : slash ∉ name)
    (there : known[provider]? = some name) :
    split (shown name id) known session = (provider, id) := by
  sorry

/-- A text that begins with no provider's id and `/` is an id of the
session's provider, whole. -/
theorem bare_is_session (text : List Nat) (known : List (List Nat)) (session : Nat)
    (bare : ∀ name ∈ known, ∀ after, text ≠ shown name after) :
    split text known session = (session, text) := by
  sorry

/-- What a narrow column shows is read back as its provider and its id: the
prefix is never dropped where that would name another. -/
theorem short_round_trip (known : List (List Nat)) (provider session : Nat)
    (name id : List Nat) (once : known.Nodup) (plain : ∀ n ∈ known, slash ∉ n)
    (there : known[provider]? = some name) :
    split (short name id known (provider == session)) known session = (provider, id) := by
  sorry

end Calculus.Provider
