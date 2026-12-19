import Calculus.Account
/-!
# A skill load is witnessed by its bytes (#705)

`saw:skill:<id>` of a declared skill is met only by a load of the bytes the
skill declares now, by the actor, since the last cut: a load whose ledger
line carries the digest of those bytes, or a whole read of the skill's
declared file at that digest. A line is judged against the declaration as it
stands; whether the digest on the line is the digest now is the caller's
comparison (`Digest`), and which lines belong to the actor since the cut is
the ledger reader's. Nothing here reads a file or a ledger.
-/
namespace Calculus.Load

/-- How a skill requirement's declaration stands. -/
inductive Declared where
  | undeclared | unreadable | declared
  deriving DecidableEq

/-- A ledger line's digest against the digest of the declared bytes now. -/
inductive Digest where
  | absent | same | differs
  deriving DecidableEq

/-- One ledger line of the actor since the cut. -/
inductive Entry where
  | load (d : Digest)
  | read (d : Digest) (whole : Bool)
  | elsewhere
  deriving DecidableEq

/-- Whether one line witnesses the skill. -/
def counts : Declared → Entry → Bool
  | .undeclared, .load _ => true
  | .undeclared, _ => false
  | .unreadable, _ => false
  | .declared, .load d => decide (d = .same)
  | .declared, .read d whole => decide (d = .same) && whole
  | .declared, .elsewhere => false

/-- How much of the ledger could be read: `some true` whole, `some false`
partial, `none` not at all. -/
abbrev Reads := Option Bool

/-- The fact, from whether some line counts. -/
def fact : Declared → Reads → Bool → Tri
  | .unreadable, _, _ => .unknown
  | _, some w, c => search w c
  | _, none, _ => .unknown

/-- The digest a line carries, if it is a load or a read. -/
def Entry.digest : Entry → Digest
  | .load d => d
  | .read d _ => d
  | .elsewhere => .absent

/-- A load, whatever its digest. -/
def Entry.isLoad : Entry → Bool
  | .load _ => true
  | _ => false

/-- A met fact has a witness. -/
theorem fact_yes (decl : Declared) (reads : Reads) (c : Bool) (h : fact decl reads c = .yes) :
    c = true := by
  cases decl <;> cases reads <;> simp [fact] at h <;> exact (search_yes_iff _ _).mp h

/-- A load of text that has since changed does not make the fact met: with
no line at the declared digest, a declared skill is not met. -/
theorem stale_load_never_meets (reads : Reads) (lines : List Entry)
    (h : ∀ l ∈ lines, l.digest ≠ .same) : fact .declared reads (lines.any (counts .declared)) ≠ .yes := by
  intro hy
  have hc := fact_yes _ _ _ hy
  simp only [List.any_eq_true] at hc
  obtain ⟨l, hl, hcount⟩ := hc
  apply h l hl
  cases l <;> simp_all [counts, Entry.digest]

/-- A line with no digest does not make a declared skill met: a name alone
is not a load of its bytes. -/
theorem load_needs_bytes (reads : Reads) (lines : List Entry)
    (h : ∀ l ∈ lines, l.digest = .absent) :
    fact .declared reads (lines.any (counts .declared)) ≠ .yes := by
  intro hy
  have hc := fact_yes _ _ _ hy
  simp only [List.any_eq_true] at hc
  obtain ⟨l, hl, hcount⟩ := hc
  have := h l hl
  cases l <;> simp_all [counts, Entry.digest]

/-- A whole read of the declared file at the declared digest meets the
fact, over any ledger that was read. -/
theorem whole_read_meets (w : Bool) (lines : List Entry) (h : Entry.read .same true ∈ lines) :
    fact .declared (some w) (lines.any (counts .declared)) = .yes := by
  have hc : lines.any (counts .declared) = true :=
    List.any_eq_true.mpr ⟨_, h, by simp [counts]⟩
  simp [fact, hc, search]

/-- A read that was not whole never meets the fact: with no load and no
whole read among the lines, a declared skill is not met. -/
theorem partial_read_never_meets (reads : Reads) (lines : List Entry)
    (h : ∀ l ∈ lines, l = .elsewhere ∨ ∃ d, l = .read d false) :
    fact .declared reads (lines.any (counts .declared)) ≠ .yes := by
  intro hy
  have hc := fact_yes _ _ _ hy
  simp only [List.any_eq_true] at hc
  obtain ⟨l, hl, hcount⟩ := hc
  rcases h l hl with rfl | ⟨d, rfl⟩ <;> simp [counts] at hcount

/-- For an undeclared name the answer is the answer for a name alone:
`search` over whether any line is a load. -/
theorem undeclared_unchanged (w : Bool) (lines : List Entry) :
    fact .undeclared (some w) (lines.any (counts .undeclared)) = search w (lines.any Entry.isLoad) := by
  have : lines.any (counts .undeclared) = lines.any Entry.isLoad := by
    congr 1; funext l; cases l <;> rfl
  simp [fact, this]

/-- When the declared bytes could not be read the answer is unknown, and so
(`Tri.unknown_never_admits`) never admits. -/
theorem unreadable_declaration_unknown (reads : Reads) (lines : List Entry) :
    fact .unreadable reads (lines.any (counts .unreadable)) = .unknown ∧ (fact .unreadable reads (lines.any (counts .unreadable))).admits = false := by
  simp [fact, Tri.admits]

end Calculus.Load
