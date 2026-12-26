/-!
# A cut over groups of calls, and a cut inside a turn: the draft laws
(docs/rfcs/2026-12-22-sessions-in-daily-use.md, amendment of 26 December 2026)

A draft. It checks alone, with Lean's core and nothing else. When the kernel
lands this replaces the definitions and statements of
`proofs/Calculus/Compact.lean` over `crates/writfold-core/src/native/compact.rs`.

One restatement serves two things.

1. A response may make several calls, and their results stand after all of
   them. The cut is the latest place, at or before the one wanted, where no
   call is open. `Paired` (every result directly after its call) is no longer
   a premise: the premise is `Grouped`, that no result comes without a call
   that still lacks one, which every conversation the harness writes meets.
2. The same place is where a cut may come inside a turn: between two
   requests, when no call is open. `plan` reads that from the items and is
   not told it. `before` says whether a cut is tried before a turn's next
   request, and whether its summary is asked for.
-/
namespace Calculus.Cut

inductive Item where
  | prompt | said | call | output
  deriving DecidableEq

inductive Plan where
  | cut (n : Nat) | open_ | tiny
  deriving DecidableEq

/-- How many calls lack a result after `l`, with `d` lacking one before it. -/
def depth (d : Nat) : List Item → Nat
  | [] => d
  | .call :: t => depth (d + 1) t
  | .output :: t => depth (d - 1) t
  | .prompt :: t => depth d t
  | .said :: t => depth d t

/-- No result comes without a call that still lacks one. -/
def grouped (d : Nat) : List Item → Bool
  | [] => true
  | .call :: t => grouped (d + 1) t
  | .output :: t => decide (0 < d) && grouped (d - 1) t
  | .prompt :: t => grouped d t
  | .said :: t => grouped d t

/-- A conversation as the harness writes one. -/
def Grouped (l : List Item) : Prop := grouped 0 l = true

/-- A whole place: every call before it has its result before it. -/
def whole (l : List Item) (n : Nat) : Bool := depth 0 (l.take n) == 0

def Whole (l : List Item) (n : Nat) : Prop := depth 0 (l.take n) = 0

/-- Where the newest `keep` items begin. -/
def want (l : List Item) (keep : Nat) : Nat :=
  if keep < l.length then l.length - keep else 0

/-- The latest whole place at or before `n`. -/
def latest (l : List Item) : Nat → Nat
  | 0 => 0
  | n + 1 => if whole l (n + 1) then n + 1 else latest l n

/-- The first kept item: the latest whole place at or before the one wanted. -/
def cutAt (l : List Item) (keep : Nat) : Nat := latest l (want l keep)

/-- The plan: never while a call is open, which the items say; never when
what is owed exceeds the budget; else the cut. -/
def plan (l : List Item) (keep owed budget : Nat) : Plan :=
  if depth 0 l ≠ 0 then .open_ else if budget < owed then .tiny else .cut (cutAt l keep)

theorem latest_le (l : List Item) (n : Nat) : latest l n ≤ n := by
  induction n with
  | zero => simp [latest]
  | succ n ih =>
    unfold latest
    split <;> omega

theorem latest_whole (l : List Item) (n : Nat) : Whole l (latest l n) := by
  induction n with
  | zero => simp [latest, Whole, depth]
  | succ n ih =>
    unfold latest
    split
    · rename_i h
      simpa [whole, Whole] using h
    · exact ih

theorem latest_max (l : List Item) (n m : Nat) (h : Whole l m) (hm : m ≤ n) :
    m ≤ latest l n := by
  induction n with
  | zero => omega
  | succ n ih =>
    unfold latest
    split
    · exact hm
    · rename_i hw
      by_cases he : m = n + 1
      · subst he
        exact absurd (by simpa [whole, Whole] using h) hw
      · exact ih (by omega)

theorem want_keeps (l : List Item) (keep : Nat) :
    want l keep ≤ l.length ∧ min keep l.length ≤ l.length - want l keep := by
  unfold want
  split <;> omega

/-- A cut point never lies past the end of the conversation. -/
theorem cut_bounded (l : List Item) (keep : Nat) : cutAt l keep ≤ l.length := by
  have h1 := latest_le l (want l keep)
  have h2 := want_keeps l keep
  unfold cutAt
  omega

/-- A cut keeps at least the newest `keep` items (or all, when there are fewer). -/
theorem cut_keeps (l : List Item) (keep : Nat) :
    min keep l.length ≤ l.length - cutAt l keep := by
  have h1 := latest_le l (want l keep)
  have h2 := want_keeps l keep
  unfold cutAt
  omega

/-- The cut is at a whole place: no call before it lacks its result. -/
theorem cut_whole (l : List Item) (keep : Nat) : Whole l (cutAt l keep) :=
  latest_whole l (want l keep)

/-- And it is the latest such place that still keeps the newest `keep`. -/
theorem cut_latest (l : List Item) (keep n : Nat) (h : Whole l n) (hn : n ≤ want l keep) :
    n ≤ cutAt l keep :=
  latest_max l (want l keep) n h hn

theorem grouped_append (a b : List Item) (d : Nat) :
    grouped d (a ++ b) = (grouped d a && grouped (depth d a) b) := by
  induction a generalizing d with
  | nil => simp [grouped, depth]
  | cons x t ih =>
    cases x <;> simp [grouped, depth, ih, Bool.and_assoc]

/-- A cut at a whole place parts no result from its call: what is kept is a
conversation of its own, in which no result comes without its call. -/
theorem whole_parts_none (l : List Item) (n : Nat) (h : Grouped l) (hw : Whole l n) :
    Grouped (l.drop n) := by
  unfold Grouped at h ⊢
  rw [← List.take_append_drop n l, grouped_append] at h
  unfold Whole at hw
  rw [hw] at h
  simp at h
  exact h.2

/-- So the cut parts none. -/
theorem cut_parts_none (l : List Item) (keep : Nat) (h : Grouped l) :
    Grouped (l.drop (cutAt l keep)) :=
  whole_parts_none l (cutAt l keep) h (cut_whole l keep)

/-- The statement as it stood, under the weaker premise: the first kept item
is never a result. -/
theorem cut_pairs (l : List Item) (keep : Nat) (h : Grouped l) :
    l[cutAt l keep]? ≠ some .output := by
  have hg := cut_parts_none l keep h
  intro hc
  have hd : (l.drop (cutAt l keep))[0]? = some .output := by
    rw [List.getElem?_drop]; simpa using hc
  unfold Grouped at hg
  cases hl : l.drop (cutAt l keep) with
  | nil => rw [hl] at hd; simp at hd
  | cons x t =>
    rw [hl] at hd hg
    simp at hd
    subst hd
    simp [grouped] at hg

/-- A cut is refused while a call is open, and the items say that it is. -/
theorem plan_open (l : List Item) (keep owed budget : Nat) (h : depth 0 l ≠ 0) :
    plan l keep owed budget = .open_ := by
  simp [plan, h]

/-- A cut is refused when the rows owed exceed the room left. -/
theorem plan_tiny (l : List Item) (keep owed budget : Nat) (ho : depth 0 l = 0)
    (h : budget < owed) : plan l keep owed budget = .tiny := by
  simp [plan, ho, h]

/-- A cut is planned only with no call open, only when what is owed fits,
and only at `cutAt`. -/
theorem plan_cut_fits (l : List Item) (keep owed budget n : Nat)
    (h : plan l keep owed budget = .cut n) :
    depth 0 l = 0 ∧ owed ≤ budget ∧ n = cutAt l keep := by
  unfold plan at h
  by_cases ho : depth 0 l ≠ 0
  · simp [ho] at h
  · by_cases hb : budget < owed
    · simp [ho, hb] at h
    · simp [ho, hb] at h
      refine ⟨by simpa using ho, by omega, h.symm⟩

/-! ## Inside a turn -/

/-- As it stands in `Calculus.Compact`. -/
def due (context limit : Nat) : Bool := decide (0 < limit) && decide (limit ≤ context)

/-- What comes before a turn's next request. -/
inductive Before where
  /-- The request. -/
  | go
  /-- A cut first; `summary`: the model is asked for one. -/
  | cut (summary : Bool)
  deriving DecidableEq

/-- Asked when every call of the last response has its result (the proved
`request_needs_all_answered` of `Calculus.Batch`), before the request.
`since`: the turn's requests since a cut was last tried. `gap`: the fewest
requests between two tries. `left`: the model requests the turn may still
make. A turn with none left makes no request, so it is not cut; the summary
is a request of the turn and never its last. -/
def before (context limit since gap left : Nat) : Before :=
  if left = 0 then .go
  else if due context limit && decide (gap ≤ since) then .cut (decide (2 ≤ left))
  else .go

/-- A cut is tried only when one is due. -/
theorem cut_needs_due (context limit since gap left : Nat) (s : Bool)
    (h : before context limit since gap left = .cut s) : due context limit = true := by
  unfold before at h
  split at h; · cases h
  split at h
  · rename_i hd; simp at hd; exact hd.1
  · cases h

/-- Two tries are at least `gap` requests apart: a turn of large results is
not cut before every request. -/
theorem cut_spaced (context limit since gap left : Nat) (h : since < gap) :
    before context limit since gap left = .go := by
  unfold before
  split; · rfl
  have : ¬ gap ≤ since := by omega
  simp [this]

/-- A context at the limit goes uncut only for one of two reasons: a cut was
tried fewer than `gap` requests ago, or the turn has no request left. -/
theorem over_limit_only_spaced (context limit since gap left : Nat)
    (hd : due context limit = true) (h : before context limit since gap left = .go) :
    since < gap ∨ left = 0 := by
  unfold before at h
  split at h
  · rename_i hl; exact Or.inr hl
  · split at h
    · cases h
    · rename_i hn; simp [hd] at hn; exact Or.inl hn

/-- A turn with no request left is not cut: nothing would follow the cut. -/
theorem spent_never_cuts (context limit since gap : Nat) :
    before context limit since gap 0 = .go := by
  simp [before]

/-- The summary never takes the turn's last request: after it, the request
that the cut was made for can still be sent. -/
theorem summary_leaves_one (context limit since gap left : Nat)
    (h : before context limit since gap left = .cut true) : 2 ≤ left := by
  unfold before at h
  split at h; · cases h
  split at h
  · simpa using h
  · cases h

/-- With one request left the cut is made, without a summary. -/
theorem last_request_cuts_bare (context limit since gap : Nat)
    (hd : due context limit = true) (hg : gap ≤ since) :
    before context limit since gap 1 = .cut false := by
  simp [before, hd, hg]

/-- A limit of zero never cuts. -/
theorem never_cut_unlimited (context since gap left : Nat) :
    before context 0 since gap left = .go := by
  unfold before
  split; · rfl
  simp [due]

/-! ## Instances

Ground cases, each decided by evaluation: no law above holds only because
its premise is never true, and a mutant that fails only a proof script, and
no instance, has not been shown to change anything. -/

section Instances
open Item

/-- One response with two calls, as the harness writes it. -/
def two : List Item := [prompt, said, call, call, output, output, said]

example : grouped 0 two = true := by decide
example : grouped 0 [prompt, output] = false := by decide
example : grouped 0 [call, output, output] = false := by decide
example : whole two 2 = true := by decide
example : whole two 3 = false := by decide
example : whole two 5 = false := by decide
example : whole two 6 = true := by decide
-- Wanted at 5, between the two results: the cut goes back before both calls.
example : cutAt two 2 = 2 := by decide
-- Wanted at 4, at the first result: the same.
example : cutAt two 3 = 2 := by decide
example : cutAt two 1 = 6 := by decide
example : cutAt two 9 = 0 := by decide
example : cutAt [prompt, call, output, call, output] 1 = 3 := by decide
example : grouped 0 (two.drop (cutAt two 2)) = true := by decide
example : plan two 2 0 0 = .cut 2 := by decide
example : plan [prompt, call] 1 0 0 = .open_ := by decide
example : plan [prompt, call, call, output] 1 0 0 = .open_ := by decide
example : plan two 2 5 4 = .tiny := by decide
example : plan two 2 4 4 = .cut 2 := by decide

example : before 250 250 8 8 20 = .cut true := by decide
example : before 249 250 8 8 20 = .go := by decide
example : before 300 250 7 8 20 = .go := by decide
example : before 300 250 8 8 1 = .cut false := by decide
example : before 300 250 8 8 2 = .cut true := by decide
example : before 300 250 8 8 0 = .go := by decide
example : before 300 0 8 8 20 = .go := by decide

end Instances

end Calculus.Cut
