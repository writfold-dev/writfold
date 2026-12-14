# Receiving work: a pre-receive hook and a required status check

The local hook is exercised by `apps/writfold/tests/receiver_hook.rs`. The GitHub example is **advisory and unexercised**: a pull request can change the workflow that judges it ([#372](https://github.com/writfold-dev/writfold/issues/372), [#373](https://github.com/writfold-dev/writfold/issues/373)). Neither recipe authenticates someone else's receipts.

[`handoff check`](gates.md#the-receivers-check-handoff-check) answers *did the required gates pass on this candidate under these definitions?* `handoff receive` also answers *whose inputs decided that verdict?* The candidate commit is the subject, not one of the four inputs. The [law](../rfcs/2026-12-05-receiver-origins.md) distinguishes a strict pass (`handoff=accepted`) from receiver acceptance (`received=yes`).

| Site | Required set | Definitions | Procedure | Evidence | On a strict pass |
|---|---|---|---|---|---|
| `handoff check` on distinct commits | given | given | given | given | `received=unknown` |
| `handoff receive` and the receiver-installed hook | approved | approved | own | own | `received=yes` |
| `pull_request` example, even granting honest base reads and fresh evidence | approved | approved | **candidate** | own | `no` under the law, not an observed result |

Any candidate-controlled input or a strict refusal gives `received=no`. When the policy **is** the candidate, both policy inputs are candidate-controlled, even under different revision names. `check` still reports the original strict verdict and exits accordingly. `receive` refuses that update before opening a run.

## `handoff receive`: the receiver in one call

```sh
writfold kb handoff receive --kb /srv/receiver-kb --repo /srv/service.git \
  --protected refs/heads/main --old "$old" --candidate "$new" --project service
```

1. Give the exact full ref and the update's full old and new commit OIDs. The binary reads the **ref** from the local repository (bare or work tree root, default current directory). `--old` is a consistency check, **not** authority to choose the policy. No revision expressions, symbolic aliases, creation, deletion or fallback to `HEAD`. The hook passes `--objects DIR` for Git's quarantine. Writfold neither fetches nor updates refs in that repository.
2. The receiver reads `.writfold/handoff.toml` at the protected tip. It replaces the candidate's entire `.writfold/` with the approved regular files, directly from Git blobs. No candidate-only files, symlinks, submodules or fallback definitions from the KB. It binds every required repository command gate, its scripts and declared inputs before opening a run. A missing or unusable definition, including a non-command gate, refuses the call. `--project` is one directory name (default: repository name without `.git`).
3. Each command runs in a fresh, detached checkout of the candidate with the same approved policy. A previous gate cannot supply a later gate's definition or inputs by editing its copy. Changes to a gate's own definition or inputs across execution prevent its pass. Receipts go to one new run, named explicitly even if the current run changes. The strict check compares them to the original policy and the **candidate commit's** scoped content. A passing command on different scoped bytes, including an overlaid policy file, is not a pass on the candidate.
4. Read the gate rows, candidate, policy pin, required IDs, run and `origins:` note. JSON has `trailer.handoff`, `trailer.received` and `trailer.origins`. Exit **0** only on a clean `received=yes`; **2** for a flagged judgment (including failed gates or an empty required set); **3** for a typed refusal; **1** for usage or operational errors, including a command that could not start. An abort gives no success trailer. The checkout is removed on normal return or error. A process killed mid-call can leave scratch files and a partial run, never acceptance. Retrying opens another run.

**Deployment boundary.** A private directory is not a sandbox. The receiver must own the launcher, binary, repository, ref selection and result channel, and keep candidate code away from them, its KB, credentials and approved procedure. Gate commands inherit the environment and get an artifacts directory under the KB's Git directory. Use trusted checkers or an independently isolated runner for untrusted execution, with only the needed files and outputs exposed. Running hostile code as the hook's user cannot provide this protection. A receiver that cannot provide it must not claim enforcement.

## A pre-receive hook

`docs/guide/recipes/receiver/pre-receive` calls `handoff receive` once per protected update (`WRITFOLD_PROTECTED`, default `refs/heads/main`). It ignores other refs and rejects the push on **any** nonzero exit. Git owns the ref transaction. Bootstrap the protected ref before enabling the hook. Deploy the new binary before the one-call hook; restore the old hook before downgrading.

Install it as `hooks/pre-receive`, with the variables set by a wrapper:

```sh
#!/bin/sh
export WRITFOLD_RECEIVER_KB=/srv/receiver-kb WRITFOLD_PROJECT=service
exec sh /srv/writfold/pre-receive
```

`docs/guide/recipes/receiver-rehearsal.sh` installs it on a bare repository and pushes each case:

| Push | Result |
|---|---|
| a candidate that passes the required gate | lands (`handoff=accepted received=yes`) |
| a failing candidate that weakens the gate's definition | refused: the policy's definition is run (`not-passed`) |
| a failing candidate that empties `required` | refused: the required set is the policy's |
| a failing candidate with a forged receipt and a plan that skips the gate | refused: neither is read |
| a failing candidate that rewrites its own copy of the hook | refused: the installed procedure still runs |
| creation or deletion of the protected ref | refused before gate execution |
| a push to another branch | not judged |

A required checklist is not a command. `receive` refuses it before running anything. The read-only `check` still reports `statement`: a checklist stands `attested` at best, never `satisfied`.

## A required status check

`docs/guide/recipes/receiver/handoff-status.yml` uses a separate gate loop and `handoff check` in GitHub Actions, with the base commit as the intended policy. It is **not exercised here**, and as written it is **advisory**: it tells a contributor who leaves the workflow alone what the receiver would say, and it does not keep out one who edits it.

The policy and the gate definitions come from the base commit, as in the hook. The procedure does not: the workflow triggers on `pull_request`, and GitHub runs a `pull_request` workflow from the pull request's own copy of the workflow file. A candidate that edits the job (drops the gate loop, or replaces the last step) reports under the same check name. The hook has no such input: it is a file on the receiver that no push can change.

The settings it needs in any form:
- make its check required on the protected branch;
- set GitHub Actions as the check's expected source, so a status another app posts does not count;
- give the job no secrets, since it runs candidate code.

None of them closes the case above. A form in which the judging procedure also comes from the receiver is to be exercised in [#373](https://github.com/writfold-dev/writfold/issues/373), against the law of a receiver's inputs ([#376](https://github.com/writfold-dev/writfold/issues/376)); until that is recorded, this page keeps the word advisory. A contributor without administration rights on the repository has no enforcement point there, and no recipe gives one.

## What each prevents, and what it does not

Under the deployment conditions above, the pre-receive hook prevents landing a commit on the protected branch whose required gates, as the policy defines them, do not pass on that commit when the receiver runs them. The status check reports the same verdict for a pull request whose workflow file is the base branch's, and as written prevents nothing beyond that. Neither prevents:
- **Bypass:** an administrator who pushes with hooks disabled, or who may bypass branch protection. For the status check: **a pull request can change the workflow that judges it** (the recipe triggers on `pull_request`, so the job that runs is the candidate's copy), and so can anyone who can change the workflow or the protection settings on the base branch. Until [#373](https://github.com/writfold-dev/writfold/issues/373) exercises a form that holds, the check is advisory.
- **Weak gates:** what a required gate checks is the policy author's. An approved command that delegates to a candidate-editable script is not an independent checker. A test suite that misses a fault passes; the hook proves only that the policy's gates passed.
- **Undeclared inputs:** a gate's command may read files outside its `scope`, a network or a clock. The receipt binds the files in scope and the definition, not everything the command touched.
- **Candidate code:** the hook runs the gates, and so the candidate's code, on the receiver. Run it as a user with no credentials it does not need, on a machine where a candidate cannot reach the receiver KB's history.
- **Statements:** a gate that stands only on an attestation or a waiver is never accepted, whatever its `accept` says. A receiver that needs a person's approval asks for it outside this check.
- **Other workers' evidence:** the receiver trusts only runs it made. Evidence produced on another machine needs signing, which is not built ([#64](https://github.com/writfold-dev/writfold/issues/64)).

The receiver's KB is ordinary Git text: commit it to keep what each push was judged on.

What Writfold cannot enforce here, and what it offers instead, is listed in [assurance: limits](assurance.md#limits).
