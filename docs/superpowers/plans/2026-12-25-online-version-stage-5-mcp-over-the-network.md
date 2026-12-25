# Online Version, Stage 5: MCP over the Network – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Claude works on the homes of the server through `https://<server>/mcp`; the browsers that show a home see every change as it happens.

**Architecture:** The JSON-RPC part of `msh mcp` moves from `msh-cli` to `msh-core`, where the CLI and the server use it. The server gets one address, `POST /mcp`, without sessions: every tool that works on a home has a required parameter `home`. Commands take the way of a browser's commands (`Hub`: access marks, path checks, `Host::execute_as`). A 3D image is asked from one editor that shows the home and comes back over its WebSocket.

**Tech Stack:** Rust 2024, axum 0.8 (JSON and SSE answers), TypeScript, Vitest. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-20-online-version-design.md`, sections 7.2, 7.5, 7.6 and 8. Protocol: [MCP 2025-11-25, Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports).

## Decisions

| Decision | Why | Cost if wrong |
|---|---|---|
| No sessions; the home is a parameter of each call (spec: "choosing the one to work on") | Survives a restart or update of the server, two chats cannot change each other's choice, and the newest protocol has no sessions either | A name more in each call |
| Protocol versions 2025-03-26 to 2025-11-25; a request in the 2026-07-28 form is answered with 400 | Clients that know both fall back to `initialize` then. The new form needs headers and metadata of its own | Has to be added when clients drop the old form |
| Claude may import files of the PC: it uploads them to `/api/uploads/` first (spec: no such tools) | Stage 4 built all of it. Models that Claude makes on the PC reach the libraries without copying by hand | – |
| Only `view_3d_image` asks a browser; no photos and videos | Decision of the user from 2026-12-23: they stay with the Windows app | Possible later the same way |
| Claude's camera and level changes move the editors, not the viewers | Spec 7.2 | – |

## Global Constraints

- The Windows app, `msh mcp` and `msh mcp --live` behave as before; `scripts/mcp-smoke.ps1` passes unchanged.
- Claude may create and save homes. No tool deletes, renames, replaces or discards one, or takes a path to write to.
- No login, home network and VPN only. `/mcp` keeps the checks of the connecting machine and of `Host`.
- Everything but the chat is English; UI texts through `t()` with entries in de, fr and it. Neither the domain nor addresses of the user appear in the repository.

## Review Focus

- A foreign web page open on the PC posts to `/mcp`: refused, because browsers always name its `Origin`. (task 4)
- Nobody has the home open, Claude saves and then undoes: the undo history is still there. (task 3)
- A download takes longer than 60 seconds: Claude Code ends requests whose answer has not started by then. (task 4)
- Only the phone shows the home, or nobody: `view_3d_image` says so at once, not after 30 seconds. (task 5)
- The user edits while Claude works: both changes stay, and a rename or deletion in between gives a clear message. (task 3)

### Task 1: Checks of `main` pass again

Rust 1.101 came out between the pull request of stage 4 and its merge; its clippy has a new rule. Commit of its own, goes to `main` before the rest as a small pull request.

**Files:** Modify `crates/msh-geometry/src/lib.rs`, `crates/msh-core/src/commands/{flip,rotate,wall}.rs`

- [ ] The image `rust:1.101-bookworm` is not published yet, so both scripts stay at 1.99. Run clippy 1.101 (`rustup toolchain install 1.101.0` in the image of 1.99) on a copy; expected: FAIL with "unnecessary closure used with `bool::then`".
- [ ] `then(|| (…))` → `then_some((…))`. Both values are plain divisions of floats, so computing them for `len == 0` does no harm. Fix whatever clippy reports in the crates it did not reach before.
- [ ] Run it again; expected: no findings. Clippy for `msh-app` runs in CI only, the PC has Rust 1.99.
- [ ] Commit `Fix the new clippy findings of Rust 1.101`.

### Task 2: The protocol in `msh-core`

**Files:** Create `crates/msh-core/src/mcp.rs`; modify `crates/msh-core/src/lib.rs`, `crates/msh-cli/src/mcp.rs`; test in `mcp.rs`

**Interfaces, produced:**

```rust
pub trait Tools {
    fn instructions(&self) -> String;
    fn list(&self) -> Vec<Value>;
    /// An object with `image_base64` and `mime_type` becomes a picture for the client.
    fn call(&mut self, name: &str, params: Value) -> Result<Value, String>;
}
/// Versions this program speaks, the newest last.
pub const VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
/// Answers a message; `None` for notifications.
pub fn handle(tools: &mut impl Tools, message: &Value) -> Option<Value>;
/// A command as a tool.
pub fn tool(command: &CommandSpec) -> Value;
/// How homes are described; `start`: the tools a home is created or opened with.
pub fn conventions(start: &str) -> String;
```

- [ ] Tests: `the_version_of_the_client_is_used_if_known` (`2025-06-18` → the same; `2026-07-28` → `2025-11-25`), `notifications_get_no_answer`, `an_unknown_method_is_an_error` (-32601, also for `server/discover`), `errors_of_a_tool_are_results` (`isError: true`), `a_picture_is_sent_as_one` (content `image` and `text`). Run `cargo test -p msh-core mcp`; expected: does not compile.
- [ ] Move `handle`, `error_response`, `tool_list` (its part for commands) and `call_tool` from the CLI. The tools of the live mode and both backends stay in the CLI as `impl Tools`.
- [ ] `CONVENTIONS` becomes `conventions("home_new (or home_open)")` with exactly the same text.
- [ ] Run the tests and `.\scripts\mcp-smoke.ps1`; expected: PASS. Commit `Move the MCP protocol to msh-core`.

### Task 3: Claude's commands on the homes of the server

**Files:** Create `crates/msh-server/src/claude.rs`; modify `crates/msh-server/src/hub.rs`, `main.rs`; test in `claude.rs`

**Interfaces:**

- Consumes: `msh_core::mcp::{Tools, tool, conventions}`, `msh_host::{lane, Lane}`.
- Produces: `Hub::execute_for_claude(&self, home: Option<&str>, command: &str, params: Value) -> Result<Value, String>`; `pub struct Claude { hub: Arc<Hub>, origin: String }`, which is `Tools`; `pub const BY: &str = "mcp"`, the `by` of its updates.

- [ ] Split the checks (named parameters, access mark, `refused`, paths) out of `Hub::execute` as `fn checked(&self, role: Access, command: &str, params: Value) -> Result<Value, String>`; browsers and Claude both go through it, Claude as `Access::Editor`.
- [ ] `list()`: every command marked `Editor` or `Viewer`. Those with `lane(name) == Lane::Home` get `home` (string, required, "Name of the home, see home_list"). Properties with `x-msh-path: "output"` are left out. In addition:

| Tool | Parameters | Result |
|---|---|---|
| `home_list` | – | `{"homes": [{name, size, modified, unsaved, browsers}]}` |
| `home_create` | `name`, `wall_height` (cm, default 250) | `{"name": …}`; an existing name is an error |

- [ ] `execute_for_claude` opens the home if needed (`ensure_open` under the lock `open`), releases the lock, runs the command with `by = "mcp"`, then notes the state of the file for a home without a browser. Without that note the next call would take the file it saved itself for a foreign change and load it again.
- [ ] `instructions()`: `conventions("home_list (or home_create)")`, and: every call names its home; the user and others may edit at the same time, and `edit_undo` takes back the last change of anyone; changes are kept but only `home_save` writes the file; how to bring a file of the PC to the server (`curl -T chair.obj -H "Origin: <origin>" <origin>/api/uploads/chair.obj` → `path` for `furniture_import`, `texture_import`, `library_import`, `background_image_set`; `?with=<id>` puts further files next to the first).
- [ ] Tests, each seen failing first:
  - `browsers_see_what_claude_changes`: a `Tab` gets `home-changed` with `by: "mcp"`.
  - `a_home_nobody_has_open_can_be_changed_saved_and_undone`: `wall_add`, `home_save`, `edit_undo` → no wall, and the file still has one.
  - `unsaved_changes_of_claude_survive_a_restart` (recovery copy, second `Hub` on the folder).
  - `homes_cannot_be_replaced_or_written_elsewhere`: `home_new`, `home_open`, `export_plan`, `home_save {path}`, `online_search {source: "feed"}` are refused; the list has none of the first three.
  - `a_missing_home_is_named`: without `home`: "'home' is missing (see home_list)"; with an unknown one the text of `Error::Missing`. The same after a rename.
  - `every_tool_has_a_schema_clients_accept`: `type: "object"`, `home` required exactly for `Lane::Home`, no `output` path left.
- [ ] Commit `Let Claude work on the homes of the server`.

### Task 4: `POST /mcp`

**Files:** Modify `crates/msh-server/src/web.rs`; test there

- [ ] Route `/mcp` with POST only (axum answers GET and DELETE with 405, as the protocol wants), beside `/ws` outside of the compression. Body as JSON up to 96 MB.
- [ ] `refusal`: for `/mcp` a missing `Origin` is allowed, because programs send none; one that is there must be known. All other addresses stay as they are.
- [ ] `MCP-Protocol-Version` that is there and not in `VERSIONS`: 400 with a plain text. Notification: 202 without a body.
- [ ] `tools/call` is answered as `text/event-stream`: headers at once with `X-Accel-Buffering: no` (nginx), a sign of life every 15 s, then one event `message` with the answer. Everything else is `application/json`. The work runs through `work`, so a broken server still ends itself, and goes on if the client leaves.
- [ ] Tests: `claude_connects_without_a_page` (initialize → list → `home_create` → `wall_add` → `home_describe`, no `Origin`), `foreign_pages_cannot_use_mcp` (`https://evil.test`, `null` → 403; foreign `Host` → 403), `mcp_answers_begin_before_the_work_is_done` (with `instead_of_commands`: headers arrive while the command waits), `unknown_protocol_versions_are_refused`, `a_second_server_goes_on_without_a_new_connection` (restart between two calls).
- [ ] Commit `Offer MCP over HTTP`.

### Task 5: 3D images from an open editor

**Files:** Modify `crates/msh-host/src/lib.rs`, `requests.rs`, `crates/msh-server/src/hub.rs`, `claude.rs`, `pictures.rs`, `app/src/platform/web.ts`, `app/src/web/{session,connection}.ts`, `app/src/viewFollow.ts`, `app/src/store.ts`; test beside them

**Interfaces, produced:**

- `Windows::ask(&self, window: &str, event: &str, json: String) -> Result<(), String>`, by default `send`. `Host::ask` uses it for its questions.
- Message of a page: `{"id": n, "answer": {"requestId": n, "data": string | null, "error": string | null}}`.
- `isOwn(by: string | undefined, client: string | null, role: Role): boolean`.

- [ ] `Fan::ask` sends the question to one editor of the home, the one that ran a command or connected last (`Entry::active: Instant`). None: "open the home in a browser with the full editor to see it in 3D". Viewers are never asked.
- [ ] `Hub::answer` passes `answer` on to `Host::finish_capture`; those of viewers are refused.
- [ ] Tool `view_3d_image` (`home`, `mode`: `aerial` or `observer`), description as in the live mode of the CLI. The picture is made smaller to at most 1568 pixels: `pictures::fitted(data, longest_side)`, which `small` uses with its 1024.
- [ ] Page: `capture_result` sends the answer over the connection. `isOwn` is true for `by === "mcp"` in an editor, so it follows Claude's camera and level; a viewer stays where it is.
- [ ] Tests: `the_editor_used_last_is_asked`, `without_an_editor_there_is_no_3d_image` (nobody, only a viewer; answered at once), `a_picture_of_a_page_reaches_claude`, `viewers_cannot_answer`; Vitest: `editors follow Claude, viewers do not`, `the answer to a question goes to the server`.
- [ ] Commit `Show Claude the 3D view of an open editor`.

### Task 6: Documents and checks

- [ ] `deploy/server/SETUP.md`: a section "Connect Claude" with `claude mcp add --transport http --scope user my-sweet-home-server https://homes.example.org/mcp`, and that only Claude Code on a machine in the home network or the VPN reaches it, not the chat on claude.ai or in the phone app (their connectors come from the internet). `README.md`, help (en, de), `CHANGELOG.md`, `docs/ARCHITECTURE.md`; spec 7.2, 7.6 and the results.
- [ ] A real client: the installed `claude` with a temporary `--mcp-config` file and `--strict-mcp-config` against a local server with an empty data folder: list, create, build a small house, save. The settings of the user are not touched. Then `scripts/compat-check.ps1` with the saved home.
- [ ] Edge against the same server: changes appear live, the 3D image arrives (also with the tab in the background), a viewer stays where it is.
- [ ] A command that takes 90 seconds through a local nginx (Docker) with `deploy/server/nginx.conf`: the answer arrives.
- [ ] `scripts/check.ps1`, `scripts/check-linux.ps1`, `scripts/mcp-smoke.ps1`. Review of the whole branch, fixes, local commits. No push and no installation without the user's word.
