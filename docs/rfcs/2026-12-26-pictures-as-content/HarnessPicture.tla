---------------------------- MODULE HarnessPicture ----------------------------
(***************************************************************************)
(* A picture in a session's record: a draft                                *)
(* (docs/rfcs/2026-12-26-pictures-as-content.md).                          *)
(*                                                                         *)
(* HarnessJournal.tla is the journal and its calls. This model is what a   *)
(* picture adds beside it: bytes kept in a store of the session, lines     *)
(* that name them, requests that carry them, and what a failed request, a  *)
(* cut, a crash and a resume do.                                           *)
(*                                                                         *)
(* A read is one occurrence: a path may be read again and again, and each  *)
(* read is its own picture, of the bytes the file had then (a path and a   *)
(* version stand for a digest). A read is admitted only while the next     *)
(* request has room for one more new picture (the door) and while these    *)
(* bytes have not failed, in requests the provider judged or may have, as  *)
(* often as the bar. An admitted                                           *)
(* read writes the bytes to the store (Stage), makes them durable (Fsync)  *)
(* and only then appends the line that names them (Line). That line is not *)
(* synced by itself, as a result's line is not today: a crash may lose it. *)
(*                                                                         *)
(* A request carries every held picture when the model takes images. If    *)
(* they are more than Most, the oldest leave first, down to Few (Shed).    *)
(* Before a request that carries a picture no response has accepted, a     *)
(* line that says so is synced (Mark). How the request ended is written    *)
(* after it: a response accepts what it carried (SendOk); a request that   *)
(* was not judged (no connection, the key, the quota, the person's stop)   *)
(* changes nothing (SendStays); a request the provider refused, or that    *)
(* failed after it was sent, blames the pictures no response has accepted  *)
(* (SendFails), and a line that says they left is synced before anything   *)
(* is sent again (Leave). A cut drops a picture with its item (Cut).       *)
(*                                                                         *)
(* A crash loses what is volatile: any of the unsynced lines (more than a  *)
(* file loses, which is a tail), bytes not yet durable, the conversation   *)
(* in memory. The store may lose a picture at any time (Lose: a cleaned    *)
(* folder, another machine); a held picture whose bytes are gone gets a    *)
(* line that says so and words in its place, while the session runs (Miss) *)
(* and at a resume. Resume rebuilds the conversation from the durable      *)
(* lines; a picture that a request carried, when no line tells how that    *)
(* request ended, leaves: nobody knows whether the provider judged it. The *)
(* file at a path may change at any time (Edit) and is never read again    *)
(* for a picture already named.                                            *)
(*                                                                         *)
(* One model that takes images and one that does not: "accepted" is per    *)
(* model in the design, and one such model is enough to see the rule.      *)
(*                                                                         *)
(* Mutants (each must fail):                                               *)
(*   LineFirst      the line is appended before the bytes are durable      *)
(*   StoreOnDeny    the bytes are written before the read is judged        *)
(*   Reread         resume reads the path again when the bytes are gone    *)
(*   KeepRefused    a failed request leaves its pictures in place          *)
(*   LeaveUnsynced  the line that says a picture left is not synced        *)
(*   ForgetLeft     resume does not read the lines that say what left      *)
(*   BytesForAll    a request carries pictures whatever the model takes    *)
(*   NoBar          bytes that failed are admitted again without end       *)
(*   NoDoor         a read is admitted whatever the next request brings    *)
(*   SendFirst      the line before a request is not synced                *)
(*   TrustSent      resume holds a picture whose request has no end        *)
(*   BlameUnjudged  a request that was not judged blames its pictures      *)
(*                                                                         *)
(* Probes (each reaches the state its name denies):                        *)
(*   WordsAfterLoss    the bytes are gone and words stand in their place   *)
(*   SecondRead        one path, read twice, is two held pictures          *)
(*   LostAnswer        the price of Mark: a crash that loses the line of   *)
(*                     a response makes a picture it accepted leave        *)
(*   UndoneCut         a crash that loses the line of a cut lets a picture *)
(*                     leave for room before any request carried it        *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Paths, Denied, MaxReads, MaxCrashes, MaxSends, MaxEdits, MaxLoss,
          Most, Few, Bar,
          LineFirst, StoreOnDeny, Reread, KeepRefused, LeaveUnsynced,
          ForgetLeft, BytesForAll, NoBar, NoDoor, SendFirst, TrustSent,
          BlameUnjudged

Occ == 1..MaxReads
Vers == 0..MaxEdits

VARIABLES
  disk,       \* per path: the version of the file there now
  blob,       \* per path and version: "none" | "written" | "durable"
  jdur,       \* journal lines that are durable
  jvol,       \* journal lines appended and not yet synced
  st,         \* per read: "free" | "staged" | "synced" | "held" | "left" | "gone" (volatile)
  op, ov,     \* per read: its path and the version it took
  car,        \* per read: some request has carried it (volatile; rebuilt on resume)
  nid,        \* the next read's number: never used twice
  sees,       \* the session's model takes images
  pend,       \* "none" | "marked" | "refused" | "failed": the request in hand
  cur,        \* its number
  inreq,      \* the pictures it carries
  blamed,     \* the pictures its failure blames
  phase,      \* "Up" | "Down"
  first,      \* ghost: per read, the version it took
  sentG,      \* ghost: every [o, p, v, sees] a request carried
  blames,     \* ghost: per read, the judged failures that blamed it, over every life
  failedReq,  \* ghost: per path and version, the judged failures that carried them unaccepted
  judged,     \* ghost: the requests the provider judged, or may have
  afterLeft,  \* ghost: reads carried after a durable line said they left
  unseenShed, \* ghost: reads that left for room before any request carried their bytes
  lost,       \* ghost: the bytes taken away from outside
  answered,   \* ghost: the bytes some response accepted
  cutG,       \* ghost: the reads a cut dropped
  undone,     \* ghost: a resume brought back a read that a cut had dropped
  crashes, sends, edits

vars == <<disk, blob, jdur, jvol, st, op, ov, car, nid, sees, pend, cur, inreq,
          blamed, phase, first, sentG, blames, failedReq, judged, afterLeft,
          unseenShed, lost, answered, cutG, undone, crashes, sends, edits>>

ghosts == <<first, sentG, blames, failedReq, judged, afterLeft, unseenShed, lost,
            answered, cutG, undone>>

Fact(k, o, p, v, r, w) == [k |-> k, o |-> o, p |-> p, v |-> v, r |-> r, w |-> w]
J == jdur \cup jvol

(* Some response answered a request that carried these bytes: a line says  *)
(* the request carried them unaccepted, and a line says it was answered.   *)
Accepted(S, p, v) ==
  \E f \in S : /\ f.k = "sent" /\ f.p = p /\ f.v = v
               /\ \E g \in S : g.k = "settled" /\ g.r = f.r /\ g.w = "ok"

(* How often durable lines say these bytes left after a request that the   *)
(* provider judged or may have (refused, failed, of unknown end): counted  *)
(* by request.                                                             *)
Failures(p, v) ==
  Cardinality({f.r : f \in {g \in jdur : /\ g.k = "left" /\ g.p = p /\ g.v = v
                                          /\ g.w \in {"refused", "failed", "unknown"}}})

Held == {o \in Occ : st[o] = "held"}
Carried == IF sees \/ BytesForAll THEN Held ELSE {}
Busy == \E o \in Occ : st[o] \in {"staged", "synced"}
Fresh == Cardinality({o \in Occ : \/ st[o] \in {"staged", "synced"}
                                  \/ (st[o] = "held" /\ ~car[o])})
Oldest(S, k) == {o \in S : Cardinality({q \in S : q < o}) < k}

TypeOK ==
  /\ disk \in [Paths -> Vers]
  /\ blob \in [Paths -> [Vers -> {"none", "written", "durable"}]]
  /\ st \in [Occ -> {"free", "staged", "synced", "held", "left", "gone"}]
  /\ car \in [Occ -> BOOLEAN]
  /\ nid \in 1..(MaxReads + 1)
  /\ sees \in BOOLEAN
  /\ pend \in {"none", "marked", "refused", "failed"}
  /\ inreq \subseteq Occ /\ blamed \subseteq Occ
  /\ phase \in {"Up", "Down"}

Init ==
  /\ disk = [p \in Paths |-> 0]
  /\ blob = [p \in Paths |-> [v \in Vers |-> "none"]]
  /\ jdur = {} /\ jvol = {}
  /\ st = [o \in Occ |-> "free"]
  /\ op = [o \in Occ |-> 0] /\ ov = [o \in Occ |-> 0]
  /\ car = [o \in Occ |-> FALSE]
  /\ nid = 1 /\ sees = TRUE /\ pend = "none" /\ cur = 0
  /\ inreq = {} /\ blamed = {} /\ phase = "Up"
  /\ first = [o \in Occ |-> 0]
  /\ sentG = {} /\ judged = {} /\ afterLeft = {} /\ unseenShed = {}
  /\ lost = {} /\ answered = {} /\ cutG = {} /\ undone = FALSE
  /\ blames = [o \in Occ |-> 0]
  /\ failedReq = [p \in Paths |-> [v \in Vers |-> 0]]
  /\ crashes = 0 /\ sends = 0 /\ edits = 0

(* The file at a path changes. *)
Edit(p) ==
  /\ edits < MaxEdits /\ disk[p] < MaxEdits
  /\ disk' = [disk EXCEPT ![p] = @ + 1] /\ edits' = edits + 1
  /\ UNCHANGED <<blob, jdur, jvol, st, op, ov, car, nid, sees, pend, cur, inreq,
                 blamed, phase, ghosts, crashes, sends>>

(* A read of a picture, for a model that takes one, within the door and    *)
(* the bar: the bytes are written to the store. A denied read never gets   *)
(* here (the mutant writes first and is judged after).                     *)
Stage(p) ==
  /\ phase = "Up" /\ pend = "none" /\ sees /\ nid <= MaxReads
  /\ p \notin Denied \/ StoreOnDeny
  /\ NoDoor \/ Fresh < Few
  /\ NoBar \/ Failures(p, disk[p]) < Bar
  /\ blob' = [blob EXCEPT ![p][disk[p]] = IF @ = "durable" THEN @ ELSE "written"]
  /\ st' = [st EXCEPT ![nid] = "staged"]
  /\ op' = [op EXCEPT ![nid] = p] /\ ov' = [ov EXCEPT ![nid] = disk[p]]
  /\ first' = [first EXCEPT ![nid] = disk[p]]
  /\ nid' = nid + 1
  /\ UNCHANGED <<disk, jdur, jvol, car, sees, pend, cur, inreq, blamed, phase,
                 sentG, blames, failedReq, judged, afterLeft, unseenShed, lost,
                 answered, cutG, undone, crashes, sends, edits>>

Fsync(o) ==
  /\ phase = "Up" /\ st[o] = "staged" /\ op[o] \notin Denied
  /\ blob' = [blob EXCEPT ![op[o]][ov[o]] = "durable"]
  /\ st' = [st EXCEPT ![o] = "synced"]
  /\ UNCHANGED <<disk, jdur, jvol, op, ov, car, nid, sees, pend, cur, inreq,
                 blamed, phase, ghosts, crashes, sends, edits>>

(* The result's line names the bytes; the conversation holds the picture. *)
Line(o) ==
  /\ phase = "Up" /\ op[o] \notin Denied
  /\ st[o] = "synced" \/ (LineFirst /\ st[o] = "staged")
  /\ jvol' = jvol \cup {Fact("pic", o, op[o], ov[o], 0, "-")}
  /\ st' = [st EXCEPT ![o] = "held"]
  /\ UNCHANGED <<disk, blob, jdur, op, ov, car, nid, sees, pend, cur, inreq,
                 blamed, phase, ghosts, crashes, sends, edits>>

(* Some later synced write (the next call's intent) makes the lines durable. *)
Sync ==
  /\ phase = "Up" /\ jvol # {}
  /\ jdur' = jdur \cup jvol /\ jvol' = {}
  /\ UNCHANGED <<disk, blob, st, op, ov, car, nid, sees, pend, cur, inreq,
                 blamed, phase, ghosts, crashes, sends, edits>>

(* The session changes its model. *)
Switch ==
  /\ phase = "Up" /\ pend = "none"
  /\ sees' = ~sees
  /\ UNCHANGED <<disk, blob, jdur, jvol, st, op, ov, car, nid, pend, cur, inreq,
                 blamed, phase, ghosts, crashes, sends, edits>>

(* The store loses some bytes, whether the session runs or not. *)
Lose(p, v) ==
  /\ Cardinality(lost) < MaxLoss /\ blob[p][v] = "durable"
  /\ blob' = [blob EXCEPT ![p][v] = "none"]
  /\ lost' = lost \cup {<<p, v>>}
  /\ UNCHANGED <<disk, jdur, jvol, st, op, ov, car, nid, sees, pend, cur, inreq,
                 blamed, phase, first, sentG, blames, failedReq, judged,
                 afterLeft, unseenShed, answered, cutG, undone, crashes, sends, edits>>

(* A request is built: a held picture whose bytes are gone leaves, with a  *)
(* synced line, as it does at a resume.                                    *)
Miss(o) ==
  /\ phase = "Up" /\ pend = "none" /\ st[o] = "held"
  /\ blob[op[o]][ov[o]] # "durable"
  /\ st' = [st EXCEPT ![o] = "left"]
  /\ jdur' = jdur \cup jvol \cup {Fact("left", o, op[o], ov[o], 0, "missing")}
  /\ jvol' = {}
  /\ UNCHANGED <<disk, blob, op, ov, car, nid, sees, pend, cur, inreq, blamed,
                 phase, ghosts, crashes, sends, edits>>

(* More pictures than a request may carry: the oldest leave, down to Few.  *)
Shed ==
  /\ phase = "Up" /\ pend = "none" /\ ~Busy
  /\ Cardinality(Carried) > Most
  /\ LET drop == Oldest(Carried, Cardinality(Carried) - Few) IN
       /\ st' = [o \in Occ |-> IF o \in drop THEN "left" ELSE st[o]]
       /\ jdur' = jdur \cup jvol \cup {Fact("left", o, op[o], ov[o], 0, "room") : o \in drop}
       /\ jvol' = {}
       /\ unseenShed' = unseenShed \cup
            {o \in drop : ~\E s \in sentG : s.p = op[o] /\ s.v = ov[o]}
  /\ UNCHANGED <<disk, blob, op, ov, car, nid, sees, pend, cur, inreq, blamed,
                 phase, first, sentG, blames, failedReq, judged, afterLeft, lost,
                 answered, cutG, undone, crashes, sends, edits>>

(* Before the request: a synced line for every picture it carries that no  *)
(* response has accepted. Every read of the step is answered, the pictures *)
(* fit, and their bytes are there.                                         *)
Mark ==
  /\ phase = "Up" /\ pend = "none" /\ sends < MaxSends /\ ~Busy
  /\ Carried # {} /\ Cardinality(Carried) <= Most
  /\ \A o \in Carried : blob[op[o]][ov[o]] = "durable"
  /\ LET new == {Fact("sent", o, op[o], ov[o], sends + 1, "-") :
                   o \in {q \in Carried : ~Accepted(J, op[q], ov[q])}} IN
       IF new = {} THEN UNCHANGED <<jdur, jvol>>
       ELSE IF SendFirst THEN jvol' = jvol \cup new /\ UNCHANGED jdur
       ELSE jdur' = jdur \cup jvol \cup new /\ jvol' = {}
  /\ cur' = sends + 1 /\ sends' = sends + 1 /\ inreq' = Carried /\ pend' = "marked"
  /\ car' = [o \in Occ |-> car[o] \/ o \in Carried]
  /\ sentG' = sentG \cup {[o |-> o, p |-> op[o], v |-> ov[o], sees |-> sees] : o \in Carried}
  /\ afterLeft' = afterLeft \cup {o \in Carried : \E f \in jdur : f.k = "left" /\ f.o = o}
  /\ UNCHANGED <<disk, blob, st, op, ov, nid, sees, blamed, phase, first, blames,
                 failedReq, judged, unseenShed, lost, answered, cutG, undone,
                 crashes, edits>>

Unaccepted == {o \in inreq : ~Accepted(J, op[o], ov[o])}

(* A response: every picture the request carried is accepted. *)
SendOk ==
  /\ phase = "Up" /\ pend = "marked"
  /\ jvol' = jvol \cup {Fact("settled", 0, 0, 0, cur, "ok")}
  /\ pend' = "none" /\ inreq' = {}
  /\ answered' = answered \cup {<<op[o], ov[o]>> : o \in inreq}
  /\ UNCHANGED <<disk, blob, jdur, st, op, ov, car, nid, sees, cur, blamed, phase,
                 first, sentG, blames, failedReq, judged, afterLeft, unseenShed,
                 lost, cutG, undone, crashes, sends, edits>>

(* The request was not judged: no connection, the key, the quota, or the   *)
(* person's stop. Nothing leaves (the mutant blames).                      *)
SendStays ==
  /\ phase = "Up" /\ pend = "marked"
  /\ IF BlameUnjudged
       THEN /\ pend' = "failed" /\ blamed' = Unaccepted
            /\ UNCHANGED <<jvol, inreq>>
       ELSE /\ jvol' = jvol \cup {Fact("settled", 0, 0, 0, cur, "stay")}
            /\ pend' = "none" /\ inreq' = {} /\ UNCHANGED blamed
  /\ UNCHANGED <<disk, blob, jdur, st, op, ov, car, nid, sees, cur, phase, ghosts,
                 crashes, sends, edits>>

(* The provider refused the request by status, or it failed after it was   *)
(* sent: the pictures no response has accepted are blamed.                 *)
SendFails(w) ==
  /\ phase = "Up" /\ pend = "marked"
  /\ pend' = w /\ blamed' = Unaccepted
  /\ judged' = judged \cup {cur}
  /\ blames' = [o \in Occ |-> IF o \in Unaccepted THEN blames[o] + 1 ELSE blames[o]]
  /\ failedReq' = [p \in Paths |-> [v \in Vers |->
       IF \E o \in Unaccepted : op[o] = p /\ ov[o] = v
         THEN failedReq[p][v] + 1 ELSE failedReq[p][v]]]
  /\ UNCHANGED <<disk, blob, jdur, jvol, st, op, ov, car, nid, sees, cur, inreq,
                 phase, first, sentG, afterLeft, unseenShed, lost, answered, cutG,
                 undone, crashes, sends, edits>>

(* The blamed pictures leave: the lines are synced, then the session goes  *)
(* on (and may send again).                                                *)
Leave ==
  /\ phase = "Up" /\ pend \in {"refused", "failed"}
  /\ LET lines == {Fact("settled", 0, 0, 0, cur, "end")} \cup
                  (IF KeepRefused THEN {}
                   ELSE {Fact("left", o, op[o], ov[o], cur, pend) : o \in blamed}) IN
       /\ st' = [o \in Occ |-> IF o \in blamed /\ ~KeepRefused THEN "left" ELSE st[o]]
       /\ IF LeaveUnsynced
            THEN jvol' = jvol \cup lines /\ UNCHANGED jdur
            ELSE jdur' = jdur \cup jvol \cup lines /\ jvol' = {}
  /\ pend' = "none" /\ blamed' = {} /\ inreq' = {}
  /\ UNCHANGED <<disk, blob, op, ov, car, nid, sees, cur, phase, ghosts, crashes,
                 sends, edits>>

(* A cut drops the item a picture is part of. *)
Cut(o) ==
  /\ phase = "Up" /\ pend = "none" /\ st[o] \in {"held", "left"}
  /\ st' = [st EXCEPT ![o] = "gone"]
  /\ jvol' = jvol \cup {Fact("cut", o, 0, 0, 0, "-")}
  /\ cutG' = cutG \cup {o}
  /\ UNCHANGED <<disk, blob, jdur, op, ov, car, nid, sees, pend, cur, inreq,
                 blamed, phase, first, sentG, blames, failedReq, judged,
                 afterLeft, unseenShed, lost, answered, undone, crashes, sends, edits>>

(* A crash: any of the unsynced lines are lost, bytes that were not yet    *)
(* durable are gone, and so is everything in memory.                       *)
Crash ==
  /\ phase = "Up" /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1 /\ phase' = "Down"
  /\ \E keep \in SUBSET jvol : jdur' = jdur \cup keep
  /\ jvol' = {}
  /\ blob' = [p \in Paths |-> [v \in Vers |->
                IF blob[p][v] = "written" THEN "none" ELSE blob[p][v]]]
  /\ st' = [o \in Occ |-> IF st[o] = "free" THEN "free" ELSE "gone"]
  /\ car' = [o \in Occ |-> FALSE]
  /\ pend' = "none" /\ blamed' = {} /\ inreq' = {}
  /\ UNCHANGED <<disk, op, ov, nid, sees, cur, ghosts, sends, edits>>

Pic(o) == {f \in jdur : f.k = "pic" /\ f.o = o}
Ver(o) == (CHOOSE f \in Pic(o) : TRUE).v
SaidLeft(o) == ~ForgetLeft /\ \E f \in jdur : f.k = "left" /\ f.o = o
SaidCut(o) == \E f \in jdur : f.k = "cut" /\ f.o = o
Settled(r) == \E g \in jdur : g.k = "settled" /\ g.r = r
Open(o) == {f.r : f \in {g \in jdur : g.k = "sent" /\ g.o = o /\ ~Settled(g.r)}}
Last(S) == CHOOSE r \in S : \A q \in S : q <= r
Fate(o) ==
  IF Pic(o) = {} THEN (IF st[o] = "free" THEN "free" ELSE "gone")
  ELSE IF SaidLeft(o) THEN "left"
  ELSE IF SaidCut(o) THEN "gone"
  ELSE IF ~TrustSent /\ Open(o) # {} /\ ~Accepted(jdur, op[o], Ver(o)) THEN "unsure"
  ELSE IF blob[op[o]][Ver(o)] = "durable" THEN "held"
  ELSE "missing"

(* Resume: the conversation is what the durable lines say. A picture in a  *)
(* request of unknown end leaves (the mutant holds it). A named picture    *)
(* whose bytes are gone gets a line and words; the path is not read (the   *)
(* mutant reads it).                                                       *)
Resume ==
  /\ phase = "Down" /\ phase' = "Up"
  /\ st' = [o \in Occ |->
       IF Fate(o) = "unsure" THEN "left"
       ELSE IF Fate(o) = "missing" THEN (IF Reread THEN "held" ELSE "left")
       ELSE Fate(o)]
  /\ ov' = [o \in Occ |->
       IF Pic(o) = {} THEN ov[o]
       ELSE IF Fate(o) = "missing" /\ Reread THEN disk[op[o]]
       ELSE Ver(o)]
  /\ car' = [o \in Occ |->
       /\ Pic(o) # {}
       /\ \/ \E f \in jdur : f.k = "sent" /\ f.o = o
          \/ Accepted(jdur, op[o], Ver(o))]
  /\ blob' = [p \in Paths |-> [v \in Vers |->
       IF Reread /\ \E o \in Occ : Fate(o) = "missing" /\ op[o] = p /\ disk[p] = v
         THEN "durable" ELSE blob[p][v]]]
  /\ jdur' = jdur
       \cup {Fact("left", o, op[o], Ver(o), Last(Open(o)), "unknown") :
               o \in {q \in Occ : Fate(q) = "unsure"}}
       \cup (IF Reread THEN {}
             ELSE {Fact("left", o, op[o], Ver(o), 0, "missing") :
                     o \in {q \in Occ : Fate(q) = "missing"}})
  /\ undone' = (undone \/ \E o \in cutG : Fate(o) # "gone")
  /\ UNCHANGED <<disk, jvol, op, nid, sees, pend, cur, inreq, blamed, first, sentG,
                 blames, failedReq, judged, afterLeft, unseenShed, lost, answered,
                 cutG, crashes, sends, edits>>

Next ==
  \/ Sync \/ Switch \/ Shed \/ Mark \/ SendOk \/ SendStays \/ Leave \/ Crash \/ Resume
  \/ \E w \in {"refused", "failed"} : SendFails(w)
  \/ \E p \in Paths : Edit(p) \/ Stage(p) \/ \E v \in Vers : Lose(p, v)
  \/ \E o \in Occ : Fsync(o) \/ Line(o) \/ Miss(o) \/ Cut(o)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Properties. *)

(* The bytes are durable before any line names them. *)
BytesBeforeLine ==
  \A f \in J : f.k = "pic" => (blob[f.p][f.v] = "durable" \/ <<f.p, f.v>> \in lost)

(* Whatever a request carries is the bytes the read took: never the file   *)
(* as it is now.                                                           *)
SameBytesOrWords == \A s \in sentG : s.v = first[s.o]

(* A denied read leaves nothing: no bytes in the store, no line, nothing   *)
(* in any request.                                                         *)
DenyLeavesNothing ==
  \A p \in Denied :
    /\ \A v \in Vers : blob[p][v] = "none"
    /\ \A f \in J : f.p # p
    /\ \A s \in sentG : s.p # p

(* Only a model that takes images is sent one. *)
NoImagesNoBytes == \A s \in sentG : s.sees

(* Over every life of the process, a picture is blamed for one failed      *)
(* request at most: it does not ride in the next, before or after a crash. *)
OneBlame == \A o \in Occ : blames[o] <= 1

(* A picture that left has a durable line that says so: a resume agrees.   *)
LeftIsDurable == \A o \in Occ : st[o] = "left" => \E f \in jdur : f.k = "left" /\ f.o = o

(* And it is never sent again, in this life or after a resume.             *)
LeftNeverSent == afterLeft = {}

(* Reading a file again after it failed does not go on: the same bytes are *)
(* in Bar judged failures at most, over every life.                        *)
FailuresBounded == \A p \in Paths : \A v \in Vers : failedReq[p][v] <= Bar

(* What leaves for room, some request has carried: the model has had it.   *)
(* One way round is known and kept: a crash loses the line of a cut, the   *)
(* resume brings back what the cut had dropped, and then more pictures can *)
(* be new than a request may bring (the probe UndoneCut).                  *)
ShedOnlySeen == unseenShed = {} \/ undone

(* A picture is blamed only for a request the provider judged, or may      *)
(* have: not for a key, a quota or the person's stop.                      *)
OnlyJudgedBlames ==
  \A f \in J : (f.k = "left" /\ f.w \in {"refused", "failed"}) => f.r \in judged

(* Probe target: words never stand for bytes that the store lost.          *)
NeverMissing == \A o \in Occ : ~(st[o] = "left" /\ <<op[o], ov[o]>> \in lost)

(* Probe target: nothing leaves for room before a request carried it.      *)
NeverUnseen == unseenShed = {}

(* Probe target: a path is one picture at most.                            *)
OnePerPath == \A o, q \in Held : op[o] = op[q] => o = q

(* Probe target: bytes a response accepted never leave as "unknown".       *)
AnsweredStay ==
  \A f \in jdur : (f.k = "left" /\ f.w = "unknown") => <<f.p, f.v>> \notin answered

=============================================================================
