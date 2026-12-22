//! Homes shared by several browsers. The key of a document (chosen by the server) stands for a
//! home instead of a window, and `Windows` passes an event for it on to all browsers that show
//! it. A home comes from a file and is told to the browsers by a name; its unsaved state
//! outlives closing it, in its recovery copy.

use crate::addresses::Addresses;
use crate::document::ActiveDoc;
use crate::{HOME_CHANGED_EVENT, HomeView, Host};
use msh_core::Document;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

impl Host {
    pub fn is_open(&self, home: &str) -> bool {
        self.with_docs(|docs| docs.contains_key(home)) == Some(true)
    }

    /// Whether an open home has unsaved changes.
    pub fn is_modified(&self, home: &str) -> bool {
        self.with_docs(|docs| docs.get(home).is_some_and(|d| d.doc.modified)) == Some(true)
    }

    /// Number of the document and of its state.
    pub fn state(&self, home: &str) -> Option<(u32, u64)> {
        self.with_docs(|docs| docs.get(home).map(|d| (d.id, d.seq)))
            .flatten()
    }

    /// Opens the home at `path`, if it is not open yet. It continues with the unsaved state, if
    /// there is one. The browsers see the name `shown` instead of the path.
    pub fn open_file(&self, home: &str, path: &Path, shown: &str) -> Result<(), String> {
        if self.is_open(home) {
            return Ok(());
        }
        let (doc, key) = match self.unsaved_state(path) {
            Some((doc, key)) => (doc, Some(key)),
            None => (Document::open(path).map_err(|e| e.to_string())?, None),
        };
        let active = self.shared_doc(doc, key, shown);
        self.with_docs(|docs| {
            docs.entry(home.to_owned()).or_insert(active);
        });
        Ok(())
    }

    /// Returns an open home to the state of its file and tells the browsers.
    pub fn reopen_file(&self, home: &str, path: &Path, shown: &str) -> Result<(), String> {
        let doc = Document::open(path).map_err(|e| e.to_string())?;
        let active = self.shared_doc(doc, None, shown);
        self.publish(|docs| {
            let view = HomeView::of(&active);
            docs.insert(home.to_owned(), active);
            Some((home.to_owned(), serde_json::to_string(&view).ok()?))
        });
        self.recovery_removed(path);
        Ok(())
    }

    fn shared_doc(&self, doc: Document, key: Option<String>, shown: &str) -> ActiveDoc {
        let mut active = ActiveDoc::new(self.new_id(), doc);
        active.addresses = Some(Addresses::of(&active.doc.file.contents));
        active.shown = Some(shown.into());
        if let Some(key) = key {
            // The copy on the disk is this state
            active.recovery_key = key;
            active.revision = 1;
            active.autosaved = 1;
        }
        active.whole_home_is_known();
        active
    }

    /// Gives a home another file and name and, if it is open, another key; its undo history
    /// stays. `move_file` runs while no command can save the home; if it fails, nothing changes.
    pub fn move_doc<E>(
        &self,
        from: &str,
        to: &str,
        path: &Path,
        shown: &str,
        move_file: impl FnOnce() -> Result<(), E>,
    ) -> Result<(), E> {
        let mut moved = Ok(());
        self.publish(|docs| {
            moved = move_file();
            if moved.is_err() {
                return None;
            }
            let mut active = docs.remove(from)?;
            active.doc.path = Some(path.to_owned());
            active.shown = Some(shown.into());
            let update = active.update(None);
            docs.insert(to.to_owned(), active);
            Some((to.to_owned(), serde_json::to_string(&update).ok()?))
        });
        moved
    }

    /// Writes an open home to another file; the home itself stays as it is.
    pub fn save_copy(&self, home: &str, path: &Path) -> Result<(), String> {
        self.with_docs(|docs| docs.get(home).map(|d| d.doc.recovery_copy()))
            .flatten()
            .ok_or(crate::NOT_OPEN)?
            .save(path)
            .map_err(|e| e.to_string())
    }

    /// Changes the documents and sends what `change` returns to a home, in the order of the
    /// updates of commands.
    fn publish(
        &self,
        change: impl FnOnce(
            &mut std::collections::HashMap<String, ActiveDoc>,
        ) -> Option<(String, String)>,
    ) {
        let message = self.with_docs(|docs| change(docs).map(|m| (m, self.sending())));
        if let Some(((home, json), _sending)) = message.flatten() {
            let _ = self.send_json(&home, HOME_CHANGED_EVENT, json);
        }
    }

    /// Removes a home from memory. Its unsaved changes are kept in its recovery copy; if that
    /// cannot be written, the home stays open and the answer is `false`.
    pub fn unload(&self, home: &str) -> bool {
        self.save_recovery_copies();
        self.with_docs(|docs| {
            let kept = docs
                .get(home)
                .is_none_or(|d| !d.doc.modified || d.revision == d.autosaved);
            if kept {
                docs.remove(home);
            }
            kept
        }) == Some(true)
    }

    /// Files of the homes with unsaved changes, open or not.
    pub fn unsaved_paths(&self) -> HashSet<PathBuf> {
        let mut paths: HashSet<PathBuf> = self
            .with_docs(|docs| {
                docs.values()
                    .filter(|d| d.doc.modified)
                    .filter_map(|d| d.doc.path.clone())
                    .collect()
            })
            .unwrap_or_default();
        paths.extend(self.recovery_list().into_iter().filter_map(|i| i.path));
        paths
    }
}
