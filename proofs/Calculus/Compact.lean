/-!
# Where a conversation may be cut (#457, #1597)

A cut keeps the newest `keep` items and falls only at a whole place, where
no call lacks its result: a response may make several calls, and their
results stand after all of them. It is refused when the items are not
grouped (a result without a call that still lacks one), while a call is
open, and when the rows the harness must put back after it do not fit the
budget, so no obligation is silently dropped for room. `before` says whether
a cut is tried before a request of a turn (#1588).
-/
namespace Calculus.Compact

inductive Item where
  | prompt | said | call | output
  deriving DecidableEq

inductive Plan where
  | cut (n : Nat) | open_ | tiny
  /-- The items are not grouped: some result has no call before it. -/
  | parted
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

/-- The plan: never for items that are not grouped, and never while a call
is open, both of which the items say; never when what is owed exceeds the
budget; else the cut. -/
def plan (l : List Item) (keep owed budget : Nat) : Plan :=
  if grouped 0 l = false then .parted
  else if depth 0 l ≠ 0 then .open_
  else if budget < owed then .tiny
  else .cut (cutAt l keep)

/-- The latest whole place is not after the place asked for. -/
theorem latest_le (l : List Item) (n : Nat) : latest l n ≤ n := by
  induction n with
  | zero => simp [latest]
  | succ n ih =>
    unfold latest
    split <;> omega

/-- The latest whole place is whole. -/
theorem latest_whole (l : List Item) (n : Nat) : Whole l (latest l n) := by
  induction n with
  | zero => simp [latest, Whole, depth]
  | succ n ih =>
    unfold latest
    split
    · rename_i h
      simpa [whole, Whole] using h
    · exact ih

/-- No whole place up to the one asked for is later. -/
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

/-- The place wanted is inside the list and leaves at least what was asked to be kept, or all of it. -/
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

/-- Nothing that was not yet sent is dropped: when the host asks to keep at
least the items appended since the last request left (`unsent` of them),
the cut is before all of them. Proved from the definition, as `cut_keeps`
is. -/
theorem cut_keeps_unsent (l : List Item) (keep unsent : Nat) (h : unsent ≤ keep)
    (hl : unsent ≤ l.length) : cutAt l keep + unsent ≤ l.length := by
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

/-- Two lists of whole groups, one after the other, are one. -/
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

/-- Items that are not grouped are refused, whatever else holds. -/
theorem plan_parted (l : List Item) (keep owed budget : Nat) (h : grouped 0 l = false) :
    plan l keep owed budget = .parted := by
  simp [plan, h]

/-- A cut is refused while a call is open, and the items say that it is. -/
theorem plan_open (l : List Item) (keep owed budget : Nat) (hg : Grouped l)
    (h : depth 0 l ≠ 0) : plan l keep owed budget = .open_ := by
  unfold Grouped at hg
  simp [plan, hg, h]

/-- A cut is refused when the rows owed exceed the room left. -/
theorem plan_tiny (l : List Item) (keep owed budget : Nat) (hg : Grouped l)
    (ho : depth 0 l = 0) (h : budget < owed) : plan l keep owed budget = .tiny := by
  unfold Grouped at hg
  simp [plan, hg, ho, h]

/-- A cut is planned only for grouped items, only with no call open, only
when what is owed fits, and only at `cutAt`. -/
theorem plan_cut_fits (l : List Item) (keep owed budget n : Nat)
    (h : plan l keep owed budget = .cut n) :
    Grouped l ∧ depth 0 l = 0 ∧ owed ≤ budget ∧ n = cutAt l keep := by
  unfold plan at h
  by_cases hg : grouped 0 l = false
  · simp [hg] at h
  · by_cases ho : depth 0 l ≠ 0
    · simp [hg, ho] at h
    · by_cases hb : budget < owed
      · simp [hg, ho, hb] at h
      · simp [hg, ho, hb] at h
        refine ⟨by simpa [Grouped] using hg, by simpa using ho, by omega, h.symm⟩

/-- With no premise: whatever the host hands over, a planned cut parts no
result from its call. What is kept is a conversation of its own. -/
theorem plan_parts_none (l : List Item) (keep owed budget n : Nat)
    (h : plan l keep owed budget = .cut n) : Grouped (l.drop n) := by
  obtain ⟨hg, _, _, rfl⟩ := plan_cut_fits l keep owed budget n h
  exact cut_parts_none l keep hg

/-! ## Inside a turn -/

/-- A compaction is due when the context has reached the limit; never with
no limit (zero). -/
def due (context limit : Nat) : Bool := decide (0 < limit) && decide (limit ≤ context)

/-- Due exactly when the limit is set and the context has reached it. -/
theorem due_iff (context limit : Nat) : due context limit = true ↔ 0 < limit ∧ limit ≤ context := by
  simp [due]

/-- A zero limit is never due, however large the context. -/
theorem never_due_unlimited (context : Nat) : due context 0 = false := by
  simp [due]

/-- What comes before a turn's next request. -/
inductive Before where
  /-- The request. -/
  | go
  /-- A cut first; `summary`: the model is asked for one. -/
  | cut (summary : Bool)
  deriving DecidableEq

/-- The second mark: at or over it no gap holds back a try. Zero is no mark. -/
def over (context hard : Nat) : Bool := decide (0 < hard) && decide (hard ≤ context)

/-- Asked before every request of a turn, when every call of the last
response has its result (the proved `request_needs_all_answered` of
`Calculus.Batch`).

`reported`: the size the provider last reported. `added`: an estimate of
what was appended since (the results of the last response, a message the
operator typed), counted as the room is. Their sum is the size the request
is judged by: the provider's number alone lags by a whole response.
`limit`: the first mark, from which a cut is due. `hard`: the second mark.
`since`: the session's requests since a cut was last tried, `gap` at its
start and after a resume. `gap`: the fewest requests between two tries
under the second mark, and between two summaries anywhere. `left`: the
model requests the turn may still make.

A turn with none left makes no request, so it is not cut. The summary is a
request of the turn and never its last. -/
def before (reported added limit hard since gap left : Nat) : Before :=
  if left = 0 then .go
  else if over (reported + added) hard then .cut (decide (gap ≤ since) && decide (2 ≤ left))
  else if due (reported + added) limit && decide (gap ≤ since) then .cut (decide (2 ≤ left))
  else .go

/-- A cut is tried only at or over one of the two marks. -/
theorem cut_needs_due (reported added limit hard since gap left : Nat) (s : Bool)
    (h : before reported added limit hard since gap left = .cut s) :
    due (reported + added) limit = true ∨ over (reported + added) hard = true := by
  unfold before at h
  split at h; · cases h
  split at h
  · rename_i ho; exact Or.inr ho
  · split at h
    · rename_i hd; simp at hd; exact Or.inl hd.1
    · cases h

/-- What was appended since the provider's last report counts: a context
that the report alone puts under the first mark is cut when the results
since take it there. -/
theorem appended_counts (reported added limit hard since gap left : Nat)
    (hd : due (reported + added) limit = true) (hg : gap ≤ since) (hl : left ≠ 0) :
    ∃ s, before reported added limit hard since gap left = .cut s := by
  unfold before
  simp only [hl, ↓reduceIte]
  split
  · exact ⟨_, rfl⟩
  · simp [hd, hg]

/-- Under the second mark two tries are at least `gap` requests apart: a
turn of large results is not cut before every request. -/
theorem cut_spaced (reported added limit hard since gap left : Nat) (h : since < gap)
    (ho : over (reported + added) hard = false) :
    before reported added limit hard since gap left = .go := by
  unfold before
  split; · rfl
  have : ¬ gap ≤ since := by omega
  simp [ho, this]

/-- At or over the second mark no request leaves untried while the turn has
one left: the gap does not hold a try back there. -/
theorem hard_always_tries (reported added limit hard since gap left : Nat)
    (ho : over (reported + added) hard = true) (hl : left ≠ 0) :
    ∃ s, before reported added limit hard since gap left = .cut s := by
  unfold before
  simp [hl, ho]

/-- Two summaries are at least `gap` requests apart, at either mark. -/
theorem summaries_spaced (reported added limit hard since gap left : Nat)
    (h : before reported added limit hard since gap left = .cut true) : gap ≤ since := by
  unfold before at h
  split at h; · cases h
  split at h
  · simp at h; exact h.1
  · split at h
    · rename_i hd; simp at hd; exact hd.2
    · cases h

/-- A context at the first mark goes uncut only for one of two reasons: a
cut was tried fewer than `gap` requests ago, or the turn has no request
left. And then it is under the second mark. -/
theorem over_limit_only_spaced (reported added limit hard since gap left : Nat)
    (hd : due (reported + added) limit = true)
    (h : before reported added limit hard since gap left = .go) :
    (since < gap ∧ over (reported + added) hard = false) ∨ left = 0 := by
  unfold before at h
  split at h
  · rename_i hl; exact Or.inr hl
  · split at h
    · cases h
    · rename_i ho
      split at h
      · cases h
      · rename_i hn; simp [hd] at hn; exact Or.inl ⟨hn, by simpa using ho⟩

/-- A turn with no request left is not cut: nothing would follow the cut. -/
theorem spent_never_cuts (reported added limit hard since gap : Nat) :
    before reported added limit hard since gap 0 = .go := by
  simp [before]

/-- The summary never takes the turn's last request: after it, the request
that the cut was made for can still be sent. -/
theorem summary_leaves_one (reported added limit hard since gap left : Nat)
    (h : before reported added limit hard since gap left = .cut true) : 2 ≤ left := by
  unfold before at h
  split at h; · cases h
  split at h
  · simp at h; exact h.2
  · split at h
    · simpa using h
    · cases h

/-- With one request left a cut that is tried is made without a summary. -/
theorem last_request_cuts_bare (reported added limit hard since gap : Nat) (s : Bool)
    (h : before reported added limit hard since gap 1 = .cut s) : s = false := by
  unfold before at h
  split at h; · cases h
  split at h
  · simp at h; exact h
  · split at h
    · simp at h; exact h
    · cases h

/-- With neither mark set nothing is ever cut. -/
theorem never_cut_unlimited (reported added since gap left : Nat) :
    before reported added 0 0 since gap left = .go := by
  unfold before
  split; · rfl
  simp [due, over]

end Calculus.Compact
