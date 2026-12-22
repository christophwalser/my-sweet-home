//! A home that is open, and what its windows are told about it.

use crate::addresses::Addresses;
use msh_core::Document;
use msh_core::patch::Derived;
use msh_model::Home;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Number of undo and redo steps the window lists.
const HISTORY_SHOWN: usize = 30;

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
    /// Name of the recovery files of this home (see `recovery`)
    pub recovery_key: String,
    /// Number of the state of the home the windows have (counts the updates sent)
    pub seq: u64,
    /// Name shown instead of the path, for a home shared by browsers: they are not told where
    /// the file lies
    pub(crate) shown: Option<PathBuf>,
    /// Addresses of the contents (shared homes only)
    pub(crate) addresses: Option<Addresses>,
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
    pub(crate) fn new(id: u32, doc: Document) -> Self {
        Self {
            id,
            doc,
            camera_moves: 0,
            revision: 0,
            autosaved: 0,
            recovery_key: uuid::Uuid::new_v4().to_string(),
            seq: 0,
            shown: None,
            addresses: None,
            sent: None,
        }
    }

    /// The path as the windows are told it.
    fn shown_path(&self) -> Option<PathBuf> {
        self.shown.clone().or_else(|| self.doc.path.clone())
    }

    /// What the windows need after a command: the changes since the state they have, or the
    /// whole home if they have none of this home yet. `by`: the browser that ran the command.
    pub fn update(&mut self, by: Option<&str>) -> HomeUpdate {
        let by = by.map(str::to_owned);
        let new_contents = self
            .addresses
            .as_mut()
            .is_some_and(|a| a.follow(&self.doc.file.contents));
        let derived = Derived::of(self.doc.home());
        let base = self.seq;
        self.seq += 1;
        let update = match &self.sent {
            Some(sent) if sent.id == self.id => HomeUpdate::Patch(Box::new(HomePatch {
                id: self.id,
                base,
                seq: self.seq,
                path: self.shown_path(),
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
                resources: new_contents.then(|| self.resources()).flatten(),
                copies: new_contents.then(|| self.copies()).flatten(),
                by,
            })),
            _ => HomeUpdate::Full(Box::new(HomeView {
                by,
                ..HomeView::of(self)
            })),
        };
        self.sent = Some(Sent {
            id: self.id,
            home: self.doc.home().clone(),
            derived,
        });
        update
    }

    /// From now on updates carry only changes: the browsers of a shared home load the whole
    /// home themselves.
    pub(crate) fn whole_home_is_known(&mut self) {
        self.sent = Some(Sent {
            id: self.id,
            home: self.doc.home().clone(),
            derived: Derived::of(self.doc.home()),
        });
    }

    fn resources(&self) -> Option<BTreeMap<String, String>> {
        self.addresses.as_ref().map(|a| a.groups.clone())
    }

    fn copies(&self) -> Option<BTreeMap<String, String>> {
        self.addresses.as_ref().map(|a| a.copies.clone())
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
    /// See `HomeView::resources`; only if contents were added or removed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<BTreeMap<String, String>>,
    /// See `HomeView::copies`; sent together with `resources`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copies: Option<BTreeMap<String, String>>,
    /// See `HomeView::by`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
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
    /// Shared homes only: addresses of the contents by the first part of their names, used
    /// instead of the number of the home (`/doc/{address}/{entry}`)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<BTreeMap<String, String>>,
    /// Shared homes only: pictures that are equal to another one, and the name of the first
    /// one, so that browsers load it only once
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copies: Option<BTreeMap<String, String>>,
    /// The browser whose command led to this state; only its own view follows the cameras
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

impl HomeView {
    pub fn of(active: &ActiveDoc) -> Self {
        let home = active.doc.home().clone();
        Self {
            id: active.id,
            path: active.shown_path(),
            derived: Derived::of(&home),
            home,
            modified: active.doc.modified,
            can_undo: active.doc.can_undo(),
            can_redo: active.doc.can_redo(),
            undo_history: active.doc.undo_labels(HISTORY_SHOWN),
            redo_history: active.doc.redo_labels(HISTORY_SHOWN),
            camera_moves: active.camera_moves,
            seq: active.seq,
            resources: active.resources(),
            copies: active.copies(),
            by: None,
        }
    }
}
