----------------------------- MODULE HarnessList -----------------------------
EXTENDS Integers, Sequences, FiniteSets

(***************************************************************************
The list under a word that is being typed, under one owner (#1796, RFC
2026-12-27-one-owner-of-the-screen; pure parts in Words.lean and Owner.lean).

What is modelled. One owner process (input + loop merged) and the names
thread lagging behind, with paced frames that can lag the state. Four
mistakes from the two-thread model (RowsReopen, TurnClosesList, BoxByTime,
BoxOverADraft) are now laws of the pure Lean steps (Words.lean, Owner.lean).
Six wiring mutants stay in the model and one is added (LastFrameNotStamp):
judging a key by the owner's newest frame instead of the frame at the key's
stamp must violate TakenWasSeen.

Mutants (the constant `Mutant`):
  TakesFirst        - Enter takes the first row of the newest rows
  StaleRows         - rows for another word will do
  FocusByNumber     - the focus is a row's number, not the row
  FocusFollowsFirst - a frame's focus is the first row unless a key moved
  SendsWhileLooking - no row yet is no list
  KeysDuringWait    - keys are handled while a pick waits instead of held
  LastFrameNotStamp - Enter is judged by painted instead of the stamped frame
***************************************************************************)
CONSTANTS Mutant, MaxVer

Cands == 1..3
MaxLen == 3
Hits == <<{1, 2, 3}, {2, 3}, {3}, {}>>
Names == <<0, 0, 3, 0>>
HitsAt(l) == Hits[l + 1]
Named(l) == Names[l + 1]
NoRows == [ver |-> -1, ids |-> <<>>, complete |-> FALSE]
NoFrame == [ver |-> -1, focus |-> 0]

VARIABLES
  ver,         \* the changes of the word
  len,         \* its letters
  open,        \* the list is open
  shut,        \* Esc closed it, and the word was not changed since
  moved,       \* the row a key moved to, 0 for none (FocusByNumber: its number)
  waiting,     \* Enter waits for rows (arriving keys are kept in order)
  keyFrame,    \* the stamped frame when that Enter was pressed
  draft,       \* the prompt holds something: the word
  box,         \* a decision box: "none", or "front" from its first frame
  boxes,       \* how many arrived
  bquiet,      \* a full second passed since its first frame and the last key
  bheld,       \* ctrl+g gave it the keyboard
  known,       \* the candidates the names thread scan has found
  asked,       \* the word the names thread last heard of: its change and letters
  rows,        \* the rows published, for which word, and whether all were found
  painted,     \* the owner's latest painted frame
  prevFocus,   \* previous frame's focus for current ver (-1: none)
  turn,        \* the agent's turn
  movedId,     \* ghost: the row the operator moved to
  shownFor,    \* ghost: the word of the latest frame drawn for the word
  lastShown,   \* ghost: the row that frame had in focus, 0 for none
  movedSince,  \* ghost: a key moved the focus since that frame
  keyFor,      \* ghost: shownFor and lastShown when the Enter that waits was pressed
  keyShown,
  typedInWait, \* ghost: a key was applied while a pick waited
  wasShut,     \* ghost: Esc closed the list once
  focusKept,   \* ghost, at each frame: a focus shown for this word moved only by a key
  took,        \* the row Enter took, 0 for none yet
  sent,        \* Enter sent the draft
  tookHit,     \* ghost, at the take: it matched the word as it stood,
  tookSeen,    \*   it was the row moved to, or the row shown at stamp, or best of all,
  tookOpen,    \*   and the list was open
  sentRight,   \* ghost, at the send: the word was named to its end, or no list was open
  answered     \* ghost, at a box's answer: what stood in the prompt, and how it had the keyboard

owner == <<ver, len, open, shut, moved, waiting, keyFrame, painted, prevFocus>>
names == <<known, asked, rows>>
around == <<draft, box, boxes, bquiet, bheld>>
taken == <<took, sent, tookHit, tookSeen, tookOpen, sentRight>>
ghosts == <<movedId, shownFor, lastShown, movedSince, keyFor, keyShown,
            typedInWait, wasShut, focusKept, answered>>
vars == <<owner, names, around, turn, taken, ghosts>>

Range(s) == {s[i] : i \in 1..Len(s)}
Sorted(S) == [i \in 1..Cardinality(S) |-> CHOOSE x \in S : Cardinality({y \in S : y < x}) = i - 1]
First(ids) == IF Len(ids) > 0 THEN ids[1] ELSE 0
Best(S) == IF S = {} THEN 0 ELSE CHOOSE x \in S : \A y \in S : x <= y
Place(id, ids) == CHOOSE i \in 1..Len(ids) : ids[i] = id

Moved(ids) ==
  IF moved = 0 THEN 0
  ELSE IF Mutant = "FocusByNumber" THEN (IF moved <= Len(ids) THEN ids[moved] ELSE 0)
  ELSE IF moved \in Range(ids) THEN moved ELSE 0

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
Decide(r, f) ==
  IF r = NoRows \/ (r.ver # ver /\ Mutant # "StaleRows") THEN Out("wait", 0)
  ELSE IF Moved(r.ids) # 0 THEN PickOr(Moved(r.ids))
  ELSE Unmoved(r, f)

Take(id, gfor, gshown) ==
  LET mine == movedId # 0 /\ movedId \in Range(rows.ids) IN
  /\ took' = id /\ open' = FALSE
  /\ tookHit' = (id \in HitsAt(len))
  /\ tookSeen' = \/ mine /\ id = movedId
                 \/ ~mine /\ gfor = ver /\ id = gshown
                 \/ ~mine /\ gfor # ver /\ id = Best(HitsAt(len))
  /\ tookOpen' = open
  /\ UNCHANGED <<sent, sentRight>>

Send(r, f) ==
  LET id == IF Moved(r.ids) # 0 THEN Moved(r.ids)
            ELSE IF f.ver = ver THEN f.focus ELSE First(r.ids) IN
  /\ sent' = TRUE
  /\ sentRight' = \/ id # 0 /\ id = Named(len)
                  \/ r.ver = ver /\ known = Cands /\ HitsAt(len) = {}
  /\ UNCHANGED <<open, took, tookHit, tookSeen, tookOpen>>

Live == took = 0 /\ ~sent
ByItself == bquiet /\ ~open /\ ~draft
Holds == box = "front" /\ (bheld \/ ByItself)
Keys == Live /\ (~waiting \/ Mutant = "KeysDuringWait") /\ ~Holds

\* ---- the single owner (input + loop merged)

Change(l) ==
  /\ Keys /\ draft /\ ver < MaxVer
  /\ ver' = ver + 1 /\ len' = l /\ open' = TRUE /\ shut' = FALSE /\ moved' = 0 /\ movedId' = 0
  /\ prevFocus' = -1
  /\ typedInWait' = (typedInWait \/ waiting)
  /\ UNCHANGED <<waiting, keyFrame, painted, names, around, turn, taken,
                 shownFor, lastShown, movedSince, keyFor, keyShown,
                 wasShut, focusKept, answered>>

Type == len < MaxLen /\ Change(len + 1)
Back == len > 0 /\ Change(len - 1)

Move(id) ==
  /\ Keys /\ ~waiting /\ open
  /\ rows.ver = ver /\ id \in Range(rows.ids)
  /\ moved' = IF Mutant = "FocusByNumber" THEN Place(id, rows.ids) ELSE id
  /\ movedId' = id /\ movedSince' = TRUE
  /\ UNCHANGED <<ver, len, open, shut, waiting, keyFrame, painted, prevFocus, names, around,
                 turn, taken, shownFor, lastShown, keyFor, keyShown,
                 typedInWait, wasShut, focusKept, answered>>

Esc ==
  /\ Keys /\ ~waiting /\ open
  /\ open' = FALSE /\ shut' = TRUE /\ moved' = 0 /\ movedId' = 0 /\ wasShut' = TRUE
  /\ UNCHANGED <<ver, len, waiting, keyFrame, painted, prevFocus, names, around, turn, taken,
                 shownFor, lastShown, movedSince, keyFor, keyShown,
                 typedInWait, focusKept, answered>>

EnterWith(seenFrame, gfor, gshown) ==
  LET judged == IF Mutant = "LastFrameNotStamp" THEN painted ELSE seenFrame
      d == Decide(rows, judged) IN
  /\ d.k # "stay"
  /\ CASE d.k = "take" -> Take(d.id, gfor, gshown) /\ UNCHANGED <<waiting, keyFrame, keyFor, keyShown>>
       [] d.k = "send" -> Send(rows, judged) /\ UNCHANGED <<waiting, keyFrame, keyFor, keyShown>>
       [] d.k = "wait" -> /\ waiting' = TRUE /\ keyFrame' = judged
                          /\ keyFor' = gfor /\ keyShown' = gshown
                          /\ UNCHANGED <<open, taken>>
  /\ UNCHANGED <<ver, len, shut, moved, painted, prevFocus, names, around, turn, movedId,
                 shownFor, lastShown, movedSince, typedInWait, wasShut, focusKept, answered>>

Enter ==
  /\ Keys /\ ~waiting /\ open
  /\ \/ EnterWith(painted, shownFor, lastShown)
     \/ (prevFocus # -1 /\ painted.ver = ver /\ painted.focus # prevFocus
         /\ EnterWith([ver |-> ver, focus |-> prevFocus], ver, prevFocus))

EnterPrompt ==
  /\ Keys /\ ~waiting /\ ~open /\ draft
  /\ sent' = TRUE /\ sentRight' = TRUE
  /\ UNCHANGED <<owner, names, around, turn, took, tookHit, tookSeen, tookOpen, ghosts>>

Clear ==
  /\ Keys /\ ~waiting /\ draft
  /\ draft' = FALSE /\ open' = FALSE /\ shut' = FALSE /\ moved' = 0 /\ movedId' = 0 /\ prevFocus' = -1
  /\ UNCHANGED <<ver, len, waiting, keyFrame, painted, names, box, boxes, bquiet,
                 bheld, turn, taken, shownFor, lastShown, movedSince,
                 keyFor, keyShown, typedInWait, wasShut, focusKept, answered>>

Answer ==
  /\ Live /\ waiting
  /\ LET d == Decide(rows, keyFrame) IN
     /\ d.k \in {"take", "send"}
     /\ IF d.k = "take" THEN Take(d.id, keyFor, keyShown) ELSE Send(rows, keyFrame)
  /\ waiting' = FALSE
  /\ UNCHANGED <<ver, len, shut, moved, keyFrame, painted, prevFocus, names, around, turn, ghosts>>

GiveUp ==
  /\ Live /\ waiting /\ waiting' = FALSE
  /\ UNCHANGED <<ver, len, open, shut, moved, keyFrame, painted, prevFocus, names, around,
                 turn, taken, ghosts>>

Paint ==
  LET frame == IF open /\ rows # NoRows THEN [ver |-> rows.ver, focus |-> Focus(rows)] ELSE NoFrame IN
  /\ Live
  /\ painted # frame
  /\ prevFocus' = IF frame.ver = ver /\ painted.ver = ver /\ painted.focus # frame.focus
                  THEN painted.focus ELSE -1
  /\ painted' = frame
  /\ IF frame.ver = ver
       THEN /\ shownFor' = ver /\ lastShown' = frame.focus /\ movedSince' = FALSE
            /\ focusKept' = (focusKept /\ ((shownFor = ver /\ lastShown \in Range(rows.ids) /\ ~movedSince)
                                             => frame.focus = lastShown))
       ELSE UNCHANGED <<shownFor, lastShown, movedSince, focusKept>>
  /\ UNCHANGED <<ver, len, open, shut, moved, waiting, keyFrame, names, around, turn, taken,
                 movedId, keyFor, keyShown, typedInWait, wasShut, answered>>

\* ---- the names thread

Scan(c) ==
  /\ Live /\ c \notin known /\ known' = known \cup {c}
  /\ UNCHANGED <<owner, asked, rows, around, turn, taken, ghosts>>

Hear ==
  /\ Live /\ asked # <<ver, len>> /\ asked' = <<ver, len>>
  /\ UNCHANGED <<owner, known, rows, around, turn, taken, ghosts>>

Publish ==
  LET next == [ver |-> asked[1], ids |-> Sorted(HitsAt(asked[2]) \cap known), complete |-> known = Cands] IN
  /\ Live /\ rows # next /\ rows' = next
  /\ UNCHANGED <<owner, known, asked, around, turn, taken, ghosts>>

\* ---- the agent

TurnEnds ==
  /\ Live /\ turn = "running" /\ turn' = "idle"
  /\ UNCHANGED <<owner, names, around, taken, ghosts>>

BoxArrives ==
  /\ Live /\ turn = "running" /\ box = "none" /\ boxes < 1
  /\ box' = "front" /\ boxes' = boxes + 1
  /\ UNCHANGED <<owner, names, draft, bquiet, bheld, turn, taken, ghosts>>

BoxQuiet ==
  /\ Live /\ box = "front" /\ ~bquiet /\ bquiet' = TRUE
  /\ UNCHANGED <<owner, names, draft, box, boxes, bheld, turn, taken, ghosts>>

CtrlG ==
  /\ Live /\ ~waiting /\ box = "front" /\ ~bheld /\ bheld' = TRUE
  /\ UNCHANGED <<owner, names, draft, box, boxes, bquiet, turn, taken, ghosts>>

BoxEnter ==
  /\ Live /\ Holds
  /\ answered' = [list |-> answered.list /\ (bheld \/ ~open),
                  draft |-> answered.draft /\ (bheld \/ ~draft),
                  self |-> answered.self \/ ~bheld,
                  over |-> answered.over \/ (bheld /\ open)]
  /\ box' = "none" /\ bquiet' = FALSE /\ bheld' = FALSE
  /\ UNCHANGED <<owner, names, draft, boxes, turn, taken, movedId, shownFor, lastShown,
                 movedSince, keyFor, keyShown, typedInWait, wasShut, focusKept>>

Init ==
  /\ ver = 0 /\ len = 0 /\ open = TRUE /\ shut = FALSE /\ moved = 0 /\ waiting = FALSE
  /\ keyFrame = NoFrame /\ draft = TRUE /\ box = "none" /\ boxes = 0 /\ bquiet = FALSE /\ bheld = FALSE
  /\ known = {} /\ asked = <<0, 0>> /\ rows = NoRows /\ painted = NoFrame /\ prevFocus = -1
  /\ turn = "running"
  /\ movedId = 0 /\ shownFor = -1 /\ lastShown = 0
  /\ movedSince = FALSE /\ keyFor = -1 /\ keyShown = 0 /\ typedInWait = FALSE /\ wasShut = FALSE
  /\ focusKept = TRUE /\ took = 0 /\ sent = FALSE /\ tookHit = TRUE /\ tookSeen = TRUE
  /\ tookOpen = TRUE /\ sentRight = TRUE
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
  /\ prevFocus \in -1..3
  /\ turn \in {"running", "idle"}
  /\ movedId \in 0..3 /\ shownFor \in -1..MaxVer /\ lastShown \in 0..3
  /\ movedSince \in BOOLEAN
  /\ keyFor \in -1..MaxVer /\ keyShown \in 0..3
  /\ typedInWait \in BOOLEAN /\ wasShut \in BOOLEAN /\ focusKept \in BOOLEAN /\ took \in 0..3 /\ sent \in BOOLEAN
  /\ tookHit \in BOOLEAN /\ tookSeen \in BOOLEAN /\ tookOpen \in BOOLEAN
  /\ sentRight \in BOOLEAN
  /\ answered \in [list : BOOLEAN, draft : BOOLEAN, self : BOOLEAN, over : BOOLEAN]

TakenMatches == took # 0 => tookHit
TakenWasSeen == took # 0 => tookSeen
TakenWhileOpen == took # 0 => tookOpen
SentOnlyWhenRight == sent => sentRight
FocusHeld == focusKept
ShutStaysShut == shut => ~open
QuietWhileWaiting == ~typedInWait
RowsMatch == rows # NoRows => \E l \in 0..MaxLen : Range(rows.ids) \subseteq HitsAt(l)
BoxSeenFirst == answered.list
BoxLeavesADraft == answered.draft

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
