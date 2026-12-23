/-!
# Several providers (#1118,
docs/rfcs/2026-12-23-models-from-several-providers.md)

A credential is attached only to a request for one of its own origins
(a `host` below is an origin: scheme, host and port). A
request goes only to the session's provider or an allowed one. A model is
written `provider/id`, and the name shown is read back as what it was made
from. Providers, origins and the bytes of a name are numbers.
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
  unfold attach
  split <;> simp_all

/-- A host of no provider's row gets no credential. -/
theorem unknown_host_bare (rows : List (List Nat)) (host : Nat)
    (none : ∀ row ∈ rows, host ∉ row) : ∀ own ∈ rows, attach own host = .bare := by
  intro own there
  simp [attach, none own there]

/-- Another provider's host, one the credential's row does not hold, gets
none. -/
theorem others_host_bare (own other : List Nat) (host : Nat) (there : host ∈ other)
    (apart : ∀ h ∈ own, h ∉ other) : attach own host = .bare := by
  have h : host ∉ own := fun mine => apart host mine there
  simp [attach, h]

/-- A request is sent exactly to the session's provider or an allowed one,
with or without an operator. -/
theorem allowed_goes (to session : Nat) (allowed : List Nat) (operator : Bool) :
    goes to session allowed operator = .send ↔ to = session ∨ to ∈ allowed := by
  unfold goes
  split
  · simp_all
  · cases operator <;> simp_all

/-- Any other is asked about when there is an operator and refused when there
is none. -/
theorem outside_asks_or_refuses (to session : Nat) (allowed : List Nat) (operator : Bool)
    (other : to ≠ session) (outside : to ∉ allowed) :
    goes to session allowed operator = if operator then .ask else .refuse := by
  simp [goes, other, outside]

/-- A name shown in full is read back as its provider and its id, whatever
the id holds and whoever the session's provider is. -/
theorem named_round_trip (known : List (List Nat)) (provider session : Nat)
    (name id : List Nat) (once : known.Nodup) (plain : slash ∉ name)
    (there : known[provider]? = some name) :
    split (shown name id) known session = (provider, id) := by
  have before : ∀ x ∈ name, (x != slash) = true := by
    intro x mine
    simp only [bne_iff_ne]
    exact fun same => plain (same ▸ mine)
  have left : (shown name id).dropWhile (· != slash) = slash :: id := by
    simp [shown, List.dropWhile_append_of_pos before]
  have head : (shown name id).takeWhile (· != slash) = name := by
    simp [shown, List.takeWhile_append_of_pos before]
  obtain ⟨inside, at_⟩ := List.getElem?_eq_some_iff.mp there
  have found : known.findIdx? (· == name) = some provider := by
    rw [List.findIdx?_eq_some_iff_getElem]
    refine ⟨inside, by simp [at_], fun j less same => ?_⟩
    have eq : known[j]'(Nat.lt_trans less inside) = known[provider] := by
      rw [at_]; simpa using same
    exact List.pairwise_iff_getElem.mp once j provider (Nat.lt_trans less inside) inside less eq
  simp only [split, left, head, found]

/-- A text that begins with no provider's id and `/` is an id of the
session's provider, whole. -/
theorem bare_is_session (text : List Nat) (known : List (List Nat)) (session : Nat)
    (bare : ∀ name ∈ known, ∀ after, text ≠ shown name after) :
    split text known session = (session, text) := by
  unfold split
  split
  · rfl
  · rename_i c after left
    split
    · rename_i provider found
      have some_ : known.findIdx? (· == text.takeWhile (· != slash)) |>.isSome := by simp [found]
      rw [List.findIdx?_isSome, List.any_eq_true] at some_
      obtain ⟨name, mine, same⟩ := some_
      have head : name = text.takeWhile (· != slash) := by simpa using same
      have first : c = slash := by
        have := List.head?_dropWhile_not (· != slash) text
        rw [left] at this
        simpa using this
      have whole : text = shown name after := by
        calc text = text.takeWhile (· != slash) ++ text.dropWhile (· != slash) :=
              List.takeWhile_append_dropWhile.symm
          _ = shown name after := by rw [left, first, head, shown]
      exact absurd whole (bare name mine after)
    · rfl

/-- What a narrow column shows is read back as its provider and its id: the
prefix is never dropped where that would name another. -/
theorem short_round_trip (known : List (List Nat)) (provider session : Nat)
    (name id : List Nat) (once : known.Nodup) (plain : ∀ n ∈ known, slash ∉ n)
    (there : known[provider]? = some name) :
    split (short name id known (provider == session)) known session = (provider, id) := by
  unfold short
  split
  · rename_i kept
    simp only [Bool.and_eq_true, beq_iff_eq, Bool.not_eq_true'] at kept
    obtain ⟨own, free⟩ := kept
    subst own
    apply bare_is_session
    intro n mine after same
    have before : ∀ x ∈ n, (x != slash) = true := by
      intro x inside
      simp only [bne_iff_ne]
      exact fun eq => plain n mine (eq ▸ inside)
    have head : id.takeWhile (· != slash) = n := by
      simp [same, shown, List.takeWhile_append_of_pos before]
    have : prefixed id known = true := by
      simp only [prefixed, head, Bool.and_eq_true, decide_eq_true_eq]
      exact ⟨by simp [same, shown], mine⟩
    simp [this] at free
  · exact named_round_trip known provider session name id once
      (plain name (List.mem_of_getElem? there)) there

end Calculus.Provider
