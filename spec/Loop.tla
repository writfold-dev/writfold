-------------------------------- MODULE Loop --------------------------------
EXTENDS Naturals, FiniteSets, TLC

(***************************************************************************
`plan again` (#77; docs/rfcs/2026-11-21-loops.md;
crates/writfold-kb/src/plan/again.rs; writfold_core::plan::round). A loop
step's rounds are splice files under it, named by ordinal
(`splice-<parent>~<body>.<n>.json`) and published create-new, exactly as
spec/RunGraph.tla models any splice; this model adds what is new: the bound
`Max` on how many rounds `plan again` may write.

Sessions decide outside the clone's write lock (they count the rounds in
the clone and ask the kernel: again only while rounds < Max), then publish
under the lock: with `Recheck` they first re-check that no round was added
since they counted (the existing splice re-check); the file is created new,
and a name already taken is a conflict (nothing written). A crash kills a
clone's sessions between any two steps. With two clones, Merge copies one
clone's files into the other as a set union, refused when the two hold
different bytes under one name (Git's add/add conflict, left to the user).
A file's bytes carry their writer, so two sessions never write equal bytes.

Mutants (constants, one per configuration): AgainChecksMax (the kernel's
rounds < Max), Recheck.

Premise adoption (#327; docs/rfcs/2026-12-02-premise-pins.md, "Adoption:
implementation amendment"; crates/writfold-kb/src/plan/adopt.rs;
writfold_core::plan::adopt) is the same append: one create-new file per
adoption, named by the step, the premise and an ordinal
(`plan/adoptions/adopt-<step>@<record>.<n>.json`), under the write lock
with the ordinal re-checked. With `Adopt` on, a done step relies on one
premise record whose revision its done event recorded (`Recorded`). Other
writers edit the record in a clone's work tree at any moment, without the
lock. An operator reads the plan's status, reviews the revision it shows
and names it (`--revision`); the command hashes the record (outside the
lock), refuses when the record is not at the named revision or is at the
revision already in force, decides the next ordinal, and publishes under
the lock. A crash kills a clone's operators between any two steps. A
status read compares the present revision with the one in force (the
newest adoption's, else the recorded one) and writes nothing. Merge copies
adoption files as it copies rounds.

Mutants of the adoption (constants): AdoptChecksNamed (FALSE: the kernel's
`named` dropped, so the latest revision is adopted), AdoptAppends (FALSE:
the adoption rewrites the done event's revision instead of adding a file),
StatusAdopts (TRUE: a status read takes a moved record as held, adopting
the latest revision silently).
***************************************************************************)
CONSTANTS Max, Topology, AgainChecksMax, Recheck, MaxCrashes,
          Adopt, AdoptChecksNamed, AdoptAppends, StatusAdopts, MaxEdits

Sessions == {"s1", "s2"}
Clones == IF Topology = "separate" THEN {"c1", "c2"} ELSE {"c1"}
Home == [s \in Sessions |-> IF Topology = "same" \/ s = "s1" THEN "c1" ELSE "c2"]
Ordinals == 1..(Max + 2)

Ops == {"o1", "o2"}
Operators == IF Adopt THEN Ops ELSE {}
OHome == [o \in Ops |-> IF Topology = "same" \/ o = "o1" THEN "c1" ELSE "c2"]
Revs == {"A", "B", "C"}
Recorded == "A"
AOrds == 1..3
NoFile == [to |-> "none", named |-> "none", by |-> "none"]

VARIABLES
  files,    \* clone -> ordinal -> writer, or "none"
  pc,       \* session -> "idle" | "decided"
  want,     \* session -> the ordinal it decided to write (0: none)
  seen,     \* session -> the round count it decided on
  crashes,
  record,   \* clone -> the premise record's revision in its work tree
  edits,    \* edits made so far
  doneRev,  \* clone -> the revision the done event holds
  adopted,  \* clone -> ordinal -> an adoption file, or NoFile
  opc,      \* operator -> "idle" | "reviewed" | "decided"
  named,    \* operator -> the revision it reviewed and names
  hashed,   \* operator -> the revision its command read
  aord,     \* operator -> the ordinal it decided to write
  reads     \* every status reading: present, in force, held

loopVars == <<files, pc, want, seen>>
adoptVars == <<record, edits, doneRev, adopted, opc, named, hashed, aord, reads>>
vars == <<files, pc, want, seen, crashes, adoptVars>>

Rounds(c) == Cardinality({n \in Ordinals : files[c][n] /= "none"})

Taken(c) == {n \in AOrds : adopted[c][n] /= NoFile}
Newest(c) == CHOOSE n \in Taken(c) : \A m \in Taken(c) : m <= n
\* The revision in force: the newest adoption's, else the done event's.
InForce(c) == IF Taken(c) = {} THEN doneRev[c] ELSE adopted[c][Newest(c)].to
NextOrd(c) == IF Taken(c) = {} THEN 1 ELSE Newest(c) + 1

Init ==
  \* Round 1 comes with the plan, in every clone.
  /\ files = [c \in Clones |-> [n \in Ordinals |-> IF n = 1 THEN "plan" ELSE "none"]]
  /\ pc = [s \in Sessions |-> "idle"]
  /\ want = [s \in Sessions |-> 0]
  /\ seen = [s \in Sessions |-> 0]
  /\ crashes = 0
  /\ record = [c \in Clones |-> Recorded]
  /\ edits = 0
  /\ doneRev = [c \in Clones |-> Recorded]
  /\ adopted = [c \in Clones |-> [n \in AOrds |-> NoFile]]
  /\ opc = [o \in Ops |-> "idle"]
  /\ named = [o \in Ops |-> "none"]
  /\ hashed = [o \in Ops |-> "none"]
  /\ aord = [o \in Ops |-> 0]
  /\ reads = {}

\* Outside the lock: count the rounds and ask the kernel.
Decide(s) ==
  LET r == Rounds(Home[s]) IN
  /\ pc[s] = "idle"
  /\ (~AgainChecksMax \/ r < Max)
  /\ r + 1 \in Ordinals
  /\ pc' = [pc EXCEPT ![s] = "decided"]
  /\ want' = [want EXCEPT ![s] = r + 1]
  /\ seen' = [seen EXCEPT ![s] = r]
  /\ UNCHANGED <<files, crashes, adoptVars>>

\* Under the lock: the re-check, then create-new.
Publish(s) ==
  LET c == Home[s] IN
  /\ pc[s] = "decided"
  /\ IF (Recheck => Rounds(c) = seen[s]) /\ files[c][want[s]] = "none"
       THEN files' = [files EXCEPT ![c][want[s]] = s]
       ELSE UNCHANGED files
  /\ pc' = [pc EXCEPT ![s] = "idle"]
  /\ UNCHANGED <<want, seen, crashes, adoptVars>>

Crash(c) ==
  /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ pc' = [s \in Sessions |-> IF Home[s] = c THEN "idle" ELSE pc[s]]
  /\ opc' = [o \in Ops |-> IF OHome[o] = c THEN "idle" ELSE opc[o]]
  /\ UNCHANGED <<files, want, seen, record, edits, doneRev, adopted, named, hashed, aord, reads>>

\* Pull `from`'s files into `into`, between invocations there.
Merge(from, into) ==
  /\ from /= into
  /\ \A s \in Sessions : Home[s] = into => pc[s] = "idle"
  /\ \A o \in Operators : OHome[o] = into => opc[o] = "idle"
  /\ \A n \in Ordinals : files[from][n] = "none" \/ files[into][n] = "none"
                          \/ files[from][n] = files[into][n]
  /\ \A n \in AOrds : adopted[from][n] = NoFile \/ adopted[into][n] = NoFile
                       \/ adopted[from][n] = adopted[into][n]
  /\ files' = [files EXCEPT ![into] =
       [n \in Ordinals |-> IF files[into][n] = "none" THEN files[from][n] ELSE files[into][n]]]
  /\ adopted' = [adopted EXCEPT ![into] =
       [n \in AOrds |-> IF adopted[into][n] = NoFile THEN adopted[from][n] ELSE adopted[into][n]]]
  /\ UNCHANGED <<pc, want, seen, crashes, record, edits, doneRev, opc, named, hashed, aord, reads>>

\* Another writer edits the premise record in a clone's work tree, without
\* the lock, at any moment.
Edit(c) ==
  /\ Adopt
  /\ edits < MaxEdits
  /\ \E v \in Revs \ {record[c]} : record' = [record EXCEPT ![c] = v]
  /\ edits' = edits + 1
  /\ UNCHANGED <<loopVars, crashes, doneRev, adopted, opc, named, hashed, aord, reads>>

\* `plan status`: the present revision against the one in force. A read
\* writes no file; it only says held or moved.
Status(c) ==
  /\ Adopt
  /\ LET held == record[c] = InForce(c) \/ StatusAdopts IN
       reads' = reads \cup {[present |-> record[c], inForce |-> InForce(c), held |-> held]}
  /\ UNCHANGED <<loopVars, crashes, record, edits, doneRev, adopted, opc, named, hashed, aord>>

\* An operator reviews the revision the status shows and names it.
Review(o) ==
  LET c == OHome[o] IN
  /\ opc[o] = "idle"
  /\ record[c] /= InForce(c)
  /\ opc' = [opc EXCEPT ![o] = "reviewed"]
  /\ named' = [named EXCEPT ![o] = record[c]]
  /\ UNCHANGED <<loopVars, crashes, record, edits, doneRev, adopted, hashed, aord, reads>>

\* `plan repin --premise`, outside the lock: hash the record, ask the
\* kernel (the named revision is the present one, which is not the one in
\* force), decide the next ordinal. A refusal writes nothing.
AdoptDecide(o) ==
  LET c == OHome[o] IN
  /\ opc[o] = "reviewed"
  /\ IF (AdoptChecksNamed => record[c] = named[o]) /\ record[c] /= InForce(c)
        /\ NextOrd(c) \in AOrds
       THEN /\ opc' = [opc EXCEPT ![o] = "decided"]
            /\ hashed' = [hashed EXCEPT ![o] = record[c]]
            /\ aord' = [aord EXCEPT ![o] = NextOrd(c)]
       ELSE /\ opc' = [opc EXCEPT ![o] = "idle"]
            /\ UNCHANGED <<hashed, aord>>
  /\ UNCHANGED <<loopVars, crashes, record, edits, doneRev, adopted, named, reads>>

\* Under the lock: the ordinal is still the next one and its name is free,
\* then create-new. The mutant rewrites the done event's revision instead.
AdoptPublish(o) ==
  LET c == OHome[o] IN
  /\ opc[o] = "decided"
  /\ IF AdoptAppends
       THEN /\ IF NextOrd(c) = aord[o] /\ adopted[c][aord[o]] = NoFile
                 THEN adopted' = [adopted EXCEPT ![c][aord[o]] =
                        [to |-> hashed[o], named |-> named[o], by |-> o]]
                 ELSE UNCHANGED adopted
            /\ UNCHANGED doneRev
       ELSE /\ doneRev' = [doneRev EXCEPT ![c] = hashed[o]]
            /\ UNCHANGED adopted
  /\ opc' = [opc EXCEPT ![o] = "idle"]
  /\ UNCHANGED <<loopVars, crashes, record, edits, named, hashed, aord, reads>>

Next ==
  \/ \E s \in Sessions : Decide(s) \/ Publish(s)
  \/ \E c \in Clones : Crash(c) \/ Edit(c) \/ Status(c)
  \/ \E a, b \in Clones : Merge(a, b)
  \/ \E o \in Operators : Review(o) \/ AdoptDecide(o) \/ AdoptPublish(o)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Rounds written in one clone never exceed the loop's max.
RoundsWithinMaxLocal == \A c \in Clones : Rounds(c) <= Max

\* Rounds are numbered without gaps: round n exists only after round n-1,
\* so the count is the newest round's number.
RoundsContiguous ==
  \A c \in Clones : \A n \in Ordinals :
    (n > 1 /\ files[c][n] /= "none") => files[c][n - 1] /= "none"

\* The done event keeps the revision it recorded: an adoption is a new file
\* beside it, never a rewrite.
HistoryKept == \A c \in Clones : doneRev[c] = Recorded

\* Every adoption records the revision its operator reviewed and named.
AdoptedAsNamed ==
  \A c \in Clones : \A n \in AOrds :
    adopted[c][n] /= NoFile => adopted[c][n].to = adopted[c][n].named

\* Adoptions are numbered without gaps, one file per ordinal in a clone.
AdoptionsContiguous ==
  \A c \in Clones : \A n \in AOrds :
    (n > 1 /\ adopted[c][n] /= NoFile) => adopted[c][n - 1] /= NoFile

\* A status read says held exactly when the record is at the revision in
\* force: reading never adopts the latest revision.
ReadsHonest == \A r \in reads : r.held <=> r.present = r.inForce

\* Probe (expected to fail): the revision in force is always the record's
\* present one. It is not: an edit after the command read the record leaves
\* an adoption of the revision it read, which the next status reads moved.
InForceIsPresent ==
  \A c \in Clones : Taken(c) /= {} => InForce(c) = record[c]
=============================================================================
