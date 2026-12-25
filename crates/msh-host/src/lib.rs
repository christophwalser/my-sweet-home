//! Open homes of My Sweet Home for a program with windows: today the desktop app, later a
//! server whose windows are browsers. Nothing here knows Tauri; the windows are reached
//! through [`Windows`].
//!
//! Each home has its own window (as in Sweet Home 3D): the documents are kept by the
//! label of their window ("main", "home-2", ...). A separate 3D window of a home has the
//! label "view3d-<home window>". The CLI and the MCP server control the home of the window
//! that was focused last.
//!
//! On a server a home belongs to no window (see `shared`): the key of its document stands for
//! all browsers that show it.

mod addresses;
mod catalog;
mod document;
mod execute;
mod live;
mod recovery;
mod requests;
mod resources;
mod shared;

pub use catalog::{CatalogDto, CatalogItemDto, LibraryDto, StagedModel};
pub use document::{ActiveDoc, HomePatch, HomeUpdate, HomeView};
pub use execute::{Lane, NOT_OPEN, lane, perf_on, take_perf};
pub use recovery::RecoveryInfo;
pub use resources::{LibraryStore, Resource};

use msh_core::{Document, Registry};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::oneshot;

/// Event sent to the windows of a home whenever it changed.
pub const HOME_CHANGED_EVENT: &str = "home-changed";
/// Event sent to all windows after libraries were imported or removed: they reload the catalog.
pub const CATALOG_CHANGED_EVENT: &str = "catalog-changed";

/// The windows homes are shown in: windows of the desktop app, later browsers.
pub trait Windows: Send + Sync + 'static {
    fn is_open(&self, window: &str) -> bool;
    /// Sends an event with its payload as JSON to one window.
    fn send(&self, window: &str, event: &str, json: String) -> Result<(), String>;
    /// Sends an event that somebody has to answer. Where several people have a home open, one of
    /// them is asked.
    fn ask(&self, window: &str, event: &str, json: String) -> Result<(), String> {
        self.send(window, event, json)
    }
    /// Sends an event to all windows.
    fn send_all(&self, event: &str, json: String) -> Result<(), String>;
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

/// A request that waits for the answer of a window.
struct Capture {
    /// Window of the home it was sent to
    window: String,
    answer: oneshot::Sender<Result<String, String>>,
}

/// The open homes and everything their windows share.
pub struct Host {
    windows: Box<dyn Windows>,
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
    /// Requests that wait for the answer of a window (see `requests`)
    captures: Mutex<HashMap<u64, Capture>>,
    /// Models collected for the furniture import preview, served under /stage/{id}/
    stages: Mutex<HashMap<u32, msh_core::model_package::ModelPackage>>,
    next_capture: AtomicU64,
    /// Seconds between autosaves (preference of the user, 0: off)
    autosave_seconds: AtomicU64,
    /// Homes are shared by browsers: resources get addresses that change with their content
    shared: bool,
    /// Held while an update is sent, taken before the documents are released: the windows
    /// get the updates in the order of the changes. `Windows` must not call the host.
    sending: Mutex<()>,
    /// Held while recovery copies are written or removed (see `recovery`)
    copying: Mutex<()>,
    /// Held while a command changes a library of a shared host. Taken before the documents.
    changing_libraries: Mutex<()>,
}

impl Host {
    pub fn new(windows: impl Windows) -> Arc<Self> {
        Self::with(windows, false)
    }

    /// A host whose homes are shared by browsers (see `shared`).
    pub fn new_shared(windows: impl Windows) -> Arc<Self> {
        Self::with(windows, true)
    }

    fn with(windows: impl Windows, shared: bool) -> Arc<Self> {
        Arc::new(Self {
            windows: Box::new(windows),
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
            autosave_seconds: AtomicU64::new(recovery::DEFAULT_INTERVAL),
            shared,
            sending: Mutex::new(()),
            copying: Mutex::new(()),
            changing_libraries: Mutex::new(()),
        })
    }

    fn sending(&self) -> MutexGuard<'_, ()> {
        self.sending.lock().unwrap_or_else(PoisonError::into_inner)
    }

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

    /// Removes the home of a closed window and its recovery copy, and ends the requests that
    /// wait for this window.
    pub fn close_doc(&self, label: &str) {
        let closed = self.with_docs(|docs| docs.remove(label)).flatten();
        if let Some(closed) = closed {
            self.remove_copy(&closed.recovery_key);
        }
        if let Ok(mut captures) = self.captures.lock() {
            captures.retain(|_, c| c.window != label);
        }
    }

    /// Runs `f` with the documents (autosave, recovery).
    pub(crate) fn with_docs<T>(
        &self,
        f: impl FnOnce(&mut HashMap<String, ActiveDoc>) -> T,
    ) -> Option<T> {
        self.docs.lock().ok().map(|mut d| f(&mut d))
    }

    /// Whether an error in the middle of a command damaged the open homes: then no command works
    /// any more.
    pub fn is_broken(&self) -> bool {
        self.docs.is_poisoned()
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
    pub(crate) fn doc_content(&self, id: u32, name: &str) -> Option<Vec<u8>> {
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

    /// The content of an open home with this address (see `addresses`).
    pub(crate) fn content_at(&self, address: &str, name: &str) -> Option<Vec<u8>> {
        let group = addresses::group(name);
        let docs = self.docs.lock().ok()?;
        docs.values()
            .filter(|d| {
                let addresses = d.addresses.as_ref().and_then(|a| a.groups.get(group));
                addresses.is_some_and(|a| a == address)
            })
            .find_map(|d| d.doc.file.contents.iter().find(|c| c.name == name))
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
    pub(crate) fn stage_model(&self, package: msh_core::model_package::ModelPackage) -> u32 {
        let id = self.new_id();
        let mut stages = self.stages.lock().unwrap_or_else(|e| e.into_inner());
        // The preview needs only the current model; older ones are dropped
        stages.retain(|k, _| *k + 8 > id);
        stages.insert(id, package);
        id
    }

    /// A file of a staged model.
    pub(crate) fn staged_file(&self, id: u32, name: &str) -> Option<Vec<u8>> {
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
}
