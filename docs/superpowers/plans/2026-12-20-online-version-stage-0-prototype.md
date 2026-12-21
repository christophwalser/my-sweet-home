# Online Version, Stage 0 (Prototype) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A throwaway server that shows one home in the browser of a PC and an Android phone, lets walls and furniture be moved, and tells with numbers whether the online version is worth building.

**Architecture:** A new crate `msh-proto` holds one open home in memory and speaks JSON over one WebSocket (commands and change events); models, pictures and the whole home go over HTTP. The existing frontend stays as it is: a small module imitates the Tauri interface (`window.__TAURI_INTERNALS__`) in a separate web build. The reverse proxy the user already runs (nginx, with a certificate of a public authority) does HTTPS; the server compresses its answers itself.

**Tech Stack:** Rust (axum 0.8 with `ws`, tower-http 0.7 with `fs` and `compression-gzip`, tokio, clap), the existing React/TypeScript/three.js frontend, the user's nginx, Debian LXC container on Proxmox, Docker for the Linux build.

**Spec:** `docs/superpowers/specs/2026-12-20-online-version-design.md`, sections 6.3, 6.4, 7.5 and 8 (stage 0). Stages 1 to 5 get their own plans after the decision at the end of this one.

## Global Constraints

- Everything is built on the local branch `prototype/online-version`. It is **never merged and never pushed**. Only results go into the design document.
- No cleanup for later stages: code may be copied from `app/src-tauri/src`; `msh-host` and the `platform` module belong to stages 1 and 2.
- The Windows app must still build and run from this branch (it is the reference of the measurement).
- The server never writes a home. By default it listens on `127.0.0.1`; in the container it listens on the home network and accepts connections only from the reverse proxy (`IPAddressAllow` of systemd). The proxy serves the name only to the home network and the VPN. No port is opened to the internet.
- Never commit library files (`.sh3f`, `.sh3t`), homes, certificates, names and addresses of the user's network, measured reports or files from `tests/corpus/private/`. The repository is public: results name the reference home only by its numbers (walls, pieces, MB).
- Code, comments, docs and commits in English. UI texts in `t()` with the German text in `app/src/i18n/de.json`.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Targets, verbatim from the spec: edit on the laptop in home Wi-Fi **50 ms**, through the VPN **150 ms**, phone 3D **30 images per second**, phone through the VPN **20 s** first / **5 s** again.

## Review Focus

1. Two browsers change the home at the same time: both end with the same state, updates arrive in order. (Task 2)
2. A browser is reloaded while another one edits: it gets the current state and its number, not the state at the start. (Task 1)
3. A foreign web page open in the same browser tries to send commands: refused. (Task 2)
4. The phone was asleep and the connection is gone: the page says so instead of showing an old state. (Task 3)
5. Resource names with spaces and umlauts (`Möbel/Stuhl 1.obj`) load. (Task 2)

## File Structure

| File | Responsibility |
|---|---|
| `crates/msh-proto/Cargo.toml` | New crate; workspace member through `crates/*` |
| `crates/msh-proto/src/hub.rs` | The open home, allowed commands, updates with `seq`, resources |
| `crates/msh-proto/src/web.rs` | HTTP routes, WebSocket, check of `Origin`, reports |
| `crates/msh-proto/src/main.rs` | Command line, start |
| `app/src/proto/bridge.ts` | Imitation of the Tauri interface without any browser API (testable) |
| `app/src/proto/shim.ts` | Connects the bridge to WebSocket and `window`; chooses viewer or editor |
| `app/src/proto/measure.ts` | Measurement on the phone |
| `app/public/manifest.webmanifest`, `app/public/icon-192.png`, `icon-512.png` | Installing as a web app |
| `deploy/prototype/{build-linux.ps1,msh-proto.service,nginx.conf,SETUP.md}` | Linux build and the container |

---

### Task 1: The open home on the server

**Files:**
- Create: `crates/msh-proto/Cargo.toml`, `crates/msh-proto/src/hub.rs`, `crates/msh-proto/src/main.rs` (only `mod hub;` and an empty `main` for now)
- Test: in `hub.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `msh_core::{Document, Registry}`, `msh_core::patch::home_changes`, `msh_geometry::wall_shapes`, `msh_format::limits::read_entry`
- Produces:

```rust
pub struct Hub { /* … */ }
impl Hub {
    pub fn open(home: &Path, libraries: Vec<PathBuf>) -> Result<Hub, String>;
    /// The whole home as the frontend expects it (`HomeView`)
    pub fn view(&self) -> Value;
    /// Runs an allowed command; a change is sent to all subscribers before this returns
    pub fn execute(&self, name: &str, params: Value) -> Result<Value, String>;
    /// `HomePatch` as JSON text, in the order of `seq`
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<str>>;
    /// `kind`: "doc" (contents of the home, else the libraries) or "lib"
    pub fn resource(&self, kind: &str, id: u32, entry: &str) -> Option<Vec<u8>>;
    /// Timings since the last call, fields as in `state.rs`: command, start_ms, end_ms, run_us, view_us, emit_us, bytes
    pub fn take_perf(&self) -> Vec<Value>;
}
pub fn allowed(command: &str) -> bool;
```

- [ ] **Step 1: Create the branch and the crate.** First commit the approved design and this plan on `main` (by path, as it was done for the terrain design), so the branch contains them. Then branch `prototype/online-version` from `main`. Manifest like `crates/msh-catalog/Cargo.toml` (workspace fields, lints) with `msh-core`, `msh-model`, `msh-format`, `msh-geometry`, `serde`, `serde_json`, `zip`, `clap`, `tokio` (workspace, plus `rt-multi-thread`), `axum = { version = "0.8", features = ["ws"] }`, `tower-http = { version = "0.7", features = ["fs", "compression-gzip"] }`.

- [ ] **Step 2: Write the failing tests.** The home is `tests/corpus/examples/4BedroomHouse.xml` (tracked in git; `Document::open` reads XML).

```rust
fn hub() -> Hub; // opens the example home without libraries
fn first_wall(h: &Hub) -> String; // view()["home"]["walls"][0]["attrs"]["id"]

#[test]
fn a_change_is_sent_as_patch_and_is_part_of_the_next_view() {
    let h = hub();
    let mut rx = h.subscribe();
    let seq = h.view()["seq"].as_u64().unwrap();
    h.execute("edit_move", json!({ "ids": [first_wall(&h)], "dx": 10, "dy": 0 })).unwrap();
    let patch: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(patch["base"], seq);
    assert_eq!(patch["seq"], seq + 1);
    assert!(patch.get("home").is_none(), "the first change must not send the whole home");
    assert_eq!(h.view()["seq"], seq + 1);
}

#[test]
fn undo_is_sent_too() // edit_move, then edit_undo: two patches, the second has canUndo == false

#[test]
fn a_command_that_is_not_allowed_is_refused_and_sends_nothing() {
    let h = hub();
    let mut rx = h.subscribe();
    for c in ["home_save", "home_open", "export_plan", "library_remove", "no_such_command"] {
        assert!(h.execute(c, json!({ "path": "x" })).is_err(), "{c}");
    }
    assert!(rx.try_recv().is_err());
}

#[test]
fn no_allowed_command_takes_a_file_or_an_address() {
    for spec in Registry::standard().list().iter().filter(|s| allowed(s.name)) {
        for p in ["path", "model_path", "library", "libraries", "url"] {
            assert!(spec.params_schema["properties"].get(p).is_none(), "{}: {p}", spec.name);
        }
    }
}

#[test]
fn a_missing_resource_of_the_home_comes_from_a_library() {
    // A ZIP written by the test with the entry "Möbel/Stuhl 1.obj" passed as library:
    // resource("doc", id, entry) and resource("lib", 0, entry) return its bytes,
    // resource("doc", id, "missing") and resource("lib", 9, entry) return None
}
```

- [ ] **Step 3: Run them.** `cargo test -p msh-proto` – Expected: does not compile, `Hub` is missing.

- [ ] **Step 4: Implement `hub.rs`.** Copy from `app/src-tauri/src/state.rs`: `ActiveDoc` (without autosave and recovery fields), `Sent`, `HomePatch`, `HomeView`, `update()` and the timing of `execute`; from `resources.rs`: `LibraryStore`. Decisions:
  - `Hub::open` calls `update()` once and drops the result, so the first change is already a patch.
  - The ID of the document is the start time of the server in seconds (as `u32`), so cached resources of an earlier home are never used.
  - The update is sent through a `broadcast::channel(256)` **while the document is locked**; this keeps the order.
  - `camera_moves` counts as in `state.rs`.
  - `allowed`: every command of the groups `wall room roof stair level polyline dimension label elevation opening shelf compass guide edit camera viewpoint sun view3d surface`, plus `home_describe furniture_update furniture_align furniture_align_points furniture_distribute furniture_group furniture_ungroup`. If the schema test names a command, leave that command out.

- [ ] **Step 5: Run them again.** `cargo test -p msh-proto` – Expected: 5 passed. `cargo clippy -p msh-proto --all-targets -- -D warnings` is clean (allow `dead_code` in `main.rs` until Task 2).

- [ ] **Step 6: Commit** `Prototype: open home with updates for several browsers`.

### Task 2: HTTP and WebSocket

**Files:**
- Create: `crates/msh-proto/src/web.rs`
- Modify: `crates/msh-proto/src/main.rs`, `crates/msh-proto/Cargo.toml` (dev-dependencies `tower` with `util`, `tokio-tungstenite`, `futures-util`)
- Test: in `web.rs`

**Interfaces:**
- Consumes: `Hub` from Task 1
- Produces: `pub struct Config { pub web: PathBuf, pub origins: Vec<String>, pub reports: PathBuf }`, `pub fn router(hub: Arc<Hub>, config: Config) -> axum::Router`, and this protocol:

| Route | Answer |
|---|---|
| `GET /api/home` | `Hub::view()`, `Cache-Control: no-store` |
| `GET /res/{kind}/{id}/{*entry}` | Bytes, content type as in `resources.rs`, `Cache-Control: public, max-age=31536000, immutable`; 404 without caching |
| `GET /ws` | WebSocket, only with an allowed `Origin`, else 403 |
| everything else | Files of `Config::web` (`ServeDir`); `/assets/*` immutable like resources, all others `no-cache` |

All answers except the WebSocket are compressed (`CompressionLayer`), so nothing depends on the settings of the proxy. Pictures are left as they are.

WebSocket text frames. Browser: `{"id":1,"command":"execute","args":{"command":"edit_move","params":{…}}}`. Server: `{"id":1,"ok":…}` or `{"id":1,"error":"…"}`, and `{"event":"home-changed","payload":…}`. Commands of the socket:

| `command` | Does |
|---|---|
| `execute` | `Hub::execute(args.command, args.params)` |
| `perf_out` | `"web"` if `args.asked` is true, else `null` |
| `perf_backend` | `Hub::take_perf()` |
| `perf_write` | Writes `args.text` to `editor.json` in `Config::reports` |
| `proto_report` | Writes `args.text` to `<args.name>.json`; the name must match `[a-z0-9-]{1,40}` |
| anything else | error `not available in the prototype` |

- [ ] **Step 1: Write the failing tests** (`#[tokio::test]`; HTTP through `tower::ServiceExt::oneshot`, WebSocket against a server on port 0 with `tokio-tungstenite`; `Config::origins` is `["http://test"]`).

```rust
async fn the_whole_home_is_served()            // GET /api/home: 200, has "home", "wallShapes", "seq"
async fn resource_names_may_have_spaces_and_umlauts() // GET /res/doc/<id>/M%C3%B6bel/Stuhl%201.obj: 200, the bytes of the library ZIP
async fn a_missing_resource_is_404_and_not_cached()   // no "immutable" in Cache-Control
async fn a_foreign_origin_is_refused()         // /ws with Origin http://evil and without Origin: 403
async fn a_refused_command_answers_with_its_id()      // execute home_save → {"id":7,"error":…}; the socket still answers the next command
async fn report_names_stay_in_the_folder()     // proto_report with "../x" → error, nothing written; "phone-1" → file exists
async fn large_answers_are_compressed()        // /api/home with Accept-Encoding: gzip → Content-Encoding gzip; without it: none
async fn two_browsers_changing_at_once_see_the_same_order() {
    // Two sockets, each sends 20 edit_move without waiting. Both collect 40 "home-changed"
    // payloads: their seq values are equal in both lists and increase by exactly 1.
}
async fn the_change_arrives_before_the_answer() // as in the Windows app: first home-changed, then {"id":…}
```

- [ ] **Step 2: Run them.** `cargo test -p msh-proto` – Expected: does not compile, `router` is missing.

- [ ] **Step 3: Implement `web.rs`.** Subscribe to the hub in the handler **before** `on_upgrade`, so nothing is missed between loading the home and the first event. One loop per socket with `tokio::select!` over `socket.recv()` and the subscription; commands run in `spawn_blocking`; before an answer is sent, waiting events are drained with `try_recv`. A subscriber that lags (`RecvError::Lagged`) is disconnected.

- [ ] **Step 4: Implement `main.rs`** with clap: `--home <file>` (required), `--web <dir>` (required), `--library <file>` (repeatable), `--origin <url>` (repeatable, at least one), `--reports <dir>` (default `reports`, created), `--listen` (default `127.0.0.1:8480`). It prints the address and the number of walls and pieces.

- [ ] **Step 5: Run the tests and clippy** as in Task 1. Expected: 14 passed, no warnings.

- [ ] **Step 6: Commit** `Prototype: HTTP and WebSocket server`.

### Task 3: The frontend in a browser

**Files:**
- Create: `app/src/proto/bridge.ts`, `app/src/proto/shim.ts`, `app/public/manifest.webmanifest`, `app/public/icon-192.png`, `app/public/icon-512.png`
- Modify: `app/src/main.tsx` (first import), `app/src/api.ts:163` (`MSH_BASE`), `app/index.html` (manifest link, `theme-color`), `app/src/i18n/de.json`, `.gitignore` (`/app/dist-web/`, `/target-linux/`, `/reports/`)
- Test: `app/src/proto/bridge.test.ts`

**Interfaces:**
- Consumes: the protocol of Task 2
- Produces:

```ts
// bridge.ts
export class Bridge {
  constructor(o: { send: (text: string) => void; loadHome: () => Promise<unknown>; perf: boolean });
  invoke(command: string, args?: Record<string, unknown>): Promise<unknown>;
  transformCallback(callback: (e: unknown) => void, once?: boolean): number;
  unregisterCallback(id: number): void;
  receive(text: string): void;
  /** Rejects everything still waiting; later calls are rejected at once */
  close(): void;
}
export function wantsViewer(d: { shortSide: number; finePointer: boolean }): boolean;
// shim.ts
export const isWeb: boolean; // import.meta.env.VITE_MSH_WEB === "1"
```

- [ ] **Step 1: Write the failing tests.**

```ts
it("sends a command and returns its answer")           // invoke("execute", …) → receive({id, ok: 5}) → resolves to 5
it("rejects with the text of the error")               // rejects with the string itself, as Tauri does
it("passes an event to its listeners until they stop")  // plugin:event|listen / |unlisten; the handler gets { event, id, payload }
it("loads the home over HTTP")                          // invoke("current_home") calls loadHome, sends nothing
it("answers the window functions itself")               // get_all_windows → []; plugin:window|set_title → null; nothing is sent
it("has no files and no recovery")                      // startup_file → null, startup_recovery → null, recovery_list → [],
                                                        // catalog_load → { libraries: [], items: [], errors: [] }
it("tells the server whether a performance run is asked for") // perf_out is sent with { asked: true | false }
it("rejects waiting and later commands when the connection is lost")
it("gives small or touch-only screens the viewer", () => {
  expect(wantsViewer({ shortSide: 412, finePointer: false })).toBe(true);  // phone
  expect(wantsViewer({ shortSide: 800, finePointer: false })).toBe(true);  // tablet
  expect(wantsViewer({ shortSide: 412, finePointer: true })).toBe(true);   // phone with a mouse
  expect(wantsViewer({ shortSide: 900, finePointer: true })).toBe(false);  // laptop, also with a touchscreen
});
```

- [ ] **Step 2: Run them.** `cd app; pnpm test` – Expected: the new file fails, all others pass.

- [ ] **Step 3: Implement `bridge.ts`.** Commands starting with `plugin:` are answered locally (`null` except the ones above). A small screen has a short side under 600 CSS pixels.

- [ ] **Step 4: Implement `shim.ts`** (does nothing unless `isWeb`):
  - Set `window.__TAURI_INTERNALS__` (`invoke`, `transformCallback`, `unregisterCallback`, `metadata` with `currentWindow`/`currentWebview`) and `window.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener`. The label is `view3d-main` with the hash `#view3d`, else `main`.
  - Before anything reads the hash: with `wantsViewer(...)` (`screen.width`/`screen.height` and `matchMedia("(any-pointer: fine)")`) set `#view3d` by `history.replaceState`. This shows the existing separate 3D window as the viewer of the prototype.
  - `loadHome` waits until the socket is open, then fetches `/api/home`. Frames sent earlier wait for the socket too.
  - When the socket closes: `bridge.close()` and a bar over the page with `t("Connection to the server lost.")` and a button `t("Reload")`. German: „Verbindung zum Server verloren.“, „Neu laden“ (use the existing entry if there is one).

- [ ] **Step 5: Connect it.** `import "./proto/shim";` is the first line of `main.tsx` (modules below read the window label while loading). In `api.ts`: ``const MSH_BASE = isWeb ? `${window.location.origin}/res` : "http://msh.localhost";``.

- [ ] **Step 6: Add the manifest.** `name` and `short_name` "My Sweet Home", `start_url` and `scope` `/`, `display` `standalone`, both icons as `image/png` (192 and 512 pixels, scaled from `app/src-tauri/icons/icon.png`), colors from the theme in `App.css`.

- [ ] **Step 7: Check.** `pnpm test`, `pnpm typecheck`, `pnpm lint`, `node scripts/i18n-check.mjs` in `app/` – Expected: all pass.

- [ ] **Step 8: Try it on the PC.**

```powershell
cd app; $env:VITE_MSH_WEB = '1'; pnpm exec vite build --outDir dist-web; Remove-Item Env:VITE_MSH_WEB; cd ..
cargo run --release -p msh-proto -- --home tests\corpus\examples\4BedroomHouse.sh3d --web app\dist-web --origin http://localhost:8480
```

  (`4BedroomHouse.sh3d` is a local, untracked file of the user; it is only read. Add the user's default catalog as `--library` if models are missing.) In the built-in browser at `http://localhost:8480`, in two tabs: the plan and the 3D view appear; moving a wall and a piece with the mouse changes both tabs; undo works; `http://localhost:8480/#view3d` shows only the 3D view; stopping the server shows the bar. Nothing but missing catalog features appears in the console.

- [ ] **Step 9: Check that the Windows app still works.** `cd app; pnpm tauri build --debug --no-bundle`, start it with the example home, move a wall. (If the user's own app is running, do not close it: see the memory note on driving the real app, test identifier.)

- [ ] **Step 10: Commit** `Prototype: frontend in the browser`.

### Task 4: Measuring

**Files:**
- Create: `app/src/proto/measure.ts`
- Modify: `app/src/main.tsx`, `scripts/perf.ps1`, `app/src/i18n/de.json`
- Test: `app/src/proto/measure.test.ts`

**Interfaces:**
- Consumes: `waitForModels(timeoutMs)`, `useStore`, `usePreferences`, `invoke("perf_out")`, `invoke("proto_report", { name, text })`
- Produces: `export function frameStats(times: number[]): { fps: number; slowestMs: number }`, `export async function runPhoneMeasureIfAsked(): Promise<void>`; `perf.ps1 -Show <report.json>` prints a report without running the app

The **editor** needs nothing new: opening the page with `?perf` runs the existing performance run of `app/src/perf.ts` through the server, with the same steps and the same numbers as in the Windows app. Its column `Shown` is the value for the target.

- [ ] **Step 1: Write the failing test.**

```ts
it("gives the frame rate and the slowest frames", () => {
  // 99 frames of 20 ms and one of 200 ms
  expect(frameStats(times).fps).toBe(50);        // from the median interval, rounded
  expect(frameStats(times).slowestMs).toBe(20);  // 95th percentile
});
it("has no rate for less than two frames")        // fps 0, slowestMs 0
```

- [ ] **Step 2: Run it.** `pnpm test` – Expected: fails, module missing.

- [ ] **Step 3: Implement `measure.ts`.** `?measure=<name>` starts it, `&quality=low|high` sets `quality3d` before the view is created (default `low`). It
  1. waits for `opened`, 500 ms, then `waitForModels(120000)`, and notes `shownMs = performance.now()` (time since the page was requested) and whether models are still pending;
  2. takes the median of 30 calls of `perf_out` as `roundtripMs`;
  3. shows a bar with `t("Turn the home with one finger for 10 seconds.")` and collects the times of `requestAnimationFrame` while a finger is on the 3D view, until 10 s have come together;
  4. sends `{ shownMs, roundtripMs, fps, slowestMs, quality, transferredKB, contextLost, screen, userAgent }` as `proto_report` with the name and shows the numbers on the page. `transferredKB` is the sum of `transferSize` of all resource entries; `contextLost` is true after a `webglcontextlost` event of the canvas.

- [ ] **Step 4: Add `-Show` to `scripts/perf.ps1`:** skips the start of the app and prints the given report with the existing table.

- [ ] **Step 5: Check.** Tests, types, lint and i18n as in Task 3. Then on the PC: `http://localhost:8480/?perf` in Chrome or Edge in the foreground writes `reports\editor.json`, and `.\scripts\perf.ps1 -Show reports\editor.json` prints the table with no `error`. `http://localhost:8480/?measure=try#view3d` writes `reports\try.json` (turn with the mouse).

- [ ] **Step 6: Commit** `Prototype: measurements in the browser`.

### Task 5: Linux build, container and HTTPS

**Files:**
- Create: `deploy/prototype/build-linux.ps1`, `deploy/prototype/msh-proto.service`, `deploy/prototype/nginx.conf`, `deploy/prototype/SETUP.md`

**Interfaces:**
- Consumes: the options of `msh-proto` (Task 2), `app/dist-web` (Task 3)
- Produces: `https://<name>` in the home network; `<name>` is a name in the user's own domain, chosen by them in Step 4

Steps marked **[user]** are done by the user, guided step by step in chat; there is no access to their Proxmox server from here.

- [ ] **Step 1: Build for Linux.** `build-linux.ps1` runs `cargo test -p msh-proto` and `cargo build --release -p msh-proto` in the image `rust:1.99-bookworm` with the repository mounted read-only, the target folder and the cargo registry in named volumes, and copies the program to `target-linux/msh-proto`. Expected: the tests pass on Linux as well. **If the core does not build on Linux, note the cause: it is a result for stage 1.** Fix it on this branch only as far as the prototype needs.

- [ ] **Step 2: Write service and proxy.** `msh-proto.service`: own user `msh`, `ProtectSystem=strict`, `ReadWritePaths=/srv/msh/reports`, `Restart=on-failure`, home at `/srv/msh/home.sh3d`, web at `/srv/msh/web`, libraries from `/srv/msh/libraries` as `--library`; the name and the address of the proxy come from `/etc/msh-proto.env`. `nginx.conf` is a server block for the existing nginx: `proxy_pass` with HTTP/1.1, the WebSocket headers, `proxy_read_timeout 1h`, `proxy_buffering` as it is, the original `Host`, and `allow`/`deny` for the home network and the VPN.

- [ ] **Step 3: [user] Create the container.** `SETUP.md` describes it: unprivileged Debian LXC, 2 cores, 2 GB memory, 8 GB disk, fixed address in the home network.

- [ ] **Step 4: [user] Name in nginx.** The name is set up like the user's other internal pages, with their existing certificate, and resolves at home **and** through the VPN. Nothing has to be installed on the devices.

- [ ] **Step 5: [user] Copy the files:** a copy of the reference home (named by the user), the libraries it needs, the program and `app/dist-web`. Expected: `systemctl status msh-proto` shows it active, `https://<name>/api/home` returns JSON without a certificate warning, and `http://<address of the container>:8480/` is refused from the PC.

- [ ] **Step 6: Commit** `Prototype: Linux build and container` (no names or addresses of the user). Done after Step 2; the user's steps change nothing in the repository.

### Task 6: Measure, install, decide

**Files:**
- Modify: `docs/superpowers/specs/2026-12-20-online-version-design.md` (new section 13 "Results of stage 0"), on `main`

- [ ] **Step 1: Baseline.** Release build of the Windows app from this branch (`cd app; pnpm tauri build --no-bundle`), the user closes their own app, then `.\scripts\perf.ps1 -Release -HomeFile <copy of the reference home>`. Note `Shown`, `Worst` and the round trip per step.

- [ ] **Step 2: Editor in the browser.** On the PC in Chrome, window about 1280 × 800, `https://<name>/?perf`, three runs. The user then moves walls and furniture by hand for some minutes and says how it feels; this counts as much as the numbers.

- [ ] **Step 3: Phone at home,** in the Wi-Fi: `https://<name>/?measure=phone-wifi-first` after deleting the data of the site in Chrome, then `?measure=phone-wifi-again`, then `?measure=phone-wifi-high&quality=high`.

- [ ] **Step 4: Phone through the VPN,** Wi-Fi off: `?measure=phone-vpn-first` (data deleted) and `?measure=phone-vpn-again`.

- [ ] **Step 5: Values for a laptop that does not exist yet.** If the PC is wired, the Wi-Fi and VPN values are computed and marked as computed: `Shown` of the PC − round trip of the PC + round trip of the phone in the same network. To feel the VPN on the PC, delay the network of the container by the measured difference (`tc qdisc add dev eth0 root netem delay <ms>ms`, removed afterwards with `tc qdisc del dev eth0 root`) and repeat Step 2.

- [ ] **Step 6: Install as a web app** on the phone and the PC with Chrome. Note for each: offered by the menu as an app or only as a shortcut, opens without the address bar, opens through the VPN, shows the viewer on the phone and the editor on the PC.

- [ ] **Step 7: Write section 13:** a table with target, measured value and verdict for each row of the table in section 8, the Windows app next to the browser, what the Linux build showed, what the installation showed, and the recommendation: go on, change the plan, or stop. An edit over 50 ms in the home Wi-Fi means stop and redesign, as the spec says.

- [ ] **Step 8: The user decides.** After that: remove the container and the name in nginx if they are not kept for stage 2. The branch stays local for reference. If the answer is to go on, stage 1 gets its own plan.
