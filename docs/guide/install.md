# Installing Writfold

> **Status:** built in v0.6.0-dev.20; the installer and the manual steps install the release named below. Moved here from the README on 27 November 2026.

```sh
curl -fsSL https://writfold.dev/install.sh | sh
```

It prints its plan, downloads the static binary from the GitHub release,
checks its SHA-256, writes `~/.local/bin/writfold`, and asks before adding
the Claude Code plugin. No sudo, no edits to shell startup files. Add `-s -- --dry-run` to see the plan without installing, or
`-s -- --no-plugin` to skip the plugin.

Add `-s -- --agent` (or set `WRITFOLD_AGENT=1`) to also install the native harness, `writfold-agent`, next to `writfold`.
It is downloaded and checked the same way (its release `.sha256` file, and the checksum the installer pins for its default version),
and nothing is installed unless both binaries verify. The installer never asks about it: it is installed only when `--agent` is given. Then type `writfold` in a terminal: with no arguments it starts the harness, and `/login` inside it signs in to
OpenAI (or set `OPENAI_API_KEY`). [Starting the harness](harness.md#starting-it) says which KB and run it uses.

Writfold is a preview for one person and their agents, working on local
clones; its formats and commands may still change between previews
([changes](changes.md) lists each change).

## Licenses

Each released binary prints the license texts and copyright lines of the software it contains: `writfold --licenses`, `writfold-agent --licenses`, `writfold-crawl --licenses`. The same text is [THIRD-PARTY-NOTICES](../../THIRD-PARTY-NOTICES), written by `scripts/third_party_notices.py` from the locked dependencies; the quality step refuses a stale one.

## By hand

The same steps:

```sh
base=https://github.com/writfold-dev/writfold/releases/download/v0.6.0-dev.90.4
curl -LO "$base/writfold-x86_64-linux-musl" -LO "$base/writfold-x86_64-linux-musl.sha256"
echo "$(cut -d' ' -f1 writfold-x86_64-linux-musl.sha256)  writfold-x86_64-linux-musl" | sha256sum -c
install -D -m 755 writfold-x86_64-linux-musl ~/.local/bin/writfold
claude plugin marketplace add writfold-dev/writfold
claude plugin install writfold@writfold
writfold kb guard selftest --hooks "$CLAUDE_PLUGIN_ROOT/hooks/hooks.json"   # exit 0 when every hook answers, 2 on any finding
```

The last line is the self-test ([hooks](hooks.md#proving-the-guards-would-run-guard-selftest)); an installer can fail on its exit code. The next session start also runs it, once, whenever the binary or the registrations file changed since the last whole result.

The marketplace serves the plugin from `main`, which calls only hook events
the newest release has; install that release's binary (the tag above, which
a test keeps equal to the pre-release line) so the two agree.

## From source

On Linux x86_64 with [rustup](https://rustup.rs) (the pinned
toolchain installs on first build):

```sh
cargo build --release -p writfold
```


The binary is static (musl, rustls); Git is its one native dependency. Linux x86_64 or WSL2.

## The crawler

Each release also carries `writfold-crawl-x86_64-linux-musl`, the [crawler](../rfcs/2026-12-19-crawl-in-the-monorepo.md) that fetches pages into a snapshot store (`writfold-crawl run --config crawl.toml --store DIR --out DIR`). It is a second static binary of the same release with its own checksum, built from the same commit, so its snapshot format and citations are the ones that release's `writfold` reads. Add `-s -- --crawl` (or set `WRITFOLD_CRAWL=1`) to have the installer fetch it too. It is verified against its release `.sha256` file and the checksum the installer pins for its default version, with `--agent` and `--crawl` combinable, and nothing is installed unless every binary verifies. Or fetch it by hand the way `writfold` is fetched above:

```sh
curl -LO "$base/writfold-crawl-x86_64-linux-musl" -LO "$base/writfold-crawl-x86_64-linux-musl.sha256"
echo "$(cut -d' ' -f1 writfold-crawl-x86_64-linux-musl.sha256)  writfold-crawl-x86_64-linux-musl" | sha256sum -c
install -D -m 755 writfold-crawl-x86_64-linux-musl ~/.local/bin/writfold-crawl
```

## The harness

The terminal harness is a third static binary of the same release, `writfold-agent-x86_64-linux-musl` ([#481](https://github.com/writfold-dev/writfold/issues/481)), with its own `.sha256`, built from the same commit by the same `scripts/release build`, and installed under the command name `writfold-agent` beside `writfold`. Core installs and works alone: the harness is not a dependency of `writfold`, and removing `writfold-agent` changes nothing about it. It shares Core's release train and version (`writfold-agent --version` and `writfold --version` agree), so the supported Core formats are those of the release it ships in: see [the format matrix](harness.md#which-core-formats-it-reads). The installer installs it with `--agent` (above); by hand:

```sh
curl -LO "$base/writfold-agent-x86_64-linux-musl" -LO "$base/writfold-agent-x86_64-linux-musl.sha256"
echo "$(cut -d' ' -f1 writfold-agent-x86_64-linux-musl.sha256)  writfold-agent-x86_64-linux-musl" | sha256sum -c
install -D -m 755 writfold-agent-x86_64-linux-musl ~/.local/bin/writfold-agent
```

`writfold` itself stays network-free; only the crawler (and the agent) link an HTTP client.
