import Calculus.Word
/-!
# Path identity and canonical relationship file names (#1757)

RFC `2026-12-26-record-format-and-layout.md`: a relationship file's name is
`<type>__<from>__<to>.json` where each non-empty byte sequence is percent-encoded
only for path-unsafe bytes, non-ASCII bytes, `%`, edge or adjacent `_`, and a
leading `.` on the first part. Every record's identity comes from its path;
a file whose content disagrees claims neither ID; among duplicate paths for
one ID, the lowest path holds it; and two distinct IDs differing only in ASCII
case are a defect.
-/
namespace Calculus.Records

/-- Every byte in `bs` is an 8-bit unsigned byte (`< 256`). -/
def BytesOk (bs : List Nat) : Prop := ∀ b ∈ bs, b < 256

/-- Whether byte `b` is always percent-escaped in a relationship name part. -/
def isEscapedChar (b : Nat) : Bool :=
  b == 0x2F || b == 0x5C || b == 0x3A || b == 0x2A || b == 0x3F ||
  b == 0x22 || b == 0x3C || b == 0x3E || b == 0x7C || b == 0x25

/-- Whether byte at index `i` of `raw` must be `%XX`-escaped. -/
def needsEscape (raw : List Nat) (i : Nat) (firstPart : Bool) : Bool :=
  match raw[i]? with
  | none => false
  | some b =>
    if b < 0x20 || 0x7F ≤ b || isEscapedChar b then true
    else if b == 0x5F then
      decide (i = 0) || decide (i + 1 = raw.length) ||
      (decide (0 < i) && raw[i - 1]? == some 0x5F) ||
      (raw[i + 1]? == some 0x5F)
    else b == 0x2E && firstPart && decide (i = 0)

/-- Uppercase ASCII hex digit for a 4-bit nibble `0..15`. -/
def hexUpper (n : Nat) : Nat :=
  if n < 10 then 0x30 + n else 0x41 + (n - 10)

/-- Decode one uppercase ASCII hex digit (`0-9`, `A-F` only). -/
def hexVal (b : Nat) : Option Nat :=
  if 0x30 ≤ b && b ≤ 0x39 then some (b - 0x30)
  else if 0x41 ≤ b && b ≤ 0x46 then some (b - 0x41 + 10)
  else none

/-- Encode byte `raw[i]` either verbatim or as `%XX`. -/
def encodeAt (raw : List Nat) (firstPart : Bool) (i : Nat) : List Nat :=
  match raw[i]? with
  | none => []
  | some b =>
    if needsEscape raw i firstPart then [0x25, hexUpper (b / 16), hexUpper (b % 16)]
    else [b]

/-- Encode a relationship name part. -/
def encodePart (raw : List Nat) (firstPart : Bool) : List Nat :=
  (List.range raw.length).flatMap (encodeAt raw firstPart)

/-- Decode a percent-escaped part; rejects lowercase hex or truncated `%`. -/
def decodePart : List Nat → Option (List Nat)
  | [] => some []
  | b :: rest =>
    if b == 0x25 then
      match rest with
      | h :: l :: tail =>
        match hexVal h, hexVal l, decodePart tail with
        | some hv, some lv, some dt => some ((hv * 16 + lv) :: dt)
        | _, _, _ => none
      | _ => none
    else
      match decodePart rest with
      | some dt => some (b :: dt)
      | none => none

/-- The `".json"` byte suffix. -/
def jsonSuffix : List Nat := [0x2E, 0x6A, 0x73, 0x6F, 0x6E]

/-- Canonical relationship file name `<type>__<from>__<to>.json`. -/
def linkName (kind src dst : List Nat) : Option (List Nat) :=
  if kind.isEmpty || src.isEmpty || dst.isEmpty then none
  else some (encodePart kind true ++ [0x5F, 0x5F] ++ encodePart src false ++
             [0x5F, 0x5F] ++ encodePart dst false ++ jsonSuffix)

/-- Find the first index `i ≥ from` with `i + 1 < limit` where `raw[i..i+2] == "__"`. -/
def findSepAux (raw : List Nat) (limit : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | fuel + 1, i =>
    if i + 1 < limit && i + 1 < raw.length then
      if raw[i]? == some 0x5F && raw[i + 1]? == some 0x5F then some i
      else findSepAux raw limit fuel (i + 1)
    else none

/-- Find the first `__` separator starting at `from` within `limit`. -/
def findSep (raw : List Nat) (fromIdx limit : Nat) : Option Nat :=
  findSepAux raw limit (limit - fromIdx) fromIdx

/-- Parse a canonical relationship file name back into `(kind, src, dst)`. -/
def names (name : List Nat) : Option (List Nat × List Nat × List Nat) :=
  if name.length < 5 then none
  else if name.drop (name.length - 5) != jsonSuffix then none
  else if !name.all (fun b => decide (b < 0x80)) then none
  else
    let stemLen := name.length - 5
    match findSep name 0 stemLen with
    | none => none
    | some p1 =>
      match findSep name (p1 + 2) stemLen with
      | none => none
      | some p2 =>
        match findSep name (p2 + 2) stemLen with
        | some _ => none
        | none =>
          let s1 := name.take p1
          let s2 := (name.drop (p1 + 2)).take (p2 - (p1 + 2))
          let s3 := (name.drop (p2 + 2)).take (stemLen - (p2 + 2))
          match decodePart s1, decodePart s2, decodePart s3 with
          | some k, some s, some d =>
            match linkName k s d with
            | some canon => if canon == name then some (k, s, d) else none
            | none => none
          | _, _, _ => none

/-- Fold one ASCII uppercase letter `A..Z` to `a..z`. -/
def foldByte (b : Nat) : Nat :=
  if 0x41 ≤ b && b ≤ 0x5A then b + 32 else b

/-- Fold ASCII uppercase letters in `raw` to lowercase. -/
def foldAscii (raw : List Nat) : List Nat :=
  raw.map foldByte

/-- Lexicographic byte-order `<`. -/
def bytesLt : List Nat → List Nat → Bool
  | [], [] => false
  | [], _ :: _ => true
  | _ :: _, [] => false
  | a :: as, b :: bs => if a != b then decide (a < b) else bytesLt as bs

/-- Whether a file's content-stated ID agrees with its path-derived ID. -/
def agrees (pathId contentId : List Nat) : Bool :=
  decide (pathId = contentId)

/-- Whether a record file is valid: path gives an ID, content agrees, and path holds it. -/
def validRecord (pathHasId contentAgrees isHolder : Bool) : Bool :=
  pathHasId && contentAgrees && isHolder

/-- Inner scan for `holder`, keeping the lexicographically lowest path seen so far. -/
def holderLoop (paths : List (List Nat)) (best i : Nat) : Nat :=
  if h : i < paths.length then
    let best' := if bytesLt paths[i] (paths.getD best []) then i else best
    holderLoop paths best' (i + 1)
  else best
termination_by paths.length - i

/-- Index of the lexicographically lowest path in `paths`, independent of parse status. -/
def holder (paths : List (List Nat)) : Option Nat :=
  if paths.isEmpty then none else some (holderLoop paths 0 1)

/-- Whether any two distinct IDs in `ids` differ only in ASCII case. -/
def hasCaseDefect (ids : List (List Nat)) : Bool :=
  (List.range ids.length).any fun i =>
    (List.range ids.length).any fun j =>
      decide (i < j) && decide (ids.getD i [] ≠ ids.getD j []) &&
      decide (foldAscii (ids.getD i []) = foldAscii (ids.getD j []))

/-! ## Encoding and separator invariants -/

private theorem hexVal_hexUpper (n : Nat) (hn : n < 16) : hexVal (hexUpper n) = some n := by
  unfold hexVal hexUpper
  by_cases h10 : n < 10
  · simp [h10, show 48 ≤ 48 + n ∧ 48 + n ≤ 57 by omega]
  · simp [h10, show ¬(48 ≤ 65 + (n - 10) ∧ 65 + (n - 10) ≤ 57) by omega,
      show 65 ≤ 65 + (n - 10) ∧ 65 + (n - 10) ≤ 70 by omega]
    omega

private theorem hexUpper_lt_128 (n : Nat) (hn : n < 16) : hexUpper n < 0x80 := by
  unfold hexUpper; split <;> omega

private theorem hexUpper_ne_under (n : Nat) (hn : n < 16) : hexUpper n ≠ 0x5F := by
  unfold hexUpper; split <;> omega

private theorem encodeAt_ascii_ok (raw : List Nat) (f : Bool) (hok : BytesOk raw)
    (i : Nat) (h : i < raw.length) :
    ∀ b ∈ encodeAt raw f i, b < 0x80 := by
  unfold encodeAt
  simp only [List.getElem?_eq_getElem h]
  split
  · intro b hb
    have hb256 : raw[i] < 256 := hok raw[i] (List.getElem_mem h)
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hb
    rcases hb with rfl | rfl | rfl
    · omega
    · exact hexUpper_lt_128 (raw[i] / 16) (by omega)
    · exact hexUpper_lt_128 (raw[i] % 16) (Nat.mod_lt _ (by omega))
  · rename_i hne
    intro b hb
    simp only [List.mem_singleton] at hb; subst hb
    unfold needsEscape at hne
    simp only [List.getElem?_eq_getElem h] at hne
    split at hne
    · exact absurd rfl hne
    · rename_i hcond
      simp only [Bool.or_eq_true, decide_eq_true_eq, not_or] at hcond
      omega

private theorem encodePart_ascii (raw : List Nat) (f : Bool) (hok : BytesOk raw) :
    ∀ b ∈ encodePart raw f, b < 0x80 := by
  intro b hb
  simp only [encodePart, List.mem_flatMap, List.mem_range] at hb
  obtain ⟨i, hi, hbi⟩ := hb
  exact encodeAt_ascii_ok raw f hok i hi b hbi

private theorem decodePart_cons_ne (b : Nat) (rest : List Nat) (h : b ≠ 0x25) :
    decodePart (b :: rest) =
      match decodePart rest with
      | some dt => some (b :: dt)
      | none => none := by
  conv => lhs; unfold decodePart
  simp [h]

/-- Decoding one encoded byte followed by `tail` yields the original byte prepended to `decodePart tail`. -/
theorem decodePart_encodeAt_append (raw : List Nat) (f : Bool) (hok : BytesOk raw)
    (i : Nat) (hi : i < raw.length) (tail : List Nat) :
    decodePart (encodeAt raw f i ++ tail) =
      match decodePart tail with
      | some dt => some (raw[i] :: dt)
      | none => none := by
  unfold encodeAt
  simp only [List.getElem?_eq_getElem hi]
  have hb256 : raw[i] < 256 := hok raw[i] (List.getElem_mem hi)
  split
  · simp only [List.cons_append, List.nil_append, decodePart, beq_self_eq_true, ↓reduceIte]
    rw [hexVal_hexUpper (raw[i] / 16) (by omega), hexVal_hexUpper (raw[i] % 16) (by omega)]
    have hmul : raw[i] / 16 * 16 + raw[i] % 16 = raw[i] := by omega
    cases decodePart tail <;> simp [hmul]
  · rename_i hne
    have hne25 : raw[i] ≠ 0x25 := by
      intro heq
      unfold needsEscape at hne
      simp only [List.getElem?_eq_getElem hi, heq, isEscapedChar] at hne
      simp at hne
    simp only [List.cons_append, List.nil_append]
    exact decodePart_cons_ne raw[i] tail hne25

private theorem decodePart_range (raw : List Nat) (f : Bool) (hok : BytesOk raw) :
    ∀ k, k ≤ raw.length →
      decodePart ((List.range k).flatMap (encodeAt raw f)) = some (raw.take k) := by
  intro k
  induction k with
  | zero => intro _; simp [decodePart]
  | succ k ih =>
    intro hk
    rw [List.range_succ, List.flatMap_append, List.flatMap_singleton]
    have hrec : ∀ (xs : List Nat) (ys : List Nat),
        (∀ i ∈ xs, i < raw.length) →
        decodePart (xs.flatMap (encodeAt raw f) ++ ys) =
          match decodePart ys with
          | some dt => some ((xs.map (fun i => raw.getD i 0)) ++ dt)
          | none => none := by
      intro xs
      induction xs with
      | nil =>
        intro ys _
        simp only [List.flatMap_nil, List.nil_append, List.map_nil]
        cases decodePart ys <;> rfl
      | cons x xs ihx =>
        intro ys hxs
        simp only [List.flatMap_cons, List.append_assoc]
        have hx : x < raw.length := hxs x (by simp)
        rw [decodePart_encodeAt_append raw f hok x hx]
        rw [ihx ys (fun i hi => hxs i (List.mem_cons_of_mem _ hi))]
        cases decodePart ys with
        | none => rfl
        | some dt => simp [List.getD_eq_getElem?_getD, hx]
    have h1 := hrec (List.range k) (encodeAt raw f k) (fun i hi => by simp at hi; omega)
    rw [h1]
    have htail := decodePart_encodeAt_append raw f hok k (by omega) []
    simp only [List.append_nil, decodePart] at htail
    rw [htail]
    dsimp only
    congr 1
    apply List.ext_getElem
    · simp; omega
    · intro j hj1 hj2
      simp only [List.length_append, List.length_map, List.length_range, List.length_singleton] at hj1
      by_cases hjk : j < k
      · rw [List.getElem_append_left (by simp; omega)]
        simp [List.getD_eq_getElem?_getD, show j < raw.length by omega]
      · have hjq : j = k := by omega
        subst hjq
        rw [List.getElem_append_right (by simp)]
        simp

/-- Decoding an encoded part gives back the exact original bytes. -/
theorem decodePart_encodePart (raw : List Nat) (f : Bool) (hok : BytesOk raw) :
    decodePart (encodePart raw f) = some raw := by
  have := decodePart_range raw f hok raw.length (Nat.le_refl _)
  simpa [encodePart] using this

/-- Every encoded part has no leading `_`, no trailing `_`, and no adjacent `__`. -/
private theorem encodeAt_no_edge_under (raw : List Nat) (f : Bool) (i : Nat) (hi : i < raw.length) :
    (encodeAt raw f i).head? = some 0x5F → raw[i] = 0x5F ∧ needsEscape raw i f = false := by
  unfold encodeAt
  simp only [List.getElem?_eq_getElem hi]
  cases hne : needsEscape raw i f with
  | true => simp
  | false => simp

private theorem encodeAt_len_pos (raw : List Nat) (f : Bool) (i : Nat) (hi : i < raw.length) :
    0 < (encodeAt raw f i).length := by
  unfold encodeAt; simp only [List.getElem?_eq_getElem hi]; split <;> simp

/-- `NoDoubleUnder xs` means `xs` contains no adjacent `0x5F, 0x5F`. -/
def NoDoubleUnder (xs : List Nat) : Prop :=
  ∀ i, i + 1 < xs.length → ¬ (xs[i]? = some 0x5F ∧ xs[i + 1]? = some 0x5F)

private theorem noDoubleUnder_append {xs ys : List Nat}
    (hx : NoDoubleUnder xs) (hy : NoDoubleUnder ys)
    (hcross : ¬ (xs.getLast? = some 0x5F ∧ ys.head? = some 0x5F)) :
    NoDoubleUnder (xs ++ ys) := by
  intro i hi ⟨h1, h2⟩
  by_cases hlt : i + 1 < xs.length
  · rw [List.getElem?_append_left (by omega)] at h1
    rw [List.getElem?_append_left hlt] at h2
    exact hx i hlt ⟨h1, h2⟩
  · by_cases heq : i + 1 = xs.length
    · have hil : i < xs.length := by omega
      rw [List.getElem?_append_left hil] at h1
      rw [List.getElem?_append_right (by omega), show i + 1 - xs.length = 0 by omega] at h2
      have hlast : xs.getLast? = some 0x5F := by
        rw [List.getLast?_eq_getElem?, show xs.length - 1 = i by omega]; exact h1
      have hhead : ys.head? = some 0x5F := by rw [List.head?_eq_getElem?]; exact h2
      exact hcross ⟨hlast, hhead⟩
    · have hge : xs.length ≤ i := by omega
      rw [List.getElem?_append_right hge] at h1
      rw [List.getElem?_append_right (by omega), show i + 1 - xs.length = (i - xs.length) + 1 by omega] at h2
      exact hy (i - xs.length) (by simp at hi; omega) ⟨h1, h2⟩

private theorem encodeAt_no_double_under (raw : List Nat) (f : Bool) (hok : BytesOk raw)
    (i : Nat) (hi : i < raw.length) :
    NoDoubleUnder (encodeAt raw f i) := by
  have hb256 : raw[i] < 256 := hok raw[i] (List.getElem_mem hi)
  unfold encodeAt; simp only [List.getElem?_eq_getElem hi]
  split
  · intro j hj ⟨h1, _⟩
    have : j = 0 ∨ j = 1 := by simp at hj; omega
    rcases this with rfl | rfl
    · simp at h1
    · simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at h1
      exact hexUpper_ne_under (raw[i] / 16) (by omega) h1
  · intro j hj; simp at hj

/-- An encoded part never starts with `_`, never ends with `_`, and never contains `__`. -/
theorem encodePart_no_edge_and_no_double (raw : List Nat) (f : Bool) (hok : BytesOk raw) :
    (encodePart raw f).head? ≠ some 0x5F ∧
    (encodePart raw f).getLast? ≠ some 0x5F ∧
    NoDoubleUnder (encodePart raw f) := by
  have hseg : ∀ k (hk : k ≤ raw.length),
      let xs := (List.range k).flatMap (encodeAt raw f)
      xs.head? ≠ some 0x5F ∧
      (xs.getLast? = some 0x5F → k ≠ 0 ∧ raw[k - 1]? = some 0x5F ∧ needsEscape raw (k - 1) f = false) ∧
      NoDoubleUnder xs := by
    intro k
    induction k with
    | zero =>
      intro _
      refine ⟨by simp, ?_, ?_⟩
      · intro h; simp at h
      · intro i hi; simp at hi
    | succ k ih =>
      intro hk
      obtain ⟨hhead, hlast, hnd⟩ := ih (by omega)
      have hsplit : (List.range (k + 1)).flatMap (encodeAt raw f) =
          (List.range k).flatMap (encodeAt raw f) ++ encodeAt raw f k := by
        rw [List.range_succ, List.flatMap_append, List.flatMap_singleton]
      rw [hsplit]
      have hklt : k < raw.length := by omega
      have hcurLen := encodeAt_len_pos raw f k hklt
      have hhead_new : ((List.range k).flatMap (encodeAt raw f) ++ encodeAt raw f k).head? ≠ some 0x5F := by
        cases hprev : (List.range k).flatMap (encodeAt raw f) with
        | nil =>
          have hk0 : k = 0 := by
            cases k with
            | zero => rfl
            | succ k' =>
              have h0 : 0 ∈ List.range (k' + 1) := List.mem_range.mpr (by omega)
              have hp := encodeAt_len_pos raw f 0 (by omega)
              have hmem : (encodeAt raw f 0)[0]'hp ∈ (List.range (k' + 1)).flatMap (encodeAt raw f) :=
                List.mem_flatMap.mpr ⟨0, h0, List.getElem_mem hp⟩
              rw [hprev] at hmem; cases hmem
          subst hk0
          intro h5f
          simp only [List.nil_append] at h5f
          have ⟨hr0, hne⟩ := encodeAt_no_edge_under raw f 0 hklt h5f
          unfold needsEscape at hne
          simp [List.getElem?_eq_getElem hklt, hr0, isEscapedChar] at hne
        | cons x xs =>
          rw [List.cons_append, List.head?_cons]
          rw [hprev, List.head?_cons] at hhead
          exact hhead
      have hgl_append : ∀ (as bs : List Nat), bs ≠ [] → (as ++ bs).getLast? = bs.getLast? := by
        intro as bs hne
        rw [List.getLast?_append]
        cases hb : bs.getLast? with
        | none => exact absurd (List.getLast?_eq_none_iff.mp hb) hne
        | some _ => rfl
      have hlast_new : ((List.range k).flatMap (encodeAt raw f) ++ encodeAt raw f k).getLast? = some 0x5F →
          k + 1 ≠ 0 ∧ raw[k]? = some 0x5F ∧ needsEscape raw k f = false := by
        intro hl
        rw [hgl_append _ _ (List.ne_nil_of_length_pos hcurLen)] at hl
        refine ⟨by omega, ?_⟩
        unfold encodeAt at hl
        simp only [List.getElem?_eq_getElem hklt] at hl
        cases hne : needsEscape raw k f with
        | true =>
          simp only [hne, ↓reduceIte, List.getLast?_cons_cons, List.getLast?_singleton, Option.some.injEq] at hl
          exact absurd hl (hexUpper_ne_under (raw[k] % 16) (Nat.mod_lt _ (by omega)))
        | false =>
          simp only [hne, Bool.false_eq_true, ↓reduceIte, List.getLast?_singleton, Option.some.injEq] at hl
          exact ⟨by simp [List.getElem?_eq_getElem hklt, hl], rfl⟩
      have hcross : ¬ (((List.range k).flatMap (encodeAt raw f)).getLast? = some 0x5F ∧
          (encodeAt raw f k).head? = some 0x5F) := by
        rintro ⟨hl1, hh2⟩
        have ⟨hkne, hrk1, _⟩ := hlast hl1
        have ⟨hrk, hne⟩ := encodeAt_no_edge_under raw f k hklt hh2
        unfold needsEscape at hne
        simp only [List.getElem?_eq_getElem hklt, hrk, isEscapedChar] at hne
        have hkpos : 0 < k := by omega
        simp [hkpos, hrk1] at hne
      exact ⟨hhead_new, by simpa using hlast_new,
        noDoubleUnder_append hnd (encodeAt_no_double_under raw f hok k hklt) hcross⟩
  obtain ⟨hh, hl, hnd⟩ := hseg raw.length (Nat.le_refl _)
  refine ⟨hh, ?_, hnd⟩
  intro hlast5f
  have ⟨hpos, hr, hne⟩ := hl hlast5f
  have hlt : raw.length - 1 < raw.length := by omega
  unfold needsEscape at hne
  rw [List.getElem?_eq_getElem hlt] at hr
  injection hr with hr'
  simp only [List.getElem?_eq_getElem hlt, hr', isEscapedChar] at hne
  have hend : raw.length - 1 + 1 = raw.length := by omega
  simp [hend] at hne

private theorem findSepAux_none_of_no_double (xs : List Nat) (limit : Nat)
    (hlim : limit ≤ xs.length) (hnd : NoDoubleUnder (xs.take limit)) :
    ∀ fuel i, i + fuel = limit → findSepAux xs limit fuel i = none := by
  intro fuel
  induction fuel with
  | zero => intro i _; rfl
  | succ fuel ih =>
    intro i hsum
    unfold findSepAux
    by_cases hlt : i + 1 < limit
    · have hlt' : i + 1 < xs.length := by omega
      simp only [hlt, hlt', decide_true, Bool.and_self, ↓reduceIte]
      have hnot : ¬ (xs[i]? = some 0x5F ∧ xs[i + 1]? = some 0x5F) := by
        intro ⟨h1, h2⟩
        apply hnd i (by simp; omega)
        rw [List.getElem?_take_of_lt (by omega), List.getElem?_take_of_lt hlt]
        exact ⟨h1, h2⟩
      have hbf : (xs[i]? == some 0x5F && xs[i + 1]? == some 0x5F) = false := by
        cases h1 : xs[i]? == some 0x5F <;> cases h2 : xs[i + 1]? == some 0x5F <;> try rfl
        exfalso; exact hnot ⟨by simpa using h1, by simpa using h2⟩
      rw [hbf]; simp only [Bool.false_eq_true, ↓reduceIte]
      exact ih (i + 1) (by omega)
    · simp [hlt]

private theorem findSepAux_at (xs : List Nat) (limit p : Nat)
    (hp : p + 1 < limit) (hlim : limit ≤ xs.length)
    (hat : xs[p]? = some 0x5F ∧ xs[p + 1]? = some 0x5F)
    (hbefore : ∀ j, j < p → ¬ (xs[j]? = some 0x5F ∧ xs[j + 1]? = some 0x5F)) :
    ∀ fuel i, i ≤ p → i + fuel = limit → findSepAux xs limit fuel i = some p := by
  intro fuel
  induction fuel with
  | zero => intro i hle hsum; omega
  | succ fuel ih =>
    intro i hle hsum
    unfold findSepAux
    have hlt1 : i + 1 < limit := by omega
    have hlt2 : i + 1 < xs.length := by omega
    simp only [hlt1, hlt2, decide_true, Bool.and_self, ↓reduceIte]
    by_cases heq : i = p
    · subst heq; simp [hat.1, hat.2]
    · have hltp : i < p := by omega
      have hnot := hbefore i hltp
      have hbf : (xs[i]? == some 0x5F && xs[i + 1]? == some 0x5F) = false := by
        cases h1 : xs[i]? == some 0x5F <;> cases h2 : xs[i + 1]? == some 0x5F <;> try rfl
        exfalso; exact hnot ⟨by simpa using h1, by simpa using h2⟩
      rw [hbf]; simp only [Bool.false_eq_true, ↓reduceIte]
      exact ih (i + 1) (by omega) (by omega)

private theorem findSep_triple (a b c suf : List Nat)
    (ha : a.head? ≠ some 0x5F ∧ a.getLast? ≠ some 0x5F ∧ NoDoubleUnder a)
    (hb : b.head? ≠ some 0x5F ∧ b.getLast? ≠ some 0x5F ∧ NoDoubleUnder b)
    (hc : c.head? ≠ some 0x5F ∧ c.getLast? ≠ some 0x5F ∧ NoDoubleUnder c) :
    let full := a ++ [0x5F, 0x5F] ++ b ++ [0x5F, 0x5F] ++ c ++ suf
    let stemLen := a.length + 2 + b.length + 2 + c.length
    findSep full 0 stemLen = some a.length ∧
    findSep full (a.length + 2) stemLen = some (a.length + 2 + b.length) ∧
    findSep full (a.length + 2 + b.length + 2) stemLen = none := by
  intro full stemLen
  have hfull_eq : full = (a ++ [0x5F, 0x5F] ++ b ++ [0x5F, 0x5F] ++ c) ++ suf := by
    simp [full, List.append_assoc]
  have hstem_len : (a ++ [0x5F, 0x5F] ++ b ++ [0x5F, 0x5F] ++ c).length = stemLen := by
    simp [stemLen]; omega
  have hlim : stemLen ≤ full.length := by rw [hfull_eq, List.length_append, hstem_len]; omega
  have hget_left : ∀ j (hj : j < a.length), full[j]? = a[j]? := by
    intro j hj
    have : full = a ++ ([0x5F, 0x5F] ++ b ++ [0x5F, 0x5F] ++ c ++ suf) := by simp [full, List.append_assoc]
    rw [this, List.getElem?_append_left hj]
  have hget_sep1_0 : full[a.length]? = some 0x5F := by
    have : full = a ++ ([0x5F, 0x5F] ++ b ++ [0x5F, 0x5F] ++ c ++ suf) := by simp [full, List.append_assoc]
    rw [this, List.getElem?_append_right (Nat.le_refl _)]; simp
  have hget_sep1_1 : full[a.length + 1]? = some 0x5F := by
    have : full = a ++ ([0x5F, 0x5F] ++ b ++ [0x5F, 0x5F] ++ c ++ suf) := by simp [full, List.append_assoc]
    rw [this, List.getElem?_append_right (by omega), show a.length + 1 - a.length = 1 by omega]; simp
  have hget_b : ∀ j (hj : j < b.length), full[a.length + 2 + j]? = b[j]? := by
    intro j hj
    have : full = (a ++ [0x5F, 0x5F]) ++ (b ++ ([0x5F, 0x5F] ++ c ++ suf)) := by simp [full, List.append_assoc]
    rw [this, List.getElem?_append_right (by simp)]
    have hidx : a.length + 2 + j - (a ++ [0x5F, 0x5F]).length = j := by simp
    rw [hidx, List.getElem?_append_left hj]
  have hget_sep2_0 : full[a.length + 2 + b.length]? = some 0x5F := by
    have : full = (a ++ [0x5F, 0x5F] ++ b) ++ ([0x5F, 0x5F] ++ c ++ suf) := by simp [full, List.append_assoc]
    rw [this, List.getElem?_append_right (by simp; omega)]
    have hidx : a.length + 2 + b.length - (a ++ [0x5F, 0x5F] ++ b).length = 0 := by simp; omega
    rw [hidx]; simp
  have hget_sep2_1 : full[a.length + 2 + b.length + 1]? = some 0x5F := by
    have : full = (a ++ [0x5F, 0x5F] ++ b) ++ ([0x5F, 0x5F] ++ c ++ suf) := by simp [full, List.append_assoc]
    rw [this, List.getElem?_append_right (by simp; omega)]
    have hidx : a.length + 2 + b.length + 1 - (a ++ [0x5F, 0x5F] ++ b).length = 1 := by simp; omega
    rw [hidx]; simp
  have hget_c : ∀ j (hj : j < c.length), full[a.length + 2 + b.length + 2 + j]? = c[j]? := by
    intro j hj
    have : full = (a ++ [0x5F, 0x5F] ++ b ++ [0x5F, 0x5F]) ++ (c ++ suf) := by simp [full, List.append_assoc]
    rw [this, List.getElem?_append_right (by simp; omega)]
    have hidx : a.length + 2 + b.length + 2 + j - (a ++ [0x5F, 0x5F] ++ b ++ [0x5F, 0x5F]).length = j := by
      simp; omega
    rw [hidx, List.getElem?_append_left hj]
  refine ⟨?_, ?_, ?_⟩
  · unfold findSep
    apply findSepAux_at full stemLen a.length (by omega) hlim ⟨hget_sep1_0, hget_sep1_1⟩
    · intro j hj ⟨h1, h2⟩
      by_cases hj1 : j + 1 < a.length
      · rw [hget_left j hj] at h1
        rw [hget_left (j + 1) hj1] at h2
        exact ha.2.2 j hj1 ⟨h1, h2⟩
      · have hjeq : j = a.length - 1 := by omega
        rw [hget_left j hj, hjeq, ← List.getLast?_eq_getElem?] at h1
        exact ha.2.1 h1
    · omega
    · omega
  · unfold findSep
    have hp2 : a.length + 2 + b.length + 1 < stemLen := by omega
    have hbefore : ∀ k, a.length + 2 ≤ k → k < a.length + 2 + b.length →
        ¬ (full[k]? = some 0x5F ∧ full[k + 1]? = some 0x5F) := by
      intro k hk1 hk2 ⟨h1, h2⟩
      let j := k - (a.length + 2)
      have hjk : k = a.length + 2 + j := by omega
      have hjb : j < b.length := by omega
      by_cases hj1 : j + 1 < b.length
      · have hk1' : k + 1 = a.length + 2 + (j + 1) := by omega
        rw [hjk, hget_b j hjb] at h1
        rw [hk1', hget_b (j + 1) hj1] at h2
        exact hb.2.2 j hj1 ⟨h1, h2⟩
      · have hjeq : j = b.length - 1 := by omega
        rw [hjk, hget_b j hjb, hjeq, ← List.getLast?_eq_getElem?] at h1
        exact hb.2.1 h1
    have hgo : ∀ fuel i, a.length + 2 ≤ i → i ≤ a.length + 2 + b.length → i + fuel = stemLen →
        findSepAux full stemLen fuel i = some (a.length + 2 + b.length) := by
      intro fuel
      induction fuel with
      | zero => intro i _ hle hsum; omega
      | succ fuel ih =>
        intro i hi1 hi2 hsum
        unfold findSepAux
        have hlt1 : i + 1 < stemLen := by omega
        have hlt2 : i + 1 < full.length := by omega
        simp only [hlt1, hlt2, decide_true, Bool.and_self, ↓reduceIte]
        by_cases heq : i = a.length + 2 + b.length
        · subst heq; simp [hget_sep2_0, hget_sep2_1]
        · have hnot := hbefore i hi1 (by omega)
          have hbf : (full[i]? == some 0x5F && full[i + 1]? == some 0x5F) = false := by
            cases h1 : full[i]? == some 0x5F <;> cases h2 : full[i + 1]? == some 0x5F <;> try rfl
            exfalso; exact hnot ⟨by simpa using h1, by simpa using h2⟩
          rw [hbf]; simp only [Bool.false_eq_true, ↓reduceIte]
          exact ih (i + 1) (by omega) (by omega) (by omega)
    exact hgo (stemLen - (a.length + 2)) (a.length + 2) (Nat.le_refl _) (by omega) (by omega)
  · unfold findSep
    have hgo : ∀ fuel i, a.length + 2 + b.length + 2 ≤ i → i + fuel = stemLen →
        findSepAux full stemLen fuel i = none := by
      intro fuel
      induction fuel with
      | zero => intro i _ _; rfl
      | succ fuel ih =>
        intro i hi hsum
        unfold findSepAux
        by_cases hlt : i + 1 < stemLen
        · have hlt2 : i + 1 < full.length := by omega
          simp only [hlt, hlt2, decide_true, Bool.and_self, ↓reduceIte]
          let j := i - (a.length + 2 + b.length + 2)
          have hij : i = a.length + 2 + b.length + 2 + j := by omega
          have hij1 : i + 1 = a.length + 2 + b.length + 2 + (j + 1) := by omega
          have hnot : ¬ (full[i]? = some 0x5F ∧ full[i + 1]? = some 0x5F) := by
            intro ⟨h1, h2⟩
            rw [hij, hget_c j (by omega)] at h1
            rw [hij1, hget_c (j + 1) (by omega)] at h2
            exact hc.2.2 j (by omega) ⟨h1, h2⟩
          have hbf : (full[i]? == some 0x5F && full[i + 1]? == some 0x5F) = false := by
            cases h1 : full[i]? == some 0x5F <;> cases h2 : full[i + 1]? == some 0x5F <;> try rfl
            exfalso; exact hnot ⟨by simpa using h1, by simpa using h2⟩
          rw [hbf]; simp only [Bool.false_eq_true, ↓reduceIte]
          exact ih (i + 1) (by omega) (by omega)
        · simp [hlt]
    exact hgo (stemLen - (a.length + 2 + b.length + 2)) (a.length + 2 + b.length + 2) (Nat.le_refl _) (by omega)

/-! ## Headline laws of #1757 -/

/-- The triple of a written relationship name is the triple written. -/
theorem name_round_trip (k s d : List Nat) (hk : BytesOk k) (hs : BytesOk s) (hd : BytesOk d)
    (hkne : k ≠ []) (hsne : s ≠ []) (hdne : d ≠ []) :
    ∃ n, linkName k s d = some n ∧ names n = some (k, s, d) := by
  have hke : k.isEmpty = false := by cases k <;> simp at hkne ⊢
  have hse : s.isEmpty = false := by cases s <;> simp at hsne ⊢
  have hde : d.isEmpty = false := by cases d <;> simp at hdne ⊢
  let ek := encodePart k true
  let es := encodePart s false
  let ed := encodePart d false
  let n := ek ++ [0x5F, 0x5F] ++ es ++ [0x5F, 0x5F] ++ ed ++ jsonSuffix
  refine ⟨n, ?_, ?_⟩
  · simp [linkName, hke, hse, hde, n, ek, es, ed]
  · have hlen5 : ¬ n.length < 5 := by simp [n, jsonSuffix]; omega
    have hstem : n.length - 5 = ek.length + 2 + es.length + 2 + ed.length := by
      simp [n, jsonSuffix]; omega
    have hdrop : n.drop (n.length - 5) = jsonSuffix := by
      have hn : n = (ek ++ [0x5F, 0x5F] ++ es ++ [0x5F, 0x5F] ++ ed) ++ jsonSuffix := by
        simp [n, List.append_assoc]
      have hlen : (ek ++ [0x5F, 0x5F] ++ es ++ [0x5F, 0x5F] ++ ed).length = n.length - 5 := by
        simp [n, jsonSuffix]; omega
      rw [hn, ← hlen, List.drop_left]
    have hascii : n.all (fun b => decide (b < 0x80)) = true := by
      rw [List.all_eq_true]
      intro b hb
      simp only [n, List.mem_append, List.mem_cons, List.not_mem_nil, or_false, jsonSuffix] at hb
      simp only [decide_eq_true_eq]
      rcases hb with (((((h | h) | h) | h) | h) | h)
      · exact encodePart_ascii k true hk b h
      · rcases h with rfl | rfl <;> omega
      · exact encodePart_ascii s false hs b h
      · rcases h with rfl | rfl <;> omega
      · exact encodePart_ascii d false hd b h
      · rcases h with rfl | rfl | rfl | rfl | rfl <;> omega
    have ⟨hf1, hf2, hf3⟩ := findSep_triple ek es ed jsonSuffix
      (encodePart_no_edge_and_no_double k true hk)
      (encodePart_no_edge_and_no_double s false hs)
      (encodePart_no_edge_and_no_double d false hd)
    have ht1 : n.take ek.length = ek := by
      have hn : n = ek ++ ([0x5F, 0x5F] ++ es ++ [0x5F, 0x5F] ++ ed ++ jsonSuffix) := by
        simp [n, List.append_assoc]
      rw [hn, List.take_left]
    have ht2 : (n.drop (ek.length + 2)).take (ek.length + 2 + es.length - (ek.length + 2)) = es := by
      have hn : n = (ek ++ [0x5F, 0x5F]) ++ (es ++ ([0x5F, 0x5F] ++ ed ++ jsonSuffix)) := by
        simp [n, List.append_assoc]
      have hlen : (ek ++ [0x5F, 0x5F]).length = ek.length + 2 := by simp
      rw [show ek.length + 2 + es.length - (ek.length + 2) = es.length by omega,
        hn, ← hlen, List.drop_left, List.take_left]
    have ht3 : (n.drop (ek.length + 2 + es.length + 2)).take
        (n.length - 5 - (ek.length + 2 + es.length + 2)) = ed := by
      have hn : n = (ek ++ [0x5F, 0x5F] ++ es ++ [0x5F, 0x5F]) ++ (ed ++ jsonSuffix) := by
        simp [n, List.append_assoc]
      have hlen : (ek ++ [0x5F, 0x5F] ++ es ++ [0x5F, 0x5F]).length = ek.length + 2 + es.length + 2 := by
        simp; omega
      rw [show n.length - 5 - (ek.length + 2 + es.length + 2) = ed.length by omega,
        hn, ← hlen, List.drop_left, List.take_left]
    unfold names
    simp only [hlen5, hdrop, bne_self_eq_false, hascii, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
    rw [hstem, hf1]; dsimp only
    rw [hf2]; dsimp only
    rw [hf3]; dsimp only
    rw [← hstem, ht1, ht2, ht3,
      decodePart_encodePart k true hk,
      decodePart_encodePart s false hs,
      decodePart_encodePart d false hd]
    simp [linkName, hke, hse, hde, n, ek, es, ed]

/-- A name is read only if it is the written canonical form of its triple. -/
theorem name_is_canonical (n k s d : List Nat) (h : names n = some (k, s, d)) :
    linkName k s d = some n := by
  unfold names at h
  split at h; · cases h
  split at h; · cases h
  split at h; · cases h
  dsimp only at h
  cases h1 : findSep n 0 (n.length - 5) with
  | none => rw [h1] at h; cases h
  | some p1 =>
    rw [h1] at h; dsimp only at h
    cases h2 : findSep n (p1 + 2) (n.length - 5) with
    | none => rw [h2] at h; cases h
    | some p2 =>
      rw [h2] at h; dsimp only at h
      cases h3 : findSep n (p2 + 2) (n.length - 5) with
      | some _ => rw [h3] at h; cases h
      | none =>
        rw [h3] at h; dsimp only at h
        cases hk : decodePart (n.take p1) with
        | none => rw [hk] at h; cases h
        | some k' =>
          cases hs : decodePart ((n.drop (p1 + 2)).take (p2 - (p1 + 2))) with
          | none => rw [hk, hs] at h; cases h
          | some s' =>
            cases hd : decodePart ((n.drop (p2 + 2)).take (n.length - 5 - (p2 + 2))) with
            | none => rw [hk, hs, hd] at h; cases h
            | some d' =>
              rw [hk, hs, hd] at h; dsimp only at h
              cases hl : linkName k' s' d' with
              | none => rw [hl] at h; cases h
              | some canon =>
                rw [hl] at h; dsimp only at h
                split at h
                · rename_i heq
                  simp only [Option.some.injEq, Prod.mk.injEq] at h
                  rcases h with ⟨rfl, rfl, rfl⟩
                  simp only [beq_iff_eq] at heq
                  rw [hl, heq]
                · cases h

/-- Decode one ASCII-folded hex digit (`0-9`, `a-f`). -/
def hexValFolded (b : Nat) : Option Nat :=
  if 0x30 ≤ b && b ≤ 0x39 then some (b - 0x30)
  else if 0x61 ≤ b && b ≤ 0x66 then some (b - 0x61 + 10)
  else none

/-- Decode an ASCII-folded encoded part back into the ASCII-folded original bytes. -/
def decodeFolded : List Nat → Option (List Nat)
  | [] => some []
  | b :: rest =>
    if b == 0x25 then
      match rest with
      | h :: l :: tail =>
        match hexValFolded h, hexValFolded l, decodeFolded tail with
        | some hv, some lv, some dt => some (foldByte (hv * 16 + lv) :: dt)
        | _, _, _ => none
      | _ => none
    else
      match decodeFolded rest with
      | some dt => some (b :: dt)
      | none => none

private theorem hexValFolded_fold_hexUpper (n : Nat) (hn : n < 16) :
    hexValFolded (foldByte (hexUpper n)) = some n := by
  match n with
  | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 => decide
  | n + 16 => omega

private theorem foldByte_eq_25_iff (b : Nat) : foldByte b = 0x25 ↔ b = 0x25 := by
  unfold foldByte
  by_cases h : 0x41 ≤ b ∧ b ≤ 0x5A <;> simp [h] <;> omega

private theorem foldByte_eq_5F_iff (b : Nat) : foldByte b = 0x5F ↔ b = 0x5F := by
  unfold foldByte
  by_cases h : 0x41 ≤ b ∧ b ≤ 0x5A <;> simp [h] <;> omega

private theorem decodeFolded_cons_ne (b : Nat) (rest : List Nat) (h : b ≠ 0x25) :
    decodeFolded (b :: rest) =
      match decodeFolded rest with
      | some dt => some (b :: dt)
      | none => none := by
  conv => lhs; unfold decodeFolded
  simp [h]

/-- Decoding an ASCII-folded encoded part recovers the ASCII-folded original bytes. -/
theorem decodeFolded_fold_encodePart (raw : List Nat) (f : Bool) (hok : BytesOk raw) :
    decodeFolded (foldAscii (encodePart raw f)) = some (foldAscii raw) := by
  have hrec : ∀ (xs : List Nat) (ys : List Nat),
      (∀ i ∈ xs, i < raw.length) →
      decodeFolded (foldAscii (xs.flatMap (encodeAt raw f)) ++ ys) =
        match decodeFolded ys with
        | some dt => some ((xs.map (fun i => foldByte (raw.getD i 0))) ++ dt)
        | none => none := by
    intro xs
    induction xs with
    | nil =>
      intro ys _
      simp only [foldAscii, List.flatMap_nil, List.map_nil, List.nil_append]
      cases decodeFolded ys <;> rfl
    | cons x xs ih =>
      intro ys hxs
      have hx : x < raw.length := hxs x (by simp)
      have hb256 : raw[x] < 256 := hok raw[x] (List.getElem_mem hx)
      have hsplit : foldAscii ((x :: xs).flatMap (encodeAt raw f)) ++ ys =
          foldAscii (encodeAt raw f x) ++ (foldAscii (xs.flatMap (encodeAt raw f)) ++ ys) := by
        simp [foldAscii, List.map_append, List.append_assoc]
      rw [hsplit]
      have hstep : ∀ tail, decodeFolded (foldAscii (encodeAt raw f x) ++ tail) =
          match decodeFolded tail with
          | some dt => some (foldByte raw[x] :: dt)
          | none => none := by
        intro tail
        unfold encodeAt
        simp only [List.getElem?_eq_getElem hx]
        split
        · simp only [foldAscii, List.map_cons, List.map_nil, List.cons_append, List.nil_append, decodeFolded]
          have h25 : foldByte 0x25 = 0x25 := by decide
          simp only [h25, beq_self_eq_true, ↓reduceIte,
            hexValFolded_fold_hexUpper (raw[x] / 16) (by omega),
            hexValFolded_fold_hexUpper (raw[x] % 16) (by omega)]
          have hmul : raw[x] / 16 * 16 + raw[x] % 16 = raw[x] := by omega
          cases decodeFolded tail <;> simp [hmul]
        · rename_i hne
          have hne25 : raw[x] ≠ 0x25 := by
            intro heq; unfold needsEscape at hne
            simp [List.getElem?_eq_getElem hx, heq, isEscapedChar] at hne
          have hfne25 : foldByte raw[x] ≠ 0x25 := mt (foldByte_eq_25_iff _).mp hne25
          simp only [foldAscii, List.map_cons, List.map_nil, List.cons_append, List.nil_append]
          exact decodeFolded_cons_ne (foldByte raw[x]) tail hfne25
      rw [hstep, ih ys (fun i hi => hxs i (List.mem_cons_of_mem _ hi))]
      cases decodeFolded ys with
      | none => rfl
      | some dt => simp [List.getD_eq_getElem?_getD, hx]
  have h0 := hrec (List.range raw.length) [] (fun i hi => by simp at hi; exact hi)
  simp only [List.append_nil, decodeFolded] at h0
  rw [show foldAscii (encodePart raw f) = foldAscii ((List.range raw.length).flatMap (encodeAt raw f)) from rfl, h0]
  congr 1
  apply List.ext_getElem
  · simp [foldAscii]
  · intro j hj1 hj2
    simp [foldAscii, List.getD_eq_getElem?_getD, show j < raw.length by simp [foldAscii] at hj2; exact hj2]

private theorem foldAscii_no_edge_no_double (xs : List Nat)
    (h : xs.head? ≠ some 0x5F ∧ xs.getLast? ≠ some 0x5F ∧ NoDoubleUnder xs) :
    (foldAscii xs).head? ≠ some 0x5F ∧ (foldAscii xs).getLast? ≠ some 0x5F ∧
    NoDoubleUnder (foldAscii xs) := by
  refine ⟨?_, ?_, ?_⟩
  · intro hh
    cases xs with
    | nil => simp [foldAscii] at hh
    | cons a as =>
      simp only [foldAscii, List.map_cons, List.head?_cons, Option.some.injEq] at hh
      exact h.1 (by simp [(foldByte_eq_5F_iff a).mp hh])
  · intro hl
    rw [foldAscii, List.getLast?_map] at hl
    cases hgl : xs.getLast? with
    | none => rw [hgl] at hl; cases hl
    | some b =>
      rw [hgl, Option.map_some, Option.some.injEq] at hl
      exact h.2.1 (by rw [hgl, (foldByte_eq_5F_iff b).mp hl])
  · intro i hi ⟨h1, h2⟩
    simp only [foldAscii, List.length_map] at hi
    rw [foldAscii, List.getElem?_map, List.getElem?_eq_getElem (by omega)] at h1
    rw [foldAscii, List.getElem?_map, List.getElem?_eq_getElem hi] at h2
    simp only [Option.map_some, Option.some.injEq] at h1 h2
    exact h.2.2 i hi ⟨by rw [List.getElem?_eq_getElem (by omega), (foldByte_eq_5F_iff _).mp h1],
                      by rw [List.getElem?_eq_getElem hi, (foldByte_eq_5F_iff _).mp h2]⟩

/-- Two canonical relationship names that are equal with ASCII case folded
are of two triples that are equal with ASCII case folded. -/
theorem names_distinct_folded (n1 n2 k1 s1 d1 k2 s2 d2 : List Nat)
    (hk1 : BytesOk k1) (hs1 : BytesOk s1) (hd1 : BytesOk d1)
    (hk2 : BytesOk k2) (hs2 : BytesOk s2) (hd2 : BytesOk d2)
    (h1 : names n1 = some (k1, s1, d1)) (h2 : names n2 = some (k2, s2, d2))
    (hfold : foldAscii n1 = foldAscii n2) :
    foldAscii k1 = foldAscii k2 ∧ foldAscii s1 = foldAscii s2 ∧ foldAscii d1 = foldAscii d2 := by
  have hc1 := name_is_canonical n1 k1 s1 d1 h1
  have hc2 := name_is_canonical n2 k2 s2 d2 h2
  unfold linkName at hc1 hc2
  split at hc1; · cases hc1
  split at hc2; · cases hc2
  simp only [Option.some.injEq] at hc1 hc2
  let a1 := foldAscii (encodePart k1 true)
  let b1 := foldAscii (encodePart s1 false)
  let c1 := foldAscii (encodePart d1 false)
  let a2 := foldAscii (encodePart k2 true)
  let b2 := foldAscii (encodePart s2 false)
  let c2 := foldAscii (encodePart d2 false)
  have h5f : foldByte 0x5F = 0x5F := by decide
  have hf1 : foldAscii n1 = a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F] ++ c1 ++ foldAscii jsonSuffix := by
    rw [← hc1]; simp [foldAscii, a1, b1, c1, List.map_append, h5f, List.append_assoc]
  have hf2 : foldAscii n2 = a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F] ++ c2 ++ foldAscii jsonSuffix := by
    rw [← hc2]; simp [foldAscii, a2, b2, c2, List.map_append, h5f, List.append_assoc]
  have hlenEq : (foldAscii n1).length = (foldAscii n2).length := congrArg List.length hfold
  have hjs : (foldAscii jsonSuffix).length = 5 := by decide
  have hstem1 : a1.length + 2 + b1.length + 2 + c1.length = (foldAscii n1).length - 5 := by
    rw [hf1]; simp [hjs]; omega
  have hstem2 : a2.length + 2 + b2.length + 2 + c2.length = (foldAscii n2).length - 5 := by
    rw [hf2]; simp [hjs]; omega
  have hsep1 := findSep_triple a1 b1 c1 (foldAscii jsonSuffix)
    (foldAscii_no_edge_no_double _ (encodePart_no_edge_and_no_double k1 true hk1))
    (foldAscii_no_edge_no_double _ (encodePart_no_edge_and_no_double s1 false hs1))
    (foldAscii_no_edge_no_double _ (encodePart_no_edge_and_no_double d1 false hd1))
  have hsep2 := findSep_triple a2 b2 c2 (foldAscii jsonSuffix)
    (foldAscii_no_edge_no_double _ (encodePart_no_edge_and_no_double k2 true hk2))
    (foldAscii_no_edge_no_double _ (encodePart_no_edge_and_no_double s2 false hs2))
    (foldAscii_no_edge_no_double _ (encodePart_no_edge_and_no_double d2 false hd2))
  have haLen : a1.length = a2.length := by
    have p1 := hsep1.1; have p2 := hsep2.1
    rw [← hf1, hstem1] at p1; rw [← hf2, hstem2] at p2
    rw [hfold] at p1; rw [p1] at p2; exact Option.some.inj p2
  have hbLen : b1.length = b2.length := by
    have p1 := hsep1.2.1; have p2 := hsep2.2.1
    rw [← hf1, hstem1] at p1; rw [← hf2, hstem2] at p2
    rw [hfold, haLen] at p1; rw [p1] at p2
    have := Option.some.inj p2; omega
  have hcLen : c1.length = c2.length := by omega
  have haEq : a1 = a2 := by
    have h := congrArg (List.take a1.length) hfold
    rw [hf1, hf2] at h
    have r1 : (a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F] ++ c1 ++ foldAscii jsonSuffix).take a1.length = a1 := by
      simp [List.append_assoc]
    have r2 : (a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F] ++ c2 ++ foldAscii jsonSuffix).take a1.length = a2 := by
      rw [haLen]; simp [List.append_assoc]
    rw [r1, r2] at h; exact h
  have hbEq : b1 = b2 := by
    have h := congrArg (fun l => (l.drop (a1.length + 2)).take b1.length) hfold
    rw [hf1, hf2] at h
    have r1 : ((a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F] ++ c1 ++ foldAscii jsonSuffix).drop
        (a1.length + 2)).take b1.length = b1 := by
      have h1' : a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F] ++ c1 ++ foldAscii jsonSuffix =
          (a1 ++ [0x5F, 0x5F]) ++ (b1 ++ ([0x5F, 0x5F] ++ c1 ++ foldAscii jsonSuffix)) := by
        simp [List.append_assoc]
      have hl1 : (a1 ++ [0x5F, 0x5F]).length = a1.length + 2 := by simp
      rw [h1', ← hl1, List.drop_left, List.take_left]
    have r2 : ((a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F] ++ c2 ++ foldAscii jsonSuffix).drop
        (a1.length + 2)).take b1.length = b2 := by
      have h2' : a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F] ++ c2 ++ foldAscii jsonSuffix =
          (a2 ++ [0x5F, 0x5F]) ++ (b2 ++ ([0x5F, 0x5F] ++ c2 ++ foldAscii jsonSuffix)) := by
        simp [List.append_assoc]
      have hl2 : (a2 ++ [0x5F, 0x5F]).length = a1.length + 2 := by simp [haLen]
      rw [h2', ← hl2, List.drop_left, hbLen, List.take_left]
    rw [r1, r2] at h; exact h
  have hcEq : c1 = c2 := by
    have h := congrArg (fun l => (l.drop (a1.length + 2 + b1.length + 2)).take c1.length) hfold
    rw [hf1, hf2] at h
    have r1 : ((a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F] ++ c1 ++ foldAscii jsonSuffix).drop
        (a1.length + 2 + b1.length + 2)).take c1.length = c1 := by
      have h1' : a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F] ++ c1 ++ foldAscii jsonSuffix =
          (a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F]) ++ (c1 ++ foldAscii jsonSuffix) := by
        simp [List.append_assoc]
      have hl1 : (a1 ++ [0x5F, 0x5F] ++ b1 ++ [0x5F, 0x5F]).length = a1.length + 2 + b1.length + 2 := by
        simp; omega
      rw [h1', ← hl1, List.drop_left, List.take_left]
    have r2 : ((a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F] ++ c2 ++ foldAscii jsonSuffix).drop
        (a1.length + 2 + b1.length + 2)).take c1.length = c2 := by
      have h2' : a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F] ++ c2 ++ foldAscii jsonSuffix =
          (a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F]) ++ (c2 ++ foldAscii jsonSuffix) := by
        simp [List.append_assoc]
      have hl2 : (a2 ++ [0x5F, 0x5F] ++ b2 ++ [0x5F, 0x5F]).length = a1.length + 2 + b1.length + 2 := by
        simp [haLen, hbLen]; omega
      rw [h2', ← hl2, List.drop_left, hcLen, List.take_left]
    rw [r1, r2] at h; exact h
  refine ⟨?_, ?_, ?_⟩
  · have dk := congrArg decodeFolded haEq
    rw [decodeFolded_fold_encodePart k1 true hk1, decodeFolded_fold_encodePart k2 true hk2] at dk
    exact Option.some.inj dk
  · have ds := congrArg decodeFolded hbEq
    rw [decodeFolded_fold_encodePart s1 false hs1, decodeFolded_fold_encodePart s2 false hs2] at ds
    exact Option.some.inj ds
  · have dd := congrArg decodeFolded hcEq
    rw [decodeFolded_fold_encodePart d1 false hd1, decodeFolded_fold_encodePart d2 false hd2] at dd
    exact Option.some.inj dd

/-- A file whose content disagrees with its path-derived ID is invalid and claims neither ID. -/
theorem misnamed_is_invalid (pathId contentId : List Nat) (pathHasId isHolder : Bool)
    (hne : pathId ≠ contentId) :
    validRecord pathHasId (agrees pathId contentId) isHolder = false := by
  simp [validRecord, agrees, hne]

/-- A file with a path ID, agreeing content, and lowest path holder is valid. -/
theorem valid_record_iff (pathHasId contentAgrees isHolder : Bool) :
    validRecord pathHasId contentAgrees isHolder = true ↔
      pathHasId = true ∧ contentAgrees = true ∧ isHolder = true := by
  cases pathHasId <;> cases contentAgrees <;> cases isHolder <;> decide

private theorem bytesLt_irrefl (a : List Nat) : bytesLt a a = false := by
  induction a with
  | nil => rfl
  | cons x xs ih => simp [bytesLt, ih]

private theorem bytesLt_trans : ∀ a b c, bytesLt a b = true → bytesLt b c = true → bytesLt a c = true
  | [], [], _, h, _ => by simp [bytesLt] at h
  | [], _ :: _, [], _, h => by simp [bytesLt] at h
  | [], _ :: _, _ :: _, _, _ => rfl
  | _ :: _, [], _, h, _ => by simp [bytesLt] at h
  | _ :: _, _ :: _, [], _, h => by simp [bytesLt] at h
  | x :: xs, y :: ys, z :: zs, h1, h2 => by
    simp only [bytesLt] at h1 h2 ⊢
    by_cases hxy : x = y
    · subst hxy
      simp only [bne_self_eq_false, Bool.false_eq_true, ↓reduceIte] at h1
      by_cases hyz : x = z
      · subst hyz; simp only [bne_self_eq_false, Bool.false_eq_true, ↓reduceIte] at h2 ⊢
        exact bytesLt_trans xs ys zs h1 h2
      · simp only [bne_iff_ne, ne_eq, hyz, not_false_eq_true, ↓reduceIte, decide_eq_true_eq] at h2 ⊢
        exact h2
    · simp only [bne_iff_ne, ne_eq, hxy, not_false_eq_true, ↓reduceIte, decide_eq_true_eq] at h1
      by_cases hyz : y = z
      · subst hyz; simp [hxy, h1]
      · simp only [bne_iff_ne, ne_eq, hyz, not_false_eq_true, ↓reduceIte, decide_eq_true_eq] at h2
        have hxz : x ≠ z := by omega
        simp [hxz]; omega

/-- `holderLoop` returns an index in bounds whose path is lexicographically minimum. -/
theorem holderLoop_spec (paths : List (List Nat)) :
    ∀ n best i, paths.length - i = n → best < paths.length → i ≤ paths.length →
      (∀ j, j < i → bytesLt (paths.getD j []) (paths.getD best []) = false) →
      holderLoop paths best i < paths.length ∧
      ∀ j, j < paths.length → bytesLt (paths.getD j []) (paths.getD (holderLoop paths best i) []) = false := by
  intro n
  induction n with
  | zero =>
    intro best i hn hbest hi hmin
    have hieq : i = paths.length := by omega
    rw [holderLoop]
    simp only [hieq, Nat.lt_irrefl, ↓reduceDIte]
    exact ⟨hbest, fun j hj => hmin j (by omega)⟩
  | succ n ih =>
    intro best i hn hbest hi hmin
    have hilt : i < paths.length := by omega
    rw [holderLoop]
    simp only [hilt, ↓reduceDIte]
    by_cases hcmp : bytesLt paths[i] (paths.getD best []) = true
    · simp only [hcmp, ↓reduceIte]
      apply ih i (i + 1) (by omega) hilt (by omega)
      intro j hj
      have hget_i : paths.getD i [] = paths[i] := by
        rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hilt]; rfl
      rw [hget_i]
      by_cases hjeq : j = i
      · subst hjeq
        rw [hget_i]
        exact bytesLt_irrefl _
      · cases hlt : bytesLt (paths.getD j []) paths[i] with
        | false => rfl
        | true =>
          exfalso
          have htr := bytesLt_trans _ _ _ hlt hcmp
          rw [hmin j (by omega)] at htr
          cases htr
    · have hcmpF : bytesLt paths[i] (paths.getD best []) = false := by simpa using hcmp
      simp only [hcmpF, Bool.false_eq_true, ↓reduceIte]
      apply ih best (i + 1) (by omega) hbest (by omega)
      intro j hj
      by_cases hjeq : j = i
      · subst hjeq
        rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hilt, Option.getD_some]
        exact hcmpF
      · exact hmin j (by omega)

/-- Among paths claiming one ID, the lexicographically lowest path holds it,
independent of parse status. -/
theorem holder_by_path (paths : List (List Nat)) (hne : paths ≠ []) :
    ∃ r, holder paths = some r ∧ r < paths.length ∧
      ∀ j, j < paths.length → bytesLt (paths.getD j []) (paths.getD r []) = false := by
  have hlen : 0 < paths.length := by cases paths with | nil => exact absurd rfl hne | cons _ _ => simp
  have hemp : paths.isEmpty = false := by cases paths <;> simp at hne ⊢
  have h0 : ∀ j, j < 1 → bytesLt (paths.getD j []) (paths.getD 0 []) = false := by
    intro j hj
    have hj0 : j = 0 := by omega
    subst hj0
    exact bytesLt_irrefl _
  have ⟨hrlt, hrmin⟩ := holderLoop_spec paths (paths.length - 1) 0 1 rfl hlen (by omega) h0
  exact ⟨holderLoop paths 0 1, by simp [holder, hemp], hrlt, hrmin⟩

/-- Two distinct IDs that are equal with ASCII case folded are a case defect. -/
theorem case_is_a_defect (ids : List (List Nat)) :
    hasCaseDefect ids = true ↔
      ∃ i j, i < j ∧ j < ids.length ∧
        ids.getD i [] ≠ ids.getD j [] ∧
        foldAscii (ids.getD i []) = foldAscii (ids.getD j []) := by
  unfold hasCaseDefect
  simp only [List.any_eq_true, List.mem_range, Bool.and_eq_true, decide_eq_true_eq]
  constructor
  · rintro ⟨i, _, j, hj, ⟨hij, hne⟩, hfold⟩
    exact ⟨i, j, hij, hj, hne, hfold⟩
  · rintro ⟨i, j, hij, hj, hne, hfold⟩
    exact ⟨i, by omega, j, hj, ⟨hij, hne⟩, hfold⟩

end Calculus.Records
