# Receiving work: a pre-receive hook and a required status check

The local hook is exercised by `apps/writfold/tests/receiver_hook.rs`. In a [six-PR GitHub trial](#github-trial-14-december-2026), the protected branch accepted the passing change and refused four failing changes, including one that replaced the workflow. The recipe is **advisory** outside the exercised setup. Neither recipe authenticates someone else's receipts.

[`handoff check`](gates.md#the-receivers-check-handoff-check) answers *did the required gates pass on this candidate under these definitions?* `handoff receive` also answers *whose inputs decided that verdict?* The candidate commit is the subject, not one of the four inputs. The [law](../rfcs/2026-12-05-receiver-origins.md) distinguishes a strict pass (`handoff=accepted`) from receiver acceptance (`received=yes`).

| Site | Required set | Definitions | Procedure | Evidence | On a strict pass |
|---|---|---|---|---|---|
| `handoff check` on distinct commits | given | given | given | given | `received=unknown` |
| `handoff receive` and the receiver-installed hook | approved | approved | own | own | `received=yes` |
| Status rehearsal and GitHub trial, using the receiver's copy of the script | approved | approved | own | own | `received=yes` for that call; check the forge decision separately |
| Earlier `pull_request` workflow, even granting honest base reads and fresh evidence | approved | approved | **candidate** | own | `no` under the law, not an observed result |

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

**Do not make this example a required check on the strength of a green job.** There are two separate questions: did the receiver judge the right bytes, and did the forge require *that result* for *that head*?

The [earlier example](https://github.com/writfold-dev/writfold/blob/v0.6.0-dev.74/docs/guide/recipes/receiver/handoff-status.yml) triggered on `pull_request`. A pull request could replace the job with a passing one of the same name ([#372](https://github.com/writfold-dev/writfold/issues/372)). Even choosing GitHub Actions as the expected source does not identify a particular workflow within that app.

The new [fixture workflow](recipes/receiver/handoff-status.yml) uses [`pull_request_target`](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request_target) for a public repository with `main` as its default and protected branch. That event runs in the default branch's context. Its `GITHUB_SHA` is **not** the candidate. The workflow checks out only the trusted script at `github.workflow_sha`, without persisted credentials, and verifies the pinned dev.74 binary. It passes the event base and head through environment variables, not interpolated shell code.

The [script](recipes/receiver/handoff-status.sh) requires the procedure checkout to match the event base. It fetches `main` and the numbered pull ref from the public base repository into a fresh bare repository. The pull ref must match the event head. `handoff receive` independently checks `main` against the event base and judges the candidate in a new KB. An event that no longer matches those refs must not be reported as a pass. The job logs the two OIDs; it does not post a status to the head. Verify the forge's check association separately.

**Fixture only.** Put the workflow in `.github/workflows/handoff-status.yml`, keep the script at its documented path, and copy [test.toml](recipes/receiver/test.toml) to `.writfold/gates/test.toml`. Require `test` in `.writfold/handoff.toml` (`schema = "writfold-handoff/1"`, `required = ["test"]`). The approved command compares a regular `src/app.txt` with `status: ok` and a newline. It treats candidate content as data, not code. Use a hosted disposable runner, read-only contents permission, no secrets, no cache and no credentials in Git. **Never substitute a build, dependency install or candidate script under this trigger.** Clearing the environment does not isolate processes: code running as the job user could still reach the workspace, KB, runner files, network and result channel.

### Offline rehearsal, 14 December 2026

From the source tree, with the released Linux dev.74 binary:

```sh
sh docs/guide/recipes/receiver-status-rehearsal.sh "$(command -v writfold)"
```

| Local Git fixture | Observed result |
|---|---|
| Passing candidate | 0, `received=yes` |
| Failing candidate, unchanged policy | 2, `received=no` |
| Failing candidate weakens the definition or empties `required` | 2 in both cases, original test ran |
| Failing candidate carries a forged pass and a plan skipping the gate | 2, receiver's own test failed |
| Failing candidate replaces both the workflow and its script | 2, receiver's script still ran |
| Head moved, procedure checkout differs from base, or `main` moved | 3 in each case, no verdict |

`apps/writfold/tests/receiver_status.rs` checks these results offline. No local ref can tell us which workflow GitHub dispatched.

### GitHub trial, 14 December 2026

[Fixture at the approved base](https://github.com/writfold-dev/receiver-fixture/tree/09d4e418b93a050aabf4016a2a0536cf0b1730c1) · [Writfold v0.6.0-dev.74](https://github.com/writfold-dev/writfold/releases/tag/v0.6.0-dev.74) · [#373](https://github.com/writfold-dev/writfold/issues/373). Six same-repository PRs started from `09d4e418b93a`. We required PRs on `main`, with zero required approvals, strict `handoff` from GitHub Actions (app `15368`) and enforcement for administrators. `sandbox` had no protection. There were no repository or inherited Actions secrets. The receiver job had `contents: read`.

GitHub [restricts `pull_request_target` on public repositories](https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target#default-policy-for-pull_request_target). Initially no runs appeared. For this trial only, a repository policy on `.github/workflows/handoff-status.yml` allowed the fixture operator and the two PR events. We reopened PRs 1–5, verified results and removed that policy after the trial. No run is **not** a pass. Do not enable this event across an organisation to copy the example.

For each receiver run we compared the logged policy and candidate with the PR base and head, checked the job's app and head SHA, then requested a merge with that exact head. We tried the four failing changes **before** advancing `main`. Each returned HTTP 405, `Required status check "handoff" is failing.` The table links each PR and its receiver run.

| PR and head | Receiver | Merge request |
|---|---|---|
| [1 · passing](https://github.com/writfold-dev/receiver-fixture/pull/1) `c8edfefc0358` | [yes](https://github.com/writfold-dev/receiver-fixture/actions/runs/49315293263) | merged into `main` as `de317bde7500` |
| [2 · weaker gate](https://github.com/writfold-dev/receiver-fixture/pull/2) `e8660cbee401` | [no](https://github.com/writfold-dev/receiver-fixture/actions/runs/49315305379) | refused |
| [3 · empty requirements](https://github.com/writfold-dev/receiver-fixture/pull/3) `71a4d9c30463` | [no](https://github.com/writfold-dev/receiver-fixture/actions/runs/49315313922) | refused |
| [4 · forged pass and skipping plan](https://github.com/writfold-dev/receiver-fixture/pull/4) `b64f46edaf9f` | [no](https://github.com/writfold-dev/receiver-fixture/actions/runs/49315322910) | refused |
| [5 · failing data, other target](https://github.com/writfold-dev/receiver-fixture/pull/5) `d53bfc6ad292` | no check | merged into `sandbox` as `93e4debd6c83` |
| [6 · replaced workflow and script](https://github.com/writfold-dev/receiver-fixture/pull/6) `76d732714822` | [no](https://github.com/writfold-dev/receiver-fixture/actions/runs/49315169213) | refused despite a [second, green job](https://github.com/writfold-dev/receiver-fixture/actions/runs/49315167370) |

PR 6 had **two** `handoff` checks from the same app on the same head. The candidate's `pull_request` job ran `true` and finished a second after the receiver's refusal. It did not outweigh that refusal. This does **not** establish what happens if only the candidate job runs, if the order changes, or on forks or merge queues. App and name alone do not authenticate the procedure. Require an independently trusted result and recheck the association and merge behaviour on your forge; otherwise treat the check as advisory.

## What each prevents, and what it does not

| Who controls the boundary | What it can prevent |
|---|---|
| Owner of the Git receiver with the installed hook | A protected update that the receiver does not accept. Git refuses the push. |
| Forge administrator requiring a trusted, head-bound check | Merge of a failing PR under the exercised rule. The check did not protect the other branch. |
| Forge administrator allowing direct pushes | A required PR check alone does not refuse those pushes. Require PRs separately. |
| Contributor without administrative control | No enforcement point on the forge. Writfold cannot make one where the forge gives the user none. A local guard can help a cooperating contributor. |

These limits apply to both forms:

- **Bypass:** someone who can disable a hook, edit the trusted workflow or bypass branch protection is outside the guarantee.
- **Weak gates:** what a required gate checks is the policy author's. An approved command that delegates to a candidate-editable script is not an independent checker. A test suite that misses a fault passes; the hook proves only that the policy's gates passed.
- **Undeclared inputs:** a gate's command may read files outside its `scope`, a network or a clock. The receipt binds the files in scope and the definition, not everything the command touched.
- **Candidate code:** the hook runs the gates on the receiver. If a gate executes candidate code, isolate it from receiver credentials and the KB. The hosted fixture deliberately does not execute candidate code.
- **Statements:** a gate that stands only on an attestation or a waiver is never accepted, whatever its `accept` says. A receiver that needs a person's approval asks for it outside this check.
- **Other workers' evidence:** the receiver trusts only runs it made. Evidence produced on another machine needs signing, which is not built ([#64](https://github.com/writfold-dev/writfold/issues/64)).

The receiver's KB is ordinary Git text: commit it to keep what each push was judged on.

What Writfold cannot enforce here, and what it offers instead, is listed in [assurance: limits](assurance.md#limits).
