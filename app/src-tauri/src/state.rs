//! Application state shared by commands, the resource protocol and the pipe server.
//!
//! Each home has its own window (as in Sweet Home 3D): the documents are kept by the
//! label of their window ("main", "home-2", ...). A separate 3D window of a home has the
//! label "view3d-<home window>". The CLI and the MCP server control the home of the window
//! that was focused last.

use crate::resources::LibraryStore;
use msh_core::patch::Derived;
use msh_core::{Document, Registry};
use msh_model::Home;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::oneshot;

/// Event sent to the frontend whenever the open home changed.
pub const HOME_CHANGED_EVENT: &str = "home-changed";
/// Event sent after libraries were imported or removed: the frontend reloads the catalog.
pub const CATALOG_CHANGED_EVENT: &str = "catalog-changed";

/// The home shown in a window.
pub struct ActiveDoc {
    /// Changes when another home is opened or created, so the frontend reloads resources
    pub id: u32,
    pub doc: Document,
    /// Counts camera moves by commands (camera_set, viewpoint_go), so the 3D view
    /// moves even when the same point of view is chosen again
    pub camera_moves: u32,
    /// Counts changes of the home; autosave writes a copy when it differs from `autosaved`
    pub revision: u64,
    pub autosaved: u64,
    /// Name of the recovery files of this home (see `autosave`)
    pub recovery_key: String,
    /// Number of the state of the home the windows have (counts the updates sent)
    pub seq: u64,
    /// The state sent last: the next update carries only what differs from it
    sent: Option<Sent>,
}

/// State of a home as its windows have it.
struct Sent {
    id: u32,
    home: Home,
    derived: Derived,
}

impl ActiveDoc {
    fn new(id: u32, doc: Document) -> Self {
        Self {
            id,
            doc,
            camera_moves: 0,
            revision: 0,
            autosaved: 0,
            recovery_key: uuid::Uuid::new_v4().to_string(),
            seq: 0,
            sent: None,
        }
    }

    /// What the windows need after a command: the changes since the state they have, or the
    /// whole home if they have none of this home yet.
    pub fn update(&mut self) -> HomeUpdate {
        let derived = Derived::of(self.doc.home());
        let base = self.seq;
        self.seq += 1;
        let update = match &self.sent {
            Some(sent) if sent.id == self.id => HomeUpdate::Patch(Box::new(HomePatch {
                id: self.id,
                base,
                seq: self.seq,
                path: self.doc.path.clone(),
                modified: self.doc.modified,
                can_undo: self.doc.can_undo(),
                can_redo: self.doc.can_redo(),
                undo_history: self.doc.undo_labels(HISTORY_SHOWN),
                redo_history: self.doc.redo_labels(HISTORY_SHOWN),
                camera_moves: self.camera_moves,
                changes: msh_core::patch::home_changes(
                    &sent.home,
                    self.doc.home(),
                    &sent.derived,
                    &derived,
                ),
            })),
            _ => HomeUpdate::Full(Box::new(HomeView::of(self))),
        };
        self.sent = Some(Sent {
            id: self.id,
            home: self.doc.home().clone(),
            derived,
        });
        update
    }
}

/// Sent to the windows of a home when it changed.
#[derive(Serialize, Clone)]
#[serde(untagged)]
pub enum HomeUpdate {
    Full(Box<HomeView>),
    Patch(Box<HomePatch>),
}

/// The changes of a home since the state `base` (see `msh_core::patch`).
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HomePatch {
    pub id: u32,
    pub base: u64,
    pub seq: u64,
    pub path: Option<PathBuf>,
    pub modified: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_history: Vec<String>,
    pub redo_history: Vec<String>,
    pub camera_moves: u32,
    pub changes: msh_core::patch::HomeChanges,
}

/// Prefix of the labels of separate 3D windows.
pub const VIEW3D_PREFIX: &str = "view3d-";

/// Label of the home window a window belongs to (its own label for home windows).
pub fn home_label(window_label: &str) -> String {
    window_label
        .strip_prefix(VIEW3D_PREFIX)
        .unwrap_or(window_label)
        .to_owned()
}

/// Timings of the commands of a performance run (see `perf_on`).
static PERF: Mutex<Vec<Value>> = Mutex::new(Vec::new());

/// A performance run is going on: the app was started with MSH_PERF_OUT (scripts/perf.ps1).
pub fn perf_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MSH_PERF_OUT").is_some_and(|v| !v.is_empty()))
}

fn epoch_ms(t: std::time::SystemTime) -> f64 {
    t.duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// The timings recorded since the last call.
pub fn take_perf() -> Vec<Value> {
    PERF.lock()
        .map(|mut log| std::mem::take(&mut *log))
        .unwrap_or_default()
}

/// Sends an event to a home window and its separate 3D window.
pub fn emit_home<R: Runtime, S: Serialize + Clone>(
    app: &AppHandle<R>,
    label: &str,
    event: &str,
    payload: S,
) -> Result<(), String> {
    // The payload is serialized for each event: not for a 3D window that is not open
    let view3d = format!("{VIEW3D_PREFIX}{label}");
    if app.get_webview_window(&view3d).is_none() {
        return app
            .emit_to(label, event, payload)
            .map_err(|e| e.to_string());
    }
    app.emit_to(label, event, payload.clone())
        .map_err(|e| e.to_string())?;
    app.emit_to(view3d.as_str(), event, payload)
        .map_err(|e| e.to_string())
}

/// Everything the frontend needs to display the home.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HomeView {
    pub id: u32,
    pub path: Option<PathBuf>,
    pub home: Home,
    /// Wall outlines, doorsteps and clipped room floors
    #[serde(flatten)]
    pub derived: Derived,
    pub modified: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Command names of the steps that can be undone and redone, the next one first
    pub undo_history: Vec<String>,
    pub redo_history: Vec<String>,
    pub camera_moves: u32,
    /// Number of this state: the next changes sent apply to it (see `HomePatch`)
    pub seq: u64,
}

/// Number of undo and redo steps the window lists.
const HISTORY_SHOWN: usize = 30;

impl HomeView {
    pub fn of(active: &ActiveDoc) -> Self {
        let home = active.doc.home().clone();
        Self {
            id: active.id,
            path: active.doc.path.clone(),
            derived: Derived::of(&home),
            home,
            modified: active.doc.modified,
            can_undo: active.doc.can_undo(),
            can_redo: active.doc.can_redo(),
            undo_history: active.doc.undo_labels(HISTORY_SHOWN),
            redo_history: active.doc.redo_labels(HISTORY_SHOWN),
            camera_moves: active.camera_moves,
            seq: active.seq,
        }
    }
}

type CaptureSender = oneshot::Sender<Result<String, String>>;

pub struct AppState {
    pub registry: Registry,
    /// Documents by the label of their window
    docs: Mutex<HashMap<String, ActiveDoc>>,
    /// Home window focused last (target of the CLI and the MCP server)
    focused: Mutex<String>,
    /// Files to open in windows that are being created
    pending_open: Mutex<HashMap<String, PathBuf>>,
    /// Recovered homes to open in windows that are being created
    pending_recovery: Mutex<HashMap<String, String>>,
    /// Copied elements, shared by all homes (copy in one window, paste in another)
    clipboard: Mutex<Option<msh_core::clipboard::Clipboard>>,
    next_window: AtomicU32,
    next_id: AtomicU32,
    libraries: Mutex<Option<Arc<LibraryStore>>>,
    captures: Mutex<HashMap<u64, CaptureSender>>,
    /// Models collected for the furniture import preview, served under /stage/{id}/
    stages: Mutex<HashMap<u32, msh_core::model_package::ModelPackage>>,
    next_capture: AtomicU64,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            registry: Registry::standard(),
            docs: Mutex::new(HashMap::new()),
            focused: Mutex::new("main".into()),
            pending_open: Mutex::new(HashMap::new()),
            pending_recovery: Mutex::new(HashMap::new()),
            clipboard: Mutex::new(None),
            next_window: AtomicU32::new(1),
            next_id: AtomicU32::new(0),
            libraries: Mutex::new(None),
            captures: Mutex::new(HashMap::new()),
            stages: Mutex::new(HashMap::new()),
            next_capture: AtomicU64::new(1),
        }
    }
}

impl AppState {
    fn new_id(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Label of the home window focused last.
    pub fn focused(&self) -> String {
        self.focused
            .lock()
            .map(|f| f.clone())
            .unwrap_or_else(|_| "main".into())
    }

    /// Remembers the home window focused last.
    pub fn set_focused(&self, label: &str) {
        if let Ok(mut f) = self.focused.lock() {
            *f = home_label(label);
        }
    }

    /// Label for a new home window.
    pub fn new_window_label(&self) -> String {
        format!(
            "home-{}",
            self.next_window.fetch_add(1, Ordering::Relaxed) + 1
        )
    }

    /// Keeps a file to open in a window that is being created.
    pub fn set_pending_open(&self, label: &str, path: PathBuf) {
        if let Ok(mut p) = self.pending_open.lock() {
            p.insert(label.to_owned(), path);
        }
    }

    /// Keeps a recovered home to open in a window that is being created.
    pub fn set_pending_recovery(&self, label: &str, key: String) {
        if let Ok(mut p) = self.pending_recovery.lock() {
            p.insert(label.to_owned(), key);
        }
    }

    /// The recovered home a new window should open, if any.
    pub fn take_pending_recovery(&self, label: &str) -> Option<String> {
        self.pending_recovery.lock().ok()?.remove(label)
    }

    /// The file a new window should open, if any.
    pub fn take_pending_open(&self, label: &str) -> Option<PathBuf> {
        self.pending_open.lock().ok()?.remove(label)
    }

    /// View of the home of a window (or of the focused one), if one is open.
    pub fn current(&self, label: Option<&str>) -> Option<HomeView> {
        let label = label.map_or_else(|| self.focused(), home_label);
        self.docs.lock().ok()?.get(&label).map(HomeView::of)
    }

    /// Removes the home of a closed window; returns its recovery key.
    pub fn close_doc(&self, label: &str) -> Option<String> {
        self.docs.lock().ok()?.remove(label).map(|d| d.recovery_key)
    }

    /// Runs `f` with the documents (autosave, recovery).
    pub fn with_docs<T>(&self, f: impl FnOnce(&mut HashMap<String, ActiveDoc>) -> T) -> Option<T> {
        self.docs.lock().ok().map(|mut d| f(&mut d))
    }

    /// Puts a document into a window, replacing its home.
    pub fn install_doc(
        &self,
        label: &str,
        doc: Document,
        recovery_key: Option<String>,
    ) -> HomeView {
        let mut active = ActiveDoc::new(self.new_id(), doc);
        if let Some(key) = recovery_key {
            active.recovery_key = key;
        }
        // A recovered home is unsaved: autosave keeps writing it until it is saved
        active.revision = u64::from(active.doc.modified);
        let view = HomeView::of(&active);
        if let Ok(mut docs) = self.docs.lock() {
            docs.insert(home_label(label), active);
        }
        view
    }

    /// Bytes of a resource inside the home with the given ID.
    pub fn doc_content(&self, id: u32, name: &str) -> Option<Vec<u8>> {
        let guard = self.docs.lock().ok()?;
        let active = guard.values().find(|a| a.id == id)?;
        active
            .doc
            .file
            .contents
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.data.clone())
    }

    /// Library files on this machine, discovered on first use.
    pub fn libraries(&self) -> Arc<LibraryStore> {
        let mut guard = self.libraries.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get_or_insert_with(|| {
                Arc::new(LibraryStore::new(msh_catalog::find_all_libraries(&[])))
            })
            .clone()
    }

    /// Keeps a collected model for the import preview (only the latest few) and returns its ID.
    pub fn stage_model(&self, package: msh_core::model_package::ModelPackage) -> u32 {
        let id = self.new_id();
        let mut stages = self.stages.lock().unwrap_or_else(|e| e.into_inner());
        // The preview needs only the current model; older ones are dropped
        stages.retain(|k, _| *k + 8 > id);
        stages.insert(id, package);
        id
    }

    /// A file of a staged model.
    pub fn staged_file(&self, id: u32, name: &str) -> Option<Vec<u8>> {
        let stages = self.stages.lock().ok()?;
        stages
            .get(&id)?
            .files
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, d)| d.clone())
    }

    /// Discovers the library files again (after an import or removal).
    pub fn reload_libraries(&self) {
        *self.libraries.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Registers a pending 3D capture and returns its ID and receiver.
    pub fn new_capture(&self) -> (u64, oneshot::Receiver<Result<String, String>>) {
        let id = self.next_capture.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        if let Ok(mut c) = self.captures.lock() {
            c.insert(id, tx);
        }
        (id, rx)
    }

    /// Completes a pending 3D capture with a data URL or an error.
    pub fn finish_capture(&self, id: u64, result: Result<String, String>) {
        if let Some(tx) = self.captures.lock().ok().and_then(|mut c| c.remove(&id)) {
            let _ = tx.send(result);
        }
    }
}

/// Executes a registry command on the home of a window (`None`: the focused one),
/// creating an empty home if the window has none, and notifies that window if the home
/// changed.
pub fn execute<R: Runtime>(
    app: &AppHandle<R>,
    window: Option<&str>,
    name: &str,
    params: Value,
) -> Result<Value, String> {
    let entered = std::time::SystemTime::now();
    let state = app.state::<AppState>();
    let spec = state
        .registry
        .get(name)
        .ok_or_else(|| format!("unknown command '{name}'"))?;
    let label = window.map_or_else(|| state.focused(), home_label);
    let mut obsolete_recovery = None;
    let run_us;
    let view_started;
    let (result, view) = {
        let mut docs = state.docs.lock().map_err(|e| e.to_string())?;
        let active = docs
            .entry(label.clone())
            .or_insert_with(|| ActiveDoc::new(state.new_id(), Document::default()));
        // The clipboard is shared by all homes
        active.doc.clipboard = state.clipboard.lock().ok().and_then(|mut c| c.take());
        let started = std::time::Instant::now();
        let result = state.registry.execute(&mut active.doc, name, params);
        run_us = started.elapsed().as_micros();
        if let Ok(mut c) = state.clipboard.lock() {
            *c = active.doc.clipboard.take();
        }
        let result = result.map_err(|e| e.to_string())?;
        if matches!(name, "camera_set" | "viewpoint_go") {
            active.camera_moves = active.camera_moves.wrapping_add(1);
        }
        let replaced = matches!(name, "home_new" | "home_open");
        if replaced {
            active.id = state.new_id();
            // The replaced home's recovery files are no longer needed
            obsolete_recovery = Some(std::mem::replace(
                &mut active.recovery_key,
                uuid::Uuid::new_v4().to_string(),
            ));
            active.revision = 0;
            active.autosaved = 0;
        }
        if spec.modifies || matches!(name, "edit_undo" | "edit_redo") {
            active.revision += 1;
        }
        if name == "home_save" {
            obsolete_recovery = Some(active.recovery_key.clone());
            active.autosaved = active.revision;
        }
        let changed =
            replaced || spec.modifies || matches!(name, "edit_undo" | "edit_redo" | "home_save");
        view_started = std::time::Instant::now();
        (result, changed.then(|| active.update()))
    };
    let view_us = view_started.elapsed().as_micros();
    if let Some(key) = obsolete_recovery {
        crate::autosave::remove_recovery(app, &key);
    }
    if let Some(view) = view {
        // The size is measured on a copy after the event is on its way
        let copy = perf_on().then(|| view.clone());
        let emit_started = std::time::Instant::now();
        let emitted = emit_home(app, &label, HOME_CHANGED_EVENT, view);
        let emit_us = emit_started.elapsed().as_micros();
        let end_ms = epoch_ms(std::time::SystemTime::now());
        let bytes = copy.map(|c| serde_json::to_string(&c).map_or(0, |s| s.len()));
        if let (Some(bytes), Ok(mut log)) = (bytes, PERF.lock()) {
            log.push(serde_json::json!({
                "command": name,
                "emitted": emitted.as_ref().err(),
                // Wall clock, to place the core between the times of the window
                "start_ms": epoch_ms(entered),
                "end_ms": end_ms,
                "run_us": run_us,
                "view_us": view_us,
                "emit_us": emit_us,
                "bytes": bytes,
            }));
        }
    }
    if matches!(
        name,
        "library_import"
            | "library_remove"
            | "library_set_visible"
            | "catalog_set_category"
            | "texture_import"
            | "furniture_import"
            | "library_create"
            | "library_rename"
            | "library_update_item"
            | "library_update_items"
            | "library_move_items"
            | "library_copy_items"
            | "library_remove_items"
            | "library_add_category"
            | "library_set_icon"
            | "library_add_from_home"
            | "library_undo"
            | "library_redo"
    ) {
        state.reload_libraries();
        let _ = app.emit(CATALOG_CHANGED_EVENT, ());
    }
    Ok(result)
}
