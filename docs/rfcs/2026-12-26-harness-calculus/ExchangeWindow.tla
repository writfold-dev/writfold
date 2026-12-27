--------------------------- MODULE ExchangeWindow ---------------------------
(***************************************************************************)
(* One edit of a file that exists, beside a writer that takes no lock of   *)
(* ours (an editor, Git, a process). The performer reads, compares again,  *)
(* writes the new bytes to a file beside the name and puts it in place.    *)
(* Between the compare and that last step the other writer may write:     *)
(* spec/HarnessEdit.tla has this window (its probe WindowLoss). Here the   *)
(* last step is either a rename, as today, or an exchange: the new file    *)
(* takes the name and whatever stood there comes back in the same step.    *)
(* What came back is compared with what the edit was computed from. If it  *)
(* differs the two are exchanged back and the call is refused.             *)
(*                                                                         *)
(* A file is an inode with bytes (a version number). The other writer      *)
(* replaces the file (a new inode under the name), writes it in place, or, *)
(* with Late, opens it and writes later through what it holds open.        *)
(* An outside version is lost when the performer removed the inode that    *)
(* holds it.                                                               *)
(*                                                                         *)
(* Probes: Rename (today's last step: a write in the window is lost),      *)
(* LateWriter (a writer that holds the file open and writes after the      *)
(* exchange writes into the file that came back, which is then removed),   *)
(* Flicker (a call that ends refused had its bytes under the name for a    *)
(* while). Not modelled: a stop of the host (ChangeCrash.tla), file        *)
(* systems without an exchange, a second edit.                             *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxOutside, Exchange, Late

VARIABLES
  name,      \* the inode under the path
  content,   \* per inode: the version of its bytes; 0 for an inode not yet made
  nextI, nextV,
  outsideV,  \* versions the other writer wrote
  phase,     \* "Idle", "Read", "Checked", "Swapped", "Back", "Done"
  pre,       \* the version the edit was computed from, and compared with
  ours,      \* the inode of the new file; 0 none
  mine,      \* the version of the new bytes; 0 none
  given,     \* the inode an exchange gave back; 0 none
  held,      \* the inode the other writer holds open; 0 none
  unlinked,  \* inodes the performer removed
  kept,      \* inodes the performer left beside the file under a name that says so
  answer,    \* "none", "written", "refused"
  outs

vars == <<name, content, nextI, nextV, outsideV, phase, pre, ours, mine, given, held,
          unlinked, kept, answer, outs>>

Inodes == 1..(2 + MaxOutside)
Vers == 1..(2 + MaxOutside)

TypeOK ==
  /\ name \in Inodes
  /\ content \in [Inodes -> Vers \cup {0}]
  /\ phase \in {"Idle", "Read", "Checked", "Swapped", "Back", "Done"}
  /\ answer \in {"none", "written", "refused"}
  /\ unlinked \subseteq Inodes /\ kept \subseteq Inodes

Init ==
  /\ name = 1 /\ content = [i \in Inodes |-> IF i = 1 THEN 1 ELSE 0]
  /\ nextI = 2 /\ nextV = 2 /\ outsideV = {1}
  /\ phase = "Idle" /\ pre = 0 /\ ours = 0 /\ mine = 0 /\ given = 0 /\ held = 0
  /\ unlinked = {} /\ kept = {} /\ answer = "none" /\ outs = 0

Read ==
  /\ phase = "Idle"
  /\ pre' = content[name] /\ phase' = "Read"
  /\ UNCHANGED <<name, content, nextI, nextV, outsideV, ours, mine, given, held, unlinked, kept, answer, outs>>

(* The compare, and the new bytes written beside the name. *)
Check ==
  /\ phase = "Read"
  /\ IF content[name] = pre
       THEN /\ ours' = nextI /\ mine' = nextV
            /\ content' = [content EXCEPT ![nextI] = nextV]
            /\ nextI' = nextI + 1 /\ nextV' = nextV + 1
            /\ phase' = "Checked" /\ answer' = answer
       ELSE /\ phase' = "Done" /\ answer' = "refused"
            /\ UNCHANGED <<ours, mine, content, nextI, nextV>>
  /\ UNCHANGED <<name, outsideV, pre, given, held, unlinked, kept, outs>>

(* The last step: a rename removes what stood under the name; an exchange *)
(* gives it back.                                                          *)
Publish ==
  /\ phase = "Checked"
  /\ name' = ours
  /\ IF Exchange
       THEN /\ given' = name /\ phase' = "Swapped"
            /\ UNCHANGED <<unlinked, answer>>
       ELSE /\ unlinked' = unlinked \cup {name} /\ phase' = "Done" /\ answer' = "written"
            /\ given' = given
  /\ UNCHANGED <<content, nextI, nextV, outsideV, pre, ours, mine, held, kept, outs>>

(* What came back is compared. As decided: it is removed. Otherwise the   *)
(* two are exchanged back.                                                 *)
Settle ==
  /\ phase = "Swapped"
  /\ IF content[given] = pre
       THEN /\ unlinked' = unlinked \cup {given} /\ phase' = "Done" /\ answer' = "written"
            /\ UNCHANGED <<name, given>>
       ELSE /\ name' = given /\ given' = name /\ phase' = "Back"
            /\ UNCHANGED <<unlinked, answer>>
  /\ UNCHANGED <<content, nextI, nextV, outsideV, pre, ours, mine, held, kept, outs>>

(* After the exchange back: the new file is removed if it came back as it *)
(* was written; anything else is kept and named in the answer.             *)
Finish ==
  /\ phase = "Back"
  /\ IF given = ours /\ content[given] = mine
       THEN unlinked' = unlinked \cup {given} /\ kept' = kept
       ELSE kept' = kept \cup {given} /\ unlinked' = unlinked
  /\ phase' = "Done" /\ answer' = "refused"
  /\ UNCHANGED <<name, content, nextI, nextV, outsideV, pre, ours, mine, given, held, outs>>

(* The other writer replaces the file: a new inode under the name. *)
Replace ==
  /\ outs < MaxOutside
  /\ content' = [content EXCEPT ![nextI] = nextV]
  /\ name' = nextI /\ outsideV' = outsideV \cup {nextV}
  /\ nextI' = nextI + 1 /\ nextV' = nextV + 1 /\ outs' = outs + 1
  /\ UNCHANGED <<phase, pre, ours, mine, given, held, unlinked, kept, answer>>

(* The other writer writes the file under the name in place, and is done. *)
Scribble ==
  /\ outs < MaxOutside
  /\ content' = [content EXCEPT ![name] = nextV]
  /\ outsideV' = outsideV \cup {nextV} /\ nextV' = nextV + 1 /\ outs' = outs + 1
  /\ UNCHANGED <<name, nextI, phase, pre, ours, mine, given, held, unlinked, kept, answer>>

(* The other writer opens the file, and writes later through what it holds. *)
Open ==
  /\ Late /\ held = 0 /\ outs < MaxOutside
  /\ held' = name
  /\ UNCHANGED <<name, content, nextI, nextV, outsideV, phase, pre, ours, mine, given, unlinked, kept, answer, outs>>

LateWrite ==
  /\ held # 0 /\ outs < MaxOutside
  /\ content' = [content EXCEPT ![held] = nextV]
  /\ outsideV' = outsideV \cup {nextV} /\ nextV' = nextV + 1 /\ outs' = outs + 1
  /\ held' = 0
  /\ UNCHANGED <<name, nextI, phase, pre, ours, mine, given, unlinked, kept, answer>>

Next == Read \/ Check \/ Publish \/ Settle \/ Finish \/ Replace \/ Scribble \/ Open \/ LateWrite

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* An outside version other than the one the edit was computed from, in an *)
(* inode the performer removed.                                            *)
lost == {v \in outsideV \ {pre} : \E i \in unlinked : content[i] = v}

(* Nothing another writer wrote is removed by the performer. *)
NoLostEdit == lost = {}

(* After a refusal the new file is not under the name. *)
RefusedStands == answer = "refused" => name # ours

(* A call that says "written" replaced the bytes it was computed from. *)
WrittenOverPre == (answer = "written" /\ given # 0) => content[given] = pre

(* Probe: the new bytes are never under the name in a call that is then   *)
(* refused. False: for a while they are.                                   *)
NeverShown == phase # "Back"
=============================================================================
