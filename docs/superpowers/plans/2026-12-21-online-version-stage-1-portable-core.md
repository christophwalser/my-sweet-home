# Online Version, Stage 1 (Portable Core) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The core and the CLI work and are tested on Linux, and everything of the Windows app that a server needs too lives in a crate without Tauri (`msh-host`), with no visible change in the Windows app.

**Architecture:** Three small fixes make the core portable (folders, fonts, live connection). Then the logic of `app/src-tauri/src` moves into `crates/msh-host`: open homes, running commands and sending updates, recovery, resources, catalog, requests to a window. It reaches its windows only through the trait `Windows` ("send this event to this window"). The Tauri app keeps thin wrappers, the named pipe and the native windows. In stage 2 `msh-server` implements the same trait for browsers.

**Tech Stack:** Rust 2024 workspace, tokio (`sync`, `time`), Tauri 2.13 (only in `app/src-tauri`), usvg/fontdb through resvg 0.47, GitHub Actions, Docker (`rust:1.99-bookworm`) for local Linux runs.

**Spec:** `docs/superpowers/specs/2026-12-20-online-version-design.md`, sections 7.1, 7.3 (only the folder), 8 (stage 1) and 9.

## Findings this plan is based on (tried on 2026-12-21 with `origin/main` at `02c3177`)

- `cargo test --workspace --exclude msh-app` in `rust:1.99-bookworm`: 513 tests pass, **one fails**, `commands::online::feed::tests::addresses_are_resolved_against_the_feed` (it uses a `\\server\share` path). Clippy with `-D warnings` is clean.
- `msh` built there also runs in a bare `debian:bookworm-slim`.
- **Texts are missing in PNG and PDF exports on Linux, without any message**, also with fonts installed (DejaVu): `sans-serif` means "Arial" to the font library. No test notices.
- The catalog tests pass on Linux only because they set `APPDATA`; without it there is no library folder and no place for settings.

## Global Constraints

- Work on the branch `feat/portable-core`, made from `origin/main` (`02c3177` or later; the local `main` is behind it and lacks wall openings and doorsteps). Then cherry-pick only the commits of this design and its plans from the local `main` (`git log origin/main..main -- docs/superpowers`, without the terrain design). **Not** from `prototype/online-version`: nothing of the prototype (`msh-proto`, `app/src/proto`) comes along. No push, no pull request and no merge without the user's word.
- **No visible change in the Windows app.** Names and parameters of the Tauri commands, names of the events, their JSON and the folders on Windows stay exactly as they are. `app/src` (frontend) is not changed.
- "The Windows app must not get slower" (spec, section 9): `scripts/perf.ps1` before and after, see Task 8.
- The desktop app stays Windows only (D4). Linux means x86-64, core, CLI and `msh-host`; `msh-app` is not built there.
- `msh-host` has no dependency on Tauri. `unsafe` stays forbidden.
- Never commit library files (`.sh3f`, `.sh3t`) or files from `tests/corpus/private/`. The repository is public: no names or addresses of the user's network.
- Never stop a running `msh-app.exe` that this work did not start.
- Code, comments, docs and commits in English. Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Not in this stage: homes by name instead of by window, reconnecting, paths of the server, `msh-server`, the `platform` module of the frontend, MCP over HTTP (stages 2 and 5).

## Review Focus

1. The user's existing settings, own libraries and recovery copies are found again after the update: same files, byte for byte the same paths on Windows. (Task 2, Task 6)
2. An export on a machine without any font: a clear error, not a plan without texts. (Task 3)
3. On Linux two libraries `Chairs.sh3f` and `chairs.sh3f` are different files; hiding one does not hide the other. On Windows upper and lower case stay the same file. (Task 2)
4. A 3D window that is opened later, or closed while a command runs: the command still succeeds and the home window gets its update. (Task 5)
5. A window that never answers a request (photo, 3D image) or is closed meanwhile: the caller gets the same message as today, and the request does not stay in memory. (Task 7)

## File Structure

| File | Responsibility |
|---|---|
| `scripts/check-linux.ps1` | Lints and tests for Linux in Docker, on the PC |
| `.github/workflows/ci.yml` | New job `rust-linux` |
| `crates/msh-catalog/src/folders.rs` | The only place that knows folders of the operating system |
| `crates/msh-export/src/fonts.rs` | Fonts for PNG and PDF |
| `crates/msh-ipc/src/lib.rs` | Client: named pipe on Windows, clear answer elsewhere |
| `crates/msh-host/src/lib.rs` | `Host`, trait `Windows`, exports |
| `crates/msh-host/src/document.rs` | `ActiveDoc`, `HomeView`, `HomeUpdate`, `HomePatch` (from `state.rs`) |
| `crates/msh-host/src/execute.rs` | Running a command and sending what changed (from `state.rs`), timings of performance runs |
| `crates/msh-host/src/recovery.rs` | Autosave and recovery copies (from `autosave.rs`) |
| `crates/msh-host/src/resources.rs` | Models and textures by address (from `resources.rs`) |
| `crates/msh-host/src/catalog.rs` | Catalog for the interface, staged models (from `commands.rs`) |
| `crates/msh-host/src/requests.rs` | Requests a window answers: 3D image, photo, video, views from above, OBJ (from `pipe.rs`) |
| `crates/msh-host/src/live.rs` | Methods of the live connection (`dispatch` from `pipe.rs`) |
| `crates/msh-host/tests/common/mod.rs` | `TestWindows`: records events, windows can be opened and closed |
| `app/src-tauri/src/{lib,commands,pipe,windows}.rs` | What needs Tauri or Windows: start, wrappers, pipe, the trait for Tauri windows. `state.rs`, `autosave.rs`, `resources.rs` disappear |

---

### Task 1: Linux in the checks

**Files:**
- Modify: `crates/msh-core/src/commands/online/feed.rs` (test), `.github/workflows/ci.yml`, `deny.toml`
- Create: `scripts/check-linux.ps1`

**Interfaces:**
- Produces: `.\scripts\check-linux.ps1 [-Package <name>]`, exit code 0 when all is well. Later tasks call it.

- [ ] **Step 1: `scripts/check-linux.ps1`.** Runs in `rust:1.99-bookworm`, repository mounted read-only at `/src`, `CARGO_TARGET_DIR=/target`, volumes `msh-linux-target` and `msh-linux-cargo`. Commands: `rustup component add clippy`, `cargo clippy --locked --workspace --exclude msh-app --all-targets -- -D warnings`, `cargo test --locked --workspace --exclude msh-app --no-fail-fast`; with `-Package x` only `-p x`. Message if Docker does not run: `Docker is not running (start Docker Desktop).`
- [ ] **Step 2:** Run it. Expected: FAIL, exactly the one test named in the findings.
- [ ] **Step 3: Split the test.** Move the four lines about `share` into `file_shares_are_resolved` with `#[cfg(windows)]`, and add for all systems:

```rust
#[test]
fn local_feeds_resolve_next_to_the_feed() {
    let dir = std::env::temp_dir().join("msh-feed-resolve");
    let feed = Location::File(dir.join("catalog.json"));
    assert_eq!(
        resolve(&feed, "models/a.zip").unwrap(),
        Location::File(dir.join("models/a.zip"))
    );
    assert!(resolve(&feed, "../secret.txt").is_err());
}
```

- [ ] **Step 4:** Run `.\scripts\check-linux.ps1` and `cargo test -p msh-core --lib` on Windows. Expected: both pass.
- [ ] **Step 5: CI.** Job `rust-linux`, name `Rust on Linux (clippy, tests)`, `ubuntu-24.04`, 30 minutes, same pinned actions as `rust`, no frontend folder, the clippy and test commands of step 1. `deny.toml`: `targets = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]`; check with `cargo deny check licenses sources` if installed, else the CI does.
- [ ] **Step 6:** Commit: `Check the core on Linux as well`

### Task 2: Folders in one place

**Files:**
- Create: `crates/msh-catalog/src/folders.rs`
- Modify: `crates/msh-catalog/src/lib.rs` (`store_resources_dir`, `user_library_dir`, `is_user_library`, `find_libraries`), `crates/msh-catalog/src/user_library.rs` (`default_library_path`), `crates/msh-core/src/catalog_settings.rs`, `crates/msh-core/tests/common/mod.rs`, `crates/msh-core/tests/{library_edit,cmd_furniture,cmd_import,cmd_library}.rs`

**Interfaces:**
- Produces (`msh_catalog::folders`, used by Task 6):

```rust
/// Settings and recovery copies of My Sweet Home.
pub fn data_dir() -> Option<PathBuf>;
/// Folder with the user's `furniture` and `textures` libraries.
pub fn libraries_dir() -> Option<PathBuf>;
/// `catalog.json`
pub fn catalog_settings_file() -> Option<PathBuf>;
pub fn recovery_dir() -> Option<PathBuf>;
/// The path as a key for comparisons: lower case on Windows, unchanged elsewhere.
pub fn path_key(path: &Path) -> String;
```

| | Windows | Linux | `MSH_DATA_DIR` set (any system) |
|---|---|---|---|
| `data_dir` | `%APPDATA%\ch.mysweethome.app` | `$XDG_DATA_HOME/ch.mysweethome.app`, else `~/.local/share/ch.mysweethome.app` | its value |
| `libraries_dir` | `%APPDATA%\eTeks\Sweet Home 3D` | `~/.eteks/sweethome3d` | `<value>/libraries` |
| `catalog_settings_file` | `<data_dir>\catalog.json` | the same | `<value>/settings/catalog.json` |
| `recovery_dir` | `<data_dir>\recovery` | the same | `<value>/recovery` |

`MSH_CATALOG_SETTINGS` still comes before all of them. Empty variables count as not set. The last column is the data folder of section 7.3.

- [ ] **Step 1: Failing tests** in `folders.rs`. The rules are a pure function `resolve(os: Os, var: impl Fn(&str) -> Option<OsString>) -> Folders` (private, `enum Os { Windows, Unix }`), so both systems are tested everywhere: `windows_folders_are_those_of_earlier_versions`, `linux_folders_follow_xdg`, `linux_folders_without_xdg_are_below_home`, `the_data_folder_holds_everything`, `empty_variables_are_ignored`, `without_any_variable_there_are_no_folders`. Each asserts all four paths of its column. Plus:

```rust
#[test]
fn only_windows_ignores_case_in_paths() {
    let same = path_key(Path::new("Lib/Chairs.sh3f")) == path_key(Path::new("lib/chairs.sh3f"));
    assert_eq!(same, cfg!(windows));
}
```

- [ ] **Step 2:** `cargo test -p msh-catalog folders`. Expected: does not compile (`resolve` missing).
- [ ] **Step 3: Implement**, then replace every `var_os("APPDATA")` outside `folders.rs`. `store_resources_dir` returns `None` at once when not on Windows. `default_library_path` reports the missing folder as `libraries folder` instead of `%APPDATA%`. `same_path` and the keys of `library_categories` use `path_key`.
- [ ] **Step 4: Tests of the commands.** `isolated_catalog` sets `MSH_DATA_DIR` to the temporary folder and no longer `APPDATA`, `MSH_CATALOG_SETTINGS`; it keeps `ProgramFiles` and `MSH_CATALOG_DIR`. New helper `common::user_libraries(root: &Path) -> PathBuf` = `root/libraries`, used where tests build `eTeks/Sweet Home 3D` themselves. The test in `catalog_settings.rs` with `C:\Lib\A.sh3f` gets `#[cfg(windows)]` for its case part and a Linux part: hiding `/lib/Chairs.sh3f` does not hide `/lib/chairs.sh3f`.
- [ ] **Step 5:** `cargo test -p msh-catalog -p msh-core` and `.\scripts\check-linux.ps1`. Expected: pass. `git grep -n APPDATA -- '*.rs'` finds code only in `folders.rs` (comments elsewhere name `msh_catalog::folders`).
- [ ] **Step 6: Commit:** `Keep the folders of the operating system in one place`

### Task 3: Texts in exports on Linux

**Files:**
- Create: `crates/msh-export/src/fonts.rs`
- Modify: `crates/msh-export/src/lib.rs` (`svg_to_png`), `crates/msh-export/src/pages.rs` (`pdf_from_svg_pages`), `scripts/check-linux.ps1`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces (inside the crate): `pub(crate) fn svg_options(svgs: &[&str]) -> Result<usvg::Options<'static>, String>`

- [ ] **Step 1: Failing tests**

```rust
// fonts.rs
#[test]
fn the_first_installed_family_is_used() {
    assert_eq!(sans_serif(&["DejaVu Sans", "Liberation Sans"]), Some("Liberation Sans"));
    assert_eq!(sans_serif(&["Arial", "Liberation Sans"]), Some("Arial"));
    assert_eq!(sans_serif(&["Some Font"]), Some("Some Font"));
    assert_eq!(sans_serif(&[]), None);
}

#[test]
fn texts_without_any_font_are_an_error() {
    let e = options_with(fontdb::Database::new(), &["<svg><text>a</text></svg>"]).unwrap_err();
    assert_eq!(e, "no font is installed, so texts cannot be drawn (on Debian: apt install fonts-liberation)");
    assert!(options_with(fontdb::Database::new(), &["<svg/>"]).is_ok());
}

// lib.rs: the same SVG with and without its text gives different pictures
#[test]
fn texts_are_drawn_in_pictures() {
    let svg = |t: &str| format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="50" font-family="Segoe UI, Arial, sans-serif"><text x="10" y="30" font-size="20">{t}</text></svg>"#
    );
    assert_ne!(svg_to_png(&svg("Room"), 200).unwrap(), svg_to_png(&svg(""), 200).unwrap());
}
```

- [ ] **Step 2:** `.\scripts\check-linux.ps1 -Package msh-export`. Expected: does not compile; with only the third test added first, that one FAILS on Linux and passes on Windows (this is the bug).
- [ ] **Step 3: Implement.** `const SANS_SERIF: [&str; 4] = ["Arial", "Liberation Sans", "DejaVu Sans", "Noto Sans"]`; none of them installed: the first family there is. `svg_options` loads the system fonts, calls `set_sans_serif_family`, and returns the error only if a page contains `<text` and there is no font. No font is added to the repository: Liberation Sans has the widths of Arial, so exports of the server and the PC look the same, and Debian offers it as a package. **[call]**
- [ ] **Step 4:** `fonts-liberation` is installed in the CI job; `check-linux.ps1` stays without it (DejaVu), so both ways are tested. Run the script and `cargo test -p msh-export -p msh-core` on Windows. Expected: pass.
- [ ] **Step 5: Look at it.** Export a plan with a label as PNG and PDF in the container and open both: the text is there. On Windows the PNG of the same home is byte for byte the one from before.
- [ ] **Step 6: Commit:** `Draw texts in exports without Arial`

### Task 4: Live connection without a named pipe

**Files:**
- Modify: `crates/msh-ipc/src/lib.rs`

**Interfaces:**
- Produces: unchanged `Client`; new `ClientError::NotAvailable`. `PIPE_NAME` only with `#[cfg(windows)]`.

- [ ] **Step 1: Failing test** (`#[cfg(not(windows))]`): `Client::connect()` returns `NotAvailable`, whose text is `live control works only with the Windows app on the same computer`.
- [ ] **Step 2:** `.\scripts\check-linux.ps1 -Package msh-ipc`. Expected: does not compile.
- [ ] **Step 3: Implement.** The connection part of `connect` goes into `#[cfg(windows)] fn open() -> Result<File, ClientError>`, with a second `open` for other systems. No Unix socket: there is no app on Linux to talk to, and the server gets MCP over HTTP in stage 5. **[call]**
- [ ] **Step 4:** Both systems pass. `msh status` in the container prints the message and ends with an exit code other than 0.
- [ ] **Step 5: Commit:** `Say clearly that live control needs the Windows app`

### Task 5: `msh-host` with the open homes

**Files:**
- Create: `crates/msh-host/{Cargo.toml,src/lib.rs,src/document.rs,src/execute.rs,tests/common/mod.rs,tests/homes.rs}`, `app/src-tauri/src/windows.rs`
- Modify: `Cargo.toml` (workspace dependency), `app/src-tauri/Cargo.toml`, `app/src-tauri/src/{lib,commands,pipe,resources,autosave}.rs`
- Delete: `app/src-tauri/src/state.rs`

**Interfaces:**
- Produces:

```rust
/// The windows homes are shown in: windows of the desktop app, later browsers.
pub trait Windows: Send + Sync + 'static {
    fn is_open(&self, window: &str) -> bool;
    /// Sends an event with its payload as JSON to one window.
    fn send(&self, window: &str, event: &str, json: String) -> Result<(), String>;
    /// Sends an event to all windows.
    fn send_all(&self, event: &str, json: String) -> Result<(), String>;
}

pub struct Host { /* what AppState holds today, plus the windows */ }
impl Host {
    pub fn new(windows: impl Windows) -> Arc<Self>;
    /// Was `state::execute`; `None`: the home of the window focused last.
    pub fn execute(&self, window: Option<&str>, command: &str, params: Value) -> Result<Value, String>;
    /// Was `emit_home`: to the home window and its 3D window, if open.
    pub fn send_home<S: Serialize>(&self, home: &str, event: &str, payload: &S) -> Result<(), String>;
}
pub const HOME_CHANGED_EVENT: &str = "home-changed";
pub const CATALOG_CHANGED_EVENT: &str = "catalog-changed";
```

The other methods of `AppState` (`focused`, `set_focused`, `new_window_label`, `set_pending_open`, `take_pending_open`, `set_pending_recovery`, `take_pending_recovery`, `current`, `close_doc`, `install_doc`, `doc_content`, `libraries`, `reload_libraries`, `stage_model`, `staged_file`, `new_capture`, `finish_capture`), `home_label`, `VIEW3D_PREFIX`, `perf_on` and `take_perf` keep name and signature and move along. `LibraryStore` moves in this task already, because `Host` holds it.

- [ ] **Step 1: Measure the starting point**, before anything moves. Build the starting point of the branch as release, copy `msh-app.exe` to `target\perf\before\`. Three runs of `scripts/perf.ps1` with the reference home (`tests/corpus/private/reference-home.sh3d`) and three with the example home; keep the reports in `target\perf\before\`. The script gets a parameter `-Exe <path>` for that.
- [ ] **Step 2: Failing tests** in `tests/homes.rs` with `TestWindows` (`open(&str)`, `close(&str)`, `events() -> Vec<(String, String, Value)>`):
  - `the_first_change_sends_the_whole_home_and_later_ones_only_the_changes`: `home_new`, then two `wall_add`: first event has `home` and no `changes`; the next ones have `changes`, and `base` equals the `seq` before.
  - `the_events_keep_their_fields`: the sorted keys of both kinds of events equal the lists written in the test (taken from `HomeView` with the flattened `Derived`, and `HomePatch`, camelCase). The frontend depends on them.
  - `a_3d_window_gets_the_changes_only_while_it_is_open`: opened later and closed again; `execute` succeeds each time.
  - `a_failing_window_does_not_fail_the_command`: `send` returns `Err`; the wall is in the home afterwards.
  - `commands_without_a_window_go_to_the_home_focused_last`, also after focusing its 3D window.
  - `the_clipboard_is_shared_by_all_homes`: copy in `main`, paste in `home-2`.
  - `opening_another_home_gives_it_a_new_id`.
  - `reading_commands_send_nothing`.
  - `library_commands_tell_all_windows`: `library_create` leads to one `catalog-changed` for all.
- [ ] **Step 3:** `cargo test -p msh-host`. Expected: does not compile.
- [ ] **Step 4: Move the code**, not rewrite it. The payload is serialized **once** and sent as text (`send` gets a clone for the 3D window). The timings of a performance run take their size from this text, so the copy for measuring goes away.
- [ ] **Step 5: The app.** `windows.rs`: `TauriWindows` with a `OnceLock<AppHandle>`, set first thing in `setup`; `send` uses `emit_str_to`, `send_all` `emit_str`. `Arc<Host>` is still handed to `.manage(…)` when the app is built, not in `setup`: windows can send focus events before. Commands take `State<'_, Arc<Host>>`.
- [ ] **Step 6:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `.\scripts\check-linux.ps1`. Expected: pass.
- [ ] **Step 7: Try the app** (own debug build): open a home, move a wall, undo, open the 3D window, move a wall there, open a second home in a new window, copy and paste between them. Commit: `Move the open homes into a crate without Tauri`

### Task 6: Recovery, resources and catalog

**Files:**
- Create: `crates/msh-host/src/{recovery,resources,catalog}.rs`, `crates/msh-host/tests/{recovery,resources}.rs`
- Modify: `app/src-tauri/src/{lib,commands}.rs`
- Delete: `app/src-tauri/src/{autosave,resources}.rs`

**Interfaces:**
- Consumes: `Host`, `folders::recovery_dir`
- Produces:

```rust
impl Host {
    pub fn start_autosave(self: &Arc<Self>);
    pub fn set_autosave_interval(&self, seconds: u64);
    pub fn save_recovery_copies(&self);
    pub fn recovery_list(&self) -> Vec<RecoveryInfo>;
    pub fn recovery_open(&self, window: &str, key: &str) -> Result<HomeView, String>;
    pub fn recovery_discard(&self, key: &str) -> Result<(), String>;
    /// A path like `/doc/3/model.obj`, `/lib/0/…`, `/stage/5/…`, percent-encoded.
    pub fn resource(&self, path: &str) -> Option<Resource>;
    pub fn catalog(&self, lang: &str) -> CatalogDto;
    pub fn stage(&self, path: &Path) -> Result<StagedModel, String>;
}
pub struct Resource { pub data: Vec<u8>, pub content_type: &'static str, pub cache_control: &'static str }
```

- [ ] **Step 1: Failing tests**, with `MSH_DATA_DIR` in a child process like `isolated_catalog`:
  - recovery: `only_changed_homes_get_a_copy`, `a_copy_is_written_once_per_change`, `saving_and_closing_remove_the_copy`, `a_recovered_home_keeps_its_path_and_is_unsaved`, `copies_of_open_homes_are_not_offered`, `a_copy_of_an_earlier_version_is_found` (files as written today: `<key>.sh3d` and `<key>.json` with `key`, `name`, `path`, `savedAt`), `keys_with_a_path_are_refused` (`..\x`, `a/b`, empty: error, nothing deleted; a key consists of letters, digits and `-`).
  - resources: `names_with_spaces_and_umlauts_are_found`, `missing_entries_come_from_the_libraries`, `resources_of_a_home_are_not_cached` (`no-cache`, others `max-age=3600`), `unknown_addresses_give_nothing`.
  - catalog: `hidden_libraries_are_marked_and_chosen_categories_used`.
- [ ] **Step 2:** `cargo test -p msh-host`. Expected: does not compile.
- [ ] **Step 3: Move the code.** The check of the key is the only new rule; on the server the key will come from a browser. The interval becomes a field of `Host` instead of a `static`; `MSH_AUTOSAVE_SECONDS` stays.
- [ ] **Step 4:** Tests and lints on both systems. Expected: pass.
- [ ] **Step 5: Try the app** with `MSH_AUTOSAVE_SECONDS=5` and `MSH_DATA_DIR` set to a temporary folder: change a home, wait for the copy, end the process **that was started for this**, start again: the home is offered and opens with its original path. Import a model with its preview. Commit: `Move recovery, resources and the catalog into msh-host`

### Task 7: Requests to a window and the live connection

**Files:**
- Create: `crates/msh-host/src/{requests,live}.rs`, `crates/msh-host/tests/requests.rs`
- Modify: `app/src-tauri/src/{pipe,commands}.rs`

**Interfaces:**
- Consumes: `Host::send_home`, `new_capture`, `finish_capture`
- Produces:

```rust
impl Host {
    pub async fn capture_3d(&self, window: Option<&str>, mode: Option<String>) -> Result<Value, String>;
    pub async fn top_views(&self, window: Option<&str>) -> Result<Value, String>;
    pub async fn export_obj(&self, window: Option<&str>, path: Option<&str>, unit: Option<&str>) -> Result<Value, String>;
    pub async fn render_photo(&self, params: &Value) -> Result<Value, String>;
    pub async fn render_video(&self, params: &Value) -> Result<Value, String>;
    /// Answers a request of the CLI or the MCP server.
    pub async fn answer(self: &Arc<Self>, request: msh_ipc::Request) -> msh_ipc::Response;
}
```

- [ ] **Step 1: Failing tests** (`tokio::test(start_paused = true)`, tokio feature `test-util` as dev-dependency):
  - `a_3d_image_comes_from_the_window`: the event `capture-3d` carries `requestId` and `mode`; after `finish_capture` the result has `mime_type` and `image_base64`.
  - `without_a_home_requests_fail`: `no home is open in the app`.
  - `a_window_that_does_not_answer`: after 30 s `the app did not deliver the 3D image in time`, and `finish_capture` with that ID does nothing any more.
  - `views_from_above_are_asked_of_the_home_window_only`.
  - `a_video_needs_two_key_points`, `unknown_qualities_and_units_are_refused`: the messages of today.
  - `answer`: `status` with app and home; `execute` without `command` gives `missing "command"`; an unknown method gives `unknown method 'x'`; `export_plan` asks for the views from above only if `top_views` is missing and the icons are not from the catalog.
- [ ] **Step 2:** `cargo test -p msh-host requests`. Expected: does not compile.
- [ ] **Step 3: Move the code.** The five functions share one private `ask(home, event, payload, timeout, messages)`. New: a request that ran into its timeout is removed from the list (today it stays). `pipe.rs` keeps the pipe and the reading of lines and calls `answer`.
- [ ] **Step 4:** Tests and lints on both systems; `.\scripts\live-demo.ps1` against the own debug build, `.\scripts\mcp-smoke.ps1`. Expected: pass; the demo writes `plan.png` and `view3d.png` that show the house.
- [ ] **Step 5:** `app/src-tauri/src` contains no `msh_geometry` and no `zip` any more; remove dependencies that are no longer used. Commit: `Move requests to a window and the live connection into msh-host`

### Task 8: Proof and documents

**Files:**
- Modify: `docs/ARCHITECTURE.md` (D4, section 4, section 7, the paths of autosave), `docs/CROSS-PLATFORM.md` (status, sections 1.1 to 1.3 and 10), `CHANGELOG.md`, `CLAUDE.md` (commands), `docs/superpowers/specs/2026-12-20-online-version-design.md`

- [ ] **Step 1: `.\scripts\check.ps1`** completely, with the compatibility check. Expected: `All checks passed.` And `.\scripts\check-linux.ps1`.
- [ ] **Step 2: Speed.** Release build, the same six runs as in Task 5, alternating with the build from before so that both see the same state of the PC. Compare the median of the three runs for `Core`, `State`, `Send`, `Arrived`, `Shown` and `3D` of every step. Passed: no value is more than 10 % **and** more than 2 ms slower. Otherwise find the cause before going on. Give the user the numbers.
- [ ] **Step 3: The real app**, driven through its debug port, in an installed-like release build: open by argument, second start opens a new window, 3D window, photo, video of one second, plan as PDF, OBJ export, import of a model, library editor with undo, autosave and recovery, closing the last window ends the app.
- [ ] **Step 4: Existing data.** The release build without `MSH_DATA_DIR` shows the user's libraries, hidden libraries and chosen categories as the installed version does. Only look, change nothing.
- [ ] **Step 5: Documents.** D4: "The desktop app runs on **Windows 11** only (WebView2 is preinstalled); core, CLI and the coming server also on Linux (x86-64)". Changelog, `Unreleased`, "Added": "The command line tool can be built for Linux." "Fixed": "Exports to PNG and PDF use another font when neither Segoe UI nor Arial is installed, instead of leaving out all texts." `CLAUDE.md` gets the line for `check-linux.ps1`. The design notes the result of stage 1 with the numbers of step 2.
- [ ] **Step 6: Commit:** `Describe the portable core`. Then the final review of the whole branch, and the user decides about pushing and merging.

## Notes for stage 2

- Two commands at the same moment on one home can send their updates in the wrong order (today as well: the update is sent after the lock is released). The window notices and loads the whole home, which is cheap in the app and not over a VPN. Stage 2 sends the updates of a home through one queue.
- `Host` still keeps homes by the name of their window. Stage 2 gives a home its own name and lets several windows show it.
- `fonts-liberation` must be installed in the container.
