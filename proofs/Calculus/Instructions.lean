/-!
# Which instruction files a session loads (#846)

A session gives the model the project's `AGENTS.md` (or `CLAUDE.md`) and the
operator's own notes. The candidates are listed nearest the working directory
first, and each gets one answer: loaded, or left out and why. There is no
answer for part of a file, because half an instruction can say the opposite
of the whole.
-/
namespace Calculus.Instructions

inductive Name where
  | agents | claude
  deriving DecidableEq

inductive Place where
  | project | above | config
  deriving DecidableEq

/-- One candidate, as the host found it: `dir` and `file` are identities. -/
structure Candidate where
  dir : Nat
  name : Name
  place : Place
  file : Nat
  inside : Bool
  home : Bool
  own : Bool
  text : Bool
  size : Nat

inductive Verdict where
  | load | same | beside | foreign | outside | unreadable | large | full
  deriving DecidableEq

/-- Whether `dir` has an `AGENTS.md` among the candidates. -/
def hasAgents (all : List Candidate) (dir : Nat) : Bool :=
  all.any fun c => c.dir == dir && c.name == .agents

/-- What a file's place answers, before its bytes are considered. -/
def placed (c : Candidate) : Verdict :=
  match c.place with
  | .project => if c.inside then .load else .outside
  | .above => if c.home && c.own then .load else .foreign
  | .config => if c.own then .load else .foreign

/-- What its bytes answer, once its place allows it. -/
def fits (c : Candidate) (most left : Nat) : Verdict :=
  if !c.text then .unreadable
  else if most < c.size then .large
  else if left < c.size then .full
  else .load

/-- The answer for one candidate, given what nearer ones took and the room
they left. -/
def judge (all : List Candidate) (took : List Nat) (c : Candidate) (most left : Nat) : Verdict :=
  if took.contains c.file then .same
  else if c.name == .claude && hasAgents all c.dir then .beside
  else match placed c with
    | .load => fits c most left
    | other => other

/-- The answers for the candidates still to judge. -/
def go (all : List Candidate) (most : Nat) :
    List Candidate → List Nat → Nat → List Verdict
  | [], _, _ => []
  | c :: rest, took, left =>
    if judge all took c most left = .load then
      .load :: go all most rest (took ++ [c.file]) (left - c.size)
    else
      judge all took c most left :: go all most rest took left

/-- One answer per candidate, nearest the working directory first. -/
def plan (all : List Candidate) (most room : Nat) : List Verdict :=
  go all most all [] room

/-- The candidates answered `load`, in order. -/
def loaded : List Candidate → List Verdict → List Candidate
  | c :: cs, v :: vs => if v = .load then c :: loaded cs vs else loaded cs vs
  | _, _ => []

/-- The bytes of a list of files. -/
def bytes (cs : List Candidate) : Nat := (cs.map (·.size)).sum

/-- A file judged `load` is new, not a `CLAUDE.md` beside an `AGENTS.md`,
allowed by its place, text, and within both bounds. -/
theorem judge_load {all : List Candidate} {took : List Nat} {c : Candidate} {most left : Nat}
    (h : judge all took c most left = .load) :
    c.file ∉ took ∧ (c.name = .claude → hasAgents all c.dir = false) ∧ placed c = .load ∧
      c.text = true ∧ c.size ≤ most ∧ c.size ≤ left := by
  unfold judge at h
  split at h
  · cases h
  · rename_i h1
    split at h
    · cases h
    · rename_i h2
      split at h
      · rename_i h3
        unfold fits at h
        split at h
        · cases h
        · split at h
          · cases h
          · split at h
            · cases h
            · rename_i a b c'
              refine ⟨by simpa using h1, ?_, h3, by simpa using a, by omega, by omega⟩
              intro hc
              simpa [hc] using h2
      · rename_i hne
        exact absurd h (fun e => hne e)

/-- What every loaded file satisfies, whatever was taken before it. -/
theorem go_loaded (all : List Candidate) (most : Nat) (cs : List Candidate) :
    ∀ (took : List Nat) (left : Nat), ∀ c ∈ loaded cs (go all most cs took left),
      c ∈ cs ∧ c.file ∉ took ∧ (c.name = .claude → hasAgents all c.dir = false) ∧
        placed c = .load ∧ c.text = true ∧ c.size ≤ most := by
  induction cs with
  | nil => intro took left c hc; simp [loaded] at hc
  | cons d cs ih =>
    intro took left c hc
    unfold go at hc
    split at hc
    · rename_i hl
      simp only [loaded, ite_true, List.mem_cons] at hc
      rcases hc with rfl | hc
      · have j := judge_load hl
        exact ⟨by simp, j.1, j.2.1, j.2.2.1, j.2.2.2.1, j.2.2.2.2.1⟩
      · have r := ih _ _ c hc
        refine ⟨List.mem_cons_of_mem _ r.1, ?_, r.2.2⟩
        intro hm; exact r.2.1 (List.mem_append_left _ hm)
    · rename_i hl
      simp only [loaded, hl, ite_false] at hc
      have r := ih _ _ c hc
      exact ⟨List.mem_cons_of_mem _ r.1, r.2⟩

/-- `CLAUDE.md` is loaded only where the same directory has no `AGENTS.md`. -/
theorem agents_before_claude (all : List Candidate) (most room : Nat) (c d : Candidate)
    (hc : c ∈ loaded all (plan all most room)) (hn : c.name = .claude)
    (hd : d ∈ all) (hdir : d.dir = c.dir) : d.name = .claude := by
  have h := (go_loaded all most all [] room c hc).2.2.1 hn
  cases hdn : d.name with
  | claude => rfl
  | agents =>
    have : hasAgents all c.dir = true := by
      unfold hasAgents
      rw [List.any_eq_true]
      exact ⟨d, hd, by simp [hdir, hdn]⟩
    rw [h] at this; cases this

/-- Judging a list answers for each of its files, whatever was taken before. -/
theorem go_length (all : List Candidate) (most : Nat) (cs : List Candidate) :
    ∀ (took : List Nat) (left : Nat), (go all most cs took left).length = cs.length := by
  induction cs with
  | nil => intro _ _; rfl
  | cons c cs ih => intro took left; unfold go; split <;> simp [ih]

/-- Every candidate gets exactly one answer, so each is loaded whole or named as left out. -/
theorem whole_or_skipped (all : List Candidate) (most room : Nat) :
    (plan all most room).length = all.length := go_length all most all [] room

/-- A loaded file is text and no larger than one file may be. -/
theorem loaded_is_fit (all : List Candidate) (most room : Nat) (c : Candidate)
    (hc : c ∈ loaded all (plan all most room)) : c.text = true ∧ c.size ≤ most :=
  (go_loaded all most all [] room c hc).2.2.2.2

/-- What a list loads never exceeds the room it was given. -/
theorem go_bound (all : List Candidate) (most : Nat) (cs : List Candidate) :
    ∀ (took : List Nat) (left : Nat), bytes (loaded cs (go all most cs took left)) ≤ left := by
  induction cs with
  | nil => intro _ _; simp [loaded, bytes]
  | cons c cs ih =>
    intro took left
    unfold go
    split
    · rename_i hl
      have j := (judge_load hl).2.2.2.2.2
      have r := ih (took ++ [c.file]) (left - c.size)
      simp only [loaded, ite_true, bytes, List.map_cons, List.sum_cons] at r ⊢
      omega
    · rename_i hl
      simp only [loaded, hl, ite_false]
      exact ih took left

/-- The sizes loaded sum to at most the room. -/
theorem bound_held (all : List Candidate) (most room : Nat) :
    bytes (loaded all (plan all most room)) ≤ room := go_bound all most all [] room

/-- A file is answered `full` only when it is larger than the room left. -/
theorem judge_full {all : List Candidate} {took : List Nat} {c : Candidate} {most left : Nat}
    (h : judge all took c most left = .full) : left < c.size := by
  unfold judge at h
  split at h
  · cases h
  · split at h
    · cases h
    · split at h
      · unfold fits at h
        split at h
        · cases h
        · split at h
          · cases h
          · split at h
            · assumption
            · cases h
      · unfold placed at h
        split at h <;> split at h <;> cases h

/-- A file is answered `full` only when what the nearer files of the list hold, and its own size, exceed the room. -/
theorem go_nearest (all : List Candidate) (most : Nat) (near : List Candidate) :
    ∀ (c : Candidate) (far : List Candidate) (took : List Nat) (left : Nat),
      (go all most (near ++ c :: far) took left)[near.length]? = some .full →
      left < bytes (loaded near (go all most (near ++ c :: far) took left)) + c.size := by
  induction near with
  | nil =>
    intro c far took left h
    simp only [List.nil_append, List.length_nil] at h ⊢
    have : judge all took c most left = .full := by
      unfold go at h
      split at h
      · simp at h
      · simpa using h
    have := judge_full this
    simp only [loaded, bytes, List.map_nil, List.sum_nil]
    omega
  | cons d near ih =>
    intro c far took left h
    simp only [List.cons_append, List.length_cons] at h ⊢
    unfold go at h ⊢
    split
    · rename_i hl
      rw [ite_eq_left hl, List.getElem?_cons_succ] at h
      have r := ih c far _ _ h
      have j := (judge_load hl).2.2.2.2.2
      simp only [loaded, ite_true, bytes, List.map_cons, List.sum_cons] at r ⊢
      omega
    · rename_i hl
      rw [ite_eq_right hl, List.getElem?_cons_succ] at h
      have r := ih c far _ _ h
      simp only [loaded, hl, ite_false]
      exact r

/-- A file is left out for room only when the files nearer the working
directory took it: what they hold and this one exceed the room. -/
theorem nearest_first (near far : List Candidate) (c : Candidate) (most room : Nat)
    (h : (plan (near ++ c :: far) most room)[near.length]? = some .full) :
    room < bytes (loaded near (plan (near ++ c :: far) most room)) + c.size :=
  go_nearest _ most near c far [] room h

/-- A file above the work tree is loaded only from under the home folder,
and one there or in the configuration folder only when it is the operator's
own and nobody else can write it. -/
theorem outside_is_operators (all : List Candidate) (most room : Nat) (c : Candidate)
    (hc : c ∈ loaded all (plan all most room)) (hp : c.place ≠ .project) :
    c.own = true ∧ (c.place = .above → c.home = true) := by
  have h := (go_loaded all most all [] room c hc).2.2.2.1
  unfold placed at h
  cases hq : c.place with
  | project => exact absurd hq hp
  | above => cases hh : c.home <;> cases ho : c.own <;> simp_all
  | config => cases ho : c.own <;> simp_all

/-- A project file is loaded only when it resolves inside the work tree. -/
theorem inside_the_tree (all : List Candidate) (most room : Nat) (c : Candidate)
    (hc : c ∈ loaded all (plan all most room)) (hp : c.place = .project) :
    c.inside = true := by
  have h := (go_loaded all most all [] room c hc).2.2.2.1
  unfold placed at h
  cases hi : c.inside <;> simp_all

/-- A list loads no file twice, whatever was taken before. -/
theorem go_once (all : List Candidate) (most : Nat) (cs : List Candidate) :
    ∀ (took : List Nat) (left : Nat),
      ((loaded cs (go all most cs took left)).map (·.file)).Nodup := by
  induction cs with
  | nil => intro _ _; simp [loaded]
  | cons c cs ih =>
    intro took left
    unfold go
    split
    · simp only [loaded, ite_true, List.map_cons, List.nodup_cons]
      refine ⟨?_, ih _ _⟩
      intro hm
      obtain ⟨d, hd, he⟩ := List.mem_map.mp hm
      have := (go_loaded all most cs _ _ d hd).2.1
      exact this (by simp [he])
    · rename_i hl
      simp only [loaded, hl, ite_false]
      exact ih _ _

/-- Two names that resolve to one file load it once. -/
theorem loaded_once (all : List Candidate) (most room : Nat) :
    ((loaded all (plan all most room)).map (·.file)).Nodup := go_once all most all [] room

end Calculus.Instructions
