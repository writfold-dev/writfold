----------------------------- MODULE HarnessList -----------------------------
EXTENDS Integers, Sequences, FiniteSets

(***************************************************************************
The list under a word that is being typed, with three threads at work
(the RFC beside this file; the pure part is Words.lean, `enter`).

What is modelled. One word. The input thread owns its letters and the
list's state: open or closed by Esc, the row a key moved to, a pick that
waits. The names thread finds candidates one at a time, in any order, and
publishes the rows for the letters it last heard of, again whenever it
has found more. The loop paints the rows it has with the focus. A turn of
the agent ends at any moment.

Letters. `ver` counts the keys typed into the word; `Hits[ver]` are the
candidates that match its letters then. A smaller number is a better
row, so a candidate found late can come to stand first.

Enter. It takes a row only from the rows for the letters as they are.
With none there yet it waits, and no key is read until they come or the
wait is given up. It takes the row a key moved to; with no such key, the
row the frame for these letters had in focus; with no such frame, the
first row.

Mutants (the constant `Mutant`): TakesFirst (Enter takes the first row
of the newest rows), StaleRows (rows for other letters will do),
FocusByNumber (the focus is a row's number, not the row), RowsReopen
(rows that arrive open a list Esc closed), KeysDuringWait (keys are read
while a pick waits), TurnClosesList (a turn's end closes the list).

Trusted: what the loop paints is what it was given; a key is one step.
Not modelled: several words, a backspace, the bound of 200 rows (the
order is Words.lean's), the draft's text (a pick's edit is Words.lean's).
***************************************************************************)
CONSTANTS Mutant, MaxVer

Cands == 1..3
\* The candidates that match the letters after so many keys.
Hits == <<{1, 2, 3}, {2, 3}, {3}>>
HitsAt(v) == Hits[v + 1]
NoRows == [ver |-> -1, ids |-> <<>>]
NoFrame == [ver |-> -1, focus |-> 0]

VARIABLES
  ver,       \* keys typed into the word
  open,      \* the list is open
  shut,      \* Esc closed it, and nothing was typed into the word since
  moved,     \* the row a key moved to, 0 for none (FocusByNumber: its number)
  waiting,   \* Enter waits for rows
  known,     \* the candidates the scan has found
  asked,     \* the letters the names thread last heard of
  rows,      \* the rows it published, and for which letters
  painted,   \* the last frame: the letters its rows were for, and its focus
  turn,      \* the agent's turn
  movedId,   \* ghost: the row the operator moved to
  shownFor,  \* ghost: the letters of the last frame drawn for the letters as they were
  lastShown, \* ghost: the row that frame had in focus, 0 for none
  typedInWait, \* ghost: a key was read while a pick waited
  took,      \* the row Enter took, 0 for none yet
  tookHit,   \* ghost, at the take: it matched the letters as they were,
  tookSeen,  \*   it was the row moved to, or the row shown, or nothing was shown for them,
  tookOpen   \*   and the list was open

input == <<ver, open, shut, moved, waiting>>
names == <<known, asked, rows>>
ghosts == <<movedId, shownFor, lastShown, typedInWait, took, tookHit, tookSeen, tookOpen>>
vars == <<input, names, painted, turn, ghosts>>

Range(s) == {s[i] : i \in 1..Len(s)}
\* Best first.
Sorted(S) == [i \in 1..Cardinality(S) |-> CHOOSE x \in S : Cardinality({y \in S : y < x}) = i - 1]
First(ids) == IF Len(ids) > 0 THEN ids[1] ELSE 0
Place(id, ids) == CHOOSE i \in 1..Len(ids) : ids[i] = id

\* The row a key moved to, among `ids`; 0 when it is not there.
Moved(ids) ==
  IF moved = 0 THEN 0
  ELSE IF Mutant = "FocusByNumber" THEN (IF moved <= Len(ids) THEN ids[moved] ELSE 0)
  ELSE IF moved \in Range(ids) THEN moved ELSE 0

\* The focus the loop draws on the rows it has.
Focus(r) == IF r.ver = ver /\ Moved(r.ids) # 0 THEN Moved(r.ids) ELSE First(r.ids)

\* Words.lean: `enter`.
Target(r) ==
  IF moved # 0 THEN Moved(r.ids)
  ELSE IF Mutant = "TakesFirst" THEN First(r.ids)
  ELSE IF painted.ver = ver THEN (IF painted.focus \in Range(r.ids) THEN painted.focus ELSE 0)
  ELSE First(r.ids)

Take(r) ==
  LET id == Target(r) IN
  /\ took' = id
  /\ open' = (id = 0 /\ open)
  /\ tookHit' = (id \in HitsAt(ver))
  /\ tookSeen' = \/ movedId # 0 /\ id = movedId
                 \/ movedId = 0 /\ shownFor = ver /\ id = lastShown
                 \/ movedId = 0 /\ shownFor # ver
  /\ tookOpen' = open

\* ---- the input thread

Type ==
  /\ took = 0 /\ ver < MaxVer
  /\ ~waiting \/ Mutant = "KeysDuringWait"
  /\ ver' = ver + 1 /\ open' = TRUE /\ shut' = FALSE /\ moved' = 0 /\ movedId' = 0
  /\ typedInWait' = (typedInWait \/ waiting)
  /\ UNCHANGED <<waiting, names, painted, turn, shownFor, lastShown, took, tookHit, tookSeen, tookOpen>>

Move(id) ==
  /\ took = 0 /\ ~waiting /\ open
  /\ rows.ver = ver /\ id \in Range(rows.ids)
  /\ moved' = IF Mutant = "FocusByNumber" THEN Place(id, rows.ids) ELSE id
  /\ movedId' = id
  /\ UNCHANGED <<ver, open, shut, waiting, names, painted, turn, shownFor, lastShown, typedInWait,
                 took, tookHit, tookSeen, tookOpen>>

Esc ==
  /\ took = 0 /\ ~waiting /\ open
  /\ open' = FALSE /\ shut' = TRUE /\ moved' = 0 /\ movedId' = 0
  /\ UNCHANGED <<ver, waiting, names, painted, turn, shownFor, lastShown, typedInWait,
                 took, tookHit, tookSeen, tookOpen>>

Enter ==
  /\ took = 0 /\ ~waiting /\ open
  /\ IF rows.ver = ver \/ (Mutant = "StaleRows" /\ rows # NoRows)
       THEN Take(rows) /\ UNCHANGED waiting
       ELSE waiting' = TRUE /\ UNCHANGED <<open, took, tookHit, tookSeen, tookOpen>>
  /\ UNCHANGED <<ver, shut, moved, names, painted, turn, movedId, shownFor, lastShown, typedInWait>>

\* The rows for the letters came: the pick that waited is decided.
Answer ==
  /\ waiting /\ rows.ver = ver
  /\ Take(rows) /\ waiting' = FALSE
  /\ UNCHANGED <<ver, shut, moved, names, painted, turn, movedId, shownFor, lastShown, typedInWait>>

\* The wait's bound is over: nothing is taken.
GiveUp ==
  /\ waiting /\ waiting' = FALSE
  /\ UNCHANGED <<ver, open, shut, moved, names, painted, turn, ghosts>>

\* ---- the names thread

Scan(c) ==
  /\ c \notin known /\ known' = known \cup {c}
  /\ UNCHANGED <<input, asked, rows, painted, turn, ghosts>>

Hear ==
  /\ asked # ver /\ asked' = ver
  /\ UNCHANGED <<input, known, rows, painted, turn, ghosts>>

Publish ==
  LET next == [ver |-> asked, ids |-> Sorted(HitsAt(asked) \cap known)] IN
  /\ rows # next /\ rows' = next
  /\ open' = IF Mutant = "RowsReopen" /\ took = 0 THEN TRUE ELSE open
  /\ UNCHANGED <<ver, shut, moved, waiting, known, asked, painted, turn, ghosts>>

\* ---- the loop

Paint ==
  LET frame == IF open /\ rows # NoRows THEN [ver |-> rows.ver, focus |-> Focus(rows)] ELSE NoFrame IN
  /\ painted # frame /\ painted' = frame
  /\ IF frame.ver = ver
       THEN shownFor' = ver /\ lastShown' = frame.focus
       ELSE UNCHANGED <<shownFor, lastShown>>
  /\ UNCHANGED <<input, names, turn, movedId, typedInWait, took, tookHit, tookSeen, tookOpen>>

TurnEnds ==
  /\ turn = "running" /\ turn' = "idle"
  /\ open' = IF Mutant = "TurnClosesList" THEN FALSE ELSE open
  /\ UNCHANGED <<ver, shut, moved, waiting, names, painted, ghosts>>

Init ==
  /\ ver = 0 /\ open = TRUE /\ shut = FALSE /\ moved = 0 /\ waiting = FALSE
  /\ known = {} /\ asked = 0 /\ rows = NoRows /\ painted = NoFrame /\ turn = "running"
  /\ movedId = 0 /\ shownFor = -1 /\ lastShown = 0 /\ typedInWait = FALSE
  /\ took = 0 /\ tookHit = TRUE /\ tookSeen = TRUE /\ tookOpen = TRUE

Next ==
  \/ Type \/ Esc \/ Enter \/ Answer \/ GiveUp \/ Hear \/ Publish \/ Paint \/ TurnEnds
  \/ \E id \in Cands : Move(id) \/ Scan(id)

Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ ver \in 0..MaxVer /\ open \in BOOLEAN /\ shut \in BOOLEAN /\ moved \in 0..3
  /\ waiting \in BOOLEAN /\ known \subseteq Cands /\ asked \in 0..MaxVer
  /\ rows.ver \in -1..MaxVer /\ Range(rows.ids) \subseteq Cands
  /\ painted.ver \in -1..MaxVer /\ painted.focus \in 0..3
  /\ turn \in {"running", "idle"}
  /\ movedId \in 0..3 /\ shownFor \in -1..MaxVer /\ lastShown \in 0..3
  /\ typedInWait \in BOOLEAN /\ took \in 0..3
  /\ tookHit \in BOOLEAN /\ tookSeen \in BOOLEAN /\ tookOpen \in BOOLEAN

\* Enter takes only what matches the letters as they are.
TakenMatches == took # 0 => tookHit
\* It takes the row a key moved to, or the row the frame for these letters
\* had in focus, and anything else only when no frame was drawn for them.
TakenWasSeen == took # 0 => tookSeen
\* A pick is applied only to a list that is open.
TakenWhileOpen == took # 0 => tookOpen
\* A list Esc closed stays closed until the word is typed into.
ShutStaysShut == shut => ~open
\* No key is read while a pick waits.
QuietWhileWaiting == ~typedInWait
\* The rows published are for letters that were typed, best first, and match them.
RowsMatch == rows # NoRows => Range(rows.ids) \subseteq HitsAt(rows.ver)

\* Probes: states the design must be able to reach.
NeverTook == took = 0
NeverWaited == ~waiting
NeverTypedAhead == ~(took # 0 /\ shownFor # ver /\ movedId = 0)
NeverLateFirst == ~(painted.ver = ver /\ rows.ver = ver /\ painted.focus # 0
                    /\ First(rows.ids) # painted.focus /\ movedId = 0)
NeverTookAfterLate == ~(took # 0 /\ movedId = 0 /\ shownFor = ver /\ rows.ver = ver
                        /\ First(rows.ids) # took)
NeverShut == ~shut
NeverTookWhileIdle == ~(took # 0 /\ turn = "idle")
=============================================================================
