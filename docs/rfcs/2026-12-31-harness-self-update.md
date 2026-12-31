---
rfc: "2026-12-31-harness-self-update"
title: "Harness background self-update: channel-gated discovery, pair SHA-256 verification, atomic swap with rollback, and quiet notice"
status: accepted
implementation: complete
authors:
  - antigravity
created: 2026-12-31
updated: 2026-12-31
issue: "https://github.com/writfold-dev/writfold/issues/1381"
milestone: "v0.7.0-dev.12"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Harness background self-update

A session that stays open for days keeps the old version without a word unless
the operator checks the website and re-runs the installer. This RFC settles the
design, trust model, operator controls, journal compatibility, and Lean-proved
decision logic for background self-updates in `writfold-agent` ([#1381](https://github.com/writfold-dev/writfold/issues/1381)).

## Summary

1. **Discovery and cadence:** On interactive session start, if `[update] mode`
   is not `"off"` and at least 24 hours (`86_400` s) have passed since the last
   check recorded in `$XDG_STATE_HOME/writfold/update-check.json` (else
   `~/.local/state/writfold/update-check.json`), the harness spawns a
   supervised background task on `crate::runtime` that fetches the same HTTPS
   installer script the operator runs (`https://writfold.dev/install.sh`) and
   reads its stamped version and SHA-256 lines (`WRITFOLD_DEFAULT_VERSION`,
   `WRITFOLD_DEFAULT_SHA256`, `WRITFOLD_DEFAULT_AGENT_SHA256`). Nothing about
   the user, project, or session is sent: only a plain `GET` with
   `User-Agent: writfold/<version>`. Offline machines and network errors are
   silent no-ops.
2. **Channel gating and ordering:** Proved in `writfold_core::native::update`:
   - Stable builds (`X.Y.Z`) upgrade only to strictly newer stable builds.
   - Development builds (`X.Y.Z-dev.N[.P]`) upgrade to strictly newer dev
     builds or strictly newer / matching-triple stable releases.
   - Never upgrades to the same version; never downgrades.
3. **Verification and republished releases:** Both `writfold` and
   `writfold-agent` are downloaded over HTTPS (rustls + `webpki-roots`) into
   temporary files inside the install directory and hashed with SHA-256 before
   anything is replaced. Both digests must match the pinned digests from the
   installer manifest (and, when fetched, the release `.sha256` files). If
   either download is corrupt, truncated, or comes from a republished/altered
   asset whose digest disagrees, temporary files are deleted, the existing
   binaries are untouched, and one quiet notice reports the checksum failure.
4. **Trust boundary (checksums vs signatures):** The manifest is fetched over
   HTTPS from `https://writfold.dev/install.sh` (GitHub Pages) while the
   binaries are fetched over HTTPS from `https://github.com/writfold-dev/writfold/releases/download/v<V>/...`.
   This matches the installer's two-origin HTTPS+SHA-256 trust model without
   introducing a new signing dependency. Detached cryptographic release
   signatures (e.g. minisign / Sigstore) remain a future hardening step and are
   not required for this milestone.
5. **Atomic pair replacement and rollback:** On Linux, replacing a binary file
   via `rename(2)` leaves the running `writfold-agent` process executing its
   original inode until exit. When `decide` returns `Action::Apply`, both
   staged binaries are marked executable (`0755`), the existing `writfold` and
   `writfold-agent` are copied to `writfold.prev` and `writfold-agent.prev`
   beside them, and both staged files are renamed into place together. If the
   second rename fails, the first binary is restored from `.prev` so the
   installed pair always comes from one release. On success, one quiet notice
   says: `Writfold <V> ready, restart to use it`.
6. **Non-writable and externally managed installs:** If the install directory
   is not writable by the current user, or the binary lives in a path managed
   by an external package manager (`/usr/`, `/opt/`, `/nix/store/`, `/snap/`,
   Homebrew `Cellar/`, or a symlink pointing there), `decide` downgrades
   `Action::Apply` to `Action::Notify`, downloading nothing and surfacing one
   quiet notice (`Writfold <V> available`).
7. **Operator setting (`[update]`):** Operator-only `~/.config/writfold/harness.toml`
   accepts `[update]` with `mode = "auto" | "notify" | "off"` (default
   `"auto"`). A project `.writfold/harness.toml` cannot set `[update]`. With
   `mode = "off"`, zero HTTP requests are made.
8. **Journal compatibility on restart:** Governed by the journal contract v1
   ([`2026-12-30-journal-contract.md`](2026-12-30-journal-contract.md), `#1406`).
   When the operator restarts into the new version and resumes the session,
   the journal reader skips unknown optional lines and stops cleanly with an
   explicit message if a `must_understand` line requires a newer or older
   reader.

## Proof obligations

All decision logic lives in `crates/writfold-core/src/native/update.rs` (pure,
`effects = []`), extracted with Charon/Aeneas, with laws in
`proofs/Calculus/Update.lean` and conformance proofs in
`proofs/Writfold/Conform/Update.lean`:

- `newer(current: Version, candidate: Version) -> bool`:
  - `newer_irrefl`: `newer v v = false`.
  - `newer_asymm`: `newer a b = true → newer b a = false`.
  - `stable_beats_dev_same_triple`: for equal `(major, minor, patch)`, stable
    is strictly newer than dev, and dev is not newer than stable.
- `eligible(current: Version, candidate: Version) -> bool`:
  - `eligible_iff`: `eligible cur cand = true ↔ (cand.isDev = false ∨ cur.isDev = true) ∧ newer cur cand = true`.
  - `stable_never_takes_dev`: a stable build never accepts a dev candidate.
  - `eligible_never_same`: same version is never eligible.
  - `eligible_never_downgrades`: eligibility is asymmetric (never downgrades).
- `decide(mode: Mode, current: Version, candidate: Version, writable: bool, external_manager: bool) -> Action`:
  - `off_always_skips`: `Mode::Off` always yields `Action::Skip`.
  - `ineligible_always_skips`: an ineligible candidate always yields `Action::Skip`.
  - `notify_never_applies`: `Mode::Notify` never yields `Action::Apply`.
  - `unwritable_never_applies`: `writable = false` never yields `Action::Apply`.
  - `managed_never_applies`: `external_manager = true` never yields `Action::Apply`.
  - `apply_iff`: `Action::Apply` iff `mode = Auto ∧ eligible ∧ writable ∧ ¬external_manager`.
  - `decide_skip_iff`: `Action::Skip` iff `mode = Off ∨ ¬eligible`.
- `check_due(mode: Mode, now_s: u64, last_checked_s: u64, has_last: bool, cooldown_s: u64) -> bool`:
  - `off_never_due`: `Mode::Off` is never due.
  - `first_check_due`: without a prior check, any non-off mode is due.
  - `cooldown_holds`: when `now < last + cooldown`, check is not due.
  - `checkDue_iff`: exact characterization.

Parsers (`Version` string parsing, manifest line extraction), HTTP fetches,
SHA-256 hashing, `.prev` copy/rename IO, and `update-check.json` persistence
are tested-only in `apps/writfold-agent/src/update/`.

## Decision log

- 2026-12-31: drafted and accepted under the owner's accept-by-default rule
  for `#1381` (v0.7.0-dev.12).
