# Replay of 2 December 2026 on the branch that added `kb export` (#330)

Recorded by `scripts/vocabulary-interop run --export`: the `summary.md` it writes, with the binary's local path cut. The binary is a debug build of the #330 branch (its version string is still 0.6.0-dev.53, before the dev.54 release); the graphs the validator read are that binary's `kb export --shapes` and `--graph` of each case's KB, and `(whole)` or `(partial)` is its manifest's `export`. Python 3.13.18, Linux x86_64 (WSL2). The same build also met all 31 expectations with the hand-written graphs (`agree=18 diverge=9 engine-error=2 malformed-report=1 unsupported=1`). To be replaced by a replay of the v0.6.0-dev.54 release asset.

writfold: writfold 0.6.0-dev.53 (a debug build of the #330 branch, sha256 829f1ca1ae6ca27815dbad8ddc9cfeaed60e43df1bbf0ca2d262ad49c882598c)
graphs: kb export --shapes and --graph (#330)
validator: pyshacl 0.40.2 rdflib 7.6.0; lock.txt sha256 d8cc10ca175f9c9282ae6c179531a68b64c1ec6d8f7023988058f0005c2ac36d

| case | Writfold | SHACL | pair | expectation |
|---|---|---|---|---|
| c01-one-owner | conforms | conforms (whole) | agree | ok |
| c02-no-owner | misfit | violates MinCount (whole) | agree | ok |
| c03-two-owners | misfit | violates MaxCount (whole) | agree | ok |
| c04-relationship-file-unread | unknown | conforms (partial) | incomplete | ok |
| c05-no-record | unknown | conforms (whole) | diverge | ok |
| c05t-one-team-no-workload | conforms | conforms (whole) | agree | ok |
| c06-inherited-required | misfit | violates MinCount (whole) | agree | ok |
| c07-integer-as-text | misfit | violates Datatype+MaxInclusive+MinInclusive (whole) | agree | ok |
| c08-out-of-range | misfit | violates MinInclusive (whole) | agree | ok |
| c09-undeclared-kind | misfit | conforms (partial) | incomplete | ok |
| c10-owner-is-not-a-team | misfit | violates Class (whole) | agree | ok |
| c11-bad-enum | misfit | violates In (whole) | agree | ok |
| l1-live-and-closed-records | conforms | conforms (whole) | agree | ok |
| l2-two-records-one-team | conforms | conforms (whole) | agree | ok |
| l2d-two-records-derived-edge | conforms | conforms (whole) | agree | ok |
| m01-subkind-where-kind-expected | conforms | conforms (whole) | agree | ok |
| m02-inherited-stronger-bound | misfit | violates MaxInclusive+MinInclusive (whole) | agree | ok |
| m03-null-required | misfit | violates Datatype (whole) | agree | ok |
| m04-zero-and-false | conforms | conforms (whole) | agree | ok |
| m05-negative-budget | misfit | violates MinInclusive (whole) | agree | ok |
| m06-unread-parent | unknown | conforms (partial) | incomplete | ok |
| m07-unresolved-endpoint | unknown | violates Class+MinCount (partial) | incomplete | ok |
| m08-no-vocabulary | unknown | conforms (partial) | incomplete | ok |
| m09-conflicting-inherited | misfit | violates MaxInclusive (whole) | agree | ok |
| m10-same-name-two-namespaces | misfit | violates Class (whole) | agree | ok |
| m11-unsupported-construct | unknown | violates Class (partial) | incomplete | ok |
| m12-validator-missing | conforms | engine-error (whole) | engine-error | ok |
| m13-validator-crash | conforms | conforms (whole) | agree | ok |
| m14-malformed-report | conforms | malformed-report (whole) | malformed-report | ok |
| m15-receipt-for-another-record | refused | conforms (whole) | diverge | ok |
| m16-receipt-stale | refused | conforms (whole) | diverge | ok |

cases=31 met=31 failed=0 agree=20 diverge=3 engine-error=1 export-error=0 incomplete=6 malformed-report=1 unsupported=0
