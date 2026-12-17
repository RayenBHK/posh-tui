# posh-tui

A terminal UI for browsing, previewing, and applying [Oh My Posh](https://ohmyposh.dev) themes — built in Rust.

![Rust](https://img.shields.io/badge/rust-1.89%2B-orange)
![License](https://img.shields.io/badge/license-MIT-blue)
![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20WSL-lightgrey)

---

## What it does

- Browse all 120+ Oh My Posh themes in a scrollable list (with mouse-wheel navigation)
- **Live ANSI preview** — calls the real `oh-my-posh` binary, renders the actual prompt with full colors
- **Immersive mode** — full-screen preview at true terminal width with a fake interactive shell
- **Live Theme Editing** — drop into your `$EDITOR` to tweak a theme and see it reload instantly
- Apply a theme directly to your shell config (`~/.bashrc`, `~/.zshrc`, `~/.config/fish/config.fish`)
- Safe by default: `--dry-run` support and reviews the diff and saves recovery data before changing the shell
- Undo, soft revert, and hard revert capabilities
- Fuzzy search powered by [nucleo](https://github.com/helix-editor/nucleo)
- Persistent favourites and last-applied theme across sessions

---

## Requirements

- [Oh My Posh](https://ohmyposh.dev/docs/installation/linux) installed and in `$PATH`
- A [Nerd Font](https://www.nerdfonts.com) installed and set in your terminal
- Rust 1.89+ (for building from source)

---

## Install

### curl (recommended)

```bash
curl -sSf https://raw.githubusercontent.com/RayenBHK/posh-tui/main/install.sh | bash
```

Verifies the binary against the release SHA-256 before installing to `~/.local/bin/posh-tui`. The script needs curl and either sha256sum or shasum.

### cargo

```bash
cargo install --git https://github.com/RayenBHK/posh-tui
```

### Manual build

```bash
git clone https://github.com/RayenBHK/posh-tui
cd posh-tui
cargo build --release
./target/release/posh-tui
```

---

## Usage

```bash
posh-tui
```

You can also run with options:
```bash
posh-tui --dry-run
posh-tui --generate-completions bash > ~/.local/share/bash-completion/completions/posh-tui
```

Cached themes appear while GitHub refreshes in the background. Press r to retry a failed refresh. Dry run shows the real diff and leaves preferences, cache, themes, history and shell files untouched.

---

## Keybindings

### Navigation

| Key | Action |
|-----|--------|
| `↑` / `k` | Move up |
| `↓` / `j` | Move down |
| `g` / `G` | Jump to top / bottom |
| `PgUp` / `PgDn` | Page scroll |

### Preview

| Key | Action |
|-----|--------|
| `Space` | Refresh the selected theme's preview |
| `Tab` | Switch between the list and preview in narrow terminals |
| `p` | Immersive full-screen preview |
| `<` / `>` | Scroll preview left / right |
| `-` / `=` | Simulate more / fewer terminal columns |
| `0` | Reset simulated columns |

Below 72 columns, the theme list and preview use the full terminal width one at a time. Press Space to open and refresh the preview, or Tab to switch panes while keeping your selection.

### Immersive mode

| Key | Action |
|-----|--------|
| `Enter` | Run a simulated command |
| `Ctrl+A` | Review the theme for applying |
| `Esc` | Return to browser |

Try typing: `ls`, `git status`, `git log`, `neofetch`, `pwd`, `help`

### Actions

| Key | Action |
|-----|--------|
| `Enter` | Review the shell edit for the selected theme |
| `u` | Review undo for the last shell edit |
| `U` | Soft revert — remove posh-tui block only |
| `Ctrl+U` | Review hard revert, including matching manual Oh My Posh lines |
| `e` | Edit selected theme in `$EDITOR` |
| `f` | Toggle favourite |
| `F` | Toggle favourites-only view |
| `R` | Toggle recently viewed |
| `r` | Refresh theme list from GitHub |
| `/` | Fuzzy search |
| `n` / `N` | Dismiss Nerd Font warning banner |
| `?` | Help overlay |
| `q` | Quit |
| Mouse wheel | Scroll a dialog or navigate the theme list |

In the list, `>` marks the selected row. The tags `A`, `F` and `!` mark the applied theme, favourites and theme files unavailable offline.

---

## How apply works

Press Enter to prepare an exact diff for Bash, Zsh or Fish. Use the arrow keys, PageUp/PageDown or the mouse wheel to scroll. Home and End jump to the first and last pages. Enter confirms and Esc cancels. Review requires at least 32 columns and 8 rows.

Bash uses ~/.bashrc, Zsh respects an absolute ZDOTDIR, and Fish respects XDG_CONFIG_HOME. Applied themes live outside the cache, so clearing downloads does not invalidate newly applied themes.

Press u to review undo. If the shell file changed after apply, posh-tui offers to remove the managed block while preserving later edits when possible. Existing .posh-tui.bak files remain available as unverified legacy backups. A malformed marker block must be fixed manually before applying or reverting.

Press e to edit a draft using VISUAL or EDITOR. Include an option such as --wait for a GUI editor. When the draft is valid it becomes a local copy, while the installed prompt stays on its current revision until you apply again.

## Platforms and local files

Use Bash, Zsh or Fish on Linux, macOS or WSL for shell edits. Native Windows release binaries can browse and preview with an available renderer. PowerShell profile editing is planned separately.

On Linux, preferences live in ~/.config/posh-tui and downloads in ~/.cache/posh-tui. Applied snapshots, local edits and recovery data live in ~/.local/share/posh-tui. These paths follow XDG overrides. See the [contributor guide](DOCUMENTATION.md) for details.

## Built with

- [ratatui](https://github.com/ratatui-org/ratatui) — TUI framework
- [crossterm](https://github.com/crossterm-rs/crossterm) — terminal events
- [tokio](https://tokio.rs) — async runtime
- [reqwest](https://github.com/seanmonstar/reqwest) — HTTP client
- [nucleo](https://github.com/helix-editor/nucleo) — fuzzy search
- [serde](https://serde.rs) — serialisation
- [clap](https://docs.rs/clap) — CLI argument parsing
- [thiserror](https://docs.rs/thiserror) — ergonomic error types
- [insta](https://insta.rs) — UI snapshot testing

---

## License

MIT © [RayenBHK](https://github.com/RayenBHK)
