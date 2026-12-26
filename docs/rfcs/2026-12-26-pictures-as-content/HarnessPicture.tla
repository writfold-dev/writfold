---------------------------- MODULE HarnessPicture ----------------------------
(***************************************************************************)
(* A picture in a session's record: a draft                                *)
(* (docs/rfcs/2026-12-26-pictures-as-content.md).                          *)
(*                                                                         *)
(* HarnessJournal.tla is the journal and its calls. This model is what a   *)
(* picture adds beside it: bytes kept in a store of the session, a journal *)
(* line that names them, requests that carry them, and what a failed       *)
(* request, a cut, a crash and a resume do.                                *)
(*                                                                         *)
(* A read that was judged and held writes the file's bytes to the store    *)
(* (Stage), makes them durable (Fsync) and only then appends the line that *)
(* names them (Line). The line is not synced by itself, as a result's line *)
(* is not today: a crash may lose it. A request carries every held picture *)
(* when the model takes images. A request that fails after it was sent     *)
(* blames the pictures no response has accepted: a line that says they     *)
(* left is synced, and only then is anything sent again (Leave). A picture *)
(* may also leave for room (Shed), and a cut drops it with its item (Cut). *)
(* A crash loses what is volatile: unsynced lines, bytes not yet durable,  *)
(* the conversation in memory. The store may lose a picture while the      *)
(* session is down (LoseBlob: a cleaned folder, another machine). Resume   *)
(* rebuilds the conversation from the durable lines; a named picture whose *)
(* bytes are gone gets a line that says so and words in its place. The     *)
(* file at the path may change at any time (Edit) and is never read again  *)
(* for a picture already named.                                            *)
(*                                                                         *)
(* A path is read at most once here, so "the bytes of the first read" is   *)
(* one value. A second read of a path is a second picture.                 *)
(*                                                                         *)
(* Mutants (each must fail):                                               *)
(*   LineFirst      the line is appended before the bytes are durable      *)
(*   StoreOnDeny    the bytes are written before the read is judged        *)
(*   Reread         resume reads the path again when the bytes are gone    *)
(*   KeepRefused    a failed request leaves its pictures in place          *)
(*   LeaveUnsynced  the line that says a picture left is not synced        *)
(*   ForgetLeft     resume does not read the lines that say what left      *)
(*   BytesForAll    a request carries pictures whatever the model takes    *)
(*                                                                         *)
(* Probes (each reaches the state its name denies):                        *)
(*   WordsAfterLoss      a resume finds bytes gone and words stand         *)
(*   SecondLifeFailure   a crash between a failure and its line lets the   *)
(*                       picture ride in one more failed request           *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Pics, Denied, MaxCrashes, MaxSends, MaxEdits,
          LineFirst, StoreOnDeny, Reread, KeepRefused, LeaveUnsynced,
          ForgetLeft, BytesForAll

Vers == 0..MaxEdits
Unset == MaxEdits + 1

VARIABLES
  disk,      \* per path: the version of the file there now
  blob,      \* per path and version: "none" | "written" | "durable"
  jdur,      \* journal lines that are durable
  jvol,      \* journal lines appended and not yet synced
  rd,        \* per path: its read: "no" | "staged" | "synced" | "done" (volatile)
  rv,        \* per path: the version that read took (volatile)
  conv,      \* per path: "none" | "held" | "left" (volatile; rebuilt on resume)
  cv,        \* per path: the version the conversation holds
  sees,      \* the session's model takes images
  pend,      \* "none" | "failed": a sent request failed, its pictures have not left
  blamed,    \* the pictures that failure blames
  phase,     \* "Up" | "Down"
  first,     \* ghost: per path, the version its read took, or Unset
  sent,      \* ghost: every [p, v, sees] that left in a request
  failsLife, \* ghost: per path, failed requests that blamed it in this life
  failsEver, \* ghost: the same, over every life
  afterLeft, \* ghost: pictures sent after a durable line said they left
  lostBlob,  \* ghost: paths whose stored bytes were taken away from outside
  crashes, sends, edits

vars == <<disk, blob, jdur, jvol, rd, rv, conv, cv, sees, pend, blamed, phase,
          first, sent, failsLife, failsEver, afterLeft, lostBlob, crashes, sends, edits>>

Fact(k, p, v) == [k |-> k, p |-> p, v |-> v]
J == jdur \cup jvol

TypeOK ==
  /\ disk \in [Pics -> Vers]
  /\ blob \in [Pics -> [Vers -> {"none", "written", "durable"}]]
  /\ rd \in [Pics -> {"no", "staged", "synced", "done"}]
  /\ conv \in [Pics -> {"none", "held", "left"}]
  /\ sees \in BOOLEAN
  /\ pend \in {"none", "failed"}
  /\ blamed \subseteq Pics
  /\ phase \in {"Up", "Down"}
  /\ first \in [Pics -> Vers \cup {Unset}]

Init ==
  /\ disk = [p \in Pics |-> 0]
  /\ blob = [p \in Pics |-> [v \in Vers |-> "none"]]
  /\ jdur = {} /\ jvol = {}
  /\ rd = [p \in Pics |-> "no"] /\ rv = [p \in Pics |-> 0]
  /\ conv = [p \in Pics |-> "none"] /\ cv = [p \in Pics |-> 0]
  /\ sees = TRUE /\ pend = "none" /\ blamed = {} /\ phase = "Up"
  /\ first = [p \in Pics |-> Unset]
  /\ sent = {} /\ afterLeft = {} /\ lostBlob = {}
  /\ failsLife = [p \in Pics |-> 0] /\ failsEver = [p \in Pics |-> 0]
  /\ crashes = 0 /\ sends = 0 /\ edits = 0

(* The file at a path changes. *)
Edit(p) ==
  /\ edits < MaxEdits /\ disk[p] < MaxEdits
  /\ disk' = [disk EXCEPT ![p] = @ + 1] /\ edits' = edits + 1
  /\ UNCHANGED <<blob, jdur, jvol, rd, rv, conv, cv, sees, pend, blamed, phase,
                 first, sent, failsLife, failsEver, afterLeft, lostBlob, crashes, sends>>

(* A read of a picture, for a model that takes one: the bytes are written  *)
(* to the store. A denied read never gets here (the mutant writes first    *)
(* and is judged after).                                                   *)
Stage(p) ==
  /\ phase = "Up" /\ pend = "none" /\ sees
  /\ rd[p] = "no" /\ first[p] = Unset
  /\ p \notin Denied \/ StoreOnDeny
  /\ blob' = [blob EXCEPT ![p][disk[p]] = "written"]
  /\ rd' = [rd EXCEPT ![p] = "staged"] /\ rv' = [rv EXCEPT ![p] = disk[p]]
  /\ first' = [first EXCEPT ![p] = disk[p]]
  /\ UNCHANGED <<disk, jdur, jvol, conv, cv, sees, pend, blamed, phase, sent,
                 failsLife, failsEver, afterLeft, lostBlob, crashes, sends, edits>>

Fsync(p) ==
  /\ phase = "Up" /\ rd[p] = "staged" /\ p \notin Denied
  /\ blob' = [blob EXCEPT ![p][rv[p]] = "durable"]
  /\ rd' = [rd EXCEPT ![p] = "synced"]
  /\ UNCHANGED <<disk, jdur, jvol, rv, conv, cv, sees, pend, blamed, phase, first,
                 sent, failsLife, failsEver, afterLeft, lostBlob, crashes, sends, edits>>

(* The result's line names the bytes; the conversation holds the picture. *)
Line(p) ==
  /\ phase = "Up" /\ p \notin Denied
  /\ rd[p] = "synced" \/ (LineFirst /\ rd[p] = "staged")
  /\ jvol' = jvol \cup {Fact("pic", p, rv[p])}
  /\ conv' = [conv EXCEPT ![p] = "held"] /\ cv' = [cv EXCEPT ![p] = rv[p]]
  /\ rd' = [rd EXCEPT ![p] = "done"]
  /\ UNCHANGED <<disk, blob, jdur, rv, sees, pend, blamed, phase, first, sent,
                 failsLife, failsEver, afterLeft, lostBlob, crashes, sends, edits>>

(* Some later synced write (the next call's intent) makes the lines durable. *)
Sync ==
  /\ phase = "Up" /\ jvol # {}
  /\ jdur' = jdur \cup jvol /\ jvol' = {}
  /\ UNCHANGED <<disk, blob, rd, rv, conv, cv, sees, pend, blamed, phase, first,
                 sent, failsLife, failsEver, afterLeft, lostBlob, crashes, sends, edits>>

(* The session changes its model. *)
Switch ==
  /\ phase = "Up" /\ pend = "none"
  /\ sees' = ~sees
  /\ UNCHANGED <<disk, blob, jdur, jvol, rd, rv, conv, cv, pend, blamed, phase,
                 first, sent, failsLife, failsEver, afterLeft, lostBlob, crashes,
                 sends, edits>>

Carried == {p \in Pics : conv[p] = "held" /\ (sees \/ BytesForAll)}
Accepted == {p \in Pics : Fact("ok", p, 0) \in J}

Leaves(carried) ==
  /\ sent' = sent \cup {[p |-> p, v |-> cv[p], sees |-> sees] : p \in carried}
  /\ afterLeft' = afterLeft \cup {p \in carried : Fact("left", p, 0) \in jdur}
  /\ sends' = sends + 1

(* A request is answered: every picture it carried is accepted. *)
SendOk ==
  /\ phase = "Up" /\ pend = "none" /\ sends < MaxSends
  /\ Leaves(Carried)
  /\ jvol' = jvol \cup {Fact("ok", p, 0) : p \in Carried}
  /\ UNCHANGED <<disk, blob, jdur, rd, rv, conv, cv, sees, pend, blamed, phase,
                 first, failsLife, failsEver, lostBlob, crashes, edits>>

(* A request was sent and failed for good. *)
SendFails ==
  /\ phase = "Up" /\ pend = "none" /\ sends < MaxSends
  /\ Leaves(Carried)
  /\ pend' = "failed" /\ blamed' = Carried \ Accepted
  /\ failsLife' = [p \in Pics |-> IF p \in Carried \ Accepted THEN failsLife[p] + 1
                                   ELSE failsLife[p]]
  /\ failsEver' = [p \in Pics |-> IF p \in Carried \ Accepted THEN failsEver[p] + 1
                                   ELSE failsEver[p]]
  /\ UNCHANGED <<disk, blob, jdur, jvol, rd, rv, conv, cv, sees, phase, first,
                 lostBlob, crashes, edits>>

(* The blamed pictures leave: the line is synced, then the session goes on *)
(* (and may send again).                                                   *)
Leave ==
  /\ phase = "Up" /\ pend = "failed"
  /\ IF KeepRefused
       THEN UNCHANGED <<conv, jdur, jvol>>
       ELSE /\ conv' = [p \in Pics |-> IF p \in blamed THEN "left" ELSE conv[p]]
            /\ IF LeaveUnsynced
                 THEN /\ jvol' = jvol \cup {Fact("left", p, 0) : p \in blamed}
                      /\ UNCHANGED jdur
                 ELSE /\ jdur' = jdur \cup jvol \cup {Fact("left", p, 0) : p \in blamed}
                      /\ jvol' = {}
  /\ pend' = "none" /\ blamed' = {}
  /\ UNCHANGED <<disk, blob, rd, rv, cv, sees, phase, first, sent, failsLife,
                 failsEver, afterLeft, lostBlob, crashes, sends, edits>>

(* A held picture leaves for room, before a request. *)
Shed(p) ==
  /\ phase = "Up" /\ pend = "none" /\ conv[p] = "held"
  /\ conv' = [conv EXCEPT ![p] = "left"]
  /\ jdur' = jdur \cup jvol \cup {Fact("left", p, 0)} /\ jvol' = {}
  /\ UNCHANGED <<disk, blob, rd, rv, cv, sees, pend, blamed, phase, first, sent,
                 failsLife, failsEver, afterLeft, lostBlob, crashes, sends, edits>>

(* A cut drops the item a picture is part of. *)
Cut(p) ==
  /\ phase = "Up" /\ pend = "none" /\ conv[p] # "none"
  /\ conv' = [conv EXCEPT ![p] = "none"]
  /\ jvol' = jvol \cup {Fact("cut", p, 0)}
  /\ UNCHANGED <<disk, blob, jdur, rd, rv, cv, sees, pend, blamed, phase, first,
                 sent, failsLife, failsEver, afterLeft, lostBlob, crashes, sends, edits>>

(* A crash: some of the unsynced lines are lost, bytes that were not yet   *)
(* durable are gone, and so is everything in memory.                       *)
Crash ==
  /\ phase = "Up" /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1 /\ phase' = "Down"
  /\ \E keep \in SUBSET jvol : jdur' = jdur \cup keep
  /\ jvol' = {}
  /\ blob' = [p \in Pics |-> [v \in Vers |->
                IF blob[p][v] = "written" THEN "none" ELSE blob[p][v]]]
  /\ rd' = [p \in Pics |-> "no"]
  /\ conv' = [p \in Pics |-> "none"]
  /\ pend' = "none" /\ blamed' = {}
  /\ failsLife' = [p \in Pics |-> 0]
  /\ UNCHANGED <<disk, rv, cv, sees, first, sent, failsEver, afterLeft, lostBlob,
                 sends, edits>>

(* The store loses a picture while the session is down. *)
LoseBlob(p) ==
  /\ phase = "Down" /\ p \notin lostBlob
  /\ blob' = [blob EXCEPT ![p] = [v \in Vers |-> "none"]]
  /\ lostBlob' = lostBlob \cup {p}
  /\ UNCHANGED <<disk, jdur, jvol, rd, rv, conv, cv, sees, pend, blamed, phase,
                 first, sent, failsLife, failsEver, afterLeft, crashes, sends, edits>>

Named(p) == {f \in jdur : f.k = "pic" /\ f.p = p}
Ver(p) == (CHOOSE f \in Named(p) : TRUE).v
SaidLeft(p) == Fact("left", p, 0) \in jdur /\ ~ForgetLeft
SaidCut(p) == Fact("cut", p, 0) \in jdur
There(p) == Named(p) # {} /\ blob[p][Ver(p)] = "durable"
Missing == {p \in Pics : Named(p) # {} /\ ~SaidLeft(p) /\ ~SaidCut(p) /\ ~There(p)}

(* Resume: the conversation is what the durable lines say. A named picture *)
(* whose bytes are gone gets a line and words; the path is not read (the   *)
(* mutant reads it).                                                       *)
Resume ==
  /\ phase = "Down" /\ phase' = "Up"
  /\ conv' = [p \in Pics |->
       IF SaidLeft(p) THEN "left"
       ELSE IF SaidCut(p) \/ Named(p) = {} THEN "none"
       ELSE IF There(p) \/ Reread THEN "held"
       ELSE "left"]
  /\ cv' = [p \in Pics |->
       IF Named(p) = {} THEN cv[p]
       ELSE IF p \in Missing /\ Reread THEN disk[p]
       ELSE Ver(p)]
  /\ IF Reread
       THEN /\ blob' = [p \in Pics |-> IF p \in Missing
                          THEN [blob[p] EXCEPT ![disk[p]] = "durable"] ELSE blob[p]]
            /\ UNCHANGED jdur
       ELSE /\ jdur' = jdur \cup {Fact("left", p, 0) : p \in Missing}
            /\ UNCHANGED blob
  /\ UNCHANGED <<disk, jvol, rd, rv, sees, pend, blamed, first, sent, failsLife,
                 failsEver, afterLeft, lostBlob, crashes, sends, edits>>

Next ==
  \/ Sync \/ Switch \/ SendOk \/ SendFails \/ Leave \/ Crash \/ Resume
  \/ \E p \in Pics : Edit(p) \/ Stage(p) \/ Fsync(p) \/ Line(p) \/ Shed(p)
                     \/ Cut(p) \/ LoseBlob(p)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Properties. *)

(* The bytes are durable before any line names them. *)
BytesBeforeLine ==
  \A f \in J : f.k = "pic" => (blob[f.p][f.v] = "durable" \/ f.p \in lostBlob)

(* A held picture has its bytes. *)
HeldHasBytes == \A p \in Pics : conv[p] = "held" => blob[p][cv[p]] = "durable"

(* Whatever a request carries is the bytes the read took: never the file   *)
(* as it is now.                                                           *)
SameBytesOrWords == \A s \in sent : s.v = first[s.p]

(* A denied read leaves nothing: no bytes in the store, no line, nothing   *)
(* in any request.                                                         *)
DenyLeavesNothing ==
  \A p \in Denied :
    /\ \A v \in Vers : blob[p][v] = "none"
    /\ \A f \in J : f.p # p
    /\ \A s \in sent : s.p # p

(* Only a model that takes images is sent one. *)
NoImagesNoBytes == \A s \in sent : s.sees

(* In one life of the process a picture is blamed for one failed request   *)
(* at most: it does not ride in the next.                                  *)
NoBrick == \A p \in Pics : failsLife[p] <= 1

(* A picture that left has a durable line that says so: a resume agrees.   *)
LeftIsDurable == \A p \in Pics : conv[p] = "left" => Fact("left", p, 0) \in jdur

(* And it is never sent again, in this life or after a resume.             *)
LeftNeverSent == afterLeft = {}

(* Probe target: words never stand for bytes that the store lost.          *)
(* Expected to be violated (the state is reachable).                       *)
NeverMissing == \A p \in Pics : ~(conv[p] = "left" /\ p \in lostBlob)

(* Probe target: over every life, one failed request at most. Expected to  *)
(* be violated: a crash between the failure and its line.                  *)
OneFailureEver == \A p \in Pics : failsEver[p] <= 1

=============================================================================
