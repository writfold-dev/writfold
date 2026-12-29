import Calculus.Approval
import Calculus.Grants
import Calculus.Provider
import Calculus.Web

/-!
# One authority (#1291)

Everything said about what a session may do is one list of statements, and
one decision is read off it: a mode, the operator's file, a project's file, a
rule, an answer and a child's missing rights are all statements
(`docs/rfcs/2026-12-24-one-authority.md`). The order of strength is: a no;
then a hold by an answer or by mode open; then a question; then a hold by a
file or a mode's default; then nothing said, which asks.

The word a list gives is read off the greatest strength among the covering
statements (`top`), so it does not depend on their order. Who may produce a
statement by the operator's own file, an answer or a mode is
`Calculus.Mode`'s askers and the host's reading of that file and of the
answers; here `Made` says which statements the constructors make.
-/
namespace Calculus.Authority

open Calculus.Approval (Mode Standing Class isPrefix)

inductive Act where
  | read | write | run | reach | fetch | send | commit | push | publish | deliver | report
  | kb | gate | plan | skill | spawn | mail | ask
  deriving DecidableEq

/-- Where a target lies: the work tree; `.git`, the KB or `.writfold/`;
outside; a guarded branch or a forced push. -/
inductive At where
  | tree | reserved | beyond | guarded
  deriving DecidableEq

inductive Far where
  | within | change | commit | beyond | guarded | reserved
  deriving DecidableEq

def Far.rank : Far → Nat
  | .within => 0
  | .change => 1
  | .commit => 2
  | .beyond => 3
  | .guarded => 4
  | .reserved => 5

/-- How far an act on a target reaches. -/
def far (a : Act) (t : At) : Far :=
  match a, t with
  | .write, .reserved => .reserved
  | .run, .reserved => .reserved
  | _, .guarded => .guarded
  | .reach, _ => .beyond
  | .fetch, _ => .beyond
  | .send, _ => .beyond
  | .push, _ => .beyond
  | .publish, _ => .beyond
  | .deliver, _ => .beyond
  | _, .beyond => .beyond
  | .commit, _ => .commit
  | .write, .tree => .change
  | _, _ => .within

/-- The act an agent's grant is about. -/
def actOf : Grants.Effect → Act
  | .read => .read
  | .write => .write
  | .shell => .run
  | .network => .reach
  | .kb => .kb
  | .gate => .gate
  | .plan => .plan
  | .skill => .skill
  | .spawn => .spawn
  | .mail => .mail
  | .deliver => .deliver
  | .publish => .publish
  | .commit => .commit
  | .ask => .ask

/-- Two grants are about two acts. -/
theorem actOf_injective (a b : Grants.Effect) (h : actOf a = actOf b) : a = b := by
  cases a <;> cases b <;> first | rfl | cases h

structure Effect where
  act : Act
  place : At
  name : List Nat
  call : Nat

def Effect.far (e : Effect) : Far := Authority.far e.act e.place

inductive Name where
  | any
  | under (words : List Nat)
  | but (list : List (List Nat))

structure Scope where
  act : Option Act
  lo : Far
  hi : Far
  name : Name
  call : Option Nat

inductive Word where
  | no | ask | hold
  deriving DecidableEq

inductive By where
  | rule (id : Nat) | ownFile | project | parent | reserved | mode (m : Mode)
  | answer (request : Nat) | noOperator | nobody
  deriving DecidableEq

structure Said where
  word : Word
  by_ : By
  scope : Scope

/-! ## The constructors -/

def clip (s : Scope) (most : Far) : Scope :=
  if most.rank < s.hi.rank then { s with hi := most } else s

def across (act : Option Act) (lo hi : Far) : Scope := ⟨act, lo, hi, .any, none⟩

def ownFile (w : Word) (s : Scope) : Said :=
  ⟨w, .ownFile, if w = .hold then clip s .beyond else s⟩

def project (w : Word) (s : Scope) : Option Said :=
  match w with
  | .hold => none
  | _ => some ⟨w, .project, s⟩

def rule (id : Nat) (deny : Bool) (call : Nat) : Said :=
  ⟨if deny then .no else .ask, .rule id, ⟨none, .within, .reserved, .any, some call⟩⟩

def reserved : Said := ⟨.no, .reserved, across none .reserved .reserved⟩

def modeHi : Mode → Far
  | .confirm => .within
  | .auto => .change
  | .flow => .commit
  | .open => .guarded

def mode (m : Mode) : List Said :=
  ⟨.hold, .mode m, across none .within (modeHi m)⟩ ::
    match m with
    | .confirm => [⟨.ask, .mode m, across none .change .commit⟩,
        ⟨.ask, .mode m, across (some .write) .beyond .beyond⟩]
    | _ => []

/-- The targets beginning with these words; with no word, every target. -/
def beginning (words : List Nat) : Name := if words = [] then .any else .under words

/-- The yes to a question about an effect: its act and rung, and either this
call and its whole name, or for the session the first `n` words of the name,
which nothing guarded or reserved has. -/
def answer (request : Nat) (e : Effect) (wide : Option Nat) : Option Said :=
  match wide with
  | none => some ⟨.hold, .answer request,
      ⟨some e.act, e.far, e.far, beginning e.name, some e.call⟩⟩
  | some n =>
    if Far.beyond.rank < e.far.rank then none
    else if e.name.take n = [] then none
    else some ⟨.hold, .answer request,
      ⟨some e.act, e.far, e.far, .under (e.name.take n), none⟩⟩

/-- The answer for the session to the whole act: every target at the effect's
rung, and no statement above beyond. It is asked for by name, so a name that
came out empty is never one. -/
def answerWhole (request : Nat) (e : Effect) : Option Said :=
  if Far.beyond.rank < e.far.rank then none
  else some ⟨.hold, .answer request, ⟨some e.act, e.far, e.far, .any, none⟩⟩

/-! ## A free run

A run past the sandbox to what is guarded is the operator's own shell: it can
do what other acts name, so a no about any of them keeps it in the sandbox.
Reserved places are not implied: every session says `reserved`, and git writes
`.git` from a free shell. -/

/-- What a free run implies. -/
def implied : List (Act × At) :=
  [Act.read, .write, .reach, .commit, .push, .publish, .deliver, .gate, .plan].flatMap fun a =>
    [At.tree, .beyond, .guarded].map fun t => (a, t)

def freeRun (a : Act) (t : At) : Bool := decide (a = .run) && decide ((far a t).rank = Far.guarded.rank)

/-- Whether a scope could be about an act on a place in this call: the
target's name is not known. -/
def might (s : Scope) (a : Act) (t : At) (call : Nat) : Bool :=
  (match s.act with | none => true | some x => decide (x = a)) &&
    decide (s.lo.rank ≤ (far a t).rank) && decide ((far a t).rank ≤ s.hi.rank) &&
    (match s.call with | none => true | some c => decide (c = call))

def implies (s : Scope) (call : Nat) : Bool := implied.any fun x => might s x.1 x.2 call

/-- Whether this statement bars a free run of the call. -/
def bar (call : Nat) (s : Said) : Bool := decide (s.word = .no) && implies s.scope call

/-- Whose no keeps a free run of this call in the sandbox. -/
def bars (l : List Said) (call : Nat) : Option By := (l.find? (bar call)).map (·.by_)

/-! ## A child's missing rights

Outside open a right the parent may lend is a question for the one call: the
question is stronger than a file's or a mode's hold, so only an answer
passes it. A question bars no free run, so a lent act a free run implies
keeps the run in the sandbox by a no of its own. In open nothing is lent:
open's hold would beat the question. For a mode that is not open the list
does not depend on which mode it is, so `mode_monotone` still orders a child
among confirm, auto and flow. -/

/-- A right the child does not have. -/
def lack (a : Act) : Said := ⟨.no, .parent, across (some a) .within .reserved⟩

/-- A right the child may be lent for one call. -/
def asked (a : Act) : Said := ⟨.ask, .parent, across (some a) .within .reserved⟩

/-- No free run. -/
def unfree : Said := ⟨.no, .parent, across (some .run) .guarded .guarded⟩

def impliedAct (a : Act) : Bool := implied.any fun x => decide (x.1 = a)

def attenuate (lacks askable : List Act) (m : Mode) : List Said :=
  lacks.flatMap fun a =>
    if m ≠ .open ∧ a ∈ askable then asked a :: (if impliedAct a = true then [unfree] else [])
    else [lack a]

/-! ## The decision -/

def under (words name : List Nat) : Bool := !words.isEmpty && isPrefix words name

def named (n : Name) (e : Effect) : Bool :=
  match n with
  | .any => true
  | .under w => under w e.name
  | .but l => l.all fun w => !under w e.name

def covers (s : Scope) (e : Effect) : Bool :=
  (match s.act with | none => true | some a => decide (a = e.act)) &&
    decide (s.lo.rank ≤ e.far.rank) && decide (e.far.rank ≤ s.hi.rank) &&
    (match s.call with | none => true | some c => decide (c = e.call)) && named s.name e

def strength (s : Said) : Nat :=
  match s.word, s.by_ with
  | .no, _ => 4
  | .hold, .answer _ => 3
  | .hold, .mode .open => 3
  | .ask, _ => 2
  | .hold, _ => 1

def wordOf : Word → Decision
  | .no => .deny
  | .ask => .ask
  | .hold => .pass

/-- A statement's word denies exactly when it is a no. -/
theorem wordOf_deny_iff (w : Word) : wordOf w = .deny ↔ w = .no := by
  cases w <;> simp [wordOf]

structure Decided where
  word : Decision
  by_ : By
  deriving DecidableEq

/-- The strongest so far: its strength, nothing being 0, and its word. -/
abbrev Best := Nat × Decided

def step (e : Effect) (b : Best) (s : Said) : Best :=
  if covers s.scope e = true ∧ b.1 < strength s then (strength s, ⟨wordOf s.word, s.by_⟩) else b

def nothing : Best := (0, ⟨.ask, .nobody⟩)

def strongest (l : List Said) (e : Effect) : Decided := (l.foldl (step e) nothing).2

def settled (d : Decided) (present mayAsk : Bool) : Decided :=
  if d.word = .ask ∧ mayAsk = false then ⟨.deny, .parent⟩
  else if d.word = .ask ∧ present = false then ⟨.deny, .noOperator⟩
  else d

/-- A free run that a no bars is refused, before a question about it is put
or denied for want of somebody to ask. -/
def barred (l : List Said) (e : Effect) (d : Decided) : Decided :=
  if d.word ≠ .deny ∧ freeRun e.act e.place = true then
    match bars l e.call with
    | some b => ⟨.deny, b⟩
    | none => d
  else d

/-- The strongest statement's word, unless a no bars a free run. -/
def found (l : List Said) (e : Effect) : Decided := barred l e (strongest l e)

def decide' (l : List Said) (e : Effect) (present mayAsk : Bool) : Decided :=
  settled (found l e) present mayAsk

structure Named where
  would : Bool
  at_ : Nat
  by_ : By

structure Permitted where
  word : Decision
  held : List Named
  asks : List Nat
  refused : Option Named
  dropped : List Named

/-- One thing the call must do, at its place. -/
def mustStep (l : List Said) (present mayAsk : Bool) (p : Permitted) (x : Effect × Nat) :
    Permitted :=
  let d := decide' l x.1 present mayAsk
  let n : Named := ⟨false, x.2, d.by_⟩
  let p := { p with word := Decision.join p.word d.word }
  match d.word with
  | .pass => { p with held := p.held ++ [n] }
  | .ask => { p with asks := p.asks ++ [x.2] }
  | .deny => { p with refused := if p.refused.isNone then some n else p.refused }

/-- One thing the call would also use. -/
def wouldStep (l : List Said) (p : Permitted) (x : Effect × Nat) : Permitted :=
  let d := found l x.1
  let n : Named := ⟨true, x.2, d.by_⟩
  match d.word with
  | .pass => { p with held := p.held ++ [n] }
  | .ask => p
  | .deny => { p with dropped := p.dropped ++ [n] }

def permit (l : List Said) (must would : List Effect) (present mayAsk : Bool) : Permitted :=
  would.zipIdx.foldl (wouldStep l)
    (must.zipIdx.foldl (mustStep l present mayAsk) ⟨.pass, [], [], none, []⟩)

/-! ## The strength a list reaches -/

/-- What one statement contributes. -/
def weight (e : Effect) (s : Said) : Nat := if covers s.scope e then strength s else 0

def top (e : Effect) : List Said → Nat
  | [] => 0
  | s :: l => max (weight e s) (top e l)

def wordAt : Nat → Decision
  | 0 => .ask
  | 1 => .pass
  | 2 => .ask
  | 3 => .pass
  | _ => .deny

/-- How loose a word is: deny, then ask, then pass. -/
def loose : Decision → Nat
  | .deny => 0
  | .ask => 1
  | .pass => 2

/-- Every statement counts for something. -/
theorem strength_pos (s : Said) : 1 ≤ strength s := by
  unfold strength; split <;> omega

/-- Nothing is stronger than a no. -/
theorem strength_le (s : Said) : strength s ≤ 4 := by
  unfold strength; split <;> omega

/-- A strength gives its statement's word. -/
theorem wordAt_strength (s : Said) : wordAt (strength s) = wordOf s.word := by
  obtain ⟨w, b, sc⟩ := s
  cases w <;> cases b <;> (try (rename_i m; cases m)) <;> rfl

/-- A no and nothing else has the greatest strength. -/
theorem strength_four (s : Said) : strength s = 4 ↔ s.word = .no := by
  obtain ⟨w, b, sc⟩ := s
  cases w <;> cases b <;> (try (rename_i m; cases m)) <;> simp [strength]

/-- No statement weighs more than a no. -/
theorem weight_le (e : Effect) (s : Said) : weight e s ≤ 4 := by
  unfold weight; split
  · exact strength_le s
  · omega

/-- No list reaches past a no. -/
theorem top_le (e : Effect) (l : List Said) : top e l ≤ 4 := by
  induction l with
  | nil => simp [top]
  | cons s l ih => simp only [top]; have := weight_le e s; omega

/-- Two lists together reach what the stronger of them reaches. -/
theorem top_append (e : Effect) (a b : List Said) : top e (a ++ b) = max (top e a) (top e b) := by
  induction a with
  | nil => simp [top]
  | cons s a ih => simp only [List.cons_append, top, ih]; omega

/-- A list reaches at least what each of its statements does. -/
theorem weight_le_top (e : Effect) (l : List Said) (s : Said) (h : s ∈ l) :
    weight e s ≤ top e l := by
  induction l with
  | nil => cases h
  | cons t l ih =>
    simp only [top]
    rcases List.mem_cons.mp h with rfl | h
    · omega
    · have := ih h; omega

/-- What a list reaches, one of its covering statements reaches. -/
theorem top_attained (e : Effect) (l : List Said) (h : 0 < top e l) :
    ∃ s ∈ l, covers s.scope e = true ∧ strength s = top e l := by
  induction l with
  | nil => simp [top] at h
  | cons t l ih =>
    simp only [top] at h ⊢
    by_cases ht : top e l < weight e t
    · have hw : 0 < weight e t := by omega
      have hc : covers t.scope e = true := by
        unfold weight at hw; split at hw
        · assumption
        · omega
      refine ⟨t, List.mem_cons_self, hc, ?_⟩
      have : weight e t = strength t := by simp [weight, hc]
      omega
    · obtain ⟨s, hs, hc, he⟩ := ih (by omega)
      exact ⟨s, List.mem_cons_of_mem _ hs, hc, by omega⟩

/-- The fold reaches the greatest strength, keeps the word of that strength,
and names a statement that says it. -/
theorem fold_spec (e : Effect) (l : List Said) (b : Best) (hb : b.2.word = wordAt b.1) :
    let r := l.foldl (step e) b
    r.1 = max b.1 (top e l) ∧ r.2.word = wordAt r.1 ∧
      (r = b ∨ ∃ s ∈ l, covers s.scope e = true ∧ r = (strength s, ⟨wordOf s.word, s.by_⟩)) := by
  induction l generalizing b with
  | nil => simp [top, hb]
  | cons t l ih =>
    have hb' : (step e b t).2.word = wordAt (step e b t).1 := by
      unfold step; split
      · simp [wordAt_strength]
      · exact hb
    have h1 : (step e b t).1 = max b.1 (weight e t) := by
      unfold step weight
      by_cases hc : covers t.scope e = true
      · by_cases hl : b.1 < strength t
        · simp [hc, hl]; omega
        · simp [hc, hl]; omega
      · simp [hc]
    obtain ⟨a, b', c⟩ := ih (step e b t) hb'
    refine ⟨?_, b', ?_⟩
    · simp only [List.foldl_cons, top]; rw [a, h1]; omega
    · rcases c with c | ⟨s, hs, hc, hr⟩
      · by_cases hstep : covers t.scope e = true ∧ b.1 < strength t
        · right
          refine ⟨t, List.mem_cons_self, hstep.1, ?_⟩
          simp only [List.foldl_cons, c]; simp [step, hstep]
        · left; simp only [List.foldl_cons, c]; simp [step, hstep]
      · exact Or.inr ⟨s, List.mem_cons_of_mem _ hs, hc, hr⟩

/-- The word of a list is read off what it reaches. -/
theorem strongest_word (l : List Said) (e : Effect) :
    (strongest l e).word = wordAt (top e l) := by
  have h := fold_spec e l nothing rfl
  unfold strongest
  rw [h.2.1, h.1]
  simp [nothing]

/-- A word that is not a question by nobody is said by a covering statement. -/
theorem strongest_named (l : List Said) (e : Effect) (h : 0 < top e l) :
    ∃ s ∈ l, covers s.scope e = true ∧ strength s = top e l ∧
      strongest l e = ⟨wordOf s.word, s.by_⟩ := by
  have hs := fold_spec e l nothing rfl
  rcases hs.2.2 with c | ⟨s, hm, hc, hr⟩
  · have := hs.1; rw [c] at this; simp [nothing] at this; omega
  · refine ⟨s, hm, hc, ?_, by simp [strongest, hr]⟩
    have := hs.1; rw [hr] at this; simpa [nothing] using this

/-- A free run that some no bars. -/
def stopped (l : List Said) (e : Effect) : Bool :=
  freeRun e.act e.place && (bars l e.call).isSome

/-- The word of a list before anybody is asked. -/
def heard (l : List Said) (e : Effect) : Decision :=
  if stopped l e = true then .deny else wordAt (top e l)

/-- What is found has that word. -/
theorem found_word (l : List Said) (e : Effect) : (found l e).word = heard l e := by
  unfold found barred heard stopped
  have hs := strongest_word l e
  by_cases hf : freeRun e.act e.place = true
  · cases hb : bars l e.call with
    | none => simp [hf, hs]
    | some b =>
      by_cases hd : (strongest l e).word = .deny
      · simp [hf, hd]
      · simp [hf, hd]
  · simp [hf, hs]

/-- The decision is that word, denied where a question may not be put. -/
theorem decide_word (l : List Said) (e : Effect) (p m : Bool) :
    (decide' l e p m).word =
      if heard l e = .ask ∧ (m = false ∨ p = false) then .deny else heard l e := by
  unfold decide' settled
  rw [← found_word]
  cases h : (found l e).word <;> cases p <;> cases m <;> simp [h]

/-- A list whose word is no looser decides no more loosely. -/
theorem loose_decide_le (l l' : List Said) (e : Effect) (p m m' : Bool)
    (hm : m' = true → m = true) (h : loose (heard l' e) ≤ loose (heard l e)) :
    loose (decide' l' e p m').word ≤ loose (decide' l e p m).word := by
  rw [decide_word, decide_word]
  revert h
  generalize heard l e = a
  generalize heard l' e = b
  cases a <;> cases b <;> cases p <;> cases m <;> cases m' <;> simp_all [loose]

/-- A list is no looser when it reaches no looser a word and bars at least as
much. -/
theorem heard_le (l l' : List Said) (e : Effect)
    (ht : loose (wordAt (top e l')) ≤ loose (wordAt (top e l)))
    (hb : (bars l e.call).isSome = true → (bars l' e.call).isSome = true) :
    loose (heard l' e) ≤ loose (heard l e) := by
  unfold heard stopped
  by_cases h' : (freeRun e.act e.place && (bars l' e.call).isSome) = true
  · rw [if_pos h']; simp [loose]
  · have h : ¬ (freeRun e.act e.place && (bars l e.call).isSome) = true := by
      intro x
      rw [Bool.and_eq_true] at x h'
      exact h' ⟨x.1, hb x.2⟩
    rw [if_neg h', if_neg h]; exact ht

/-- More statements bar no less. -/
theorem bars_within (l l' : List Said) (call : Nat) (h : ∀ s ∈ l, s ∈ l')
    (hb : (bars l call).isSome = true) : (bars l' call).isSome = true := by
  unfold bars at hb ⊢
  rw [Option.isSome_map, List.find?_isSome] at hb ⊢
  obtain ⟨s, hs, hp⟩ := hb
  exact ⟨s, h s hs, hp⟩

/-- Statements none of which is a no bar nothing more. -/
theorem bars_without (ms l : List Said) (call : Nat) (h : ∀ s ∈ ms, s.word ≠ .no) :
    bars (ms ++ l) call = bars l call := by
  have : ms.find? (bar call) = none := by
    rw [List.find?_eq_none]
    intro s hs
    simp [bar, h s hs]
  simp [bars, List.find?_append, this]

/-- Who bars is a covering no of the list. -/
theorem bars_named (l : List Said) (call : Nat) (b : By) (h : bars l call = some b) :
    ∃ s ∈ l, s.word = .no ∧ s.by_ = b ∧ implies s.scope call = true := by
  unfold bars at h
  obtain ⟨s, hf, hb⟩ := Option.map_eq_some_iff.mp h
  have hp := List.find?_some hf
  simp only [bar, Bool.and_eq_true, decide_eq_true_eq] at hp
  exact ⟨s, List.mem_of_find?_eq_some hf, hp.1, hb, hp.2⟩

/-! ## The laws -/

/-- A no that covers an effect refuses it, whatever else was said. -/
theorem no_dominates (l : List Said) (e : Effect) (p m : Bool) (s : Said) (h : s ∈ l)
    (hn : s.word = .no) (hc : covers s.scope e = true) : (decide' l e p m).word = .deny := by
  have h1 := weight_le_top e l s h
  have h2 : weight e s = 4 := by simp [weight, hc, (strength_four s).2 hn]
  have h3 := top_le e l
  have : top e l = 4 := by omega
  have hd : heard l e = .deny := by unfold heard; simp [this, wordAt]
  simp [decide_word, hd]

/-- A reserved place is refused in every mode. -/
theorem reserved_always_denied (l : List Said) (e : Effect) (p m : Bool) (h : reserved ∈ l)
    (hf : e.far = .reserved) : (decide' l e p m).word = .deny := by
  apply no_dominates l e p m reserved h rfl
  simp [covers, reserved, across, named, hf]

/-- In open nothing asks, and only a no refuses: one that covers the effect
or, for a free run, bars it. -/
theorem open_refuses_only_by_no (l : List Said) (e : Effect) (p m : Bool)
    (hm : ∀ s ∈ mode .open, s ∈ l) (hr : reserved ∈ l) :
    (decide' l e p m).word ≠ .ask ∧
      ((decide' l e p m).word = .deny →
        ∃ s ∈ l, s.word = .no ∧ s.by_ = (decide' l e p m).by_ ∧
          (covers s.scope e = true ∨
            (freeRun e.act e.place = true ∧ implies s.scope e.call = true))) := by
  have h3 : 3 ≤ top e l := by
    by_cases hf : e.far = .reserved
    · have hc : covers reserved.scope e = true := by simp [covers, reserved, across, named, hf]
      have := weight_le_top e l reserved hr
      have h4 : weight e reserved = 4 := by
        unfold weight; rw [if_pos hc]; rfl
      omega
    · have hs := hm ⟨.hold, .mode .open, across none .within .guarded⟩ (by simp [mode, modeHi])
      have hc : covers (across none .within .guarded) e = true := by
        cases h : e.far <;> simp_all [covers, across, named, Far.rank]
      have := weight_le_top e l _ hs
      simp [weight, hc, strength] at this
      exact this
  have h4 := top_le e l
  obtain ⟨s, hs, hc, hst, he⟩ := strongest_named l e (by omega)
  have hw : wordOf s.word ≠ .ask := by
    rw [← wordAt_strength, hst]
    have : top e l = 3 ∨ top e l = 4 := by omega
    rcases this with h | h <;> rw [h] <;> decide
  have never : (found l e).word ≠ .ask := by
    unfold found barred
    split
    · split
      · simp
      · rw [he]; exact hw
    · rw [he]; exact hw
  have hd : decide' l e p m = found l e := by
    unfold decide' settled; simp [never]
  rw [hd]
  unfold found barred
  by_cases hfree : (strongest l e).word ≠ .deny ∧ freeRun e.act e.place = true
  · rw [if_pos hfree]
    cases hb : bars l e.call with
    | some b =>
      obtain ⟨t, ht, hn, hby, hi⟩ := bars_named l e.call b hb
      exact ⟨by simp, fun _ => ⟨t, ht, hn, hby, Or.inr ⟨hfree.2, hi⟩⟩⟩
    | none =>
      simp only
      rw [he] at hfree ⊢
      refine ⟨hw, fun hdeny => ?_⟩
      exact absurd hdeny hfree.1
  · rw [if_neg hfree, he]
    refine ⟨hw, fun hdeny => ?_⟩
    refine ⟨s, hs, ?_, rfl, Or.inl hc⟩
    simp only at hdeny
    cases h : s.word <;> simp [h, wordOf] at hdeny ⊢

/-- Statements that are all noes only take away, whether or not the one who
is bound by them may still ask. -/
theorem noes_only_narrow (l ns : List Said) (e : Effect) (p m m' : Bool)
    (hm : m' = true → m = true) (hn : ∀ s ∈ ns, s.word = .no) :
    loose (decide' (l ++ ns) e p m').word ≤ loose (decide' l e p m).word := by
  apply loose_decide_le l (l ++ ns) e p m m' hm
  apply heard_le l (l ++ ns) e _ (bars_within l (l ++ ns) e.call fun s h => List.mem_append_left _ h)
  rw [top_append]
  by_cases h : 0 < top e ns
  · obtain ⟨s, hs, _, hst⟩ := top_attained e ns h
    have h4 := (strength_four s).2 (hn s hs)
    have := top_le e l
    have : max (top e l) (top e ns) = 4 := by omega
    simp [this, wordAt, loose]
  · have : max (top e l) (top e ns) = top e l := by omega
    rw [this]; omega

/-- Statements none of which holds only take away. -/
theorem no_holds_only_narrow (l ps : List Said) (e : Effect) (p m m' : Bool)
    (hm : m' = true → m = true) (hp : ∀ s ∈ ps, s.word ≠ .hold) :
    loose (decide' (l ++ ps) e p m').word ≤ loose (decide' l e p m).word := by
  apply loose_decide_le l (l ++ ps) e p m m' hm
  apply heard_le l (l ++ ps) e _ (bars_within l (l ++ ps) e.call fun s h => List.mem_append_left _ h)
  rw [top_append]
  by_cases h : top e l < top e ps
  · have hmax : max (top e l) (top e ps) = top e ps := by omega
    obtain ⟨s, hs, _, hst⟩ := top_attained e ps (by omega)
    have h2 : top e ps = 2 ∨ top e ps = 4 := by
      have := hp s hs
      rw [← hst]
      cases hw : s.word
      · exact Or.inr ((strength_four s).2 hw)
      · left; simp [strength, hw]
      · exact absurd hw this
    rw [hmax]
    rcases h2 with h2 | h2
    · have : top e l = 0 ∨ top e l = 1 := by omega
      rcases this with h0 | h0 <;> rw [h0, h2] <;> decide
    · simp [h2, wordAt, loose]
  · have : max (top e l) (top e ps) = top e l := by omega
    rw [this]; omega

/-- With nothing to lend, each missing right is a no. -/
theorem attenuate_none (lacks : List Act) (md : Mode) :
    attenuate lacks [] md = lacks.map lack := by
  unfold attenuate
  induction lacks with
  | nil => rfl
  | cons a lacks ih => rw [List.flatMap_cons, ih]; simp

/-- What a child's missing rights say. -/
theorem attenuate_mem (lacks askable : List Act) (md : Mode) (s : Said)
    (h : s ∈ attenuate lacks askable md) :
    ∃ a ∈ lacks, (md ≠ .open ∧ a ∈ askable ∧ (s = asked a ∨ (s = unfree ∧ impliedAct a = true))) ∨
      (¬ (md ≠ .open ∧ a ∈ askable) ∧ s = lack a) := by
  obtain ⟨a, ha, hs⟩ := List.mem_flatMap.mp h
  refine ⟨a, ha, ?_⟩
  by_cases c : md ≠ .open ∧ a ∈ askable
  · left
    rw [if_pos c] at hs
    refine ⟨c.1, c.2, ?_⟩
    rcases List.mem_cons.mp hs with h | h
    · exact Or.inl h
    · by_cases i : impliedAct a = true
      · rw [if_pos i] at h; exact Or.inr ⟨List.mem_singleton.mp h, i⟩
      · rw [if_neg i] at h; cases h
  · right
    rw [if_neg c] at hs
    exact ⟨c, List.mem_singleton.mp hs⟩

/-- A child's statements hold nothing. -/
theorem attenuate_never_holds (lacks askable : List Act) (md : Mode) :
    ∀ s ∈ attenuate lacks askable md, s.word ≠ .hold := by
  intro s hs
  obtain ⟨a, _, h⟩ := attenuate_mem lacks askable md s hs
  rcases h with ⟨_, _, rfl | ⟨rfl, _⟩⟩ | ⟨_, rfl⟩ <;> simp [asked, unfree, lack]

/-- A child's missing rights only take away. -/
theorem attenuate_narrows (l : List Said) (lacks askable : List Act) (md : Mode) (e : Effect)
    (p m m' : Bool) (hm : m' = true → m = true) :
    loose (decide' (l ++ attenuate lacks askable md) e p m').word ≤
      loose (decide' l e p m).word :=
  no_holds_only_narrow l _ e p m m' hm (attenuate_never_holds lacks askable md)

/-- A child's child has no more than the child. -/
theorem attenuate_trans (l : List Said) (a x b y : List Act) (md : Mode) (e : Effect)
    (p m : Bool) :
    loose (decide' (l ++ attenuate a x md ++ attenuate b y md) e p m).word ≤
      loose (decide' (l ++ attenuate a x md) e p m).word :=
  attenuate_narrows _ b y md e p m m id

/-- What a child lacks and may not be lent it is refused; in open nothing is
lent. -/
theorem lacking_is_denied (l : List Said) (lacks askable : List Act) (md : Mode) (e : Effect)
    (p m : Bool) (h : e.act ∈ lacks) (hf : e.act ∉ askable ∨ md = .open) :
    (decide' (l ++ attenuate lacks askable md) e p m).word = .deny := by
  apply no_dominates _ e p m (lack e.act)
  · apply List.mem_append_right
    refine List.mem_flatMap.mpr ⟨e.act, h, ?_⟩
    have c : ¬ (md ≠ .open ∧ e.act ∈ askable) := by
      rintro ⟨x, y⟩
      rcases hf with hf | hf
      · exact hf y
      · exact x hf
    rw [if_neg c]; exact List.mem_singleton.mpr rfl
  · rfl
  · cases hf : e.far <;> simp [lack, covers, across, named, hf, Far.rank]

/-- A project's statements only take away. -/
theorem project_only_narrows (l ps : List Said) (e : Effect) (p m : Bool)
    (hp : ∀ s ∈ ps, ∃ w sc, project w sc = some s) :
    loose (decide' (l ++ ps) e p m).word ≤ loose (decide' l e p m).word := by
  apply no_holds_only_narrow l ps e p m m id
  intro s hs
  obtain ⟨w, sc, h⟩ := hp s hs
  cases w <;> simp [project] at h <;> subst h <;> simp

/-- A cut scope reaches no farther than the cut. -/
theorem clip_hi (sc : Scope) (most : Far) : (clip sc most).hi.rank ≤ most.rank := by
  unfold clip; split
  · exact Nat.le_refl _
  · omega

/-- A scope covers nothing farther than it reaches. -/
theorem not_covers_past (sc : Scope) (e : Effect) (h : sc.hi.rank < e.far.rank) :
    covers sc e = false := by
  have : ¬ e.far.rank ≤ sc.hi.rank := by omega
  simp [covers, this]

/-- A hold in the operator's file covers nothing past beyond. -/
theorem own_file_stops_short (sc : Scope) (e : Effect) (h : Far.beyond.rank < e.far.rank) :
    covers (ownFile .hold sc).scope e = false := by
  apply not_covers_past
  have := clip_hi sc .beyond
  simp [ownFile]
  omega

/-- A rule's statement covers the call it was made of and no other. -/
theorem rule_covers_its_call (id : Nat) (deny : Bool) (call : Nat) (e : Effect) :
    covers (rule id deny call).scope e = true ↔ call = e.call := by
  cases h : e.far <;> simp [covers, rule, named, h, Far.rank]

/-- The statements the constructors make. -/
inductive Made : Said → Prop where
  | ownFile (w sc) : Made (ownFile w sc)
  | project (w sc s) : project w sc = some s → Made s
  | rule (id deny call) : Made (rule id deny call)
  | reserved : Made reserved
  | mode (m s) : s ∈ mode m → Made s
  | answer (r e w s) : answer r e w = some s → Made s
  | whole (r e s) : answerWhole r e = some s → Made s
  | attenuate (lacks askable md s) : s ∈ attenuate lacks askable md → Made s

/-- A made hold is by the operator's own file, a mode or an answer. -/
theorem made_hold (s : Said) (h : Made s) (hw : s.word = .hold) :
    s.by_ = .ownFile ∨ (∃ m, s.by_ = .mode m) ∨ (∃ r, s.by_ = .answer r) := by
  cases h with
  | ownFile w sc => exact Or.inl rfl
  | project w sc s h =>
    cases w <;> simp [Authority.project] at h <;> subst h <;> simp at hw
  | rule id deny call => cases deny <;> simp [Authority.rule] at hw
  | reserved => simp [Authority.reserved] at hw
  | mode m s h =>
    have every : ∀ t ∈ Authority.mode m, t.by_ = .mode m := by
      intro t ht
      cases m <;> simp only [Authority.mode, List.mem_cons, List.not_mem_nil, or_false] at ht <;>
        first
          | (rcases ht with rfl | rfl | rfl <;> rfl)
          | (subst ht; rfl)
    exact Or.inr (Or.inl ⟨m, every s h⟩)
  | answer r e w s h =>
    refine Or.inr (Or.inr ⟨r, ?_⟩)
    cases w with
    | none => simp [Authority.answer] at h; subst h; rfl
    | some n =>
      simp [Authority.answer] at h
      obtain ⟨_, _, rfl⟩ := h; rfl
  | whole r e s h =>
    refine Or.inr (Or.inr ⟨r, ?_⟩)
    simp [Authority.answerWhole] at h
    obtain ⟨_, rfl⟩ := h; rfl
  | attenuate lacks askable md s h =>
    exact absurd hw (attenuate_never_holds lacks askable md s h)

/-- Only the operator widens: a statement the list would be stricter without
is a hold by the operator's own file, an answer or a mode. -/
theorem only_operator_widens (a b : List Said) (x : Said) (e : Effect) (p m : Bool)
    (hx : Made x)
    (h : loose (decide' (a ++ b) e p m).word < loose (decide' (a ++ x :: b) e p m).word) :
    x.word = .hold ∧ (x.by_ = .ownFile ∨ (∃ md, x.by_ = .mode md) ∨ (∃ r, x.by_ = .answer r)) := by
  have hw : x.word = .hold := by
    rcases Decidable.em (x.word = .hold) with yes | hc
    · exact yes
    exfalso
    have : loose (decide' (a ++ x :: b) e p m).word ≤ loose (decide' (a ++ b) e p m).word := by
      apply loose_decide_le (a ++ b) (a ++ x :: b) e p m m id
      apply heard_le (a ++ b) (a ++ x :: b) e
      · have hsplit : top e (a ++ x :: b) = max (top e (a ++ b)) (weight e x) := by
          rw [top_append, top_append]; simp only [top]; omega
        have hw : weight e x = 0 ∨ weight e x = 2 ∨ weight e x = 4 := by
          unfold weight
          split
          · cases h : x.word
            · exact Or.inr (Or.inr ((strength_four x).2 h))
            · exact Or.inr (Or.inl (by simp [strength, h]))
            · exact absurd h hc
          · exact Or.inl rfl
        have h4 := top_le e (a ++ b)
        rw [hsplit]
        generalize top e (a ++ b) = t at h4 ⊢
        have : t = 0 ∨ t = 1 ∨ t = 2 ∨ t = 3 ∨ t = 4 := by omega
        rcases this with rfl | rfl | rfl | rfl | rfl <;>
          rcases hw with h | h | h <;> rw [h] <;> decide
      · exact bars_within _ _ e.call fun s h => by
          rcases List.mem_append.mp h with h | h
          · exact List.mem_append_left _ h
          · exact List.mem_append_right _ (List.mem_cons_of_mem _ h)
    omega
  exact ⟨hw, made_hold x hx hw⟩

/-- What a mode's statements reach over one effect. -/
def modeTop (md : Mode) (a : Act) (f : Far) : Nat :=
  match md, f with
  | .confirm, .within => 1
  | .confirm, .change => 2
  | .confirm, .commit => 2
  | .confirm, .beyond => if a = .write then 2 else 0
  | .auto, .within => 1
  | .auto, .change => 1
  | .flow, .within => 1
  | .flow, .change => 1
  | .flow, .commit => 1
  | .open, .reserved => 0
  | .open, _ => 3
  | _, _ => 0

/-- What each mode reaches on each rung. -/
theorem top_mode (md : Mode) (e : Effect) : top e (mode md) = modeTop md e.act e.far := by
  by_cases ha : e.act = .write
  · cases md <;> cases h : e.far <;>
      simp [mode, modeHi, top, weight, covers, across, named, strength, modeTop, h, ha, Far.rank]
  · have ha' : ¬ Act.write = e.act := fun x => ha x.symm
    cases md <;> cases h : e.far <;>
      simp [mode, modeHi, top, weight, covers, across, named, strength, modeTop, h, ha, ha',
        Far.rank]

/-- A looser mode never decides more strictly. -/
theorem mode_monotone (tighter looser : Mode) (l : List Said) (e : Effect) (p m : Bool)
    (h : tighter.rank ≤ looser.rank) :
    loose (decide' (mode tighter ++ l) e p m).word ≤
      loose (decide' (mode looser ++ l) e p m).word := by
  apply loose_decide_le (mode looser ++ l) (mode tighter ++ l) e p m m id
  have noes : ∀ md : Mode, ∀ s ∈ mode md, s.word ≠ .no := by
    intro md s hs
    cases md <;> simp only [mode, List.mem_cons, List.not_mem_nil, or_false] at hs <;>
      first
        | (rcases hs with rfl | rfl | rfl <;> simp)
        | (subst hs; simp)
  apply heard_le (mode looser ++ l) (mode tighter ++ l) e _ (by
    rw [bars_without _ _ _ (noes tighter), bars_without _ _ _ (noes looser)]; exact id)
  rw [top_append, top_append, top_mode, top_mode]
  have h4 := top_le e l
  generalize top e l = t at h4 ⊢
  have : t = 0 ∨ t = 1 ∨ t = 2 ∨ t = 3 ∨ t = 4 := by omega
  by_cases hw : e.act = .write <;> rcases this with rfl | rfl | rfl | rfl | rfl <;> revert h <;>
    cases tighter <;> cases looser <;> cases e.far <;>
      simp [modeTop, hw, Mode.rank, wordAt, loose]

/-- A pass names a covering hold; a refusal names a no that covers the effect
or bars it, or nobody to ask. -/
theorem held_names_its_grant (l : List Said) (e : Effect) (p m : Bool) :
    ((decide' l e p m).word = .pass →
      ∃ s ∈ l, s.word = .hold ∧ s.by_ = (decide' l e p m).by_ ∧ covers s.scope e = true) ∧
    ((decide' l e p m).word = .deny →
      (∃ s ∈ l, s.word = .no ∧ s.by_ = (decide' l e p m).by_ ∧
        (covers s.scope e = true ∨
          (freeRun e.act e.place = true ∧ implies s.scope e.call = true))) ∨
      (((decide' l e p m).by_ = .parent ∨ (decide' l e p m).by_ = .noOperator) ∧
        (found l e).word = .ask)) := by
  have key : (strongest l e).word ≠ .ask →
      ∃ s ∈ l, covers s.scope e = true ∧ strongest l e = ⟨wordOf s.word, s.by_⟩ := by
    intro h
    have : 0 < top e l := by
      rcases Nat.eq_zero_or_pos (top e l) with h0 | h0
      · rw [strongest_word, h0] at h; exact absurd rfl h
      · exact h0
    obtain ⟨s, hs, hc, _, he⟩ := strongest_named l e this
    exact ⟨s, hs, hc, he⟩
  have origin : (found l e).word ≠ .ask →
      (found l e = strongest l e ∨
        ((found l e).word = .deny ∧ freeRun e.act e.place = true ∧
          ∃ s ∈ l, s.word = .no ∧ s.by_ = (found l e).by_ ∧ implies s.scope e.call = true)) := by
    intro _
    unfold found barred
    by_cases hfree : (strongest l e).word ≠ .deny ∧ freeRun e.act e.place = true
    · rw [if_pos hfree]
      cases hb : bars l e.call with
      | some b =>
        obtain ⟨t, ht, hn, hby, hi⟩ := bars_named l e.call b hb
        exact Or.inr ⟨rfl, hfree.2, t, ht, hn, hby, hi⟩
      | none => exact Or.inl rfl
    · rw [if_neg hfree]; exact Or.inl rfl
  cases hw : (found l e).word with
  | ask =>
    constructor
    · intro h
      unfold decide' settled at h
      cases p <;> cases m <;> simp [hw] at h
    · intro h
      right
      unfold decide' settled at h ⊢
      cases p <;> cases m <;> simp [hw] at h ⊢
  | pass =>
    have hd : decide' l e p m = found l e := by
      unfold decide' settled; simp [hw]
    constructor
    · intro _
      rcases origin (by rw [hw]; decide) with same | ⟨denied, _⟩
      · obtain ⟨s, hs, hc, he⟩ := key (by rw [← same, hw]; decide)
        refine ⟨s, hs, ?_, by rw [hd, same, he], hc⟩
        rw [same, he] at hw
        cases h : s.word <;> simp [h, wordOf] at hw ⊢
      · rw [hw] at denied; cases denied
    · intro h; rw [hd, hw] at h; cases h
  | deny =>
    have hd : decide' l e p m = found l e := by
      unfold decide' settled; simp [hw]
    constructor
    · intro h; rw [hd, hw] at h; cases h
    · intro _
      left
      rcases origin (by rw [hw]; decide) with same | ⟨_, free, s, hs, hn, hby, hi⟩
      · obtain ⟨s, hs, hc, he⟩ := key (by rw [← same, hw]; decide)
        refine ⟨s, hs, ?_, by rw [hd, same, he], Or.inl hc⟩
        rw [same, he] at hw
        cases h : s.word <;> simp [h, wordOf] at hw ⊢
      · exact ⟨s, hs, hn, by rw [hd]; exact hby, Or.inr ⟨free, hi⟩⟩

/-- What is guarded passes only in open, or by the answer to that very
call, over that act and nothing below. -/
theorem guarded_needs_answer_or_open (l : List Said) (e : Effect) (p m : Bool)
    (hl : ∀ s ∈ l, Made s) (hf : e.far = .guarded) (h : (decide' l e p m).word = .pass) :
    (decide' l e p m).by_ = .mode .open ∨
      ∃ r, (decide' l e p m).by_ = .answer r ∧
        ∃ s ∈ l, s.by_ = .answer r ∧ s.scope.act = some e.act ∧ s.scope.lo = .guarded ∧
          s.scope.hi = .guarded ∧ s.scope.call = some e.call ∧ covers s.scope e = true := by
  obtain ⟨s, hs, hw, hb, hc⟩ := (held_names_its_grant l e p m).1 h
  rw [← hb]
  have past : ∀ sc : Scope, covers (clip sc .beyond) e = false := by
    intro sc
    apply not_covers_past
    have := clip_hi sc .beyond
    simp [hf, Far.rank] at this ⊢
    omega
  have hm := hl s hs
  cases hm with
  | ownFile w sc =>
    have : w = .hold := hw
    simp [Authority.ownFile, this, past] at hc
  | project w sc s h' =>
    cases w <;> simp [Authority.project] at h' <;> subst h' <;> simp at hw
  | rule id deny call => cases deny <;> simp [Authority.rule] at hw
  | reserved => simp [Authority.reserved] at hw
  | mode md s h' =>
    cases md <;> simp [Authority.mode] at h'
    · rcases h' with rfl | rfl | rfl
      · rw [not_covers_past] at hc
        · cases hc
        · simp [across, modeHi, hf, Far.rank]
      · simp at hw
      · simp at hw
    · subst h'
      rw [not_covers_past] at hc
      · cases hc
      · simp [across, modeHi, hf, Far.rank]
    · subst h'
      rw [not_covers_past] at hc
      · cases hc
      · simp [across, modeHi, hf, Far.rank]
    · subst h'; exact Or.inl rfl
  | answer r e' w s h' =>
    right
    cases w with
    | some n =>
      simp only [Authority.answer] at h'
      split at h'
      · cases h'
      · rename_i low
        split at h'
        · cases h'
        cases h'
        simp only [covers, Bool.and_eq_true, decide_eq_true_eq] at hc
        obtain ⟨⟨⟨_, hhi⟩, _⟩, _⟩ := hc
        rw [hf] at hhi
        cases he : e'.far <;> simp [he, Far.rank] at hhi low
    | none =>
      simp only [Authority.answer, Option.some.injEq] at h'
      subst h'
      have hc' := hc
      simp only [covers, Bool.and_eq_true, decide_eq_true_eq] at hc'
      obtain ⟨⟨⟨⟨hact, hlo⟩, hhi⟩, hcall⟩, _⟩ := hc'
      have far' : e'.far = .guarded := by
        rw [hf] at hlo hhi
        cases he : e'.far <;> simp [he, Far.rank] at hlo hhi ⊢
      exact ⟨r, rfl, _, hs, rfl, by simp [hact], far', far', by simp [hcall], hc⟩
  | whole r e' s h' =>
    simp only [Authority.answerWhole] at h'
    split at h'
    · cases h'
    · rename_i low
      cases h'
      simp only [covers, Bool.and_eq_true, decide_eq_true_eq] at hc
      obtain ⟨⟨⟨_, hhi⟩, _⟩, _⟩ := hc
      rw [hf] at hhi
      cases he : e'.far <;> simp [he, Far.rank] at hhi low
  | attenuate lacks askable md s h' =>
    exact absurd hw (attenuate_never_holds lacks askable md s h')

/-! ## What an answer covers -/

/-- A list begins with any of its own beginnings. -/
theorem prefix_take (name : List Nat) (n : Nat) :
    Approval.isPrefix (name.take n) name = true := by
  induction name generalizing n with
  | nil => simp [Approval.isPrefix]
  | cons a t ih => cases n <;> simp [Approval.isPrefix, ih]

/-- The words an answer names cover the effect they were taken from. -/
theorem beginning_names (e : Effect) (n : Nat) : named (beginning (e.name.take n)) e = true := by
  unfold beginning
  split
  · rfl
  · rename_i h
    have : (e.name.take n).isEmpty = false := by
      cases ht : e.name.take n with
      | nil => exact absurd ht h
      | cons => rfl
    simp [named, under, this, prefix_take]

/-- An answer covers what was asked about; whatever it covers has that act and
that rung; one for a call covers only that call and names at or under the
effect's; and none is made for the session above beyond. -/
theorem answer_is_exact (r : Nat) (e : Effect) (w : Option Nat) :
    (∀ s, answer r e w = some s → covers s.scope e = true ∧
      ∀ x, covers s.scope x = true → x.act = e.act ∧ x.far.rank = e.far.rank ∧
        (w = none → x.call = e.call ∧
          (e.name = [] ∨ Approval.isPrefix e.name x.name = true)) ∧
        (∀ k, w = some k →
          e.name.take k = [] ∨ Approval.isPrefix (e.name.take k) x.name = true)) ∧
    (w ≠ none → Far.beyond.rank < e.far.rank → answer r e w = none) := by
  constructor
  · intro s h
    cases w with
    | none =>
      simp only [answer, Option.some.injEq] at h
      subst h
      constructor
      · have := beginning_names e e.name.length
        rw [List.take_length] at this
        simp [covers, this]
      · intro x hx
        simp only [covers, Bool.and_eq_true, decide_eq_true_eq] at hx
        obtain ⟨⟨⟨⟨hact, hlo⟩, hhi⟩, hcall⟩, hname⟩ := hx
        refine ⟨hact.symm, by omega, fun _ => ⟨hcall.symm, ?_⟩, fun _ h => by cases h⟩
        by_cases he : e.name = []
        · exact Or.inl he
        · right
          simp only [beginning, if_neg he, named, under, Bool.and_eq_true] at hname
          exact hname.2
    | some n =>
      simp only [answer] at h
      split at h
      · cases h
      · split at h
        · cases h
        rename_i worded
        cases h
        have names : named (.under (e.name.take n)) e = true := by
          have := beginning_names e n
          rwa [beginning, if_neg worded] at this
        constructor
        · simp [covers, names]
        · intro x hx
          simp only [covers, Bool.and_eq_true, decide_eq_true_eq] at hx
          obtain ⟨⟨⟨⟨hact, hlo⟩, hhi⟩, _⟩, hname⟩ := hx
          refine ⟨hact.symm, by omega, fun h => (by cases h), fun k hk => ?_⟩
          cases hk
          right
          simp only [named, under, Bool.and_eq_true] at hname
          exact hname.2
  · intro hw high
    cases w with
    | none => exact absurd rfl hw
    | some n => simp [answer, high]

/-- With nobody to ask, nothing asks. -/
theorem no_operator_never_asks (l : List Said) (e : Effect) (m : Bool) :
    (decide' l e false m).word ≠ .ask := by
  rw [decide_word]
  cases heard l e <;> simp

/-- What a call would use leaves its word, questions and refusal. -/
theorem would_keeps (l : List Said) (p : Permitted) (xs : List (Effect × Nat)) :
    let r := xs.foldl (wouldStep l) p
    r.word = p.word ∧ r.asks = p.asks ∧ r.refused = p.refused := by
  induction xs generalizing p with
  | nil => simp
  | cons x xs ih =>
    have h : (wouldStep l p x).word = p.word ∧ (wouldStep l p x).asks = p.asks ∧
        (wouldStep l p x).refused = p.refused := by
      unfold wouldStep; cases hw : (found l x.1).word <;> simp [hw]
    have := ih (wouldStep l p x)
    simp only [List.foldl_cons]
    exact ⟨this.1.trans h.1, this.2.1.trans h.2.1, this.2.2.trans h.2.2⟩

/-- What a call would also use changes neither its word, nor what is asked,
nor what is refused. -/
theorem would_never_asks (l : List Said) (must would : List Effect) (p m : Bool) :
    (permit l must would p m).word = (permit l must [] p m).word ∧
    (permit l must would p m).asks = (permit l must [] p m).asks ∧
    (permit l must would p m).refused = (permit l must [] p m).refused := by
  unfold permit
  exact would_keeps l _ _

/-! ## The bridges to what decides today -/

/-- The rung of today's standing a far is, short of a reserved place. -/
def classOf : Far → Class
  | .within => .observe
  | .change => .change
  | .commit => .commit
  | .beyond => .reach
  | .guarded => .guarded
  | .reserved => .guarded

def wordOfStanding : Standing → Word
  | .held => .hold
  | .ask => .ask
  | .off => .no

/-- A file's word about one act, as a statement. -/
def filed (a : Act) : Option Standing → List Said
  | none => []
  | some s => [ownFile (wordOfStanding s) (across (some a) .within .reserved)]

def filedTop (s : Option Standing) (f : Far) : Nat :=
  match s with
  | none => 0
  | some .off => 4
  | some .ask => 2
  | some .held => if f.rank ≤ Far.beyond.rank then 1 else 0

/-- What a file's word reaches on each rung short of a reserved place. -/
theorem top_filed (d : Option Standing) (e : Effect) (h : e.far ≠ .reserved) :
    top e (filed e.act d) = filedTop d e.far := by
  rcases d with _ | s <;> (try cases s) <;> cases hf : e.far <;>
    simp_all [filed, filedTop, ownFile, wordOfStanding, top, weight, covers, clip, across, named,
      strength, Far.rank]

/-- A mode's statements bar nothing, and a file's word about an act bars no
free run of that act. -/
theorem filed_never_bars (md : Mode) (d : Option Standing) (e : Effect) :
    stopped (mode md ++ filed e.act d) e = false := by
  have noes : ∀ s ∈ mode md, s.word ≠ .no := by
    intro s hs
    cases md <;> simp only [mode, List.mem_cons, List.not_mem_nil, or_false] at hs <;>
      first
        | (rcases hs with rfl | rfl | rfl <;> simp)
        | (subst hs; simp)
  unfold stopped
  by_cases hf : freeRun e.act e.place = true
  · have hrun : e.act = .run := by
      unfold freeRun at hf
      simp only [Bool.and_eq_true, decide_eq_true_eq] at hf
      exact hf.1
    have : bars (filed e.act d) e.call = none := by
      rcases d with _ | s <;> (try cases s) <;>
        simp [filed, bars, bar, ownFile, wordOfStanding, clip, across, implies, implied, might,
          hrun, far, Far.rank]
    rw [bars_without _ _ _ noes, this]; simp
  · simp [hf]

/-- A mode's statements with a file's word decide what `standing` decides,
on every rung short of a reserved place. -/
theorem decide_is_standing (md : Mode) (d : Option Standing) (e : Effect)
    (h : e.far ≠ .reserved) (hb : ¬ (e.act = .write ∧ e.far = .beyond)) :
    (decide' (mode md ++ filed e.act d) e true true).word =
      (Approval.standing md (classOf e.far) d).decision := by
  have free := filed_never_bars md d e
  rw [decide_word]
  unfold heard
  simp only [free, Bool.false_eq_true, ↓reduceIte]
  rw [top_append, top_mode, top_filed d e h]
  revert h hb
  generalize e.far = f
  intro h hb
  by_cases hw : e.act = .write
  · rcases d with _ | s <;> (try cases s) <;> cases md <;> cases f <;>
      first
        | exact absurd rfl h
        | exact absurd (And.intro hw rfl) hb
        | simp [modeTop, hw, filedTop, Far.rank, wordAt, classOf, Approval.standing,
            Approval.unsaid, Approval.Standing.decision]
  · rcases d with _ | s <;> (try cases s) <;> cases md <;> cases f <;>
      first
        | exact absurd rfl h
        | simp [modeTop, hw, filedTop, Far.rank, wordAt, classOf, Approval.standing,
            Approval.unsaid, Approval.Standing.decision]

/-- Confirm asks before a change, a commit, and a write beyond the tree: only
an answer, or open, passes one. -/
theorem confirm_asks_before_a_change (l : List Said) (e : Effect) (p m : Bool)
    (h : (Far.change.rank ≤ e.far.rank ∧ e.far.rank ≤ Far.commit.rank) ∨
      (e.act = .write ∧ e.far = .beyond))
    (hp : (decide' (mode .confirm ++ l) e p m).word = .pass) :
    ∃ s ∈ l, covers s.scope e = true ∧ strength s = 3 := by
  have confirm : top e (mode .confirm) = 2 := by
    rw [top_mode]
    rcases h with ⟨lo, hi⟩ | ⟨w, b⟩
    · revert lo hi; cases e.far <;> simp [modeTop, Far.rank]
    · simp [modeTop, w, b]
  have heard_pass : heard (mode .confirm ++ l) e = .pass := by
    rw [decide_word] at hp
    split at hp
    · cases hp
    · exact hp
  have three : top e l = 3 := by
    unfold heard at heard_pass
    split at heard_pass
    · cases heard_pass
    · rw [top_append, confirm] at heard_pass
      have h4 := top_le e l
      generalize top e l = t at h4 heard_pass ⊢
      have : t = 0 ∨ t = 1 ∨ t = 2 ∨ t = 3 ∨ t = 4 := by omega
      rcases this with rfl | rfl | rfl | rfl | rfl <;> first | rfl | (simp [wordAt] at heard_pass)
  obtain ⟨s, hs, hc, hst⟩ := top_attained e l (by omega)
  exact ⟨s, hs, hc, by omega⟩

/-- A write beyond the tree is a reach beyond it and a change: the statements
give the stricter of the two standings. -/
theorem write_beyond_is_reach_and_change (md : Mode) (d : Option Standing) (e : Effect)
    (ha : e.act = .write) (hf : e.far = .beyond) :
    (decide' (mode md ++ filed e.act d) e true true).word =
      Decision.join (Approval.standing md .reach d).decision
        (Approval.standing md .change none).decision := by
  have free := filed_never_bars md d e
  have h : e.far ≠ .reserved := by rw [hf]; decide
  rw [decide_word]
  unfold heard
  simp only [free, Bool.false_eq_true, ↓reduceIte]
  rw [top_append, top_mode, top_filed d e h, ha, hf]
  rcases d with _ | s <;> (try cases s) <;> cases md <;> decide

/-- The standing a list gives an effect. -/
def standingAt : Nat → Standing
  | 0 => .ask
  | 1 => .held
  | 2 => .ask
  | 3 => .held
  | _ => .off

/-- A standing for every reach, with the same word. -/
theorem standingAt_decision (n : Nat) : (standingAt n).decision = wordAt n := by
  match n with
  | 0 | 1 | 2 | 3 => rfl
  | _ + 4 => rfl

/-- The statement a rule makes of the site's decision about a call. -/
def sited (id call : Nat) : Decision → List Said
  | .pass => []
  | .ask => [rule id false call]
  | .deny => [rule id true call]

/-- What the site's statement reaches. -/
theorem top_sited (id : Nat) (site : Decision) (e : Effect) :
    top e (sited id e.call site) =
      match site with
      | .pass => 0
      | .ask => 2
      | .deny => 4 := by
  cases site <;> cases hf : e.far <;>
    simp [sited, rule, top, weight, covers, named, strength, hf, Far.rank]

/-- With the site's decision as a rule's statement, one effect's decision is
the join of the site's and its standing's, with a question denied where
nobody is present. The exception is a site that asks about what an answer or
open already holds: that holds. -/
theorem decide_joins_site (l : List Said) (e : Effect) (id : Nat) (site : Decision) (p : Bool)
    (h : site ≠ .ask ∨ top e l ≠ 3) (free : stopped (sited id e.call site ++ l) e = false) :
    (decide' (sited id e.call site ++ l) e p true).word =
      Approval.hold (Decision.join site (standingAt (top e l)).decision) p := by
  rw [decide_word]
  unfold heard
  simp only [free, Bool.false_eq_true, ↓reduceIte]
  rw [top_append, top_sited, standingAt_decision]
  have h4 := top_le e l
  generalize top e l = t at h4 h ⊢
  have : t = 0 ∨ t = 1 ∨ t = 2 ∨ t = 3 ∨ t = 4 := by omega
  rcases this with rfl | rfl | rfl | rfl | rfl <;> cases site <;> cases p <;>
    first
      | decide
      | (simp at h; done)

/-- Denying questions before joining is the same as after. -/
theorem join_hold (a b : Decision) (p : Bool) :
    Decision.join (Approval.hold a p) (Approval.hold b p) = Approval.hold (Decision.join a b) p := by
  cases a <;> cases b <;> cases p <;> decide

/-- The word of a permit is the join over what must be done. -/
theorem must_word (l : List Said) (p m : Bool) (xs : List (Effect × Nat)) (q : Permitted) :
    (xs.foldl (mustStep l p m) q).word =
      xs.foldl (fun acc x => Decision.join acc (decide' l x.1 p m).word) q.word := by
  induction xs generalizing q with
  | nil => rfl
  | cons x xs ih =>
    have : (mustStep l p m q x).word = Decision.join q.word (decide' l x.1 p m).word := by
      unfold mustStep; cases h : (decide' l x.1 p m).word <;> simp [h]
    simp only [List.foldl_cons, ih, this]

/-- The same, over the effects themselves. -/
theorem permit_word (l : List Said) (must would : List Effect) (p m : Bool) :
    (permit l must would p m).word =
      must.foldl (fun acc e => Decision.join acc (decide' l e p m).word) .pass := by
  unfold permit
  rw [(would_keeps l _ _).1, must_word]
  have : ∀ (es : List Effect) (i : Nat) (a : Decision),
      (es.zipIdx i).foldl (fun acc x => Decision.join acc (decide' l x.1 p m).word) a =
        es.foldl (fun acc e => Decision.join acc (decide' l e p m).word) a := by
    intro es
    induction es with
    | nil => simp
    | cons e es ih => intro i a; simp [List.zipIdx_cons, ih]
  exact this must 0 .pass

/-- Joining decisions is associative. -/
theorem join_assoc' (a b c : Decision) :
    Decision.join (Decision.join a b) c = Decision.join a (Decision.join b c) := by
  cases a <;> cases b <;> cases c <;> rfl

/-- A call's word is what `need` gives for the site's decision and the
standings of what it must do, under the same exception. -/
theorem permit_is_need (l : List Said) (id call : Nat) (site : Decision) (e : Effect)
    (es would : List Effect) (p : Bool)
    (hc : ∀ x ∈ e :: es, x.call = call)
    (h : site ≠ .ask ∨ ∀ x ∈ e :: es, top x l ≠ 3)
    (free : ∀ x ∈ e :: es, stopped (sited id call site ++ l) x = false) :
    (permit (sited id call site ++ l) (e :: es) would p true).word =
      Approval.need site ((e :: es).map fun x => standingAt (top x l)) p := by
  rw [permit_word]
  have one : ∀ x ∈ e :: es, (decide' (sited id call site ++ l) x p true).word =
      Approval.hold (Decision.join site (standingAt (top x l)).decision) p := by
    intro x hx
    have unbarred := free x hx
    rw [← hc x hx] at unbarred ⊢
    exact decide_joins_site l x id site p (h.imp_right fun h => h x hx) unbarred
  have all : ∀ (xs : List Effect), (∀ x ∈ xs, x ∈ e :: es) → ∀ a : Decision,
      xs.foldl (fun acc x => Decision.join acc (decide' (sited id call site ++ l) x p true).word)
          (Approval.hold (Decision.join site a) p) =
        Approval.hold (Decision.join site
          ((xs.map fun x => standingAt (top x l)).foldl
            (fun acc s => Decision.join acc s.decision) a)) p := by
    intro xs
    induction xs with
    | nil => intros; rfl
    | cons x xs ih =>
      intro hx a
      have step : Decision.join (Approval.hold (Decision.join site a) p)
            (decide' (sited id call site ++ l) x p true).word =
          Approval.hold (Decision.join site
            (Decision.join a (standingAt (top x l)).decision)) p := by
        rw [one x (hx x List.mem_cons_self), join_hold]
        congr 1
        generalize (standingAt (top x l)).decision = b
        cases site <;> cases a <;> cases b <;> rfl
      simp only [List.foldl_cons, List.map_cons, step]
      exact ih (fun y hy => hx y (List.mem_cons_of_mem _ hy)) _
  have first : Decision.join .pass (decide' (sited id call site ++ l) e p true).word =
      Approval.hold (Decision.join site (standingAt (top e l)).decision) p := by
    rw [one e List.mem_cons_self]
    generalize Approval.hold (Decision.join site (standingAt (top e l)).decision) p = b
    cases b <;> rfl
  rw [List.foldl_cons, first, all es (fun x hx => List.mem_cons_of_mem _ hx)]
  unfold Approval.need
  rw [List.map_cons, List.foldl_cons]
  congr 1
  generalize (standingAt (top e l)).decision = b
  have : ∀ (xs : List Standing) (a b : Decision),
      Decision.join a (xs.foldl (fun acc s => Decision.join acc s.decision) b) =
        xs.foldl (fun acc s => Decision.join acc s.decision) (Decision.join a b) := by
    intro xs
    induction xs with
    | nil => intros; rfl
    | cons s xs ih => intro a b; simp only [List.foldl_cons, ih, join_assoc']
  exact this _ _ _

/-- Outside open, nothing a mode or a file says reaches the strength of an
answer, so the exception above does not arise. -/
theorem no_answer_outside_open (md : Mode) (d : Option Standing) (e : Effect)
    (hm : md ≠ .open) (h : e.far ≠ .reserved) :
    top e (mode md ++ filed e.act d) ≠ 3 := by
  rw [top_append, top_mode, top_filed d e h]
  revert h
  generalize e.far = f
  intro h
  by_cases hw : e.act = .write <;> rcases d with _ | s <;> (try cases s) <;> cases md <;>
    cases f <;> simp_all [modeTop, filedTop, Far.rank]

/-- A child's statements refuse what its grants do not allow and change
nothing else, for every effect but a free run of a child that lacks an act it
implies. -/
theorem attenuate_is_within (l : List Said) (lacks : List Act) (md : Mode) (held : Grants.Grants)
    (g : Grants.Effect) (e : Effect) (p m : Bool) (hg : e.act = actOf g)
    (hl : ∀ a, a ∈ lacks ↔ (∃ x, actOf x = a ∧ held x = false) ∨
      (a = .fetch ∧ held .network = false))
    (hr : freeRun e.act e.place = false ∨ ∀ a ∈ lacks, ∀ t, (a, t) ∉ implied) :
    (decide' (l ++ attenuate lacks [] md) e p m).word =
      Grants.within (decide' l e p m).word held g := by
  unfold Grants.within
  cases hh : held g
  · exact lacking_is_denied l lacks [] md e p m ((hl _).2 (Or.inl ⟨g, hg.symm, hh⟩))
      (Or.inl (by simp))
  · rw [attenuate_none]
    have hz : top e (lacks.map lack) = 0 := by
      rcases Nat.eq_zero_or_pos (top e (lacks.map lack)) with h | h
      · exact h
      obtain ⟨s, hs, hc, _⟩ := top_attained e _ h
      obtain ⟨a, ha, rfl⟩ := List.mem_map.mp hs
      have : a = e.act := by
        simp only [lack, covers, across, Bool.and_eq_true, decide_eq_true_eq] at hc
        exact hc.1.1.1.1
      rcases (hl a).1 ha with ⟨x, hx, hf⟩ | ⟨hfetch, _⟩
      · have := actOf_injective x g (by rw [hx, this, hg])
        rw [this, hh] at hf; cases hf
      · rw [this, hg] at hfetch
        cases g <;> simp [actOf] at hfetch
    have same : stopped (l ++ lacks.map lack) e = stopped l e := by
      unfold stopped
      rcases hr with hr | hr
      · simp [hr]
      · have : (lacks.map lack).find? (bar e.call) = none := by
          rw [List.find?_eq_none]
          intro s hs
          obtain ⟨a, ha, rfl⟩ := List.mem_map.mp hs
          have : implies (across (some a) .within .reserved) e.call = false := by
            unfold implies
            rw [List.any_eq_false]
            intro x hx
            have ne : a ≠ x.1 := fun h => hr a ha x.2 (by rw [h]; exact hx)
            simp [might, across, ne]
          simp [bar, lack, this]
        simp [bars, List.find?_append, this]
    have word : top e (l ++ lacks.map lack) = top e l := by rw [top_append, hz]; omega
    have : heard (l ++ lacks.map lack) e = heard l e := by
      unfold heard; rw [same, word]
    simp [decide_word, this]

/-- The operator's list of web origins, a hold each. -/
def listed (ops : List Nat) : List Said :=
  ops.map fun o => ownFile .hold ⟨some .fetch, .beyond, .beyond, .under [o], none⟩

/-- A project's list of origins, a no over every other. -/
def unlisted : Option (List Nat) → List Said
  | none => []
  | some ps => [⟨.no, .project, ⟨some .fetch, .beyond, .beyond, .but (ps.map fun x => [x]), none⟩⟩]

/-- A prefix of one word is that word. -/
theorem under_one (a b : Nat) : under [a] [b] = decide (a = b) := by
  by_cases h : a = b <;> simp [under, isPrefix, h]

/-- What the operator's list reaches for one origin. -/
theorem top_listed (ops : List Nat) (o call : Nat) (place : At)
    (h : far .fetch place = .beyond) :
    top ⟨.fetch, place, [o], call⟩ (listed ops) = if o ∈ ops then 1 else 0 := by
  induction ops with
  | nil => simp [listed, top]
  | cons a ops ih =>
    have hw : weight ⟨.fetch, place, [o], call⟩
        (ownFile .hold ⟨some .fetch, .beyond, .beyond, .under [a], none⟩) = if a = o then 1 else 0 := by
      simp [weight, ownFile, clip, covers, named, Effect.far, h, under_one, strength, Far.rank]
    simp only [listed, List.map_cons, top] at ih ⊢
    rw [hw, ih]
    by_cases h1 : a = o
    · simp [h1]; split <;> omega
    · have h2 : ¬ o = a := fun e => h1 e.symm
      simp [h1, h2]

/-- With the operator's and the project's lists as statements, outside open,
a fetch passes exactly when `web.allowed` says so, is refused exactly when
the project leaves the origin out, and otherwise asks. -/
theorem listed_is_allowed (md : Mode) (hm : md ≠ .open) (ops : List Nat)
    (proj : Option (List Nat)) (o call : Nat) :
    let e : Effect := ⟨.fetch, .beyond, [o], call⟩
    (decide' (mode md ++ listed ops ++ unlisted proj) e true true).word =
      if Web.allowed (decide (o ∈ ops)) (proj.map fun ps => decide (o ∈ ps)) = true then .pass
      else if proj.map (fun ps => decide (o ∈ ps)) = some false then .deny
      else .ask := by
  intro e
  have hmode : top e (mode md) = 0 := by
    rw [top_mode]
    cases md <;> first | rfl | exact absurd rfl hm
  have hlisted : top e (listed ops) = if o ∈ ops then 1 else 0 :=
    top_listed ops o call .beyond rfl
  have hproj : top e (unlisted proj) =
      match proj with
      | none => 0
      | some ps => if o ∈ ps then 0 else 4 := by
    rcases proj with _ | ps
    · rfl
    · have hall : (ps.map fun x => [x]).all (fun w => !under w [o]) = decide (o ∉ ps) := by
        induction ps with
        | nil => simp
        | cons a ps ih =>
          simp only [List.map_cons, List.all_cons, ih, under_one]
          by_cases h : a = o
          · simp [h]
          · have h' : ¬ o = a := fun x => h x.symm
            simp [h, h']
      simp only [unlisted, top, weight, covers, named, e, Effect.far, far, hall, strength, Far.rank]
      by_cases h : o ∈ ps <;> simp [h]
  have free : ∀ xs, stopped xs e = false := fun xs => by
    simp [stopped, freeRun, e]
  rw [decide_word]
  unfold heard
  simp only [free, Bool.false_eq_true, ↓reduceIte]
  rw [top_append, top_append, hmode, hlisted, hproj]
  rcases proj with _ | ps
  · by_cases h : o ∈ ops <;> simp [h, wordAt, Web.allowed]
  · by_cases h : o ∈ ops <;> by_cases h' : o ∈ ps <;> simp [h, h', wordAt, Web.allowed]

/-! ## The free run -/

/-- A free run that is not refused has no no about anything it implies. -/
theorem free_only_without_no (l : List Said) (e : Effect) (p m : Bool)
    (free : freeRun e.act e.place = true) (h : (decide' l e p m).word ≠ .deny) :
    ∀ s ∈ l, s.word = .no → implies s.scope e.call = false := by
  intro s hs hn
  refine Classical.byContradiction fun hc => ?_
  have some' : (bars l e.call).isSome = true := by
    unfold bars
    rw [Option.isSome_map, List.find?_isSome]
    exact ⟨s, hs, by simp [bar, hn, Bool.of_not_eq_false hc]⟩
  apply h
  have : heard l e = .deny := by unfold heard stopped; simp [free, some']
  simp [decide_word, this]

/-- The reserved places bar no free run. -/
theorem reserved_never_contains (call : Nat) : bars [reserved] call = none := by
  simp [bars, bar, reserved, across, implies, implied, might, far, Far.rank]

/-- In open, with no other no and somebody to ask, a free run is free. -/
theorem open_runs_free (l : List Said) (e : Effect) (p m : Bool)
    (hm : ∀ s ∈ mode .open, s ∈ l) (only : ∀ s ∈ l, s.word = .no → s = reserved)
    (free : freeRun e.act e.place = true) : (decide' l e p m).word = .pass := by
  have parts : e.act = .run ∧ e.far.rank = Far.guarded.rank := by
    unfold freeRun at free
    simp only [Bool.and_eq_true, decide_eq_true_eq] at free
    exact free
  have hf : e.far = .guarded := by
    revert parts; cases e.far <;> simp [Far.rank]
  have unbarred : bars l e.call = none := by
    unfold bars
    rw [Option.map_eq_none_iff, List.find?_eq_none]
    intro s hs h
    simp only [bar, Bool.and_eq_true, decide_eq_true_eq] at h
    rw [only s hs h.1] at h
    simp [reserved, across, implies, implied, might, far, Far.rank] at h
  have low : 3 ≤ top e l := by
    have hs := hm ⟨.hold, .mode .open, across none .within .guarded⟩ (by simp [mode, modeHi])
    have hc : covers (across none .within .guarded) e = true := by
      simp [covers, across, named, hf, Far.rank]
    have := weight_le_top e l _ hs
    simpa [weight, hc, strength] using this
  have high : top e l ≠ 4 := by
    intro h4
    obtain ⟨s, hs, hc, hst⟩ := top_attained e l (by omega)
    have hn := (strength_four s).1 (by omega)
    rw [only s hs hn] at hc
    simp [covers, reserved, across, hf, Far.rank] at hc
  have h3 : top e l = 3 := by have := top_le e l; omega
  have : heard l e = .pass := by
    unfold heard stopped; simp [unbarred, h3, wordAt]
  simp [decide_word, this]

/-- A child that lacks an act a free run implies has no free run, lent or
not. -/
theorem child_free_needs_all (l : List Said) (lacks askable : List Act) (md : Mode) (e : Effect)
    (p m : Bool) (a : Act) (t : At) (ha : a ∈ lacks) (hi : (a, t) ∈ implied)
    (free : freeRun e.act e.place = true) :
    (decide' (l ++ attenuate lacks askable md) e p m).word = .deny := by
  have parts : e.act = .run ∧ e.far.rank = Far.guarded.rank := by
    unfold freeRun at free
    simp only [Bool.and_eq_true, decide_eq_true_eq] at free
    exact free
  have hf : e.far = .guarded := by
    revert parts; cases e.far <;> simp [Far.rank]
  by_cases c : md ≠ .open ∧ a ∈ askable
  · have i : impliedAct a = true := by
      unfold impliedAct
      rw [List.any_eq_true]
      exact ⟨(a, t), hi, by simp⟩
    apply no_dominates _ e p m unfree
    · apply List.mem_append_right
      refine List.mem_flatMap.mpr ⟨a, ha, ?_⟩
      rw [if_pos c, if_pos i]
      exact List.mem_cons_of_mem _ (List.mem_singleton.mpr rfl)
    · rfl
    · simp [unfree, covers, across, named, parts.1, hf, Far.rank]
  · refine Classical.byContradiction fun h => ?_
    have no := free_only_without_no _ e p m free h (lack a)
      (List.mem_append_right _ (List.mem_flatMap.mpr ⟨a, ha, by
        rw [if_neg c]; exact List.mem_singleton.mpr rfl⟩)) rfl
    unfold lack implies at no
    rw [List.any_eq_false] at no
    apply no (a, t) hi
    cases h' : far a t <;> simp [might, across, h', Far.rank]

/-! ## A lent right -/

/-- What a child lacks passes only by an answer: no file and no mode gives it
back. -/
theorem lent_only_by_answer (l : List Said) (lacks askable : List Act) (md : Mode) (e : Effect)
    (p m : Bool) (hno : ∀ s ∈ l, ∀ x, s.by_ ≠ .mode x) (h : e.act ∈ lacks)
    (hp : (decide' (mode md ++ l ++ attenuate lacks askable md) e p m).word = .pass) :
    ∃ s ∈ l, ∃ r, s.word = .hold ∧ s.by_ = .answer r ∧ covers s.scope e = true := by
  have c : md ≠ .open ∧ e.act ∈ askable := by
    refine Decidable.byContradiction fun c => ?_
    have hf : e.act ∉ askable ∨ md = .open := by
      by_cases x : md = .open
      · exact Or.inr x
      · exact Or.inl fun y => c ⟨x, y⟩
    rw [lacking_is_denied _ lacks askable md e p m h hf] at hp
    cases hp
  have said : asked e.act ∈ mode md ++ l ++ attenuate lacks askable md := by
    apply List.mem_append_right
    refine List.mem_flatMap.mpr ⟨e.act, h, ?_⟩
    rw [if_pos c]; exact List.mem_cons_self
  have two : 2 ≤ top e (mode md ++ l ++ attenuate lacks askable md) := by
    have hc : covers (asked e.act).scope e = true := by
      cases hf : e.far <;> simp [asked, covers, across, named, hf, Far.rank]
    have := weight_le_top e _ _ said
    unfold weight at this
    rw [if_pos hc] at this
    exact this
  have heard_pass : heard (mode md ++ l ++ attenuate lacks askable md) e = .pass := by
    rw [decide_word] at hp
    split at hp
    · cases hp
    · exact hp
  have three : top e (mode md ++ l ++ attenuate lacks askable md) = 3 := by
    unfold heard at heard_pass
    split at heard_pass
    · cases heard_pass
    · have h4 := top_le e (mode md ++ l ++ attenuate lacks askable md)
      generalize top e (mode md ++ l ++ attenuate lacks askable md) = t at h4 two heard_pass ⊢
      have : t = 2 ∨ t = 3 ∨ t = 4 := by omega
      rcases this with rfl | rfl | rfl <;> first | rfl | (simp [wordAt] at heard_pass)
  obtain ⟨s, hs, hc, hst⟩ := top_attained e _ (show 0 < top e
    (mode md ++ l ++ attenuate lacks askable md) by omega)
  rw [three] at hst
  have hold : s.word = .hold := by
    obtain ⟨w, b, sc⟩ := s
    cases w <;> cases b <;> (try (rename_i x; cases x)) <;> simp [strength] at hst ⊢
  rcases List.mem_append.mp hs with hs | hs
  · rcases List.mem_append.mp hs with hs | hs
    · have low : ∀ t ∈ mode md, strength t ≠ 3 := by
        intro t ht
        have no := c.1
        revert ht
        cases md <;> simp only [mode, List.mem_cons, List.not_mem_nil, or_false] <;>
          first
            | exact absurd rfl no
            | (rintro (rfl | rfl | rfl) <;> simp [strength])
            | (rintro rfl; simp [strength])
      exact absurd hst (low s hs)
    · refine ⟨s, hs, ?_⟩
      have mode_no := hno s hs
      obtain ⟨w, b, sc⟩ := s
      cases b with
      | answer r => exact ⟨r, hold, rfl, hc⟩
      | mode x => exact absurd rfl (mode_no x)
      | rule _ => cases w <;> simp [strength] at hst hold
      | ownFile => cases w <;> simp [strength] at hst hold
      | project => cases w <;> simp [strength] at hst hold
      | parent => cases w <;> simp [strength] at hst hold
      | reserved => cases w <;> simp [strength] at hst hold
      | noOperator => cases w <;> simp [strength] at hst hold
      | nobody => cases w <;> simp [strength] at hst hold
  · exact absurd hold (attenuate_never_holds lacks askable md s hs)

/-- Outside open a right the child may be lent is asked about, where nothing
stronger than a question covers the call. -/
theorem lent_is_asked (l : List Said) (lacks askable : List Act) (md : Mode) (e : Effect)
    (p m : Bool) (hm : md ≠ .open) (h : e.act ∈ lacks) (ha : e.act ∈ askable)
    (hq : ∀ s ∈ l, covers s.scope e = true → strength s ≤ 2)
    (hf : freeRun e.act e.place = false) :
    (decide' (l ++ attenuate lacks askable md) e p m).word =
      if p && m then .ask else .deny := by
  have hc : covers (asked e.act).scope e = true := by
    cases hf' : e.far <;> simp [asked, covers, across, named, hf', Far.rank]
  have said : asked e.act ∈ l ++ attenuate lacks askable md := by
    apply List.mem_append_right
    refine List.mem_flatMap.mpr ⟨e.act, h, ?_⟩
    rw [if_pos ⟨hm, ha⟩]; exact List.mem_cons_self
  have two : top e (l ++ attenuate lacks askable md) = 2 := by
    have low : 2 ≤ top e (l ++ attenuate lacks askable md) := by
      have := weight_le_top e _ _ said
      unfold weight at this
      rw [if_pos hc] at this
      exact this
    have high : ¬ 2 < top e (l ++ attenuate lacks askable md) := by
      intro above
      obtain ⟨s, hs, hcs, hst⟩ := top_attained e _
        (show 0 < top e (l ++ attenuate lacks askable md) by omega)
      rcases List.mem_append.mp hs with hs | hs
      · have := hq s hs hcs; omega
      obtain ⟨a, _, k⟩ := attenuate_mem lacks askable md s hs
      rcases k with ⟨_, _, rfl | ⟨rfl, _⟩⟩ | ⟨firm, rfl⟩
      · simp [asked, strength] at hst; omega
      · simp only [unfree, covers, across, Bool.and_eq_true, decide_eq_true_eq] at hcs
        obtain ⟨⟨⟨⟨hact, hlo⟩, hhi⟩, _⟩, _⟩ := hcs
        have : e.far.rank = Far.guarded.rank := Nat.le_antisymm (of_decide_eq_true hhi) (of_decide_eq_true hlo)
        simp [freeRun, ← hact, show (far .run e.place).rank = Far.guarded.rank from by
          rw [hact]; exact this] at hf
      · simp only [lack, covers, across, Bool.and_eq_true, decide_eq_true_eq] at hcs
        have : a = e.act := hcs.1.1.1.1
        exact firm (this ▸ ⟨hm, ha⟩)
    omega
  have heard_ask : heard (l ++ attenuate lacks askable md) e = .ask := by
    unfold heard stopped
    simp [hf, two, wordAt]
  rw [decide_word, heard_ask]
  cases p <;> cases m <;> simp

/-! ## A provider that is not the session's -/

/-- A hold for each provider the project's content may go to. -/
def sends (allowed : List Nat) : List Said :=
  allowed.map fun o => ownFile .hold ⟨some .send, .beyond, .beyond, .under [o], none⟩

/-- What the operator's holds for providers reach for one of them. -/
theorem top_sends (allowed : List Nat) (to call : Nat) :
    top ⟨.send, .beyond, [to], call⟩ (sends allowed) = if to ∈ allowed then 1 else 0 := by
  induction allowed with
  | nil => simp [sends, top]
  | cons a allowed ih =>
    have hw : weight ⟨.send, .beyond, [to], call⟩
        (ownFile .hold ⟨some .send, .beyond, .beyond, .under [a], none⟩) = if a = to then 1 else 0 := by
      simp [weight, ownFile, clip, covers, named, Effect.far, far, under_one, strength, Far.rank]
    simp only [sends, List.map_cons, top] at ih ⊢
    rw [hw, ih]
    by_cases h1 : a = to
    · simp [h1]; split <;> omega
    · have h2 : ¬ to = a := fun e => h1 e.symm
      simp [h1, h2]

/-- A verdict on where content goes, as a decision. -/
def verdict : Provider.Goes → Decision
  | .send => .pass
  | .ask => .ask
  | .refuse => .deny

/-- For a provider that is not the session's, in a mode that does not hold
what is beyond, the statements decide what `goes` decides. -/
theorem send_is_goes (md : Mode) (hm : md ≠ .open) (allowed : List Nat) (to session call : Nat)
    (other : to ≠ session) (operator : Bool) :
    (decide' (mode md ++ sends allowed) ⟨.send, .beyond, [to], call⟩ operator true).word =
      verdict (Provider.goes to session allowed operator) := by
  have hmode : top ⟨.send, .beyond, [to], call⟩ (mode md) = 0 := by
    rw [top_mode]
    cases md <;> first | rfl | exact absurd rfl hm
  have free : stopped (mode md ++ sends allowed) ⟨.send, .beyond, [to], call⟩ = false := by
    simp [stopped, freeRun]
  rw [decide_word]
  unfold heard
  simp only [free, Bool.false_eq_true, ↓reduceIte]
  rw [top_append, hmode, top_sends]
  by_cases h : to ∈ allowed <;> cases operator <;>
    simp [h, other, wordAt, verdict, Provider.goes]

/-! ## What a free run implies

The two laws above are stated over `implied`; these say what is in it. -/

/-- A no about any of the nine acts might cover something every free run
implies. -/
theorem off_bars_free (a : Act)
    (ha : a ∈ [Act.read, .write, .reach, .commit, .push, .publish, .deliver, .gate, .plan])
    (c : Nat) : implies (across (some a) .within .reserved) c = true := by
  simp only [List.mem_cons, List.not_mem_nil, or_false] at ha
  rcases ha with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> rfl

/-- With such a no in the list nothing runs free. -/
theorem off_runs_nothing_free (l : List Said) (e : Effect) (p m : Bool) (a : Act)
    (ha : a ∈ [Act.read, .write, .reach, .commit, .push, .publish, .deliver, .gate, .plan])
    (hl : ownFile .no (across (some a) .within .reserved) ∈ l)
    (free : freeRun e.act e.place = true) : (decide' l e p m).word = .deny := by
  refine Classical.byContradiction fun h => ?_
  have no := free_only_without_no l e p m free h _ hl rfl
  have : implies (ownFile .no (across (some a) .within .reserved)).scope e.call = true :=
    off_bars_free a ha e.call
  rw [this] at no
  cases no

/-- The host's own acts, the engine's and a run are not implied: a project's
web list or its no to a provider does not contain every command. -/
theorem others_never_contain (a : Act)
    (ha : a ∈ [Act.fetch, .send, .kb, .skill, .spawn, .mail, .ask, .report, .run])
    (lo hi : Far) (n : Name) (k : Option Nat) (c : Nat) :
    implies ⟨some a, lo, hi, n, k⟩ c = false := by
  have mine : ∀ x ∈ implied,
      x.1 ∉ [Act.fetch, .send, .kb, .skill, .spawn, .mail, .ask, .report, .run] := by decide
  unfold implies
  rw [List.any_eq_false]
  intro x hx
  have ne : a ≠ x.1 := fun h => mine x hx (h ▸ ha)
  simp [might, ne]

/-! ## What a permit holds and drops -/

/-- What the first loop holds: what it had, and every must that passes. It
drops nothing. -/
theorem must_holds (l : List Said) (p m : Bool) (n : Named) (xs : List (Effect × Nat))
    (q : Permitted) :
    (n ∈ (xs.foldl (mustStep l p m) q).held ↔
      n ∈ q.held ∨ ∃ x ∈ xs, (decide' l x.1 p m).word = .pass ∧
        n = ⟨false, x.2, (decide' l x.1 p m).by_⟩) ∧
    (xs.foldl (mustStep l p m) q).dropped = q.dropped := by
  induction xs generalizing q with
  | nil => simp
  | cons x xs ih =>
    have one : (n ∈ (mustStep l p m q x).held ↔
        n ∈ q.held ∨ ((decide' l x.1 p m).word = .pass ∧
          n = ⟨false, x.2, (decide' l x.1 p m).by_⟩)) ∧
        (mustStep l p m q x).dropped = q.dropped := by
      unfold mustStep
      cases h : (decide' l x.1 p m).word <;> simp [h]
    have rest := ih (mustStep l p m q x)
    rw [List.foldl_cons]
    refine ⟨?_, rest.2.trans one.2⟩
    rw [rest.1, one.1]
    simp only [List.mem_cons, exists_eq_or_imp, or_assoc]

/-- What the second loop holds and drops. -/
theorem would_holds (l : List Said) (n : Named) (xs : List (Effect × Nat)) (q : Permitted) :
    (n ∈ (xs.foldl (wouldStep l) q).held ↔
      n ∈ q.held ∨ ∃ x ∈ xs, (found l x.1).word = .pass ∧
        n = ⟨true, x.2, (found l x.1).by_⟩) ∧
    (n ∈ (xs.foldl (wouldStep l) q).dropped ↔
      n ∈ q.dropped ∨ ∃ x ∈ xs, (found l x.1).word = .deny ∧
        n = ⟨true, x.2, (found l x.1).by_⟩) := by
  induction xs generalizing q with
  | nil => simp
  | cons x xs ih =>
    have one : (n ∈ (wouldStep l q x).held ↔
        n ∈ q.held ∨ ((found l x.1).word = .pass ∧ n = ⟨true, x.2, (found l x.1).by_⟩)) ∧
        (n ∈ (wouldStep l q x).dropped ↔
        n ∈ q.dropped ∨ ((found l x.1).word = .deny ∧ n = ⟨true, x.2, (found l x.1).by_⟩)) := by
      unfold wouldStep
      cases h : (found l x.1).word <;> simp [h]
    have rest := ih (wouldStep l q x)
    rw [List.foldl_cons]
    refine ⟨?_, ?_⟩
    · rw [rest.1, one.1]
      simp only [List.mem_cons, exists_eq_or_imp, or_assoc]
    · rw [rest.2, one.2]
      simp only [List.mem_cons, exists_eq_or_imp, or_assoc]

/-- A permit holds exactly the musts that pass and the woulds that are found
to pass: nothing that is only asked about. -/
theorem held_is_passed (l : List Said) (must would : List Effect) (p m : Bool) (n : Named) :
    n ∈ (permit l must would p m).held ↔
      (n.would = false ∧ ∃ e, must[n.at_]? = some e ∧ decide' l e p m = ⟨.pass, n.by_⟩) ∨
      (n.would = true ∧ ∃ e, would[n.at_]? = some e ∧ (found l e).word = .pass ∧
        (found l e).by_ = n.by_) := by
  unfold permit
  rw [(would_holds l n _ _).1, (must_holds l p m n _ _).1]
  simp only [List.not_mem_nil, false_or]
  constructor
  · rintro (⟨x, hx, hw, rfl⟩ | ⟨x, hx, hw, rfl⟩)
    · refine Or.inl ⟨rfl, x.1, List.mem_zipIdx_iff_getElem?.mp hx, ?_⟩
      show decide' l x.1 p m = ⟨.pass, (decide' l x.1 p m).by_⟩
      rw [← hw]
    · exact Or.inr ⟨rfl, x.1, List.mem_zipIdx_iff_getElem?.mp hx, hw, rfl⟩
  · obtain ⟨w, i, b⟩ := n
    rintro (⟨hw, e, he, hd⟩ | ⟨hw, e, he, hf, hb⟩)
    · subst hw
      refine Or.inl ⟨(e, i), List.mem_zipIdx_iff_getElem?.mpr he, ?_, ?_⟩
      · show (decide' l e p m).word = .pass
        rw [hd]
      · show Named.mk false i b = ⟨false, i, (decide' l e p m).by_⟩
        rw [hd]
    · subst hw
      refine Or.inr ⟨(e, i), List.mem_zipIdx_iff_getElem?.mpr he, hf, ?_⟩
      show Named.mk true i b = ⟨true, i, (found l e).by_⟩
      rw [hb]

/-- What a permit drops is a would that a no takes away: one that covers it
or bars it, never only the want of somebody to ask. -/
theorem dropped_is_by_no (l : List Said) (must would : List Effect) (p m : Bool) (n : Named)
    (h : n ∈ (permit l must would p m).dropped) :
    n.would = true ∧ ∃ e, would[n.at_]? = some e ∧
      ∃ s ∈ l, s.word = .no ∧ s.by_ = n.by_ ∧
        (covers s.scope e = true ∨
          (freeRun e.act e.place = true ∧ implies s.scope e.call = true)) := by
  unfold permit at h
  rw [(would_holds l n _ _).2, (must_holds l p m n _ _).2] at h
  simp only [List.not_mem_nil, false_or] at h
  obtain ⟨x, hx, hw, rfl⟩ := h
  refine ⟨rfl, x.1, List.mem_zipIdx_iff_getElem?.mp hx, ?_⟩
  have same : decide' l x.1 true true = found l x.1 := by
    unfold decide' settled; simp
  rcases (held_names_its_grant l x.1 true true).2 (by rw [same, hw]) with
    ⟨s, hs, hn, hby, how⟩ | ⟨_, asked⟩
  · exact ⟨s, hs, hn, by rw [same] at hby; exact hby, how⟩
  · rw [hw] at asked; cases asked

/-! ## The order of a list -/

/-- A list with every statement of another reaches no less. -/
theorem top_within (l l' : List Said) (e : Effect) (h : ∀ s ∈ l, s ∈ l') :
    top e l ≤ top e l' := by
  rcases Nat.eq_zero_or_pos (top e l) with h0 | h0
  · omega
  obtain ⟨s, hs, hc, hst⟩ := top_attained e l h0
  have := weight_le_top e l' s (h s hs)
  have hw : weight e s = strength s := by unfold weight; rw [if_pos hc]
  omega

/-- The word does not depend on the order of a list, or on a statement being
there twice: every law over one arrangement holds of the wired one. -/
theorem word_ignores_order (l l' : List Said) (e : Effect) (p m : Bool)
    (h : ∀ s, s ∈ l ↔ s ∈ l') : (decide' l e p m).word = (decide' l' e p m).word := by
  have top' : top e l = top e l' :=
    Nat.le_antisymm (top_within l l' e fun s => (h s).1) (top_within l' l e fun s => (h s).2)
  have bars' : (bars l e.call).isSome = (bars l' e.call).isSome :=
    Bool.eq_iff_iff.mpr ⟨bars_within l l' e.call fun s => (h s).1,
      bars_within l' l e.call fun s => (h s).2⟩
  have : heard l e = heard l' e := by unfold heard stopped; rw [top', bars']
  rw [decide_word, decide_word, this]

/-! ## A session yes (#1351)

One list of answers, and one cover: `covers`. A yes by words covers what
begins with them and nothing guarded. A run past the sandbox has one session
scope, the very run that was shown: it is matched by equality here, and what
is said of the later call is an ordinary answer for that call. -/

structure Bind where
  path : List Nat
  write : Bool
  deriving DecidableEq

structure Run where
  words : List Nat
  folder : List Nat
  network : Bool
  binds : List Bind
  deriving DecidableEq

def sameRun (shown now : Run) : Bool :=
  decide (shown.words = now.words) && decide (shown.folder = now.folder) &&
    decide (shown.network = now.network) && decide (shown.binds = now.binds)

def again (request : Nat) (shown now : Run) (e : Effect) : Option Said :=
  if (decide (e.act = .run) && decide (e.far.rank = Far.guarded.rank)) && sameRun shown now then
    answer request e none
  else none

/-- Two runs are the same run exactly when they are equal in every part. -/
theorem sameRun_iff (a b : Run) : sameRun a b = true ↔ a = b := by
  cases a; cases b
  simp [sameRun, and_assoc]

/-- A session yes to a run says something of a later effect exactly when that
effect is a run past the sandbox and the run is the one shown, and what it
says is the answer for that call. -/
theorem again_is_exact (r : Nat) (shown now : Run) (e : Effect) (s : Said)
    (h : again r shown now e = some s) :
    shown = now ∧ e.act = .run ∧ e.far = .guarded ∧ answer r e none = some s ∧
      s.scope.call = some e.call := by
  unfold again at h
  split at h
  · rename_i c
    simp only [Bool.and_eq_true, decide_eq_true_eq] at c
    obtain ⟨⟨hact, hfar⟩, hsame⟩ := c
    refine ⟨(sameRun_iff _ _).1 hsame, hact, ?_, h, ?_⟩
    · cases he : e.far <;> simp [he, Far.rank] at hfar ⊢
    · simp only [answer, Option.some.injEq] at h
      subst h; rfl
  · cases h

/-- What it says is made, so `guarded_needs_answer_or_open` speaks of it. -/
theorem again_made (r : Nat) (shown now : Run) (e : Effect) (s : Said)
    (h : again r shown now e = some s) : Made s :=
  .answer r e none s (again_is_exact r shown now e s h).2.2.2.1

/-- What a statement under words covers begins with them; none with none. -/
theorem cover_is_prefix (sc : Scope) (e : Effect) (w : List Nat) (hn : sc.name = .under w)
    (h : covers sc e = true) : w ≠ [] ∧ ∃ rest, e.name = w ++ rest := by
  simp only [covers, Bool.and_eq_true, hn, named, under, Bool.not_eq_true',
    List.isEmpty_eq_false_iff] at h
  exact ⟨h.2.1, (Approval.isPrefix_iff _ _).1 h.2.2⟩

/-- A command no words can be read of is under no words. -/
theorem compound_never_covered (sc : Scope) (e : Effect) (w : List Nat) (hn : sc.name = .under w)
    (he : e.name = []) : covers sc e = false := by
  cases w <;> simp [covers, hn, named, under, he, Approval.isPrefix]

/-- Under one word, a name of one word is that word: an answer for an origin
is about no other. -/
theorem one_word_names_one (sc : Scope) (e : Effect) (h o : Nat) (hn : sc.name = .under [h])
    (he : e.name = [o]) (hc : covers sc e = true) : o = h := by
  obtain ⟨_, rest, hr⟩ := cover_is_prefix sc e [h] hn hc
  rw [he] at hr
  simp at hr
  exact hr.1

/-- No session answer by words, folders or origins covers anything guarded:
neither a folder that may hold a sign-in, nor a run past the sandbox. -/
theorem session_never_guarded (r : Nat) (e x : Effect) (n : Nat) (s : Said)
    (h : answer r e (some n) = some s) (hx : x.far = .guarded) : covers s.scope x = false := by
  simp only [answer] at h
  split at h
  · cases h
  · rename_i low
    split at h
    · cases h
    cases h
    cases he : e.far <;> simp [he, Far.rank] at low <;>
      simp [covers, hx, he, Far.rank]

/-- A beginning with no word gives no answer: a session yes is never wider
than words that were shown. -/
theorem empty_covers_nothing (r : Nat) (e : Effect) (n : Nat) (h : e.name.take n = []) :
    answer r e (some n) = none := by
  simp [answer, h]

/-- The whole act is its own answer: it covers no guarded effect, it is for
the session and about that act at that rung, and none is made above beyond. -/
theorem whole_never_guarded (r : Nat) (e x : Effect) (s : Said)
    (h : answerWhole r e = some s) (hx : x.far = .guarded) : covers s.scope x = false := by
  simp only [answerWhole] at h
  split at h
  · cases h
  · rename_i low
    cases h
    cases he : e.far <;> simp [he, Far.rank] at low <;>
      simp [covers, hx, he, Far.rank]

/-! ## Starting a command from its held effects (#1352) -/

/-- Why a command cannot start from its held effects. -/
inductive NoStart where
  | notHeld
  | uncontained
  deriving DecidableEq

/-- How a command starts from its held effects. -/
inductive Start where
  | free
  | contained (write network : Bool) (binds : List Bind)
  | refused (why : NoStart)
  deriving DecidableEq

/-- A folder beyond the tree that `e` holds for binding, if any. Reserved
places and the work tree itself are never bound as extra folders. -/
def folderBind (e : Effect) : Option Bind :=
  if e.place = .beyond ∨ e.place = .guarded then
    match e.act with
    | .read => some ⟨e.name, false⟩
    | .write => some ⟨e.name, true⟩
    | _ => none
  else none

/-- How a command starts from the effects its permit holds: free when `Run`
at `Guarded` is held; else contained when `contained = .yes`, with the tree
writable when `Write` at `Tree` is held, the network when `Reach` is held,
and each held beyond-tree folder bound for its use; refused when neither
`Run` nor `Gate` is held, or when containment is not available and no free
run is held. -/
def binds (held : List Effect) (contained : Tri) : Start :=
  let canRun := held.any fun e => decide (e.act = .run ∨ e.act = .gate)
  let free := held.any fun e => decide (e.act = .run ∧ e.place = .guarded)
  let write := held.any fun e => decide (e.act = .write ∧ e.place = .tree)
  let network := held.any fun e => decide (e.act = .reach)
  let folders := held.filterMap folderBind
  if free then .free
  else if !canRun then .refused .notHeld
  else match contained with
    | .yes => .contained write network folders
    | .no | .unknown => .refused .uncontained

/-- A command starts outside the sandbox if and only if `Run` at `Guarded`
is among its held effects. -/
theorem binds_free_needs_held (held : List Effect) (c : Tri) :
    binds held c = .free ↔ ∃ e ∈ held, e.act = .run ∧ e.place = .guarded := by
  dsimp only [binds]
  constructor
  · intro h
    split at h
    · rename_i hf
      obtain ⟨e, he, hp⟩ := List.any_eq_true.mp hf
      exact ⟨e, he, by simpa using hp⟩
    · split at h
      · cases h
      · cases c <;> cases h
  · rintro ⟨e, he, ha, hp⟩
    have hf : (held.any fun x => decide (x.act = .run ∧ x.place = .guarded)) = true :=
      List.any_eq_true.mpr ⟨e, he, by simp [ha, hp]⟩
    simp only [hf, ↓reduceIte]

/-- A contained start holds `Run` or `Gate`, has containment met, and holds no
free run. -/
theorem binds_contained_needs_run_and_met (held : List Effect) (c : Tri)
    (w n : Bool) (bs : List Bind) (h : binds held c = .contained w n bs) :
    (∃ e ∈ held, e.act = .run ∨ e.act = .gate) ∧ c = .yes ∧
      ∀ e ∈ held, ¬ (e.act = .run ∧ e.place = .guarded) := by
  dsimp only [binds] at h
  split at h
  · cases h
  · rename_i hf
    split at h
    · cases h
    · rename_i hr
      cases c with
      | yes =>
        have hr' : (held.any fun e => decide (e.act = .run ∨ e.act = .gate)) = true := by
          cases h1 : (held.any fun e => decide (e.act = .run ∨ e.act = .gate)) with
          | true => rfl
          | false => exact absurd (by rw [h1]; rfl) hr
        obtain ⟨e, he, hp⟩ := List.any_eq_true.mp hr'
        refine ⟨⟨e, he, by simpa using hp⟩, rfl, fun x hx ⟨ha, hpl⟩ => hf ?_⟩
        exact List.any_eq_true.mpr ⟨x, hx, by simp [ha, hpl]⟩
      | no => cases h
      | unknown => cases h

/-- A contained command gets write access to the work tree only when `Write`
at `Tree` is held. -/
theorem binds_write_has_held (held : List Effect) (c : Tri) (n : Bool) (bs : List Bind)
    (h : binds held c = .contained true n bs) :
    ∃ e ∈ held, e.act = .write ∧ e.place = .tree := by
  dsimp only [binds] at h
  split at h; · cases h
  split at h; · cases h
  cases c with
  | yes =>
    simp only [Start.contained.injEq] at h
    obtain ⟨e, he, hp⟩ := List.any_eq_true.mp h.1
    exact ⟨e, he, by simpa using hp⟩
  | no => cases h
  | unknown => cases h

/-- A contained command gets network access only when `Reach` is held. -/
theorem binds_network_has_held (held : List Effect) (c : Tri) (w : Bool) (bs : List Bind)
    (h : binds held c = .contained w true bs) :
    ∃ e ∈ held, e.act = .reach := by
  dsimp only [binds] at h
  split at h; · cases h
  split at h; · cases h
  cases c with
  | yes =>
    simp only [Start.contained.injEq] at h
    obtain ⟨e, he, hp⟩ := List.any_eq_true.mp h.2.1
    exact ⟨e, he, by simpa using hp⟩
  | no => cases h
  | unknown => cases h

/-- Every folder bound into a contained command comes from a held `Read` or
`Write` effect beyond the work tree (never `Reserved` or `Tree`). -/
theorem binds_folder_has_held (held : List Effect) (c : Tri) (w n : Bool) (bs : List Bind)
    (h : binds held c = .contained w n bs) :
    ∀ b ∈ bs, ∃ e ∈ held, e.name = b.path ∧
      (e.place = .beyond ∨ e.place = .guarded) ∧
      ((b.write = false ∧ e.act = .read) ∨ (b.write = true ∧ e.act = .write)) := by
  dsimp only [binds] at h
  split at h; · cases h
  split at h; · cases h
  cases c with
  | yes =>
    cases h
    intro b hb
    obtain ⟨e, he, hfb⟩ := List.mem_filterMap.mp hb
    unfold folderBind at hfb
    split at hfb
    · rename_i hpl
      cases hact : e.act <;> simp [hact] at hfb
      · subst hfb; exact ⟨e, he, rfl, hpl, Or.inl ⟨rfl, hact⟩⟩
      · subst hfb; exact ⟨e, he, rfl, hpl, Or.inr ⟨rfl, hact⟩⟩
    · cases hfb
  | no => cases h
  | unknown => cases h

/-- A refusal for missing containment happens only when containment is not met
and no free run is held. -/
theorem binds_refused_uncontained (held : List Effect) (c : Tri)
    (h : binds held c = .refused .uncontained) :
    c ≠ .yes ∧ ∀ e ∈ held, ¬ (e.act = .run ∧ e.place = .guarded) := by
  dsimp only [binds] at h
  split at h
  · cases h
  · rename_i hf
    split at h
    · cases h
    · cases c with
      | yes => cases h
      | no =>
        refine ⟨by decide, fun x hx ⟨ha, hpl⟩ => hf ?_⟩
        exact List.any_eq_true.mpr ⟨x, hx, by simp [ha, hpl]⟩
      | unknown =>
        refine ⟨by decide, fun x hx ⟨ha, hpl⟩ => hf ?_⟩
        exact List.any_eq_true.mpr ⟨x, hx, by simp [ha, hpl]⟩

end Calculus.Authority

