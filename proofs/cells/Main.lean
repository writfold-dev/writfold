import Cells

/-!
# `cells-calc`: Native Lean 4 Differential Oracle CLI (#1923)

Evaluates `Cells.Cut`, `Cells.Row`, and `Cells.Sticky` over integer inputs on
stdout so Rust `crates/writfold-cells/tests/lean_differential.rs` locks the
shipped Rust kernel 1:1 against the proved pure-integer Lean 4 specification.
-/

open Cells.Cut Cells.Row Cells.Sticky

private def parseNat (s : String) : Nat :=
  s.toNat?.getD 0

private def parseNats (csv : String) : List Nat :=
  if csv.isEmpty || csv == "-" then []
  else (csv.splitOn ",").map parseNat

private def parseKind (s : String) : Cells.Row.Kind :=
  match s with
  | "G" => .grows
  | "Y" => .yields
  | _ => .fixed

private def parseBool (s : String) : Bool :=
  s == "1" || s == "true"

private def parsePart (tok : String) : Cells.Row.Part :=
  match tok.splitOn ":" with
  | [w, l, r, g, k, rk, st] =>
    { want := parseNat w, least := parseNat l, reserve := parseNat r,
      gap := parseNat g, kind := parseKind k, rank := parseNat rk,
      stays := parseBool st }
  | _ =>
    { want := 0, least := 0, reserve := 0, gap := 0, kind := .fixed, rank := 0, stays := false }

private def parseParts (csv : String) : List Cells.Row.Part :=
  if csv.isEmpty || csv == "-" then []
  else (csv.splitOn ";").map parsePart

private def parseSpan (tok : String) : Cells.Sticky.Span :=
  match tok.splitOn ":" with
  | [s, e] => { start := parseNat s, «end» := parseNat e }
  | _ => { start := 0, «end» := 0 }

private def parseSpans (csv : String) : List Cells.Sticky.Span :=
  if csv.isEmpty || csv == "-" then []
  else (csv.splitOn ";").map parseSpan

private def formatRowSpans (spans : List (Option Cells.Row.Span)) : String :=
  if spans.isEmpty then "-"
  else String.intercalate ";" <| spans.map fun
    | none => "_"
    | some sp => s!"{sp.start}:{sp.width}"

private def formatOptNat : Option Nat → String
  | none => "_"
  | some n => toString n

private def evalCmd (args : List String) : String :=
  match args with
  | ["ping"] => "ok"
  | ["cut", widthsCsv, roomS, markS, endS] =>
    let ws := parseNats widthsCsv
    let e := if endS == "F" then Cells.Cut.End.front else Cells.Cut.End.back
    let k := Cells.Cut.keep ws (parseNat roomS) (parseNat markS) e
    s!"{k.count},{if k.marked then 1 else 0}"
  | ["row", widthS, partsCsv] =>
    let ps := parseParts partsCsv
    formatRowSpans (Cells.Row.place (parseNat widthS) ps)
  | ["sticky", spansCsv, topS, vpS] =>
    let sp := parseSpans spansCsv
    let top := parseNat topS
    let vp := parseNat vpS
    let l := Cells.Sticky.resolve sp top vp
    let p := Cells.Sticky.prevPrompt sp top
    let n := Cells.Sticky.nextPrompt sp top
    s!"{formatOptNat l.pinned},{l.stickyRows},{l.bodyStart},{l.bodyRows},{l.scrolledPast},{formatOptNat p},{formatOptNat n}"
  | _ => "err"

partial def runBatch (stdin : IO.FS.Stream) : IO Unit := do
  let line ← stdin.getLine
  if line.isEmpty then
    return ()
  let trimmed := line.trimAscii.toString
  if !trimmed.isEmpty then
    let parts := trimmed.splitOn " "
    IO.println (evalCmd parts)
  runBatch stdin

def main (args : List String) : IO Unit := do
  match args with
  | ["batch"] =>
    let stdin ← IO.getStdin
    runBatch stdin
  | _ =>
    IO.println (evalCmd args)
