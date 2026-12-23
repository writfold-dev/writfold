# Installing Writfold

> **Status:** built in v0.6.0-dev.20; the installer and the manual steps install the release named below. Moved here from the README on 27 November 2026.

```sh
curl -fsSL https://writfold.dev/install.sh | sh
```

That installs `writfold`, the command you type, and `writfold-agent`, the coding agent it starts. Then go to a project, type `writfold`, and `/login` inside it signs in to OpenAI (or set `OPENAI_API_KEY`). [Starting the harness](harness.md#starting-it) says which KB and run it uses.

The installer says what it will install before its first request, downloads each file from the GitHub release, and installs nothing until every file's SHA-256 matches the release's `.sha256` file and the checksum the installer carries for its version. The files go to `~/.local/bin`. It uses no sudo, edits no shell startup file and writes nothing under Claude Code's folder itself. On a first install on a terminal it ends with one list of optional things, every row unticked: the Claude Code plugin (when `claude` is on `PATH`) and the crawler. Under the list, the focused row shows what ticking it would run, fetch and write. Space or the row's number ticks it, Enter goes on with what is ticked, and Esc adds nothing. The list is drawn by the `writfold-agent` that was just checked and installed; the script itself reads no key. Without a terminal, with `TERM=dumb`, `--yes` or `--core`, and with `--version` of a release whose agent has no list, nothing is asked and one row names the option for each thing.

Running the same command again updates: every Writfold file there is moved to the same release, nothing is asked, and when they are already this release's nothing is downloaded.

Options go after `sh -s --`:

| Option | What it does |
|---|---|
| `--dry-run` | Lists every address and path, and touches nothing |
| `--core` | `writfold` alone: the project memory (`writfold kb`) and the hooks for Claude Code, without the agent |
| `--plugin`, `--no-plugin` | Adds the Claude Code plugin without the list, or neither adds nor offers it |
| `--crawl` | Also the [crawler](#the-crawler) |
| `--version V`, `--prefix DIR` | Another release (checked against its own `.sha256` files only), another folder |
| `--yes` | Shows no list |

`--agent` and `WRITFOLD_AGENT=1`, from before the agent was part of every install, are still taken and change nothing.

Writfold is a preview for one person and their agents, working on local
clones; its formats and commands may still change between previews
([changes](changes.md) lists each change).

## By hand

The same steps:

```sh
base=https://github.com/writfold-dev/writfold/releases/download/v0.6.0-dev.89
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

Each release also carries `writfold-crawl-x86_64-linux-musl`, the [crawler](../rfcs/2026-12-19-crawl-in-the-monorepo.md) that fetches pages into a snapshot store (`writfold-crawl run --config crawl.toml --store DIR --out DIR`). It is a second static binary of the same release with its own checksum, built from the same commit, so its snapshot format and citations are the ones that release's `writfold` reads. Add `-s -- --crawl` (or set `WRITFOLD_CRAWL=1`) to have the installer fetch it too. It is verified against its release `.sha256` file and the checksum the installer pins for its default version, and nothing is installed unless every binary verifies. Or fetch it by hand the way `writfold` is fetched above:

```sh
curl -LO "$base/writfold-crawl-x86_64-linux-musl" -LO "$base/writfold-crawl-x86_64-linux-musl.sha256"
echo "$(cut -d' ' -f1 writfold-crawl-x86_64-linux-musl.sha256)  writfold-crawl-x86_64-linux-musl" | sha256sum -c
install -D -m 755 writfold-crawl-x86_64-linux-musl ~/.local/bin/writfold-crawl
```

## The harness

The terminal harness is a third static binary of the same release, `writfold-agent-x86_64-linux-musl` ([#481](https://github.com/writfold-dev/writfold/issues/481)), with its own `.sha256`, built from the same commit by the same `scripts/release build`, and installed under the file name `writfold-agent` beside `writfold`, which starts it. Core installs and works alone (`--core`): the harness is not a dependency of `writfold`, and removing `writfold-agent` changes nothing about Core. It shares Core's release train and version (both binaries report the same `--version`), so the supported Core formats are those of the release it ships in: see [the format matrix](harness.md#which-core-formats-it-reads). The installer installs it unless `--core` is given; by hand:

```sh
curl -LO "$base/writfold-agent-x86_64-linux-musl" -LO "$base/writfold-agent-x86_64-linux-musl.sha256"
echo "$(cut -d' ' -f1 writfold-agent-x86_64-linux-musl.sha256)  writfold-agent-x86_64-linux-musl" | sha256sum -c
install -D -m 755 writfold-agent-x86_64-linux-musl ~/.local/bin/writfold-agent
```

`writfold` itself stays network-free; only the crawler (and the agent) link an HTTP client.
