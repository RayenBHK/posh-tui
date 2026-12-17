# Posh TUI implementation plan

**Start with the release blockers in milestone A.** A user must be able to install the binary, choose a theme, review the exact change, open a new terminal with that theme, and undo the change without losing unrelated settings. A slow network or stale preview must never change the theme they confirm.

This is a working handoff for the next implementer. It describes proposed changes. The checklist and handoff below record current implementation progress. The version numbers are planning targets. Completing a milestone does not itself publish a release.

## 1. How to use this plan

- Repository [RayenBHK/posh-tui](https://github.com/RayenBHK/posh-tui). The audited local clone is `~/Projects/Personal/posh-tui`. The baseline is [d883302](https://github.com/RayenBHK/posh-tui/commit/d883302dda1e02b8c4f8d5db5173011314dcdccc) on `main`, package 0.4.2. The published v0.4.2 tag predates some fixes on main. Work from the user's current checkout and preserve newer changes.
- This document is self-contained. The local `analysis.md` is ignored by Git and contains the original evidence. Do not assume another checkout has it.
- In this workspace prefix shell commands with `rtk`. Use `rtk proxy` when full output matters. Start by checking `rtk git rev-parse --show-toplevel`, `rtk git status --short --branch` and `rtk git log -1 --oneline`. Check applicable repository instructions. If starting elsewhere, set the working directory explicitly for every command.
- Follow the scope the user assigns. For a full implementation use the sequence below. For a named step, check its prerequisites first. Use small buildable changes. Keep formatting changes separate from behavior changes. Preserve existing keybindings except where this plan explicitly changes their behavior.
- For each step, reproduce the failure or define a user-visible acceptance case, implement the smallest coherent change, run the focused checks, then review the diff. Check off a step only when its exit criteria pass. Record failures and untested platforms in the handoff at the end. No blanket lint suppressions, automatic snapshot acceptance, or unrelated dependency upgrades.
- Names of proposed modules and types are suggestions. The behavior, compatibility rules and tests are the acceptance criteria. Defer new features until the shared operation they need is reliable. Each row below has a usable stopping point.

| Milestone | Recommended sequence | Outcome |
| --- | --- | --- |
| A · 0.4.3 | A01–A12 | Working installer, safe file operations, validated themes, responsive previews, retryable refresh and correct dialogs |
| B · 0.5.0 | B01–B05 after A | Consistent keyboard and mouse behavior, flexible layouts, recovery history and measured performance |
| C · 0.6.0 | C01–C05 after B | Local themes, import/export, comparison, scenario previews, color editing and discovery |
| D · toward 1.0 | D01–D04 after A, integrate B/C when present | Diagnostics, scriptable commands, cross-platform verification and release readiness |
| Optional · native PowerShell | P01 after D01 and a Windows test environment | Explicitly tested profile support, independently releasable |

### Execution checklist

Use this as the progress index. Each link jumps to the detailed instructions and acceptance checks. Mark completed items here.

- [x] [A01 · Isolate tests and establish a repeatable baseline](#a01)
- [x] [A02 · Repair and validate installation](#a02)
- [x] [A03 · Centralize paths and make preferences recoverable](#a03)
- [x] [A04 · Replace independent shell rewriting loops with one planner](#a04)
- [x] [A05 · Make commit and undo conflict-aware across restarts](#a05)
- [x] [A06 · Give every theme action the same validated source](#a06)
- [x] [A07 · Keep a stable selection through navigation and filtering](#a07)
- [x] [A08 · Unify startup and manual refresh](#a08)
- [x] [A09 · Bind review and commit to the same operation](#a09)
- [x] [A10 · Cancel obsolete previews and keep input responsive](#a10)
- [x] [A11 · Restore the terminal reliably and protect edits](#a11)
- [x] [A12 · Put the patch behind reproducible release checks](#a12)
- [x] [B01 · Adapt the layout to available terminal space](#b01)
- [ ] [B02 · Make controls consistent across modes](#b02)
- [ ] [B03 · Make offline state, errors and theme provenance visible](#b03)
- [ ] [B04 · Expose recovery history](#b04)
- [ ] [B05 · Measure and reduce hot-path work](#b05)
- [ ] [C01 · Save and manage custom themes](#c01)
- [ ] [C02 · Import, export and reset](#c02)
- [ ] [C03 · Compare two actual prompts](#c03)
- [ ] [C04 · Add repeatable preview scenarios](#c04)
- [ ] [C05 · Add color editing, metadata and filters](#c05)
- [ ] [D01 · Build a read-only doctor command](#d01)
- [ ] [D02 · Expose the existing workflows through CLI commands](#d02)
- [ ] [D03 · Verify supported platforms and accessibility](#d03)
- [ ] [D04 · Rehearse upgrade, recovery and release](#d04)
- [ ] [P01 · Optional native PowerShell support](#p01)

### Audit baseline to reproduce selectively

| Observed on Linux | Where to fix |
| --- | --- |
| 32 tests and default Clippy passed on Rust 1.96. The suite still wrote zoom 3.0 into the chosen config directory. All-target Clippy reported two guards across awaits and two needless borrows. Formatting differed in ten files. | A01, A12 |
| The installer tries a versioned asset and a bare fallback. Neither exists in [v0.4.2](https://github.com/RayenBHK/posh-tui/releases/tag/v0.4.2). | A02 |
| A missing closing marker swallowed an unrelated export in both revert modes. Undo discarded a later edit. First apply to an absent file left no undo. | A04–A05 |
| A new selection could install a nonexistent theme. A 404 body became a cache hit. The generated shell command contained unquoted paths. | A06, A09 |
| Scrolling during confirmation switched catppuccin to tokyo-night. F changed the label but kept an old prompt. Unstarring the last favourite left a nonempty list with no selection. | A07, A09–A10 |
| Three immediate 429s delayed a cached list by 3.05 s. A 1.5 s response delayed quit by 1.52 s. A failed refresh spun indefinitely. | A08, A10 |
| At 80×24 the proposed command stopped at “Writes: eval”. Quit was missing from Help even at 120×30. Immersive help said Enter applies. | A09, B01–B02 |

## 2. Shared design decisions

Keep Rust, Tokio, Ratatui, Crossterm, Nucleo, the real Oh My Posh renderer and the simulated immersive commands. Keep the binary crate unless a concrete integration need justifies exposing a library. Prefer explicit values passed to small functions over a framework or a global service container.

| Owner | Responsibility | Boundary |
| --- | --- | --- |
| [main.rs](src/main.rs) | Parse CLI, assemble dependencies, manage terminal lifecycle, drive events | No independent catalogue fetch or shell edit implementation |
| [app](src/app/mod.rs) | Own user-visible state, apply actions, start work and accept results | Never await network or a preview child from an input or draw handler |
| [input](src/input/mod.rs) | Route key and mouse events by active mode | Only the active surface can consume an event |
| [core](src/core/mod.rs) | Resolve paths, validate themes, plan and commit shell edits, persist config | No rendering, keyboard handling or implicit test access to user directories |
| [preview.rs](src/preview.rs) | Render a specific validated theme in a specific context | Return a typed result tagged with its request identity |
| [ui](src/ui/mod.rs) | Draw current state and compute layout | No filesystem, subprocess launch, network, or mutating the selected theme during draw |

Use these conceptual structures as needed. Add them where first used and remove superseded state in the same change.

- **AppPaths** contains explicit config, cache, data, history and shell paths. Production resolves them once. Tests inject all roots.
- **ThemeId** contains origin and stable identity. Use the validated upstream filename for remote identity and a locally generated ID for custom themes. Labels, vector positions and download revisions are separate. A theme revision identifies the exact bytes.
- **Visible list** contains ordered IDs and an optional selection. The selection is absent exactly when the list is empty. A single view enum replaces independent favourite and recent booleans.
- **PreviewKey** contains generation, theme ID and revision, pane or immersive context, shell, effective columns and eventually scenario. Preview state is idle, pending, ready or failed. Only the active key can update the screen or recent history.
- **ChangePlan** owns the operation, resolved destination, optional pinned theme and binary, original file state, proposed file state and reviewable diff. File state distinguishes absent from present with zero bytes. Confirmation owns its plan. Commit consumes that plan exactly once.
- **Operation result** distinguishes no change, cancelled, failed before write, committed, and committed with a follow-up warning. If a preferences save fails after a shell edit, report the actual shell outcome. Keep typed errors in [error.rs](src/core/error.rs) until rendering.

### Event ownership and ordering

Run the UI with one owner of App. Let background tasks send typed completion events. Keep effects narrow enough to test by delivering those events in any order. The names below describe intended transitions.

| Input or result | Immediate state change | Deferred work and acceptance rule |
| --- | --- | --- |
| Catalogue loaded | Rebuild visible IDs, reconcile selection | Only the latest catalogue request may replace data. Preserve the active dialog. |
| Selection or render context changed | Invalidate old key and reset stale prompt | Schedule latest preview. Accept only the matching generation, ID, context and revision. |
| Apply requested | Capture selected identity and enter Preparing | Obtain validated bytes, preflight and prepare diff. The result may only open Review for the same operation. |
| Review cancelled | Drop draft plan and restore origin mode | Invalidate pending completions. Discard only application-owned scratch files. |
| Reviewed live change confirmed | Move the owned plan into Committing | Exactly one matching completion can resolve it. Keep processing resize and defer quit until the write outcome is known. |
| Reviewed simulation closed | Return to origin mode | No commit task is created. |
| Commit succeeded | Show actual result, reconcile active state | A later config save failure produces a warning. It cannot reverse the displayed commit outcome. |
| Commit conflict | Disable the old confirmation | Offer a newly calculated diff or cancellation. Never silently approve a refreshed plan. |

Keep a current request ID per operation kind. The catalogue ID must not cancel a preview or a shell transaction. If an asynchronous completion arrives while an editor owns the terminal, queue or discard it according to identity and reconcile on return. Use worker handles or bounded channels so a failed worker has an observable terminal state.

### Persistence and migration contract

| Data | Location relative to the platform's application roots | Lifetime |
| --- | --- | --- |
| Preferences | Existing config root under `posh-tui/config.toml` | Preserve current fields and defaults, including hidden warning, favourites, zoom and recent entries |
| Catalogue and downloaded files | Existing cache root under `posh-tui/themes_cache.json` and `posh-tui/themes/` | Rebuildable only for verified upstream copies |
| Applied snapshots | Data root under `posh-tui/applied/<content-digest>.omp.json` | Immutable, retained while referenced by the shell or a recoverable backup |
| Edited themes | Data root under `posh-tui/custom/<id>/` | User-owned, independent of cache cleanup and refresh |
| Recovery records | Private application data under `posh-tui/history/<target-id>/` | Per resolved shell target. Keep required snapshots and operation metadata together |

1. Read existing TOML and cached lists without requiring a migration at startup. Treat legacy names as upstream references when unambiguous. Retain unresolved favourites. Preserve old cache paths referenced by existing rc files. Migrate to a durable snapshot on the next explicit apply.
2. Old cache files may be the user's only edited copies. Without a reliable upstream fingerprint, treat them as potentially edited. Never overwrite them on refresh. Offer recovery or a named copy. Use a separate verified cache entry if new upstream bytes are needed.
3. Keep legacy adjacent `.posh-tui.bak` files intact. Recognize them as unverified recovery sources. Show an explicit diff before offering restoration. Update help and docs for the new history location.
4. Avoid persisting arbitrary absolute paths or remote URLs from catalogue data as authority. Resolve each path from its validated ID and configured root. Never use display names as filesystem paths. If required roots cannot be determined, explain the unavailable operation and keep browsing usable.
5. **Dry run policy proposed here.** Show the same proposed shell diff using the same planner. Keep rc files, history, installed snapshots, custom files, preferences and application caches unchanged. Use in-memory results or disposable scratch storage when fetching or rendering is necessary. Disable edit/import writes in dry run. This strengthens the existing flag. Document the behavior and verify it with a directory comparison.

## 3. Milestone A · 0.4.3 · reliability

<a id="a01"></a>

### A01. Isolate tests and establish a repeatable baseline

**Start here.** Touch [app construction](src/app/mod.rs), [config](src/core/config.rs), [theme HTTP tests](src/core/themes.rs), [zoom tests](src/app/preview_state.rs), [favourite tests](src/app/theme_state.rs) and [UI tests](src/ui/mod.rs).

1. Before running the current suite on Linux, isolate it using fresh directories. Replace each `/tmp/posh-tests.EXAMPLE` in the second command with the actual temporary directory returned by the first. Do not set the user's home directory. The XDG override is a Linux precaution. On platforms where the platform config resolver ignores it, inject paths before running the affected tests.

   ```bash
   rtk proxy mktemp -d /tmp/posh-tests.XXXXXXXX
   rtk proxy env XDG_CONFIG_HOME=/tmp/posh-tests.EXAMPLE/config XDG_CACHE_HOME=/tmp/posh-tests.EXAMPLE/cache XDG_DATA_HOME=/tmp/posh-tests.EXAMPLE/data INSTA_UPDATE=no cargo test --locked
   ```

2. Record the initial build, format and lint results. Inspect the temporary preferences after the suite. Keep the new fixture independent of environment-based paths even when those overrides exist.
3. Split production construction from state creation. Pass a prepared config and explicit paths into the constructor. Provide one shared fixture owning its TempDir for the whole test lifetime. Remove literal shared `/tmp` roots and real config reads from all tests, including snapshots and config tests.
4. Inject the GitHub API base and raw-file base into the HTTP functions. Preserve the existing production API override if supported intentionally. Use a separate mock server per test. Remove process-global environment mutation, ENV_LOCK and unnecessary borrows. Make backoff testable with injected delay or a controllable clock.
5. Seed one fixture with an existing favourite, non-default zoom, recent entries and an applied name. Keep a second sentinel file outside the fixture. Exercise zoom, favourite changes, preview and reload. Assert exact saved values in the fixture and unchanged sentinel bytes. Use default state explicitly for snapshots.
6. Run the suite with normal test parallelism and once serially for isolation. Run all-target Clippy. Apply rustfmt in a distinct formatting-only change after reviewing the baseline diff. Keep tracked snapshots under manual review.

**Done when** tests are deterministic with non-default preferences, all writes and mock URLs are isolated, and no test mutex spans an await. Retain the existing coverage of successful retries and exhaustion.

<a id="a02"></a>

### A02. Repair and validate installation

**Independent after baseline inspection.** Touch [install.sh](install.sh), [release.yml](.github/workflows/release.yml), [README](README.md) and add an installer test script plus small fixtures.

1. Keep the existing default install destination. Factor OS/CPU mapping, tag lookup, asset resolution, verification and installation into small Bash functions. Provide a testable function taking an explicit destination. Preserve the piped Bash invocation and macOS Bash compatibility.
2. Use the exact names below. The release tag belongs in `releases/download/<tag>/<asset>`. Remove the unverified bare-binary fallback. Reject unsupported targets before any installation. Handle HTTP errors, empty or malformed tags and redirects explicitly.

   | uname OS | uname CPU | Release asset |
   | --- | --- | --- |
   | Linux | x86_64 | `posh-tui-x86_64-linux` |
   | Linux | aarch64 or arm64 | `posh-tui-aarch64-linux` |
   | Darwin | x86_64 | `posh-tui-x86_64-macos` |
   | Darwin | arm64 or aarch64 | `posh-tui-aarch64-macos` |

3. Stage the binary and `checksums.txt` in a private temporary directory on the destination filesystem. Ensure traps remove only that directory on success, error or interruption. Fail early if required tools are unavailable. Use bounded curl requests with redirect and status handling.
4. Match exactly one checksum line for the selected filename. Validate the 64 hex characters and compare with `sha256sum` or `shasum -a 256`. Reject missing, duplicate, malformed or mismatching entries. Verify before chmod or execution. Smoke test the verified staged binary with `--version` on a compatible host and atomically replace the destination only after success. Preserve prior binaries on failure.
5. Check PATH by directory components. Print a clear installed path and shell-appropriate next step. Avoid modifying startup files from the installer.
6. Mock release metadata, uname and downloads. Assert requested paths against the actual workflow asset list. Cover all four targets, CPU aliases, unsupported OS/CPU, redirected download, interrupted download, missing checksum tool, malformed checksums, wrong version, spaces in paths and an existing install. Use stub binaries for simulated architectures, real binaries for host smoke tests.

**Done when** `rtk proxy bash -n install.sh` and fixture tests pass and failures preserve an existing binary byte for byte. A12 connects these checks to packaged artifacts before publication.

<a id="a03"></a>

### A03. Centralize paths and make preferences recoverable

**Needs A01.** Touch [core config](src/core/config.rs), [shell detection](src/core/shell.rs), [main](src/main.rs), [App](src/app/mod.rs). Introduce a small internal paths or storage module and register it in [core/mod.rs](src/core/mod.rs).

1. Resolve config, cache and durable data directories once using the existing platform path facility. For Bash default to `~/.bashrc`, for Zsh honor an absolute ZDOTDIR when present, and for Fish honor its XDG config directory. Detect supported shells by executable basename. Show the actual target before writing. Missing or unsupported shells permit browsing and give a specific reason for disabling shell actions.
2. Distinguish a missing config from permission, read and TOML parse failures. Use defaults only for a missing file. For invalid data, use session defaults with a visible warning and suppress automatic persistence until the user explicitly recovers the file. Preserve unknown fields on a compatible edit or decline to rewrite a newer unsupported schema.
3. Keep one persisted preference model. Validate finite zoom within 0.5–3.0, deduplicate recent IDs, cap at ten, preserve ordering and migrate names without losing missing entries. Separate “last used” from “confirmed active in this rc”.
4. Add a reusable same-directory temporary write primitive. Create parents where appropriate, write fully, flush, sync when required for durable state, persist with platform-appropriate replacement, and clean up after failure. Use private permissions for user data. Handle replace failures on Windows explicitly. Shell writes require A05's additional checks.
5. Save only changed settings. Coalesce frequent updates and flush on orderly exit. Report a failed save once, keep dirty state for retry, and avoid printing into the active terminal. Preserve the original file if staging or replacement fails.

**Done when** missing, valid legacy, malformed, unreadable, future-format, and unwritable preferences have distinct tested outcomes. An ordinary browse after a parse error cannot overwrite the damaged file. Test dry run and shutdown with pending saves.

<a id="a04"></a>

### A04. Replace independent shell rewriting loops with one planner

**Needs A03.** Start in [shell.rs](src/core/shell.rs) with ShellInfo::load, replace_managed_block, remove_managed_block, remove_all_omp_lines and hard_revert_preview. Separate pure parsing and planning from file access.

1. Read the target at preparation time. Retain its exact original bytes and file identity. Avoid lossy conversion. Reject unsupported encodings with an actionable error before creating backups. Keep byte ranges for each line including its terminator. Preserve surrounding CRLF, LF, whitespace, blank lines and lack of final newline.
2. Recognize only exact marker lines after trimming horizontal whitespace. Parse into absent, a single complete block, or a diagnostic with line numbers. Reject a stray end, unmatched start, nested markers, multiple blocks or ambiguous boundaries. For example, both reverts and apply must reject this file unchanged.

   ```bash
   # header
   # posh-tui:start
   oh-my-posh init bash
   export KEEP=yes
   ```

3. For apply, replace just the complete block or append the minimum separator and a new block using the file's line ending. For soft revert, remove just that range. For hard revert, include the entire validated block plus the documented external Oh My Posh matches. Deduplicate overlapping ranges. Keep the existing external substring policy explicit in the warning, including comments and compound lines. If removing a partial multiline construct cannot be reviewed safely, block that edit and explain where manual review is needed.
4. When a complete block contains user-added lines, show every removed line, including markers, before replacement or removal. Generate the diff and line numbers from the same original and proposed bytes used for commit. Display whitespace and newline-only changes clearly. Escape terminal control characters when displaying file content. Avoid printing unrelated rc content in logs.
5. Resolve the executable once during preparation, with a usable absolute path. Construct a single shell-specific init statement, quoting binary and config paths as literal arguments. Use correct escaping separately for Bash/Zsh and Fish. Reject unrepresentable paths, embedded line breaks and ambiguous executable results. Never run the user's rc to discover its state.
6. Return a no-change outcome for an identical apply, missing soft-revert block or zero hard-revert matches. No-change must leave the backup chain and original bytes alone. Retire the stale has_managed decision and independent preview filters.

**Done when** table-driven tests cover every marker case, marker text in unrelated lines, valid blocks with extra lines, CRLF, no final newline, trailing spaces, Unicode, empty files, missing files and no-ops. Run generated statements in clean available shells with an argument-recording fake executable and paths containing spaces, apostrophes, parentheses, dollar signs and backslashes. Assert the exact argv. Only use temporary fixtures.

<a id="a05"></a>

### A05. Make commit and undo conflict-aware across restarts

**Needs A04.** Build this step against prepared fixture bytes and a pre-existing valid snapshot. Wire the production snapshot resolver after A06 in A09. Extend [shell operations](src/core/shell.rs). Add a dedicated recovery module if needed. Keep the existing user-facing routes in [App](src/app/mod.rs) coordinated with A09.

1. Define one private history directory per resolved target. Record a schema version, operation ID, logical and resolved path, original existence, pre- and post-write digests, backup reference, permissions needed for restoration, applied snapshot reference and prior eligible record. Use a stable digest such as SHA-256. Never use DefaultHasher as a persisted fingerprint. Store exact backup bytes privately. Distinguish a missing file from an empty one.
2. For a symlinked rc, show the link and final target and preserve the symlink. Reject dangling links, cycles, non-regular targets and replacements that cannot preserve required metadata. For hard links or unsafe ownership, return a clear manual-action error. Confirm target identity again at commit. Create absent parents such as the Fish config directory only for an approved real write.
3. Implement the following commit sequence. Serialize cooperating writers with a per-target lock. Keep lock duration independent of network requests or user review. Recheck for external edits as close to replacement as possible. Document that an outside editor need not honor the lock.

   | Order | Action | Failure handling |
   | --- | --- | --- |
   | 1 | Reject dry run, no-op or stale plan at the mutation boundary. Verify the resolved target, expected bytes or absence, permissions and pinned inputs. | Abort with a refreshed review option. Preserve previous undo data. |
   | 2 | For apply, persist the validated immutable theme snapshot from A06 and verify its digest. | Leave the rc untouched. A preexisting snapshot must never be truncated. |
   | 3 | Persist original state and a pending recovery record. Stage proposed rc bytes beside the resolved target and preserve applicable mode and ownership. | Abort before replacing the target if backup or staging fails. |
   | 4 | Recheck current state. Atomically replace the target or exclusively create an absent one. For undo to absence, remove only the exact unchanged file the app created. | If an expected state differs, stop and preserve the user's file. |
   | 5 | Verify resulting state, sync where supported, finalize recovery metadata and update application state. | If finalization fails after replacement, report that the file changed and keep the recovery record for restart. |

4. On restart reconcile pending records with actual state. A match to the proposed state allows finalization. A match to the original state means no edit was installed. Any other outcome requires review. Never guess from timestamps, silently reapply or silently roll back.
5. Undo targets the latest eligible committed operation for that shell. Verify backup integrity and compare the live file to the recorded post-state. If unchanged, propose the original state. If changed, preserve edits and offer a new diff for removing just a valid managed block when applicable. Never automatically copy an old whole-file backup over a changed target. Allow cancellation throughout review.
6. Mark successfully undone records consumed so repeated undo cannot restore the same stale backup. Maintain a bounded history, initially ten committed operations per target, and prune only after a successful transaction. Keep pending records and any referenced snapshots. Do not automatically delete legacy backups or unrelated files. Re-read the active block after apply, undo, and both reverts. If its identity is unknown, clear the active checkmark.

**Done when** tests cover apply A → B → undo → A, another undo to the original, restart between operations, missing vs empty first rc, later edits, backup corruption, stale legacy backup, concurrent writer, retargeted symlink, permissions, failure before replace, failure after replace and no-op preservation. Verify the full directory tree for dry run. The last usable recovery record survives every pre-write failure.

<a id="a06"></a>

### A06. Give every theme action the same validated source

**Needs A03.** Touch [theme code](src/core/themes.rs), [preview state](src/app/preview_state.rs), [apply](src/app/mod.rs), [preview worker](src/preview.rs) and [errors](src/core/error.rs). Keep network work off the event loop when wiring A08–A10.

1. Build a reusable HTTP client with a package-version user agent, a finite connect timeout and a finite overall request timeout. Suggested starting values are 5 s and 15 s. Bound accepted response sizes while reading, including responses with no Content-Length. Pick documented limits after measuring representative catalogue and theme fixtures.
2. Parse and validate catalogue entries before constructing IDs. Require a single filename ending in `.omp.json`, strip only the final suffix, reject separators, traversal, empty stems, control characters and collisions. Construct a properly encoded URL from the trusted base. Revalidate old cached entries instead of trusting stored local or raw_url fields.
3. Implement a shared resolve operation. Check a custom source or local candidate first. For remote misses, require successful HTTP status and complete valid JSON. Reject empty bodies, HTML, non-object JSON and obvious API error envelopes. Check compatible prompt structures against real upstream fixtures before enforcing required fields. Do not discard unknown Oh My Posh options. Distinguish invalid theme, renderer unavailable, timeout and network errors.
4. Insert cache entries only after validation and atomic staging. Avoid duplicate writes from preview and apply of the same revision. If a pre-existing copy is invalid, preserve it when its origin is unclear, report the path, and fetch into a separate location. A transient failure cannot poison the next request. Keep known-good data usable offline.
5. Return validated immutable bytes, a digest and source information. Keep a usable local path for rendering. For apply, derive a durable snapshot path from the digest, independent of editable sources. Preflight the exact candidate with the available renderer in scratch space and check its status. Test a representative theme using relative assets. Preserve necessary resources or explicitly reject unresolved dependencies before making a broken standalone copy.
6. Pin the chosen bytes for review. If the source changes during review, invalidate the plan and offer a new diff. Materialize the durable snapshot only during commit. For edit, create a recoverable scratch copy and preserve valid user changes in a durable local copy, even before C01 adds the library UI. Never modify the active snapshot.

**Done when** resolver and preparation tests with temporary targets pass. The A09 integration check covers real UI confirmation. Mock tests cover 404 followed by success with two requests, 500, truncated payload, malformed success, oversized data, an old cached error page, valid offline hit, duplicate requests, unknown fields and missing renderer. Apply without prior preview works from a cold cache. Deleting the test cache leaves the applied theme usable. A failed preflight changes neither rc nor history.

<a id="a07"></a>

### A07. Keep a stable selection through navigation and filtering

**Needs A01, A03 and the ThemeId from A06.** Touch [theme state](src/app/theme_state.rs), [search state](src/app/search_state.rs), [search](src/search.rs), [normal input](src/input/normal.rs), [theme list](src/ui/components/theme_list.rs).

1. Keep an ID-to-theme lookup and a single ordered visible list. Derive it from the active view, catalogue and query when any input changes. Preserve fuzzy ranking when a query exists. In the unsearched Recent view preserve saved recency order. Avoid repeated list allocation during selected_theme calls and repeated name-to-index scans.
2. Centralize selection changes for arrows, j/k, g/G, paging, random, mouse, filters, refresh and search. Preserve the existing ID when possible. Otherwise select the nearest valid row, or none for zero results. On a fresh query select the best match. On first load prefer a known active ID if visible. Do not jump back to it on every refresh.
3. When the ID changes, clear old preview data immediately, reset horizontal scroll, invalidate old requests and schedule one preview. Skip re-render requests for movement clamped at an edge. When there is no selection, show the reason and disable preview, immersive, edit and apply.
4. Update recent history on a successful user preview, including a direct immersive visit. Ignore failed, cancelled, stale, resize and zoom-only results. Avoid unexpected reorder while navigating Recent by using a stable order for the open view and refreshing it on re-entry.
5. Route wheel events to the active modal or underlying list only as appropriate. Ignore key release events. Allow repeats for movement, never for confirm, apply, undo or revert. A background result must not replace the foreground dialog.

**Done when** action-sequence tests cover unstar-last, empty favourites, active search during refresh, filtered startup, theme removal, random with zero items, rapid filter changes and wheel events in every mode. Assert the visible selection invariant after each event.

<a id="a08"></a>

### A08. Unify startup and manual refresh

**Needs A06–A07.** Replace the separate [startup fetch](src/main.rs) and [manual refresh](src/app/mod.rs) with one catalogue operation. Update [search bar](src/ui/components/search_bar.rs) and [list](src/ui/components/theme_list.rs).

1. Load valid cached metadata and local entries first. Draw the list before the first network request finishes. If the index is corrupt, preserve the bad file and recover discoverable valid local themes. Mark remote-only entries as unavailable when offline.
2. Represent loading without data, refreshing existing data, ready, stale/offline and empty/error explicitly. Keep old rows selectable during refresh. Reserve a full spinner for a genuine first load with no usable data. Keep quit and help available.
3. Use a task returning a typed result and request ID. Distinguish pending, closed, cancelled, panicked and failed. Clear task ownership on every terminal outcome. Prevent duplicate refreshes. Never let a stale result dismiss an unrelated modal or reset the current query.
4. Retry transient transport failures and selected 5xx responses with bounded delays. Proposed maximum is three attempts, separated by 1 s and 2 s. Avoid retrying malformed responses and ordinary 4xx failures. Handle 429 and rate-limited 403 with retry information when supplied. Treat other 403s as permission errors. Show why and when retry is possible, with a usable `r` action after the restriction clears.
5. On success, atomically save the validated catalogue including manual refreshes, reapply the current view and query, and preserve the selected ID. Treat an unexpected empty catalogue as suspicious when a good one exists. Report a cache write error separately from a successful in-memory refresh.

**Done when** a mock server can hold a request open while cached rows appear and input works. Exercise cold offline start, corrupt index, 429, unrelated 403, exhausted retries, closed sender, retry after failure, late response during Apply and restart following manual refresh. No spinner remains after a terminal result.

<a id="a09"></a>

### A09. Bind review and commit to the same operation

**Needs A04–A08.** Update [app operations](src/app/mod.rs), [input routing](src/input/mod.rs), [overlay actions](src/input/overlay.rs) and [overlays](src/ui/overlays/mod.rs).

1. Route Enter in the browser and Ctrl+A in immersive through the same prepare action. Capture the selected theme ID, origin mode and an operation ID immediately. While preparing, show cancellable progress. Run resolve, renderer preflight, current rc read and diff creation outside the input handler. The prepare task can never commit a write.
2. For undo, soft revert and hard revert, prepare the same kind of immutable ChangePlan. Replace ad hoc strings and the hard_revert_preview list. Present actual target, shell, pinned theme, changed lines, backup or recovery behavior, and any manually matched lines. Explain first-file creation and undo-to-absence. No-change and unsupported operations provide a close action.
3. Make review details scrollable now. Pin operation, target summary, confirm and cancel controls. At 80×24 all changed lines must be reachable. If too small for meaningful review, disable confirmation and show a resize or cancel hint. B01 generalizes this to other dialogs.
4. A fresh Enter press on a ready plan is the only normal commit action. Ignore key repeats, releases and confirmation during preparation. Escape cancels and returns to the originating mode with its selection and input. Ignore late completions after cancellation. Wheel and navigation keys in review can only scroll the diff.
5. In dry run show the same diff with a clear simulation label and close without a commit. In live mode invalidate a changed target, source, or executable and require fresh review. Serialize commits, prevent repeated Enter and finish an in-flight filesystem commit before quitting. Show the resulting file path, actual outcome and recovery instructions.
6. On success refresh shell state and reconcile the applied indicator. Preserve user preferences on error. Move the executable lookup out of draw_confirm. Remove code paths that still call do_apply or a revert directly using the live selection.

**Done when** scripted input confirms A after a wheel event still applies A, cancellation during download writes no rc, a changed rc requires review, dry-run and live plans agree, duplicate Enter performs at most one edit, and hard revert deletes exactly the reviewed ranges. Test both browser and immersive entry.

<a id="a10"></a>

### A10. Cancel obsolete previews and keep input responsive

**Needs A06–A08.** Touch [preview worker](src/preview.rs), [preview state](src/app/preview_state.rs), [main loop](src/main.rs), the [preview pane](src/ui/components/preview_pane.rs) and [immersive screen](src/ui/screens/immersive_screen.rs).

1. Replace the 32-item FIFO and unlabelled shared output string with a latest-request mechanism such as a watch channel or one owned cancellable task. Return a request key and typed result. Keep catalogue, preview and explicit apply preparation lifetimes independent.
2. Replace the five-loop counter with a monotonic debounce deadline, initially about 150 ms. Navigation resets the deadline. Space, opening immersive and finishing a valid edit request an immediate preview. Cancel any pending pane timer on entering immersive.
3. Run the download and child process away from input and draw. When superseded, cancel obsolete I/O and terminate and reap the previous child. Preserve the five-second renderer deadline, clear inherited POSH_SESSION_ID and POSH_THEME, pass a validated path with separate argv and use the supported shell. Label a fallback preview shell when detection is unsupported.
4. Recompute layout before scheduling on resize. Pass actual inner columns once, accounting for borders and zoom exactly once. For immersive use its true history width. Distinguish full-screen and pane outputs. An outdated size, mode, theme or generation must never paint the new selection. Preserve typed immersive input on resize.
5. Inspect exit status and bounded stderr as well as stdout. Report missing executable, invalid theme, timeout and empty output distinctly. Parse ANSI once per accepted result. Keep styled spans rather than inferring errors from prompt text. A failed result clears loading but does not add a recent entry.
6. On exit cancel background work and release terminal control promptly. Explicitly handle a closed result channel and task failure. Exercise cancellation while the download is pending and while the child is running.

**Done when** a controlled slow HTTP response stays blocked while navigation and quit are processed. The test should prove input completes before the mock response is released. Reproduce A → B with A finishing late, pane → immersive → pane, a burst of resizes, timeout, nonzero exit and an error-looking valid prompt. Verify no leftover test process and no stale history entry.

<a id="a11"></a>

### A11. Restore the terminal reliably and protect edits

**Needs A06 and A10.** Touch [main.rs](src/main.rs), [edit_theme](src/app/preview_state.rs) and [UI drawing](src/ui/mod.rs). Extract a terminal session owner if helpful.

1. Track which setup operations succeeded. Restore mouse capture, alternate screen, cursor and raw mode on partial initialization failure, normal exit, event-loop error and unwinding panic. Attempt each restoration even if an earlier one fails. Chain a panic hook that restores the terminal before printing diagnostics. Make cleanup idempotent.
2. Propagate event-loop errors as nonzero process exits after cleanup. Keep debug and background task messages out of the alternate screen. Show recoverable problems in the UI with retry or dismissal. Completion generation, help and version must return before path creation, network calls or raw mode.
3. Before launching an editor, prepare the editable draft through A06, pause preview requests, suspend capture and restore ordinary terminal settings. Parse the configured editor into executable and arguments using platform-appropriate quoting. Append the draft path as a distinct argument. Preserve the existing EDITOR workflow and document how to use a waiting GUI editor.
4. Handle missing editor, nonzero exit, unchanged file, invalid JSON and interrupted edits. Retain invalid work for correction with a recoverable path. A valid edit updates a durable working copy and selects its revision. The applied snapshot changes only through Apply.
5. Re-enter the terminal and force a full redraw on every recoverable return. Recompute dimensions. Abort with a restored terminal if reinitialization fails. Resume the appropriate preview only after the draft is validated.

**Done when** fake-editor tests handle paths with spaces, arguments, failure and invalid content. Pseudo-terminal checks verify cursor, screen, mouse and raw-mode restoration after quit, partial setup, returned error, unwinding panic and editor return. Check nonzero exit on a real loop error.

<a id="a12"></a>

### A12. Put the patch behind reproducible release checks

**Needs A01–A11.** Touch [CI](.github/workflows/ci.yml), [release](.github/workflows/release.yml), [OpenCode](.github/workflows/opencode.yml), [Cargo.toml](Cargo.toml), [README](README.md), [documentation](DOCUMENTATION.md) and [changelog](CHANGELOG.md).

1. Share the formatting, locked build, all-target lint, isolated tests and installer fixture checks between pull requests, pushes to main and tag builds. Require successful checks before the release job. Keep credentials scoped to the job that publishes. Ensure cross-builds use the lockfile too.
2. Test the actual minimum supported Rust version with the locked dependency graph. The audited graph includes dependencies declaring 1.88. Start the investigation there and raise if needed. Set rust-version only after a clean build. Align the README badge, prerequisites, documentation and minimum-toolchain CI. Keep a separate stable CI job.
3. Verify tag, manifest version and changelog section agree. Ensure release notes extraction handles the last section and fails on missing notes. Assert the expected five binary names, nonempty files and a unique matching digest per binary. Check packaged `--version` on compatible runners. Test the Unix installer using the staged assets. Document cross-build-only coverage accurately.
4. Review the comment-triggered OpenCode job independently. Check its existing authorization model and intended maintainers. Make the invocation rule explicit for permitted actors and exact commands, keep permissions minimal and pin the action to a reviewed immutable revision. Test matching with fixture events without real credentials. Treat this as a workflow review, not an assertion that a prior unauthorized run occurred.
5. Update keys, supported shells, cache vs durable data, legacy recovery, dry run, editor behavior, limitations and troubleshooting. Correct stale diagrams, worker messages, test counts and claims of full mouse support. Add the MIT license file matching the existing declaration and attribution. Record user-visible changes under Unreleased.
6. Complete the release rehearsal in section 7. Review the staged changes for unexpected generated files and secrets. Keep tagging and publication separate from local implementation.

**Milestone A exit** A fresh installation works from staged release assets. Existing preferences and edited themes survive upgrade. All shell safety, display consistency, retry and cancellation tests pass. The published artifacts and documentation can be generated from the same revision.

## 4. Milestone B · 0.5.0 · usability and performance

<a id="b01"></a>

### B01. Adapt the layout to available terminal space

**Needs A09–A11.** Work in [shared dialog layout](src/ui/overlays/mod.rs), [main screen](src/ui/screens/main_screen.rs) and [components](src/ui/components/mod.rs).

1. Derive pane sizes from usable text columns. Give the theme name, selected row and prompt priority. At narrow widths allow a single-pane list with a preview toggle. Keep immersive available. Derive thresholds from actual content and test sizes.
2. Replace fixed-percentage popups with a shared layout containing a stable heading, a scrollable body and a pinned action row. Support arrows, PageUp/PageDown and wheel scrolling. Recalculate scroll bounds on resize and show position when content overflows.
3. Use terminal cell widths for clipping, horizontal scroll, cursor placement and wide prompts. Avoid splitting grapheme clusters. Clamp offsets to actual content. Ensure the scroll indicator does not overwrite prompt text. Make clear that zoom changes simulated columns.
4. Prioritize essential hints in the status bar. Move overflow into accessible Help. Show named empty states for no matches, no favourites, no recent themes, loading failure and unavailable offline files. Keep active and favourite indicators understandable without color. Provide text alternatives to decorative glyphs.
5. Add deterministic TestBackend coverage for 60×16, 80×24, 120×30 and a wide terminal. Add a smaller stress case where a safe compact message replaces inaccessible actions. Exercise long file paths, Unicode, multiline errors, large diffs, help scrolling and resize mid-dialog.

**Done when** users can reach every action and the complete diff at each supported size, and resize never panics, conceals confirmation controls or changes the selected ID.

<a id="b02"></a>

### B02. Make controls consistent across modes

**Needs B01.** Touch [input](src/input/mod.rs), [status bar](src/ui/components/status_bar.rs), [Help](src/ui/overlays/help.rs) and [immersive commands](src/app/immersive_state.rs).

1. Define actions, per-mode key mappings and display labels together. Preserve navigation, favourites, recent, random, zoom, refresh, help and editor shortcuts. Ensure Ctrl+U is distinct from u and U. Move the inaccurate immersive help correction into A if changing those strings there.
2. Use this proposed behavior. Enter in search accepts the highlighted result and returns to browsing. A separate Enter opens review. Escape cancels the current search and restores the previous query and selection. Arrows navigate without leaving search. Provide a discoverable way to clear an accepted filter.
3. In immersive mode Enter runs simulated commands, Ctrl+A opens review and Escape goes back. Keep the command list simulated. Protect typed text from normal-mode shortcuts. In a message, distinguish dismissal from actionable retry. Make quit work while loading.
4. Derive mouse hit regions from the same layout as drawing. Wheel navigates the list or scrolls the active content. A single click selects a visible row accounting for list offset. Avoid applying a theme on click. No click-through from dialogs. Preserve keyboard-only access.
5. Cover key press, repeat, release, modifiers, empty views, mouse borders, scrolled lists, overlays and return from immersive. Verify the advertised shortcuts agree with dispatch and examples.

**Done when** scripted keyboard-only and mouse-assisted flows both reach the same selected ID, and no key repeat, release or click confirms an edit accidentally.

<a id="b03"></a>

### B03. Make offline state, errors and theme provenance visible

**Needs A06, A08 and B01.**

1. Add a compact source/availability label for remote, cached, local, edited and installed versions. Do not imply every catalogue entry is downloaded. Distinguish a stale index from an unavailable file.
2. Add a local-only view that works with no network. Let the user explicitly cache one theme or favourites, show incremental progress and support cancellation. Use bounded concurrency and the shared resolver. Preserve completed entries when cancelled.
3. Display the last successful refresh, retry advice, and a useful error for renderer absence. Provide explicit refresh of upstream copies without overwriting drafts. Explain when the upstream revision differs from the applied snapshot.
4. Test a partial cache, corrupt entry, interrupted batch, network returning mid-session, rate-limited account, and offline restart after cache preparation.

**Done when** a user can identify what is usable offline, preview and apply it, and recover from a failed fetch without restarting.

<a id="b04"></a>

### B04. Expose recovery history

**Needs A05, A09 and B01.**

1. List committed operations for the active target with time, operation, previous theme when known and status. Distinguish legacy backups, pending recovery and consumed records.
2. Offer a read-only diff against the live target. Explain changes outside the managed block. Require a separate affirmative action before any historical restore. Reuse the A05 commit path so restoring history itself creates a recoverable change.
3. Keep per-target histories isolated. Disable restore for corrupt data, missing dependencies or mismatched identities. Show how to locate preserved backups. Make retention discoverable and keep cleanup away from current snapshots and pending records.
4. Test independent Bash and Zsh histories, stale records, restore after later edits, restoration to absence, cancellation and retention after more than ten changes.

**Done when** the user can inspect and recover an older theme without accepting silent loss of unrelated changes. The existing quick undo path remains available.

<a id="b05"></a>

### B05. Measure and reduce hot-path work

**Needs B01–B03.** Start with [main loop](src/main.rs), [search](src/search.rs), [theme list](src/ui/components/theme_list.rs), [preview pane](src/ui/components/preview_pane.rs) and [immersive screen](src/ui/screens/immersive_screen.rs).

1. Record a release-build baseline on the same machine with fixed local data and a deterministic renderer. Measure idle draw count and CPU, time from input to highlight, time to useful preview, spawned children, and memory after a long immersive session. Separate cold network, cached renderer and pure draw measurements.
2. Drive redraws by state changes and scheduled visual deadlines. Use elapsed time for cursor blink and spinner. Avoid a permanent 33 ms redraw while idle. Keep event and task completion latency bounded.
3. Reuse visible IDs, list offset, lookup maps and parsed ANSI. Render visible rows and history only. Bound scrollback by lines and bytes and retain the most recent prompt. Avoid cloning the full styled preview when no scrolling is requested.
4. Check the synchronous matcher loop under fast typing. If it visibly delays input, process matching incrementally and discard superseded queries. Keep simple synchronous matching if measurements justify it.
5. Compare identical runs for 150 and 2,000 themes, fast navigation, repeated resizing, 1,000 simulated commands and a stalled renderer. Report before/after data, including any tradeoff. Keep noisy timing thresholds out of ordinary CI. Use deterministic event ordering and resource-count checks there.

**Milestone B exit** idle work falls, selection feedback remains responsive under delayed I/O, rendered history stays bounded, and the full A regression suite plus layout/input tests passes.

## 5. Milestone C · 0.6.0 · local themes and discovery

Build on A's durable storage, B's layouts and the existing renderer. Introduce one complete workflow at a time. Keep browsing functional if a custom entry is damaged.

<a id="c01"></a>

### C01. Save and manage custom themes

**Needs A06, A11, B01 and B03.** Introduce a local library under core, a source-aware catalogue merge and a library view.

1. Define a versioned local record with generated ID, label, source ID and source digest when known, timestamps and a reference to the editable JSON. Separate metadata from Oh My Posh JSON. Make the library discoverable by scanning the data directory so a broken index is recoverable.
2. Adopt existing durable edits and explicitly offer to import older cached edits. For an upstream theme, Edit opens a draft and Save As proposes a unique human-readable name. For a local theme, support edit, duplicate and rename. Keep IDs stable across renames.
3. Validate changes before saving. Use atomic replacement and a recoverable last good revision. Retain invalid drafts with a way to resume editing. Show unsaved changes on cancel. A currently applied snapshot keeps working until the user reapplies.
4. Merge local entries into search, favourites, Recent and local-only browsing. Disambiguate identical upstream and local labels. Show explicit origin and changed status. Confirm deletion with details and allow recovery through a trash location. Preserve applied snapshots and history references.

**Done when** create → edit → rename → favourite → restart → offline apply works. Duplicate labels, malformed metadata, partial writes, a deleted source and cache cleanup preserve recoverable work.

<a id="c02"></a>

### C02. Import, export and reset

**Needs C01.**

1. Support explicit import of a local Oh My Posh JSON file. Read it within the same size and structure checks as A06. Keep the original untouched. Show a summary and a name before creating a copy. Defer running imported prompt content until the user chooses to preview or apply it.
2. On collision, offer a new name or explicit replacement with a diff. Never infer overwrite from the display name. Reject path traversal and unsupported input cleanly. Handle dependencies on external resources explicitly.
3. Export plain usable JSON without internal metadata. Show the destination, require confirmation for overwriting, and preserve the previous file on failure. Re-import the export in a test and compare semantic JSON plus unknown fields.
4. For an upstream-derived custom theme offer reset to its saved base or a newly fetched version, clearly distinguished. Preview the diff, preserve a recovery copy, and handle a missing upstream without discarding the user's version.

**Done when** offline round trips work, duplicate handling is predictable, aborted exports leave no truncated file and reset can be undone.

<a id="c03"></a>

### C03. Compare two actual prompts

**Needs C01, B01 and A10.**

1. Add a discoverable “Pin for comparison” action that captures an ID and content revision. Pin A, browse B and enter comparison. Show both names, origins and revisions. Keep which side is selected explicit.
2. Render both with equivalent shell, working directory, scenario and effective column count. Use equal-width panes on wide terminals and a same-width A/B toggle on narrow ones. Re-render both on width or scenario change. Reserve labels outside the prompt area.
3. Keep pending, result and cancellation state independent per side. Reuse rendering work when keys match. Discard late results after swapping, unpinning or exiting. If a pinned source changes, preserve its pinned revision or explicitly request re-pinning.
4. Let users swap, favourite, unpin or open Apply for the clearly selected side. Reuse A09 review and return to comparison on cancel. Never implicitly choose the other side on failure.

**Done when** different renderer delays, one missing theme, identical revisions, resize and switching focus cannot swap labels, outputs or confirmation targets. Snapshot both layouts.

<a id="c04"></a>

### C04. Add repeatable preview scenarios

**Needs C03.**

1. Keep the current directory as the default. Offer clean directory, clean Git repository, modified Git repository and a failed-command indicator where the installed renderer supports it. Distinguish the simulated context from live information.
2. Create scenarios in an owned temporary directory. Set the renderer's working directory per child. Keep Git operations confined to the fixture, with local test identity and no user hooks or network. Leave the user's repository, shell state and global configuration untouched.
3. Verify supported options against the installed Oh My Posh CLI before using them. If Git or a capability is missing, hide or disable only the affected scenario with a clear explanation. Do not fabricate a successful real render. Add the scenario ID to request identity and comparison state.
4. Reuse the same context for both themes. Cancel children before deleting their fixture. Validate prompt output with a deterministic fake renderer and perform a real renderer smoke test for at least one Git-aware theme.

**Done when** changing context refreshes both sides together, cleanup runs on exit and cancellation, and user repository status is identical before and after.

<a id="c05"></a>

### C05. Add color editing, metadata and filters

**Needs C01–C04.** Deliver metadata and color editing as separately reviewable changes.

1. Extract metadata locally from already validated themes. Start with origin, availability, segment kinds, line count where derivable and explicit palette colors. Show unknown values honestly. Cache derived data by digest and schema version. Never download the entire catalogue merely to populate filters.
2. Combine source, favourites, search and metadata according to clear intersection rules. Show active filters, result count, a clear-all action and whether metadata is incomplete. Retain selection by ID.
3. Add a color editor for literal supported palette values and explicit foreground/background fields in a draft. Display swatch, textual value and field path. Accept keyboard input, validate supported formats, show field-level undo/reset and debounce the preview. Preserve template expressions, references and unknown JSON fields.
4. Save through C01, show the focused diff, and make cancel lossless. Avoid reformatting the whole document where practical. For structures the editor cannot round-trip, offer the existing external editor. Never modify upstream originals or installed snapshots in place.

**Milestone C exit** a user can find two themes, compare them in the same context, customize one, export and re-import it, and install or revert it offline. Validate literal colors, references, Unicode labels, invalid values, rapid changes, cancellation and lossless preservation of unrelated fields.

## 6. Milestone D · diagnostics, CLI and 1.0 readiness

<a id="d01"></a>

### D01. Build a read-only doctor command

**Needs A03–A06 and A11.** Extend Clap parsing in [main.rs](src/main.rs). Keep plain invocation, --dry-run and --generate-completions backward compatible.

1. Dispatch `posh-tui doctor` before terminal initialization. Report app version, executable path and detected version, shell, resolved startup file, marker health, cache availability, data and recovery state. Distinguish missing capabilities from fatal requirements.
2. Make it useful offline and read-only by default. Bound subprocess probes, avoid dumping shell file contents or unrelated environment values and avoid claiming a font is installed when detection is inconclusive. Offer a visible glyph sample as a manual check.
3. Define a machine-readable JSON form with documented fields, stable check identifiers, severity and remediation. Keep human advice separate from JSON. Implement clear exit status for healthy, warnings and failures. Include a migration hint for legacy backups and invalid preferences.
4. Test absent renderer, unknown shell, malformed markers, inaccessible paths, no TTY, no network and JSON output. Compare the fixture filesystem before and after.

**Done when** a user can diagnose a failed apply without opening the TUI or modifying data.

<a id="d02"></a>

### D02. Expose the existing workflows through CLI commands

**Needs D01 and the A operation paths.** Reuse the core workflows. Introduce a library target only if it improves shared access or integration testing.

| Proposed command | Contract |
| --- | --- |
| `posh-tui list --offline --json` | Deterministic IDs, display names, provenance and local availability, no network |
| `posh-tui preview <id>` | Render the selected revision at the requested width and shell. Support plain text for pipes and explicit color control. |
| `posh-tui apply <id> --dry-run` | Print the same planned change and target as the TUI without persistent writes |
| `posh-tui apply <id> --yes` | Execute the validated plan with the same backup, conflict and error behavior |
| `posh-tui undo` and `posh-tui revert --soft` or `--hard` | Reuse the recovery planner. Require an explicit choice for destructive scope. |

1. Resolve exact ID or a unique name. Return candidates on ambiguity. Never auto-apply a fuzzy match. Use the same local/remote and validation policy as the TUI.
2. Interactive mutation commands show a diff and ask for confirmation. Without a TTY require explicit --yes for mutation or support dry run. --yes cannot bypass invalid data, a stale plan, or backup failure. Define incompatible flags and keep simulation dominant.
3. Put requested output on stdout and diagnostics on stderr. Document exit codes for success, invalid arguments, missing resources, conflicts and failed operations. Use the same conventions for doctor and JSON. Regenerate and test completions.
4. Spawn the compiled binary against temporary roots. Assert stable JSON, no ANSI in plain output, no alternate screen in command mode, unknown ID errors, offline failures, cancellation and parity with the TUI's planned bytes.

**Done when** a script can list, select, review, apply and undo entirely in fixtures. Invalid or ambiguous requests cannot mutate shell data.

<a id="d03"></a>

### D03. Verify supported platforms and accessibility

**Needs A12 and B.** Keep published target names stable. Mark each capability as built, tested or unavailable in the documentation.

1. Run Linux x86_64 tests with Bash, Zsh and Fish, including explicit config roots, no existing rc, a valid symlink, spaces, non-ASCII paths and CRLF fixtures. Run real macOS arm64 and x86_64 smoke checks where runners permit. Check platform-specific data roots and the stock shell tools used by install.sh.
2. Cross-build Linux ARM64 and test on a compatible runner or emulator. Test WSL separately for Linux shell paths. On native Windows verify build, list, help, completion generation, key press/release behavior, supported preview modes and a clear unavailable-action explanation where shell editing is unsupported.
3. Exercise keyboard-only navigation, low-color terminals, no Nerd Font, narrow windows, long error text and high display-width characters. Confirm every destructive choice identifies its target without relying on color. Check editor transitions in an actual terminal.
4. Add CI coverage for reliable automated cases. Record manual results by platform, architecture, shell version, renderer version and commit. Never infer runtime support from an uploaded binary alone.

**Done when** support claims match observed behavior, and unresolved platform gaps have an explicit fallback and owner-visible status.

<a id="d04"></a>

### D04. Rehearse upgrade, recovery and release

**Needs D01–D03 and the features selected for 1.0.**

1. Build a fixture representing an existing 0.4.2 user with a managed block, adjacent backup, old cache index, edited cached theme, favourites and recent entries. Run upgrade, offline start, new apply, undo, restart and recovery. Verify all original editable data remains available.
2. Freeze documented config migrations, CLI outputs and supported command names for the release candidate. Review dependency changes, package metadata, license, troubleshooting, screenshots and changelog against the built artifact.
3. Run section 7 on the exact candidate and rehearse replacement of a prior binary. Verify rollback instructions restore the prior binary and compatible data without blindly overwriting a user's newer shell edits.
4. Prepare release notes with migration behavior, supported targets, limitations and checksums. Record any missing evidence before deciding release readiness. Publish only under the user's release instructions.

**Done when** upgrade and rollback have both been exercised, verified artifacts match documented instructions and no known release blocker remains.

<a id="p01"></a>

### P01. Optional native PowerShell support

Treat this as a separate platform feature. It is independent of basic native Windows browsing and Bash inside WSL.

1. Detect the intended PowerShell host and version explicitly. Discover the appropriate current-user profile using a bounded no-profile invocation. Show the resolved target for confirmation. Distinguish Windows PowerShell and pwsh, including redirected profile paths.
2. Verify the renderer's supported initialization syntax for that host. Implement PowerShell-specific literal path quoting, markers, encoding, BOM and newline handling. Preserve existing profile settings and execution policy. Decline unsupported encodings safely.
3. Reuse A04–A05 for planning, history, conflicts and undo. Support an absent profile parent only on commit. Keep Windows replacement and file-lock failures recoverable.
4. Validate with disposable profile fixtures on native Windows for each advertised host. Test Unicode, apostrophes, spaces, missing profile, read-only profile, existing manual initialization and restart. Document supported hosts only after they pass.

**Done when** a disposable profile initializes the chosen theme, undo restores the original bytes or absence, and no host's real profile is touched in testing.

## 7. Verification and release rehearsal

### Suggested implementation batches

Use these as review boundaries for a long implementation. Each batch should compile, run its focused tests, and leave a clear integration point for the next one. Avoid switching production users to an incomplete persistence format.

| Batch | Deliverable | Review specifically |
| --- | --- | --- |
| A01–A03 | Isolated tests, standalone installer fix, path and config handling | No personal state used by tests, no preferences lost on read failure |
| A04–A05 | Pure change planner, protected writes and restart recovery | Before/after byte equality, stale inputs, no-op behavior, pending transaction states |
| A06–A08 | Validated sources, ID-based selection and one catalogue flow | Cache integrity, legacy edits, empty states, retry after channel closure |
| A09 | Production wiring for Apply, Undo and both reverts | All routes use the same plan. Remove old mutable-selection write routes. |
| A10–A11 | Responsive preview worker and terminal/editor lifecycle | Out-of-order events, process cleanup, error exits, no redraw-time I/O |
| A12 | Automated checks, upgrade notes and package rehearsal | Test the uploaded filenames and candidate build together |
| B, C, D and P | One reviewable change per numbered step, split by user journey where useful | Keep existing behavior covered as new capabilities are introduced |

### Reusable fixtures

Keep fixtures small and named by behavior. Prefer unit tests beside internal modules, process tests for CLI and terminal behavior, and scripts for installer contracts. The tests should work without live GitHub or the user's preferences.

| Fixture | Contents | Use |
| --- | --- | --- |
| Isolated app | TempDir owning config, cache, durable data, rc, history and an unrelated sentinel | Reject any unexpected writes. Instantiate a second App against the same roots to verify restart. |
| Catalogue | alpha, beta and gamma with distinct IDs and two visibly different minimal valid prompts | Rank, favourites, history order, stale results and display identity |
| Controlled HTTP | Local Wiremock endpoints for catalogue and raw bytes, request counters and a deliberately withheld response | Retry, cache-first use, cancellation, rate limits and cache poisoning |
| Renderer and editor doubles | Executables recording arguments, emitting known output, failing, hanging or modifying a draft | Shell quoting, input responsiveness, cleanup and error handling |
| Shell corpus | Absent, empty, LF, CRLF, no final newline, complete block, malformed block, comments, spaces, Unicode, symlinks and intervening edits | Byte-level round trips, conflict behavior and exact reviews |
| Terminal | Ratatui TestBackend for cells and a real pseudo-terminal for lifecycle and timing | Snapshot reachability, resize, mode routing, child cleanup and quit |

Use barriers or deterministic task completions for ordering. Keep illustrative timings separate from CI correctness. Use a temporary renderer path and controlled startup file paths. Never point mutation tests at a personal shell profile. If a platform cannot isolate its file paths, use a disposable test account or CI environment for that platform.

### Commands

Run from the correct clone. Until A01 is verified use the isolated test command there. Add focused module filters as you work. Run the complete set below at milestone boundaries. If a new direct dependency is necessary, update the lockfile deliberately and review its diff before using locked commands.

```bash
rtk proxy cargo fmt --all -- --check
rtk proxy cargo check --locked --all-targets
rtk proxy cargo clippy --locked --all-targets -- -D warnings
rtk proxy env INSTA_UPDATE=no cargo test --locked
rtk proxy cargo build --locked --release
rtk proxy bash -n install.sh
rtk proxy bash tests/installer.sh
rtk proxy ./target/release/posh-tui --version
rtk proxy ./target/release/posh-tui --help
rtk git diff --check
rtk git status --short
```

`tests/installer.sh` is the proposed file added in A02. Adjust that path if the repository adopts a different one. Use the actual target directory and executable suffix for the host. Run generated Bash completions through Bash syntax checking and check all supported generators for nonempty output. For UI changes, inspect each snapshot diff, including borders, labels, available commands and long-path behavior.

### Required user journeys

Run J01–J10 for A. Repeat the affected journeys as subsequent work changes those workflows. Add later journeys when the feature exists. Each test should fail for the original defect and assert the final state after recovery.

| ID | Exercise | Evidence of success |
| --- | --- | --- |
| J01 | Install from the packaged manifest. Repeat with a corrupted candidate. | Correct asset and version selected. Previous binary preserved on failure. |
| J02 | Start with no theme files. Confirm the first theme without preview. Restart. | Renderer receives the expected configuration. Installed file exists independently of cache. |
| J03 | Prepare A, scroll, deliver a catalogue update, then confirm. Repeat with a changed source. | Only reviewed A can commit. A changed source requires a fresh review. |
| J04 | Confirm a shell edit after an external change. Then try undo after a later unrelated edit. | Both conflicts are explicit. Unrelated bytes survive. |
| J05 | Apply and undo with an absent, empty and existing rc. Repeat with malformed markers. | Original existence and bytes restored. Ambiguous input leaves rc and backups untouched. |
| J06 | Compare hard-revert diff to committed output. Run all mutation actions in dry run. | Every removed line was visible. Dry run leaves persistent fixture state unchanged. |
| J07 | Return a 404 then valid JSON. Start offline with partial cache. Fail refresh and retry. | No bad cache entry. Cached items stay usable. Retry succeeds without restart. |
| J08 | Delay a download and a renderer. Navigate, filter, resize, switch context and quit. | Input remains usable. Only the current key paints. No child remains. |
| J09 | Run help, apply, revert and error views at the test dimensions. Enter and exit an editor. | All details reachable, actions clear, terminal fully restored. |
| J10 | Load old config and a hand-edited cache. Repeat with damaged preferences. | Edited data survives. Invalid preferences are preserved. Active indicator agrees with the actual managed block. |
| J11 · B | Cache favourites, go offline, navigate with keyboard and mouse, inspect history. | Visible selection and preview agree. Offline state and restoration scope are clear. |
| J12 · C | Import, compare, customize, export, reopen and apply. | Prompt identity, JSON fields, original files and previous installed snapshot survive. |
| J13 · D | Run doctor and non-interactive commands without a terminal. Rehearse upgrade and rollback. | Stable outputs, correct exit status, no unrequested writes and recoverable data. |

### Review checklist before handing off

- [ ] Inspect `git diff`, staged changes and new files. Include intended fixtures and any lockfile updates. Exclude generated binaries, local traces, personal data and unreviewed snapshot files.
- [ ] List which journeys ran and on which OS, shell and renderer. Distinguish real binaries from doubles. Link relevant CI results only when available.
- [ ] Check that a closed channel, timeout, cancelled operation, empty list and unsupported shell each have a visible way forward.
- [ ] Verify successful writes and simulated writes are distinguishable. Compare backup and rc bytes directly. Re-run with a second process or fresh app instance for persistence behavior.
- [ ] Update usage, shortcuts, migration notes and changelog where behavior changed. Keep open steps visible and explain any deviation from this plan.

## 8. Handoff between models

**Suggested starting instruction**

> Read IMPLEMENTATION_PLAN.md in the posh-tui clone. Implement milestone A in dependency order, starting with A01. Treat the source and current Git diff as authoritative. Preserve existing work. Use isolated fixtures for all writes. Run focused tests for each step and the milestone checks in section 7. Update the checklist and handoff record with evidence. If context runs low, record the next concrete action before continuing. Leave release publication and later milestones for separate instructions.

**Progress record** · B01 is implemented on `codex/b01-responsive-layout`, based on the merged Milestone A at `530c9ac`. The package version remains 0.4.3.

| Field | B01 handoff |
| --- | --- |
| Finished | Pane sizing and narrow-terminal preview toggle, shared scrollable dialogs, terminal-cell-aware preview and input, and accessible status and empty-state text. |
| Layout decisions | A list needs 20 text cells plus the selection marker and borders, and a preview needs 46 text cells plus borders. Below 72 columns, Tab switches between full-width panes. Below 32×8, a compact message replaces the dialog and confirmation is disabled. These dimensions fill in the thresholds left open in B01. |
| Dialog behavior | The action row is pinned, and the visible row range is on the bottom border. Long paths and diffs wrap at grapheme boundaries. The viewport clamps the scroll position after resize. The review still holds the original plan and theme identity. |
| Verification | Linux x86_64 stable Rust formatting, locked all-target checks, Clippy with warnings denied, all 35 Rust tests, and the release build passed. The locked all-target check passed with Rust 1.89. The updated 80×24 snapshot was reviewed. TestBackend also covers 32×8, 60×16, 120×30, 220×45, and undersized confirmation. |
| Journey evidence | All 10 Linux pseudo-terminal cases passed against the release build using a fake renderer and disposable homes. The added J09 case switches panes and enters immersive at 60×16, resizes an open review through an undersized terminal, then confirms the dry run with the shell file unchanged. Installer, workflow and CLI completion checks passed. |
| Plan deviations | No B01 acceptance criteria were deferred. The shared dialog uses terminal-cell wrapping and row counts directly so a review can reach rows beyond the widget's 16-bit scroll offset. |
| Next action | Start [B02](#b02) to unify key dispatch and mouse hit regions with the layout. |

### Milestone A handoff

| Field | Current handoff |
| --- | --- |
| Checkout | Branch `codex/milestone-a-v0.4.3` based on d883302. See the milestone commit for implementation, tests, release checks and documentation. |
| Finished | A01–A12. Installer verification, cache-first catalogue, validated sources, identified previews, reviewed shell changes, restart recovery, preserved preferences and working editor/terminal transitions. |
| Verification | On Linux x86_64, stable Rust 1.96 and minimum Rust 1.89 passed locked all-target checks. Stable formatting and all-target Clippy with warnings denied passed. All 28 Rust tests passed in parallel and serial runs. |
| Terminal verification | Nine pseudo-terminal cases exercised the release binary with temporary homes, local HTTP fixtures and a fake renderer. A separate smoke test used the installed Oh My Posh 29.19.1. A forced panic in a temporary harness using the production terminal module restored raw mode, alternate screen and cursor. Bash and Zsh ran the generated initialization command with literal-path argument fixtures. |
| Release rehearsal | The local Linux artifact passed version, help, all five completion generators, installer and checksum fixtures. Metadata verification used fixture payloads for the four other expected artifact names. The hosted matrix, macOS, ARM, Fish and native Windows runtime behavior remain unverified locally. |
| Next action | Review the 0.4.3 branch and run hosted checks. When authorized to take a later milestone, start with B01 or fill in the separately planned cross-platform verification. |

### Journey evidence

| Journeys | Evidence |
| --- | --- |
| J01 | Installer fixtures select all Unix asset names, reject malformed or mismatching verification data, preserve the existing install, and install the actual Linux candidate. |
| J02–J03 | Cold apply, generated init evaluated in disposable Bash, deleted download cache, restart/undo, scroll during review and changed theme source. |
| J04–J06 | Stale rc leaves external bytes intact. Recovery tests cover an external edit after apply, original absence versus empty files, a pending index, corruption and symlink retargeting. Terminal check compares reviewed hard revert to its result. Dry-run apply, undo and both reverts preserve the fixture tree. |
| J07–J08 | 404 and subsequent valid request, offline list and manual retry, delayed download quit, superseded child exit, and pane/immersive resize. |
| J09 | Scrollable dialog and Help, editor argument handling and terminal restoration. Forced partial setup, loop write error and panic cleanup were checked. |
| J10 | Invalid and future preferences left intact, unknown TOML keys preserved, cached legacy copy preserved, and active shell identity reconciled across a write or restart. |

### Implementation decisions and limits

- Rust 1.89 is required by the standard file lock API and was installed alongside the host toolchain for verification. Its locked tests passed without changing the default toolchain.
- A uses the upstream filename as the stable identity for its editable copy. Copy IDs, renames and a separate custom library remain in C. Existing cache data and adjacent legacy backups remain recoverable.
- Startup and refresh use one owned task, with no overlapping refreshes to sequence. Preview and review use separate owned tasks. Changes to the source, shell target or recovery history invalidate a stale confirmation.
- Hard revert refuses obvious multiline edits and syntax-checks the proposed shell file. Apply rejects known relative resources before relocating a theme. Shell recovery preserves ordinary mode bits and symlinks and rejects hard links or a change of owner/group. A coordinating lock cannot prevent writes by unrelated programs.
- The OpenCode workflow now requires owner invocation and pins the action definition. Its upstream composite action still chooses its CLI version. Host CI and credentials were not exercised during local rehearsal.
- The snapshot change was reviewed directly. Rust formatting is included in the milestone commit.
