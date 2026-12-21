# Online version, stage 2: server and editor – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A server program on Linux that shows the list of homes and the full editor in a laptop browser: open, edit, save, upload, download, catalog, reconnecting, recovery, installable as a web app.

**Architecture:** `msh-server` puts HTTP and a WebSocket around `msh-host`. A document belongs to a home (key `home:<name>`); the `Windows` implementation of the server passes its events on to all browsers that have the home open. The frontend gets one `platform` module with a Tauri and a web implementation, chosen at the start; the web one speaks JSON over the WebSocket and loads whole homes, resources and the catalog over HTTP.

**Tech Stack:** Rust 2024, axum 0.8 (`ws`), tower-http (`fs`, `compression-gzip`), tokio, sha2; React, zustand, Vite; Docker for the Linux build; systemd and OpenSSH on Debian.

**Spec:** `docs/superpowers/specs/2026-12-20-online-version-design.md`, sections 6.1, 6.2, 6.4, 7, 9. Learned solutions: branch `prototype/online-version` (`crates/msh-proto`, `app/src/proto`, `deploy/prototype`), read with `git show`, never merged.

## Global Constraints

- Chat German; code, comments, docs, commits, UI texts in code English. UI texts through `t()`, German in `app/src/i18n/de.json`; `node scripts/i18n-check.mjs` passes.
- Every user-facing action on a home is a command of `msh-core`. Managing files of homes (list, upload, rename, …) belongs to the server, as `new_window` and dialogs belong to the desktop app.
- The Windows app looks and works as before: same events, same fields, same file formats.
- The browser never sends or receives a path of the server's file system.
- The repository is public: no homes, certificates, keys, names or addresses of the user's network. Never commit `.sh3f`, `.sh3t` or files from `tests/corpus/private/`.
- No push, pull request, merge, SSH key or access to the user's server without the user's word.
- Not part of this stage (stage 3 to 5): viewer for phones, imports, library editor, exports, printing, photos, videos, separate 3D window, MCP. The web editor does not offer them.
- Times: recovery copy after 60 s and when the last browser leaves; a home without browser leaves the memory after 30 minutes; files in `tmp/` are deleted after a day.

## Review Focus

1. Names of homes with umlauts, spaces, `#`, `%`, `&` and dots: address, download name, rename and reload must work (Tasks 3, 5, 7).
2. Commands of two browsers at the same moment: both receive all changes in the same order (Tasks 2, 5).
3. The server restarts while a tab is open and has unsaved changes: the tab comes back by itself with the unsaved state (Tasks 4, 5, 7).
4. A full disk or an unreadable upload: the home on the disk stays as it was and the user is told (Tasks 2, 3).
5. Renaming, replacing, deleting and "Save as" while another browser has the home open (Tasks 4, 9, 10).

## Files

| File | Responsibility |
|---|---|
| `crates/msh-core/src/paths.rs` | Types of path parameters, visible in the schema |
| `crates/msh-core/src/access.rs` | Who may run which command over the network |
| `crates/msh-host/src/addresses.rs` | Keys of resources that change with their content |
| `crates/msh-server/src/folders.rs` | Data folder: homes, names, backup copies, uploads |
| `crates/msh-server/src/hub.rs` | Browsers, homes they have open, commands, eviction |
| `crates/msh-server/src/web.rs` | Routes, WebSocket, checks of `Host`, `Origin` and client |
| `crates/msh-server/src/main.rs` | Arguments, start, stop |
| `app/src/platform/{types,index,tauri,web}.ts` | What differs between the desktop app and the browser |
| `app/src/web/connection.ts` | WebSocket: calls, events, reconnecting (no browser API, tested) |
| `app/src/web/homes.ts` | HTTP functions of the server for homes |
| `app/src/web/homeActions.ts` | Questions and actions shared by start page and editor |
| `app/src/web/StartPage.tsx`, `start.css` | List of homes |
| `app/src/viewFollow.ts` | Which changes of the stored cameras move this window |
| `app/public/{manifest.webmanifest,sw.js,offline.html,icon-*.png}` | Web app |
| `deploy/server/*`, `scripts/{build,deploy}-server.ps1` | Package, installation, update |

---

### Task 1: Path types and access marks in the core

**Files:** Create `crates/msh-core/src/{paths,access}.rs`, `crates/msh-core/tests/remote.rs`. Modify `crates/msh-core/src/{lib,registry}.rs`, `src/commands/{home,import,library,library_edit,export,background}.rs`.

**Interfaces – Produces:**
- `msh_core::paths::{LibraryPath, InputPath, OutputPath}`: newtypes of `PathBuf`, `Deref<Target = Path>`, `From<X> for PathBuf`; schema inline `{"type":"string","x-msh-path":"library"|"input"|"output"}`.
- `msh_core::access::{Access, of}`: `enum Access { Desktop, Editor, Viewer }` (ordered), `fn of(command: &str) -> Option<Access>`; `CommandSpec::access: Access` (`Desktop` if not listed).
- `CommandSpec::path_params(&self) -> Vec<&str>`: names of the parameters with `x-msh-path`.

- [ ] **Step 1: Failing tests** in `tests/remote.rs`:
  - `every_command_has_an_access_mark`: `of(name).is_some()` for all of `Registry::standard()`; the message names the missing ones.
  - `viewers_only_read`: every `Viewer` command has `!modifies` and is none of `home_*` except `home_describe`, `edit_*`, `library_*`, `catalog_set_category`.
  - `commands_that_replace_the_document_or_need_other_files_stay_on_the_desktop`: `home_new`, `home_open`, `furniture_import`, `texture_import`, `library_*`, `online_*`, `export_*` are `Desktop`.
  - `no_command_takes_a_plain_path`: all `*.rs` below `src/commands` are read; a line in a struct with `JsonSchema` that contains `PathBuf` fails; and each parameter whose name is `path`, `from`+`to` of `library_copy_items`, `library`, `model_path` or ends in `_path` is in `path_params()`.
  - `path_types_accept_and_keep_the_text`: `library_items` with a missing path still answers with the message it gave before.
- [ ] **Step 2:** `cargo test -p msh-core --test remote` → fails to compile (`access` missing).
- [ ] **Step 3: Implement.** Marks in one `match` in `access.rs`, grouped with a comment per group. `Viewer`: `home_describe`, `camera_get`, `viewpoint_list`, `guide_list`, `sun_get`, `render_settings_get`, `camera_path_get`. `Editor`: `home_save`, `home_set`, `compass_update`, everything that changes the home, `edit_*`, `catalog_search`, `stair_calc`, `room_walls`, `dimension_chain_calc`, `location_*`, `view_plan_image`, `background_image_set`.
- [ ] **Step 4:** `cargo test -p msh-core` and `cargo test -p msh-cli` pass; `msh commands` differs only by `x-msh-path`.
- [ ] **Step 5: Commit** "Mark path parameters and who may run commands over the network".

### Task 2: Homes that belong to no window in `msh-host`

**Files:** Modify `crates/msh-host/src/{lib,document,execute,recovery,resources,catalog}.rs`, `crates/msh-catalog/src/folders.rs`. Create `crates/msh-host/src/addresses.rs`, `crates/msh-host/tests/shared.rs`. Test also `tests/{recovery,resources}.rs`.

**Interfaces – Produces** (on `Host`, `home` is the key of a document):
- `execute_as(&self, home: &str, by: Option<&str>, name: &str, params: Value) -> Result<Value, String>`: like `execute`, but fails with `"the home is not open"` instead of creating one; the update carries `by`.
- `is_open(&self, home) -> bool`; `is_modified(&self, home) -> bool`; `state(&self, home) -> Option<(u32, u64)>` (id, seq).
- `open_file(&self, home, path: &Path, shown: &str) -> Result<(), String>`: continues with the newest recovery copy whose path is `path`, else reads the file. Reads outside the lock.
- `reopen_file(&self, home, path, shown) -> Result<(), String>`: the saved state; removes recovery copies of `path`; sends the whole home.
- `move_doc(&self, from, to, path: &Path, shown: &str)`: new key and path, sends the change.
- `unload(&self, home)`: writes the recovery copy if unsaved, then forgets the home; the copy stays. `close_doc` keeps its meaning.
- `unsaved_paths(&self) -> HashSet<PathBuf>`: open and modified, or with a recovery copy.
- `recovery_moved(&self, from: &Path, to: &Path)`, `recovery_removed(&self, path: &Path)`, `recovery_file(&self, path: &Path) -> Option<PathBuf>`.
- `HomeView`/`HomePatch`: `by: Option<String>` and `resources: Option<BTreeMap<String, String>>`, both left out when `None`; `resources` only for homes opened with `open_file`, in a patch only when it changed. `path` is `shown` for these homes.
- `LibraryDto.version: Option<String>`; `Host::resource` accepts `/doc/h<hash>/…` and `/lib/{index}-{version}/…`; `Host::content_addressed(path) -> bool`.
- `Host::new_shared(windows)`: turns on addresses by content; `Host::new` leaves them out.
- `msh_catalog::folders::set_data_dir(PathBuf)`: same as `MSH_DATA_DIR`, first call wins.

- [ ] **Step 1: Failing tests**
  - `shared.rs`: `a_command_for_a_home_that_is_not_open_fails` (and creates none); `an_update_names_who_ran_the_command`; `the_desktop_app_gets_no_new_fields` (existing field test stays green); `updates_of_simultaneous_commands_arrive_in_order` (8 threads × 25 `edit_move` through a `Windows` that sleeps a random 0–2 ms; `seq` of the events strictly rising); `a_shared_home_shows_its_name_not_its_path` (no `shown` home's JSON contains the data folder); `a_moved_home_keeps_its_undo_history`; `an_unloaded_home_continues_with_its_unsaved_changes`; `reopening_returns_to_the_saved_state`.
  - `recovery.rs`: `a_failed_copy_is_tried_again` (recovery folder is a file at first); `saving_removes_a_copy_that_is_being_written` (a second thread runs `save_recovery_copies` in a loop while the home is changed and saved 50 times; after the last save no copy exists); `recovery_files_follow_a_renamed_home`.
  - `resources.rs`: `the_same_content_has_the_same_address_after_reopening`; `other_content_gets_another_address`; `a_folder_shares_one_address` (OBJ and MTL below `1/`); `an_unknown_address_is_not_found`; `a_replaced_library_gets_another_version`.
- [ ] **Step 2:** `cargo test -p msh-host` → compile errors for the missing functions.
- [ ] **Step 3: Implement.**
  - Order: a mutex `sending` is locked while `docs` is still locked, and released after sending. `Windows::send` never calls back into the host.
  - Recovery: a mutex `copying` is held from collecting the jobs to the last write, and by `remove`; `autosaved` goes back to the old value if writing fails.
  - Address of a group (first part of the entry name): first 16 hex digits of SHA-256 over names, lengths and data, sorted by name; computed when the home is opened and for new groups when contents were added.
  - Library version: hash of file name, size and time of change, taken when the store is made; `Host::catalog` makes a new store when the files found or their stamps differ.
- [ ] **Step 4:** `cargo test -p msh-host -p msh-catalog -p msh-app` pass.
- [ ] **Step 5: Commit** "Let homes belong to several browsers instead of one window".

### Task 3: Folder of homes

**Files:** Create `crates/msh-server/{Cargo.toml,src/main.rs,src/folders.rs}`; modify `Cargo.toml`, `Cargo.lock`.

**Interfaces – Produces:** `Folders::new(data: &Path) -> io::Result<Folders>` (creates `homes backup tmp libraries settings recovery`), and
- `homes() -> Vec<HomeFile { name, size, modified_ms }>`: regular files `*.sh3d` directly in `homes/`; no links, no temporary files.
- `check_name(&str) -> Result<(), NameError>`: 1 to 100 characters; none of `/ \ : * ? " < > |` or control characters; no space or dot at the ends; no reserved names of Windows (`CON`, `NUL`, `COM1`, …).
- `file(name) -> Result<PathBuf, Error>` (`Error::{Name, Missing, Exists, Unreadable, Io}`), only for existing regular files whose exact name is in the folder; `new_file(name)` only for free names.
- `free_name(name) -> String` (`Name`, `Name (2)`, …), `rename(from, to)`, `duplicate(name) -> String`, `remove(name)`, `backup(name, unsaved: Option<&Path>)` (one copy each, `backup/<name>.sh3d` and `backup/<name> (unsaved).sh3d`), `new_upload() -> PathBuf` in `tmp/<uuid>/`, `take_upload(tmp, name, Conflict::{Fail, Replace, Keep}) -> Result<String, Error>` (reads the file as a home first), `create(name, wall_height)`, `clean(older_than)`.

- [ ] **Step 1: Failing tests** in `folders.rs`: `names_that_lead_elsewhere_are_refused` (`..`, `../a`, `a/b`, `a\\b`, `C:x`, empty, `a.`, ` a`, `con`, `\u{0}`, 101 characters); `usual_names_are_accepted` (`Haus Variante B`, `Müller & Söhne 100%`, `EG #2`, `v1.2`); `a_link_is_no_home` (Unix only); `an_unreadable_upload_changes_nothing`; `replacing_keeps_one_backup_copy`; `keeping_both_adds_a_number`; `a_failed_write_keeps_the_home` (backup folder replaced by a file); `old_uploads_are_deleted`; `renaming_to_an_existing_name_fails`.
- [ ] **Step 2:** `cargo test -p msh-server` → fails. **Step 3:** Implement. **Step 4:** passes.
- [ ] **Step 5: Commit** "Add the server crate with its folder of homes".

### Task 4: Hub

**Files:** Create `crates/msh-server/src/hub.rs`, `src/testing.rs`.

**Interfaces – Consumes:** Tasks 2 and 3. **Produces:** `Hub::new(folders, Times { unload: Duration }) -> Arc<Hub>`;
- `enter(&self, name, role: Access) -> Result<Browser, Error>`; `Browser { id: String, messages: mpsc::Receiver<Arc<str>> }`, first message `{"hello":{"client","server","version","build","home","id","seq"}}`; `leave(&self, client)`.
- `answer(&self, client, text: &str) -> ()`: runs a message of the browser and queues `{"id","ok"}` or `{"id","error"}` after the updates it caused.
- `view(name)`, `list()` (`HomeFile` + `unsaved`, `browsers`), `create`, `rename`, `duplicate`, `delete`, `upload`, `save(name)`, `save_as(client, name, conflict) -> String`, `discard(name)`, `unload_idle()`, `shut_down()`.
- Events to browsers besides those of the host: `home-moved {name}`, `home-gone {reason:"deleted"}`, `home-replaced {}`.

Messages of a browser: `{"id":1,"execute":{"command","params"}}`, `{"id":2,"ping":true}`.

Rules: structural changes (`enter` of a closed home, rename, replace, delete, save as, unload) run one after another under one lock. An editor runs commands marked `Editor` or `Viewer`, a viewer only `Viewer`; and a command runs only without any parameter of `path_params()`. Texts with the data folder in results and errors get it removed. A browser with 256 waiting messages is disconnected. "Save as" from the only browser moves the document (undo history stays) and the old home returns to its saved state; with other browsers the new home is opened from its file and the old one stays as it is.

- [ ] **Step 1: Failing tests**: `two_browsers_share_one_home`; `the_update_comes_before_the_answer`; `a_viewer_cannot_change_anything` (every command that is not `Viewer`, among them `edit_undo`, `home_save`, `library_import`); `commands_of_the_desktop_are_refused`; `a_path_is_refused` (`home_save {path}`, `background_image_set {path}`); `no_message_contains_the_data_folder`; `the_last_browser_leaves_a_recovery_copy`; `an_idle_home_is_unloaded_and_continues` (undo gone, change there); `a_home_in_use_is_not_unloaded`; `after_a_restart_the_unsaved_state_is_there` (second hub on the same folder, `list` shows `unsaved`); `renaming_moves_open_browsers`; `renaming_a_closed_home_keeps_its_unsaved_state`; `replacing_an_open_home_keeps_both_states_in_the_backup`; `deleting_an_open_home_tells_its_browsers`; `save_as_of_the_only_browser_keeps_the_history`; `save_as_next_to_another_browser_leaves_it_alone`; `discarding_returns_to_the_saved_state`; `a_slow_browser_is_disconnected`.
- [ ] **Step 2:** fails. **Step 3:** Implement. **Step 4:** `cargo test -p msh-server` passes.
- [ ] **Step 5: Commit** "Share open homes between browsers".

### Task 5: HTTP, WebSocket and program

**Files:** Create `crates/msh-server/src/web.rs`; modify `src/main.rs`.

**Interfaces – Produces** (names in addresses are percent-encoded):

| Request | Answer |
|---|---|
| `GET /api/health` | `{"version","build"}` |
| `GET /api/homes` | list |
| `POST /api/homes` `{name, wallHeight}` | 201 `{name}` |
| `GET /api/homes/{name}` | whole home (`HomeView`), opened if needed; `no-store` |
| `GET /api/homes/{name}/file` | the saved file, `Content-Disposition` with `filename*` |
| `PUT /api/homes/{name}/file?conflict=fail\|replace\|keep` | 200 `{name}`; 409 if it exists |
| `POST /api/homes/{name}/{rename,duplicate,save,discard}` | `{name}` |
| `POST /api/homes/{name}/save-as` `{client, to, conflict}` | `{name}` |
| `DELETE /api/homes/{name}` | 204 |
| `GET /api/catalog?lang=de` | `CatalogDto` with paths relative to the data folder |
| `GET /res/{doc,lib}/{key}/{*entry}` | resource; `immutable` for addresses by content, else `no-cache` |
| `GET /ws?home=…&role=editor\|viewer` | WebSocket |
| everything else | files of `--web`; `/home/…` gives `index.html` |

Errors: `{"error": "<text>", "code": "name"\|"missing"\|"exists"\|"unreadable"\|"io"}` with 400, 404, 409, 422, 500.

Arguments: `--data`, `--web`, `--origin` (repeatable, required), `--client` (repeatable; loopback is always allowed), `--listen` (default `127.0.0.1:8480`). `build` is the hash of `index.html`. SIGTERM and Ctrl+C end after `shut_down()`.

- [ ] **Step 1: Failing tests** (router with `oneshot`, WebSocket with a real port, ported from the prototype where they fit): `a_foreign_host_is_refused`; `a_foreign_origin_cannot_change_or_connect` (POST, PUT, DELETE, `/ws`; also without `Origin`); `only_the_proxy_and_the_machine_itself_may_connect`; `names_with_special_characters_work_everywhere` (create, open, download, rename, delete of `Müller & Söhne 100% #2`); `an_upload_and_download_give_the_same_bytes`; `an_upload_of_an_existing_name_is_a_conflict`; `an_unreadable_upload_is_422`; `large_answers_are_compressed`; `resources_by_content_are_kept_others_not`; `the_page_of_a_home_is_the_app`; `a_missing_file_is_404_not_the_app`; `two_browsers_changing_at_once_see_the_same_order`; `an_idle_connection_is_kept_alive`; `a_missing_home_says_so_over_the_websocket`; `stopping_writes_recovery_copies`.
- [ ] **Step 2:** fails. **Step 3:** Implement. **Step 4:** `cargo test -p msh-server`, `cargo clippy --workspace --all-targets -- -D warnings`, `.\scripts\check-linux.ps1 -Package msh-server` pass.
- [ ] **Step 5: Commit** "Serve homes over HTTP and WebSocket".

### Task 6: One platform module in the frontend

**Files:** Create `app/src/platform/{types,tauri,index}.ts`, `app/src/platform/imports.test.ts`; modify `api.ts`, `App.tsx`, `store.ts`, `perf.ts`, `ui/commands.ts`, `layout/view3dWindow.ts`, `CatalogFeedsPage.tsx`, `catalog/{ImportFurnitureDialog,ImportTextureDialog,LibraryEditor}.tsx`, `catalog/modelConvert.ts`, `export/ExportDialog.tsx`, `panels/{BackgroundImageWizard,TextureField}.tsx`, `view3d/{PhotoDialog,VideoDialog,View3D}.tsx`.

**Interfaces – Produces:** `platform: Platform` from `app/src/platform`:

```ts
export interface Platform {
  kind: "desktop" | "web";
  /** What this program can do; the interface leaves out the rest */
  can: { files: boolean; windows: boolean; zoom: boolean };
  /** Label of this window ("main", "home-2", "view3d-main") */
  windowLabel: string;
  /** Name of this window in `by` of updates; null: updates are always its own */
  clientId(): string | null;
  invoke<T>(command: string, args?: unknown, options?: { headers: Record<string, string> }): Promise<T>;
  resourceBase: string;
  listen<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  listenAll<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  emitTo(label: string, event: string, payload: unknown): Promise<void>;
  setTitle(title: string): void;
  setZoom(factor: number): void;
  bringToFront(): Promise<void>;
  closeWindow(): Promise<void>;
  closeAllWindows(): Promise<void>;
  /** `ask` returns whether the window may close */
  onCloseRequested(ask: () => Promise<boolean>): Promise<() => void>;
  openWindow(label: string, options: WindowOptions, onClosed: () => void): void;
  findWindow(label: string): Promise<OtherWindow | null>;
  openFile(options: OpenFileOptions): Promise<string | string[] | null>;
  saveFile(options: SaveFileOptions): Promise<string | null>;
  tempFile(name: string): Promise<string>;
}
```

- [ ] **Step 1: Failing test** `imports.test.ts`: `only_the_platform_module_knows_tauri` reads all `src/**/*.{ts,tsx}` and lists files outside `src/platform/` that contain `@tauri-apps/`; expected `[]`.
- [ ] **Step 2:** `pnpm test imports` → fails with the 17 files.
- [ ] **Step 3: Implement** `tauri.ts` as a thin wrapper and move the calls; behavior unchanged.
- [ ] **Step 4:** `pnpm test`, `pnpm lint`, `pnpm typecheck` pass. Real app (debug build, own data folder, driven over the debug port): open a file, edit, "Save as" is offered with its name, separate 3D window opens and closes, second window, closing with unsaved changes asks.
- [ ] **Step 5: Commit** "Put everything Tauri behind one platform module".

### Task 7: Web platform with reconnecting

**Files:** Create `app/src/web/{connection,homes,session}.ts`, `app/src/web/connection.test.ts`, `app/src/platform/web.ts`; modify `platform/index.ts`, `api.ts`, `store.ts`, `main.tsx`, `model.ts`, `homePatch.ts`.

**Interfaces – Produces:**
- `class Connection { constructor(o: { open(url): Socket; load(name): Promise<OpenedHome>; onState(s: "connecting"|"online"|"lost"): void; onEvent(event, payload): void; state(): { id: number; seq: number } | null; now?… }) ; execute(command, params): Promise<unknown>; retry(): void; rename(name): void; close(): void }`.
- `useSession: { home: string | null; client: string | null; connection: "connecting"|"online"|"lost"; server: { version, build } | null; outdated: boolean }`.
- `homes: { list, create, load, fileUrl, upload, rename, duplicate, save, discard, saveAs, remove, catalog }`, errors as `ServerError { code, message }`.
- `homeAddress(name): string` (`/home/<encoded>`), `homeOfAddress(pathname): string | null`.
- `docResourceUrl(id, entry)` uses the address by content if the home has one for the group.

Behavior: every call while the connection is not online rejects with `the connection to the server is lost` (translated by `errorText`). Reconnecting after 0.5, 1, 2, then every 5 s, and at once on `online` and when the page becomes visible. A `ping` every 30 s and when the page becomes visible must be answered within 8 s. On `hello`: if server ID, `id` and `seq` are those the page has, nothing is loaded, else the whole home. A changed `build` sets `outdated`.

- [ ] **Step 1: Failing tests** with an imitated socket and fake timers: `a_call_gets_its_own_answer`; `calls_fail_at_once_while_the_connection_is_lost`; `waiting_calls_fail_when_the_connection_breaks`; `it_reconnects_with_growing_pauses`; `the_same_state_after_reconnecting_loads_nothing`; `another_server_or_number_loads_the_whole_home`; `an_update_during_loading_is_not_lost`; `an_unanswered_ping_ends_the_connection`; `a_renamed_home_reconnects_under_its_new_name`; `a_new_build_marks_the_page_as_outdated`; `addresses_of_homes_survive_special_characters` (`Müller & Söhne 100% #2`, round trip); `resources_use_the_address_of_their_content`.
- [ ] **Step 2:** fails. **Step 3:** Implement; `main.tsx`: web and path `/` → start page (Task 9, until then a heading), `/home/…` → `App`, loaded with `React.lazy`.
- [ ] **Step 4:** tests pass; with `cargo run -p msh-server` and the built page the example home opens, a wall moves, stopping and starting the server brings the tab back.
- [ ] **Step 5: Commit** "Run the editor in the browser".

### Task 8: Camera, level and view mode per browser

**Files:** Create `app/src/viewFollow.ts`, `viewFollow.test.ts`; modify `store.ts`, `view3d/View3D.tsx`, `model.ts`.

**Interfaces – Produces:** `type ViewFollow = { moves: number; topCamera: string; observerCamera: string }`; `followView(prev: OpenedHome | null, next: OpenedHome, own: boolean): ViewFollow`, kept in `OpenedHome.follow`. A value changes only if an own update changed it. `View3D` compares with `follow` instead of `cameraMoves` and the stored pose; `applyHome` takes over the level and the view mode only from own updates or a new home.

- [ ] **Step 1: Failing tests**: `an_own_camera_command_moves_the_view`; `saving_in_another_browser_does_not`; `a_later_own_edit_does_not_catch_up_with_a_foreign_camera`; `the_same_point_of_view_again_moves_the_view`; `a_foreign_level_change_keeps_the_level`; `a_deleted_level_is_left`; `on_the_desktop_every_update_is_own`.
- [ ] **Step 2–4:** fails, implement, `pnpm test` passes. In two browser windows: saving in one does not move the other.
- [ ] **Step 5: Commit** "Keep camera, level and view mode per browser".

### Task 9: Start page

**Files:** Create `app/src/web/{StartPage.tsx,start.css,homeActions.ts,homeActions.test.ts,device.ts,device.test.ts}`; modify `ui/ask.ts` only if needed, `i18n/de.json`.

**Interfaces – Produces:** `homeActions`: `uploadHome(file)`, `renameHome(home)`, `duplicateHome(home)`, `deleteHome(home)`, `downloadHome(home)`, `newHome()`; `nameOfFile("Haus.sh3d") → "Haus"`; `isPhone({ shortSide, finePointer })`.

As in section 6.1: name, date, size, mark "unsaved"; `⋯` menu with rename, duplicate, download, delete; clicking the row opens; "New home", "Upload", dropping files on the page. Upload of an existing name: Replace / Keep both / Cancel with date and size of both. Rename, replace and delete of a home with browsers or unsaved changes say so in the question. Download and duplicate with unsaved changes ask: Save first / Saved state / Cancel. On a phone only opening. The list is read again when the page gets the focus. Empty list and lost server have their own texts. Theme, language and fonts as in the editor.

- [ ] **Step 1: Failing tests** for the pure parts: conflict question text with both dates and sizes, warnings for open and unsaved homes, `nameOfFile`, `isPhone` (phone upright and across, tablet, laptop with touchscreen, unknown screen).
- [ ] **Step 2–4:** fails, implement, tests pass; by hand in the browser: all actions, light and dark, 375 px and 1280 px width, keyboard.
- [ ] **Step 5: Commit** "Add the list of homes".

### Task 10: The editor in the browser

**Files:** Modify `ui/commands.ts`, `ui/{MenuBar,MenuList,CommandPalette,ToolBar,ShortcutsDialog}.tsx`, `App.tsx`, `plan2d/StatusBar.tsx`, `store.ts`, `errorText.ts`, `catalog/CatalogPanel.tsx`, `panels/{TextureField,BackgroundImageSection,PropertiesPanel}.tsx`, `PreferencesDialog.tsx`, `help/*`, `i18n/de.json`; create `ui/webCommands.test.ts`.

**Interfaces – Produces:** `Command.needs?: "files" | "windows" | "zoom" | "server"`; `isAvailable(c: Command): boolean` used by menus, palette, tool bar and shortcuts.

- New window → new tab with the start page (`Alt+N` in the browser), Open… → start page, Save, Save as… (asks for a name, on conflict replace or cancel; address changes, undo stays), **Download**, **Discard changes** (asks; enabled while unsaved). No recent list, close, exit, print/export, imports, library editor, photo, video, 3D window, size of the interface, autosave interval, online catalogs.
- Title and status bar: name of the home; "Connection lost – reconnecting…" as an alert in the status bar; "A new version is available" with "Reload". A home deleted elsewhere: message, then the start page. A replaced one: notice.
- [ ] **Step 1: Failing tests** in `webCommands.test.ts` (platform imitated): `the_browser_offers_no_command_it_cannot_run` (every command available on the web has no `needs` the web lacks; `file.print`, `view3d.detach`, `view.scale.*`, `file.exit` are absent from `MENUS`); `the_desktop_menus_stay_as_they_are` (snapshot of IDs per menu, written before the change); `no_shortcut_of_the_browser` (no available web command shows `Ctrl+N`, `Ctrl+W`, `Ctrl+T`); `two_commands_never_share_a_shortcut`.
- [ ] **Step 2–4:** fails, implement, tests pass. By hand against the server, each entry of every menu once; console without errors.
- [ ] **Step 5: Commit** "Adapt the editor to the browser".

### Task 11: Web app

**Files:** Create `app/public/{manifest.webmanifest,sw.js,offline.html,icon-192.png,icon-512.png}`, `app/src/web/serviceWorker.test.ts`; modify `app/index.html`, `main.tsx`, `crates/msh-server/src/web.rs` (type of the manifest, `sw.js` never kept).

`sw.js` keeps only `offline.html`; a page that cannot be loaded gives `offline.html` with the reminder of the VPN and "Try again" in the language of the browser (English, German). Registered only in the browser on secure pages. Start address `/`.

- [ ] **Step 1: Failing tests:** the worker run in a sandbox (`node:vm`): `a_page_that_loads_is_passed_through`, `without_the_server_the_offline_page_is_shown`, `other_requests_are_left_alone`; Rust: `the_worker_is_checked_every_time`.
- [ ] **Step 2–4:** fails, implement, pass; in the browser: manifest accepted, server stopped → offline page, "Try again" after the start → list.
- [ ] **Step 5: Commit** "Make the page installable".

### Task 12: Package, installation and update

**Files:** Create `scripts/{build-server,deploy-server}.ps1`, `deploy/server/{SETUP.md,setup.sh,msh-install,msh-server.service,nginx.conf}`, `deploy/server/test.sh`; modify `.gitignore`, `docs/ARCHITECTURE.md`, `README.md`, `docs/superpowers/specs/2026-12-20-online-version-design.md` (section 15, results), `.github/workflows/ci.yml` if a dependency needs it, `deny.toml` if a license needs it.

- `build-server.ps1`: `pnpm build`, Linux release build in `rust:1.99-bookworm`, result `target-linux\msh-server.tar.gz` with `msh-server` and `web/` only.
- `setup.sh` (once, as root in the container): packages `openssh-server fonts-liberation`; user `msh` (runs the server) and `msh-deploy` (receives); data folder; service; `authorized_keys` of `msh-deploy` with `restrict,command="sudo /usr/local/sbin/msh-install"` and a `sudoers` line for exactly this program; writes origin and proxy into `/etc/msh-server.env`; takes the first package.
- `msh-install` reads a package from standard input: refuses anything but regular files `msh-server` and `web/**`; unpacks without rights into a new folder; stops the server (which writes the recovery copies); swaps `/srv/msh/app` and `/srv/msh/app.old`; starts; asks `/api/health` for up to 20 s; brings the old version back if there is no answer. Prints the version.
- `deploy-server.ps1 -Target <address> -Key <file>`: builds, sends, shows the answer. The address and the key stay outside of the repository (parameters, or `deploy/server/local.json`, which git ignores).
- [ ] **Step 1: Failing test** `deploy/server/test.sh`, run in a `debian:trixie` container with imitated `systemctl`: a good package is installed; a package with `../x`, a link or a foreign file is refused and nothing changes; a version that does not answer is taken back; data folder untouched.
- [ ] **Step 2–4:** fails, implement, passes. `shellcheck` clean.
- [ ] **Step 5: Commit** "Package and update the server".

## Whole-stage checks (before the review)

- [ ] `.\scripts\check.ps1` and `.\scripts\check-linux.ps1` pass; `cargo deny … check licenses sources` for Windows and Linux.
- [ ] Release server on Linux (container) with a copy of the reference home, in a real browser: open, move a wall and a piece, undo, save, download; the downloaded file is read by the original Sweet Home 3D (`compat-check.ps1`).
- [ ] Two browsers on one home; restart of the server with unsaved changes; the network lost for a minute.
- [ ] Time from the end of a drag until the plan shows it, reference home, local server: not more than 25 ms above the Windows app.
- [ ] Windows app, release build: tour as in stage 1, and `scripts/perf.ps1` before and after.
