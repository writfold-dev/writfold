-------------------------- MODULE KbHookReadPath --------------------------
(***************************************************************************
One path of the hook of spec/KbHookRead.tla, by the names of the seams of
the code (#1498, a pilot; crates/writfold-kb/src/index/lens.rs, `open`).

KbHookRead says which order of steps is safe. Nothing in it says that the
code takes its steps in that order. Here each action of the hook's view
stands for the seams the code passes while it does what the action does,
and `trail` keeps the names of the hook's last round. `ViewPath` is one list
of names, read by two readers:

  - TLC, as `Path` of a configuration: `NotPath` must be violated, so a round
    with exactly these seams in this order is a behaviour of the model;
  - the test `the_seams_of_a_view_are_a_path_of_the_model` in
    crates/writfold-kb/tests/index_view.rs, from this file: the seams it
    records of one view are this list.

What it does not see: a step of the code that has no seam, and whether a
seam stands where the action it is named in does its work.
***************************************************************************)
EXTENDS KbHookRead, Sequences

CONSTANT Path

\* The seams of one view, as the code passes them. A configuration cannot
\* hold a sequence, so it names this one.
ViewPath == <<"index", "path", "viewed", "looked", "begun", "scanned">>
VARIABLE trail

\* `A` happens, and the code passes these seams while it does.
Passes(names, A) == A /\ trail' = trail \o names
Silent(A) == A /\ UNCHANGED trail

PathNext ==
  \/ Silent(Edit)
  \/ \E r \in R : Silent(RObserve(r) \/ RLock(r) \/ RRecheck(r) \/ RCommit(r))
  \/ Silent(BObserve \/ BSwap \/ HBegin \/ HFact \/ HDone)
  \* A round begins with a look at the KB; `index` is the seam after it.
  \/ HLook /\ trail' = <<"index">>
  \* The way without a view has seams of its own, which are none of these.
  \/ Passes(<<"stored">>, HRead)
  \/ Passes(<<"stored-txn">>, HTxn)
  \* The pin and the file are read: no seam.
  \/ Silent(VBase)
  \* The files that differ are read (`path` before them, `viewed` after),
  \* and the KB is looked at again (`looked`).
  \/ Passes(<<"path", "viewed", "looked">>, VRead)
  \* The scan made before the transaction, where the model allows it.
  \/ Passes(<<"scanned">>, VPut)
  \* The transaction begins (`begun`), its pin is read and the view is
  \* made in it.
  \/ Passes(IF PutInTxn THEN <<"begun", "scanned">> ELSE <<"begun">>, VTxn)

PathSpec == Init /\ trail = <<>> /\ [][PathNext]_<<vars, trail>>

\* A round passes no more seams than `Path` has.
Short == Len(trail) <= Len(Path)

\* Violated when the hook decides after a round of exactly `Path`.
NotPath == ~(hpc = "done" /\ trail = Path)
=============================================================================
