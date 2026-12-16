# Posh TUI contributor guide

Posh TUI browses, renders and applies Oh My Posh themes from a terminal. See [README](README.md) for installation and keys, and [the implementation plan](IMPLEMENTATION_PLAN.md) for the handoff, regression journeys and future work.

## Runtime

- `main.rs` resolves paths, loads preferences, manages the terminal session, and consumes input and task completions. Help, version and shell completions work without a TTY.
- `app/` owns the selected theme, view, search, prompts and modal states. Only the latest preview task can paint. A shell review owns the target and proposed bytes until cancellation or confirmation. Catalogue refresh runs independently of that review.
- `core/themes.rs` uses a shared HTTP client with bounded requests. It validates filenames, ignores paths and URLs in old cached metadata, and validates JSON before writing cache entries. Request size limits are 4 MiB for the index and 2 MiB for a theme. It preserves potentially edited cache files. GitHub 429 responses and rate-limited 403 responses expose retry timing.
- `core/shell_plan.rs` parses managed markers, quotes paths, plans the shell edit and renders the diff from the reviewed bytes. Malformed markers stop writes. Hard revert also removes matching manual lines and rejects obvious multiline constructs for manual review.
- `core/recovery.rs` checks target identity and bytes, stages the replacement on the target filesystem, and preserves the original in a pending record before committing. Recovery verifies content hashes on restart. Ten recent committed records are tracked per resolved file. Old data can remain available for manual recovery.
- `preview.rs` invokes the real renderer with separate arguments, a five-second limit and bounded output. Immersive commands simulate output within the TUI. The editor uses a separate saved draft.
- `terminal.rs` restores raw mode, mouse state, the cursor and alternate screen after exit and editor transitions. The editor is invoked as an executable with arguments and inherits the normal terminal.

## Local state

On Linux these paths are relative to the standard XDG roots, with `~/.config`, `~/.cache` and `~/.local/share` as defaults. macOS and Windows use their platform app directories.

| Root | Files |
| --- | --- |
| Config | `posh-tui/config.toml` stores favourites, recent themes, zoom, the font hint and last applied preference. If parsing fails, fix the original and restart. The session uses defaults and leaves the file intact. |
| Cache | `posh-tui/themes_cache.json` and `posh-tui/themes/` provide offline browsing. Old copies may contain local edits. Preserve them until you know they are no longer needed. |
| Data | `posh-tui/applied/` stores content-addressed snapshots. `custom/` stores edits and `drafts/` holds work left by a failed or interrupted editor. `history/` stores private recovery files keyed by the resolved shell path. |

Applying after upgrading migrates the init command to a durable snapshot. An existing managed block can still reference an old cache file. The app leaves adjacent `.posh-tui.bak` files in place and labels any offered legacy restore as unverified. Review the entire diff before confirming. If an external editor changes the target during review, reopen the review. The per-target lock coordinates posh-tui processes. Other programs can still write the file.

## Testing and release

Run the locked Rust checks and the installer and workflow fixtures. Unit tests inject temporary state and loopback HTTP servers. They do not require the real catalogue.

```bash
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
bash -n install.sh
bash tests/installer.sh
python3 tests/workflow_checks.py
cargo build --locked --release
python3 tests/tui_journeys.py target/release/posh-tui
```

The pseudo-terminal harness runs on Linux using temporary shell files and fake renderers and editors. It exercises cold apply, immutable snapshots, restart and undo, review conflicts, dry run, download cancellation and terminal cleanup. Also verify real Bash, Zsh and Fish behavior before making runtime support claims. The version floor is checked separately from stable.

Tag builds use the same CI checks. The release job verifies that the tag, Cargo version and changelog agree, checks the five expected artifact files, and produces `checksums.txt`. Smoke tests run on compatible runners. A Linux ARM cross-build and the macOS x86_64 artifact can have build-only coverage. The release job is the only job with contents write access.

The OpenCode workflow accepts an explicit `/oc` or `/opencode` command from a repository owner, checks out the default branch and disables session sharing. The action definition is pinned. Its upstream installer still resolves its own CLI version. The local workflow fixture tests the invocation decision without credentials.
