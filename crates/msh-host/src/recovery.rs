//! Autosave and recovery, like Sweet Home 3D's "auto recovery".
//!
//! Every few minutes a copy of each home changed since its last save is written to the
//! recovery folder (see `msh_catalog::folders`): `<key>.sh3d` with `<key>.json` (name and path
//! of the home). Saving or closing a home removes its copy. Copies left after a crash are
//! offered for recovery at the next start.

use crate::{HOME_CHANGED_EVENT, HomeView, Host};
use msh_catalog::folders::{path_key, recovery_dir};
use msh_core::Document;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Seconds between autosaves until the user chooses another interval.
pub(crate) const DEFAULT_INTERVAL: u64 = 5 * 60;

/// A recovered copy of an unsaved home.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryInfo {
    pub key: String,
    /// Name of the home
    pub name: Option<String>,
    /// File the home was opened from or saved to, if any
    pub path: Option<PathBuf>,
    /// Time of the copy (seconds since 1970)
    pub saved_at: u64,
}

/// Whether a key names files in the recovery folder. It can come from a browser, so it must
/// not lead anywhere else.
fn is_valid(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The home and the description of a copy.
fn files(dir: &Path, key: &str) -> (PathBuf, PathBuf) {
    (
        dir.join(format!("{key}.sh3d")),
        dir.join(format!("{key}.json")),
    )
}

/// The recovery folder and the files of a copy with a key from outside.
fn checked_files(key: &str) -> Result<(PathBuf, PathBuf), String> {
    if !is_valid(key) {
        return Err("invalid recovery key".into());
    }
    let dir = recovery_dir().ok_or("no recovery folder")?;
    Ok(files(&dir, key))
}

fn remove(key: &str) {
    if let Ok((home, info)) = checked_files(key) {
        let _ = std::fs::remove_file(home);
        let _ = std::fs::remove_file(info);
    }
}

/// The copies in the recovery folder, the newest first.
fn copies(dir: &Path) -> Vec<RecoveryInfo> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<RecoveryInfo> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice::<RecoveryInfo>(&std::fs::read(e.path()).ok()?).ok())
        .filter(|i| is_valid(&i.key) && files(dir, &i.key).0.is_file())
        .collect();
    found.sort_by_key(|a| std::cmp::Reverse(a.saved_at));
    found
}

/// The copies of the home at `path`, the newest first.
fn copies_of(path: &Path) -> Vec<RecoveryInfo> {
    let key = path_key(path);
    let mut found = recovery_dir().map(|dir| copies(&dir)).unwrap_or_default();
    found.retain(|i| i.path.as_deref().is_some_and(|p| path_key(p) == key));
    found
}

impl Host {
    /// Copies are written and removed one after another: a copy written while its home is
    /// saved must not stay behind. Never locked while the documents are.
    fn copying(&self) -> MutexGuard<'_, ()> {
        self.copying.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Removes the recovery copy of a home (saved or closed).
    pub(crate) fn remove_copy(&self, key: &str) {
        let _copying = self.copying();
        remove(key);
    }

    /// The recovery copy of the home at `path`, open or not.
    pub fn recovery_file(&self, path: &Path) -> Option<PathBuf> {
        let newest = copies_of(path).into_iter().next()?;
        Some(files(&recovery_dir()?, &newest.key).0)
    }

    /// The home at `from` lies at `to` now: its copies belong to it further on.
    pub fn recovery_moved(&self, from: &Path, to: &Path) {
        let _copying = self.copying();
        let Some(dir) = recovery_dir() else { return };
        for mut info in copies_of(from) {
            info.path = Some(to.to_owned());
            if let Ok(json) = serde_json::to_vec_pretty(&info) {
                let _ = std::fs::write(files(&dir, &info.key).1, json);
            }
        }
    }

    /// Removes the copies of the home at `path`: its unsaved state is not wanted any more.
    pub fn recovery_removed(&self, path: &Path) {
        let _copying = self.copying();
        for info in copies_of(path) {
            remove(&info.key);
        }
    }

    /// The unsaved state of the home at `path` and the key of its copy, if there is one.
    pub(crate) fn unsaved_state(&self, path: &Path) -> Option<(Document, String)> {
        let info = copies_of(path).into_iter().next()?;
        let file = files(&recovery_dir()?, &info.key).0;
        // A copy that cannot be read is left alone: the saved home is opened instead
        let mut doc = Document::open(&file)
            .inspect_err(|e| eprintln!("recovery of {} failed: {e}", file.display()))
            .ok()?;
        doc.path = Some(path.to_owned());
        doc.modified = true;
        Some((doc, info.key))
    }

    /// Writes copies of the changed homes regularly from now on.
    pub fn start_autosave(self: &Arc<Self>) {
        // MSH_AUTOSAVE_SECONDS sets a fixed interval (for tests)
        let fixed: Option<u64> = std::env::var("MSH_AUTOSAVE_SECONDS")
            .ok()
            .and_then(|v| v.parse().ok());
        let host = self.clone();
        std::thread::spawn(move || {
            let mut last = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let seconds =
                    fixed.unwrap_or_else(|| host.autosave_seconds.load(Ordering::Relaxed));
                if seconds > 0 && last.elapsed() >= Duration::from_secs(seconds) {
                    host.save_recovery_copies();
                    last = Instant::now();
                }
            }
        });
    }

    /// Sets the autosave interval in seconds; 0 turns autosave off.
    pub fn set_autosave_interval(&self, seconds: u64) {
        self.autosave_seconds.store(seconds, Ordering::Relaxed);
    }

    /// Writes a recovery copy of every home changed since its last save or copy.
    pub fn save_recovery_copies(&self) {
        let Some(dir) = recovery_dir() else {
            return;
        };
        let _copying = self.copying();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        // Copies are taken under the lock and written outside it
        let jobs = self
            .with_docs(|docs| {
                docs.values_mut()
                    .filter(|d| d.doc.modified && d.revision != d.autosaved)
                    .map(|d| {
                        let before = std::mem::replace(&mut d.autosaved, d.revision);
                        let info = RecoveryInfo {
                            key: d.recovery_key.clone(),
                            name: d.doc.home().attrs.name.clone(),
                            path: d.doc.path.clone(),
                            saved_at: now,
                        };
                        (info, d.doc.recovery_copy(), before)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if jobs.is_empty() {
            return;
        }
        for (info, file, before) in jobs {
            let (home, description) = files(&dir, &info.key);
            let written = std::fs::create_dir_all(&dir)
                .map_err(|e| e.to_string())
                .and_then(|()| file.save(&home).map_err(|e| e.to_string()))
                .and_then(|()| serde_json::to_vec_pretty(&info).map_err(|e| e.to_string()))
                .and_then(|json| {
                    // Without its description a copy is not found: the old one stays until the
                    // new one is complete
                    let part = description.with_extension("json.tmp");
                    std::fs::write(&part, json)
                        .and_then(|()| std::fs::rename(&part, &description))
                        .map_err(|e| e.to_string())
                });
            if let Err(e) = written {
                eprintln!("autosave of {} failed: {e}", home.display());
                // The next autosave tries again
                self.with_docs(|docs| {
                    if let Some(d) = docs.values_mut().find(|d| d.recovery_key == info.key) {
                        d.autosaved = before;
                    }
                });
            }
        }
    }

    /// Recovery copies left by an earlier session (not the ones of homes open now), the
    /// newest first.
    pub fn recovery_list(&self) -> Vec<RecoveryInfo> {
        let open: Vec<String> = self
            .with_docs(|docs| docs.values().map(|d| d.recovery_key.clone()).collect())
            .unwrap_or_default();
        let mut found = recovery_dir().map(|dir| copies(&dir)).unwrap_or_default();
        found.retain(|i| !open.contains(&i.key));
        found
    }

    /// Opens a recovery copy in a window: the home keeps its original path and is marked as
    /// changed.
    pub fn recovery_open(&self, window: &str, key: &str) -> Result<HomeView, String> {
        let (home, description) = checked_files(key)?;
        let info: RecoveryInfo =
            serde_json::from_slice(&std::fs::read(description).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let mut doc = Document::open(&home).map_err(|e| e.to_string())?;
        doc.path = info.path;
        doc.modified = true;
        let view = self.install_doc(window, doc, Some(key.to_owned()));
        let _ = self.send_home(&crate::home_label(window), HOME_CHANGED_EVENT, &view);
        Ok(view)
    }

    /// Deletes a recovery copy the user does not want back.
    pub fn recovery_discard(&self, key: &str) -> Result<(), String> {
        checked_files(key)?;
        self.remove_copy(key);
        Ok(())
    }
}
