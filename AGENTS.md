# AGENTS.md

Guidance for AI coding agents working on MergeCraft, an open-source, cross-platform graphical Git client.
Author: Jürgen Könnemann. License: MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`, notices in `NOTICE`).

## Architecture

```
mergecraft-ui (egui 0.37, craft-ui) ──function calls──►  mergecraft-core  ──►  system `git` CLI (tokio subprocess, no shell)
```

- MergeCraft is one native binary, `mergecraft`. There is no server, web UI or sidecar.
- The core never uses libgit2 or gitoxide. It runs `git` and parses machine-readable output.
- During rebases git starts the `mergecraft` binary itself as its editor (`--mergecraft-editor`).
- The window runs the craft-ui runtime (craft-libs), as the other Craft apps do: it owns keyboard focus,
  Escape, F10, quitting and the interface scale, and draws the menu bar. MergeCraft's own views stay egui.

## Layout

| Path | What lives there |
| --- | --- |
| `crates/mergecraft-core/src/runner.rs` | `run()`, `run_unchecked()`, `git()`, `git_unchecked()`, `GitError`, `Options`, env (no prompts, editor mode), per-repo `repo_lock()`, `MIN_GIT` |
| `crates/mergecraft-core/src/parsers.rs` | Parsers (log, status v2, refs, diff, blame, conflict markers) and the partial patch builder |
| `crates/mergecraft-core/src/graph.rs` | Commit-graph lane layout |
| `crates/mergecraft-core/src/queries.rs` | Read-only queries |
| `crates/mergecraft-core/src/ops.rs` | Mutating operations (always holding `repo_lock`) |
| `crates/mergecraft-core/src/backups.rs` | Backups of discarded changes under `refs/mergecraft/discards/` (kept 30 days, at most 50), and putting them back |
| `crates/mergecraft-core/src/editor.rs` | Non-interactive editor mode, used for `GIT_EDITOR` / `GIT_SEQUENCE_EDITOR` |
| `crates/mergecraft-core/src/model.rs` | Data handed to callers |
| `crates/mergecraft-core/src/watcher.rs` | File-system change notifications for one repository |
| `crates/mergecraft-core/src/launch.rs` | Starting the user's editor and terminal: commands with `$REPO` / `$FILE`, split without a shell, found on git's `PATH` |
| `crates/mergecraft-core/src/store.rs`, `repos.rs`, `paths.rs` | Recent repositories and `config_dir()`; opening repositories; path handling |
| `crates/mergecraft-core/tests/ops.rs` | Operations against real git in throwaway repositories |
| `crates/mergecraft-core/examples/refresh_bench.rs` | Times a refresh (status, refs and log) and counts the git processes it starts |
| `crates/mergecraft-ui/src/updates.rs` | New releases (craft-update): Help › Check for updates…, the check at start, the update prompt and installing |
| `crates/mergecraft-ui/src/bench.rs` | The benchmark probe (`MERGECRAFT_BENCH`): launch marks, time to the first drawn history, scroll frame times |
| `crates/mergecraft-ui/src/app.rs` | `App`, `Message`, and `App::update`, where all state changes happen |
| `crates/mergecraft-ui/src/craft.rs` | The craft-ui runtime on the window: `install()`, the `FrameInput` of each frame (scale, light or dark, accent), the menu bar as commands and back to `Message`s |
| `crates/mergecraft-ui/src/control.rs` | The control server for scripts and tests (craft-automation), off unless `MERGECRAFT_CONTROL_PORT` is set; MergeCraft's methods |
| `docs/automation/control.py` | A Python client for the control server: start MergeCraft, authenticate, send requests or a steps file |
| `crates/mergecraft-ui/src/gui.rs`, `task.rs` | The eframe window: runs `Task`s on tokio, turns egui input into `Message`s, draws each frame; `Task` is the toolkit-free "work for the shell" type |
| `crates/mergecraft-ui/src/command.rs` | `Command`: every git operation the UI can start, as data (label, success text, how to run it) |
| `crates/mergecraft-ui/src/actions.rs` | `Action`: user-facing commands with their dialogs, and all context menus (`commit_menu_items()`) |
| `crates/mergecraft-ui/src/form.rs`, `menu.rs` | Modal forms; context menus and the menu bar as plain data (`MenuItem`) |
| `crates/mergecraft-ui/src/logic.rs` | UI decisions that need no toolkit, so they can be tested directly |
| `crates/mergecraft-ui/src/picture.rs`, `views/picture.rs` | Picture diffs: decoding both versions (`queries::file_versions`) off the UI thread; the old and new version with the divider |
| `crates/mergecraft-ui/src/theme.rs`, `views/widgets.rs`, `views/icon.rs` | Colours and egui styling; shared widgets; SVG icons |
| `crates/mergecraft-ui/src/views/` | Everything drawn on screen: `shell`, `sidebar`, `history`, `graph_cell`, `details`, `changes`, `diff`, `overlays`, `popups`, `dialog`, `widgets` |
| `crates/mergecraft-ui/src/environment.rs`, `instance.rs`, `settings.rs` | Env for git when not started from a terminal; single-window hand-over; `config.toml` (craft-settings, reads an old `settings.json` once) |
| `crates/mergecraft-ui/src/window.rs`, `appearance.rs` | Who draws the title bar, and the window's size and place in `window.json` (craft-window); the desktop's light or dark setting (craft-platform) |
| `crates/mergecraft-ui/src/i18n.rs`, `i18n/translations.tsv`, `build.rs` | Interface languages (craft-i18n): `tr()` and `trf()`; the table of English, German, French and Spanish; `build.rs` turns it into catalogs |
| `crates/mergecraft-ui/tests/flows.rs` | Drives the real UI against real repositories |
| `crates/mergecraft-core/tests/goldens/` | Recorded commit logs, read by the unit test in `graph.rs` |
| `crates/mergecraft-ui/assets/icon.png` | App icon used for the installers |
| `.github/workflows/rust.yml` | Lint and tests on Linux, macOS and Windows, for pull requests (not for pushes to `main`) |
| `.github/workflows/release.yml` | Installers (msi, dmg for both Mac chips, deb, AppImage), attached to a published release |
| `.github/workflows/release-retry.yml` | Runs the release's jobs again that GitHub cancelled for want of a machine (up to three times) |
| `.github/workflows/apt-repo.yml`, `packaging/apt/` | Signed apt repository on GitHub Pages, updated after each release; `packaging/deb/` finishes the `.deb` |
| `.github/dependabot.yml` | Keeps the pinned actions current |
| `docs/distribution.md` | Installers, the apt repository and its signing key |
| `release-notes/vX.Y.Z.md` | One file per release |

## Setup

Requirements: git 2.35+ and [rustup](https://rustup.rs/). `rust-toolchain.toml` pins the toolchain
(including rustfmt and clippy), and rustup installs it on first use.

## Run

```bash
cargo run -p mergecraft-ui -- [repo]               # debug build
cargo run --release -p mergecraft-ui -- [repo]     # release build
```

## Test and build (run before finishing a change)

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
```

Installers (only on their own OS; `--formats` is `deb,appimage`, `dmg` or `wix`):

```bash
cargo install cargo-packager --locked --version 0.11.8
cd crates/mergecraft-ui && cargo packager --release --formats deb,appimage   # into target/packages/
```

- Core tests use `Fixture` in `crates/mergecraft-core/tests/ops.rs`. Add a test for every new git
  operation, and run real git rather than mocking it.
- UI flows use the `Fixture` in `crates/mergecraft-ui/tests/flows.rs`, which sends `Message`s, runs the
  tasks to the end and checks the result with git itself. Add one for every new user-facing flow.
- Fixtures pin their git config (for example `core.autocrlf=false`), so tests don't depend on the machine.

## Conventions

**Core (`mergecraft-core`):**
- Run git through `runner::git()` / `git_unchecked()`, or `run()` / `run_unchecked()` when you need
  `Options` (`stdin`, `env`, `progress`). Never go through a shell. Put `--` before paths.
- Mutations go in `ops.rs` and hold `repo_lock(repo)` for their whole duration. Operations that can stop
  half-way (merge, rebase, cherry-pick, revert, pull, `am`) use `may_conflict()`, which reports the
  conflict in `OpResult` rather than as an error.
- Validate file paths with `safe_path()`, and refuse values git would read as an option with `check_ref()`.
- Errors are `core::Error`: `Git`, `Invalid` or `Validation`. The last two carry a message for the user.
- Long operations take a `Progress` callback.

**UI (`mergecraft-ui`):**
- All state changes happen in `App::update`. Views only read state and produce `Message`s.
- A new git operation is a `Command` variant with its label, success text and `run()` arm. Start it with
  `Message::Run`, which handles the busy state, toasts, progress and refresh.
- If it needs a dialog, add an `Action` in `actions.rs`. Forms are in `form.rs`; a confirmation is a form
  without fields. Forms, About, Settings and the large tools (rebase, conflict, reflog…) are drawn on craft-ui's
  `Dialog` shell (`views/dialog.rs`; `dialog::modal`, and `overlays::tool` for the large ones), as in the other Craft apps: a title row that moves the dialog and has a small close
  button, and the buttons in the footer. The shell's Escape is handed on to `App::key` as the key (an open egui dropdown closes first), and a
  body may run twice in a pass, so the messages of its last run are the ones kept (`Cx::rollback`).
  Menus are `MenuItem` lists with one level of submenus. Context menus are drawn with craft-ui's menus (`views/popups.rs`), the same rows as the menu bar; a danger entry is a red-tinted row.
- The menu bar is `App::bar_menus()`. Before each frame `craft.rs` lays it out (`App::bar`) and makes each
  entry a command of the runtime (`bar.<menu>.<entry>`, no key binding of its own); `views/shell.rs` draws it
  with craft-menu, and a choice comes back as a fired command that `craft.rs` turns into the entry's
  `Message`. MergeCraft's own keys stay in `App::key`: the rows show the entry's key as text. Give an entry its key with
  `.key(self.shortcut("id"))` and a tick or dot with `.marked(Mark::…)`. Keys belong to the commands
  of `logic::SHORTCUTS` (id, label, default chords); `App::shortcut_message` says what each runs, and
  the user's own keys are `settings.shortcuts` (edited in Settings › Keyboard shortcuts).
- File dialogs never block the window: push `Effect::Ask(Pick::…)`, the shell shows it (craft-dialogs)
  and answers with `Message::Picked(pick, path)`. Add the `Pick` variant and its dialog in `app.rs`.
- Interface text is written in English and goes through `crate::i18n::tr("…")`, or `trf("… {name} …",
  &[("name", value)])` for text with values in it; never build a sentence with `format!`. `MenuItem`,
  `Form`, `Field`, toasts, `Command` labels and the shared widgets (`btn`, `primary`, `placeholder`,
  `check`, field hints…) translate their text themselves. Every new string needs a line in
  `src/i18n/translations.tsv` with all four languages (tab-separated); a test fails for a `tr("…")`
  without one. Plurals are `logic::plural(count, "file")`, whose forms ("1 file", "{count} files") are
  lines of their own.
- Settings are sections of `settings::Settings` (one `[section]` each in `config.toml`). Every struct has
  `#[serde(default)]`, so files from older versions still load.
- Commit menus are built by `commit_menu_items()`. Branch, tag and remote menus reuse it so that commit
  actions (reset, cherry-pick…) are available everywhere.
- Put decisions that need no toolkit in `logic.rs`, with a unit test.
- Colours come from `theme.rs` and widgets from `views/widgets.rs`. Don't hard-code colours in a view.
  The OS only decides light or dark. The look follows the other Craft apps (HybridSliceCraft): neutral
  grey panels, sections as cards (`card_line`, `panel_2`), MergeCraft's blue as the accent.
- Icons: add SVG path data to `PATHS` in `views/icon.rs`.
- Don't block the UI thread: slow work runs in a `Task`.
- Views are immediate-mode egui: each frame `views::root` reads `&App` and returns the `Message`s the user's
  input caused. Text fields edit a copy of the text and send the new value as a `Message`. Scroll jumps are
  requested through the `scroll_to` cells, which the view consumes.

**CI (`.github/`):**
- Actions are pinned to a full commit with the version as a comment
  (`actions/checkout@<sha> # v7.0.1`), and every job starts with `step-security/harden-runner` in audit
  mode. Use the same pins as HybridSliceCraft; Dependabot moves them together.
- Release files are attached with `gh release upload`, not a third-party release action.

**All crates:**
- `unsafe_code` is denied in the workspace, and clippy warnings fail CI.
- Add dependencies to the crate's `Cargo.toml` and commit `Cargo.lock`. `eframe`, `egui` and `egui_extras`
  are pinned to exact versions.
- Shared libraries come from `storytold/craft-libs` (`craft-*` crates: atomic, automation, behavior, dialogs,
  host, i18n, keymap, menu, platform, quit, settings, theme, ui, update, window), all pinned to **one** commit. If you
  move one pin, move them all to the same commit, and keep the craft-libs commit of the other Craft apps in
  step where you can (HybridSliceCraft still pins an older one, from before craft-ui).
- craft-libs builds on storytold's egui and winit forks. The root `Cargo.toml` patches every egui crate
  and winit to them (`[patch.crates-io]`); the revisions must be the ones in the root `Cargo.toml` of
  craft-libs at the pinned commit, or two egui versions end up in one build. Move them with the pin.
  The `kurbo`, `linesweeper`, `simplecss` and `usvg` patches come from craft-libs itself (its repaired
  copies): keep them on the same commit as the craft pins.
- Files that belong to the user (settings, the recent list, a file in the working tree) are saved with
  craft-atomic (`store::write_private`, `craft_atomic::atomic_write`), so a failed save leaves the old file.

## Gotchas

- External diff and merge tools go through `git difftool` / `git mergetool --tool=<name>` (`ops::open_diff_tool`,
  `open_merge_tool`), so git supplies each tool's arguments. `queries::external_tools` lists what git can start; terminal
  tools are left out. They run as a plain `Task`, not a `Command`, so the window isn't busy while a tool is open. Tests
  set up a tool of their own with `difftool.fake.cmd` instead of needing one installed.
- `mergecraft_core::editor::run_if_requested()` must stay the first call in `main`. Keep it working when
  touching `runner::editor_command()` or `editor.rs`. The core's tests use `mergecraft-editor-stub` in its place.
- Set `MERGECRAFT_SHOT=<file.png>` to have the app save a picture of its window once the first repository has
  loaded, then quit (handy for looking at the UI without a screenshot tool). `MERGECRAFT_SHOT_HIDE=<start of a path>`
  blurs that part of the repository's path in the status bar; the screenshot script hides the folders above the checkout. The mouse is ignored meanwhile,
  so nothing is hovered in the picture. The README's screenshots are of the made-up repository
  `docs/screenshots/make-demo-repo.py` builds (`target/screenshots/aurora`), never of a real one.
- Take the README's screenshots with `python3 docs/screenshots/take-screenshots.py` (on a screen scaled to
  150 %, so they come out 1920 x 1200): it rebuilds Aurora for each picture and starts the app with the
  settings, theme and `MERGECRAFT_SHOT_OPEN` the picture needs. Rerun it when the UI changes before a
  release. A new README picture, or a change to what one shows, goes into its `SHOTS` list, so the next
  run takes it the same way.
- craft-window decides before the window opens who draws the title bar (`window::decide`); the app draws
  it in `views/frame.rs`. `MERGECRAFT_TITLEBAR=app|system` (or `CRAFT_TITLEBAR`) overrides the setting, and
  `MERGECRAFT_SYSTEM_FRAME=1` still asks for the system's frame.
- The window's size and place are saved in `window.json` a moment after they stop changing, and on exit.
  `window.rs` does that itself rather than the craft-ui runtime, which records a window only while egui
  knows where it is, so it would never save one on Wayland.
- The craft-ui runtime takes some keys before egui sees them (craft-libs `docs/craft-framework.md` 2.2):
  Escape reaches the app as the window's `Intent::Cancel` (`gui.rs` turns it into `Message::Key`) unless one
  of MergeCraft's own fields has the focus; Tab moves the focus; F10 and Alt go to the menu bar; Ctrl/⌘ + Q
  quits through the close path (`embed::logic`, which sends `Message::CloseRequested`). The zoom is the
  runtime's interface scale (`RootEnv::scale`), so set it through the settings, never with `set_zoom_factor`.
- The control server: `MERGECRAFT_CONTROL_PORT=0` (a free port; the address is printed on stderr),
  `MERGECRAFT_CONTROL_TOKEN=<64 hex>` or `MERGECRAFT_CONTROL_TOKEN_FILE`, and `MERGECRAFT_CONTROL_DIR` for the
  pictures `ui.screenshot {path}` saves (paths can't leave it). Besides craft-automation's input, find and
  screenshot methods it answers `app.state`, `app.open`, `ui.open` (what `MERGECRAFT_SHOT_OPEN` opens),
  `ui.set`, `ui.resize`, `ui.menu.list`, `ui.menu.invoke`, `rebase.actions` and `app.quit`. A new thing a
  script needs to open or read goes there. Launch it with `MERGECRAFT_CONFIG_DIR` set, as tests do.
- `MERGECRAFT_SHOT_OPEN=settings` (and `menu`, `pull`, `changes`, `split`, `rebase`, `delete`, `checkout`,
  `discards`, `clone`, `lfs`, `about`, `palette`, `branch-menu`, `discard-hunk` and `diff-menu` (after `changes`), `conflict:<path>` (the resolver on that file), `update` (the prompt for a made-up release), or `settings:git` and the other settings pages) opens that
  before the picture is taken. A list such as `changes,discard-hunk` opens one after the other, 20 frames apart. With `rebase`, `MERGECRAFT_SHOT_REBASE_BASE=<sha>` rebases onto that commit and
  `MERGECRAFT_SHOT_REBASE_ACTIONS=pick,reword,squash,…` sets each step's action. Set `language = "de"` under `[general]` in the test folder's `config.toml`
  to look at a translated window.
- Updates come from craft-update (`updates.rs`), which reads the newest GitHub release and picks this system's
  file by its name, so `release.yml` names them `mergecraft-<version>-<os>-<arch>.<ext>` (`windows-x64`,
  `macos-aarch64`, `macos-x86_64`, `linux-x86_64`); a test in `updates.rs` checks that each system finds its file.
  Downloads are checked against the SHA-256 GitHub publishes. A dmg or AppImage copy installs the update and
  restarts, and so does a `.deb` (through `pkexec apt-get`); the Windows msi (not code-signed) gets the download
  page instead. The Debian package is `mergecraft` (`package-name`); up to 0.9.5 it was `merge-craft`, which the
  apt repository keeps as a transitional package (`packaging/deb/take-over.sh`, `packaging/apt/transitional.sh`). The check at start
  never runs in a debug build, a picture, a benchmark or a controlled run; `MERGECRAFT_PRETEND_VERSION=0.9.0` makes
  a copy believe it is that version, to try a check against the real releases. Its dialogs draw on a craft-ui
  `DialogHost` of their own and take their words from the window's craft-ui `Host` (`craft.rs`), which reads
  MergeCraft's catalogs: their English texts need lines in `translations.tsv` like any other.
- The test `Screen` in `flows.rs` installs the craft-ui runtime (`mergecraft_ui::install_runtime`) and moves its
  clock on with each frame: a submenu opens only once the pointer rests on its row (`Screen::rest`).
- Tests run side by side in one process, and the interface language is global: don't switch it to another
  language in a test (look up with `I18N.t(lang, …)` instead, as `i18n.rs` does).
- Set `MERGECRAFT_CONFIG_DIR=<dir>` when launching the app in tests. Otherwise it touches the user's real
  settings and recent repositories, and it may hand over to a running MergeCraft through
  `instance.port` and exit immediately.
- Settings are written on a thread of their own (`settings::Saver`). A test that reads `config.toml`
  right after a change calls `app.flush_settings()` first; closing the window waits for the write.
- Starting a process is slow on Windows, so a refresh asks git as little as it can: the repository's
  folders are cached (`queries::dirs`), `refs()` skips queries that can't find anything, and at most
  `MAX_JOBS` quick git calls run at once (`MERGECRAFT_GIT_JOBS=<n>` changes it). Calls with progress or
  marked `Options::slow()` (external tools, `--tool-help`) don't count. `a_refresh_starts_few_git_processes`
  guards the number of processes. `MERGECRAFT_TRACE=1` (or a file path) logs every git call with its time.
- `MERGECRAFT_BENCH=<file>` turns on a benchmark probe (`bench.rs`): it appends `mark <step> <unix ms> cpu=<ticks>`
  lines during the launch and `ready <unix ms>` on the first frame that draws the history, so a runner that noted when
  it started the app gets the launch time. `MERGECRAFT_BENCH_SCROLL=<frames>` then scrolls the history with one wheel
  event a frame, vsync off, and writes `scroll frames=… mean=… p50=… p95=… max=…` (CPU ms per frame), `ui mean=… p95=…`
  and `interval mean=…` between `mark scroll-start` and `mark scroll-end`. The app stays open for the runner to measure
  its memory and close it. Launch it with `MERGECRAFT_CONFIG_DIR` set, and compare builds on one machine and repository.
  On Wayland the compositor still paces OpenGL frames, so compare CPU per frame rather than the interval.
- On Windows git runs the real `mingw64\bin\git.exe` with the environment the launcher would set up
  (`runner::resolve`), and the window draws with wgpu; `MERGECRAFT_RENDERER=glow` asks for OpenGL instead.
- The watcher reports what changed (`git`, `index`, `worktree`) and leaves out ignored files. Only a `git`
  change reads the refs again, and the history is reloaded only when the refs fingerprint changed.
- Packaged builds rewrite the environment for git in `environment.rs`: AppImage library variables are
  removed, and `PATH` comes from the login shell. A bug that only shows up in an installer may be here.
- `cargo packager` builds the release binary through `before-packaging-command` in
  `crates/mergecraft-ui/Cargo.toml`. A `.deb` without the icon file still builds without a warning, but the
  AppImage fails with `AppImageSquareIcon`.
- Installers can only be built on their own OS; use the GitHub workflow for macOS and Windows.

## Git, branches, releases

- Work on a branch, never on `main`; changes land through pull requests on GitHub
  (`Jorgen-VikingGod/MergeCraft`). Branch names: `feature/...`, `fix/...`, `docs/...`, `release/X.Y.Z`.
- Commit subject: what changed, in a plain sentence (`Add git worktree support`, `Publish a signed apt
  repository on GitHub Pages`). The body explains why. Write `Closes #N` when it fixes an issue.
- Don't touch the apt signing setup or the secrets named in `docs/distribution.md` unless asked.

## Making a release

A release is version `X.Y.Z`. The tag is `vX.Y.Z`, and the GitHub release is named `MergeCraft X.Y.Z`.

1. **Branch** `release/X.Y.Z` from an up-to-date `main`.
2. **Write the release notes** as `release-notes/vX.Y.Z.md`, in the form of the latest one: an opening
   line `**MergeCraft X.Y.Z** ...` summing up the release, then `## Added` / `## Changed` / `## Fixed`
   lists with short bold lead-ins, then `## Downloads`. Collect the content from
   `git log vPREVIOUS..main` and leave out internal changes the user never sees.
3. **Bump the version** in one commit named `Release X.Y.Z`: `version` in `[workspace.package]` of the
   root `Cargo.toml`, `Cargo.lock` (run `cargo build` so it follows), the feature list in `README.md`
   if the release adds a feature, and the new release notes.
4. **Check it:** the three commands under "Test and build" pass.
5. **Push** the branch and open a pull request named `Release X.Y.Z` into `main`.
6. **After the merge, tag the merge commit** on `main` and push the tag:

       git checkout main && git pull
       git tag vX.Y.Z
       git push origin vX.Y.Z

7. **Publish the GitHub release** from that tag:

       gh release create vX.Y.Z --title "MergeCraft X.Y.Z" --notes-file release-notes/vX.Y.Z.md

   This starts `release.yml` (installers) and then `apt-repo.yml`. A macOS job GitHub cancels because no
   machine took it is started again by `release-retry.yml`. Check that both runs finish and that
   the files are attached to the release.

Pushing, tagging and publishing are visible to everyone and start the release builds. Do steps 5 to 7
only when the maintainer has asked for the release, and confirm before each one.

## Not yet proven

The installers aren't code-signed. Don't claim that a change "works on Windows/macOS" unless it was
checked there: CI runs the tests on all three, which is not the same as using the app.

## Project rules

- MergeCraft is an independent, original project. Do not mention, copy or imitate other Git clients
  (names, branding, assets, or wording) anywhere in code, docs or metadata.
- Author and copyright holder: Jürgen Könnemann.
- Never commit build outputs (`target/`).
