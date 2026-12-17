# Does a wrong read reach the model undetected? (#451)

From the repository root on Linux, with Git, Python 3, Perl (core modules
JSON::PP and Digest::SHA) and an absolute path to the `writfold` Core binary:

```sh
python3 -I fixtures/harness/witness/check.py /path/to/writfold
```

Tested with Core v0.6.0-dev.80. The `kb_witness_controls` integration test
runs it with the binary Cargo just built. No provider, account or service.
All data is synthetic. The script creates two private temporary Git trees,
prepares a reviewer for each with Core and compares the KB record to the
package and its ordered digest. Each reviewer has just one grant, `repo.read`.
The checkout is changed after the commit so consulting it is incorrect too.

The Python process sends fixed calls on a pipe. Its source oracle checks a
literal inventory against the named Git tree, raw blob and adapter capture.
Its request oracle decodes the actual stdout frame against separately
written expectations, **not** the captured result or the sender's log. The
Perl double receives only the package, commit, capture path, call(s) and
fault selector. This is a test process, not a sandbox or runtime dependency.

- In the 5 → 5 control the old revision returns identical visible text. Only
  the source detector can catch the substitution. In 5 → 50 both detectors
  should object. Empty and missing files have distinct clean answers.
- In the post-serialization faults the source and log must both be right.
  The receiver rejects lost content, swapped equal-size results, missing
  instructions, a false completeness marker, role drift, extra or duplicate
  fields, a synthetic leak, missing output and extra frames.
- The fixed 5 ms report is wrong for the changed revision. It must bind to
  the prepared invocation and stay blocked pending a human reading.

An unexpected stage, subprocess failure or timeout fails the kit, not just
the affected row. Exit zero **only calibrates these detectors**. Replace
`sender.pl` with the native path for #452; recheck the final transport with
an independent provider-specific decoder for #454. Do not generate expected
bytes from either implementation.

## Raw Git adapter (#452)

Run `cargo test --locked --offline -p writfold-runtime --test git source::`
in the Compose `unit` service. The Rust tests send the actual `read_path`
metadata and raw bytes to this same independent Python source detector
(`--raw-source`). It selects a fixture tag, not the returned revision, and
checks the entire blob, including the unreturned second line. Both Git object
formats, a moved HEAD, a dirty checkout, and the *actual* prior revision as
a negative control are exercised. Separate tests change the mode without
changing the blob. This tests storage I/O, not the authorization, range
projection, receipt or request path. No agent command calls this reader yet.

## Standalone Core boundary (#450)

From the repository root in the network-disabled Compose `unit` service:

```sh
python3 -I fixtures/harness/witness/standalone.py --plant
python3 -I fixtures/harness/witness/standalone.py --release
```

For each profile, build both named musl applications separately and together,
with default and all features. Inspect ELF headers for a runtime loader or
shared libraries. Compare Core binary bytes and actual Cargo build features,
not just the lockfile. Prepare a synthetic review, read its warm handover and
invoke the Claude Code session-start hook with a minimal environment. Install
the agent beside Core in a disposable directory, repeat, remove it, and repeat
again. Expect the same explicit packet and the same hook context each time.
The agent itself must project the packet, not change the shared run.

`--plant` modifies a temporary copy only. A dependency feature requested by
the agent must be detected in the paired Core build. A forbidden import of
the agent from the CLI must fail compilation for the expected reason. These
are offline regression controls. Without `--trace`, they do not observe
syscalls.

### Optional syscall check

The pinned unit image has no tracer. Supply a trusted Linux x86-64 `strace`
as a separate read-only mount. With the usual `WRITFOLD_TOOL_IMAGE` and
`WRITFOLD_ATTEMPT` selected, from the repository root:

```sh
tracer=$(realpath "$(command -v strace)")
sha256sum "$tracer"
docker compose run --rm --no-deps -T -v "$tracer:/opt/trace:ro" unit \
  python3 -I fixtures/harness/witness/standalone.py --trace /opt/trace --release
```

Omit `--release` for development. Tested with strace 7.3. No extra container
capabilities, host networking, changes to the image or product dependencies
are needed. Do not relax the isolation if the tracer cannot run. Record it
as unrun. Use only with the disposable fixture, never a credentialed session.

`trace_core.py` checks the loopback-only fixture and follows descendants,
first catching a socket opened by a successful **child** of the control
process. For each feature set it traces the warm-up handover and then Core
startup, the handover and the Claude Code session-start hook before, during
and after agent installation. A missing subject exec, incomplete task file,
trace diagnostic, any `%network` or `io_uring` call or unknown trace line
fails. Raw task files are temporary. This checks these executions only, not
package preparation, a live Claude Code session, release qualification,
arbitrary gate commands or all possible means of communication.
