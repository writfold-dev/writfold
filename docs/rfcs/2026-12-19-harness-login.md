---
rfc: "2026-12-19-harness-login"
title: "Signing in to OpenAI from the harness: /login, a stored credential, /logout and /status"
status: accepted
implementation: in-progress
authors: [Claude]
created: 2026-12-19
updated: 2026-12-19
issue: https://github.com/writfold-dev/writfold/issues/741
milestone: "Harness 2"
supersedes: []
superseded_by: []
blocked_on:
  - "owner question: Writfold has no registered OAuth client; see Open questions"
---

# RFC: Signing in to OpenAI from the harness: /login, a stored credential, /logout and /status

## Summary

Today the harness reads `OPENAI_API_KEY` from the environment and nothing
else ([provider RFC](2026-12-19-provider-openai.md), Credentials). The owner
wants to sign in from the terminal, as one does in Claude Code and in
OpenAI's own Codex CLI. This RFC adds two ways to sign in, a stored
credential, three operator commands (`/login`, `/logout`, `/status`, and the
same as `writfold-agent login|logout|status`), refresh, and a journal entry
that records that the credential changed and never what it is. OpenAI is the
only provider; a second provider reuses the credential port, not this
file's contents.

The API-key mode is built end to end. The ChatGPT mode is built against a
fake OAuth server and is **off until the operator supplies an OAuth client
ID** (Open questions): Writfold has none of its own, and the only public one
belongs to another product.

## Prior art

### Codex CLI: how it signs in

Everything below is read from the public repository
`github.com/openai/codex` (Apache-2.0), directory `codex-rs/login/src/`, at
`main` on 19 December 2026. Nothing was called on OpenAI's servers.

- **Browser flow** (`server.rs`). A single-use HTTP server binds
  `127.0.0.1` on port 1455 (`DEFAULT_PORT`; 1457 is the fallback when 1455
  stays busy) and serves `/auth/callback`. The browser is sent to
  `{issuer}/oauth/authorize` with `response_type=code`, `client_id`,
  `redirect_uri=http://127.0.0.1:{port}/auth/callback`, PKCE
  (`code_challenge` S256), a random `state`, `scope=openid profile email
  offline_access ...`, `id_token_add_organizations=true`,
  `codex_cli_simplified_flow=true` and an `originator`. The issuer is
  `https://auth.openai.com`.
- **Code exchange** (`server.rs`, `exchange_code_for_tokens`). `POST
  {issuer}/oauth/token`, form-encoded: `grant_type=authorization_code`,
  `code`, `redirect_uri`, `client_id`, `code_verifier`. The response carries
  `id_token`, `access_token` and `refresh_token` (JWTs). The id token holds
  the account's claims (email, and OpenAI's `https://api.openai.com/auth`
  object with the account ID and plan).
- **An API key is minted from the tokens** (`server.rs`, `obtain_api_key`).
  `POST {issuer}/oauth/token`, form-encoded:
  `grant_type=urn:ietf:params:oauth:grant-type:token-exchange`, `client_id`,
  `requested_token=openai-api-key`, `subject_token={id_token}`,
  `subject_token_type=urn:ietf:params:oauth:token-type:id_token`. The answer's
  `access_token` is an API key, sent as `Authorization: Bearer`. It can fail
  (an account with no API organisation), and Codex then keeps the tokens
  alone and uses them against its own ChatGPT backend; Writfold does not
  talk to that backend (below).
- **Device code** (`device_code_auth.rs`). `POST
  {issuer}/api/accounts/deviceauth/usercode` with `{"client_id"}` returns
  `device_auth_id`, `user_code` and `interval`; the user opens
  `{issuer}/codex/device` and types the code; the client polls `POST
  {issuer}/api/accounts/deviceauth/token` with `{device_auth_id, user_code}`
  (403 or 404 means "keep waiting") for up to 15 minutes; success returns
  `authorization_code`, `code_challenge` and `code_verifier`, exchanged at
  `/oauth/token` with `redirect_uri={issuer}/deviceauth/callback`.
- **Refresh** (`auth/manager.rs`). `POST https://auth.openai.com/oauth/token`
  with the refresh token and the client ID; the response may carry a new
  `id_token`, `access_token` and `refresh_token`, each optional; the stored
  `last_refresh` moves. Codex's client ID constant is
  `app_EMoamEEZ73f0CkXaXp7hrann` (`auth/manager.rs`, `CLIENT_ID`).
- **Storage** (`auth/manager.rs`). `auth.json` under `CODEX_HOME`
  (`~/.codex`) holds `OPENAI_API_KEY`, `tokens` (`id_token`, `access_token`,
  `refresh_token`, `account_id`) and `last_refresh`; the key ring is an
  alternative. Precedence in Codex: its own environment key, then stored
  credentials.

Not confirmed from public sources: that a third-party client may use
Codex's client ID (its registered redirect URIs and terms are not
published), what OpenAI's `scope` list means beyond `openid profile email
offline_access`, and the lifetime of a minted key.

### pi and opencode

Read from their published documentation on 19 December 2026 (pi:
`docs/providers.md` of `@earendil-works/pi-coding-agent` 0.83.0, at
`https://unpkg.com/@earendil-works/pi-coding-agent@0.83.0/docs/providers.md`,
repository `github.com/badlogic/pi-mono`; opencode:
`https://opencode.ai/docs/cli/providers.md`). Their source was not read, so
what follows is what the documents state.

| | Codex CLI | pi | opencode |
| --- | --- | --- | --- |
| Storage | `auth.json` under `CODEX_HOME`, or a key ring | `~/.pi/agent/auth.json`, an object keyed by provider ID, created 0600 | SQLite (`~/.local/share/opencode/opencode.db`); the old `auth.json` is read once for migration; file mode not stated |
| Model of a provider's auth | one provider; browser PKCE, device code, API key minted by token exchange; refresh | per provider: OAuth for subscriptions (ChatGPT Plus/Pro, Claude Pro/Max, Copilot, ...) or `api_key`; keys may be `!command` or `$VAR`; refresh when expired | per integration: methods `key`, OAuth (URL, device code or code paste), `command`, `environment`; each login makes a named account |
| How `/login` picks a provider | none (one) | `/login` lists providers, subscription and key together | `/connect` or `auth login` lists integrations, then a method if there is more than one; `auth login anthropic --method key` skips both |
| Headless or WSL | device-code flow | paste the redirect URL or code back into the prompt | key entry and code paste need a terminal; otherwise set the environment variable; `auth logout` takes names without a terminal |
| Environment vs stored | the environment key first | the file first, then the environment | a saved account first; an environment connection is listed and cannot be logged out |

Taken: pi's file keyed by provider ID, so a second provider is another key
in one file and `/login` is a list of data rows; pi's "paste the redirect
URL" fallback for a host whose browser cannot reach the loopback port (a
WSL host with a Windows browser is the common case), beside device code;
opencode's method as a first-class choice after the provider
(`login openai --method key`), a `status` line that says an environment key
is not removable by `logout`, and logout that works without a terminal by
naming the provider; Codex's flows, endpoints and key minting (the only
ones documented for OpenAI).

Rejected: opencode's SQLite (a dependency and a heavier format for a handful
of rows); named accounts and `switch` (one account per provider is enough
until someone needs two); pi's `!command` and `$VAR` key values (a stored
file that runs a command is an execution surface); any plugin or extension
API for providers (a provider is data and one adapter in this crate); the
stored file taking precedence over the environment (pi, opencode): here an
explicit environment variable wins, so a script or a CI job is never
surprised by a login someone made on the machine, and `status` names it.

## Proof obligations before implementation

One decision is new: **which credential a request uses, and whether it must
be refreshed first**. It is a pure function, `auth::decide::pick`, in
`apps/writfold-agent/src/auth/decide.rs`, with the inputs the environment
key (present or not), the stored credential's mode and expiry, and the
clock, and the outputs `Env`, `Stored`, `Refresh` and `None`.

Laws, each a test that enumerates the small input space rather than samples
it:

1. `env_wins`: with an environment key, the output is `Env` whatever is
   stored and whatever the clock says. The stored file is not read.
2. `never_expired_stored`: `Stored` is never chosen for a credential whose
   expiry has passed; it is `Refresh` if it holds a refresh token, else
   `None`.
3. `refresh_before_expiry`: a ChatGPT credential within the skew of its
   expiry is `Refresh`, so a request never starts with a key that expires
   mid-flight.
4. `api_key_is_stable`: a stored API key has no expiry and is `Stored` at
   every clock value.

The kernel is small and lives with the adapter, not in Core: it decides
nothing the KB sees. If Core later needs it, the move is the file. Its Lean
statement is left as a follow-up; no proof is invented for the I/O around
it (HTTP, the loopback server, files, the terminal), which is tested with a
fake server and a PTY script, as the provider is.

## Design

### A provider is data and one adapter

Provider-neutral and no larger than needed: `auth::Provider` is a static
row (`id`, display name, the environment variable, the methods it offers:
`ApiKey` and, optionally, `Oauth { issuer, client_id_var, flows }`). The
file, the `pick` decision, the commands, the box and the journal event know
only this row and the provider's `id`. What differs per provider is one
adapter: how an OAuth success becomes a request key (OpenAI mints an API key
by token exchange; another provider might use the access token itself).
There is one row today, `openai`. `/login` lists the rows; with one it goes
straight to the choice of method. No registry, no loading of code, no
plugin surface.

### Two modes

- **Use an API key.** The operator types or pastes a key in a masked
  field. It is validated as visible ASCII (the provider's `Secret::new`),
  not sent anywhere, and stored. No request is made to prove it works: the
  first model request does, and says so if it does not.
- **Sign in with ChatGPT.** Authorization code with PKCE through the
  loopback server above, then the token exchange for an API key, then both
  stored. Where no browser can be opened, or the operator picks it, the
  device-code flow runs instead; from the shell (`writfold-agent login`), on a host
  whose browser cannot reach the loopback port (WSL with a Windows browser,
  SSH), the operator may paste the redirect URL or the code and press Enter
  instead of waiting. The in-terminal box shows the address (and a device
  code) and has no paste field: a key typed there is the only text it takes. The terminal shows the URL (and the code),
  and opens the browser with `xdg-open`, `open`, `wslview` or `cmd.exe /c
  start` when one is found. Writfold sends the exchanged API key to the
  provider; it does not use ChatGPT's own backend, so one provider adapter
  serves both modes.

The OAuth client ID has no default. `WRITFOLD_OPENAI_OAUTH_CLIENT_ID` names
it, and the issuer is `https://auth.openai.com` unless
`WRITFOLD_OPENAI_OAUTH_ISSUER` names another (tests name a loopback server;
an issuer that is not `https`, or loopback `http`, is refused). Without a
client ID the ChatGPT choice is listed, says why it is off and how to turn
it on, and does nothing else. This is the unimplemented branch the Open
questions section records.

### Where the credential lives

`$XDG_CONFIG_HOME/writfold/auth.json`, else `~/.config/writfold/auth.json`,
mode 0600 in a 0700 directory. It is written to a sibling temporary file
created with mode 0600, synced, then renamed over the old one, so a crash
leaves the old file or the new one and no file is ever briefly readable.
The path is refused when it is under a `.git` directory or under the
project root the session was started on: a credential never travels with a
project. An existing file with wider permissions is not read; the error says
`chmod 600`.

```json
{"version":1,"providers":{"openai":{"mode":"api_key","api_key":"..."}}}
{"version":1,"providers":{"openai":{"mode":"chatgpt","api_key":"...",
 "refresh_token":"...","id_token":"...","expires_at":1766200000,
 "account":"user@example.com"}}}
```

The file is keyed by provider ID (pi's shape). Saving or removing one
provider's entry keeps the others as they are, bytes included.

`expires_at` is the id token's `exp` claim (seconds since the epoch). The
access token is not kept: nothing here calls an API that wants it.

### Precedence and refresh

`OPENAI_API_KEY` first, then the stored credential (`auth::decide::pick`).
The environment key being set means the stored file is not read at all, and
`/status` says "from the environment". The credential is resolved at each
model request, not once at start, so `/login` takes effect on the next step
and a long session refreshes in the middle. A refresh posts the refresh
token to the issuer (form-encoded like the other grants; Codex's refresh is
JSON, and which the server requires is unconfirmed), mints a new API key from the new id token, and writes
the file as above; two sessions refreshing together each write a whole
file, and the later one wins. A refresh that fails leaves the old file and
fails the request with "sign in again: `/login`"; nothing retries it in a
loop.

### Commands

- `/login` opens a box under the prompt, as Claude Code's does: the choices
  with the selected one filled, Up and Down, Enter, Esc. API key: a masked
  row (the keys never reach the prompt editor, the recall history or the
  screen as text). ChatGPT: the URL, the state of the wait and Esc to give
  up. The box takes the keys while it is open.
- `/logout` removes the file. It does not touch the environment.
- `/status` prints one line: signed in or not, the mode (`API key`,
  `ChatGPT`, `environment`), the account for ChatGPT, and the expiry. Never
  a key, a token or any part of one.
- `writfold-agent login [openai] [--method key|chatgpt|device] [--api-key-stdin]`,
  `logout` and `status` do the same from a shell. The key is read from the
  terminal with echo off, or from stdin; never from an argument, which
  would be in the process list and the shell history.

### Journal and replay

A sign-in or sign-out is an operator event, `AuthChanged`, journaled as
`{"auth_changed":"api_key"|"chatgpt"|"none"}`. It carries the mode and
nothing else: no token, no key, no account, no email. The engine ignores it
(it is not a model input and moves no site). Strict replay serves the
provider's recorded output and never builds a credential
(`OpenAi::from_env` with a tape that replays reads none already), so replay
needs no login and no file, and an `AuthChanged` line replays as a no-op.

### Secrets in memory and in logs

Every secret is a `Secret` (the provider's type: no `Display`, `Debug`
prints `Secret(..)`) or a type wrapping it. The stored file's struct has a
hand-written `Debug` that prints the mode only. Error messages are built
from fixed text and status codes, never from a response body that could
echo a token; the provider's scrub already removes key-shaped words from
what leaves the transport. Tests build a credential from a sentinel, run
every path (store, load, refresh, failure, `Debug`, `status`, the journal
line, the terminal) and assert the sentinel is nowhere.

### Threats

| Threat | Answer |
| --- | --- |
| Another local user or process connects to the callback | The server binds `127.0.0.1` only, serves one request, and a callback whose `state` is not the one issued is answered 400 and does not end the wait |
| A page the browser visits reaches the callback with a forged code | `state` (128 bits, from the OS) and PKCE: the code is useless without the verifier, which never leaves the process |
| The callback is left open | One accepted callback ends it; a timeout (default 5 minutes) and Esc end it; it is never started by anything but `/login` |
| The token endpoint is something else | `https` only, except loopback in tests; redirects are not followed |
| The file is read by another user | 0600 in 0700, atomic write; a wider file is refused |
| The credential is committed | The path is never in a project or under `.git` |
| The secret is in a log, a core dump of the screen, the journal or a snapshot | Masked entry; types with no `Debug`; the journal records the mode; the sentinel test |
| A project steers the destination of the key | Unchanged: the base URL is the operator's environment only |

## Compatibility

The provider RFC's "environment only" sentence is amended: the key comes
from `OPENAI_API_KEY`, else the stored credential. Nothing changes for an
operator who sets the variable. The message for no credential keeps its
words ("`OPENAI_API_KEY` is not set") and adds where to sign in. An
interactive session starts without a credential and says so; a `--prompt`
turn without one still refuses to start.

## Open questions (for the owner)

1. **An OAuth client ID.** Codex's is public in its source, but it is
   registered for Codex (its redirect URIs, its `originator`, its terms).
   Shipping it as Writfold's default would present Writfold as Codex to
   OpenAI's sign-in page, and a change on their side would break it without
   notice. The options are: register a Writfold client (if OpenAI offers
   that to third parties), or the owner sets
   `WRITFOLD_OPENAI_OAUTH_CLIENT_ID` for their own machine, knowingly. Until
   then the ChatGPT mode is built and tested against a fake server and off
   by default.
2. Whether a minted key works for a ChatGPT account with no API
   organisation. Codex falls back to its own backend there; Writfold does
   not, and says "this account has no API access; use an API key".
3. Whether the issuer takes a form-encoded refresh (above).
4. A key ring (`libsecret`, Keychain) instead of a file: not built; a new
   dependency needs its own RFC.

## As built

`apps/writfold-agent/src/auth/` (the provider row, `decide`, `store`,
`credential`, `oauth`, `callback`, `flow`, `browser`, `cli`), `login.rs`
(the box), `live/signin.rs` (the loop's side), `Event::AuthChanged` in the
harness crate and its journal line. The ChatGPT choices are listed and say
they are off until `WRITFOLD_OPENAI_OAUTH_CLIENT_ID` is set.

## Not built

The Lean statement of `pick`; a key ring; a second provider's credential;
listing or switching between accounts.

## Evidence and tests

All on loopback, none against OpenAI: a fake OAuth server (code exchange,
token exchange for a key, refresh, a bad `state`, a timeout, a denial, the
device flow); file mode and atomicity; precedence and the four laws;
`/logout` removes the file; redaction by sentinel through every path; a
tmux script that opens `/login`, enters a key, makes one request against a
loopback provider and checks the header, the screen and every file.

## Decision log

- 2026-12-19: drafted and accepted under the owner's standing approval
  (issue #741), with the OAuth client question left open for the owner.
