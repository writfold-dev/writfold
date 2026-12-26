----------------------------- MODULE HarnessList -----------------------------
EXTENDS Integers, Sequences, FiniteSets

(***************************************************************************
The list under a word that is being typed, with three threads at work
(the RFC beside this file; the pure part is Words.lean, `enter` and
`focus`).

What is modelled. One word. The input thread owns its letters and the
list's state: open or closed by Esc, the row a key moved to, a pick that
waits. The names thread finds candidates one at a time, in any order, and
publishes the rows for the word it last heard of, again whenever it has
found more, and says whether it has found all. The loop paints the rows
it has with the focus. A turn of the agent ends at any moment, and a
decision box can arrive at any moment while it runs.

The word. `ver` counts its changes: a letter typed or removed makes it
another word to the list. `len` is how many letters it has; `Hits[len]`
are the candidates that match them, and `Names[len]` is the candidate
the word names by its letters, if it names one. A smaller number is a
better row, so a candidate found late can come to stand first.

The focus. A frame for the word as it stands draws the row a key moved
to; else the row the last frame for this word showed, while it is among
the rows; else the first row.

Enter (Words.lean, `enter`). With no rows for the word as it stands it
waits, and no key is read until they come or the wait is given up. It is
for the row a key moved to; else for the row the frame for this word
showed when the key was pressed; with no such frame, for the first row
of a source that has finished, and it waits for one that has not. The
row is taken, unless the word names it already: then Enter sends. With
no row and a source that has finished there is no list, and Enter
sends. A list that is drawn and shows nothing to take is not sent past.

The box. Who gets a key is decided by `keyboard::Keyboard::press` of
the view, which owns the rule; the model has what the list needs of it.
A box takes the keyboard by itself only when the prompt is empty, no
list is open and a full second has passed since its first frame and
since the last key. Otherwise only ctrl+g gives it the keyboard. Until
it has the keyboard every key is the prompt's and its list's.

Mutants (the constant `Mutant`): TakesFirst (Enter takes the first row
of the newest rows), StaleRows (rows for another word will do),
FocusByNumber (the focus is a row's number, not the row),
FocusFollowsFirst (a frame's focus is the first row unless a key
moved), SendsWhileLooking (no row yet is no list), RowsReopen (rows that
arrive open a list Esc closed), KeysDuringWait (keys are read while a
pick waits), TurnClosesList (a turn's end closes the list),
BoxByTime (a box takes the keyboard after its quiet second whatever the
prompt holds), BoxOverADraft (it takes it over a draft when no list is
open).

Trusted: what the loop paints is what it was given; a key is one step.
Not modelled: several words, the cursor leaving the word, the bound of
200 rows (the order is Words.lean's), the draft's text (a pick's edit
is Words.lean's), what the box decides, the keyboard given back, and a
prompt that held something and is empty again (there `Keyboard` is
stricter than the model: only ctrl+g).
***************************************************************************)
CONSTANTS Mutant, MaxVer

Cands == 1..3
MaxLen == 3
\* The candidates that match the word with so many letters, and the one
\* it names by them (0: none).
Hits == <<{1, 2, 3}, {2, 3}, {3}, {}>>
Names == <<0, 0, 3, 0>>
HitsAt(l) == Hits[l + 1]
Named(l) == Names[l + 1]
NoRows == [ver |-> -1, ids |-> <<>>, complete |-> FALSE]
NoFrame == [ver |-> -1, focus |-> 0]

VARIABLES
  ver,       \* the changes of the word
  len,       \* its letters
  open,      \* the list is open
  shut,      \* Esc closed it, and the word was not changed since
  moved,     \* the row a key moved to, 0 for none (FocusByNumber: its number)
  waiting,   \* Enter waits for rows
  keyFrame,  \* the last frame when that Enter was pressed
  draft,     \* the prompt holds something: the word
  box,       \* a decision box: "none", or "front" from its first frame
  boxes,     \* how many arrived
  bquiet,    \* a full second passed since its first frame and the last key
  bheld,     \* ctrl+g gave it the keyboard
  known,     \* the candidates the scan has found
  asked,     \* the word the names thread last heard of: its change and letters
  rows,      \* the rows it published, for which word, and whether it had found all
  painted,   \* the last frame: the word its rows were for, and its focus
  turn,      \* the agent's turn
  movedId,   \* ghost: the row the operator moved to
  shownFor,  \* ghost: the word of the last frame drawn for the word as it stood
  lastShown, \* ghost: the row that frame had in focus, 0 for none
  movedSince, \* ghost: a key moved the focus since that frame
  keyFor,    \* ghost: shownFor and lastShown when the Enter that waits was pressed
  keyShown,
  typedInWait, \* ghost: a key was read while a pick waited
  wasShut,   \* ghost: Esc closed the list once
  focusKept, \* ghost, at each frame: a focus shown for this word moved only by a key
  took,      \* the row Enter took, 0 for none yet
  sent,      \* Enter sent the draft
  tookHit,   \* ghost, at the take: it matched the word as it stood,
  tookSeen,  \*   it was the row moved to, or the row shown, or the best of all,
  tookOpen,  \*   and the list was open
  sentRight, \* ghost, at the send: the word was named to its end, or no list was open
  answered   \* ghost, at a box's answer: what stood in the prompt, and how it had the keyboard

input == <<ver, len, open, shut, moved, waiting, keyFrame>>
names == <<known, asked, rows>>
around == <<draft, box, boxes, bquiet, bheld>>
taken == <<took, sent, tookHit, tookSeen, tookOpen, sentRight>>
ghosts == <<movedId, shownFor, lastShown, movedSince, keyFor, keyShown, typedInWait, wasShut, focusKept, answered>>
vars == <<input, names, around, painted, turn, taken, ghosts>>

Range(s) == {s[i] : i \in 1..Len(s)}
\* Best first.
Sorted(S) == [i \in 1..Cardinality(S) |-> CHOOSE x \in S : Cardinality({y \in S : y < x}) = i - 1]
First(ids) == IF Len(ids) > 0 THEN ids[1] ELSE 0
Best(S) == IF S = {} THEN 0 ELSE CHOOSE x \in S : \A y \in S : x <= y
Place(id, ids) == CHOOSE i \in 1..Len(ids) : ids[i] = id

\* The row a key moved to, while it is among `ids`; else 0.
Moved(ids) ==
  IF moved = 0 THEN 0
  ELSE IF Mutant = "FocusByNumber" THEN (IF moved <= Len(ids) THEN ids[moved] ELSE 0)
  ELSE IF moved \in Range(ids) THEN moved ELSE 0

\* Words.lean: `focus`.
Focus(r) ==
  IF r.ver # ver THEN First(r.ids)
  ELSE IF Moved(r.ids) # 0 THEN Moved(r.ids)
  ELSE IF Mutant # "FocusFollowsFirst" /\ painted.ver = ver /\ painted.focus \in Range(r.ids)
    THEN painted.focus
  ELSE First(r.ids)

Out(k, id) == [k |-> k, id |-> id]
PickOr(id) == IF Named(len) = id THEN Out("send", 0) ELSE Out("take", id)
NoRow(r) == IF r.complete \/ Mutant = "SendsWhileLooking" THEN Out("send", 0) ELSE Out("wait", 0)
Ahead(r) ==
  IF Len(r.ids) = 0 THEN NoRow(r)
  ELSE IF r.complete THEN PickOr(r.ids[1]) ELSE Out("wait", 0)
Unmoved(r, f) ==
  IF Mutant = "TakesFirst" THEN (IF Len(r.ids) = 0 THEN NoRow(r) ELSE PickOr(r.ids[1]))
  ELSE IF f.ver # ver THEN Ahead(r)
  ELSE IF f.focus = 0 THEN (IF Len(r.ids) = 0 THEN NoRow(r) ELSE Out("stay", 0))
  ELSE IF f.focus \in Range(r.ids) THEN PickOr(f.focus)
  ELSE Out("stay", 0)
\* Words.lean: `enter`. `f` is the last frame when the key was pressed.
Decide(r, f) ==
  IF r = NoRows \/ (r.ver # ver /\ Mutant # "StaleRows") THEN Out("wait", 0)
  ELSE IF Moved(r.ids) # 0 THEN PickOr(Moved(r.ids))
  ELSE Unmoved(r, f)

\* The row is taken. `gfor`, `gshown`: what was shown when the key was pressed.
Take(id, gfor, gshown) ==
  LET mine == movedId # 0 /\ movedId \in Range(rows.ids) IN
  /\ took' = id /\ open' = FALSE
  /\ tookHit' = (id \in HitsAt(len))
  /\ tookSeen' = \/ mine /\ id = movedId
                 \/ ~mine /\ gfor = ver /\ id = gshown
                 \/ ~mine /\ gfor # ver /\ id = Best(HitsAt(len))
  /\ tookOpen' = open
  /\ UNCHANGED <<sent, sentRight>>

\* The draft is sent. `id`: the row Enter was for, 0 when there was none.
Send(r, f) ==
  LET id == IF Moved(r.ids) # 0 THEN Moved(r.ids)
            ELSE IF f.ver = ver THEN f.focus ELSE First(r.ids) IN
  /\ sent' = TRUE
  /\ sentRight' = \/ id # 0 /\ id = Named(len)
                  \/ r.ver = ver /\ known = Cands /\ HitsAt(len) = {}
  /\ UNCHANGED <<open, took, tookHit, tookSeen, tookOpen>>

Live == took = 0 /\ ~sent
\* The box has the keyboard: by ctrl+g, or by itself.
ByItself ==
  CASE Mutant = "BoxByTime" -> bquiet
    [] Mutant = "BoxOverADraft" -> bquiet /\ ~open
    [] OTHER -> bquiet /\ ~open /\ ~draft
Holds == box = "front" /\ (bheld \/ ByItself)
\* The keys are the prompt's and its list's: no pick waits and no box has
\* the keyboard.
Keys == Live /\ (~waiting \/ Mutant = "KeysDuringWait") /\ ~Holds

\* ---- the input thread

Change(l) ==
  /\ Keys /\ draft /\ ver < MaxVer
  /\ ver' = ver + 1 /\ len' = l /\ open' = TRUE /\ shut' = FALSE /\ moved' = 0 /\ movedId' = 0
  /\ typedInWait' = (typedInWait \/ waiting)
  /\ UNCHANGED <<waiting, keyFrame, names, around, painted, turn, taken, shownFor, lastShown,
                 movedSince, keyFor, keyShown, wasShut, focusKept, answered>>

Type == len < MaxLen /\ Change(len + 1)
Back == len > 0 /\ Change(len - 1)

Move(id) ==
  /\ Keys /\ ~waiting /\ open
  /\ rows.ver = ver /\ id \in Range(rows.ids)
  /\ moved' = IF Mutant = "FocusByNumber" THEN Place(id, rows.ids) ELSE id
  /\ movedId' = id /\ movedSince' = TRUE
  /\ UNCHANGED <<ver, len, open, shut, waiting, keyFrame, names, around, painted, turn, taken,
                 shownFor, lastShown, keyFor, keyShown, typedInWait, wasShut, focusKept, answered>>

Esc ==
  /\ Keys /\ ~waiting /\ open
  /\ open' = FALSE /\ shut' = TRUE /\ moved' = 0 /\ movedId' = 0 /\ wasShut' = TRUE
  /\ UNCHANGED <<ver, len, waiting, keyFrame, names, around, painted, turn, taken, shownFor,
                 lastShown, movedSince, keyFor, keyShown, typedInWait, focusKept, answered>>

\* Enter under an open list.
Enter ==
  /\ Keys /\ ~waiting /\ open
  /\ LET d == Decide(rows, painted) IN
     /\ d.k # "stay"
     /\ CASE d.k = "take" -> Take(d.id, shownFor, lastShown) /\ UNCHANGED <<waiting, keyFrame, keyFor, keyShown>>
          [] d.k = "send" -> Send(rows, painted) /\ UNCHANGED <<waiting, keyFrame, keyFor, keyShown>>
          [] d.k = "wait" -> /\ waiting' = TRUE /\ keyFrame' = painted
                             /\ keyFor' = shownFor /\ keyShown' = lastShown
                             /\ UNCHANGED <<open, taken>>
  /\ UNCHANGED <<ver, len, shut, moved, names, around, painted, turn, movedId, shownFor, lastShown,
                 movedSince, typedInWait, wasShut, focusKept, answered>>

\* Enter with no list open: it is the prompt's.
EnterPrompt ==
  /\ Keys /\ ~waiting /\ ~open /\ draft
  /\ sent' = TRUE /\ sentRight' = TRUE
  /\ UNCHANGED <<input, names, around, painted, turn, took, tookHit, tookSeen, tookOpen, ghosts>>

\* The word is removed: the prompt is empty.
Clear ==
  /\ Keys /\ ~waiting /\ draft
  /\ draft' = FALSE /\ open' = FALSE /\ shut' = FALSE /\ moved' = 0 /\ movedId' = 0
  /\ UNCHANGED <<ver, len, waiting, keyFrame, names, box, boxes, bquiet, bheld, painted, turn, taken,
                 shownFor, lastShown, movedSince, keyFor, keyShown, typedInWait, wasShut, focusKept, answered>>

\* The rows changed: the pick that waited is looked at again.
Answer ==
  /\ Live /\ waiting
  /\ LET d == Decide(rows, keyFrame) IN
     /\ d.k \in {"take", "send"}
     /\ IF d.k = "take" THEN Take(d.id, keyFor, keyShown) ELSE Send(rows, keyFrame)
  /\ waiting' = FALSE
  /\ UNCHANGED <<ver, len, shut, moved, keyFrame, names, around, painted, turn, ghosts>>

\* The wait's bound is over: nothing is taken and nothing is sent.
GiveUp ==
  /\ Live /\ waiting /\ waiting' = FALSE
  /\ UNCHANGED <<ver, len, open, shut, moved, keyFrame, names, around, painted, turn, taken, ghosts>>

\* ---- the names thread

Scan(c) ==
  /\ c \notin known /\ known' = known \cup {c}
  /\ UNCHANGED <<input, asked, rows, around, painted, turn, taken, ghosts>>

Hear ==
  /\ asked # <<ver, len>> /\ asked' = <<ver, len>>
  /\ UNCHANGED <<input, known, rows, around, painted, turn, taken, ghosts>>

Publish ==
  LET next == [ver |-> asked[1], ids |-> Sorted(HitsAt(asked[2]) \cap known), complete |-> known = Cands] IN
  /\ rows # next /\ rows' = next
  /\ open' = IF Mutant = "RowsReopen" /\ Live /\ draft THEN TRUE ELSE open
  /\ UNCHANGED <<ver, len, shut, moved, waiting, keyFrame, known, asked, around, painted, turn, taken, ghosts>>

\* ---- the loop

Paint ==
  LET frame == IF open /\ rows # NoRows THEN [ver |-> rows.ver, focus |-> Focus(rows)] ELSE NoFrame IN
  /\ painted # frame /\ painted' = frame
  /\ IF frame.ver = ver
       THEN /\ shownFor' = ver /\ lastShown' = frame.focus /\ movedSince' = FALSE
            /\ focusKept' = (focusKept /\ ((shownFor = ver /\ lastShown \in Range(rows.ids) /\ ~movedSince)
                                             => frame.focus = lastShown))
       ELSE UNCHANGED <<shownFor, lastShown, movedSince, focusKept>>
  /\ UNCHANGED <<input, names, around, turn, taken, movedId, keyFor, keyShown, typedInWait, wasShut, answered>>

\* ---- the agent

TurnEnds ==
  /\ turn = "running" /\ turn' = "idle"
  /\ open' = IF Mutant = "TurnClosesList" THEN FALSE ELSE open
  /\ UNCHANGED <<ver, len, shut, moved, waiting, keyFrame, names, around, painted, taken, ghosts>>

BoxArrives ==
  /\ turn = "running" /\ box = "none" /\ boxes < 1
  /\ box' = "front" /\ boxes' = boxes + 1
  /\ UNCHANGED <<input, names, draft, bquiet, bheld, painted, turn, taken, ghosts>>

\* A full second passed since its first frame and since the last key.
BoxQuiet ==
  /\ box = "front" /\ ~bquiet /\ bquiet' = TRUE
  /\ UNCHANGED <<input, names, draft, box, boxes, bheld, painted, turn, taken, ghosts>>

\* ctrl+g gives the box the keyboard.
CtrlG ==
  /\ Live /\ ~waiting /\ box = "front" /\ ~bheld /\ bheld' = TRUE
  /\ UNCHANGED <<input, names, draft, box, boxes, bquiet, painted, turn, taken, ghosts>>

\* Enter answers the box.
BoxEnter ==
  /\ Live /\ Holds
  /\ answered' = [list |-> answered.list /\ (bheld \/ ~open),
                  draft |-> answered.draft /\ (bheld \/ ~draft),
                  self |-> answered.self \/ ~bheld,
                  over |-> answered.over \/ (bheld /\ open)]
  /\ box' = "none" /\ bquiet' = FALSE /\ bheld' = FALSE
  /\ UNCHANGED <<input, names, draft, boxes, painted, turn, taken, movedId, shownFor, lastShown, movedSince,
                 keyFor, keyShown, typedInWait, wasShut, focusKept>>

Init ==
  /\ ver = 0 /\ len = 0 /\ open = TRUE /\ shut = FALSE /\ moved = 0 /\ waiting = FALSE
  /\ keyFrame = NoFrame /\ draft = TRUE /\ box = "none" /\ boxes = 0 /\ bquiet = FALSE /\ bheld = FALSE
  /\ known = {} /\ asked = <<0, 0>> /\ rows = NoRows /\ painted = NoFrame /\ turn = "running"
  /\ movedId = 0 /\ shownFor = -1 /\ lastShown = 0 /\ movedSince = FALSE
  /\ keyFor = -1 /\ keyShown = 0 /\ typedInWait = FALSE /\ wasShut = FALSE /\ focusKept = TRUE
  /\ took = 0 /\ sent = FALSE /\ tookHit = TRUE /\ tookSeen = TRUE /\ tookOpen = TRUE
  /\ sentRight = TRUE
  /\ answered = [list |-> TRUE, draft |-> TRUE, self |-> FALSE, over |-> FALSE]

Next ==
  \/ Type \/ Back \/ Clear \/ Esc \/ Enter \/ EnterPrompt \/ Answer \/ GiveUp \/ Hear \/ Publish \/ Paint
  \/ TurnEnds \/ BoxArrives \/ BoxQuiet \/ CtrlG \/ BoxEnter
  \/ \E id \in Cands : Move(id) \/ Scan(id)

Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ ver \in 0..MaxVer /\ len \in 0..MaxLen /\ open \in BOOLEAN /\ shut \in BOOLEAN
  /\ moved \in 0..3 /\ waiting \in BOOLEAN
  /\ keyFrame.ver \in -1..MaxVer /\ keyFrame.focus \in 0..3
  /\ draft \in BOOLEAN /\ box \in {"none", "front"} /\ boxes \in 0..1
  /\ bquiet \in BOOLEAN /\ bheld \in BOOLEAN
  /\ known \subseteq Cands /\ asked \in (0..MaxVer) \X (0..MaxLen)
  /\ rows.ver \in -1..MaxVer /\ Range(rows.ids) \subseteq Cands /\ rows.complete \in BOOLEAN
  /\ painted.ver \in -1..MaxVer /\ painted.focus \in 0..3
  /\ turn \in {"running", "idle"}
  /\ movedId \in 0..3 /\ shownFor \in -1..MaxVer /\ lastShown \in 0..3 /\ movedSince \in BOOLEAN
  /\ keyFor \in -1..MaxVer /\ keyShown \in 0..3
  /\ typedInWait \in BOOLEAN /\ wasShut \in BOOLEAN /\ focusKept \in BOOLEAN /\ took \in 0..3 /\ sent \in BOOLEAN
  /\ tookHit \in BOOLEAN /\ tookSeen \in BOOLEAN /\ tookOpen \in BOOLEAN
  /\ sentRight \in BOOLEAN
  /\ answered \in [list : BOOLEAN, draft : BOOLEAN, self : BOOLEAN, over : BOOLEAN]

\* Enter takes only what matches the word as it stands.
TakenMatches == took # 0 => tookHit
\* It takes the row a key moved to, or the row the frame for this word
\* showed when the key was pressed; with no such frame, the best of all
\* that match, whatever had arrived.
TakenWasSeen == took # 0 => tookSeen
\* A pick is applied only to a list that is open.
TakenWhileOpen == took # 0 => tookOpen
\* Enter sends only a word named to its end, or with no list open: never
\* a half-typed prompt because rows are late.
SentOnlyWhenRight == sent => sentRight
\* A focus shown for this word moves only by a key, while its row is there.
FocusHeld == focusKept
\* A list Esc closed stays closed until the word is changed.
ShutStaysShut == shut => ~open
\* No key is read while a pick waits.
QuietWhileWaiting == ~typedInWait
\* The rows published are for a word that was typed, and match its letters.
RowsMatch == rows # NoRows => \E l \in 0..MaxLen : Range(rows.ids) \subseteq HitsAt(l)
\* With a list open no key reaches the box but after ctrl+g.
BoxSeenFirst == answered.list
\* With a draft in the prompt no key reaches the box but after ctrl+g.
BoxLeavesADraft == answered.draft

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
NeverSentNamed == ~(sent /\ open /\ Named(len) # 0)
NeverSentNoList == ~(sent /\ open /\ HitsAt(len) = {})
NeverTookBesideABox == ~(took # 0 /\ box = "front")
NeverBoxAnswered == ~(boxes = 1 /\ box = "none")
NeverAnsweredByItself == ~answered.self
NeverAnsweredOverAList == ~answered.over
NeverOpenedAgain == ~(wasShut /\ open)
=============================================================================
